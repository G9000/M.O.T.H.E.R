//! Launch the real CLI against owner-private synthetic stores, with no browser invocation.
#[path = "garden_open/database_viewer.rs"]
mod database_viewer;
#[cfg(windows)]
#[path = "garden_open/recovery.rs"]
mod recovery;

use mother::{config::read_json, garden::store::GardenStore};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(15);
#[cfg(windows)]
const WRAPPED_GARDEN_HOME: &str = "MOTHER_TEST_WRAPPED_GARDEN_HOME";
const LAUNCH_WAIT: Duration = Duration::from_secs(45);

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct DetachedOwner(u32);

impl Drop for DetachedOwner {
    fn drop(&mut self) {
        let pid = self.0.to_string();
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("taskkill.exe");
            command.args(["/F", "/PID"]);
            command
        };
        #[cfg(unix)]
        let mut command = {
            let mut command = Command::new("kill");
            command.arg("-KILL");
            command
        };
        let _ = command
            .arg(pid)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

struct Fixture {
    home: tempfile::TempDir,
    db: PathBuf,
    endpoint: PathBuf,
    workspace: String,
    generation: String,
}

impl Fixture {
    fn new() -> Self {
        #[cfg(target_os = "macos")]
        let temp_root = PathBuf::from("/tmp");
        #[cfg(not(target_os = "macos"))]
        let temp_root = std::env::temp_dir();
        let home = tempfile::Builder::new()
            .prefix("g-")
            .tempdir_in(std::fs::canonicalize(temp_root).unwrap())
            .unwrap();
        private_directory(home.path());
        Self {
            db: home.path().join("garden.redb"),
            endpoint: home.path().join("native-runtime").join("service.json"),
            workspace: Uuid::new_v4().to_string(),
            generation: Uuid::new_v4().to_string(),
            home,
        }
    }

    fn provision(&self, with_compat: bool) {
        let store = GardenStore::initialize(&self.db, &self.workspace, &self.generation).unwrap();
        if with_compat {
            store.v1_initialize("Synthetic launcher owner").unwrap();
        }
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mother"));
        command
            .arg("garden")
            .env("MOTHER_HOME", self.home.path())
            .env("MOTHER_MODEL_DIR", self.home.path().join("missing-model"))
            .env("MOTHER_SEMANTIC_INDEX", "off")
            .stdin(Stdio::null());
        command
    }

    fn launch(&self) -> Output {
        self.run(self.cli().args(["open", "--no-open"]))
    }

