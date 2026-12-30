//! A one-way, local-only progress signal from a supervised Garden's accept loop.
use crate::policy::Pulse;
use interprocess::os::windows::named_pipe::{
    PipeListener, PipeListenerOptions, SendPipeStream,
    pipe_mode::{self, Bytes},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

const PROGRESS: u8 = 1;
const BUSY: u8 = 2;
pub(crate) const OWNER_PAUSE: &str = "owner.pause";

pub(crate) fn pause_target(id: &str, pid: u32) -> String {
    format!("{id} {pid}")
}

pub(crate) fn pipe_name(endpoint: &Path, service_id: &str) -> io::Result<String> {
    let path = fs::canonicalize(endpoint)?;
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(service_id);
    Ok(format!(r"\\.\pipe\mother-progress-{:x}", hash.finalize()))
}

pub(crate) fn decode(bytes: &[u8]) -> io::Result<Pulse> {
    if bytes.iter().any(|b| !matches!(*b, PROGRESS | BUSY)) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(if bytes.is_empty() {
        Pulse::Missing
    } else if bytes.contains(&PROGRESS) {
        Pulse::Progress
    } else {
        Pulse::Busy
    })
}

/// Sends only worker availability and completion signals. Never receives commands.
pub struct OwnerHeartbeat {
    endpoint: PathBuf,
    service_id: String,
    listener: Option<PipeListener<pipe_mode::None, Bytes>>,
    stream: Option<SendPipeStream<Bytes>>,
    next: Instant,
    dispatched: usize,
    completed: usize,
    pause_requested: bool,
}

impl OwnerHeartbeat {
    /// Prepare a heartbeat for one managed owner. A failed listener is retried without blocking service.
    pub fn new(endpoint: &Path, service_id: &str) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            service_id: service_id.to_owned(),
            listener: None,
            stream: None,
            next: Instant::now(),
            dispatched: 0,
            completed: 0,
            pause_requested: false,
        }
    }

    /// Count a request admitted to the worker pool, excluding refused or unauthenticated peers.
    pub fn dispatched(&mut self) {
        self.dispatched = self.dispatched.wrapping_add(1);
    }

    /// Only a request addressed to this supervised instance can drain its workers.
    pub fn pause_requested(&self) -> bool {
        self.pause_requested
    }

    /// Call from the accept loop so a wedged listener cannot keep sending heartbeats.
    pub fn poll(&mut self, completed: &AtomicUsize, workers: usize) {
        let now = Instant::now();
        if now < self.next {
            return;
        }
        self.next = now + Duration::from_secs(1);
        if self.endpoint.with_file_name("supervisor.paused").is_file()
            && crate::runtime::small(&self.endpoint.with_file_name(OWNER_PAUSE))
                .is_ok_and(|b| b == pause_target(&self.service_id, std::process::id()).as_bytes())
        {
            self.pause_requested = true;
            return;
        }
        let done = completed.load(Ordering::Relaxed);
        let progress = done != self.completed || self.dispatched.wrapping_sub(done) < workers;
        self.completed = done;
        if self.send(if progress { PROGRESS } else { BUSY }).is_err() {
            self.stream = None;
        }
    }

    fn send(&mut self, signal: u8) -> io::Result<()> {
        if self.listener.is_none() {
            let name = pipe_name(&self.endpoint, &self.service_id)?;
            self.listener = Some(
                PipeListenerOptions::new()
                    .path(name)
                    .nonblocking(true)
                    .accept_remote(false)
                    .create_send_only::<Bytes>()?,
            );
        }
        if self.stream.is_none()
            && let Some(listener) = &self.listener
        {
            self.stream = Some(listener.accept()?);
        }
        if let Some(stream) = &mut self.stream {
            let result = stream.write_all(&[signal]);
            // Obsolete pulses need no background flush when a watcher goes away.
            stream.assume_flushed();
            result?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::OwnerPipe;
    use std::{env, process};

    #[test]
    fn only_an_acknowledged_pause_for_this_instance_can_drain_the_owner() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let endpoint = dir.path().join("service.json");
        let request = dir.path().join(OWNER_PAUSE);
        let target = pause_target("current", process::id());
        let check = || {
            let mut heartbeat = OwnerHeartbeat::new(&endpoint, "current");
            heartbeat.poll(&AtomicUsize::new(0), 4);
            heartbeat.pause_requested()
        };
        fs::write(&request, &target)?;
        assert!(!check());
        fs::write(dir.path().join("supervisor.paused"), b"requested")?;
        fs::write(&request, pause_target("previous", process::id()))?;
        assert!(!check());
        fs::write(&request, pause_target("current", 0))?;
        assert!(!check());
        fs::write(&request, target)?;
        assert!(check());
        Ok(())
    }

    #[test]
    fn kernel_pipe_reports_worker_progress_and_accepts_a_new_watcher() {
        let dir = tempfile::tempdir().expect("test home");
        let endpoint = dir.path().join("service.json");
        fs::write(&endpoint, b"synthetic").expect("synthetic descriptor");
        let name = pipe_name(&endpoint, "synthetic").expect("pipe name");
        let image = env::current_exe().expect("test image");
        let done = AtomicUsize::new(0);
        let mut heartbeat = OwnerHeartbeat::new(&endpoint, "synthetic");
        let tick = |h: &mut OwnerHeartbeat| {
            h.next = Instant::now();
            h.poll(&done, 2);
        };
        tick(&mut heartbeat);
        let connect = || OwnerPipe::connect(process::id(), &image, &name).expect("verified peer");
        let mut pipe = connect();
        assert_eq!(pipe.pulse().expect("no data yet"), Pulse::Missing);
        heartbeat.dispatched();
        tick(&mut heartbeat);
        assert_eq!(pipe.pulse().expect("one slow worker"), Pulse::Progress);
        heartbeat.dispatched();
        tick(&mut heartbeat);
        assert_eq!(pipe.pulse().expect("all workers occupied"), Pulse::Busy);
        done.store(1, Ordering::Relaxed);
        heartbeat.dispatched();
        tick(&mut heartbeat);
        tick(&mut heartbeat);
        assert_eq!(pipe.pulse().expect("completion amid load"), Pulse::Progress);
        drop(pipe);
        tick(&mut heartbeat);
        let mut replacement = connect();
        done.store(3, Ordering::Relaxed);
        tick(&mut heartbeat);
        assert_eq!(
            replacement.pulse().expect("after reconnect"),
            Pulse::Progress
        );
        drop(heartbeat);
        assert!(
            replacement.pulse().is_err(),
            "a broken channel is ambiguous"
        );
    }

    #[test]
    fn unknown_signal_is_never_a_timeout() {
        assert!(decode(&[BUSY, 0xff]).is_err());
    }
}
