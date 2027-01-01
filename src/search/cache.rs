//! Rebuildable, bounded vector cache. It never supplies canonical record text.

pub(super) fn profile_fingerprint() -> String {
    crate::embedding::profile().fingerprint()
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Vector {
    pub start: usize,
    pub end: usize,
    pub values: Vec<f32>,
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Entry {
    pub partial: bool,
    pub vectors: Vec<Vector>,
}

/// Version of the binary vector row.
pub(crate) const FORMAT: u8 = 1;
const MAGIC: &[u8; 2] = b"MV";
/// Position of the passage count in a row.
const COUNT_AT: usize = 2 + 1 + 8 + 32 + 1;
/// Bytes before the first vector: magic, format, revision, digest, partial, passage
/// count and dimensions.
const HEADER: usize = COUNT_AT + 1 + 2;
/// Passages one record may hold.
const MAX_PASSAGES: usize = 32;

/// How much one embedding profile's vectors may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub passages: usize,
    pub bytes: usize,
}

/// Limits for vectors of `dimensions` values: 32,000 passages, and their rows' bytes.
pub(crate) fn limits(dimensions: usize) -> Limits {
    const PASSAGES: usize = 32_000;
    Limits {
        passages: PASSAGES,
        bytes: PASSAGES * (dimensions * 4 + 64),
    }
}

fn damaged() -> crate::error::Error {
    crate::error::Error::domain("SEARCH_CACHE", "A derived vector row is damaged")
}

/// One record's vectors as a little-endian binary row: magic `MV`, format, revision,
/// the 32 raw digest bytes, partial, passage count, dimensions, then per passage its
/// start, end and values.
pub(crate) fn encode(revision: u64, digest: &str, entry: &Entry) -> crate::error::Result<Vec<u8>> {
    if digest.len() != 64 || entry.vectors.len() > MAX_PASSAGES {
        return Err(damaged());
    }
    let dimensions = entry.vectors.first().map_or(0, |v| v.values.len());
    let width = u16::try_from(dimensions).map_err(|_| damaged())?;
    let mut bytes = Vec::with_capacity(HEADER + entry.vectors.len() * (8 + dimensions * 4));
    bytes.extend_from_slice(MAGIC);
    bytes.push(FORMAT);
    bytes.extend_from_slice(&revision.to_le_bytes());
    for pair in digest.as_bytes().chunks(2) {
        let hex = std::str::from_utf8(pair).map_err(|_| damaged())?;
        bytes.push(u8::from_str_radix(hex, 16).map_err(|_| damaged())?);
    }
    bytes.push(u8::from(entry.partial));
    bytes.push(entry.vectors.len() as u8);
    bytes.extend_from_slice(&width.to_le_bytes());
    for vector in &entry.vectors {
        if vector.values.len() != dimensions {
            return Err(damaged());
        }
        for offset in [vector.start, vector.end] {
            let offset = u32::try_from(offset).map_err(|_| damaged())?;
            bytes.extend_from_slice(&offset.to_le_bytes());
        }
        for value in &vector.values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    Ok(bytes)
}

/// What a row says about itself, read without decoding its vectors.
pub(crate) struct Header {
    pub revision: u64,
    pub digest: String,
    pub partial: bool,
    pub passages: usize,
}

/// A row's header. Refuses a wrong magic, format, length or width; a row without
/// passages may carry any width.
pub(crate) fn header(bytes: &[u8], dimensions: usize) -> crate::error::Result<Header> {
    if bytes.len() < HEADER || &bytes[..2] != MAGIC || bytes[2] != FORMAT {
        return Err(damaged());
    }
    let mut revision = [0; 8];
    revision.copy_from_slice(&bytes[3..11]);
    let revision = u64::from_le_bytes(revision);
    let digest: String = bytes[11..43].iter().map(|b| format!("{b:02x}")).collect();
    let partial = match bytes[43] {
        0 => false,
        1 => true,
        _ => return Err(damaged()),
    };
    let count = usize::from(bytes[COUNT_AT]);
    let width = usize::from(u16::from_le_bytes([
        bytes[COUNT_AT + 1],
        bytes[COUNT_AT + 2],
    ]));
    if count > MAX_PASSAGES
        || (count > 0 && width != dimensions)
        || bytes.len() != HEADER + count * (8 + width * 4)
    {
        return Err(damaged());
    }
    Ok(Header {
        revision,
        digest,
        partial,
        passages: count,
    })
}

/// A row's revision, hex digest and vectors, refusing whatever [`header`] refuses.
pub(crate) fn decode(
    bytes: &[u8],
    dimensions: usize,
) -> crate::error::Result<(u64, String, Entry)> {
    let Header {
        revision,
        digest,
        partial,
        passages,
    } = header(bytes, dimensions)?;
    let word = |at: &[u8]| u32::from_le_bytes([at[0], at[1], at[2], at[3]]);
    let vectors = if passages == 0 {
        Vec::new()
    } else {
        bytes[HEADER..]
            .chunks_exact(8 + dimensions * 4)
            .map(|passage| Vector {
                start: word(&passage[0..4]) as usize,
                end: word(&passage[4..8]) as usize,
                values: passage[8..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|v| f32::from_le_bytes(*v))
                    .collect(),
            })
            .collect()
    };
    Ok((revision, digest, Entry { partial, vectors }))
}

/// Passages a row claims, from its header alone; zero for a row that is not one.
pub(crate) fn passages_in(bytes: &[u8]) -> usize {
    if bytes.len() >= HEADER && &bytes[..2] == MAGIC {
        usize::from(bytes[COUNT_AT])
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_round_trip_and_damaged_rows_are_refused() {
        let entry = Entry {
            partial: true,
            vectors: vec![Vector {
                start: 0,
                end: 5,
                values: vec![0.6, 0.8],
            }],
        };
        let digest = "ab".repeat(32);
        let bytes = encode(7, &digest, &entry).unwrap();
        let (revision, back, decoded) = decode(&bytes, 2).unwrap();
        assert_eq!(
            (
                revision,
                back.as_str(),
                decoded.partial,
                decoded.vectors[0].values.clone()
            ),
            (7, digest.as_str(), true, vec![0.6, 0.8])
        );
        assert!(decode(&bytes, 3).is_err());
        assert!(decode(&bytes[..bytes.len() - 1], 2).is_err());
        let mut wrong = bytes.clone();
        wrong[0] = b'X';
        assert!(decode(&wrong, 2).is_err());
        assert_eq!(limits(1024).bytes, 32_000 * (1024 * 4 + 64));
    }
}