    fn launch_with_pipes(&self) -> (Output, Option<DetachedOwner>) {
        #[cfg(unix)]
        let mut launcher = {
            let mut command = self.cli();
            command.args(["open", "--no-open"]);
            command
        };
        #[cfg(windows)]
        let mut launcher = {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "launch_garden_with_inherited_stdio",
                    "--ignored",
                    "--quiet",
                    "--nocapture",
                ])
                .env(WRAPPED_GARDEN_HOME, self.home.path())
                .stdin(Stdio::null());
            command
        };
        let mut child = Process(
            launcher
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let stdout = read_pipe(child.0.stdout.take().unwrap());
        let stderr = read_pipe(child.0.stderr.take().unwrap());
        let deadline = Instant::now() + LAUNCH_WAIT;
        let first = loop {
            match stdout.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) if cfg!(unix) || line.starts_with(b"{") => break line,
                Ok(_) => (),
                Err(RecvTimeoutError::Disconnected) => break Vec::new(),
                Err(RecvTimeoutError::Timeout) => {
                    panic!("Garden launcher produced no stdout or EOF")
                }
            }
        };
        // Take responsibility for the synthetic process before checking EOF. A
        // leaked handle must fail the test even while that owner is alive.
        let owner = detached_owner(&first);
        let status = wait_for_launch(&mut child, deadline).expect("Garden launcher did not exit");
        let eof_deadline = Instant::now() + Duration::from_secs(5);
        let mut stdout = collect_pipe(stdout, first.clone(), eof_deadline, "stdout");
        if cfg!(windows) {
            stdout = first;
        }
        let stderr = collect_pipe(stderr, Vec::new(), eof_deadline, "stderr");
        (
            Output {
                status,
                stdout,
                stderr,
            },
            owner,
        )
    }

    fn run(&self, command: &mut Command) -> Output {
        let stdout = tempfile::NamedTempFile::new_in(self.home.path()).unwrap();
        let stderr = tempfile::NamedTempFile::new_in(self.home.path()).unwrap();
        let mut child = Process(
            command
                .stdout(stdout.reopen().unwrap())
                .stderr(stderr.reopen().unwrap())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + LAUNCH_WAIT;
        let status = wait_for_launch(&mut child, deadline).unwrap_or_else(|| {
            let stderr = std::fs::read(stderr.path()).unwrap();
            panic!(
                "Garden launcher timed out: {}",
                String::from_utf8_lossy(&stderr)
            );
        });
        Output {
            status,
            stdout: std::fs::read(stdout.path()).unwrap(),
            stderr: std::fs::read(stderr.path()).unwrap(),
        }
    }

    fn descriptor(&self) -> Value {
        read_json(&self.endpoint, 16_384).unwrap()
    }

    fn start_owner(&self, explore: bool) -> Process {
        self.start_interfaces(explore, false)
    }

    fn start_interfaces(&self, explore: bool, viewer: bool) -> Process {
        let runtime = self.endpoint.parent().unwrap();
        std::fs::create_dir(runtime).unwrap();
        private_directory(runtime);
        let mut command = self.cli();
        command
            .args(["service", "--db"])
            .arg(&self.db)
            .arg("--endpoint")
            .arg(&self.endpoint)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        if explore {
            command.arg("--explore");
        }
        if viewer {
            command.arg("--viewer");
        }
        let mut owner = Process(command.spawn().unwrap());
        let deadline = Instant::now() + WAIT;
        while !self.endpoint.is_file() {
            wait_for_owner(&mut owner, deadline);
        }
        for suffix in [explore.then_some("explorer"), viewer.then_some("viewer")]
            .into_iter()
            .flatten()
        {
            let descriptor = self.descriptor();
            let service_id = descriptor["serviceId"].as_str().unwrap();
            let sidecar = self
                .endpoint
                .with_added_extension(format!("{service_id}.{suffix}"));
            while !sidecar.is_file() {
                wait_for_owner(&mut owner, deadline);
            }
        }
        owner
    }
}

#[cfg(windows)]
#[test]
#[ignore = "Invoked by the cold-start test with its synthetic Garden"]
fn launch_garden_with_inherited_stdio() {
    let Some(home) = std::env::var_os(WRAPPED_GARDEN_HOME).map(PathBuf::from) else {
        return;
    };
    let result = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["garden", "open", "--no-open"])
        .env("MOTHER_HOME", &home)
        .env("MOTHER_MODEL_DIR", home.join("missing-model"))
        .env("MOTHER_SEMANTIC_INDEX", "off")
        .status()
        .unwrap();
    assert!(result.success());
}

fn wait_for_launch(child: &mut Process, deadline: Instant) -> Option<ExitStatus> {
    while Instant::now() < deadline {
        if let Some(status) = child.0.try_wait().unwrap() {
            return Some(status);
        }
        thread::sleep(Duration::from_millis(10));
    }
    None
}

fn read_pipe(pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut pipe = BufReader::new(pipe);
        loop {
            let mut line = Vec::new();
            if pipe.read_until(b'\n', &mut line).unwrap() == 0 || sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

fn collect_pipe(
    receiver: Receiver<Vec<u8>>,
    mut output: Vec<u8>,
    deadline: Instant,
    name: &str,
) -> Vec<u8> {
    loop {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => output.extend_from_slice(&line),
            Err(RecvTimeoutError::Disconnected) => return output,
            Err(RecvTimeoutError::Timeout) => {
                panic!("Garden launcher exited but a descendant kept {name} open")
            }
        }
    }
}

fn private_directory(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(_path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(windows)]
    {
        use windows_permissions::{
            LocalBox, SecurityDescriptor,
            constants::{SeObjectType, SecurityInformation},
        };
        let current = windows_permissions::utilities::current_process_sid().unwrap();
        let descriptor: LocalBox<SecurityDescriptor> =
            format!("D:P(A;OICI;FA;;;{current})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")
                .parse()
                .unwrap();
        windows_permissions::wrappers::SetNamedSecurityInfo(
            _path.as_os_str(),
            SeObjectType::SE_FILE_OBJECT,
            SecurityInformation::Dacl | SecurityInformation::ProtectedDacl,
            None,
            None,
            descriptor.dacl(),
            None,
        )
        .unwrap();
    }
}

fn wait_for_owner(owner: &mut Process, deadline: Instant) {
    assert!(
        owner.0.try_wait().unwrap().is_none(),
        "owner exited during startup"
    );
    assert!(Instant::now() < deadline, "owner startup timed out");
    thread::sleep(Duration::from_millis(10));
}

fn live_url(output: Output) -> url::Url {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["live"], true);
    assert_eq!(report["readOnly"], true);
    let url = url::Url::parse(report["url"].as_str().unwrap()).unwrap();
    assert_eq!(url.scheme(), "http");
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert!(url.fragment().is_some_and(|fragment| fragment.len() == 64));
    url
}

