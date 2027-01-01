//! Encrypted page storage beneath redb. Every page is authenticated at its own position.
//!
//! redb rewrites only its header page in place, and relies on a torn write leaving the
//! neighbouring bytes readable. Ciphertext cannot offer that, so the header alternates between
//! two slots and a slot is reused only after the other one is known to be on disk.
use super::{
    store::Result,
    vault::{ENVELOPE_BYTES, FileCipher, OVERHEAD, StoreKey},
};
use redb::{BackendError, StorageBackend};
use std::{
    fmt, io,
    ops::Bound,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const BLOCK: usize = 4096;
const SEALED: usize = BLOCK + OVERHEAD;
const SEQUENCE: usize = 8;
const SLOT: usize = SEQUENCE + SEALED;
const SLOT_SPACING: u64 = 8192;
const DATA_AT: u64 = ENVELOPE_BYTES + 2 * SLOT_SPACING;
/// redb's header flags byte. It opens without verifying checksums only after a clean close,
/// which leaves the first flag clear and the second one set.
const FLAGS_AT: usize = 9;
const RECOVERY_REQUIRED: u8 = 2;
const TWO_PHASE_COMMIT: u8 = 4;

struct Header {
    page: Vec<u8>,
    sequence: u64,
    durable: Option<u64>,
    pending: Option<u64>,
}
/// While set, pages torn by a crash read as zeros so redb's checksums can reject them and roll
/// back. Otherwise a page that fails authentication is an error.
#[derive(Debug, Clone, Default)]
pub(super) struct Recovery(Arc<AtomicBool>);
impl Recovery {
    /// Stop tolerating unauthenticated pages once redb has finished opening.
    pub(super) fn finish(&self) {
        self.0.store(false, Ordering::Release);
    }
}
/// A redb backend that keeps only ciphertext in `inner`.
pub(super) struct SealedBackend<B> {
    inner: B,
    cipher: FileCipher,
    // Loaded on first use: redb takes its file lock before reading anything.
    header: Mutex<Option<Header>>,
    partial: Mutex<()>,
    recovery: Recovery,
}
impl<B> fmt::Debug for SealedBackend<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealedBackend").finish_non_exhaustive()
    }
}

fn unauthentic() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Encrypted page failed authentication",
    )
}
fn slot_at(slot: u64) -> u64 {
    ENVELOPE_BYTES + slot * SLOT_SPACING
}
fn block_at(block: u64) -> u64 {
    DATA_AT + (block - 1) * SEALED as u64
}
fn block_label(block: u64) -> Vec<u8> {
    [b"page".as_slice(), &block.to_le_bytes()].concat()
}
fn header_label(sequence: u64) -> Vec<u8> {
    [b"header".as_slice(), &sequence.to_le_bytes()].concat()
}
fn guard<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<B: StorageBackend> SealedBackend<B> {
    /// Wrap storage that already holds this key's envelope.
    pub(super) fn new(inner: B, key: &StoreKey) -> Result<Self> {
        Ok(Self {
            inner,
            cipher: key.cipher("store")?,
            header: Mutex::new(None),
            partial: Mutex::new(()),
            recovery: Recovery::default(),
        })
    }
    pub(super) fn recovery(&self) -> Recovery {
        self.recovery.clone()
    }
    fn load(&self) -> io::Result<Header> {
        if self.inner.len()? < DATA_AT {
            return Ok(Header {
                page: vec![0; BLOCK],
                sequence: 0,
                durable: None,
                pending: None,
            });
        }
        // A slot written by a process that died may still be only in the system's cache.
        self.inner.sync_data()?;
        let mut newest: Option<Header> = None;
        for slot in 0..2 {
            let mut bytes = vec![0; SLOT];
            self.inner.read(slot_at(slot), &mut bytes)?;
            let Some((sequence, sealed)) = bytes.split_first_chunk::<SEQUENCE>() else {
                continue;
            };
            let sequence = u64::from_le_bytes(*sequence);
            if newest.as_ref().is_some_and(|h| h.sequence >= sequence) {
                continue;
            }
            if let Some(page) = self.cipher.unseal(&header_label(sequence), sealed) {
                newest = Some(Header {
                    page,
                    sequence,
                    durable: Some(slot),
                    pending: None,
                });
            }
        }
        let header = newest.ok_or_else(unauthentic)?;
        let flags = header.page[FLAGS_AT] & (RECOVERY_REQUIRED | TWO_PHASE_COMMIT);
        self.recovery
            .0
            .store(flags != TWO_PHASE_COMMIT, Ordering::Release);
        Ok(header)
    }
    fn with_header<T>(&self, use_it: impl FnOnce(&mut Header) -> io::Result<T>) -> io::Result<T> {
        let mut header = guard(&self.header);
        let header = match &mut *header {
            Some(header) => header,
            empty => empty.insert(self.load()?),
        };
        use_it(header)
    }
    fn write_header(&self, at: usize, data: &[u8]) -> io::Result<()> {
        self.with_header(|header| {
            let mut page = header.page.clone();
            page[at..at + data.len()].copy_from_slice(data);
            let sequence = header.sequence + 1;
            let sealed = self.cipher.seal(&header_label(sequence), &page)?;
            let slot = header.durable.map_or(0, |durable| 1 - durable);
            self.inner.write(
                slot_at(slot),
                &[sequence.to_le_bytes().as_slice(), &sealed].concat(),
            )?;
            header.page = page;
            header.sequence = sequence;
            header.pending = Some(slot);
            Ok(())
        })
    }
    fn open_block(&self, block: u64, sealed: &[u8]) -> io::Result<Vec<u8>> {
        if let Some(plain) = self.cipher.unseal(&block_label(block), sealed) {
            return Ok(plain);
        }
        // Growing the file leaves zeros, which redb reads back as an unused page.
        if sealed.iter().all(|byte| *byte == 0) || self.recovery.0.load(Ordering::Acquire) {
            return Ok(vec![0; BLOCK]);
        }
        Err(unauthentic())
    }
    fn read_blocks(&self, first: u64, count: usize) -> io::Result<Vec<u8>> {
        let mut sealed = vec![0; count * SEALED];
        self.inner.read(block_at(first), &mut sealed)?;
        let mut plain = Vec::with_capacity(count * BLOCK);
        for (block, sealed) in (first..).zip(sealed.as_chunks::<SEALED>().0) {
            plain.extend(self.open_block(block, sealed)?);
        }
        Ok(plain)
    }
    fn write_blocks(&self, first: u64, plain: &[u8]) -> io::Result<()> {
        let mut sealed = Vec::with_capacity(plain.len() / BLOCK * SEALED);
        for (block, plain) in (first..).zip(plain.as_chunks::<BLOCK>().0) {
            sealed.extend(self.cipher.seal(&block_label(block), plain)?);
        }
        self.inner.write(block_at(first), &sealed)
    }
}

