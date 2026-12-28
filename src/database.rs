//! Independent owner-only loopback viewer. No Garden or MCP session is accepted here.
use crate::loopback::{self, Reply};
use clap::Args;
use hmac::{Hmac, Mac};
use mother::{
    config::{check_private_output, data_directory, read_json},
    error::{Error, Result},
    garden::store::GardenStore,
    service::{LocalService, ServiceInfo},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    borrow::Cow,
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Mutex, Weak},
    thread,
    time::{Duration, Instant},
};

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const MAX_REQUEST: usize = 4096;
const IDLE: Duration = Duration::from_secs(30 * 60);
const LAUNCH_SECONDS: i64 = 120;
const MAX_SESSIONS: usize = 16;

#[derive(Debug, Args)]
pub(crate) struct Open {
    /// Owner endpoint. Defaults to native-runtime/service.json under MOTHER_HOME.
    #[arg(long)]
    endpoint: Option<PathBuf>,
    /// Print a private, one-use link instead of opening the default browser.
    #[arg(long)]
    no_open: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Address {
    port: u16,
    key: String,
}

impl Address {
    fn sign(&self, challenge: &str) -> Result<String> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.key.as_bytes()).map_err(|_| invalid_address())?;
        mac.update(b"MOTHER database viewer launch v1\0");
        mac.update(challenge.as_bytes());
        Ok(format!("{:x}", mac.finalize().into_bytes()))
    }

    fn ticket(&self, now: i64) -> Result<String> {
        let challenge = format!("{now}.{}", loopback::secret());
        Ok(format!("{challenge}.{}", self.sign(&challenge)?))
    }

    fn verify(&self, ticket: &str, now: i64) -> Option<i64> {
        let (challenge, signature) = ticket.rsplit_once('.')?;
        let (stamp, random) = challenge.split_once('.')?;
        let issued = stamp.parse::<i64>().ok()?;
        if !(0..LAUNCH_SECONDS).contains(&now.checked_sub(issued)?) || !hex(random) {
            return None;
        }
        let expected = self.sign(challenge).ok()?;
        loopback::matches(Some(&expected), Some(signature)).then_some(issued)
    }
}

fn hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn invalid_address() -> Error {
    Error::domain(
        "INVALID_ENDPOINT",
        "Invalid private database viewer address.",
    )
}

fn address_path(endpoint: &Path, info: &ServiceInfo) -> Result<PathBuf> {
    let id = uuid::Uuid::parse_str(&info.service_id).map_err(|_| invalid_address())?;
    Ok(endpoint.with_added_extension(format!("{id}.viewer")))
}

pub(crate) fn open(options: Open) -> Result<()> {
    let endpoint = match options.endpoint {
        Some(path) => std::path::absolute(path)?,
        None => data_directory()?.join("native-runtime/service.json"),
    };
    let info = LocalService::running_info(&endpoint)?.ok_or_else(|| {
        Error::domain(
            "STORE_UNAVAILABLE",
            "Start the owner with garden service --viewer and your existing database and endpoint.",
        )
    })?;
    let path = address_path(&endpoint, &info)?;
    check_private_output(&path)?;
    if !path.try_exists()? {
        return Err(Error::domain(
            "VIEWER_DISABLED",
            "The running owner has no database viewer. Restart the updated owner with --viewer and its existing options. See docs/database-viewer.md.",
        ));
    }
    let address: Address =
        serde_json::from_value(read_json(&path, 1024)?).map_err(|_| invalid_address())?;
    if address.port == 0 || !hex(&address.key) {
        return Err(invalid_address());
    }
    let url = format!(
        "http://127.0.0.1:{}/#{}",
        address.port,
        address.ticket(chrono::Utc::now().timestamp())?
    );
    if options.no_open {
        println!(
            "{}",
            json!({"url":url,"live":true,"readOnly":true,"expiresInSeconds":LAUNCH_SECONDS})
        );
    } else {
        loopback::open_browser(&url).map_err(|_| {
            Error::domain(
                "BROWSER_UNAVAILABLE",
                "Run mother db --no-open to get a private link.",
            )
        })?;
    }
    Ok(())
}

