//! Opt-in capture of explicitly selected passages and narrowly selected Claude Code turns.
mod controls;
mod people;
mod selected;
mod source;
mod submission;
mod suggest;

pub(crate) use people::person;
pub(crate) use selected::{Saved, Space, projection, saved, search_content};

pub(crate) fn excluded_from_curation(text: &str) -> bool {
    source::excludes(text)
        || saved(text).is_some_and(|source| source.user_texts().any(source::excludes))
}

pub(crate) fn sensitive_for_curation(text: &str) -> bool {
    source::sensitive(text)
}

/// Prepare only the caller-selected evidence. Submission still goes through
/// mother_propose_memory with its usual workspace, destination and scope checks.
pub(crate) fn extract(
    input: &serde_json::Value,
    workspace: &serde_json::Value,
) -> Result<serde_json::Value> {
    suggest::suggest(serde_json::to_vec(input)?.as_slice(), Some(workspace))
}

use crate::{
    config::{check_private_output, read_json},
    error::{Error, Result},
    private_paths::owner_directory,
    service::{LocalClient, ServiceClientConfig, load_service_config},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use source::{Scan, read_hook, scan};
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    enabled: bool,
    transcript_dir: Option<PathBuf>,
    state_dir: Option<PathBuf>,
    service_config: Option<PathBuf>,
    /// Stable host conversation binding. Omission preserves a legacy opted-in adapter.
    conversation_id: Option<String>,
    /// An additional local restriction; it never broadens the owner's server policy.
    save_memories: Option<controls::Saving>,
}

fn policy(path: &Path) -> Result<Policy> {
    check_private_output(path)?;
    let policy: Policy = serde_json::from_value(read_json(path, 16_384)?)?;
    if let Some(id) = policy.conversation_id.as_deref() {
        controls::validate_id(id)?;
    }
    Ok(policy)
}

impl Policy {
    fn permits_capture(&self) -> bool {
        self.enabled && self.save_memories != Some(controls::Saving::Off)
    }
}

fn conversation_id(policy: &Policy, config: &ServiceClientConfig) -> Result<Option<String>> {
    if let (Some(local), Some(bound)) = (&policy.conversation_id, &config.conversation_id)
        && local != bound
    {
        return Err(capture_error(
            "Capture policy and private client configuration name different conversations.",
        ));
    }
    Ok(policy
        .conversation_id
        .clone()
        .or_else(|| config.conversation_id.clone()))
}

/// Create a private capture policy without replacing an existing owner's choices.
/// Active capture requires an explicitly selected conversation whose destination and
/// personal/work opt-ins are configured in the owner controls.
pub fn initialize_policy(path: &Path, input: impl Read) -> Result<serde_json::Value> {
    let candidate: Policy = selected::read_conversation(input)?;
    if candidate.permits_capture() && candidate.conversation_id.is_none() {
        return Err(capture_error(
            "New capture setup requires an explicit conversation binding. Choose saving off to continue without saving.",
        ));
    }
    if let Some(id) = candidate.conversation_id.as_deref() {
        controls::validate_id(id)?;
    }
    if candidate.permits_capture() {
        let state = candidate
            .state_dir
            .as_deref()
            .filter(|p| p.is_absolute())
            .ok_or_else(|| capture_error("Choose an absolute private capture state directory."))?;
        owner_directory(state)?;
        let config_path = candidate
            .service_config
            .as_deref()
            .ok_or_else(|| capture_error("Choose a private service configuration."))?;
        check_private_output(config_path)?;
        let config = load_service_config(config_path)?;
        let conversation = conversation_id(&candidate, &config)?;
        let call = capture_transport(&config)?;
        let selection = controls::Selection::read(&call, conversation.as_deref())?;
        if selection.as_ref().is_none_or(|s| !s.permits_capture()) {
            return Err(capture_error(
                "Enable saving for the selected destination in owner controls first.",
            ));
        }
    }
    check_private_output(path)?;
    let mut file = crate::config::create_private_file(path)?;
    serde_json::to_writer(&mut file, &candidate)?;
    file.sync_all()?;
    Ok(
        serde_json::json!({"created":true,"enabled":candidate.permits_capture(),
        "conversationId":candidate.conversation_id,"reviewRequired":true,
        "note":"M.O.T.H.E.R memory saving is separate from the host app's conversation history. Existing owner choices are never overwritten by setup."}),
    )
}

