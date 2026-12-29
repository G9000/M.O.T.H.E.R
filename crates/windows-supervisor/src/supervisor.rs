use crate::policy::{Action, Policy, State};
use crate::runtime::{Installation, Observation};
use crate::windows;
use serde_json::{Value, json};
use std::{
    env, fs,
    fs::{File, OpenOptions},
    io::{self, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{self, Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};

const PAUSE: &str = "supervisor.paused";
const STOP: &str = "supervisor.stop";
const REPORT: &str = "supervisor-status.json";
const LOG: &str = "supervisor.log";
const POLL: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(30);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn write_report(path: &Path, value: &Value) -> io::Result<()> {
    let tmp = path.with_extension("json.new");
    fs::write(&tmp, value.to_string())?;
    fs::rename(tmp, path)
}

fn log(dir: &Path, value: &Value) -> io::Result<()> {
    let file = dir.join(LOG);
    if file.metadata().is_ok_and(|s| s.len() >= 256 * 1024) {
        fs::rename(&file, dir.join("supervisor.previous.log"))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(file, "{value}")
}

fn singleton(dir: &Path) -> io::Result<Option<File>> {
    let f = OpenOptions::new()
        .create(true)
        .write(true)
        .read(true)
        .truncate(false)
        .open(dir.join("supervisor.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

fn clear(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

fn paused(dir: &Path) -> bool {
    dir.join(PAUSE).try_exists().unwrap_or(true)
}

#[derive(Default)]
struct Monitor {
    policy: Policy,
    cached: Option<(Instant, Observation)>,
    last: Option<Value>,
    written: Option<Instant>,
}

impl Monitor {
    fn publish(&mut self, dir: &Path, state: Value) {
        let current = Instant::now();
        let changed = self.last.as_ref() != Some(&state);
        if !changed
            && self
                .written
                .is_some_and(|t| current.duration_since(t) < HEARTBEAT)
        {
            return;
        }
        let snapshot = json!({"updatedAtUnix":now(),"supervisorPid":process::id(),"status":state});
        if changed {
            let _ = log(dir, &snapshot);
        }
        if write_report(&dir.join(REPORT), &snapshot).is_ok() {
            self.last = Some(state);
            self.written = Some(current);
        }
    }

    fn tunnel(&mut self, app: &Installation, now: Instant) -> Observation {
        if let Some((until, o)) = self.cached
            && now < until
            && o.pid.is_none_or(|pid| app.tunnel_alive(pid))
        {
            return o;
        }
        let obs = app.tunnel();
        let ttl = match obs.state {
            State::Ready => 60,
            State::Uncertain => 15,
            State::Gone => 6,
        };
        self.cached = Some((now + Duration::from_secs(ttl), obs));
        obs
    }

    fn tick(&mut self, app: &Installation) {
        let dir = &app.dir;
        if paused(dir) {
            self.cached = None;
            self.policy = Policy::default();
            self.publish(dir, json!({"mode":"paused"}));
            return;
        }
        let owner = app.owner();
        let tunnel = if owner.state == State::Ready {
            self.tunnel(app, Instant::now())
        } else {
            self.cached = None;
            Observation::uncertain("waiting-for-owner")
        };
        let action = self
            .policy
            .decide(Instant::now(), owner.state, tunnel.state);
        if paused(dir) || dir.join(STOP).exists() {
            return;
        }
        let result = match action {
            Action::StartOwner => app.start_owner().map(|()| "owner-launch-requested"),
            Action::StartTunnel => {
                self.cached = None;
                app.start_tunnel().map(|()| "tunnel-launch-requested")
            }
            Action::None => Ok("observed"),
        };
        self.publish(dir,json!({"mode":"watching","owner":owner,"tunnel":tunnel,"event":result.unwrap_or_else(|e|e)}));
    }
}

enum Lifetime {
    Independent,
    Foreground,
}

fn watch(app: &Installation, mode: Lifetime) -> io::Result<()> {
    let dir = &app.dir;
    let Some(_instance) = singleton(dir)? else {
        return Ok(());
    };
    if matches!(mode, Lifetime::Independent) && windows::session_bound()? {
        let _ = log(
            dir,
            &json!({"updatedAtUnix":now(),"event":"session-bound-launch-refused"}),
        );
        return Err(io::Error::other("use the independent start command"));
    }
    clear(&dir.join(STOP))?;
    fs::write(dir.join("supervisor.pid"), process::id().to_string())?;
    let mut monitor = Monitor::default();
    loop {
        if dir.join(STOP).exists() {
            break;
        }
        monitor.tick(app);
        for _ in 0..6 {
            if dir.join(STOP).exists() {
                break;
            }
            thread::sleep(POLL / 6);
        }
    }
    monitor.publish(dir, json!({"mode":"stopped"}));
    clear(&dir.join(STOP))
}

fn start(dir: &Path) -> io::Result<()> {
    if singleton(dir)?.is_none() {
        return Ok(());
    }
    let mut flags = CREATE_NO_WINDOW;
    if windows::session_bound()? {
        flags |= CREATE_BREAKAWAY_FROM_JOB;
    }
    let mut child = Command::new(env::current_exe()?)
        .arg("run")
        .current_dir(dir)
        .creation_flags(flags)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(75));
        if let Some(status) = child.try_wait()? {
            if status.success() && singleton(dir)?.is_none() {
                return Ok(());
            }
            break;
        }
        if singleton(dir)?.is_none() {
            return Ok(());
        }
    }
    Err(io::Error::other("independent launch failed"))
}

fn snapshot(dir: &Path) -> Value {
    fs::read(dir.join(REPORT))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn control(app: &Installation, verb: &str) -> io::Result<Value> {
    let dir = &app.dir;
    match verb {
        "start" => start(dir)?,
        "pause" | "stop" => {
            let pause = verb == "pause";
            if pause || singleton(dir)?.is_none() {
                fs::write(dir.join(if pause { PAUSE } else { STOP }), b"requested\n")?;
                let end = Instant::now() + Duration::from_secs(65);
                loop {
                    if singleton(dir)?.is_some() {
                        break;
                    }
                    let r = snapshot(dir);
                    if pause
                        && r["status"]["mode"] == "paused"
                        && r["supervisorPid"].as_u64()
                            == std::fs::read_to_string(dir.join("supervisor.pid"))
                                .ok()
                                .and_then(|p| p.trim().parse().ok())
                    {
                        break;
                    }
                    if Instant::now() >= end {
                        return Err(io::Error::other("command not acknowledged"));
                    }
                    thread::sleep(Duration::from_millis(150));
                }
            }
        }
        "resume" => {
            clear(&dir.join(PAUSE))?;
            start(dir)?;
        }
        "preflight" => {
            app.preflight().map_err(io::Error::other)?;
            return Ok(json!({"validated":true,"owner":app.owner(),"tunnel":app.tunnel()}));
        }
        "status" => {}
        _ => {
            return Err(io::Error::other(
                "use start, run, foreground, pause, resume, status, stop or preflight",
            ));
        }
    }
    Ok(json!({"running":singleton(dir)?.is_none(),"paused":paused(dir),"last":snapshot(dir)}))
}

fn entry() -> io::Result<()> {
    windows::isolate_stdio();
    let exe = env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("invalid executable path"))?;
    let app = Installation::at(dir.to_path_buf()).map_err(io::Error::other)?;
    let arg = env::args().nth(1).unwrap_or_else(|| "status".into());
    if arg == "run" {
        return watch(&app, Lifetime::Independent);
    }
    if arg == "foreground" {
        return watch(&app, Lifetime::Foreground);
    }
    let answer = control(&app, &arg)?;
    let _ = writeln!(io::stdout(), "{answer}");
    Ok(())
}

pub fn run() -> ExitCode {
    match entry() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "Supervisor error - {e}");
            ExitCode::FAILURE
        }
    }
}
