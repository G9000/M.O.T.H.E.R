//! A closed local fixture. All children and paths stay in a fresh temporary home.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    ptr, slice, thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData},
    Storage::FileSystem::PIPE_ACCESS_INBOUND,
    System::{
        Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS},
        Threading::CREATE_NO_WINDOW,
    },
};

const ALIAS: &str = "mother-fixture";
const TUNNEL: &str = "tunnel_local_fixture";
const SENTINEL: &str = "synthetic-runtime-value";

fn protect() -> String {
    let mut input: Vec<_> = SENTINEL.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let src = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Synthetic input stays valid and the successful output allocation is freed once below.
    let ok = unsafe {
        CryptProtectData(
            &src,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut dst,
        )
    };
    assert_ne!(ok, 0, "protect fixture");
    // SAFETY: DPAPI returned exactly cbData bytes. The string owns the copied hexadecimal data.
    unsafe {
        let s = hex::encode(slice::from_raw_parts(dst.pbData, dst.cbData as usize));
        LocalFree(dst.pbData.cast());
        s
    }
}

fn create_pipe(address: &str) -> OwnedHandle {
    let path = PathBuf::from(format!(r"\\.\pipe\{address}"));
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Complete NUL-terminated local name and a null optional security descriptor.
    let raw = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            ptr::null(),
        )
    };
    assert_ne!(raw, INVALID_HANDLE_VALUE, "create isolated pipe");
    // SAFETY: A valid new kernel handle is transferred into its sole owner.
    unsafe { OwnedHandle::from_raw_handle(raw) }
}

fn record(dir: &Path, label: &str) {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("events"))
        .expect("open events");
    writeln!(f, "{label}").expect("write event")
}