pub(crate) struct Launch(PathBuf);
impl Drop for Launch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) fn start(service: &LocalService, endpoint: &Path) -> Result<Launch> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = Address {
        port: listener.local_addr()?.port(),
        key: loopback::secret(),
    };
    let path = address_path(endpoint, service.info())?;
    loopback::publish_live_file(&path, &address)?;
    let launch = Launch(path);
    let site = Viewer {
        host: format!("127.0.0.1:{}", address.port),
        filename: service
            .database_path()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        address,
        store: service.explorer_store(),
        sessions: Mutex::default(),
        query: Mutex::new(()),
    };
    thread::Builder::new()
        .name("mother-database-viewer".into())
        .spawn(move || {
            if let Err(error) = loopback::listen(listener, 12, move |stream| site.serve(stream)) {
                eprintln!("Database viewer listener closed: {error}");
            }
        })?;
    Ok(launch)
}

#[derive(Default)]
struct Sessions {
    used: Vec<(String, i64)>,
    active: Vec<(String, Instant)>,
}
impl Sessions {
    fn exchange(&mut self, address: &Address, ticket: &str, now: i64) -> Option<String> {
        let issued = address.verify(ticket, now)?;
        self.used
            .retain(|(_, stamp)| now.saturating_sub(*stamp) < LAUNCH_SECONDS);
        if self.used.len() >= 128 || self.used.iter().any(|(used, _)| used == ticket) {
            return None;
        }
        self.used.push((ticket.to_owned(), issued));
        self.active.retain(|(_, seen)| seen.elapsed() < IDLE);
        if self.active.len() >= MAX_SESSIONS {
            self.active.remove(0);
        }
        let token = loopback::secret();
        self.active.push((token.clone(), Instant::now()));
        Some(token)
    }

    fn authorize(&mut self, bearer: &str, close: bool) -> bool {
        self.active.retain(|(_, seen)| seen.elapsed() < IDLE);
        let Some(index) = self
            .active
            .iter()
            .position(|(token, _)| loopback::matches(Some(token), Some(bearer)))
        else {
            return false;
        };
        if close {
            self.active.remove(index);
        } else {
            self.active[index].1 = Instant::now();
        }
        true
    }
}

struct Viewer {
    host: String,
    filename: String,
    address: Address,
    store: Weak<GardenStore>,
    sessions: Mutex<Sessions>,
    query: Mutex<()>,
}

fn json_reply(value: &Value) -> Reply {
    Reply {
        status: 200,
        kind: "application/json",
        body: Cow::Owned(value.to_string().into_bytes()),
    }
}

fn asset(path: &str) -> Reply {
    let (kind, body): (&str, &[u8]) = match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../web/database/index.html"),
        ),
        "/viewer.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../web/database/viewer.css"),
        ),
        "/viewer.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../web/database/viewer.js"),
        ),
        "/ui.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../web/database/ui.js"),
        ),
        "/details.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../web/database/details.js"),
        ),
        "/theme.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../assets/garden-explorer/theme.css"),
        ),
        "/light.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/garden-explorer/light.js"),
        ),
        "/mother-logo.webp" => (
            "image/webp",
            include_bytes!("../assets/garden-explorer/mother-logo.webp"),
        ),
        _ => return Reply::refuse(404, "Not found."),
    };
    Reply {
        status: 200,
        kind,
        body: Cow::Borrowed(body),
    }
}

impl Viewer {
    fn serve(&self, mut stream: TcpStream) {
        if stream
            .set_write_timeout(Some(loopback::IO_TIMEOUT))
            .is_err()
        {
            return;
        }
        let request = loopback::read_request(&mut stream, |head| {
            head.starts_with("POST /api/inspect ")
                .then_some(MAX_REQUEST)
        });
        let reply = self.respond(request.as_deref().unwrap_or_default());
        let _ = loopback::write_response(
            &mut stream,
            reply.status,
            reply.kind,
            &reply.body,
            POLICY,
            "Cross-Origin-Opener-Policy: same-origin\r\n",
        );
    }

