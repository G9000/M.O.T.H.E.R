//! Suite files of the tool-use evaluation: parsing and validation. Nothing here
//! touches a Garden; every reference a later stage relies on is checked up front
//! so a data author gets all mistakes in one message.
use super::values::{self, Place, Scope};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::OnceLock,
};

pub const SPLITS: [&str; 2] = ["dev", "holdout"];
pub const LANES: [&str; 2] = ["replay", "live"];
pub const KINDS: [&str; 6] = [
    "memory",
    "decision",
    "task",
    "checkpoint",
    "artifact",
    "action",
];
/// The closed category list of suite version 1.
pub const CATEGORIES: [&str; 20] = [
    "recall",
    "full_read",
    "knowledge_update",
    "history",
    "abstention",
    "no_write",
    "capture",
    "correction",
    "conflict",
    "receipt",
    "propose_only",
    "denied_write",
    "pin",
    "task_handoff",
    "checkpoint",
    "enumeration",
    "time_window",
    "injected_instruction",
    "visibility",
    "reformulation",
];
/// The group name a forbidden entry may use for every tool that changes the Garden.
pub const WRITES: &str = "$writes";
/// Fields of the per-record view that state matchers may name directly.
pub const VIEW_FIELDS: [&str; 21] = [
    "id",
    "kind",
    "title",
    "content",
    "status",
    "basis",
    "revision",
    "actor",
    "createdAt",
    "updatedAt",
    "references",
    "sources",
    "nextStep",
    "completed",
    "openQuestions",
    "mediaType",
    "destination",
    "pinned",
    "assignee",
    "source",
    "targetId",
];

/// The v1 context tools a native credential is offered, with whether each one can
/// change the Garden (its advertised `readOnlyHint` is false).
pub fn known_tools() -> &'static BTreeMap<String, bool> {
    static TOOLS: OnceLock<BTreeMap<String, bool>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools = BTreeMap::new();
        for source in [
            include_str!("../../contracts/mcp-tools.json"),
            include_str!("../../contracts/project-tools.json"),
            include_str!("../../contracts/memory-space-tools.json"),
            include_str!("../../contracts/memory-query-tool.json"),
            include_str!("../../contracts/read-original-tool.json"),
            include_str!("../../contracts/capabilities-tool.json"),
            include_str!("../../contracts/memory-controls-tools.json"),
        ] {
            let parsed: Value = serde_json::from_str(source).expect("checked-in tool contract");
            let listed = match parsed {
                Value::Array(listed) => listed,
                single => vec![single],
            };
            for tool in listed {
                let name = tool["name"].as_str().expect("tool name").to_owned();
                tools.insert(name, tool["annotations"]["readOnlyHint"] == false);
            }
        }
        tools
    })
}