fn child(exe: &Path, mode: &str, dir: &Path) -> u32 {
    let mut proc = Command::new(exe)
        .arg(mode)
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .env_remove("MOTHER_TUNNEL_RUNTIME_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("create fake child");
    assert!(
        proc.try_wait().expect("query fake child").is_none(),
        "fixture exited before serving"
    );
    proc.id()
}

fn serve(dir: &Path, kind: &str) {
    let id = format!("fake-{}", process::id());
    let _pipe = if kind == "owner" {
        let address = format!("mother-garden-{id}");
        let pipe = create_pipe(&address);
        fs::write(
            dir.join("service.json"),
            json!({"version":1,"serviceId":id,"address":address}).to_string(),
        )
        .expect("write descriptor");
        Some(pipe)
    } else {
        None
    };
    let marker = dir.join(format!("{kind}.live"));
    fs::write(&marker, process::id().to_string()).expect("mark live");
    record(dir, kind);
    let stop = dir.join(format!("{kind}.exit"));
    let deadline = Instant::now() + Duration::from_secs(240);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let mut heartbeat = mother_supervisor::OwnerHeartbeat::new(&dir.join("service.json"), &id);
    while !stop.exists() && dir.join("fixture").is_file() && Instant::now() < deadline {
        if kind == "owner" && pid(dir, "frozen") != Some(process::id()) {
            heartbeat.poll(&done, 4);
            if heartbeat.pause_requested() {
                fs::remove_file(dir.join("service.json")).expect("retire fixture endpoint");
                break;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = fs::remove_file(stop);
    let _ = fs::remove_file(marker);
}

fn fake(exe: &Path, name: &str) {
    let dir = env::current_dir().expect("working directory");
    assert!(
        dir.join("fixture").is_file(),
        "only usable in a new fixture"
    );
    let home = dir.parent().expect("fixture home");
    let args: Vec<_> = env::args().skip(1).collect();
    assert!(
        args.iter().all(|s| !s.contains(SENTINEL)),
        "credential in arguments"
    );
    match name {
        "mother.exe" if args[0] == "garden" => {
            assert_eq!(args.len(), 9);
            assert_eq!(&args[..3], ["garden", "service", "--db"]);
            assert_eq!(Path::new(&args[3]), home.join("garden.redb"));
            assert_eq!(args[4], "--endpoint");
            assert_eq!(Path::new(&args[5]), dir.join("service.json"));
            assert_eq!(&args[6..], ["--explore", "--viewer", "--supervised"]);
            assert_eq!(
                env::var_os("MOTHER_HOME").as_deref(),
                Some(home.as_os_str())
            );
            assert!(env::var_os("MOTHER_TUNNEL_RUNTIME_KEY").is_none());
            serve(&dir, "owner");
        }
        "mother.exe" => {
            assert_eq!(args[0], "mcp");
            assert_eq!(
                Path::new(&args[2]),
                home.join("clients/chatgpt.private.json")
            );
            let mut line = String::new();
            io::stdin().read_line(&mut line).expect("read probe");
            let v: Value = serde_json::from_str(&line).expect("parse initialize");
            assert_eq!(v["method"], "initialize");
            assert!(env::var_os("MOTHER_TUNNEL_RUNTIME_KEY").is_none());
            let result = if dir.join("owner.live").is_file() && !dir.join("deny").exists() {
                json!({"id":1,"result":{"protocolVersion":"2025-11-25"}})
            } else {
                json!({"id":1,"error":{"code":-32000}})
            };
            println!("{result}");
        }
        "tunnel-client.exe" if args[0] == "serve" => serve(&dir, "tunnel"),
        "tunnel-client.exe" if args[1] == "status" => {
            assert_eq!(args[2], ALIAS);
            assert!(env::var_os("MOTHER_TUNNEL_RUNTIME_KEY").is_none());
            if dir.join("bad-status").exists() {
                println!("unknown status");
                return;
            }
            let pid = pid(&dir, "tunnel");
            let live = pid.is_some();
            let ready = live && !dir.join("offline").exists();
            let state = if live { "ready" } else { "stopped" };
            println!(
                "{}",
                json!({"alias":ALIAS,"tunnel_id":TUNNEL,"profile_exists":true,"process":{"pid":pid},
                "process_running":live,"ready":ready,"healthy":ready,"runtime_state":state})
            );
        }
        "tunnel-client.exe" => {
            assert_eq!(
                &args[..7],
                [
                    "runtimes",
                    "connect",
                    "--alias",
                    ALIAS,
                    "--tunnel-id",
                    TUNNEL,
                    "--profile"
                ]
            );
            assert_eq!(args[7], ALIAS);
            assert_eq!(args[8], "--profile-dir");
            assert_eq!(
                Path::new(&args[9]),
                home.join("connections").join(ALIAS).join("profiles")
            );
            let root = home.to_string_lossy().replace('\\', "/");
            assert_eq!(args[10], "--mcp-command");
            assert_eq!(
                args[11],
                format!(
                    r#""{root}/bin/mother.exe" mcp --config "{root}/clients/chatgpt.private.json""#
                )
            );
            assert_eq!(
                &args[12..],
                [
                    "--runtime-api-key",
                    "env:MOTHER_TUNNEL_RUNTIME_KEY",
                    "--organization-id",
                    "org-test",
                    "--json"
                ]
            );
            assert_eq!(
                env::var("MOTHER_TUNNEL_RUNTIME_KEY").as_deref(),
                Ok(SENTINEL)
            );
            assert_eq!(env::var("ALLOW_REMOTE_UI").as_deref(), Ok("false"));
            assert_eq!(env::var("LOG_HTTP_RAW_UNSAFE").as_deref(), Ok("false"));
            assert!(dir.join("owner.live").is_file());
            assert!(!dir.join("tunnel.live").is_file());
            let _ = child(exe, "serve", &dir);
        }
        _ => panic!("unexpected local fixture"),
    }
}

fn pid(dir: &Path, kind: &str) -> Option<u32> {
    fs::read_to_string(dir.join(format!("{kind}.live")))
        .ok()?
        .trim()
        .parse()
        .ok()
}

struct Fixture {
    _root: TempDir,
    dir: PathBuf,
    exe: PathBuf,
    profile: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("synthetic home ")
            .tempdir()
            .expect("private test home");
        let home = tmp.path();
        let dir = home.join("native-runtime");
        let profile_dir = home.join("connections").join(ALIAS).join("profiles");
        let client_dir = home.join("tools/tunnel-client/1.2.3");
        for p in [
            &dir,
            &profile_dir,
            &client_dir,
            &home.join("bin"),
            &home.join("clients"),
        ] {
            fs::create_dir_all(p).expect("fixture folders")
        }
        let exe = dir.join("mother-supervisor.exe");
        fs::copy(env!("CARGO_BIN_EXE_mother-supervisor"), &exe)
            .expect("stage the compiled test subject");
        fs::copy(
            env!("CARGO_BIN_EXE_owner-start"),
            dir.join("owner-start.exe"),
        )
        .expect("stage the compiled owner launcher");
        fs::write(
            dir.join("Recovery.cmd"),
            include_bytes!("../../Recovery.cmd"),
        )
        .expect("stage the recovery menu");
        for path in [
            client_dir.join("tunnel-client.exe"),
            home.join("bin/mother.exe"),
        ] {
            fs::copy(env::current_exe().expect("fixture program"), path).expect("stage fixture");
        }
        for p in [
            home.join("garden.redb"),
            home.join("clients/chatgpt.private.json"),
            dir.join("fixture"),
        ] {
            fs::write(p, b"synthetic").expect("fixture marker");
        }
        let root = home.to_string_lossy().replace('\\', "/");
        let cmd = format!(
            r#""{root}/bin/mother.exe" mcp --config "{root}/clients/chatgpt.private.json""#
        );
        let data = json!({
            "admin_ui": {"open_browser": false},
            "control_plane": {
                "api_key": "env:MOTHER_TUNNEL_RUNTIME_KEY",
                "tunnel_id": TUNNEL,
                "base_url": "https://api.openai.com",
                "url_path": "/"
            },
            "health": {"listen_addr": "127.0.0.1:0"},
            "mcp": {"commands": [{"channel": "main", "command": cmd}]}
        })
        .to_string();
        let profile = profile_dir.join(format!("{ALIAS}.yaml"));
        fs::write(&profile, &data).expect("fixture profile");
        let mut settings: Value =
            serde_json::from_str(include_str!("../../supervisor.example.json"))
                .expect("example supervisor settings");
        settings["profile_sha256"] = json!(hex::encode(Sha256::digest(data.as_bytes())));
        fs::write(dir.join("supervisor.json"), settings.to_string()).expect("fixture config");
        fs::write(dir.join("mother-chatgpt-runtime-key.dpapi"), protect())
            .expect("test credential");
        Self {
            _root: tmp,
            dir,
            exe,
            profile,
        }
    }
    fn control(&self, cmd: &str) -> Value {
        let out = Command::new(&self.exe)
            .arg(cmd)
            .current_dir(&self.dir)
            .output()
            .expect("local control");
        assert!(
            out.status.success(),
            "{cmd} failed, {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("status json")
    }
    fn rejected_preflight(&self, reason: &str) {
        let out = Command::new(&self.exe)
            .arg("preflight")
            .current_dir(&self.dir)
            .output()
            .expect("local preflight");
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).trim(),
            format!("Supervisor error - {reason}")
        );
    }

    fn check_menu(&self, success: bool, expected: &str) {
        let out = Command::new(
            PathBuf::from(env::var_os("SystemRoot").expect("Windows home"))
                .join("System32")
                .join("cmd.exe"),
        )
        .args(["/d", "/c", r".\Recovery.cmd", "status"])
        .current_dir(&self.dir)
        .stdin(Stdio::null())
        .output()
        .expect("run status menu");
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.success(),
            success,
            "menu status: {text} errors: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(text.contains(expected), "menu output: {text}");
    }
    fn start(&self) {
        if env::args().any(|a| a == "--desktop-launch") {
            self.control("start");
            return;
        }
        let mut monitor = Command::new(&self.exe)
            .arg("foreground")
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("fixture watch");
        self.wait_for("supervisor acquired lock", || {
            self.status()["supervisorPid"] == monitor.id()
        });
        assert!(monitor.try_wait().expect("query monitor").is_none());
    }
    fn change(&self, name: &str) {
        fs::write(self.dir.join(name), b"test").expect("change condition")
    }
    fn events(&self) -> String {
        fs::read_to_string(self.dir.join("events")).unwrap_or_default()
    }
    fn status(&self) -> Value {
        fs::read(self.dir.join("supervisor-status.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or(Value::Null)
    }
    fn wait_for(&self, label: &str, check: impl Fn() -> bool) {
        let now = Instant::now();
        while !check() {
            assert!(
                now.elapsed() < Duration::from_secs(31),
                "timeout {label}, state {} events {}",
                self.status(),
                self.events()
            );
            thread::sleep(Duration::from_millis(80));
        }
        println!("passed {label} ({:.2}s)", now.elapsed().as_secs_f32());
    }
    fn ready(&self) -> bool {
        let s = self.status();
        s["status"]["owner"]["detail"] == "ready"
            && s["status"]["tunnel"]["detail"] == "ready"
            && s["status"]["watchdog"] == "healthy"
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.join("fixture"));
        let _ = Command::new(&self.exe)
            .arg("stop")
            .current_dir(&self.dir)
            .output();
        thread::sleep(Duration::from_millis(200));
    }
}

fn check_owner_paths() {
    let f = Fixture::new();
    let home = f.dir.parent().expect("fixture home");
    let db = home.join("garden.redb");
    let endpoint = f.dir.join("service.json");
    let start = |db: &Path, endpoint: &Path| {
        Command::new(f.dir.join("owner-start.exe"))
            .current_dir(&f.dir)
            .args([db, endpoint])
            .stderr(Stdio::null())
            .status()
            .expect("run owner launcher")
    };
    assert!(
        !start(&db, &home.join("other.json")).success(),
        "unexpected endpoint accepted"
    );
    fs::remove_file(&db).expect("simulate missing store");
    assert!(!start(&db, &endpoint).success(), "absent store accepted");
    assert!(!f.dir.join("owner.pid").exists());
    assert!(!db.exists());
    assert!(f.events().is_empty());
}

fn check_settings() {
    let f = Fixture::new();
    let settings = f.dir.join("supervisor.json");
    let read_json = |file: &Path| -> Value {
        serde_json::from_slice(&fs::read(file).expect("fixture file")).expect("fixture JSON")
    };
    let original = read_json(&settings);
    let mut config = original.clone();
    config["alias"] = json!("../other");
    fs::write(&settings, config.to_string()).expect("change alias");
    f.rejected_preflight("invalid-settings");

    config = original.clone();
    config["local_channel"] = json!("channel=extra,url=http://example.invalid:9000/mcp");
    fs::write(&settings, config.to_string()).expect("change channel");
    f.rejected_preflight("invalid-settings");

    let approved = read_json(&f.profile);
    for (field, value, reason) in [
        (
            "/mcp/commands/0/command",
            "unapproved.exe",
            "unexpected-command",
        ),
        ("/control_plane/api_key", "literal", "profile-mismatch"),
        (
            "/control_plane/base_url",
            "https://example.invalid",
            "profile-mismatch",
        ),
        ("/health/listen_addr", "0.0.0.0:0", "profile-mismatch"),
    ] {
        let mut profile = approved.clone();
        *profile.pointer_mut(field).expect("fixture field") = json!(value);
        let data = profile.to_string();
        config = original.clone();
        config["profile_sha256"] = json!(hex::encode(Sha256::digest(data.as_bytes())));
        fs::write(&f.profile, data).expect("change profile");
        fs::write(&settings, config.to_string()).expect("repin profile");
        f.rejected_preflight(reason);
    }
    assert!(f.events().is_empty());
}

fn exercise() {
    check_owner_paths();
    check_settings();
    let f = Fixture::new();
    let initial = fs::read(&f.profile).expect("synthetic profile");
    f.check_menu(false, "Automatic recovery is stopped.");
    f.change("deny");
    f.start();
    f.wait_for("owner comes up before authentication", || {
        pid(&f.dir, "owner").is_some()
    });
    f.wait_for("authentication failure holds tunnel", || {
        f.status()["status"]["event"] == "owner-not-authenticated"
    });
    assert!(pid(&f.dir, "tunnel").is_none());
    fs::remove_file(f.dir.join("deny")).expect("allow synthetic account");
    f.wait_for("tunnel recovers after authentication", || f.ready());
    f.check_menu(
        true,
        "The owner authenticated and the tunnel reports ready.",
    );
    let id = f.status()["supervisorPid"].clone();
    f.control("start");
    assert_eq!(id, f.status()["supervisorPid"]);
    assert_eq!(f.events().lines().collect::<Vec<_>>(), ["owner", "tunnel"]);
    let first = pid(&f.dir, "owner").expect("initial owner");
    let t = pid(&f.dir, "tunnel").expect("initial tunnel");
    f.change("owner.exit");
    f.wait_for("owner exit recovers independently", || {
        pid(&f.dir, "owner").is_some_and(|v| v != first) && f.ready()
    });
    assert_eq!(pid(&f.dir, "tunnel"), Some(t));
    let second = pid(&f.dir, "owner").expect("new owner");
    f.change("tunnel.exit");
    f.wait_for("tunnel exit recovers independently", || {
        pid(&f.dir, "tunnel").is_some_and(|v| v != t) && f.ready()
    });
    assert_eq!(pid(&f.dir, "owner"), Some(second));
    f.control("pause");
    f.change("owner.exit");
    f.change("tunnel.exit");
    f.wait_for("both simulated services exit", || {
        pid(&f.dir, "tunnel").is_none() && pid(&f.dir, "owner").is_none()
    });
    f.check_menu(false, "Automatic recovery is paused until you resume it.");
    let events = f.events();
    thread::sleep(Duration::from_secs(4));
    assert_eq!(f.events(), events, "pause blocks restarts");
    f.control("stop");
    f.start();
    f.wait_for("maintenance survives relaunch", || {
        f.status()["status"]["mode"] == "paused"
    });
    assert_eq!(f.events(), events);
    fs::write(&f.profile, b"changed profile").expect("simulate profile change");
    f.control("resume");
    f.wait_for("profile change blocks a reconnect", || {
        f.status()["status"]["event"] == "profile-changed"
    });
    assert!(pid(&f.dir, "tunnel").is_none());
    fs::write(&f.profile, &initial).expect("restore profile");
    f.wait_for("resume and recover both", || f.ready());
    let keep = pid(&f.dir, "tunnel");
    let request = f.dir.join("owner.pause");
    fs::create_dir(&request).expect("simulate unavailable pause marker");
    let refused = Command::new(&f.exe)
        .arg("pause-owner")
        .output()
        .expect("pause attempt");
    assert!(!refused.status.success());
    assert!(!f.dir.join("supervisor.paused").exists());
    fs::remove_dir(request).expect("remove fixture obstruction");
    f.wait_for("a failed pause leaves recovery enabled", || f.ready());
    assert_eq!(f.control("pause-owner")["paused"], true);
    assert!(pid(&f.dir, "owner").is_none());
    assert!(!f.dir.join("service.json").exists());
    assert_eq!(pid(&f.dir, "tunnel"), keep);
    f.control("resume");
    f.wait_for("tray resume retains the existing tunnel", || f.ready());
    assert_eq!(pid(&f.dir, "tunnel"), keep);
    f.change("bad-status");
    f.control("stop");
    f.start();
    f.wait_for("unknown client status blocks any launch", || {
        f.status()["status"]["tunnel"]["detail"] == "invalid-reply"
    });
    assert_eq!(keep, pid(&f.dir, "tunnel"));
    fs::remove_file(f.dir.join("bad-status")).expect("restore client status");
    f.change("offline");
    f.control("stop");
    f.start();
    f.wait_for("offline live client is retained", || {
        f.status()["status"]["tunnel"]["detail"] == "reconnecting"
    });
    assert_eq!(keep, pid(&f.dir, "tunnel"));
    assert_eq!(
        f.events().lines().collect::<Vec<_>>(),
        [
            "owner", "tunnel", "owner", "tunnel", "owner", "tunnel", "owner"
        ]
    );
    for file in ["supervisor.log", "supervisor-status.json"] {
        assert!(
            !fs::read_to_string(f.dir.join(file))
                .expect("local report")
                .contains(SENTINEL),
            "no credentials in reports"
        )
    }
    f.control("stop");
    assert_eq!(pid(&f.dir, "tunnel"), keep, "stop preserves live processes");
    println!("passed duplicate prevention, pause, clean status and stop");
}

fn exercise_freeze() {
    let f = Fixture::new();
    f.start();
    f.wait_for("initial owner heartbeat", || f.ready());
    let first = pid(&f.dir, "owner").expect("initial owner");
    let tunnel = pid(&f.dir, "tunnel");
    let frozen = f.dir.join("frozen.live");
    fs::write(&frozen, first.to_string()).expect("halt only synthetic owner progress");
    f.wait_for("live process with stalled listener", || {
        f.status()["status"]["owner"]["detail"] == "heartbeat-missing"
    });
    fs::remove_file(&frozen).expect("restore owner progress");
    f.wait_for("temporary stall clears without a restart", || f.ready());
    assert_eq!(pid(&f.dir, "owner"), Some(first));
    fs::write(&frozen, first.to_string()).expect("stall the synthetic owner again");
    let start = Instant::now();
    while pid(&f.dir, "owner").is_none_or(|p| p == first) {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "frozen owner did not recover: {}",
            f.status()
        );
        thread::sleep(Duration::from_millis(250));
    }
    assert!(start.elapsed() >= Duration::from_secs(90));
    f.wait_for("replacement owner heartbeat", || f.ready());
    assert_eq!(tunnel, pid(&f.dir, "tunnel"));
    assert_eq!(
        f.events().lines().collect::<Vec<_>>(),
        ["owner", "tunnel", "owner"]
    );
    assert!(
        fs::read_to_string(f.dir.join("supervisor.log"))
            .expect("log")
            .contains("frozen-owner-stopped")
    );
    f.control("stop");
    println!("passed sustained freeze recovery without replacing the tunnel");
}

pub fn run() {
    let exe = env::current_exe().expect("current program");
    let name = exe.file_name().expect("program name").to_string_lossy();
    if matches!(name.as_ref(), "mother.exe" | "tunnel-client.exe") {
        fake(&exe, &name)
    } else if env::args().any(|a| a == "--freeze") {
        exercise_freeze()
    } else {
        thread::scope(|s| {
            s.spawn(exercise_freeze);
            exercise();
        });
    }
}