/// An explicit Claude Code end-of-session invocation or bounded historical scan.
pub enum CaptureRequest {
    /// Read one owner-selected conversation from stdin.
    Select,
    SessionEnd {
        session: Option<Uuid>,
    },
    Backfill {
        from: NaiveDate,
        before: NaiveDate,
        submit: bool,
    },
}

/// Content-free coverage and submission counts for the selected source and window.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureReport {
    enabled: bool,
    preview: bool,
    from: Option<NaiveDate>,
    before: Option<NaiveDate>,
    coverage: Scan,
    submitted: usize,
    previously_submitted: usize,
    operation_ids: Vec<String>,
    skipped_conflicts: usize,
    paused: bool,
    /// This adapter submits proposals; accepted memories still require owner review.
    review_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    destination: Option<serde_json::Value>,
}

enum Candidate {
    Claude(source::Candidate),
    Selected(selected::Selection),
}

impl Candidate {
    fn operation(&self) -> String {
        match self {
            Self::Claude(turn) => turn.operation().to_string(),
            Self::Selected(selection) => selection.operation_id.clone(),
        }
    }
}

fn capture_error(message: &str) -> Error {
    Error::domain("CAPTURE_UNAVAILABLE", message)
}

/// Preview source-backed drafts from stdin without consulting policy, storage, or a host.
pub fn suggest(input: impl Read) -> Result<serde_json::Value> {
    suggest::suggest(input, None)
}

/// Inspect journaled capture operations, or explicitly retry a single original
/// request. Only counts and operation/proposal/record identifiers leave this path.
pub fn recovery(path: &Path, operation: Option<Uuid>, retry: bool) -> Result<serde_json::Value> {
    let initial = policy(path)?;
    if retry && (!initial.permits_capture() || operation.is_none()) {
        return Err(capture_error(
            "Retry requires an enabled capture policy and one original operation UUID.",
        ));
    }
    let state = initial
        .state_dir
        .as_deref()
        .filter(|p| p.is_absolute())
        .ok_or_else(|| capture_error("Select an absolute private capture state directory."))?;
    owner_directory(state)?;
    let config_path = initial
        .service_config
        .as_deref()
        .ok_or_else(|| capture_error("Select a private service configuration."))?;
    check_private_output(config_path)?;
    let config = load_service_config(config_path)?;
    let conversation = conversation_id(&initial, &config)?;
    let raw_call = capture_transport(&config)?;
    let controls = if retry {
        controls::Selection::read(&raw_call, conversation.as_deref())?
    } else {
        None
    };
    if controls.as_ref().is_some_and(|c| !c.permits_capture()) {
        return Err(capture_error(
            "Saving is off for this conversation. Existing captures remain unchanged.",
        ));
    }
    let call = |method: &str, args: &serde_json::Value| {
        controls::call(
            &raw_call,
            conversation.as_deref(),
            controls.as_ref(),
            method,
            args,
        )
    };
    let sink = submission::Inbox::new(
        &call,
        state,
        &config.client_id,
        &config.workspace_id,
        &config.generation,
    )
    .with_binding(controls.as_ref().map(controls::Selection::binding));
    sink.recover(operation, retry, || {
        Ok(policy(path)? == initial
            && controls::unchanged(&raw_call, conversation.as_deref(), controls.as_ref())?)
    })
}

fn capture_transport(
    config: &ServiceClientConfig,
) -> Result<impl Fn(&str, &serde_json::Value) -> Result<serde_json::Value>> {
    let service = match LocalClient::new(config.clone()) {
        Ok(service) => Some(service),
        Err(e) if e.code() == "STORE_UNAVAILABLE" => None,
        Err(e) => return Err(e),
    };
    Ok(move |name: &str, args: &serde_json::Value| {
        service
            .as_ref()
            .ok_or_else(|| {
                Error::domain(
                    "STORE_UNAVAILABLE",
                    "Cannot reach the configured owner service.",
                )
            })?
            .call(name, args)
    })
}

