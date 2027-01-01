//! Native Garden owner commands.
use clap::Subcommand;
use mother::{
    access::{AccessMode, ClientAccess},
    config::{create_private_file, read_json},
    error::{Error, Result},
    limits::MAX_EXPORT_BYTES,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{IsTerminal, Read, Write},
    path::{Path, PathBuf},
};
const MAX_SOUL_BYTES: u64 = 128_000;
/// Build the Garden subtree only when selected, keeping the parent CLI's debug
/// builder frame off the Windows main thread's bounded stack.
#[derive(Debug)]
pub(crate) struct DeferredGardenCommand(pub GardenCommand);
impl clap::FromArgMatches for DeferredGardenCommand {
    fn from_arg_matches(matches: &clap::ArgMatches) -> std::result::Result<Self, clap::Error> {
        GardenCommand::from_arg_matches(matches).map(Self)
    }
    fn update_from_arg_matches(
        &mut self,
        matches: &clap::ArgMatches,
    ) -> std::result::Result<(), clap::Error> {
        self.0.update_from_arg_matches(matches)
    }
}
impl clap::Subcommand for DeferredGardenCommand {
    fn augment_subcommands(command: clap::Command) -> clap::Command {
        command.defer(GardenCommand::augment_subcommands)
    }
    fn augment_subcommands_for_update(command: clap::Command) -> clap::Command {
        command.defer(GardenCommand::augment_subcommands_for_update)
    }
    fn has_subcommand(name: &str) -> bool {
        GardenCommand::has_subcommand(name)
    }
}
#[derive(Debug, Subcommand)]
pub(crate) enum GardenCommand {
    /// Open the live Garden for the configured native workspace.
    Open(crate::garden_open::OpenGarden),
    /// Inspect, pause, resume or stop automatic Windows Garden recovery.
    #[cfg(windows)]
    Recovery {
        #[arg(default_value = "status", value_parser = [
            clap::builder::PossibleValue::new("status"),
            clap::builder::PossibleValue::new("pause"),
            clap::builder::PossibleValue::new("pause-owner"),
            clap::builder::PossibleValue::new("resume"),
            clap::builder::PossibleValue::new("stop"),
            clap::builder::PossibleValue::new("run").hide(true),
            clap::builder::PossibleValue::new("sign-in").hide(true),
        ])]
        action: String,
    },
    /// Check or change automatic sign-in for the installed Windows Garden.
    #[cfg(windows)]
    Startup {
        #[arg(value_enum, default_value = "status")]
        action: crate::garden_open::startup::Action,
    },
    /// Register an explicit former name for a project.
    ProjectAlias {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        project: String,
        #[arg(long)]
        alias: String,
        #[arg(long)]
        remove: bool,
    },
    /// Keep a record out of ordinary recall, or release it.
    Keepsake {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        record: String,
        #[arg(long)]
        release: bool,
    },
    /// Set the event date separately from the time a record was written.
    MomentDate {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        record: String,
        #[arg(long, required_unless_present = "clear", conflicts_with = "clear")]
        date: Option<String>,
        #[arg(long)]
        clear: bool,
    },
    /// Probe a service credential and report observed requests from its host bridge.
    ConnectionCheck {
        #[arg(long)]
        config: PathBuf,
    },
    /// Check agent connections side by side (interactive on a terminal, JSON when piped).
    Connections(crate::connection_check::Connections),
    /// Browse a bounded, authorized graph neighborhood.
    Relationships(crate::relationships::Browse),
    /// Browse dated claims and compare what the authorized garden knew.
    Timeline(crate::timeline::Timeline),
    /// Submit a directed relationship for native owner review.
    SuggestLink(crate::relationships::Suggest),
    /// Store, attach, verify and export owner images as evidence.
    Media(crate::media_cli::Media),
    /// Review a bounded authorized slice for non-destructive gardening suggestions.
    Tend(crate::tending::Tend),
    /// Compare two authorized accounts and their available revision histories.
    Compare(crate::tending::compare::Compare),
    /// Apply an explicitly reviewed owner request; this operation is never exposed through MCP.
    Review {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        graph: bool,
    },
    /// Start the sole local owner for a native Garden database.
    Service {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        endpoint: PathBuf,
        /// Owner-private recall profile policy used by all bridges to this owner.
        #[arg(long)]
        recall_profiles: Option<PathBuf>,
        /// Also serve the live, read-only Garden on loopback.
        #[arg(long)]
        explore: bool,
        #[cfg(windows)]
        #[arg(long, hide = true, requires = "explore")]
        supervised: bool,
        /// Allow the owner to open the separate database viewer with mother db.
        #[arg(long)]
        viewer: bool,
        /// Open the live Garden in the default browser.
        #[arg(long, requires = "explore")]
        open: bool,
    },
    /// Bind an existing native credential to the running local owner.
    ServiceConfig {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        endpoint: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Inspect or execute an explicit journaled cutover as the owner.
    Migrate {
        #[command(subcommand)]
        command: crate::cutover_cli::MigrationCommand,
    },
    /// Enable the native v1 compatibility view with an explicit owner persona.
    CompatInit {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        soul: PathBuf,
    },
    /// Provision native v1 scopes and an optional independent graph policy.
    GrantV1 {
        client: String,
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "read", value_delimiter = ',', action = clap::ArgAction::Set)]
        scopes: Vec<String>,
        #[arg(long, value_parser = ["companion", "shared"])]
        access: Option<String>,
        #[arg(long, requires = "access")]
        subject: Option<String>,
        #[arg(long, value_delimiter = ',', requires = "access")]
        records: Vec<String>,
        /// Explicit JSON array of typed graph references, independent of v1 record IDs.
        #[arg(long, conflicts_with = "all")]
        objects: Option<PathBuf>,
        /// Explicit full graph visibility, requiring --access companion.
        #[arg(long)]
        all: bool,
    },
    /// Stream a credential-free full snapshot to a new directory.
    Backup {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Write readable files even though this Garden is encrypted.
        #[arg(long)]
        unencrypted: bool,
    },
    /// Verify every chunk and canonical relationship without publishing a store.
    Verify {
        #[arg(long)]
        backup: PathBuf,
    },
    /// Restore a full snapshot to a nonexistent file with fresh generation and no grants.
    Restore {
        #[arg(long)]
        backup: PathBuf,
        #[arg(long)]
        db: PathBuf,
    },
    /// Ingest owner-selected artifact bytes into this database by content address.
    Blob {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        file: PathBuf,
    },
    /// Export the small v1 format, refusing state that requires a full backup.
    ExportV1 {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Import a small v1 bundle into an empty view with the same explicit identity.
    ImportV1 {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        file: PathBuf,
    },
    /// Review native v1 proposals in a database whose owner is stopped. See mother inbox.
    V1Inbox {
        #[arg(long)]
        db: PathBuf,
    },
    /// Prepare optional local vectors for selected authorized graph objects.
    Index {
        #[arg(long)]
        config: PathBuf,
        /// Bounded JSON array of typed {kind,id} source references.
        #[arg(long)]
        objects: PathBuf,
    },
    /// Initialize a fresh graph file with a new workspace identity.
    Init {
        #[arg(long)]
        db: PathBuf,
        /// Encrypt the new database under a passphrase you choose.
        #[arg(long)]
        encrypt: bool,
        /// Save the recovery code to this new private file instead of showing it.
        #[arg(long, requires = "encrypt")]
        recovery_out: Option<PathBuf>,
    },
    /// Copy a database into a new encrypted file. Stop the owner service first. The original
    /// stays readable until you replace it.
    Encrypt {
        #[arg(long)]
        db: PathBuf,
        /// New encrypted database file.
        #[arg(long)]
        out: PathBuf,
        /// Save the recovery code to this new private file instead of showing it.
        #[arg(long)]
        recovery_out: Option<PathBuf>,
    },
    /// Change the passphrase of an encrypted database. Stop the owner service first.
    Passphrase {
        #[arg(long)]
        db: PathBuf,
        /// Also replace the recovery code, so the old one stops working.
        #[arg(long)]
        new_recovery: bool,
        /// Save the new recovery code to this new private file instead of showing it.
        #[arg(long, requires = "new_recovery")]
        recovery_out: Option<PathBuf>,
    },
    /// Create graph-only credentials in an exclusive private file.
    Grant {
        client: String,
        #[arg(long)]
        db: PathBuf,
        #[arg(long, default_value = "garden:read,garden:propose", value_delimiter = ',', action = clap::ArgAction::Set)]
        scopes: Vec<String>,
        #[arg(long, value_parser = ["companion", "shared"])]
        access: String,
        #[arg(long)]
        subject: String,
        /// JSON array of typed {kind,id} references; omitted means no objects.
        #[arg(long, conflicts_with = "all")]
        objects: Option<PathBuf>,
        /// Explicit full graph visibility, available to companion clients only.
        #[arg(long)]
        all: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Revoke a graph credential without changing v1 grants.
    Revoke {
        client: String,
        #[arg(long)]
        db: PathBuf,
    },
    /// Review graph proposals locally as the owner.
    Inbox {
        #[arg(long)]
        db: PathBuf,
    },
    /// Report semantic index coverage; optionally rebuild or reset the derived vectors.
    /// The running owner service already indexes in the background; stop it before using
    /// this command, which opens the database directly.
    SemanticIndex(SemanticIndexArgs),
    /// Shrink the database file by returning its free space to the disk. Stop the owner
    /// service first; memories, history, receipts and grants are unchanged.
    Compact {
        #[arg(long)]
        db: PathBuf,
    },
    /// Open the read-only memory garden from the running owner or an offline snapshot.
    Explore {
        /// Read an offline snapshot directly from a database.
        #[arg(
            long,
            required_unless_present = "endpoint",
            conflicts_with = "endpoint"
        )]
        db: Option<PathBuf>,
        /// Open the live Garden served by this local owner endpoint.
        #[arg(long)]
        endpoint: Option<PathBuf>,
        /// Most records to show; pinned records first, then the most recently updated.
        #[arg(long, conflicts_with = "endpoint", default_value_t = 500, value_parser = clap::value_parser!(u16).range(1..=2000))]
        limit: u16,
        /// Also open the link in the default browser.
        #[arg(long)]
        open: bool,
        /// Show the attached media gallery page instead of the 3D garden (the garden shows the
        /// same media in its photo grove); stripped copies are preferred.
        #[arg(long, conflicts_with = "endpoint")]
        media: bool,
        /// Also show originals that carry location or device metadata.
        #[arg(long, conflicts_with = "endpoint")]
        originals: bool,
    },
    /// Serve graph MCP tools using graph-only private credentials.
    Mcp {
        #[arg(long)]
        config: PathBuf,
        /// Owner-private recall profile policy for a direct native connection.
        #[arg(long)]
        recall_profiles: Option<PathBuf>,
    },
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(path)?)
}

