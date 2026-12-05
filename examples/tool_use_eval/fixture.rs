//! Synthetic Gardens in owned temporary directories, and the seam both lanes use:
//! [`Gardens::prepare_case`] hands out a fresh Garden with one private configuration
//! per client, and [`PreparedCase::finish`] grades a transcript against its end state.
use super::{
    dataset::{Case, Garden, SeedOp, SeedStep, Suite},
    mcp::{McpClient, missing_model_dir},
    report::Normalizer,
    scorer::{self, CallStats, Score, Snapshot, Transcript},
    values::{self, Names},
};
use chrono::{DateTime, Duration, Utc};
use mother::{
    access::ClientAccess,
    contracts::Auth,
    garden::store::{Clock, GardenStore},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub type EvalResult<T> = Result<T, Box<dyn std::error::Error>>;
pub const WORKSPACE: &str = "33333333-3333-4333-8333-333333333333";
pub const GENERATION: &str = "44444444-4444-4444-8444-444444444444";
/// The fixed clock starts here; a step's `at` sets it, any other step adds a second.
pub const CLOCK_START: &str = "2026-01-01T00:00:00Z";
const DATABASE: &str = "garden.redb";

#[derive(Debug)]
struct FixedClock(Mutex<DateTime<Utc>>);
impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().expect("fixture clock")
    }
}