    fn respond(&self, request: &str) -> Reply {
        let Some((head, body)) = request.split_once("\r\n\r\n") else {
            return Reply::refuse(400, "Bad request.");
        };
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(path), Some("HTTP/1.1" | "HTTP/1.0"), None) =
            (first.next(), first.next(), first.next(), first.next())
        else {
            return Reply::refuse(400, "Bad request.");
        };
        let (mut host, mut origin, mut auth, mut kind) = (None, None, None, None);
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                return Reply::refuse(400, "Bad header.");
            };
            let slot = match name.to_ascii_lowercase().as_str() {
                "host" => &mut host,
                "origin" => &mut origin,
                "authorization" => &mut auth,
                "content-type" => &mut kind,
                "transfer-encoding" => return Reply::refuse(400, "Unsupported encoding."),
                _ => continue,
            };
            if slot.replace(value.trim()).is_some() {
                return Reply::refuse(400, "Repeated header.");
            }
        }
        let expected = format!("http://{}", self.host);
        if host != Some(self.host.as_str())
            || origin.is_some_and(|o| o != expected)
            || (method == "POST" && origin.is_none())
        {
            return Reply::refuse(403, "Use the viewer's local address.");
        }
        if method == "GET" {
            return asset(path);
        }
        if method != "POST" {
            return Reply::refuse(405, "Only read requests are supported.");
        }
        let denied = || Reply::refuse(401, "Open a new viewer with mother db.");
        let Some(bearer) = auth.and_then(|a| a.strip_prefix("Bearer ")) else {
            return denied();
        };
        let Ok(mut sessions) = self.sessions.lock() else {
            return denied();
        };
        match path {
            "/api/session" => {
                let Some(session) =
                    sessions.exchange(&self.address, bearer, chrono::Utc::now().timestamp())
                else {
                    return denied();
                };
                json_reply(
                    &json!({"session":session,"idleSeconds":IDLE.as_secs(),"filename":self.filename}),
                )
            }
            "/api/inspect" | "/api/lock" => {
                if !sessions.authorize(bearer, path == "/api/lock") {
                    return denied();
                }
                drop(sessions);
                if path == "/api/lock" {
                    return json_reply(&json!({"locked":true}));
                }
                if kind != Some("application/json") {
                    return Reply::refuse(400, "Expected JSON.");
                }
                self.inspect(body)
            }
            _ => Reply::refuse(404, "Not found."),
        }
    }

    fn inspect(&self, body: &str) -> Reply {
        let Ok(request) = serde_json::from_str::<Value>(body) else {
            return Reply::refuse(400, "Invalid inspection request.");
        };
        let offline = || Reply::refuse(503, "The owner could not read this table.");
        let Some(store) = self.store.upgrade() else {
            return offline();
        };
        let Ok(_guard) = self.query.lock() else {
            return offline();
        };
        match store.inspect_database(request) {
            Ok(value) => json_reply(&value),
            Err(error) => match error.code() {
                "INVALID_INPUT" => Reply::refuse(400, "Invalid filter, table or row."),
                "NOT_FOUND" => Reply::refuse(404, "This row or revision is unavailable."),
                "RESOURCE_LIMIT" => {
                    Reply::refuse(413, "This result is too large. Narrow your request.")
                }
                _ => offline(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tickets_expire_are_single_use_and_cannot_cross_owners() {
        let address = || Address {
            port: 1234,
            key: loopback::secret(),
        };
        let owner = address();
        let mut sessions = Sessions::default();
        let ticket = owner.ticket(1000).unwrap();
        assert!(sessions.exchange(&address(), &ticket, 1000).is_none());
        assert!(sessions.exchange(&owner, &ticket, 999).is_none());
        assert!(sessions.exchange(&owner, &ticket, 1120).is_none());
        let session = sessions.exchange(&owner, &ticket, 1119).unwrap();
        assert!(sessions.exchange(&owner, &ticket, 1119).is_none());
        assert!(!sessions.authorize(&ticket, false));
        assert!(sessions.authorize(&session, false));
        sessions.active[0].1 = Instant::now() - IDLE;
        assert!(!sessions.authorize(&session, false));
    }
}