fn detached_owner(stdout: &[u8]) -> Option<DetachedOwner> {
    let value = serde_json::from_slice::<Value>(stdout).ok()?;
    let pid = u32::try_from(value["ownerPid"].as_u64()?).ok()?;
    (pid > 0).then_some(DetachedOwner(pid))
}

fn assert_explorer_responds(url: &url::Url) {
    let port = url.port().unwrap();
    let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), WAIT).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        stream,
        "POST /api/session HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\n\r\n",
        url.fragment().unwrap(),
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "));
}

#[test]
fn repeated_launches_reuse_the_running_explorer() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let _owner = fixture.start_owner(true);
    let descriptor = fixture.descriptor();
    let url = live_url(fixture.launch());
    assert_explorer_responds(&url);
    assert_eq!(live_url(fixture.launch()), url);
    assert_eq!(fixture.descriptor(), descriptor);
    assert_eq!(descriptor["workspaceId"], fixture.workspace);
    assert_eq!(descriptor["generation"], fixture.generation);
}

#[test]
fn first_launch_starts_the_explorer_for_the_existing_store() {
    let fixture = Fixture::new();
    fixture.provision(true);
    assert!(!fixture.endpoint.parent().unwrap().exists());
    let (output, owner) = fixture.launch_with_pipes();
    let url = live_url(output);
    assert!(owner.is_some());
    #[cfg(windows)]
    fixture.stop_recovery();
    assert_explorer_responds(&url);
    let descriptor = fixture.descriptor();
    assert_eq!(descriptor["workspaceId"], fixture.workspace);
    assert_eq!(descriptor["generation"], fixture.generation);
}

#[test]
fn simultaneous_launches_replace_a_stopped_owner_once() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let previous = fixture.start_owner(true);
    let previous_descriptor = fixture.descriptor();
    drop(previous);

    let [first, second] = thread::scope(|scope| {
        let first = scope.spawn(|| fixture.launch());
        let second = scope.spawn(|| fixture.launch());
        [first.join().unwrap(), second.join().unwrap()]
    });
    let owners: Vec<_> = [&first, &second]
        .into_iter()
        .filter_map(|output| detached_owner(&output.stdout))
        .collect();
    let url = live_url(first);
    assert_eq!(live_url(second), url);
    assert_eq!(owners.len(), 1);
    #[cfg(windows)]
    fixture.stop_recovery();
    assert_explorer_responds(&url);
    let descriptor = fixture.descriptor();
    assert_ne!(descriptor["serviceId"], previous_descriptor["serviceId"]);
    assert_eq!(descriptor["workspaceId"], fixture.workspace);
    assert_eq!(descriptor["generation"], fixture.generation);
    assert_eq!(live_url(fixture.launch()), url);
    assert_eq!(fixture.descriptor(), descriptor);
}

#[test]
fn explore_endpoint_refuses_the_address_of_a_stopped_owner() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let owner = fixture.start_owner(true);
    let explore = || {
        fixture.run(
            fixture
                .cli()
                .args(["explore", "--endpoint"])
                .arg(&fixture.endpoint),
        )
    };
    assert_explorer_responds(&live_url(explore()));

    drop(owner);
    let output = explore();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not running"));
}

#[test]
fn headless_owner_requires_an_explicit_explorer_restart() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let mut owner = fixture.start_owner(false);
    let descriptor = fixture.descriptor();
    let output = fixture.launch();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--explore"));
    assert_eq!(fixture.descriptor(), descriptor);
    assert!(owner.0.try_wait().unwrap().is_none());
}