/// An owner-private temporary directory, as the existing stdio tests create one.
pub fn private_dir() -> EvalResult<tempfile::TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("mother-tool-use-eval-")
        .tempdir_in(std::fs::canonicalize(std::env::temp_dir())?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

fn write_config(dir: &Path, client: &str, auth: &Auth) -> EvalResult<PathBuf> {
    let path = dir.join(format!("{client}.private.json"));
    let config = json!({"version":2,"backend":"garden_redb","databasePath":dir.join(DATABASE),"clientId":auth.client_id,"token":auth.token});
    std::fs::write(&path, serde_json::to_vec(&config)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

/// One garden seeded once; every case gets its own copy of the database file.
struct Template {
    dir: tempfile::TempDir,
    names: Names,
    clients: BTreeMap<String, Auth>,
    /// The v1 export after seeding: the post-seed snapshot of every copy.
    export: Value,
    /// `tools/list` as each client is offered it.
    tools: BTreeMap<String, Vec<Value>>,
}

fn current<'a>(export: &'a Value, id: &str) -> Option<&'a Value> {
    export["records"]
        .as_array()?
        .iter()
        .find(|record| record["id"] == id)
}

/// Run one seed step through the store API as the client it names.
fn seed_step(
    store: &GardenStore,
    step: &SeedStep,
    clients: &BTreeMap<String, Auth>,
    names: &mut Names,
) -> EvalResult<()> {
    let operation = uuid::Uuid::new_v4().to_string();
    if let Some(name) = &step.operation {
        names.seed_ops.insert(name.clone(), operation.clone());
    }
    if step.op == SeedOp::Declare {
        return Ok(());
    }
    let field = |value: &Option<String>, name: &str| {
        value.clone().ok_or_else(|| format!("missing {name:?}"))
    };
    let auth = clients
        .get(&field(&step.actor, "as")?)
        .ok_or("unknown client in \"as\"")?;
    let alias = field(&step.alias, "alias")?;
    let id = |alias: &str| -> EvalResult<String> {
        Ok(names
            .aliases
            .get(alias)
            .ok_or_else(|| format!("missing alias {alias:?}"))?
            .clone())
    };
    let record = || -> EvalResult<Value> {
        let authored = step.record.as_ref().ok_or("missing \"record\"")?;
        Ok(values::resolve(authored, names, None)?)
    };
    let request = |record: Value| json!({"workspaceId":WORKSPACE,"generation":GENERATION,"operationId":operation,"expectedRevision":0,"record":record});
    // A revision is read from the store, never counted here: superseding a
    // checkpoint revises a second record.
    let revise = |id: &str, draft: &dyn Fn(&Value) -> EvalResult<Value>| -> EvalResult<Value> {
        let export = store.v1_export()?;
        let now = current(&export, id).ok_or("seeded record is missing")?;
        let mut request = request(draft(now)?);
        request["id"] = json!(id);
        request["expectedRevision"] = now["revision"].clone();
        Ok(request)
    };
    match step.op {
        SeedOp::Write => {
            let mut request = request(record()?);
            if let Some(target) = &step.supersedes {
                let target = id(target)?;
                let export = store.v1_export()?;
                let now = current(&export, &target).ok_or("seeded record is missing")?;
                request["supersedes"] = json!({"id":target,"expectedRevision":now["revision"]});
            }
            let saved = store.v1_call(auth, "mother_write_record", request)?;
            let new = saved["record"]["id"]
                .as_str()
                .ok_or("write returned no ID")?;
            names.aliases.insert(alias, new.to_owned());
        }
        SeedOp::Update => {
            let request = revise(&id(&alias)?, &|_| record())?;
            store.v1_call(auth, "mother_write_record", request)?;
        }
        SeedOp::Retract => {
            let request = revise(&id(&alias)?, &|now| {
                let mut draft = now.clone();
                for key in ["id", "revision", "actor", "createdAt", "updatedAt"] {
                    draft.as_object_mut().ok_or("malformed record")?.remove(key);
                }
                draft["status"] = json!("retracted");
                Ok(draft)
            })?;
            store.v1_call(auth, "mother_write_record", request)?;
        }
        SeedOp::Pin => {
            store.v1_call(
                auth,
                "mother_pin_record",
                json!({"id":id(&alias)?,"pinned":true}),
            )?;
        }
        SeedOp::Assign => {
            store.v1_call(
                auth,
                "mother_assign_task",
                json!({"id":id(&alias)?,"assignee":step.assignee}),
            )?;
        }
        SeedOp::Propose => {
            let mut request = request(record()?);
            request["source"] = json!(step.source);
            request["basis"] = json!(step.basis);
            let saved = store.v1_call(auth, "mother_propose_memory", request)?;
            let new = saved["proposal"]["id"]
                .as_str()
                .ok_or("propose returned no ID")?;
            names.aliases.insert(alias, new.to_owned());
        }
        SeedOp::Declare => {}
    }
    Ok(())
}

fn seed(name: &str, garden: &Garden, mother_bin: &Path) -> EvalResult<Template> {
    let dir = private_dir()?;
    let clock = Arc::new(FixedClock(Mutex::new(CLOCK_START.parse()?)));
    let store = GardenStore::initialize_with_clock(
        dir.path().join(DATABASE),
        WORKSPACE,
        GENERATION,
        clock.clone(),
    )?;
    store.v1_initialize(&garden.persona)?;
    let mut clients = BTreeMap::new();
    for client in &garden.clients {
        let auth = store.v1_grant(&client.name, &client.scopes, &ClientAccess::default(), None)?;
        clients.insert(client.name.clone(), auth);
    }
    let mut names = Names {
        workspace_id: WORKSPACE.into(),
        generation: GENERATION.into(),
        ..Names::default()
    };
    for (number, step) in garden.steps.iter().enumerate() {
        {
            let mut now = clock.0.lock().expect("fixture clock");
            *now = match &step.at {
                Some(at) => at.parse()?,
                None => *now + Duration::seconds(1),
            };
        }
        seed_step(&store, step, &clients, &mut names).map_err(|error| {
            format!(
                "garden {name:?} step {number} ({}{}): {error}",
                step.op.name(),
                step.alias
                    .as_ref()
                    .map(|alias| format!(" {alias:?}"))
                    .unwrap_or_default()
            )
        })?;
    }
    let export = store.v1_export()?;
    // The server opens the database for each call; this process must not hold it.
    drop(store);
    let mut tools = BTreeMap::new();
    for (client, auth) in &clients {
        let config = write_config(dir.path(), client, auth)?;
        let listed = McpClient::connect(
            mother_bin,
            &config,
            dir.path(),
            &missing_model_dir(dir.path()),
        )?
        .list_tools()?;
        tools.insert(client.clone(), listed);
    }
    Ok(Template {
        dir,
        names,
        clients,
        export,
        tools,
    })
}

/// Every garden of a suite, seeded on the fixed clock.
pub struct Gardens {
    templates: BTreeMap<String, Template>,
    /// Timestamps at or after this instant come from the run, not from a seed.
    started: DateTime<Utc>,
}
impl Gardens {
    /// Seed each garden once. A step the store rejects fails here, naming the
    /// garden and the step.
    pub fn build(suite: &Suite, mother_bin: &Path) -> EvalResult<Self> {
        if !mother_bin.is_file() {
            return Err(format!(
                "mother binary not found at {}; build it with `cargo build --locked` or pass --mother-bin",
                mother_bin.display()
            )
            .into());
        }
        let started = Utc::now();
        let mut templates = BTreeMap::new();
        for (name, garden) in &suite.gardens {
            templates.insert(name.clone(), seed(name, garden, mother_bin)?);
        }
        Ok(Self { templates, started })
    }

    /// A fresh Garden for one case: its own directory, database and configurations.
    pub fn prepare_case(&self, case: &Case) -> EvalResult<PreparedCase> {
        let template = self
            .templates
            .get(&case.garden)
            .ok_or_else(|| format!("case {:?}: unknown garden {:?}", case.id, case.garden))?;
        let dir = private_dir()?;
        std::fs::copy(
            template.dir.path().join(DATABASE),
            dir.path().join(DATABASE),
        )?;
        let mut configs = BTreeMap::new();
        for (client, auth) in &template.clients {
            configs.insert(client.clone(), write_config(dir.path(), client, auth)?);
        }
        if !configs.contains_key(&case.client) {
            return Err(format!("case {:?}: unknown client {:?}", case.id, case.client).into());
        }
        Ok(PreparedCase {
            case: case.clone(),
            names: template.names.clone(),
            before: Snapshot::from_export(&template.export),
            seeded: template.export.clone(),
            tools: template.tools[&case.client].clone(),
            run_started: self.started,
            configs,
            dir,
        })
    }
}

/// One case's Garden, ready for an agent. The evaluator holds no database handle
/// while it exists, so any host may start `mother mcp --config` on it.
pub struct PreparedCase {
    pub case: Case,
    pub names: Names,
    /// The post-seed snapshot.
    pub before: Snapshot,
    seeded: Value,
    /// `tools/list` as the case's client is offered it.
    pub tools: Vec<Value>,
    run_started: DateTime<Utc>,
    configs: BTreeMap<String, PathBuf>,
    dir: tempfile::TempDir,
}
impl PreparedCase {
    /// The owned directory holding the database and the private configurations.
    pub fn home(&self) -> &Path {
        self.dir.path()
    }
    /// The private configuration of a client of this Garden, for `mother mcp --config`.
    /// The case is run as `case.client`.
    pub fn config(&self, client: &str) -> Option<&Path> {
        self.configs.get(client).map(PathBuf::as_path)
    }
    /// A path that does not exist, to pass as `MOTHER_MODEL_DIR`.
    pub fn model_dir(&self) -> PathBuf {
        missing_model_dir(self.dir.path())
    }

    /// An error message of this case with run-specific values replaced by stable
    /// names, as `finish` does for a transcript.
    pub fn stable_message(&self, message: &str) -> String {
        Normalizer::new(&self.names, &self.seeded, self.run_started).message(message)
    }

    /// Read the end state through the store and grade the transcript. Every server
    /// started on this Garden must have stopped. Run-specific values (IDs, cursors,
    /// run-time timestamps) are replaced by stable names in the result.
    pub fn finish(self, transcript: &Transcript) -> EvalResult<CaseResult> {
        let export = {
            let store = GardenStore::open_active(self.dir.path().join(DATABASE))?;
            store.v1_export()?
        };
        let after = Snapshot::from_export(&export);
        let score = scorer::score(&self.case, &self.names, &self.before, &after, transcript);
        let mut normalizer = Normalizer::new(&self.names, &self.seeded, self.run_started);
        Ok(CaseResult {
            transcript: normalizer.apply(&serde_json::to_value(transcript)?),
            state_diff: normalizer.apply(&scorer::state_diff(
                &self.names,
                &self.before,
                &after,
                transcript,
            )),
            checks: normalizer.apply(&serde_json::to_value(&score.checks)?),
            stats: CallStats::of(transcript, &self.tools),
            score,
        })
    }
}

/// A graded transcript, in the form a report stores.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResult {
    pub transcript: Value,
    pub state_diff: Value,
    /// Every check result, with run-specific values replaced as in the transcript.
    pub checks: Value,
    pub stats: CallStats,
    #[serde(skip)]
    pub score: Score,
}
