//! Bounded loopback transport shared by independent owner interfaces.
use mother::error::{Error, Result};
use rand::RngCore;
use serde::Serialize;
use std::{
    borrow::Cow,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

const MAX_HEAD: usize = 8 * 1024;
pub(crate) const IO_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) fn secret() -> String {
    let mut bytes = [0; 32];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, PartialEq)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) kind: &'static str,
    pub(crate) body: Cow<'static, [u8]>,
}
impl Reply {
    pub(crate) fn refuse(status: u16, message: &str) -> Self {
        Self {
            status,
            kind: "text/plain; charset=utf-8",
            body: Cow::Owned(message.as_bytes().to_vec()),
        }
    }
}

pub(crate) fn matches(expected: Option<&str>, given: Option<&str>) -> bool {
    match (expected, given) {
        (Some(expected), Some(given)) => expected.as_bytes().ct_eq(given.as_bytes()).into(),
        _ => false,
    }
}

pub(crate) fn read_request(
    stream: &mut TcpStream,
    body_limit: impl FnOnce(&str) -> Option<usize>,
) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0; 1024];
    let deadline = Instant::now() + IO_TIMEOUT;
    let end = loop {
        stream
            .set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?))
            .ok()?;
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        head.extend_from_slice(&chunk[..read]);
        if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        if head.len() > MAX_HEAD {
            return None;
        }
    };
    if end > MAX_HEAD {
        return None;
    }
    let headers = std::str::from_utf8(&head[..end]).ok()?;
    if let Some(max_body) = body_limit(headers) {
        let mut length = None;
        for line in headers.lines().skip(1) {
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("transfer-encoding") {
                    return None;
                }
                if name.eq_ignore_ascii_case("content-length") {
                    if length.is_some() {
                        return None;
                    }
                    length = Some(value.trim().parse::<usize>().ok()?);
                }
            }
        }
        let length = length.filter(|length| (1..=max_body).contains(length))?;
        if head.len() > end + length {
            return None;
        }
        while head.len() < end + length {
            stream
                .set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?))
                .ok()?;
            let remaining = (end + length - head.len()).min(chunk.len());
            let read = stream.read(&mut chunk[..remaining]).ok()?;
            if read == 0 {
                return None;
            }
            head.extend_from_slice(&chunk[..read]);
        }
    } else {
        head.truncate(end);
    }
    String::from_utf8(head).ok()
}

pub(crate) fn write_response(
    stream: &mut impl Write,
    status: u16,
    kind: &str,
    body: &[u8],
    policy: &str,
    extra: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Method Not Allowed",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{extra}Connection: close\r\nCache-Control: no-store\r\nContent-Security-Policy: {policy}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n\r\n",
        kind,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

pub(crate) fn open_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let result = {
        use std::os::windows::io::AsHandle;
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("NUL")
            .and_then(|null| {
                let executable = mother_windows_stdio::system_directory()?.join("rundll32.exe");
                mother_windows_stdio::spawn_detached(
                    executable.as_os_str(),
                    ["url.dll,FileProtocolHandler", url],
                    [null.as_handle(); 3],
                )
            })
            .map(drop)
    };
    #[cfg(unix)]
    let result = std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(url)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()
    .map(drop);
    result
}

pub(crate) fn publish_live_file(path: &Path, value: &impl Serialize) -> Result<()> {
    mother::config::check_private_output(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| Error::domain("INVALID_ENDPOINT", "Missing owner directory."))?;
    let mut file = tempfile::Builder::new()
        .prefix(".mother-loopback-")
        .tempfile_in(parent)?;
    serde_json::to_writer(file.as_file_mut(), value)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|error| error.error)?;
    Ok(())
}

pub(crate) fn listen(
    listener: TcpListener,
    limit: usize,
    handle: impl Fn(TcpStream) + Send + Sync + 'static,
) -> Result<()> {
    let handle = Arc::new(handle);
    let busy = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if busy.fetch_add(1, Ordering::SeqCst) >= limit {
            busy.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (handle, busy) = (Arc::clone(&handle), Arc::clone(&busy));
        thread::spawn(move || {
            handle(stream);
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Err(Error::domain(
        "STORE_UNAVAILABLE",
        "The local browser listener stopped.",
    ))
}
