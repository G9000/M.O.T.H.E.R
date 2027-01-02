//! Private local endpoint ownership and transport-independent native tool dispatch.
use super::protocol::{self, Connection, Hello, OwnerProof, Request, Response};
use crate::{
    contracts::{Auth, hex_digest, valid_client},
    error::{Error, Result},
    garden::{
        config::domain_error,
        contracts::{GardenErrorCode, GardenRequest, GardenTool},
        store::GardenStore,
        v1_search::NativeSearch,
    },
    recall_profiles::{ContextRefresh, RecallProfiles},
};
use chrono::{DateTime, Utc};
use fs2::FileExt;
use interprocess::local_socket::{
    Listener, ListenerNonblockingMode, ListenerOptions,
    traits::{Listener as _, Stream as _},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
use subtle::ConstantTimeEq;
use uuid::Uuid;

const GRAPH_TOOLS: [&str; 7] = [
    "mother_garden_get",
    "mother_garden_query",
    "mother_garden_apply",
    "mother_garden_propose",
    "mother_garden_get_proposal",
    "mother_garden_get_receipt",
    "mother_garden_changes",
];

/// An explicit credential bound to a workspace generation and local service descriptor.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceClientConfig {
    pub version: u32,
    pub backend: String,
    pub endpoint_path: PathBuf,
    pub workspace_id: String,
    pub generation: String,
    pub client_id: String,
    pub token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
}
impl std::fmt::Debug for ServiceClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceClientConfig")
            .field("endpoint_path", &self.endpoint_path)
            .field("workspace_id", &self.workspace_id)
            .field("generation", &self.generation)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}
impl ServiceClientConfig {
    /// Reject implicit backends, relative endpoints and malformed owner-issued credentials.
    /// # Errors
    /// Returns invalid input without opening a database or connecting to an endpoint.
    pub fn validate(&self) -> Result<()> {
        if self.version != 3
            || self.backend != "garden_service"
            || !self.endpoint_path.is_absolute()
            || !valid_client(&self.client_id)
            || !hex_digest(&self.token)
            || Uuid::parse_str(&self.workspace_id).is_err()
            || Uuid::parse_str(&self.generation).is_err()
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn auth(&self) -> Auth {
        Auth {
            client_id: self.client_id.clone(),
            token: self.token.clone(),
            conversation_id: self.conversation_id.clone(),
        }
    }
}

/// Read strict bounded service credentials without touching database state.
/// # Errors
/// Rejects unsupported versions, unknown fields and malformed explicit credentials.
pub fn load_service_config(path: &Path) -> Result<ServiceClientConfig> {
    let value = crate::config::read_json(path, 16_384)?;
    let config: ServiceClientConfig = serde_json::from_value(value)?;
    config.validate()?;
    Ok(config)
}

/// Public endpoint identity; this descriptor never contains tokens or database paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceInfo {
    pub version: u32,
    pub service_id: String,
    pub address: String,
    pub workspace_id: String,
    pub generation: String,
    pub v1_available: bool,
}

/// Workers that read, dispatch and answer authenticated requests. Their queue holds
/// twice as many connections; past that, a client is told the owner is busy.
const READ_WORKERS: usize = 4;

fn busy() -> Error {
    Error::domain("OWNER_BUSY", "The owner service is busy; retry shortly.")
}

fn invalid() -> Error {
    Error::domain("INVALID_INPUT", "Invalid local service input.")
}
fn unavailable() -> Error {
    Error::domain(
        "STORE_UNAVAILABLE",
        "Local service is unavailable; reconcile an uncertain operation using its original UUID.",
    )
}

fn private_parent(path: &Path) -> Result<&Path> {
    if !path.is_absolute() {
        return Err(invalid());
    }
    let parent = path.parent().ok_or_else(invalid)?;
    crate::private_paths::owner_directory(parent)?;
    let metadata = fs::symlink_metadata(parent)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::domain(
                "FORBIDDEN",
                "Local service directory must be owner-private.",
            ));
        }
    }
    Ok(parent)
}

fn descriptor(path: &Path) -> Result<ServiceInfo> {
    let parent = private_parent(path)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(invalid());
    }
    let info: ServiceInfo = serde_json::from_value(crate::config::read_json(path, 16_384)?)?;
    if info.version != 1
        || Uuid::parse_str(&info.service_id).is_err()
        || Uuid::parse_str(&info.workspace_id).is_err()
        || Uuid::parse_str(&info.generation).is_err()
    {
        return Err(invalid());
    }
    let valid_address = info.address == address(parent, &info.service_id)?;
    #[cfg(unix)]
    let valid_address = valid_address
        || unix_address(parent, &format!(".mother-{}.sock", info.service_id))
            .is_ok_and(|legacy| info.address == legacy);
    if !valid_address {
        return Err(invalid());
    }
    Ok(info)
}

fn address(parent: &Path, service_id: &str) -> Result<String> {
    #[cfg(windows)]
    {
        let _ = parent;
        Ok(format!("mother-garden-{service_id}"))
    }
    #[cfg(unix)]
    {
        use sha2::{Digest, Sha256};
        let digest = format!("{:x}", Sha256::digest(service_id.as_bytes()));
        unix_address(parent, &format!(".m-{}", &digest[..24]))
    }
}