#[test]
fn live_endpoint_for_another_store_is_rejected() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let _owner = fixture.start_owner(true);
    let descriptor = fixture.descriptor();
    let other = Fixture::new();
    other.provision(true);
    let _other_owner = other.start_owner(true);
    let other_descriptor = other.descriptor();

    let output = fixture.run(
        fixture
            .cli()
            .args(["open", "--no-open", "--db"])
            .arg(&other.db)
            .arg("--endpoint")
            .arg(&fixture.endpoint),
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("WORKSPACE_MISMATCH"));
    assert_eq!(fixture.descriptor(), descriptor);
    assert_eq!(other.descriptor(), other_descriptor);
}

#[test]
fn legacy_explorer_reuses_default_layout_and_requires_a_binding_for_explicit_paths() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let _owner = fixture.start_owner(true);
    let descriptor = fixture.descriptor();
    let service_id = descriptor["serviceId"].as_str().unwrap();
    let binding = fixture
        .endpoint
        .with_added_extension(format!("{service_id}.explorer.database"));
    std::fs::remove_file(binding).unwrap();

    let output = fixture.run(
        fixture
            .cli()
            .args(["open", "--no-open", "--db"])
            .arg(&fixture.db)
            .arg("--endpoint")
            .arg(&fixture.endpoint),
    );
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("WORKSPACE_UNVERIFIED"));
    assert!(stderr.contains("garden explore --endpoint"));
    assert_explorer_responds(&live_url(fixture.launch()));
    assert_eq!(fixture.descriptor(), descriptor);
}

#[test]
fn missing_setup_reports_provisioning_without_creating_a_store() {
    let fixture = Fixture::new();
    let output = fixture.launch();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MOTHER_HOME"));
    assert!(stderr.contains("docs/setup.md"));
    assert!(!fixture.db.exists());
    assert!(!fixture.endpoint.exists());
}

#[cfg(unix)]
#[test]
fn browser_launch_failure_leaves_a_working_private_url() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let _owner = fixture.start_owner(true);
    // Avoid invoking a browser by setting PATH to a directory with no launch helper.
    let empty_path = fixture.home.path().join("empty-path");
    std::fs::create_dir(&empty_path).unwrap();
    let output = fixture.run(fixture.cli().arg("open").env("PATH", empty_path));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Open the link above"));
    assert_explorer_responds(&live_url(output));
}

#[test]
fn missing_persona_setup_reports_compat_initialization() {
    let fixture = Fixture::new();
    fixture.provision(false);
    let output = fixture.launch();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("compat-init"));
    assert!(!fixture.endpoint.exists());
    let store = GardenStore::open_active(&fixture.db).unwrap();
    assert!(!store.v1_initialized().unwrap());
}

#[test]
fn the_inbox_lists_from_the_running_owner_and_from_a_stopped_database() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let store = GardenStore::open_active(&fixture.db).unwrap();
    let auth = store
        .v1_grant(
            "synthetic-proposer",
            &["read".into(), "context:propose".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    store
        .v1_call(
            &auth,
            "mother_propose_memory",
            serde_json::json!({
                "workspaceId":fixture.workspace,"generation":fixture.generation,
                "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
                "source":"Synthetic chat","basis":"source",
                "record":{"kind":"memory","title":"Paper boats","content":"Synthetic","status":"active","basis":"source"}
            }),
        )
        .unwrap();
    drop(store);
    let first_title = |custom: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mother"));
        command
            .arg("inbox")
            .env("MOTHER_HOME", fixture.home.path())
            .stdin(Stdio::null());
        if custom {
            command.arg("--db").arg(&fixture.db);
            command.arg("--endpoint").arg(&fixture.endpoint);
        }
        let output = fixture.run(&mut command);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let list: Value = serde_json::from_slice(&output.stdout).unwrap();
        list["proposals"][0]["title"].clone()
    };
    assert_eq!(first_title(false), "Paper boats");
    let _owner = fixture.start_owner(true);
    assert_eq!(first_title(false), "Paper boats");
    assert_eq!(first_title(true), "Paper boats");
    // The stopped-database command names the live one instead of a storage error.
    let refused = fixture.run(fixture.cli().args(["v1-inbox", "--db"]).arg(&fixture.db));
    assert!(!refused.status.success());
    let reason = String::from_utf8_lossy(&refused.stderr);
    assert!(reason.contains("mother inbox"), "{reason}");
}
