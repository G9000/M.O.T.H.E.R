//! Launch the real CLI against owner-private synthetic stores, with no browser invocation.
use mother::{config::read_json, garden::store::GardenStore};
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(15);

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
        // macOS's per-user temporary directory can exceed its Unix socket path limit.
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
        self.cli().args(["open", "--no-open"]).output().unwrap()
    }

    fn descriptor(&self) -> Value {
        read_json(&self.endpoint, 16_384).unwrap()
    }

    fn start_owner(&self, explore: bool) -> Process {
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
        let mut owner = Process(command.spawn().unwrap());
        let deadline = Instant::now() + WAIT;
        while !self.endpoint.is_file() {
            wait_for_owner(&mut owner, deadline);
        }
        if explore {
            let descriptor = self.descriptor();
            let service_id = descriptor["serviceId"].as_str().unwrap();
            let sidecar = self
                .endpoint
                .with_added_extension(format!("{service_id}.explorer"));
            while !sidecar.is_file() {
                wait_for_owner(&mut owner, deadline);
            }
        }
        owner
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

fn detached_owner(output: &Output) -> Option<DetachedOwner> {
    let value = serde_json::from_slice::<Value>(&output.stdout).ok()?;
    let pid = u32::try_from(value["ownerPid"].as_u64()?).ok()?;
    (pid > 0).then_some(DetachedOwner(pid))
}

fn assert_explorer_responds(url: &url::Url) {
    let port = url.port().unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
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
    let output = fixture.launch();
    let owner = detached_owner(&output);
    let url = live_url(output);
    assert!(owner.is_some());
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
        .filter_map(detached_owner)
        .collect();
    let url = live_url(first);
    assert_eq!(live_url(second), url);
    assert_eq!(owners.len(), 1);
    assert_explorer_responds(&url);
    let descriptor = fixture.descriptor();
    assert_ne!(descriptor["serviceId"], previous_descriptor["serviceId"]);
    assert_eq!(descriptor["workspaceId"], fixture.workspace);
    assert_eq!(descriptor["generation"], fixture.generation);
    assert_eq!(live_url(fixture.launch()), url);
    assert_eq!(fixture.descriptor(), descriptor);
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

    let output = fixture
        .cli()
        .args(["open", "--no-open", "--db"])
        .arg(&other.db)
        .arg("--endpoint")
        .arg(&fixture.endpoint)
        .output()
        .unwrap();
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

    let output = fixture
        .cli()
        .args(["open", "--no-open", "--db"])
        .arg(&fixture.db)
        .arg("--endpoint")
        .arg(&fixture.endpoint)
        .output()
        .unwrap();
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
    let output = fixture
        .cli()
        .arg("open")
        .env("PATH", empty_path)
        .output()
        .unwrap();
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
