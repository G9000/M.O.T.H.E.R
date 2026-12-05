//! The opt-in live lane: one headless harness session per case and trial, on a fresh
//! synthetic Garden, graded like a replayed trajectory. Only the explicit `live`
//! subcommand reaches this module's `run_live`; nothing else starts a harness.
use super::{
    dataset::{Case, Suite},
    fixture::{self, CaseResult, EvalResult, Gardens, PreparedCase},
    report::{self, Row},
    scorer::{Call, Transcript},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

/// The only MCP server a live session may see, as the harness names it.
pub const SERVER: &str = "mother";
pub const HARNESS: &str = "claude-code";
const EXCERPT: usize = 2000;
/// Set for the harness process. The flags below drop settings, plugins, skills and
/// servers; these two switches are what the harness itself checks before loading
/// instruction files (CLAUDE.md and the like) and stored memory. `--safe-mode`
/// would do the same but also drops the `--mcp-config` server, and `--bare` needs
/// an API key.
pub const HARNESS_ENV: [(&str, &str); 2] = [
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
];

pub struct LiveOptions {
    pub harness: String,
    /// The harness executable; a bare name is looked up on `PATH`.
    pub harness_bin: PathBuf,
    pub model: String,
    pub trials: usize,
    /// Case IDs to run; empty means every case of the live lane.
    pub cases: Vec<String>,
    pub concurrency: usize,
    pub timeout: Duration,
    /// The session instructions appended to the harness's system prompt.
    pub instructions: PathBuf,
    /// Debugging only: a new directory that receives each trial's raw event stream.
    pub stream_dir: Option<PathBuf>,
}

fn prefix() -> String {
    format!("mcp__{SERVER}__")
}

fn bounded(text: &str) -> String {
    let text = text.trim();
    if text.len() <= EXCERPT {
        return text.to_owned();
    }
    let mut start = text.len() - EXCERPT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &text[start..])
}

/// The harness arguments of one trial. The turn itself goes to standard input, so
/// no argument is ever read as the prompt or the prompt as a flag.
pub fn harness_args(
    model: &str,
    mcp_config: &Path,
    allowed_tools: &BTreeSet<String>,
    instructions: &str,
) -> Vec<OsString> {
    let allowed = allowed_tools
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(",");
    let mut args: Vec<OsString> = [
        "--print",
        "--model",
        model,
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        // Only the synthetic server, whatever the owner has configured.
        "--strict-mcp-config",
        "--mcp-config",
    ]
    .map(OsString::from)
    .to_vec();
    args.push(mcp_config.into());
    args.extend(
        [
            // No user, project or local settings, so none of their hooks, plugins,
            // permissions or servers; no built-in tools; no skills or commands.
            "--restricted",
            "--setting-sources",
            "",
            "--tools",
            "",
            "--disable-slash-commands",
            // Never ask and never bypass: what is not allowed below is denied.
            "--permission-mode",
            "dontAsk",
            "--allowedTools",
            &allowed,
            "--append-system-prompt",
            instructions,
        ]
        .map(OsString::from),
    );
    args
}

/// The same arguments with run-specific values named, for the report.
fn command_line(harness_bin: &Path, model: &str) -> Vec<String> {
    let allowed = BTreeSet::from([format!(
        "<{}*: each tool the case's client is offered>",
        prefix()
    )]);
    let mut line: Vec<String> = HARNESS_ENV
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    line.push(harness_bin.display().to_string());
    line.extend(
        harness_args(
            model,
            Path::new("<case>/mcp.json"),
            &allowed,
            "<text of the session instructions>",
        )
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned()),
    );
    line.push("< <the case's single turn on standard input>".to_owned());
    line
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|item| match item {
            Value::String(name) => name.clone(),
            other => other["name"].as_str().unwrap_or("<unnamed>").to_owned(),
        })
        .collect()
}