#[cfg(unix)]
fn unix_address(parent: &Path, filename: &str) -> Result<String> {
    let path = parent.join(filename);
    let address = path.to_str().ok_or_else(invalid)?;
    std::os::unix::net::SocketAddr::from_pathname(address).map_err(|_| {
        Error::domain(
            "INVALID_INPUT",
            "Local service socket path exceeds platform capacity; choose a shorter owner-private directory.",
        )
    })?;
    Ok(address.to_owned())
}

fn socket_name(address: &str) -> io::Result<interprocess::local_socket::Name<'_>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        address.to_ns_name::<GenericNamespaced>()
    }
    #[cfg(unix)]
    {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        address.to_fs_name::<GenericFilePath>()
    }
}

fn connect(info: &ServiceInfo) -> Result<Connection> {
    #[cfg(windows)]
    let stream = {
        use interprocess::{
            ConnectWaitMode,
            local_socket::Stream,
            os::windows::named_pipe::{DuplexPipeStream, pipe_mode::Bytes},
        };
        let pipe = DuplexPipeStream::<Bytes>::connect_by_path_with_wait_mode(
            format!(r"\\.\pipe\{}", info.address),
            ConnectWaitMode::Timeout(protocol::IO_TIMEOUT),
        )
        .map_err(|error| {
            Error::domain(
                "STORE_UNAVAILABLE",
                format!("Local pipe connect failed: {error}"),
            )
        })?;
        Stream::NamedPipe(pipe.into())
    };
    #[cfg(unix)]
    let stream = {
        use interprocess::{ConnectWaitMode, local_socket::ConnectOptions};
        ConnectOptions::new()
            .name(socket_name(&info.address)?)
            .wait_mode(ConnectWaitMode::Timeout(protocol::IO_TIMEOUT))
            .nonblocking_stream(true)
            .connect_sync()
            .map_err(|_| unavailable())?
    };
    stream.set_nonblocking(true).map_err(|error| {
        Error::domain(
            "STORE_UNAVAILABLE",
            format!("Local nonblocking setup failed: {error}"),
        )
    })?;
    Ok(Connection(stream))
}

fn bind_identity(info: &ServiceInfo, config: &ServiceClientConfig) -> Result<()> {
    if info.workspace_id != config.workspace_id {
        return Err(Error::domain(
            "WORKSPACE_MISMATCH",
            "Configured workspace does not match the service.",
        ));
    }
    if info.generation != config.generation {
        return Err(Error::domain(
            "GENERATION_MISMATCH",
            "Configured generation does not match the service.",
        ));
    }
    Ok(())
}