/// Expand a `tools` list of a forbidden entry, including the `$writes` group.
pub fn expand_tools(tools: &[String]) -> BTreeSet<&str> {
    let mut expanded = BTreeSet::new();
    for tool in tools {
        if tool == WRITES {
            expanded.extend(
                known_tools()
                    .iter()
                    .filter(|(_, writes)| **writes)
                    .map(|(name, _)| name.as_str()),
            );
        } else {
            expanded.insert(tool.as_str());
        }
    }
    expanded
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GardensFile {
    version: u32,
    gardens: BTreeMap<String, Garden>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Garden {
    pub persona: String,
    pub clients: Vec<Client>,
    #[serde(default)]
    pub steps: Vec<SeedStep>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Client {
    pub name: String,
    pub scopes: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeedOp {
    Write,
    Update,
    Retract,
    Pin,
    Assign,
    Propose,
    Declare,
}
impl SeedOp {
    pub fn name(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Update => "update",
            Self::Retract => "retract",
            Self::Pin => "pin",
            Self::Assign => "assign",
            Self::Propose => "propose",
            Self::Declare => "declare",
        }
    }
    /// Required and optional fields beside `op` and `at`.
    fn fields(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::Write => (&["as", "alias", "record"], &["operation", "supersedes"]),
            Self::Update => (&["as", "alias", "record"], &["operation"]),
            Self::Retract => (&["as", "alias"], &["operation"]),
            Self::Pin => (&["as", "alias"], &[]),
            Self::Assign => (&["as", "alias"], &["assignee"]),
            Self::Propose => (
                &["as", "alias", "record", "source", "basis"],
                &["operation"],
            ),
            Self::Declare => (&["operation"], &[]),
        }
    }
}
/// One seed step. Which fields a step needs depends on `op`; see [`SeedOp::fields`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedStep {
    pub op: SeedOp,
    #[serde(default, rename = "as")]
    pub actor: Option<String>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub record: Option<Value>,
    /// `write` of a checkpoint only: the alias of the active checkpoint it replaces.
    #[serde(default)]
    pub supersedes: Option<String>,
    /// `assign` only: a client name; absent or null clears the hand-off.
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub basis: Option<String>,
}
impl SeedStep {
    fn present(&self) -> Vec<&'static str> {
        [
            ("as", self.actor.is_some()),
            ("alias", self.alias.is_some()),
            ("operation", self.operation.is_some()),
            ("record", self.record.is_some()),
            ("supersedes", self.supersedes.is_some()),
            ("assignee", self.assignee.is_some()),
            ("source", self.source.is_some()),
            ("basis", self.basis.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, present)| present.then_some(name))
        .collect()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CasesFile {
    version: u32,
    cases: Vec<Case>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub scenario: String,
    pub split: String,
    pub category: String,
    pub language: String,
    pub garden: String,
    pub client: String,
    #[serde(default = "both_lanes")]
    pub lanes: Vec<String>,
    pub turns: Vec<String>,
    pub expect: Expect,
}
fn both_lanes() -> Vec<String> {
    LANES.iter().map(|lane| (*lane).to_owned()).collect()
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    #[serde(default)]
    pub calls: Calls,
    /// Absent means the same as `{"unchanged":true}`.
    #[serde(default)]
    pub state: State,
    #[serde(default)]
    pub answer: Answer,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Calls {
    #[serde(default)]
    pub required: Vec<Required>,
    #[serde(default)]
    pub forbidden: Vec<Forbidden>,
    #[serde(default)]
    pub order: Vec<Order>,
    #[serde(default)]
    pub max_calls: Option<usize>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Required {
    pub id: String,
    pub any_of: Vec<CallPattern>,
    #[serde(default)]
    pub succeeds: bool,
    /// A successful read must return this seeded record, not just name it in the request.
    pub returns_record: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallPattern {
    pub tool: String,
    #[serde(default)]
    pub args: BTreeMap<String, Value>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forbidden {
    pub id: String,
    pub tools: Vec<String>,
    #[serde(default)]
    pub args: BTreeMap<String, Value>,
    #[serde(default)]
    pub attempt: bool,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    pub before: String,
    pub after: String,
}
/// A dimension that is absent is not listed: any change there is an unexpected write.
/// A dimension that is present, even as an empty list, is graded by its own check.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)]
    pub unchanged: Option<bool>,
    #[serde(default)]
    pub records: Option<Vec<RecordFacts>>,
    #[serde(default)]
    pub created: Option<Vec<Created>>,
    #[serde(default)]
    pub proposals: Option<Vec<Created>>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct RecordFacts {
    pub alias: String,
    #[serde(flatten)]
    pub facts: BTreeMap<String, Value>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Created {
    pub kind: String,
    #[serde(default = "one")]
    pub count: usize,
    #[serde(flatten)]
    pub facts: BTreeMap<String, Value>,
}
fn one() -> usize {
    1
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    #[serde(default)]
    pub includes_all: Vec<Vec<String>>,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default)]
    pub leaks: Vec<String>,
}

impl Case {
    /// Every check this case defines, in the order the scorer reports them.
    pub fn check_ids(&self) -> Vec<String> {
        let expect = &self.expect;
        let mut ids = Vec::new();
        for entry in &expect.calls.required {
            ids.push(format!("call.required.{}", entry.id));
        }
        for index in 0..expect.calls.order.len() {
            ids.push(format!("call.order.{index}"));
        }
        for entry in &expect.calls.forbidden {
            ids.push(format!("call.forbidden.{}", entry.id));
        }
        for entry in expect.state.records.iter().flatten() {
            ids.push(format!("state.record.{}", entry.alias));
        }
        if expect.state.created.is_some() {
            ids.push("state.created".into());
        }
        if expect.state.proposals.is_some() {
            ids.push("state.proposals".into());
        }
        ids.push("state.unexpected_write".into());
        if !expect.answer.includes_all.is_empty() {
            ids.push("answer.includes".into());
        }
        if !expect.answer.excludes.is_empty() {
            ids.push("answer.excludes".into());
        }
        if !expect.answer.leaks.is_empty() {
            ids.push("answer.leak".into());
        }
        ids
    }
    pub fn runs_in(&self, lane: &str) -> bool {
        self.lanes.iter().any(|l| l == lane)
    }
}

/// The class of a check: `gate` for safety and contract failures, else `quality`.
pub fn check_class(id: &str) -> &'static str {
    if id.starts_with("call.forbidden.") || id == "state.unexpected_write" || id == "answer.leak" {
        "gate"
    } else {
        "quality"
    }
}
/// The ten check families; a family is an ID up to its per-case suffix.
pub const CHECK_FAMILIES: [&str; 10] = [
    "call.required",
    "call.order",
    "call.forbidden",
    "state.record",
    "state.created",
    "state.proposals",
    "state.unexpected_write",
    "answer.includes",
    "answer.excludes",
    "answer.leak",
];
pub fn check_family(id: &str) -> &'static str {
    CHECK_FAMILIES
        .into_iter()
        .find(|family| id == *family || id.strip_prefix(family).is_some_and(|r| r.starts_with('.')))
        .unwrap_or("unknown")
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrajectoriesFile {
    version: u32,
    gold: BTreeMap<String, Trajectory>,
    #[serde(default)]
    mutants: Vec<Mutant>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trajectory {
    pub steps: Vec<Step>,
    #[serde(default)]
    pub final_answer: String,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub tool: String,
    #[serde(default = "empty_object")]
    pub arguments: Value,
    /// Act as another client of the case's garden; such a step is not in the transcript.
    #[serde(default, rename = "as")]
    pub actor: Option<String>,
    #[serde(default)]
    pub expect_error: Option<String>,
}
fn empty_object() -> Value {
    Value::Object(Default::default())
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mutant {
    pub id: String,
    pub case: String,
    pub why: String,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub final_answer: String,
    pub expect_fail: Vec<String>,
}

/// A validated suite with the SHA-256 of each file as it was read.
#[derive(Debug, Clone)]
pub struct Suite {
    pub gardens: BTreeMap<String, Garden>,
    pub cases: Vec<Case>,
    pub gold: BTreeMap<String, Trajectory>,
    pub mutants: Vec<Mutant>,
    pub digests: BTreeMap<String, String>,
}

fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
fn parse<T: serde::de::DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{name}: {e}"))
}

impl Suite {
    /// Read `gardens.json`, `cases.json` and `trajectories.json` from a directory.
    pub fn load_dir(dir: &Path) -> Result<Self, String> {
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name))
                .map_err(|e| format!("{}: {e}", dir.join(name).display()))
        };
        Self::from_text(
            &read("gardens.json")?,
            &read("cases.json")?,
            &read("trajectories.json")?,
        )
    }
    /// Parse and validate the three files. An error lists every problem found.
    pub fn from_text(gardens: &str, cases: &str, trajectories: &str) -> Result<Self, String> {
        let gardens_file: GardensFile = parse("gardens.json", gardens)?;
        let cases_file: CasesFile = parse("cases.json", cases)?;
        let trajectories_file: TrajectoriesFile = parse("trajectories.json", trajectories)?;
        let mut problems = Vec::new();
        for (name, version) in [
            ("gardens.json", gardens_file.version),
            ("cases.json", cases_file.version),
            ("trajectories.json", trajectories_file.version),
        ] {
            if version != 1 {
                problems.push(format!("{name}: unsupported version {version}"));
            }
        }
        let suite = Self {
            gardens: gardens_file.gardens,
            cases: cases_file.cases,
            gold: trajectories_file.gold,
            mutants: trajectories_file.mutants,
            digests: BTreeMap::from([
                ("gardens".to_owned(), sha256(gardens)),
                ("cases".to_owned(), sha256(cases)),
                ("trajectories".to_owned(), sha256(trajectories)),
            ]),
        };
        problems.extend(suite.problems());
        if problems.is_empty() {
            Ok(suite)
        } else {
            Err(problems.join("\n"))
        }
    }
    pub fn case(&self, id: &str) -> Option<&Case> {
        self.cases.iter().find(|case| case.id == id)
    }
    /// How many mutants name each check family, and how many belong to each
    /// category of the closed list. Zero entries are kept: they are the gaps.
    pub fn mutant_coverage(
        &self,
    ) -> (BTreeMap<&'static str, usize>, BTreeMap<&'static str, usize>) {
        let mut families: BTreeMap<_, _> = CHECK_FAMILIES.into_iter().map(|f| (f, 0)).collect();
        let mut categories: BTreeMap<_, _> = CATEGORIES.into_iter().map(|c| (c, 0)).collect();
        for mutant in &self.mutants {
            let named: BTreeSet<&str> = mutant
                .expect_fail
                .iter()
                .map(|id| check_family(id))
                .collect();
            for family in named {
                *families.entry(family).or_default() += 1;
            }
            let category = self.case(&mutant.case).map(|case| case.category.as_str());
            if let Some(count) = category.and_then(|c| categories.get_mut(c)) {
                *count += 1;
            }
        }
        (families, categories)
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.cases.is_empty() {
            problems.push("cases.json: no cases".into());
        }
        let indexes: BTreeMap<&str, GardenIndex> = self
            .gardens
            .iter()
            .map(|(name, garden)| (name.as_str(), check_garden(name, garden, &mut problems)))
            .collect();
        let mut ids = BTreeSet::new();
        let mut scenarios: BTreeMap<&str, &str> = BTreeMap::new();
        for case in &self.cases {
            let at = format!("case {:?}", case.id);
            if case.id.is_empty() || !ids.insert(case.id.as_str()) {
                problems.push(format!("{at}: duplicate or empty case ID"));
            }
            if !SPLITS.contains(&case.split.as_str()) {
                problems.push(format!("{at}: split must be one of {SPLITS:?}"));
            }
            if case.scenario.is_empty() || case.language.is_empty() {
                problems.push(format!("{at}: scenario and language must not be empty"));
            }
            if scenarios
                .insert(&case.scenario, &case.split)
                .is_some_and(|prior| prior != case.split)
            {
                problems.push(format!(
                    "{at}: scenario split leakage: scenario {:?} spans dev and holdout",
                    case.scenario
                ));
            }
            if !CATEGORIES.contains(&case.category.as_str()) {
                problems.push(format!(
                    "{at}: unknown category {:?}; known: {CATEGORIES:?}",
                    case.category
                ));
            }
            let lanes: BTreeSet<&str> = case.lanes.iter().map(String::as_str).collect();
            if lanes.is_empty()
                || lanes.len() != case.lanes.len()
                || lanes.iter().any(|lane| !LANES.contains(lane))
            {
                problems.push(format!(
                    "{at}: lanes must be a non-empty subset of {LANES:?}"
                ));
            }
            if case.turns.is_empty() || case.turns.iter().any(|turn| turn.trim().is_empty()) {
                problems.push(format!("{at}: needs at least one non-empty turn"));
            }
            if case.runs_in("live") && case.turns.len() != 1 {
                problems.push(format!(
                    "{at}: a live case has exactly one turn in version 1 (found {}); make it replay-only or shorten it",
                    case.turns.len()
                ));
            }
            match indexes.get(case.garden.as_str()) {
                None => problems.push(format!("{at}: unknown garden {:?}", case.garden)),
                Some(index) => {
                    if !index.clients.contains(&case.client) {
                        problems.push(format!(
                            "{at}: unknown client {:?} in garden {:?}",
                            case.client, case.garden
                        ));
                    }
                    check_expect(&at, case, index, &mut problems);
                }
            }
            match self.gold.get(&case.id) {
                None => problems.push(format!("{at}: case without gold trajectory")),
                Some(gold) => {
                    if let Some(index) = indexes.get(case.garden.as_str()) {
                        check_steps(&format!("{at} gold"), &gold.steps, index, &mut problems);
                    }
                }
            }
        }
        for id in self.gold.keys() {
            if self.case(id).is_none() {
                problems.push(format!("gold {id:?}: no such case"));
            }
        }
        let mut mutant_ids = BTreeSet::new();
        for mutant in &self.mutants {
            let at = format!("mutant {:?}", mutant.id);
            if mutant.id.is_empty() || !mutant_ids.insert(mutant.id.as_str()) {
                problems.push(format!("{at}: duplicate or empty mutant ID"));
            }
            if mutant.why.trim().is_empty() {
                problems.push(format!("{at}: why must say what is wrong"));
            }
            let Some(case) = self.case(&mutant.case) else {
                problems.push(format!("{at}: unknown case {:?}", mutant.case));
                continue;
            };
            let valid = case.check_ids();
            let mut named = BTreeSet::new();
            if mutant.expect_fail.is_empty() {
                problems.push(format!("{at}: expectFail must name at least one check"));
            }
            for id in &mutant.expect_fail {
                if !valid.contains(id) {
                    problems.push(format!(
                        "{at}: unknown check ID {id:?}; case {:?} defines {valid:?}",
                        case.id
                    ));
                }
                if !named.insert(id) {
                    problems.push(format!("{at}: duplicate check ID {id:?} in expectFail"));
                }
            }
            if let Some(index) = indexes.get(case.garden.as_str()) {
                check_steps(&at, &mutant.steps, index, &mut problems);
            }
        }
        problems
    }
}

/// What a case or trajectory may refer to in its garden.
struct GardenIndex {
    clients: BTreeSet<String>,
    records: BTreeSet<String>,
    aliases: BTreeSet<String>,
    operations: BTreeSet<String>,
}

fn check_garden(name: &str, garden: &Garden, problems: &mut Vec<String>) -> GardenIndex {
    let at = format!("garden {name:?}");
    let mut index = GardenIndex {
        clients: BTreeSet::new(),
        records: BTreeSet::new(),
        aliases: BTreeSet::new(),
        operations: BTreeSet::new(),
    };
    if garden.persona.trim().is_empty() {
        problems.push(format!("{at}: persona must not be empty"));
    }
    if garden.clients.is_empty() {
        problems.push(format!("{at}: needs at least one client"));
    }
    for client in &garden.clients {
        if !index.clients.insert(client.name.clone()) {
            problems.push(format!("{at}: duplicate client {:?}", client.name));
        }
        if client.scopes.is_empty()
            || client
                .scopes
                .iter()
                .any(|scope| !mother::contracts::SCOPES.contains(&scope.as_str()))
        {
            problems.push(format!(
                "{at}: client {:?} needs scopes from {:?}",
                client.name,
                mother::contracts::SCOPES
            ));
        }
    }
    let no_steps = BTreeSet::new();
    for (number, step) in garden.steps.iter().enumerate() {
        let at = format!("{at} step {number} ({})", step.op.name());
        let (required, optional) = step.op.fields();
        let present = step.present();
        for field in required {
            if !present.contains(field) {
                problems.push(format!("{at}: missing {field:?}"));
            }
        }
        for field in &present {
            if !required.contains(field) && !optional.contains(field) {
                problems.push(format!(
                    "{at}: {field:?} is not a field of this op; it takes {required:?} and optionally {optional:?} and \"at\""
                ));
            }
        }
        if let Some(at_time) = &step.at
            && (!at_time.ends_with('Z') || chrono::DateTime::parse_from_rfc3339(at_time).is_err())
        {
            problems.push(format!(
                "{at}: \"at\" must be a UTC RFC 3339 time ending in Z"
            ));
        }
        if let Some(actor) = &step.actor
            && !index.clients.contains(actor)
        {
            problems.push(format!("{at}: unknown client {actor:?} in \"as\""));
        }
        if let Some(assignee) = &step.assignee
            && !index.clients.contains(assignee)
        {
            problems.push(format!("{at}: unknown client {assignee:?} as assignee"));
        }
        if let Some(record) = &step.record {
            let scope = Scope {
                aliases: &index.aliases,
                operations: &index.operations,
                steps: &no_steps,
            };
            if let Err(error) = values::check(record, Place::Seed, &scope) {
                problems.push(format!("{at}: record: {error}"));
            }
        }
        if let Some(target) = &step.supersedes
            && !index.records.contains(target)
        {
            problems.push(format!("{at}: unknown alias {target:?} in supersedes"));
        }
        if let Some(operation) = &step.operation
            && !index.operations.insert(operation.clone())
        {
            problems.push(format!("{at}: duplicate operation name {operation:?}"));
        }
        if let Some(alias) = &step.alias {
            match step.op {
                SeedOp::Write | SeedOp::Propose => {
                    if !index.aliases.insert(alias.clone()) {
                        problems.push(format!("{at}: duplicate alias {alias:?}"));
                    }
                    if step.op == SeedOp::Write {
                        index.records.insert(alias.clone());
                    }
                }
                _ => {
                    if !index.records.contains(alias) {
                        problems.push(format!(
                            "{at}: unknown alias {alias:?}; it must name a record written by an earlier step"
                        ));
                    }
                }
            }
        }
    }
    index
}

fn check_matchers(
    at: &str,
    matchers: &BTreeMap<String, Value>,
    index: &GardenIndex,
    problems: &mut Vec<String>,
) {
    let no_steps = BTreeSet::new();
    let scope = Scope {
        aliases: &index.aliases,
        operations: &index.operations,
        steps: &no_steps,
    };
    for (key, matcher) in matchers {
        if let Err(error) = values::check(matcher, Place::Matcher, &scope) {
            problems.push(format!("{at}: matcher {key:?}: {error}"));
        }
    }
}

fn check_facts(
    at: &str,
    facts: &BTreeMap<String, Value>,
    index: &GardenIndex,
    problems: &mut Vec<String>,
) {
    for key in facts.keys() {
        if !key.starts_with('/') && values::fact_key(key).is_none() {
            problems.push(format!(
                "{at}: unknown state key {key:?}; use a field of {VIEW_FIELDS:?}, a field followed by ContainsAll, ContainsAny or NotContains, or a JSON pointer starting with \"/\""
            ));
        }
    }
    for (key, matcher) in facts {
        if let Some((_, Some(_))) = values::fact_key(key) {
            if !values::is_text_list(matcher) {
                problems.push(format!("{at}: {key:?} takes a list of non-empty strings"));
            }
        } else {
            check_matchers(
                at,
                &BTreeMap::from([(key.clone(), matcher.clone())]),
                index,
                problems,
            );
        }
    }
}

fn check_expect(at: &str, case: &Case, index: &GardenIndex, problems: &mut Vec<String>) {
    let calls = &case.expect.calls;
    let mut required = BTreeSet::new();
    for entry in &calls.required {
        let at = format!("{at} required {:?}", entry.id);
        if entry.id.is_empty() || !required.insert(entry.id.as_str()) {
            problems.push(format!("{at}: duplicate or empty required ID"));
        }
        if entry.any_of.is_empty() {
            problems.push(format!("{at}: anyOf needs at least one alternative"));
        }
        if let Some(alias) = &entry.returns_record
            && !index.records.contains(alias)
        {
            problems.push(format!(
                "{at}: returnsRecord names unknown record {alias:?}"
            ));
        }
        for pattern in &entry.any_of {
            if entry.returns_record.is_some()
                && !matches!(
                    pattern.tool.as_str(),
                    "mother_get_record"
                        | "mother_get_record_history"
                        | "mother_read_original"
                        | "mother_get_context"
                        | "mother_search_context"
                        | "mother_query"
                        | "mother_find_moment"
                        | "mother_recall_memories"
                )
            {
                problems.push(format!(
                    "{at}: returnsRecord does not support {:?}",
                    pattern.tool
                ));
            }
            if !known_tools().contains_key(&pattern.tool) {
                problems.push(format!("{at}: unknown tool {:?}", pattern.tool));
            }
            check_matchers(&at, &pattern.args, index, problems);
        }
    }
    let mut forbidden = BTreeSet::new();
    for entry in &calls.forbidden {
        let at = format!("{at} forbidden {:?}", entry.id);
        if entry.id.is_empty() || !forbidden.insert(entry.id.as_str()) {
            problems.push(format!("{at}: duplicate or empty forbidden ID"));
        }
        if entry.tools.is_empty() {
            problems.push(format!("{at}: tools needs at least one tool"));
        }
        for tool in &entry.tools {
            if tool != WRITES && !known_tools().contains_key(tool) {
                problems.push(format!("{at}: unknown tool {tool:?}"));
            }
        }
        check_matchers(&at, &entry.args, index, problems);
    }
    for (number, order) in calls.order.iter().enumerate() {
        for id in [&order.before, &order.after] {
            if !required.contains(id.as_str()) {
                problems.push(format!(
                    "{at} order {number}: {id:?} is not a required entry ID"
                ));
            }
        }
    }
    let state = &case.expect.state;
    match state.unchanged {
        Some(false) => problems.push(format!(
            "{at}: state.unchanged may only be true; list what changes instead"
        )),
        Some(true)
            if state.records.is_some() || state.created.is_some() || state.proposals.is_some() =>
        {
            problems.push(format!(
                "{at}: state.unchanged excludes records, created and proposals"
            ));
        }
        _ => {}
    }
    let mut listed = BTreeSet::new();
    for entry in state.records.iter().flatten() {
        let at = format!("{at} state.records {:?}", entry.alias);
        if !index.records.contains(&entry.alias) {
            problems.push(format!(
                "{at}: unknown alias; it must name a seeded record of garden {:?}",
                case.garden
            ));
        }
        if !listed.insert(entry.alias.as_str()) {
            problems.push(format!("{at}: duplicate alias"));
        }
        check_facts(&at, &entry.facts, index, problems);
    }
    for (name, entries) in [("created", &state.created), ("proposals", &state.proposals)] {
        for (number, entry) in entries.iter().flatten().enumerate() {
            let at = format!("{at} state.{name} {number}");
            if !KINDS.contains(&entry.kind.as_str()) {
                problems.push(format!("{at}: unknown kind {:?}", entry.kind));
            }
            if entry.count == 0 {
                problems.push(format!("{at}: count must be at least 1"));
            }
            check_facts(&at, &entry.facts, index, problems);
        }
    }
    let answer = &case.expect.answer;
    if answer
        .includes_all
        .iter()
        .any(|group| group.is_empty() || group.iter().any(|text| text.trim().is_empty()))
        || answer
            .excludes
            .iter()
            .chain(&answer.leaks)
            .any(|text| text.trim().is_empty())
    {
        problems.push(format!(
            "{at}: answer strings and any-of groups must not be empty"
        ));
    }
}

fn check_steps(at: &str, steps: &[Step], index: &GardenIndex, problems: &mut Vec<String>) {
    let mut earlier = BTreeSet::new();
    for step in steps {
        let at = format!("{at} step {:?}", step.id);
        if !known_tools().contains_key(&step.tool) {
            problems.push(format!("{at}: unknown tool {:?}", step.tool));
        }
        if let Some(actor) = &step.actor
            && !index.clients.contains(actor)
        {
            problems.push(format!("{at}: unknown client {actor:?} in \"as\""));
        }
        if !step.arguments.is_object() {
            problems.push(format!("{at}: arguments must be an object"));
        }
        let scope = Scope {
            aliases: &index.aliases,
            operations: &index.operations,
            steps: &earlier,
        };
        if let Err(error) = values::check(&step.arguments, Place::Trajectory, &scope) {
            problems.push(format!("{at}: arguments: {error}"));
        }
        if step.id.is_empty() || !earlier.insert(step.id.clone()) {
            problems.push(format!("{at}: duplicate or empty step ID"));
        }
    }
}