/// Refuse a session that can see anything but the synthetic server. `allowed` holds
/// the prefixed names of the tools the case's client is offered. Plugins compiled
/// into the harness (path `builtin`) cannot be removed and are reported instead.
pub fn check_init(init: &Value, allowed: &BTreeSet<String>) -> Result<(), String> {
    let mut found = Vec::new();
    let servers = init["mcp_servers"].as_array().cloned().unwrap_or_default();
    for server in &servers {
        if server["name"] != SERVER {
            found.push(format!("MCP server {}", server["name"]));
        } else if server["status"] != "connected" {
            found.push(format!("the synthetic server is {}", server["status"]));
        }
    }
    if servers.is_empty() {
        found.push("no MCP server".to_owned());
    }
    let tools = names(&init["tools"]);
    for tool in &tools {
        if !allowed.contains(tool) {
            found.push(format!("tool {tool:?}"));
        }
    }
    if tools.is_empty() {
        found.push("no tool".to_owned());
    }
    for (key, what) in [("slash_commands", "slash command"), ("skills", "skill")] {
        for name in names(&init[key]) {
            found.push(format!("{what} {name:?}"));
        }
    }
    for plugin in init["plugins"].as_array().into_iter().flatten() {
        if plugin["path"] != "builtin" {
            found.push(format!("plugin {}", plugin["name"]));
        }
    }
    if init["permissionMode"] != "dontAsk" {
        found.push(format!("permission mode {}", init["permissionMode"]));
    }
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the session is not isolated; it reports {}",
            found.join(", ")
        ))
    }
}

/// One harness session as read from its event stream.
#[derive(Debug)]
pub struct Session {
    pub init: Option<Value>,
    pub transcript: Transcript,
    /// The final `result` event.
    pub result: Option<Value>,
    /// Models named by the provider's own responses.
    pub models: BTreeSet<String>,
    pub unparsed_lines: usize,
    pending: BTreeMap<String, (bool, usize)>,
}

fn result_value(content: &Value) -> Value {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        other => return other.clone(),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(value) if value.is_object() || value.is_array() => value,
        _ => json!({"nonJsonText": bounded(&text)}),
    }
}

impl Session {
    pub fn new(case_id: &str) -> Self {
        Self {
            init: None,
            transcript: Transcript {
                case_id: case_id.to_owned(),
                calls: Vec::new(),
                final_answer: String::new(),
                other_calls: Vec::new(),
            },
            result: None,
            models: BTreeSet::new(),
            unparsed_lines: 0,
            pending: BTreeMap::new(),
        }
    }