/// A bounded client that never opens the database or starts another owner process.
#[derive(Debug, Clone)]
pub struct LocalClient {
    config: ServiceClientConfig,
    info: ServiceInfo,
}
impl LocalClient {
    /// Read the private descriptor and authenticate against current service authority.
    /// # Errors
    /// Rejects a stale workspace generation, invalid credential or unavailable owner.
    pub fn new(config: ServiceClientConfig) -> Result<Self> {
        Self::connect_with_capabilities(config).map(|(client, _)| client)
    }
    /// Connect once and return the capabilities authenticated by that exact owner.
    /// # Errors
    /// Rejects a stale workspace generation, invalid credential or unavailable owner.
    pub fn connect_with_capabilities(config: ServiceClientConfig) -> Result<(Self, Value)> {
        config.validate()?;
        let info = descriptor(&config.endpoint_path)?;
        bind_identity(&info, &config)?;
        Self::authenticate(config, info)
    }
    fn authenticate(config: ServiceClientConfig, info: ServiceInfo) -> Result<(Self, Value)> {
        let client = Self { config, info };
        let capabilities = client.call_at(&client.info, "mother_get_capabilities", &json!({}))?;
        Ok((client, capabilities))
    }
    /// Authenticate a replacement owner before using its capabilities. A matching
    /// descriptor needs no handshake here. Each subsequent call still checks authority.
    /// # Errors
    /// Rejects inaccessible endpoints, changed workspaces or generations, and invalid grants.
    pub fn reconnect_if_changed(&self) -> Result<Option<(Self, Value)>> {
        let info = descriptor(&self.config.endpoint_path)?;
        bind_identity(&info, &self.config)?;
        if info.service_id == self.info.service_id {
            return Ok(None);
        }
        Self::authenticate(self.config.clone(), info).map(Some)
    }
    /// Return the validated initial public endpoint identity.
    pub fn info(&self) -> &ServiceInfo {
        &self.info
    }
    /// Return the configured identity with redacted debug formatting.
    pub fn config(&self) -> &ServiceClientConfig {
        &self.config
    }
    /// Make exactly one domain request without retrying an uncertain mutation.
    /// # Errors
    /// Transport loss leaves writes unconfirmed; preserve the original operation UUID.
    pub fn call(&self, name: &str, arguments: &Value) -> Result<Value> {
        self.call_checked(name, arguments, None)
    }
    /// Keep a capability-dependent request on the exact owner instance whose version was checked.
    pub fn call_on_original_instance(&self, name: &str, arguments: &Value) -> Result<Value> {
        self.call_checked(name, arguments, Some(&self.info.service_id))
    }
    fn call_checked(&self, name: &str, arguments: &Value, instance: Option<&str>) -> Result<Value> {
        let info = descriptor(&self.config.endpoint_path)?;
        bind_identity(&info, &self.config)?;
        if instance.is_some_and(|expected| expected != info.service_id) {
            return Err(Error::domain(
                "OWNER_CHANGED",
                "The owner service restarted. Reopen the connection to check its current capabilities.",
            ));
        }
        self.call_at(&info, name, arguments)
    }
    fn call_at(&self, info: &ServiceInfo, name: &str, arguments: &Value) -> Result<Value> {
        let request = Request {
            version: 1,
            service_id: info.service_id.clone(),
            workspace_id: self.config.workspace_id.clone(),
            generation: self.config.generation.clone(),
            auth: self.config.auth(),
            method: name.to_owned(),
            arguments: arguments.clone(),
        };
        let mut stream = connect(info)?;
        let hello = Hello {
            version: 1,
            client_id: self.config.client_id.clone(),
            challenge: Uuid::new_v4().to_string(),
            service_id: info.service_id.clone(),
            workspace_id: info.workspace_id.clone(),
            generation: info.generation.clone(),
            address: info.address.clone(),
        };
        protocol::write_frame(&mut stream.0, &hello)?;
        let owner_proof: OwnerProof =
            protocol::read_frame_with_timeout(&mut stream.0, std::time::Duration::from_secs(2))
                .map_err(|error| {
                    // A silent owner is busy; anything it does send must still prove it.
                    if protocol::is_deadline(&error) {
                        busy()
                    } else {
                        Error::domain(
                            "UNAUTHORIZED",
                            format!("Local service owner proof read failed: {error}"),
                        )
                    }
                })?;
        let expected = crate::garden::store::service_auth::proof_mac(
            &crate::contracts::hash(&self.config.token),
            &hello.context()?,
        )
        .map_err(domain_error)?;
        if !matches!(owner_proof, OwnerProof::Proof { version: 1, mac } if bool::from(expected.ct_eq(&mac)))
        {
            return Err(Error::domain(
                "UNAUTHORIZED",
                "Local service owner proof failed.",
            ));
        }
        // The credential is transferred only after this fresh challenge authenticates the owner.
        protocol::write_frame(&mut stream.0, &request)?;
        let response: Response =
            protocol::read_frame_with_timeout(&mut stream.0, std::time::Duration::from_secs(30))?;
        let _ = protocol::acknowledge(&mut stream.0);
        response.into_result()
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct BridgeObservation {
    #[serde(skip_serializing_if = "Option::is_none")]
    last_host_request_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_record_read_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_read: Option<ReadObservation>,
    #[serde(skip)]
    context_refresh: Option<ContextRefresh>,
}

#[derive(Debug, Serialize)]
struct ReadObservation {
    at: DateTime<Utc>,
    outcome: String,
}

/// Service-lifetime bridge observations, accessible to the in-process owner UI.
#[derive(Debug)]
pub struct BridgeActivity {
    observed_since: DateTime<Utc>,
    credentials: Mutex<HashMap<String, BridgeObservation>>,
    executable: Mutex<Option<File>>,
    binary_sha256: OnceLock<Option<String>>,
    recall_profiles: RecallProfiles,
    workspace_id: String,
}

impl Default for BridgeActivity {
    fn default() -> Self {
        Self {
            observed_since: Utc::now(),
            credentials: Mutex::default(),
            executable: Mutex::new(open_owner_executable().ok()),
            binary_sha256: OnceLock::new(),
            recall_profiles: RecallProfiles::default(),
            workspace_id: String::new(),
        }
    }
}

impl BridgeActivity {
    /// Join current grants with selected fields for the authenticated owner view.
    pub fn trust_overview(&self, store: &GardenStore) -> Result<Value> {
        let binary_sha256 = self.binary_sha256.get_or_init(|| {
            let mut executable = self.executable.lock().ok()?.take()?;
            let mut digest = Sha256::new();
            io::copy(&mut executable, &mut digest).ok()?;
            Some(format!("{:x}", digest.finalize()))
        });
        let mut overview = store.trust_overview_with_activity(|hash| {
            let credentials = self.credentials.lock().map_err(|_| unavailable())?;
            Ok(credentials
                .get(hash)
                .map_or((None, None, None), |observation| {
                    (
                        observation.last_host_request_at,
                        observation.last_record_read_at,
                        observation.context_refresh.clone(),
                    )
                }))
        })?;
        overview["observedSince"] = json!(self.observed_since);
        overview["recallProfiles"] = json!(self.recall_profiles.names(&self.workspace_id));
        overview["build"] = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "revision": Some(env!("MOTHER_BUILD_REVISION")).filter(|value| !value.is_empty()),
            "binarySha256": binary_sha256,
        });
        Ok(overview)
    }