/// Read selected input or one configured Claude Code source and optionally submit for review.
/// Each invocation reloads owner policy and checks the same policy before each submission.
pub fn run(path: &Path, request: CaptureRequest, hook_input: impl Read) -> Result<CaptureReport> {
    let initial = policy(path)?;
    let mut report = CaptureReport {
        enabled: initial.permits_capture(),
        review_required: true,
        ..CaptureReport::default()
    };
    let mut window = None;
    if let CaptureRequest::Backfill {
        from,
        before,
        submit,
    } = &request
    {
        let days = (*before - *from).num_days();
        if !(1..=366).contains(&days) {
            return Err(capture_error(
                "Choose a UTC date range of one through 366 days.",
            ));
        }
        window = Some((*from, *before));
        report.from = Some(*from);
        report.before = Some(*before);
        report.preview = !submit;
    }
    if !initial.permits_capture() {
        return Ok(report);
    }
    if policy(path)? != initial {
        return Err(capture_error(
            "The policy changed during startup; restart capture.",
        ));
    }
    // Consent can change while disconnected, including for a previously unbound
    // source. Verify current policy before reading text or retaining an offline draft.
    let config_path = initial.service_config.as_deref().ok_or_else(|| {
        capture_error(
            "Select a private service client configuration to verify current saving choices.",
        )
    })?;
    check_private_output(config_path)?;
    let config = load_service_config(config_path)?;
    let conversation = conversation_id(&initial, &config)?;
    let raw_call = capture_transport(&config)?;
    let controls = controls::Selection::read(&raw_call, conversation.as_deref())?;
    if let Some(selection) = &controls {
        report.destination = selection.destination.clone();
        if !selection.permits_capture() {
            report.enabled = false;
            report.paused = true;
            return Ok(report);
        }
    }
    let candidates = if matches!(request, CaptureRequest::Select) {
        report.coverage.selected_items = 1;
        vec![Candidate::Selected(selected::read(hook_input)?)]
    } else {
        let root = initial
            .transcript_dir
            .as_deref()
            .ok_or_else(|| capture_error("Select one Claude Code project transcript directory."))?;
        if !root.is_absolute() {
            return Err(capture_error(
                "The selected transcript directory must be absolute.",
            ));
        }
        owner_directory(root)?;
        let session = match request {
            CaptureRequest::SessionEnd {
                session: Some(session),
            } => Some(session),
            CaptureRequest::SessionEnd { session: None } => Some(read_hook(hook_input, root)?),
            CaptureRequest::Backfill { .. } => None,
            CaptureRequest::Select => unreachable!(),
        };
        let (coverage, candidates) = scan(root, session, window)?;
        report.coverage = coverage;
        candidates.into_iter().map(Candidate::Claude).collect()
    };
    if report.preview || candidates.is_empty() {
        return Ok(report);
    }
    let state = initial
        .state_dir
        .as_deref()
        .ok_or_else(|| capture_error("Select a private capture state directory."))?;
    if !state.is_absolute() {
        return Err(capture_error(
            "The capture state directory must be absolute.",
        ));
    }
    owner_directory(state)?;
    let call = |method: &str, args: &serde_json::Value| {
        controls::call(
            &raw_call,
            conversation.as_deref(),
            controls.as_ref(),
            method,
            args,
        )
    };
    let sink = submission::Inbox::new(
        &call,
        state,
        &config.client_id,
        &config.workspace_id,
        &config.generation,
    )
    .with_binding(controls.as_ref().map(controls::Selection::binding));
    for candidate in candidates {
        if policy(path)? != initial {
            report.paused = true;
            break;
        }
        match sink.submit(&candidate, || {
            Ok(policy(path)? == initial
                && controls::unchanged(&raw_call, conversation.as_deref(), controls.as_ref())?)
        })? {
            submission::Outcome::Submitted => {
                report.submitted += 1;
                report.operation_ids.push(candidate.operation());
            }
            submission::Outcome::AlreadyReceived => {
                report.previously_submitted += 1;
                report.operation_ids.push(candidate.operation());
            }
            submission::Outcome::NoUniqueCurrentMatch => report.skipped_conflicts += 1,
            submission::Outcome::Paused => {
                report.paused = true;
                break;
            }
        }
    }
    Ok(report)
}