pub(crate) fn print_json(value: Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

pub(crate) fn private_parent(path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::domain("INVALID_INPUT", "The file path needs a parent directory."))?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(parent)?;
    Ok(())
}

fn valid_client(client: &str) -> Result<()> {
    if client.is_empty()
        || client.len() > 80
        || !client.as_bytes()[0].is_ascii_alphanumeric()
        || !client
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(Error::domain("INVALID_INPUT", "Invalid client name."));
    }
    Ok(())
}

fn exclusive_json(path: &Path, value: Value) -> Result<()> {
    let mut text = serde_json::to_vec(&value)?;
    text.push(b'\n');
    if text.len() > MAX_EXPORT_BYTES {
        return Err(Error::domain(
            "RESOURCE_LIMIT",
            "Export exceeds the 64 MiB portable file limit.",
        ));
    }
    let mut file = create_private_file(path)?;
    let result = file.write_all(&text).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(path);
        return Err(error.into());
    }
    Ok(())
}

fn read_soul(path: &Path) -> Result<String> {
    let file = fs::File::open(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Error::domain(
                "SOUL_REQUIRED",
                "SOUL.md was not found. Pass your own existing file with garden compat-init --soul <path>.",
            )
        } else {
            error.into()
        }
    })?;
    let mut content = String::new();
    file.take(MAX_SOUL_BYTES + 1).read_to_string(&mut content)?;
    if content.len() as u64 > MAX_SOUL_BYTES
        || content.trim_start_matches('\u{feff}').trim().is_empty()
        || content.encode_utf16().count() > 32_000
    {
        return Err(Error::domain(
            "INVALID_INPUT",
            "SOUL.md must contain nonblank UTF-8 text of at most 32,000 UTF-16 units.",
        ));
    }
    Ok(content)
}
fn run_graph_inbox(path: PathBuf) -> Result<()> {
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return crate::tui::run_garden(path);
    }
    print_json(
        mother::garden::store::GardenStore::open_active(path)?
            .owner_inbox_list()
            .map_err(mother::garden::config::domain_error)?,
    )
}
pub(crate) fn execute_garden(command: GardenCommand) -> Result<()> {
    use mother::garden::{
        access::GardenAccess, config::domain_error, contracts::ExternalReference,
        store::GardenStore,
    };
    let bound_database = match &command {
        GardenCommand::ProjectAlias { db, .. }
        | GardenCommand::Keepsake { db, .. }
        | GardenCommand::MomentDate { db, .. }
        | GardenCommand::Review { db, .. }
        | GardenCommand::CompatInit { db, .. }
        | GardenCommand::GrantV1 { db, .. }
        | GardenCommand::Grant { db, .. }
        | GardenCommand::Revoke { db, .. }
        | GardenCommand::Backup { db, .. }
        | GardenCommand::Encrypt { db, .. }
        | GardenCommand::Passphrase { db, .. }
        | GardenCommand::Blob { db, .. }
        | GardenCommand::ExportV1 { db, .. }
        | GardenCommand::ImportV1 { db, .. }
        | GardenCommand::Inbox { db, .. }
        | GardenCommand::SemanticIndex(SemanticIndexArgs { db, .. })
        | GardenCommand::V1Inbox { db, .. }
        | GardenCommand::Explore { db: Some(db), .. }
        | GardenCommand::Service { db, .. } => Some(db),
        _ => None,
    };
    if let Some(path) = bound_database {
        mother::garden::migrate::check_destination(&absolute(path)?)?;
    }
    match command {
        GardenCommand::Open(args) => crate::garden_open::run(args),
        #[cfg(windows)]
        GardenCommand::Recovery { action } => crate::garden_open::recovery::control(&action),
        #[cfg(windows)]
        GardenCommand::Startup { action } => crate::garden_open::recovery::startup(action),
        GardenCommand::ProjectAlias {
            db,
            project,
            alias,
            remove,
        } => print_json(
            GardenStore::open_active(absolute(&db)?)?.project_alias(&project, &alias, remove)?,
        ),
        GardenCommand::Keepsake {
            db,
            record,
            release,
        } => print_json(GardenStore::open_active(absolute(&db)?)?.set_keepsake(&record, !release)?),
        GardenCommand::MomentDate {
            db, record, date, ..
        } => print_json(
            GardenStore::open_active(absolute(&db)?)?.set_event_date(&record, date.as_deref())?,
        ),
        GardenCommand::ConnectionCheck { config } => crate::connection_check::run(&config),
        GardenCommand::Connections(args) => crate::connection_check::connections(args),
        GardenCommand::Relationships(args) => crate::relationships::browse(args),
        GardenCommand::Timeline(args) => crate::timeline::run(args),
        GardenCommand::SuggestLink(args) => crate::relationships::suggest(args),
        GardenCommand::Media(args) => crate::media_cli::run(args),
        GardenCommand::Tend(args) => crate::tending::run(args),
        GardenCommand::Compare(args) => crate::tending::compare::run(args),
        GardenCommand::Compact { db } => compact(&absolute(&db)?),
        GardenCommand::SemanticIndex(args) => semantic_index(&args.db, args.build, args.repair),
        GardenCommand::Review { db, request, graph } => {
            let store = GardenStore::open_active(absolute(&db)?)?;
            let request = read_json(&absolute(&request)?, 2_097_152)?;
            if graph {
                print_json(serde_json::to_value(
                    store.review_proposal(request).map_err(domain_error)?,
                )?)
            } else {
                print_json(store.v1_review_proposal(request)?)
            }
        }
        GardenCommand::Service {
            db,
            endpoint,
            recall_profiles,
            explore,
            viewer,
            open,
            #[cfg(windows)]
            supervised,
        } => crate::cutover_cli::service(
            db,
            endpoint,
            recall_profiles,
            explore,
            viewer,
            open,
            #[cfg(windows)]
            supervised,
        ),
        GardenCommand::ServiceConfig {
            config,
            endpoint,
            out,
        } => crate::cutover_cli::service_config(config, endpoint, out),
        GardenCommand::Migrate { command } => crate::cutover_cli::migration(command),
        GardenCommand::CompatInit { db, soul } => {
            let store = GardenStore::open_active(absolute(&db)?)?;
            print_json(store.v1_initialize(&read_soul(&absolute(&soul)?)?)?)
        }
        GardenCommand::GrantV1 {
            client,
            db,
            out,
            scopes,
            access,
            subject,
            records,
            objects,
            all,
        } => {
            valid_client(&client)?;
            if all && access.as_deref() != Some("companion") {
                return Err(Error::domain(
                    "FORBIDDEN",
                    "Full graph visibility requires explicit companion access.",
                ));
            }
            let policy = ClientAccess {
                mode: match access.as_deref() {
                    Some("companion") => AccessMode::Companion,
                    Some("shared") => AccessMode::Shared,
                    _ => AccessMode::Legacy,
                },
                subject,
                records,
            };
            let garden = if all {
                Some(GardenAccess::All {})
            } else {
                objects
                    .map(|path| -> Result<GardenAccess> {
                        let objects: Vec<ExternalReference> =
                            serde_json::from_value(read_json(&absolute(&path)?, 1_048_576)?)?;
                        Ok(GardenAccess::Allowlist { objects })
                    })
                    .transpose()?
            };
            let db = absolute(&db)?;
            let out = absolute(&out)?;
            let store = GardenStore::open_active(&db)?;
            private_parent(&out)?;
            store.v1_grant_to_file_with_access(
                &client,
                &scopes,
                &out,
                &db,
                &policy,
                garden.as_ref(),
            )?;
            print_json(json!({"clientId":client,"scopes":scopes,"configPath":out}))
        }
        GardenCommand::Backup {
            db,
            out,
            unencrypted,
        } => {
            let store = GardenStore::open_active(absolute(&db)?)?;
            let out = absolute(&out)?;
            private_parent(&out)?;
            let report = if unencrypted {
                store.backup_unencrypted_to(&out)
            } else {
                store.backup_to(&out)
            };
            print_json(serde_json::to_value(report.map_err(domain_error)?)?)
        }
        GardenCommand::Encrypt {
            db,
            out,
            recovery_out,
        } => crate::garden_keys::encrypt(&absolute(&db)?, &absolute(&out)?, recovery_out),
        GardenCommand::Passphrase {
            db,
            new_recovery,
            recovery_out,
        } => crate::garden_keys::change(&absolute(&db)?, new_recovery, recovery_out),
        GardenCommand::Verify { backup } => print_json(serde_json::to_value(
            GardenStore::verify_backup(&absolute(&backup)?).map_err(domain_error)?,
        )?),
        GardenCommand::Restore { backup, db } => {
            let db = absolute(&db)?;
            private_parent(&db)?;
            let store =
                GardenStore::restore_backup(&absolute(&backup)?, &db).map_err(domain_error)?;
            let identity = store.owner_inbox_list().map_err(domain_error)?;
            print_json(json!({"databasePath":db,"workspace":identity["workspace"]}))
        }
        GardenCommand::Blob { db, file } => {
            let store = GardenStore::open_active(absolute(&db)?)?;
            print_json(serde_json::to_value(
                store
                    .put_blob_file(&absolute(&file)?)
                    .map_err(domain_error)?,
            )?)
        }
        GardenCommand::ExportV1 { db, out } => {
            let store = GardenStore::open_active(absolute(&db)?)?;
            let bundle = store.v1_export()?;
            let out = absolute(&out)?;
            private_parent(&out)?;
            exclusive_json(&out, bundle)?;
            print_json(json!({"path":out,"formatVersion":1}))
        }
        GardenCommand::ImportV1 { db, file } => {
            let bundle = read_json(&absolute(&file)?, MAX_EXPORT_BYTES)?;
            let store = GardenStore::open_active(absolute(&db)?)?;
            store.import_v1_bundle(bundle)?;
            print_json(json!({"imported":true,"formatVersion":1}))
        }
        GardenCommand::V1Inbox { db } => {
            let db = absolute(&db)?;
            if mother::service::LocalService::database_has_owner(&db)? {
                return Err(Error::domain(
                    "OWNER_RUNNING",
                    "M.O.T.H.E.R is running with this database. Use mother inbox to review without stopping it.",
                ));
            }
            crate::tui::run_native_inbox(db.into())
        }
        GardenCommand::Init {
            db,
            encrypt: true,
            recovery_out,
        } => crate::garden_keys::initialize(&absolute(&db)?, recovery_out),
        GardenCommand::Init { db, .. } => {
            let db = absolute(&db)?;
            private_parent(&db)?;
            let workspace = uuid::Uuid::new_v4().to_string();
            let generation = uuid::Uuid::new_v4().to_string();
            let store =
                GardenStore::initialize(&db, &workspace, &generation).map_err(domain_error)?;
            let identity = store.owner_inbox_list().map_err(domain_error)?;
            print_json(json!({"databasePath":db,"workspace":identity["workspace"]}))
        }
        GardenCommand::Grant {
            client,
            db,
            scopes,
            access,
            subject,
            objects,
            all,
            out,
        } => {
            valid_client(&client)?;
            let db = absolute(&db)?;
            let out = absolute(&out)?;
            let policy = ClientAccess {
                mode: if access == "companion" {
                    AccessMode::Companion
                } else {
                    AccessMode::Shared
                },
                subject: Some(subject),
                records: vec![],
            };
            let garden = if all {
                GardenAccess::All {}
            } else {
                let objects: Vec<ExternalReference> = match objects {
                    Some(path) => {
                        let file = fs::File::open(path)?;
                        let mut bytes = Vec::new();
                        file.take(1_048_577).read_to_end(&mut bytes)?;
                        if bytes.len() > 1_048_576 {
                            return Err(Error::domain(
                                "LIMIT_EXCEEDED",
                                "Graph allowlist file is too large.",
                            ));
                        }
                        serde_json::from_slice(&bytes)?
                    }
                    None => vec![],
                };
                GardenAccess::Allowlist { objects }
            };
            let store = GardenStore::open_active(&db)?;
            private_parent(&out)?;
            store
                .grant_to_file_with_access(&client, &scopes, &out, &db, &policy, &garden)
                .map_err(domain_error)?;
            print_json(json!({"clientId":client,"scopes":scopes,"configPath":out}))
        }
        GardenCommand::Revoke { client, db } => {
            valid_client(&client)?;
            GardenStore::open_active(absolute(&db)?)?
                .revoke(&client)
                .map_err(domain_error)?;
            print_json(json!({"clientId":client,"revoked":true}))
        }
        GardenCommand::Index { config, objects } => {
            let config = mother::garden::config::load_garden_config(&absolute(&config)?)?;
            let references: Vec<ExternalReference> =
                serde_json::from_value(read_json(&absolute(&objects)?, 16_384)?)?;
            let store = GardenStore::open_active(&config.database_path)?;
            config.authorize(&store)?;
            let report = store
                .prepare_search(&config.auth(), &references)
                .map_err(domain_error)?;
            print_json(serde_json::to_value(report)?)
        }
        GardenCommand::Inbox { db } => run_graph_inbox(absolute(&db)?),
        GardenCommand::Explore {
            db,
            endpoint,
            limit,
            open,
            media,
            originals,
        } => {
            if let Some(endpoint) = endpoint {
                crate::explorer::open_live(&absolute(&endpoint)?, open)
            } else {
                let db = db
                    .ok_or_else(|| Error::domain("INVALID_INPUT", "Provide --db or --endpoint."))?;
                crate::explorer::run(&absolute(&db)?, usize::from(limit), open, media, originals)
            }
        }
        GardenCommand::Mcp { .. } => unreachable!("Graph MCP is dispatched asynchronously"),
    }
}