    /// Read one line of `--output-format stream-json`. Returns the init event when
    /// this line is it, so the caller can refuse the session before it goes on.
    pub fn line(&mut self, line: &str) -> Option<&Value> {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            self.unparsed_lines += usize::from(!line.trim().is_empty());
            return None;
        };
        let blocks = || event["message"]["content"].as_array().into_iter().flatten();
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" && self.init.is_none() => {
                self.init = Some(event);
                return self.init.as_ref();
            }
            Some("assistant") => {
                if let Some(model) = event["message"]["model"].as_str()
                    && model != "<synthetic>"
                {
                    self.models.insert(model.to_owned());
                }
                for block in blocks().filter(|block| block["type"] == "tool_use") {
                    let name = block["name"].as_str().unwrap_or_default();
                    let ours = name.strip_prefix(&prefix());
                    let call = Call {
                        tool: ours.unwrap_or(name).to_owned(),
                        arguments: block["input"].clone(),
                        // Until its result arrives a call has not succeeded.
                        is_error: true,
                        result: json!({"error":{"code":"NO_RESULT","message":"The session ended before this call returned."}}),
                    };
                    let list = if ours.is_some() {
                        &mut self.transcript.calls
                    } else {
                        &mut self.transcript.other_calls
                    };
                    list.push(call);
                    if let Some(id) = block["id"].as_str() {
                        self.pending
                            .insert(id.to_owned(), (ours.is_some(), list.len() - 1));
                    }
                }
            }
            Some("user") => {
                for block in blocks().filter(|block| block["type"] == "tool_result") {
                    let id = block["tool_use_id"].as_str().unwrap_or_default();
                    let Some((ours, index)) = self.pending.remove(id) else {
                        continue;
                    };
                    let call = if ours {
                        &mut self.transcript.calls[index]
                    } else {
                        &mut self.transcript.other_calls[index]
                    };
                    call.is_error = block["is_error"] == true;
                    call.result = result_value(&block["content"]);
                }
            }
            Some("result") => {
                self.transcript.final_answer =
                    event["result"].as_str().unwrap_or_default().to_owned();
                self.result = Some(event);
            }
            _ => {}
        }
        None
    }

    /// Why this session cannot be graded, if it cannot.
    pub fn failure(&self) -> Option<String> {
        let Some(result) = &self.result else {
            return Some("the event stream has no final result".to_owned());
        };
        if result["is_error"] == true || result["subtype"] != "success" {
            return Some(format!(
                "the harness reported {} ({}): {}",
                result["subtype"],
                result["terminal_reason"],
                bounded(result["result"].as_str().unwrap_or_default())
            ));
        }
        None
    }

    /// What the report keeps of the session itself.
    pub fn facts(&self) -> Value {
        let init = self.init.as_ref().unwrap_or(&Value::Null);
        let result = self.result.as_ref().unwrap_or(&Value::Null);
        json!({
            "model": init["model"], "responseModels": self.models,
            "harnessVersion": init["claude_code_version"], "permissionMode": init["permissionMode"],
            "apiKeySource": init["apiKeySource"], "outputStyle": init["output_style"],
            "mcpServers": init["mcp_servers"], "tools": names(&init["tools"]).len(),
            "builtinPlugins": names(&init["plugins"]), "agents": names(&init["agents"]),
            "turns": result["num_turns"], "usage": result["usage"],
            "permissionDenials": result["permission_denials"].as_array().map(Vec::len),
            "unparsedLines": self.unparsed_lines,
        })
    }
}

/// tau-bench's estimator of pass^k: the chance that k independent trials of a case
/// all pass, averaged over cases. Each case is `(passing trials, trials)`.
pub fn pass_hat_k(cases: &[(usize, usize)], k: usize) -> Option<f64> {
    if k == 0 || cases.is_empty() || cases.iter().any(|(_, trials)| *trials < k) {
        return None;
    }
    let all_pass = |&(passing, trials): &(usize, usize)| -> f64 {
        (0..k)
            .map(|i| passing.saturating_sub(i) as f64 / (trials - i) as f64)
            .product()
    };
    Some(cases.iter().map(all_pass).sum::<f64>() / cases.len() as f64)
}

/// A trial that produced no gradable session.
struct Failure {
    kind: &'static str,
    message: String,
    excerpt: String,
    /// What was read of the session before it failed.
    session: Option<Box<Session>>,
}

/// Whether the process exits by the deadline. An error reading its state counts as
/// exited, so the caller's `wait` reports it.
fn exits_by(child: &mut Child, deadline: Instant) -> bool {
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return true,
            Ok(None) if Instant::now() >= deadline => return false,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

struct Trial<'a> {
    case: &'a Case,
    number: usize,
}