    /// Preview a specific current grant without recording host activity.
    pub fn preview_recall(&self, store: &GardenStore, request: &Value) -> Result<Value> {
        crate::contracts::strict(
            request,
            &["action", "clientId", "query", "profile", "conversationId"],
        )?;
        let client = request["clientId"]
            .as_str()
            .filter(|id| valid_client(id))
            .ok_or_else(|| Error::domain("INVALID_INPUT", "A valid app clientId is required."))?;
        let mut args = serde_json::Map::new();
        if let Some(query) = request.get("query") {
            args.insert("query".into(), query.clone());
        }
        if let Some(profile) = request.get("profile") {
            args.insert("profile".into(), profile.clone());
        }
        if let Some(conversation) = request.get("conversationId") {
            args.insert("conversationId".into(), conversation.clone());
        }
        store.v1_owner_context(client, args, &self.recall_profiles, |hash| {
            let credentials = self.credentials.lock().map_err(|_| unavailable())?;
            Ok(credentials
                .get(hash)
                .and_then(|entry| entry.context_refresh.clone()))
        })
    }
}

fn open_owner_executable() -> io::Result<File> {
    #[cfg(target_os = "linux")]
    let path = PathBuf::from("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let path = std::env::current_exe()?;
    File::open(path)
}

/// One local process retaining the native database and an exclusive owner lease.
#[derive(Debug)]
pub struct LocalService {
    #[cfg(windows)]
    supervised: bool,
    bridge_activity: Arc<BridgeActivity>,
    store: Arc<GardenStore>,
    listener: Listener,
    info: ServiceInfo,
    endpoint_path: PathBuf,
    database_path: PathBuf,
    _owner_lease: File,
    search: Arc<NativeSearch>,
}
impl LocalService {
    /// Check whether a native service, rather than a direct reader, holds this database.
    pub fn database_has_owner(database_path: &Path) -> Result<bool> {
        let lease_path =
            fs::canonicalize(database_path)?.with_added_extension("service-owner.lock");
        crate::private_paths::single_link(&lease_path)?;
        let lease = match OpenOptions::new().read(true).write(true).open(&lease_path) {
            Ok(lease) => lease,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        match FileExt::try_lock_exclusive(&lease) {
            Ok(()) => Ok(false),
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                Ok(true)
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Canonical database path used by this owner.
    pub fn database_path(&self) -> &Path {
        &self.database_path
    }

    /// Find the active owner advertised by an owner-private endpoint.
    pub fn running_info(endpoint_path: &Path) -> Result<Option<ServiceInfo>> {
        crate::config::check_private_output(endpoint_path)?;
        let info = match descriptor(endpoint_path) {
            Ok(info) => info,
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        Ok(connect(&info).is_ok().then_some(info))
    }

    /// Exclusively bind an existing native workspace to an owner-private descriptor.
    /// # Errors
    /// Rejects another database owner, unsafe paths and unrelated existing descriptors.
    pub fn bind(database_path: &Path, endpoint_path: &Path) -> Result<Self> {
        Self::bind_with_recall_profiles(
            database_path,
            endpoint_path,
            crate::recall_profiles::RecallProfiles::default(),
        )
    }

    /// Bind the local owner using an explicitly loaded recall profile policy.
    pub fn bind_with_recall_profiles(
        database_path: &Path,
        endpoint_path: &Path,
        recall_profiles: crate::recall_profiles::RecallProfiles,
    ) -> Result<Self> {
        crate::garden::migrate::check_destination(database_path)?;
        let parent = private_parent(endpoint_path)?;
        let service_id = Uuid::new_v4().to_string();
        let address = address(parent, &service_id)?;
        let canonical_db = fs::canonicalize(database_path)?;
        crate::private_paths::single_link(&canonical_db)?;
        let lease_path = canonical_db.with_added_extension("service-owner.lock");
        if let Ok(metadata) = fs::symlink_metadata(&lease_path)
            && (!metadata.is_file() || metadata.file_type().is_symlink())
        {
            return Err(invalid());
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let owner_lease = options.open(lease_path)?;
        owner_lease
            .try_lock_exclusive()
            .map_err(|_| unavailable())?;
        let store = GardenStore::open_active(&canonical_db)?;
        let workspace = store.owner_inbox_list().map_err(domain_error)?;
        let workspace = &workspace["workspace"];
        let info = ServiceInfo {
            version: 1,
            address,
            service_id,
            workspace_id: workspace["id"].as_str().ok_or_else(unavailable)?.to_owned(),
            generation: workspace["generation"]
                .as_str()
                .ok_or_else(unavailable)?
                .to_owned(),
            v1_available: store.v1_initialized()?,
        };
        if endpoint_path.try_exists()? {
            let previous = descriptor(endpoint_path)?;
            if previous.workspace_id != info.workspace_id || previous.generation != info.generation
            {
                return Err(Error::domain(
                    "CONFLICT",
                    "Existing endpoint belongs to a different workspace generation.",
                ));
            }
            if connect(&previous).is_ok() {
                return Err(Error::domain(
                    "CONFLICT",
                    "Existing endpoint still has a local owner.",
                ));
            }
            // The database-specific owner lease has been acquired before replacing this descriptor.
            fs::remove_file(endpoint_path)?;
        }
        let listener = ListenerOptions::new()
            .name(socket_name(&info.address)?)
            .nonblocking(ListenerNonblockingMode::Both)
            .create_sync()?;
        let mut file = tempfile::Builder::new()
            .prefix(".mother-endpoint-")
            .tempfile_in(parent)?;
        file.write_all(&serde_json::to_vec(&info)?)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(endpoint_path)
            .map_err(|_| unavailable())?;
        Ok(Self {
            #[cfg(windows)]
            supervised: false,
            bridge_activity: Arc::new(BridgeActivity {
                workspace_id: info.workspace_id.clone(),
                recall_profiles,
                ..BridgeActivity::default()
            }),
            store: Arc::new(store),
            listener,
            info,
            endpoint_path: endpoint_path.to_owned(),
            database_path: canonical_db,
            _owner_lease: owner_lease,
            search: Arc::new(NativeSearch::from_environment()),
        })
    }
    /// Enable progress reporting only for a Windows owner launched under recovery.
    #[cfg(windows)]
    #[must_use]
    pub fn supervised(mut self) -> Self {
        self.supervised = true;
        self
    }
    /// Return the public descriptor, including native v1 availability.
    pub fn info(&self) -> &ServiceInfo {
        &self.info
    }

    /// Share the current observation window with the in-process owner UI.
    pub fn explorer_activity(&self) -> Arc<BridgeActivity> {
        Arc::clone(&self.bridge_activity)
    }
    /// Share the owner's local encoder and model lock with the in-process Garden.
    pub fn explorer_search(&self) -> Arc<NativeSearch> {
        Arc::clone(&self.search)
    }
    /// Access trusted owner operations inside this process; never expose this through IPC.
    pub fn store(&self) -> &GardenStore {
        &self.store
    }
    /// Locate private transfer staging for this workspace generation.
    pub fn attachment_root(&self) -> Result<PathBuf> {
        super::attachment::root(
            &self.database_path,
            &self.info.workspace_id,
            &self.info.generation,
        )
    }
    /// Lend the local Garden its trusted store within this owner process.
    pub fn explorer_store(&self) -> std::sync::Weak<GardenStore> {
        Arc::downgrade(&self.store)
    }
    /// Serve until this process is stopped by its owner.
    /// # Errors
    /// Reports listener failure; malformed and disconnected peers are isolated per request.
    pub fn run(self) -> Result<()> {
        self.serve_until(Arc::new(AtomicBool::new(false)))
    }
    /// Serve synthetic or embedded owners until their local stop flag becomes true.
    /// # Errors
    /// Returns listener failures; a slow peer delays the next accept by a fixed I/O deadline.
    pub fn serve_until(self, stopped: Arc<AtomicBool>) -> Result<()> {
        self.serve(&stopped)
    }
    /// Serve while retaining trusted owner access through this same database handle.
    /// # Errors
    /// Returns listener failures; the owner must keep this service alive until serving ends.
    pub fn serve(&self, stopped: &AtomicBool) -> Result<()> {
        let root = self.attachment_root()?;
        let finished = AtomicBool::new(false);
        thread::scope(|scope| {
            if background_indexing_enabled() {
                scope.spawn(|| self.index_in_background(stopped, &finished));
            }
            let served = self.accept_until(stopped, &root);
            finished.store(true, Ordering::Release);
            served
        })
    }
    /// Keep the shared semantic index current from canonical records, one record at a
    /// time, so retrieval quality never depends on clients repeating searches. Uses only
    /// the installed local model; with none, it stays idle and literal search is unchanged.
    fn index_in_background(&self, stopped: &AtomicBool, finished: &AtomicBool) {
        use std::time::{Duration, Instant};
        let done = || stopped.load(Ordering::Acquire) || finished.load(Ordering::Acquire);
        let pause = |wait: Duration| {
            let until = Instant::now() + wait;
            while !done() && Instant::now() < until {
                thread::sleep(Duration::from_millis(50));
            }
        };
        self.search.set_background(true);
        pause(Duration::from_secs(2));
        while !done() {
            match self.search.index_next(&self.store) {
                Ok(None) => pause(Duration::from_millis(250)),
                Ok(Some(report)) if report.indexed + report.failed > 0 => {
                    pause(Duration::from_millis(100))
                }
                Ok(Some(_)) => {
                    self.search.release_idle(MODEL_IDLE);
                    pause(Duration::from_secs(10))
                }
                Err(error) if error.code() == "MODEL_UNAVAILABLE" => {
                    pause(Duration::from_secs(600))
                }
                Err(error) => {
                    eprintln!("Semantic indexing paused ({})", error.code());
                    pause(Duration::from_secs(60))
                }
            }
        }
        self.search.set_background(false);
    }
    /// Accept connections and prove the owner on this thread, which is cheap, then hand
    /// each authenticated connection to a fixed pool of workers. Stopping drops the
    /// queue's sender, and the workers exit when it closes.
    fn accept_until(&self, stopped: &AtomicBool, root: &Path) -> Result<()> {
        let (sender, receiver) = mpsc::sync_channel::<(Connection, Hello)>(READ_WORKERS * 2);
        let receiver = Mutex::new(receiver);
        #[cfg(windows)]
        let completed = std::sync::atomic::AtomicUsize::new(0);
        #[cfg(windows)]
        let mut heartbeat = self.supervised.then(|| {
            mother_supervisor::OwnerHeartbeat::new(&self.endpoint_path, &self.info.service_id)
        });
        thread::scope(|scope| {
            for _ in 0..READ_WORKERS {
                scope.spawn(|| {
                    loop {
                        let next = receiver.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        match next {
                            Ok((stream, hello)) => {
                                self.answer(stream, hello);
                                #[cfg(windows)]
                                completed.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(_) => break,
                        }
                    }
                });
            }
            let served = (|| {
                let mut last_sweep = std::time::Instant::now();
                while !stopped.load(Ordering::Acquire) {
                    #[cfg(windows)]
                    if let Some(h) = &mut heartbeat {
                        h.poll(&completed, READ_WORKERS);
                        if h.pause_requested() {
                            break;
                        }
                    }
                    if last_sweep.elapsed() >= std::time::Duration::from_secs(60) {
                        if let Err(error) = super::attachment::sweep(&self.store, root) {
                            eprintln!("Attachment staging cleanup failed ({})", error.code());
                        }
                        last_sweep = std::time::Instant::now();
                    }
                    match self.listener.accept() {
                        Ok(stream) => {
                            let Some(greeted) = self.greet(Connection(stream)) else {
                                continue;
                            };
                            match sender.try_send(greeted) {
                                Ok(()) =>
                                {
                                    #[cfg(windows)]
                                    if let Some(h) = &mut heartbeat {
                                        h.dispatched();
                                    }
                                }
                                Err(mpsc::TrySendError::Full((stream, _))) => {
                                    Self::refuse_busy(stream)
                                }
                                Err(mpsc::TrySendError::Disconnected(_)) => {
                                    return Err(unavailable());
                                }
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(protocol::POLL_INTERVAL)
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => return Err(unavailable()),
                    }
                }
                Ok(())
            })();
            drop(sender);
            served
        })
    }
    /// Read `Hello` and answer with the owner proof. Returns the connection only when
    /// the owner proved itself, ready for the client's request.
    fn greet(&self, mut stream: Connection) -> Option<(Connection, Hello)> {
        let hello = protocol::read_frame::<Hello>(&mut stream.0).ok()?;
        let proof = match self.owner_proof(&hello) {
            Ok(mac) => OwnerProof::Proof { version: 1, mac },
            Err(_) => OwnerProof::Unauthorized,
        };
        let authenticated_owner = matches!(proof, OwnerProof::Proof { .. });
        protocol::write_frame(&mut stream.0, &proof).ok()?;
        if !authenticated_owner {
            let _ = protocol::read_acknowledgement(&mut stream.0);
            return None;
        }
        Some((stream, hello))
    }
    /// Every worker is busy and the queue is full: take the request and answer at once.
    fn refuse_busy(mut stream: Connection) {
        if protocol::read_frame::<Request>(&mut stream.0).is_err() {
            return;
        }
        let response = Response::from_result(Err(busy()));
        if protocol::write_frame(&mut stream.0, &response).is_ok() {
            let _ = protocol::read_acknowledgement(&mut stream.0);
        }
    }
    /// Read one authenticated request, dispatch it and write the response.
    fn answer(&self, mut stream: Connection, hello: Hello) {
        let request = match protocol::read_frame::<Request>(&mut stream.0) {
            Ok(request) => request,
            Err(_) => return,
        };
        if request.auth.client_id != hello.client_id
            || request.service_id != hello.service_id
            || request.workspace_id != hello.workspace_id
            || request.generation != hello.generation
        {
            return;
        }
        let response = Response::from_result(self.dispatch(request));
        if let Err(error) = protocol::write_frame(&mut stream.0, &response) {
            if error.code() == "LIMIT_EXCEEDED"
                && protocol::write_frame(&mut stream.0, &Response::from_result(Err(error))).is_ok()
            {
                let _ = protocol::read_acknowledgement(&mut stream.0);
            }
            return;
        }
        let _ = protocol::read_acknowledgement(&mut stream.0);
    }
    fn owner_proof(&self, hello: &Hello) -> Result<[u8; 32]> {
        crate::garden::migrate::check_destination(&self.database_path)?;
        if hello.version != 1
            || !valid_client(&hello.client_id)
            || Uuid::parse_str(&hello.challenge).is_err()
            || hello.service_id != self.info.service_id
            || hello.workspace_id != self.info.workspace_id
            || hello.generation != self.info.generation
            || hello.address != self.info.address
        {
            return Err(invalid());
        }
        self.store
            .local_service_proof(&hello.client_id, &hello.context()?)
            .map_err(domain_error)
    }
    fn dispatch(&self, request: Request) -> Result<Value> {
        crate::garden::migrate::check_destination(&self.database_path)?;
        if request.version != 1 {
            return Err(invalid());
        }
        if request.service_id != self.info.service_id {
            return Err(Error::domain(
                "RESTART_REQUIRED",
                "Local service owner changed.",
            ));
        }
        if request.workspace_id != self.info.workspace_id {
            return Err(Error::domain(
                "WORKSPACE_MISMATCH",
                "Configured workspace does not match the service.",
            ));
        }
        if request.generation != self.info.generation {
            return Err(Error::domain(
                "GENERATION_MISMATCH",
                "Configured generation does not match the service.",
            ));
        }
        let mut args = request.arguments;
        let bound_auth = request.auth.with_conversation(&mut args)?;
        let auth = &bound_auth;
        let (identity, graph_available) = match self.store.identity(auth) {
            Ok(identity) => (identity, true),
            Err(error) if error.code == GardenErrorCode::Forbidden && self.info.v1_available => {
                (self.store.v1_identity(auth)?, false)
            }
            Err(error) => return Err(domain_error(error)),
        };
        let name = request.method.as_str();
        if matches!(name, "local_bridge_activity" | "local_bridge_observe") {
            let key = crate::contracts::hash(&auth.token);
            if name == "local_bridge_activity" {
                crate::contracts::strict(&args, &[])?;
                let activity = self
                    .bridge_activity
                    .credentials
                    .lock()
                    .map_err(|_| unavailable())?;
                return activity
                    .get(&key)
                    .map_or_else(|| Ok(json!({})), |entry| Ok(serde_json::to_value(entry)?));
            }
            crate::contracts::strict(&args, &["event", "contextProfile"])?;
            let event = args["event"].as_str().ok_or_else(invalid)?;
            if !matches!(
                event,
                "connected" | "request" | "record" | "empty" | "failed" | "too_large"
            ) {
                return Err(invalid());
            }
            let refreshed_profile = args
                .get("contextProfile")
                .map(|profile| {
                    if !matches!(event, "record" | "empty") {
                        return Err(invalid());
                    }
                    self.store.v1_identity(auth)?;
                    if profile.is_null() {
                        return Ok(None);
                    }
                    let name = profile.as_str().ok_or_else(invalid)?;
                    self.bridge_activity
                        .recall_profiles
                        .pins(name, &self.info.workspace_id)?;
                    Ok(Some(name.to_owned()))
                })
                .transpose()?;
            let mut activity = self
                .bridge_activity
                .credentials
                .lock()
                .map_err(|_| unavailable())?;
            let entry = activity.entry(key).or_default();
            let now = Utc::now();
            entry.last_host_request_at = Some(now);
            if let Some(profile) = refreshed_profile {
                entry.context_refresh = Some(ContextRefresh { profile, at: now });
            }
            if !matches!(event, "connected" | "request") {
                entry.last_read = Some(ReadObservation {
                    at: now,
                    outcome: event.to_owned(),
                });
                if event == "record" {
                    entry.last_record_read_at = Some(now);
                }
            }
            return Ok(json!({}));
        }
        if super::attachment::is_tool(name) {
            self.store.require_unscoped_memory_path(auth)?;
            return super::attachment::dispatch(
                &self.store,
                auth,
                &self.attachment_root()?,
                name,
                &args,
            );
        }
        if name == "mother_get_capabilities" {
            if args.as_object().is_none_or(|object| !object.is_empty()) {
                return Err(invalid());
            }
            return Ok(json!({"version":1,"workspace":identity,
                "v1":{"available":self.info.v1_available,"contractVersion":1,"gardeningEvidenceReview":1,"projectResume":1,"momentLookup":1,"explicitReadBudget":1,"readOriginal":1},
                "bridgeObservations":1,"contextRefreshObservations":1,
                "garden":{"contractVersion":2,"available":graph_available,"status":"prototype",
                    "optionalVectorProfile":crate::search::embedding_profile(),
                    "vectorPreparation":"explicit_local_sdk_or_owner_cli",
                    "availableTools":if graph_available {GRAPH_TOOLS.as_slice()} else {&[]},
                    "capabilities":if graph_available {vec!["garden.entities.v2","garden.assertions.v2","garden.proposals.v2","garden.query.v2","garden.changes.v2"]} else {vec![]},
                    "definedCapabilities":["garden.entities.v2","garden.assertions.v2","garden.query.v2","garden.changes.v2","garden.proposals.v2"],
                    "definedTools":GRAPH_TOOLS,
                    "reason":if !graph_available {"native_context_only_current_grant"} else if self.info.v1_available {"native_v1_compatibility_with_independent_graph_authority"} else {"graph_only_prototype_without_v1_compatibility_or_migration"}}}))
            .map(|mut value| {
                value["v1"]["memoryControls"] = json!(1);
                if self.info.v1_available {
                    value["v1"]["memorySpaces"] = json!(1);
                    value["v1"]["memoryReflection"] = json!(1);
                    value["v1"]["memoryQuery"] = json!(1);value["v1"]["memoryTags"]=json!(1);
                    value["v1"]["memoryArchive"] = json!(1);
                    value["v1"]["memoryGardening"] = json!(1);
                    value["gardeningPolicy"]=self.store.gardening_policy(auth).unwrap_or_else(|e|json!({"error":e.code(),"automatic":false}));
                    value["v1"]["relationshipPreview"] = json!(self.store.can_prepare_relationship(auth));
                }
                if let Err(error) = self.store.require_unscoped_memory_path(auth) {
                    value["garden"]["available"] = json!(false);
                    value["garden"]["availableTools"] = json!([]);
                    value["garden"]["capabilities"] = json!([]);
                    value["garden"]["reason"] = json!(error.code());
                }
                value["v1"]["comparisonCorrectionReview"] = json!(1);
                value["v1"]["comparisonProposalKinds"] = json!(self.store.v1_comparison_kinds(auth).unwrap_or_default());
                value["mediaAttachmentBridge"] = super::attachment::capabilities(&self.store, auth);
                value["semanticIndex"] = self
                    .search
                    .index_status(&self.store, Some(auth))
                    .unwrap_or_else(|e| json!({"error":e.code()}));
                crate::recall_status::annotate_capabilities(&mut value);
                crate::garden::media_tools::add_capabilities(
                    &mut value,
                    &self.store.media_tools(auth).unwrap_or_default(),
                );
                value
            });
        }
        if name == crate::garden::media_tools::LIST_TOOL {
            self.store.require_unscoped_memory_path(auth)?;
            return self.store.media_list(auth, &args).map_err(domain_error);
        }
        if name == crate::garden::media_tools::GET_TOOL {
            self.store.require_unscoped_memory_path(auth)?;
            return self.store.media_get(auth, &args).map_err(domain_error);
        }
        if !GRAPH_TOOLS.contains(&name) {
            if !self.info.v1_available {
                return Err(invalid());
            }
            let catalog: Value =
                serde_json::from_str(include_str!("../../contracts/mcp-tools.json"))?;
            if !matches!(
                name,
                "mother_project_resume"
                    | "mother_mark_project_seen"
                    | "mother_find_moment"
                    | "mother_recall_memories"
                    | "mother_reflect"
                    | "mother_query"
                    | "mother_extract_memories"
                    | "mother_prepare_relationship"
                    | "mother_read_original"
                    | "mother_get_memory_controls"
            ) && !catalog
                .as_array()
                .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
            {
                return Err(invalid());
            }
            if name == "mother_search_context" {
                return self.search.search(&self.store, auth, args);
            }
            if name == "mother_query" {
                return self.search.query(&self.store, auth, args);
            }
            if name == "mother_get_context" {
                return self.search.context(
                    &self.store,
                    auth,
                    args,
                    &self.bridge_activity.recall_profiles,
                );
            }
            return self.store.v1_call(auth, name, args);
        }
        let tool = GardenTool::parse(name).map_err(domain_error)?;
        self.store.require_unscoped_memory_path(auth)?;
        let parsed = GardenRequest::parse(tool, &args).map_err(domain_error)?;
        match (tool, parsed) {
            (GardenTool::Get, GardenRequest::Get(request)) => {
                serde_json::to_value(self.store.get(auth, &request).map_err(domain_error)?)
            }
            (GardenTool::Query, GardenRequest::Query(request)) => {
                serde_json::to_value(self.store.query(auth, &request).map_err(domain_error)?)
            }
            (GardenTool::Changes, GardenRequest::Changes(request)) => {
                serde_json::to_value(self.store.changes(auth, &request).map_err(domain_error)?)
            }
            (GardenTool::Apply, GardenRequest::Batch(request)) => {
                serde_json::to_value(self.store.apply(auth, &request).map_err(domain_error)?)
            }
            (GardenTool::Propose, GardenRequest::Batch(request)) => {
                serde_json::to_value(self.store.propose(auth, &request).map_err(domain_error)?)
            }
            (GardenTool::GetProposal, GardenRequest::Outcome(request)) => serde_json::to_value(
                self.store
                    .get_proposal(auth, &request)
                    .map_err(domain_error)?,
            ),
            (GardenTool::GetReceipt, GardenRequest::Outcome(request)) => {
                serde_json::to_value(self.store.receipt(auth, &request).map_err(domain_error)?)
            }
            _ => return Err(invalid()),
        }
        .map_err(Error::from)
    }
}
impl Drop for LocalService {
    fn drop(&mut self) {
        // A caller may replace the descriptor; only remove the exact identity we created.
        if descriptor(&self.endpoint_path).is_ok_and(|info| info == self.info) {
            let _ = fs::remove_file(&self.endpoint_path);
        }
    }
}

/// How long the owner keeps an unused embedding model in memory.
const MODEL_IDLE: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Background indexing is on unless the owner sets `MOTHER_SEMANTIC_INDEX=off`.
fn background_indexing_enabled() -> bool {
    std::env::var("MOTHER_SEMANTIC_INDEX").map_or(true, |v| !v.eq_ignore_ascii_case("off"))
}