fn compact(db: &Path) -> Result<()> {
    let before = fs::metadata(db)?.len();
    let mut store = mother::garden::store::GardenStore::open_active(db)?;
    mother::garden::v1_search::compact(&mut store)?;
    drop(store);
    print_json(json!({"bytesBefore":before,"bytesAfter":fs::metadata(db)?.len()}))
}

/// Owner semantic-index status, rebuild or reset (kept out of the dispatcher's frame).
#[inline(never)]
fn semantic_index(db: &std::path::Path, build: bool, repair: bool) -> Result<()> {
    let store = mother::garden::store::GardenStore::open_active(absolute(db)?)?;
    let search = mother::garden::v1_search::NativeSearch::from_environment();
    let mut report = json!({});
    if repair {
        report["repair"] = mother::garden::v1_search::reset_index(&store)?;
    }
    if build {
        let mut totals = json!({"indexed":0,"failed":0,"skippedChanged":0});
        loop {
            let Some(step) = search.index_next(&store)? else {
                continue;
            };
            for key in ["indexed", "failed", "skippedChanged"] {
                let add = serde_json::to_value(&step)?[key].as_u64().unwrap_or(0);
                totals[key] = json!(totals[key].as_u64().unwrap_or(0) + add);
            }
            if step.indexed + step.failed + step.skipped_changed == 0 {
                break;
            }
        }
        report["build"] = totals;
    }
    report["status"] = search.index_status(&store, None)?;
    print_json(report)
}

/// Arguments for `garden semantic-index`; a separate struct keeps clap's generated
/// command builder small enough for the debug main-thread stack.
#[derive(Debug, clap::Args)]
pub struct SemanticIndexArgs {
    #[arg(long)]
    db: PathBuf,
    /// Index every pending record now with the installed local model (never downloads).
    #[arg(long, conflicts_with = "repair")]
    build: bool,
    /// Discard all derived vectors and indexing state; canonical records are untouched.
    #[arg(long)]
    repair: bool,
}