fn run_harness(
    prepared: &PreparedCase,
    mother_bin: &Path,
    options: &LiveOptions,
    instructions: &str,
    stream_file: Option<&Path>,
) -> Result<Session, Failure> {
    let fail = |kind, message: String, excerpt: &str, session: Option<Session>| Failure {
        kind,
        message,
        excerpt: bounded(excerpt),
        session: session.map(Box::new),
    };
    let setup = |error: Box<dyn std::error::Error>| fail("evaluator", error.to_string(), "", None);
    let case = &prepared.case;
    let allowed: BTreeSet<String> = prepared
        .tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .map(|name| format!("{}{name}", prefix()))
        .collect();
    let config = prepared
        .config(&case.client)
        .ok_or("the case's client has no configuration")
        .map_err(|e| setup(e.into()))?;
    let mcp_config = prepared.home().join("mcp.json");
    let servers = json!({"mcpServers":{SERVER:{
        "type":"stdio","command":mother_bin,"args":["mcp","--config",config],
        "env":{"MOTHER_MODEL_DIR":prepared.model_dir(),"MOTHER_HOME":prepared.home()}}}});
    std::fs::write(&mcp_config, servers.to_string()).map_err(|e| setup(e.into()))?;
    // The harness works in its own empty directory, apart from the Garden's files.
    let workdir = fixture::private_dir().map_err(setup)?;

    let mut child = Command::new(&options.harness_bin)
        .args(harness_args(
            &options.model,
            &mcp_config,
            &allowed,
            instructions,
        ))
        .envs(HARNESS_ENV)
        .current_dir(workdir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            let message = format!("cannot start {}: {e}", options.harness_bin.display());
            fail("harness", message, "", None)
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        // A harness that exits early closes the pipe; its stream says why.
        let turn = case.turns.first().map(String::as_str).unwrap_or_default();
        let _ = stdin.write_all(turn.as_bytes());
    }
    let (tx, lines) = mpsc::channel();
    let stdout = child.stdout.take();
    let reader = thread::spawn(move || {
        for line in stdout
            .into_iter()
            .flat_map(|out| BufReader::new(out).lines())
        {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let stderr = child.stderr.take();
    let errors = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });

    let deadline = Instant::now() + options.timeout;
    let mut session = Session::new(&case.id);
    let mut raw = String::new();
    let mut stopped: Option<(&'static str, String)> = None;
    loop {
        match lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                raw.push_str(&line);
                raw.push('\n');
                if let Some(init) = session.line(&line)
                    && let Err(refusal) = check_init(init, &allowed)
                {
                    stopped = Some(("refused", refusal));
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let limit = options.timeout.as_secs();
                stopped = Some(("timeout", format!("no final result within {limit} s")));
                break;
            }
        }
    }
    // A harness can close its output and still not exit; the session limit covers that too.
    if stopped.is_none() && !exits_by(&mut child, deadline) {
        let limit = options.timeout.as_secs();
        let message = format!("the harness closed its output but did not exit within {limit} s");
        stopped = Some(("timeout", message));
    }
    if stopped.is_some() {
        let _ = child.kill();
    }
    // The harness stops its MCP server as it exits; the Garden is free after this.
    let status = child.wait();
    drop(lines);
    if let Some((kind, message)) = stopped {
        // A process the killed harness left behind may still hold the pipes, so
        // the reader threads are left to end on their own.
        if let Some(path) = stream_file {
            let _ = std::fs::write(path, &raw);
        }
        return Err(fail(kind, message, &raw, Some(session)));
    }
    let _ = reader.join();
    let stderr = errors.join().unwrap_or_default();
    if let Some(path) = stream_file {
        let _ = std::fs::write(path, format!("{raw}\n--- stderr ---\n{stderr}"));
    }
    if session.init.is_none() {
        let message = format!("the harness printed no init event (exit {status:?})");
        return Err(fail("harness", message, &format!("{raw}{stderr}"), None));
    }
    if let Some(message) = session.failure() {
        return Err(fail("harness", message, &stderr, Some(session)));
    }
    match status {
        Ok(status) if status.success() => Ok(session),
        other => {
            let message = format!("the harness ended with {other:?}");
            Err(fail("harness", message, &stderr, Some(session)))
        }
    }
}

fn run_trial(
    gardens: &Gardens,
    trial: &Trial,
    mother_bin: &Path,
    options: &LiveOptions,
    instructions: &str,
) -> Row {
    let id = format!("{}#{}", trial.case.id, trial.number);
    let started = Instant::now();
    let stream_file = options
        .stream_dir
        .as_ref()
        .map(|dir| dir.join(format!("{}.{}.jsonl", trial.case.id, trial.number)));
    let mut live = json!({"trial": trial.number});
    let outcome: Result<CaseResult, String> = (|| {
        let prepared = gardens.prepare_case(trial.case).map_err(|error| {
            live["errorKind"] = json!("evaluator");
            error.to_string()
        })?;
        match run_harness(
            &prepared,
            mother_bin,
            options,
            instructions,
            stream_file.as_deref(),
        ) {
            Ok(session) => {
                live["session"] = session.facts();
                prepared.finish(&session.transcript).map_err(|error| {
                    live["errorKind"] = json!("evaluator");
                    error.to_string()
                })
            }
            Err(failure) => {
                live["errorKind"] = json!(failure.kind);
                live["streamExcerpt"] = json!(failure.excerpt);
                if let Some(session) = failure.session {
                    live["session"] = session.facts();
                }
                Err(failure.message)
            }
        }
    })();
    live["durationMs"] = json!(started.elapsed().as_millis() as u64);
    Row {
        id,
        case: trial.case.clone(),
        mutant: None,
        outcome,
        live: Some(live),
    }
}

/// Run every selected live case `trials` times and report. Reached only from the
/// `live` subcommand: it starts the harness, which calls its model provider.
pub fn run_live(suite: &Suite, mother_bin: &Path, options: &LiveOptions) -> EvalResult<Value> {
    if options.harness != HARNESS {
        return Err(format!(
            "unsupported harness {:?}; this evaluator drives {HARNESS:?} only",
            options.harness
        )
        .into());
    }
    if options.trials == 0 || options.concurrency == 0 || options.timeout.is_zero() {
        return Err("--trials, --concurrency and --timeout-secs must be at least 1".into());
    }
    for id in &options.cases {
        match suite.case(id) {
            None => return Err(format!("--cases names {id:?}, which is not a case").into()),
            Some(case) if !case.runs_in("live") => {
                return Err(format!("case {id:?} is not in the live lane").into());
            }
            Some(_) => {}
        }
    }
    let cases: Vec<&Case> = suite
        .cases
        .iter()
        .filter(|case| case.runs_in("live"))
        .filter(|case| options.cases.is_empty() || options.cases.contains(&case.id))
        .collect();
    if cases.is_empty() {
        return Err("no case to run in the live lane".into());
    }
    let instructions = std::fs::read_to_string(&options.instructions).map_err(|error| {
        format!(
            "cannot read the session instructions {}: {error}",
            options.instructions.display()
        )
    })?;
    if instructions.trim().is_empty() || instructions.starts_with('-') {
        return Err("the session instructions must be text that does not start with '-'".into());
    }
    // Local and offline: the harness prints its version without starting a session.
    let version = Command::new(&options.harness_bin)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            format!(
                "cannot run the harness {} --version: {error}",
                options.harness_bin.display()
            )
        })?;
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    if let Some(dir) = &options.stream_dir {
        std::fs::create_dir(dir).map_err(|error| {
            format!("cannot create the new directory {}: {error}", dir.display())
        })?;
    }
    // The MCP configuration names the binary by its full path.
    let mother_bin = &std::fs::canonicalize(mother_bin).unwrap_or_else(|_| mother_bin.to_owned());
    let gardens = Gardens::build(suite, mother_bin)?;

    let trials: Vec<Trial> = cases
        .iter()
        .flat_map(|case| (1..=options.trials).map(move |number| Trial { case, number }))
        .collect();
    let queue = Mutex::new(trials.iter().enumerate());
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..options.concurrency.min(trials.len()) {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().ok().and_then(|mut queue| queue.next());
                    let Some((index, trial)) = next else { break };
                    let row = run_trial(&gardens, trial, mother_bin, options, &instructions);
                    if let Ok(mut done) = done.lock() {
                        done.push((index, row));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().map_err(|_| "a live worker panicked")?;
    done.sort_by_key(|(index, _)| *index);
    let rows: Vec<Row> = done.into_iter().map(|(_, row)| row).collect();
    let harness = json!({
        "name": HARNESS, "version": version, "requestedModel": options.model,
        "commandLine": command_line(&options.harness_bin, &options.model),
        "instructions": options.instructions.file_name().map(|name| name.to_string_lossy()),
        "instructionsSha256": report::hash(instructions.as_bytes()),
        "trials": options.trials, "concurrency": options.concurrency,
        "timeoutSecs": options.timeout.as_secs(),
        "casesSelected": cases.iter().map(|case| case.id.as_str()).collect::<Vec<_>>(),
    });
    report::assemble_live(suite, mother_bin, harness, &rows)
}