/// How a byte range divides between the header page and the numbered blocks after it.
struct Span {
    header: usize,
    first: u64,
    inset: usize,
    count: usize,
}
fn span(offset: u64, length: usize) -> io::Result<Span> {
    let block = BLOCK as u64;
    let header = usize::try_from(block.saturating_sub(offset))
        .map_err(io::Error::other)?
        .min(length);
    let start = offset + header as u64;
    let inset = usize::try_from(start % block).map_err(io::Error::other)?;
    Ok(Span {
        header,
        first: start / block,
        inset,
        count: (inset + length - header).div_ceil(BLOCK),
    })
}

impl<B: StorageBackend> StorageBackend for SealedBackend<B> {
    fn len(&self) -> io::Result<u64> {
        self.with_header(|_| Ok(()))?;
        let length = self.inner.len()?;
        Ok(if length < DATA_AT {
            0
        } else {
            (1 + (length - DATA_AT) / SEALED as u64) * BLOCK as u64
        })
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        let span = span(offset, out.len())?;
        let (head, rest) = out.split_at_mut(span.header);
        if !head.is_empty() {
            let at = usize::try_from(offset).map_err(io::Error::other)?;
            self.with_header(|header| {
                head.copy_from_slice(&header.page[at..at + head.len()]);
                Ok(())
            })?;
        }
        if !rest.is_empty() {
            let plain = self.read_blocks(span.first, span.count)?;
            rest.copy_from_slice(&plain[span.inset..span.inset + rest.len()]);
        }
        Ok(())
    }
    fn set_len(&self, length: u64) -> io::Result<()> {
        if length == 0 || !length.is_multiple_of(BLOCK as u64) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Encrypted storage grows by whole pages",
            ));
        }
        self.with_header(|_| {
            self.inner
                .set_len(DATA_AT + (length / BLOCK as u64 - 1) * SEALED as u64)
        })
    }
    fn sync_data(&self) -> io::Result<()> {
        // Holding the header keeps a concurrent write out of the slot being made durable.
        self.with_header(|header| {
            self.inner.sync_data()?;
            if let Some(slot) = header.pending.take() {
                header.durable = Some(slot);
            }
            Ok(())
        })
    }
    fn write(&self, offset: u64, data: &[u8]) -> io::Result<()> {
        let span = span(offset, data.len())?;
        let (head, rest) = data.split_at(span.header);
        if !head.is_empty() {
            self.write_header(usize::try_from(offset).map_err(io::Error::other)?, head)?;
        }
        if rest.is_empty() {
            return Ok(());
        }
        if span.inset == 0 && rest.len().is_multiple_of(BLOCK) {
            return self.write_blocks(span.first, rest);
        }
        let _partial = guard(&self.partial);
        let mut plain = self.read_blocks(span.first, span.count)?;
        plain[span.inset..span.inset + rest.len()].copy_from_slice(rest);
        self.write_blocks(span.first, &plain)
    }
    fn close(&self) -> io::Result<()> {
        self.inner.close()
    }
    fn try_lock_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<bool, BackendError> {
        self.inner.try_lock_range(start, end)
    }
    fn try_lock_shared_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<bool, BackendError> {
        self.inner.try_lock_shared_range(start, end)
    }
    fn lock_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<(), BackendError> {
        self.inner.lock_range(start, end)
    }
    fn lock_shared_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<(), BackendError> {
        self.inner.lock_shared_range(start, end)
    }
    fn unlock_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<(), BackendError> {
        self.inner.unlock_range(start, end)
    }
    fn query_lock_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> std::result::Result<bool, BackendError> {
        self.inner.query_lock_range(start, end)
    }
}

#[cfg(test)]
#[path = "sealed_tests.rs"]
mod tests;
