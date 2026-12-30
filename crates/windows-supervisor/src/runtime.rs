use std::{
    env, fs,
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::{policy::State, windows};

const STATUS_LIMIT: u64 = 512 * 1024;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
type Check<T> = Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Observation {
    #[serde(skip)]
    pub state: State,
    pub detail: &'static str,
    pub pid: Option<u32>,
}

impl Observation {
    pub fn uncertain(detail: &'static str) -> Self {
        Self {
            state: State::Uncertain,
            detail,
            pid: None,
        }
    }
    fn gone() -> Self {
        Self {
            state: State::Gone,
            detail: "stopped",
            pid: None,
        }
    }
    fn ready(pid: Option<u32>) -> Self {
        Self {
            state: State::Ready,
            detail: "ready",
            pid,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bridge {
    alias: String,
    tunnel_id: String,
    organization: String,
    version: String,
    profile_sha256: String,
    local_channel: Option<String>,
}

fn segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn local_channel(s: &str) -> bool {
    let Some((name, port)) = s
        .strip_prefix("channel=")
        .and_then(|v| v.split_once(",url=http://127.0.0.1:"))
    else {
        return false;
    };
    segment(name)
        && name != "main"
        && port
            .strip_suffix("/mcp")
            .and_then(|p| p.parse::<u16>().ok())
            .is_some_and(|p| p > 0)
}

pub(crate) fn small(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(16_385).read_to_end(&mut bytes)?;
    if bytes.len() > 16_384 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

pub(crate) fn json_file(path: &Path) -> io::Result<Value> {
    serde_json::from_slice(&small(path)?).map_err(Into::into)
}

fn wait(mut child: Child, timeout: Duration) -> Check<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(code)) => return Ok(code),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(40)),
            _ => {
                // Only our short-lived command is timed out. Neither running service is terminated.
                let _ = child.kill();
                let _ = child.wait();
                return Err("command-timeout");
            }
        }
    }
}

fn query(cmd: &mut Command, input: Option<&[u8]>) -> Check<Value> {
    query_status(cmd, input).map(|(_, value)| value)
}

pub(crate) fn query_status(cmd: &mut Command, input: Option<&[u8]>) -> Check<(ExitStatus, Value)> {
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "query-launch-failed")?;
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), input) {
        let _ = pipe.write_all(bytes);
    }
    let out = child.stdout.take().ok_or("no-output")?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if out.take(STATUS_LIMIT + 1).read_to_end(&mut bytes).is_ok()
            && bytes.len() as u64 <= STATUS_LIMIT
        {
            let _ = tx.send(bytes);
        }
    });
    let exit = wait(child, COMMAND_TIMEOUT)?;
    let bytes = rx
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| "missing-reply")?;
    let value = serde_json::from_slice(&bytes).map_err(|_| "invalid-reply")?;
    Ok((exit, value))
}

pub(crate) fn launch(cmd: &mut Command, seconds: u64) -> Check<()> {
    let child = cmd.spawn().map_err(|_| "launch-failed")?;
    cmd.env_remove("MOTHER_TUNNEL_RUNTIME_KEY");
    if wait(child, Duration::from_secs(seconds))?.success() {
        Ok(())
    } else {
        Err("launcher-error")
    }
}

pub struct Garden {
    pub executable: PathBuf,
    pub restart: fn(&Path) -> io::Result<()>,
}

pub struct Installation {
    pub garden: Option<Garden>,
    pub dir: PathBuf,
    home: PathBuf,
}

#[derive(PartialEq, Eq)]
pub(crate) struct Owner {
    pub pid: u32,
    pub image: PathBuf,
    pub pipe: String,
}

impl Installation {
    pub fn at(dir: PathBuf) -> Check<Self> {
        let home = dir.parent().ok_or("missing-home")?.to_path_buf();
        if !dir.is_absolute() || dir.file_name() != Some("native-runtime".as_ref()) {
            return Err("wrong-directory");
        }
        Ok(Self {
            dir,
            home,
            garden: None,
        })
    }

    pub(crate) fn mother(&self) -> PathBuf {
        self.home.join("bin").join("mother.exe")
    }
    fn credential(&self) -> PathBuf {
        self.home.join("clients").join("chatgpt.private.json")
    }
    pub(crate) fn command(&self, bin: &Path) -> Command {
        let mut cmd = Command::new(bin);
        cmd.current_dir(&self.dir)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env_clear();
        for k in [
            "SystemRoot",
            "WINDIR",
            "SystemDrive",
            "ComSpec",
            "Path",
            "PATHEXT",
            "USERPROFILE",
            "USERNAME",
            "USERDOMAIN",
            "LOCALAPPDATA",
            "APPDATA",
            "TEMP",
            "TMP",
            "ProgramData",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "HOMEDRIVE",
            "HOMEPATH",
            "COMPUTERNAME",
            "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS",
            "PUBLIC",
            "ALLUSERSPROFILE",
        ] {
            if let Some(v) = env::var_os(k) {
                cmd.env(k, v);
            }
        }
        cmd.env("MOTHER_HOME", &self.home);
        cmd
    }

