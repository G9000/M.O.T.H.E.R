use crate::heartbeat::{OWNER_PAUSE, pause_target};
use crate::policy::{Action, Health, Policy, Pulse, State};
use crate::runtime::{Garden, Installation, Observation, Owner};
use crate::windows;
use serde_json::{Value, json};
use std::{
    env, fs,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    process::{self, ExitCode},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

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

pub(crate) fn singleton(dir: &Path) -> io::Result<Option<File>> {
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

fn interrupted(dir: &Path) -> bool {
    paused(dir) || dir.join(STOP).try_exists().unwrap_or(true)
}

struct Watchdog {
    owner: Owner,
    pipe: windows::OwnerPipe,
    health: Health,
}

impl Watchdog {
    fn attach(owner: Owner) -> io::Result<Self> {
        let pipe = windows::OwnerPipe::connect(owner.pid, &owner.image, &owner.pipe)?;
        Ok(Self {
            owner,
            pipe,
            health: Health::default(),
        })
    }

    fn check(&mut self, app: &Installation, owner: &mut Observation) -> io::Result<&'static str> {
        let pulse = self.pipe.pulse()?;
        let expired = self.health.observe(Instant::now(), pulse);
        if !self.health.stalled() {
            return Ok(if pulse == Pulse::Progress {
                "healthy"
            } else {
                "checking"
            });
        }
        *owner = Observation {
            state: State::Uncertain,
            detail: if pulse == Pulse::Busy {
                "workers-stalled"
            } else {
                "heartbeat-missing"
            },
            pid: Some(self.owner.pid),
        };
        if !expired {
            return Ok("waiting-for-progress");
        }
        let cancelled =
            || app.managed_owner().as_ref() != Some(&self.owner) || interrupted(&app.dir);
        if cancelled() {
            self.health = Health::default();
            return Ok("cancelled");
        }
        let stopped = self
            .pipe
            .stop_if_stalled(&self.owner.image, pulse, cancelled)?;
        self.health = Health::default();
        Ok(if stopped {
            "frozen-owner-stopped"
        } else {
            "cancelled"
        })
    }
}

#[derive(Default)]
struct Monitor {
    session_bound: bool,
    policy: Policy,
    cached: Option<(Instant, Observation)>,
    last: Option<Value>,
    written: Option<Instant>,
    watchdog: Option<Watchdog>,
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
        let snapshot = json!({
            "updatedAtUnix": now(), "supervisorPid": process::id(),
            "sessionBound": self.session_bound, "status": state
        });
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

    fn progress(&mut self, app: &Installation, owner: &mut Observation) -> &'static str {
        let Some(target) = app.managed_owner() else {
            self.watchdog = None;
            return "unavailable";
        };
        if self.watchdog.as_ref().is_none_or(|w| w.owner != target) {
            self.watchdog = Watchdog::attach(target).ok();
        }
        let Some(watchdog) = &mut self.watchdog else {
            return "unavailable";
        };
        match watchdog.check(app, owner) {
            Ok(state) => state,
            Err(_) => {
                self.watchdog = None;
                "probe-failed"
            }
        }
    }

    fn tick(&mut self, app: &Installation) {
        let dir = &app.dir;
        if paused(dir) {
            self.cached = None;
            self.watchdog = None;
            self.policy = Policy::default();
            self.publish(dir, json!({"mode":"paused"}));
            return;
        }
        let mut owner = app.owner();
        let watchdog = self.progress(app, &mut owner);
        let tunnel = if owner.state == State::Ready {
            self.tunnel(app, Instant::now())
        } else {
            self.cached = None;
            Observation::uncertain("waiting-for-owner")
        };
        let action = self
            .policy
            .decide(Instant::now(), owner.state, tunnel.state);
        if interrupted(dir) {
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
        self.publish(
            dir,
            json!({
                "mode": "watching", "owner": owner, "tunnel": tunnel, "watchdog": watchdog,
                "event": result.unwrap_or_else(|e| e)
            }),
        );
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
    let session_bound = windows::session_bound()?;
    if matches!(mode, Lifetime::Independent) && session_bound && app.garden.is_none() {
        let _ = log(
            dir,
            &json!({"updatedAtUnix":now(),"event":"session-bound-launch-refused"}),
        );
        return Err(io::Error::other("use the independent start command"));
    }
    clear(&dir.join(STOP))?;
    fs::write(dir.join("supervisor.pid"), process::id().to_string())?;
    let mut monitor = Monitor {
        session_bound,
        ..Monitor::default()
    };
    if matches!(mode, Lifetime::Independent) {
        crate::tray::attach(app);
    }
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

fn start(app: &Installation) -> io::Result<()> {
    let dir = &app.dir;
    if singleton(dir)?.is_none() {
        return Ok(());
    }
    let exe = env::current_exe()?;
    let args: &[&str] = if app.garden.is_some() {
        &["garden", "recovery", "run"]
    } else {
        &["run"]
    };
    let spawn =
        |independent| mother_windows_stdio::spawn_watcher(exe.as_os_str(), args, dir, independent);
    let bound = windows::session_bound()?;
    let child = match spawn(bound) {
        Err(error)
            if app.garden.is_some() && bound && error.kind() == io::ErrorKind::PermissionDenied =>
        {
            // A restricted parent can still supervise its own Garden for the lifetime of the job.
            let child = spawn(false)?;
            eprintln!(
                "Windows limited Garden recovery to the current job. Open the installed Garden from the desktop for independent recovery."
            );
            child
        }
        result => result?,
    };
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(75));
        if child.try_wait()?.is_some() {
            if singleton(dir)?.is_none() {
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

pub(crate) fn snapshot(dir: &Path) -> Value {
    crate::runtime::json_file(&dir.join(REPORT)).unwrap_or(Value::Null)
}

fn pause_owner(app: &Installation) -> io::Result<()> {
    let changed = || io::Error::other("cannot verify a managed owner");
    let target = app.managed_owner().ok_or_else(changed)?;
    let id = app
        .service_id()
        .map_err(io::Error::other)?
        .ok_or_else(changed)?;
    let endpoint = app.dir.join("service.json");
    if app.owner().pid != Some(target.pid)
        || crate::heartbeat::pipe_name(&endpoint, &id)? != target.pipe
    {
        return Err(changed());
    }
    let already_paused = app.dir.join(PAUSE).try_exists()?;
    let result = control(app, "pause").and_then(|_| drain_owner(app, &target, &id));
    if result.is_err() && !already_paused {
        // A failed pause must not strand an otherwise supervised Garden.
        clear(&app.dir.join(PAUSE))?;
        let _ = clear(&app.dir.join(OWNER_PAUSE));
    }
    result
}

fn drain_owner(app: &Installation, target: &Owner, id: &str) -> io::Result<()> {
    // Retain the verified kernel handle. Reopening a PID during teardown can fail or find a successor.
    let process = windows::observe(target.pid, &target.image)?;
    if app.managed_owner().as_ref() != Some(target) || !app.dir.join(PAUSE).is_file() {
        return Err(io::Error::other("managed owner changed before pause"));
    }
    let path = app.dir.join(OWNER_PAUSE);
    clear(&path)?;
    let mut request = File::create_new(path)?;
    request.write_all(pause_target(id, target.pid).as_bytes())?;
    request.sync_all()?;
    drop(request);
    let deadline = Instant::now() + Duration::from_secs(45);
    while windows::alive(&process)? {
        if Instant::now() >= deadline || !app.dir.join(PAUSE).is_file() {
            return Err(io::Error::other("owner shutdown was not confirmed"));
        }
        thread::sleep(Duration::from_millis(100));
    }
    if app.dir.join("service.json").try_exists()? {
        return Err(io::Error::other("owner shutdown could not be verified"));
    }
    Ok(())
}

pub(crate) fn control(app: &Installation, verb: &str) -> io::Result<Value> {
    let dir = &app.dir;
    match verb {
        "start" => start(app)?,
        "pause-owner" => pause_owner(app)?,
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
            start(app)?;
            clear(&dir.join(OWNER_PAUSE))?;
            clear(&dir.join(PAUSE))?;
        }
        "preflight" => {
            app.preflight().map_err(io::Error::other)?;
            return Ok(json!({"validated":true,"owner":app.owner(),"tunnel":app.tunnel()}));
        }
        "status" => {}
        _ => {
            return Err(io::Error::other(
                "use start, run, foreground, pause, pause-owner, resume, status, stop or preflight",
            ));
        }
    }
    Ok(json!({"running":singleton(dir)?.is_none(),"paused":paused(dir),"last":snapshot(dir)}))
}

/// Control the same per-home watcher from the native Garden launcher.
pub fn garden(dir: &Path, action: &str, restart: fn(&Path) -> io::Result<()>) -> io::Result<Value> {
    let mut app = Installation::at(dir.to_owned()).map_err(io::Error::other)?;
    app.garden = Some(Garden {
        executable: env::current_exe()?,
        restart,
    });
    if action == "tray" {
        crate::tray::attach(&app);
        return Ok(Value::Null);
    }
    if action == "run" {
        windows::isolate_stdio();
        watch(&app, Lifetime::Independent)?;
        return Ok(Value::Null);
    }
    control(&app, action)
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