    pub fn owner(&self) -> Observation {
        self.inspect_owner().unwrap_or_else(Observation::uncertain)
    }

    fn owner_pid(&self) -> Option<u32> {
        let bytes = small(&self.dir.join("owner.pid")).ok()?;
        std::str::from_utf8(&bytes).ok()?.trim().parse().ok()
    }

    fn owner_image(&self) -> PathBuf {
        self.garden
            .as_ref()
            .map_or_else(|| self.mother(), |g| g.executable.clone())
    }

    pub(crate) fn service_id(&self) -> Check<Option<String>> {
        let v = match json_file(&self.dir.join("service.json")) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("descriptor-unavailable"),
        };
        let id = v["serviceId"]
            .as_str()
            .filter(|v| segment(v))
            .ok_or("invalid-owner-id")?;
        if v["version"] != 1 || v["address"] != format!("mother-garden-{id}") {
            return Err("unknown-endpoint");
        }
        Ok(Some(id.to_owned()))
    }

    pub(crate) fn managed_owner(&self) -> Option<Owner> {
        let pid = self.owner_pid()?;
        let id = self.service_id().ok()??;
        let image = self.owner_image();
        if !image.is_file() || !self.home.join("garden.redb").is_file() {
            return None;
        }
        if self.garden.is_some() {
            let launch = json_file(&self.dir.join("garden-owner.json")).ok()?;
            let policy_available = match launch.get("recallProfiles")? {
                Value::Null => true,
                Value::String(p) => Path::new(p).is_absolute() && Path::new(p).is_file(),
                _ => false,
            };
            if launch["serviceId"] != id || !policy_available {
                return None;
            }
        } else if !self.dir.join("owner-start.exe").is_file() {
            return None;
        }
        let pipe = crate::heartbeat::pipe_name(&self.dir.join("service.json"), &id).ok()?;
        Some(Owner { pid, image, pipe })
    }

    fn inspect_owner(&self) -> Check<Observation> {
        let pid = self.owner_pid();
        let available = match self.service_id()? {
            Some(id) => {
                windows::pipe_available(&format!("mother-garden-{id}")).map_err(|_| "owner-busy")?
            }
            None => false,
        };
        let owner_binary = self.owner_image();
        let running = pid
            .map(|p| windows::running(p, &owner_binary))
            .transpose()
            .map_err(|_| "owner-identity-unknown")?
            .unwrap_or(false);
        if available {
            return Ok(Observation::ready(pid.filter(|_| running)));
        }
        if running {
            return Err("owner-starting");
        }
        if !self.home.join("garden.redb").is_file()
            || !owner_binary.is_file()
            || (self.garden.is_none() && !self.dir.join("owner-start.exe").is_file())
        {
            return Err("owner-files-missing");
        }
        Ok(Observation::gone())
    }

    pub fn start_owner(&self) -> Check<()> {
        if self.owner().state != State::Gone {
            return Err("owner-state-changed");
        }
        if let Some(garden) = &self.garden {
            return (garden.restart)(&self.dir).map_err(|_| "garden-restart-failed");
        }
        launch(
            self.command(&self.dir.join("owner-start.exe"))
                .arg(self.home.join("garden.redb"))
                .arg(self.dir.join("service.json")),
            10,
        )
    }

    fn authenticate(&self) -> Check<()> {
        let msg = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"mother-supervisor","version":"1"}}}"#,
            "\n"
        );
        let reply = query(
            self.command(&self.mother())
                .args(["mcp", "--config"])
                .arg(self.credential()),
            Some(msg.as_bytes()),
        )?;
        if reply["id"] == 1
            && reply["result"]["protocolVersion"].is_string()
            && reply.get("error").is_none()
        {
            Ok(())
        } else {
            Err("owner-not-authenticated")
        }
    }

    fn bridge(&self) -> Check<Bridge> {
        let b: Bridge = serde_json::from_slice(
            &small(&self.dir.join("supervisor.json")).map_err(|_| "missing-settings")?,
        )
        .map_err(|_| "invalid-settings")?;
        if !segment(&b.alias)
            || !segment(&b.organization)
            || !segment(&b.tunnel_id)
            || b.version.split('.').count() != 3
            || !b
                .version
                .split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
            || b.local_channel.as_ref().is_some_and(|s| !local_channel(s))
        {
            return Err("invalid-settings");
        }
        Ok(b)
    }

    fn client(&self, b: &Bridge) -> PathBuf {
        self.home
            .join("tools")
            .join("tunnel-client")
            .join(&b.version)
            .join("tunnel-client.exe")
    }

    fn profile_dir(&self, b: &Bridge) -> PathBuf {
        self.home
            .join("connections")
            .join(&b.alias)
            .join("profiles")
    }

    fn approved_command(&self, b: &Bridge) -> Check<String> {
        let bytes = small(&self.profile_dir(b).join(format!("{}.yaml", b.alias)))
            .map_err(|_| "profile-missing")?;
        if hex::encode(Sha256::digest(&bytes)) != b.profile_sha256 {
            return Err("profile-changed");
        }
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid-profile")?;
        let control = &v["control_plane"];
        if control["tunnel_id"] != b.tunnel_id
            || control["api_key"] != "env:MOTHER_TUNNEL_RUNTIME_KEY"
            || !matches!(
                control["base_url"].as_str(),
                Some("https://api.openai.com" | "https://api.openai.com/")
            )
            || control["url_path"] != "/"
            || v["health"]["listen_addr"] != "127.0.0.1:0"
            || v["admin_ui"]["open_browser"] != false
        {
            return Err("profile-mismatch");
        }
        let commands = v["mcp"]["commands"].as_array().ok_or("missing-bridge")?;
        let exe = self.mother().to_string_lossy().replace('\\', "/");
        let config = self.credential().to_string_lossy().replace('\\', "/");
        let unquoted = format!("{exe} mcp --config {config}");
        let quoted = format!(r#""{exe}" mcp --config "{config}""#);
        if commands.len() != 1 || commands[0]["channel"] != "main" {
            return Err("unexpected-channel");
        }
        let cmd = commands[0]["command"].as_str().ok_or("missing-command")?;
        if cmd != quoted && (cmd != unquoted || exe.contains(' ') || config.contains(' ')) {
            return Err("unexpected-command");
        }
        Ok(cmd.to_owned())
    }

    pub fn tunnel_alive(&self, pid: u32) -> bool {
        self.bridge()
            .is_ok_and(|b| windows::running(pid, &self.client(&b)).unwrap_or(false))
    }

    pub fn tunnel(&self) -> Observation {
        self.inspect_tunnel().unwrap_or_else(Observation::uncertain)
    }

    fn inspect_tunnel(&self) -> Check<Observation> {
        let b = self.bridge()?;
        let exe = self.client(&b);
        let status = query(
            self.command(&exe)
                .args(["runtimes", "status", &b.alias, "--json"]),
            None,
        )?;
        if status["alias"] != b.alias
            || status["tunnel_id"] != b.tunnel_id
            || status["profile_exists"] != true
        {
            return Err("runtime-mismatch");
        }
        let pid = status["process"]["pid"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok());
        let live = pid
            .map(|n| windows::running(n, &exe))
            .transpose()
            .map_err(|_| "tunnel-identity-unknown")?
            .unwrap_or(false);
        if status["process_running"] == true && live {
            if status["healthy"] == true && status["ready"] == true {
                return Ok(Observation::ready(pid));
            }
            return Ok(Observation {
                state: State::Uncertain,
                detail: "reconnecting",
                pid,
            });
        }
        if !live
            && status["runtime_state"] == "stopped"
            && status["process_running"] == false
            && status["healthy"] == false
            && status["ready"] == false
        {
            return Ok(Observation::gone());
        }
        Err("tunnel-state-unknown")
    }

    pub fn preflight(&self) -> Check<()> {
        let b = self.bridge()?;
        self.approved_command(&b)?;
        self.authenticate()?;
        if !self.client(&b).is_file()
            || !self.dir.join("mother-chatgpt-runtime-key.dpapi").is_file()
        {
            return Err("runtime-files-missing");
        }
        Ok(())
    }

    pub fn start_tunnel(&self) -> Check<()> {
        let b = self.bridge()?;
        let target = self.approved_command(&b)?;
        self.authenticate()?;
        if self.inspect_tunnel()?.state != State::Gone {
            return Err("tunnel-state-changed");
        }
        let encrypted = fs::read_to_string(self.dir.join("mother-chatgpt-runtime-key.dpapi"))
            .map_err(|_| "credential-unavailable")?;
        let key = windows::saved_key(&encrypted).ok_or("credential-locked")?;
        let mut cmd = self.command(&self.client(&b));
        cmd.args([
            "runtimes",
            "connect",
            "--alias",
            &b.alias,
            "--tunnel-id",
            &b.tunnel_id,
            "--profile",
            &b.alias,
            "--profile-dir",
        ])
        .arg(self.profile_dir(&b))
        .args([
            "--mcp-command",
            &target,
            "--runtime-api-key",
            "env:MOTHER_TUNNEL_RUNTIME_KEY",
            "--organization-id",
            &b.organization,
            "--json",
        ])
        .env("MOTHER_TUNNEL_RUNTIME_KEY", key.as_str())
        .env("CONTROL_PLANE_ORGANIZATION_ID", &b.organization)
        .env("HEALTH_LISTEN_ADDR", "127.0.0.1:0")
        .env("MCP_STDIO_SEND_INITIALIZED_NOTIFICATION", "true")
        .env("LOG_HTTP_RAW_UNSAFE", "false")
        .env("ALLOW_REMOTE_UI", "false")
        .env("OPEN_WEB_UI", "false");
        if let Some(channel) = b.local_channel {
            cmd.env("MCP_SERVER_URL", channel);
        }
        drop(key);
        launch(&mut cmd, 30)
    }
}
