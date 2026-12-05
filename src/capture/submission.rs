//! Stable submission identity and receipt reconciliation for the existing v1 inbox.
#[path = "recovery.rs"]
mod recovery;
use super::{
    Candidate, capture_error,
    selected::FORMAT,
    source::{Candidate as ClaudeTurn, Kind},
};
use crate::{
    config::read_json,
    error::{Error, Result},
    private_paths::single_link,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io, path::Path};

pub(super) enum Outcome {
    Submitted,
    AlreadyReceived,
    NoUniqueCurrentMatch,
    Paused,
}

pub(super) struct Inbox<'a, F> {
    call: &'a F,
    workspace: Value,
    client_id: &'a str,
    state: &'a Path,
    binding: Option<Value>,
}

#[derive(Deserialize, Serialize)]
struct Pending {
    client: String,
    fingerprint: String,
    request: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    binding: Option<Value>,
}

fn rejected_admission(error: &Error) -> bool {
    matches!(
        error,
        Error::Domain {
            code: "CONFLICT"
                | "INVALID_INPUT"
                | "OPERATION_REUSED"
                | "KIND_MISMATCH"
                | "NOT_FOUND"
                | "REFERENCE_NOT_FOUND",
            ..
        }
    )
}

impl<'a, F> Inbox<'a, F>
where
    F: Fn(&str, &Value) -> Result<Value>,
{
    pub(super) fn new(
        call: &'a F,
        state: &'a Path,
        client_id: &'a str,
        workspace_id: &str,
        generation: &str,
    ) -> Self {
        Self {
            call,
            workspace: json!({"id":workspace_id,"generation":generation}),
            client_id,
            state,
            binding: None,
        }
    }

    pub(super) fn with_binding(mut self, binding: Option<Value>) -> Self {
        self.binding = binding;
        self
    }

    pub(super) fn submit(
        &self,
        candidate: &Candidate,
        still_enabled: impl Fn() -> Result<bool>,
    ) -> Result<Outcome> {
        if !still_enabled()? {
            return Ok(Outcome::Paused);
        }
        let operation_id = json!(candidate.operation());
        let path = self.state.join(format!("{}.json", candidate.operation()));
        let fingerprint = candidate_fingerprint(candidate);
        let pending = if let Some(pending) = load(&path)? {
            pending
        } else {
            let request = match candidate {
                Candidate::Selected(selected) => selected.request(&self.workspace)?,
                Candidate::Claude(turn) => {
                    if self.received(&operation_id, None)? {
                        return Ok(Outcome::AlreadyReceived);
                    }
                    let Some(request) = self.prepare(turn, &operation_id)? else {
                        return Ok(Outcome::NoUniqueCurrentMatch);
                    };
                    request
                }
            };
            let pending = Pending {
                client: self.client_id.to_owned(),
                fingerprint: fingerprint.clone(),
                request,
                binding: self.binding.clone(),
            };
            // Preparing a correction can perform reads. Recheck after them and before
            // retaining any selected text, even when the owner service is offline.
            if !still_enabled()? {
                return Ok(Outcome::Paused);
            }
            persist(&path, &pending)?
        };
        self.validate_pending(&pending, &operation_id)?;
        if pending.fingerprint != fingerprint
            && !matches!(candidate,
            Candidate::Claude(turn) if pending.fingerprint == legacy_fingerprint(turn))
        {
            return Err(capture_error(
                "Prior capture state differs from the current source or authority. Do not rerun it under another identity.",
            ));
        }

        self.send_pending(&pending, &operation_id, still_enabled)
    }

    fn validate_pending(&self, pending: &Pending, operation: &Value) -> Result<()> {
        if pending.client != self.client_id
            || pending.request["workspaceId"] != self.workspace["id"]
            || pending.request["generation"] != self.workspace["generation"]
            || pending.request["operationId"] != *operation
        {
            return Err(capture_error(
                "Capture journal belongs to a different operation, client, workspace or generation.",
            ));
        }
        Ok(())
    }

    fn send_pending(
        &self,
        pending: &Pending,
        operation_id: &Value,
        still_enabled: impl FnOnce() -> Result<bool>,
    ) -> Result<Outcome> {
        if pending.binding != self.binding {
            return Err(capture_error(
                "The original capture belongs to a different conversation or destination. Restore its original binding before retrying.",
            ));
        }
        // Another invocation can finish while we resolve the target or persist the draft.
        if self.received(operation_id, Some(pending))? {
            return Ok(Outcome::AlreadyReceived);
        }
        if let Some(code) = self.rejection(operation_id)? {
            if code == "CONFLICT" {
                return Ok(Outcome::NoUniqueCurrentMatch);
            }
            return Err(Error::domain(
                "CAPTURE_REJECTED",
                format!(
                    "Original request was rejected ({code}). Inspect the original draft before making a new capture."
                ),
            ));
        }
        if !still_enabled()? {
            return Ok(Outcome::Paused);
        }
        match (self.call)("mother_propose_memory", &pending.request) {
            Ok(receipt) => {
                self.validate_receipt(&receipt, operation_id, Some(pending))?;
                Ok(Outcome::Submitted)
            }
            Err(error)
                if error.code() == "STORE_UNAVAILABLE" || matches!(error, Error::Json(_)) =>
            {
                match self.received(operation_id, Some(pending)) {
                    Ok(true) => Ok(Outcome::AlreadyReceived),
                    _ => Err(Error::domain(
                        "CAPTURE_UNCONFIRMED",
                        "The original capture receipt is unconfirmed. Resume the same source and policy to reconcile before retrying.",
                    )),
                }
            }
            Err(error) => {
                if rejected_admission(&error) {
                    self.remember_rejection(pending, error.code())?;
                }
                if error.code() == "CONFLICT" {
                    Ok(Outcome::NoUniqueCurrentMatch)
                } else {
                    Err(error)
                }
            }
        }
    }

    fn received(&self, operation: &Value, pending: Option<&Pending>) -> Result<bool> {
        match (self.call)("mother_get_receipt", &json!({"operationId":operation})) {
            Ok(receipt) => {
                self.validate_receipt(&receipt, operation, pending)?;
                Ok(true)
            }
            Err(error) if error.code() == "NOT_FOUND" => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn validate_receipt(
        &self,
        receipt: &Value,
        operation: &Value,
        pending: Option<&Pending>,
    ) -> Result<()> {
        if receipt["operationId"] == *operation
            && receipt["generation"] == self.workspace["generation"]
            && !receipt["proposal"].is_object()
        {
            return Err(Error::domain(
                "OPERATION_REUSED",
                "The operation is already used by a different kind of write.",
            ));
        }
        if receipt["operationId"] != *operation
            || receipt["generation"] != self.workspace["generation"]
            || !receipt["proposal"]["id"].is_string()
            || receipt["proposal"]["actor"] != self.client_id
            || receipt["proposal"]["workspaceId"] != self.workspace["id"]
            || receipt["proposal"]["generation"] != self.workspace["generation"]
        {
            return Err(capture_error(
                "The original operation receipt is not a capture proposal.",
            ));
        }
        if let Some(pending) = pending {
            // The immutable admission receipt includes the normalized original proposal,
            // even after owner edits. Compare its request-defining fields before reusing it.
            let expected = crate::inbox::parse_proposal(pending.request.clone())?;
            if receipt["privacyScoped"] == true {
                let binding = pending
                    .binding
                    .as_ref()
                    .or(self.binding.as_ref())
                    .ok_or_else(|| {
                        capture_error("The scoped receipt has no original conversation binding.")
                    })?;
                let hash = crate::contracts::hash(&crate::contracts::canonical(&expected));
                if receipt["conversationId"] != binding["conversationId"]
                    || receipt["requestHash"] != hash
                {
                    return Err(Error::domain(
                        "OPERATION_REUSED",
                        "The scoped receipt does not match this original capture request and conversation.",
                    ));
                }
                return Ok(());
            }
            let admitted = &receipt["proposal"];
            if ["record", "basis", "source", "expectedRevision"]
                .into_iter()
                .any(|k| admitted[k] != expected[k])
                || admitted["targetId"] != expected["id"]
            {
                return Err(Error::domain(
                    "OPERATION_REUSED",
                    "This operation belongs to a different capture request.",
                ));
            }
        }
        Ok(())
    }

    fn prepare(&self, candidate: &ClaudeTurn, operation_id: &Value) -> Result<Option<Value>> {
        let source_ref = format!(
            "claude-code://session/{}/turn/{}",
            candidate.session, candidate.turn
        );
        let (kind, status, basis, speaker, uncertainty) = match candidate.kind {
            Kind::Decision | Kind::Correction => (
                "decision",
                "confirmed",
                "owner_statement",
                "Owner (user)",
                "Owner explicitly confirmed the decision in this source turn.",
            ),
            Kind::Milestone => (
                "memory",
                "active",
                "owner_statement",
                "Owner (user)",
                "Owner-reported milestone, independently unverified.",
            ),
            Kind::Observation => (
                "memory",
                "active",
                "model_inference",
                "Claude Code assistant",
                "Agent observation, unverified interpretation.",
            ),
        };
        let source = format!(
            "{source_ref} | {speaker} | {} | {uncertainty}",
            candidate.timestamp.to_rfc3339()
        );
        let (role, reason) = match candidate.kind {
            Kind::Decision => ("user", "Selected as an explicit owner decision."),
            Kind::Correction => ("user", "Selected as a correction to an existing decision."),
            Kind::Milestone => ("user", "Selected as an owner-reported milestone."),
            Kind::Observation => (
                "assistant",
                "Selected as an explicitly labeled assistant observation.",
            ),
        };
        let content = json!({
            "format":FORMAT, "capturedAt":chrono::Utc::now(), "sourceRef":source_ref,
            "originals":[{"speaker":role,"author":speaker,"spokenAt":candidate.timestamp,"text":candidate.original}],
            "summary":{"author":"Claude Code capture adapter","text":candidate.summary},
            "whyItMattered":{"author":"Claude Code capture adapter","text":reason}
        }).to_string();
        let mut draft = json!({
            "kind":kind, "status":status, "title":candidate.title, "content":content
        });
        if kind == "memory" {
            draft["basis"] = json!(basis);
        }
        let mut request = json!({
            "operationId": operation_id,
            "workspaceId": self.workspace["id"],
            "generation": self.workspace["generation"],
            "expectedRevision": 0,
            "source":source,
            "basis":basis
        });
        let existing = (self.call)(
            "mother_search_context",
            &json!({
                "query":candidate.title, "kind":kind, "mode":"literal", "limit":100
            }),
        )?;
        let matches: Vec<_> = existing["records"]
            .as_array()
            .ok_or_else(|| capture_error("The review inbox search response is invalid."))?
            .iter()
            .filter(|record| {
                record["title"]
                    .as_str()
                    .is_some_and(|title| title.eq_ignore_ascii_case(&candidate.title))
            })
            .collect();
        if candidate.kind == Kind::Correction {
            let [preview] = matches.as_slice() else {
                return Ok(None);
            };
            if exact_title_may_be_hidden(&existing) {
                return Ok(None);
            }
            let current = (self.call)("mother_get_record", &json!({"id":preview["id"]}))?;
            if current["kind"] != "decision"
                || current["status"] != "confirmed"
                || current["revision"] != preview["revision"]
                || !current["title"]
                    .as_str()
                    .is_some_and(|title| title.eq_ignore_ascii_case(&candidate.title))
            {
                return Ok(None);
            }
            request["id"] = current["id"].clone();
            request["expectedRevision"] = current["revision"].clone();
            draft["title"] = current["title"].clone();
            draft["references"] = current["references"].clone();
            draft["sources"] = current["sources"].clone();
        } else if !matches.is_empty() {
            // The owner can make a correction explicit. Never silently overwrite an existing record.
            return Ok(None);
        }
        request["record"] = draft;
        Ok(Some(request))
    }
}

/// True when a cut search page could hide another exact-title match. Phrase hits
/// sort first, so only a page whose last record is a word hit is known to hold them
/// all; any other ending, including an older service's reasons, fails closed. A page
/// without a valid omitted count is treated as cut.
fn exact_title_may_be_hidden(existing: &Value) -> bool {
    existing["omitted"].as_u64().is_none_or(|n| n > 0)
        && existing["records"]
            .as_array()
            .and_then(|records| records.last())
            .is_none_or(|last| last["recallReason"]["lexical"].get("queryWords").is_none())
}

fn candidate_fingerprint(candidate: &Candidate) -> String {
    let fields = match candidate {
        Candidate::Claude(turn) => json!([legacy_fingerprint(turn), turn.original]),
        Candidate::Selected(selection) => json!(selection),
    };
    format!("{:x}", Sha256::digest(fields.to_string().as_bytes()))
}

fn legacy_fingerprint(candidate: &ClaudeTurn) -> String {
    let content = json!([
        format!("{:?}", candidate.kind),
        candidate.title,
        candidate.summary,
        candidate.timestamp
    ]);
    format!("{:x}", Sha256::digest(content.to_string().as_bytes()))
}

fn load(path: &Path) -> Result<Option<Pending>> {
    single_link(path)?;
    match read_json(path, 1_000_000) {
        Ok(value) => Ok(Some(serde_json::from_value(value)?)),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn persist(path: &Path, pending: &Pending) -> Result<Pending> {
    publish(path, pending)?;
    load(path)?.ok_or_else(|| capture_error("The original capture state is unavailable."))
}

fn publish(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| capture_error("The capture state directory is missing."))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(temp.as_file_mut(), value)?;
    temp.as_file().sync_all()?;
    match temp.persist_noclobber(path) {
        Ok(_file) => {
            #[cfg(unix)]
            std::fs::File::open(parent)?.sync_all()?;
            Ok(())
        }
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => single_link(path),
        Err(error) => Err(error.error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{access::ClientAccess, garden::store::GardenStore};
    use std::{cell::RefCell, fs};
    use uuid::Uuid;

    #[test]
    fn disabled_capture_never_contacts_service_or_journals_selected_text() {
        let root = tempfile::tempdir().unwrap();
        let operation = Uuid::new_v4();
        let input = json!({"operationId":operation.to_string(),"title":"Selected",
            "originals":[{"speaker":"user","text":"Do not retain this selection."}]})
        .to_string();
        let candidate =
            Candidate::Selected(crate::capture::selected::read(input.as_bytes()).unwrap());
        let call = |_: &str, _: &Value| -> Result<Value> {
            panic!("Disabled capture must not contact the service")
        };
        let sink = Inbox::new(&call, root.path(), "synthetic", "workspace", "generation");
        assert!(matches!(
            sink.submit(&candidate, || Ok(false)).unwrap(),
            Outcome::Paused
        ));
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn saving_disabled_during_preparation_does_not_leave_an_offline_draft() {
        let root = tempfile::tempdir().unwrap();
        let operation = Uuid::new_v4();
        let input = json!({"operationId":operation.to_string(),"title":"Selected",
            "originals":[{"speaker":"user","text":"A selection made before saving was turned off."}]})
        .to_string();
        let candidate =
            Candidate::Selected(crate::capture::selected::read(input.as_bytes()).unwrap());
        let call = |_: &str, _: &Value| -> Result<Value> {
            panic!("Capture stopped before durable queueing")
        };
        let checks = std::cell::Cell::new(0);
        let sink = Inbox::new(&call, root.path(), "synthetic", "workspace", "generation");
        let outcome = sink
            .submit(&candidate, || {
                checks.set(checks.get() + 1);
                Ok(checks.get() == 1)
            })
            .unwrap();
        assert!(matches!(outcome, Outcome::Paused));
        assert_eq!(checks.get(), 2);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn retry_rechecks_policy_after_receipt_lookup_before_sending() {
        let root = tempfile::tempdir().unwrap();
        let operation = Uuid::new_v4();
        let pending = Pending {
            client: "synthetic".into(),
            fingerprint: "synthetic".into(),
            request: json!({"operationId":operation.to_string()}),
            binding: None,
        };
        let enabled = std::cell::Cell::new(true);
        let calls = RefCell::new(Vec::new());
        let call = |method: &str, _: &Value| -> Result<Value> {
            calls.borrow_mut().push(method.to_owned());
            assert_eq!(method, "mother_get_receipt");
            enabled.set(false);
            Err(Error::domain("NOT_FOUND", "No original receipt"))
        };
        let sink = Inbox::new(&call, root.path(), "synthetic", "workspace", "generation");
        let outcome = sink
            .send_pending(
                &pending,
                &json!(operation.to_string()),
                || Ok(enabled.get()),
            )
            .unwrap();
        assert!(matches!(outcome, Outcome::Paused));
        assert_eq!(*calls.borrow(), ["mother_get_receipt"]);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn scoped_uncertain_capture_reconciles_content_free_receipt_without_duplicate() {
        let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let operation = Uuid::new_v4().to_string();
        let ws = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let input = json!({"operationId":operation,"title":"Synthetic memory",
            "originals":[{"speaker":"user","text":"PRIVATE_CAPTURE_MARKER"}]})
        .to_string();
        let candidate =
            Candidate::Selected(crate::capture::selected::read(input.as_bytes()).unwrap());
        let binding = json!({"conversationId":"capture:one","destination":{"area":"personal"}});
        let receipt = RefCell::new(None::<Value>);
        let first = |method: &str, args: &Value| -> Result<Value> {
            if method == "mother_propose_memory" {
                let normalized = crate::inbox::parse_proposal(args.clone())?;
                *receipt.borrow_mut() = Some(
                    json!({"operationId":operation,"generation":generation,"privacyScoped":true,
                    "conversationId":"capture:one","requestHash":crate::contracts::hash(&crate::contracts::canonical(&normalized)),
                    "proposal":{"id":Uuid::new_v4().to_string(),"actor":"synthetic","workspaceId":ws,"generation":generation,"status":"pending","revision":1}}),
                );
            }
            Err(if receipt.borrow().is_some() {
                Error::domain("STORE_UNAVAILABLE", "Synthetic lost response")
            } else {
                Error::domain("NOT_FOUND", "No receipt")
            })
        };
        let sink = Inbox::new(&first, root.path(), "synthetic", &ws, &generation)
            .with_binding(Some(binding.clone()));
        assert_eq!(
            sink.submit(&candidate, || Ok(true)).err().unwrap().code(),
            "CAPTURE_UNCONFIRMED"
        );
        let recorded = receipt.borrow().clone().unwrap();
        assert!(!recorded.to_string().contains("PRIVATE_CAPTURE_MARKER"));
        let second = |method: &str, _: &Value| -> Result<Value> {
            assert_eq!(method, "mother_get_receipt");
            Ok(recorded.clone())
        };
        let sink = Inbox::new(&second, root.path(), "synthetic", &ws, &generation)
            .with_binding(Some(binding.clone()));
        assert!(matches!(
            sink.submit(&candidate, || Ok(true)).unwrap(),
            Outcome::AlreadyReceived
        ));
        let changed=Inbox::new(&second,root.path(),"synthetic",&ws,&generation)
            .with_binding(Some(json!({"conversationId":"capture:one","destination":{"area":"work","workspace":"Atlas"}})));
        assert!(changed.submit(&candidate, || Ok(true)).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn scoped_local_service_capture_recovers_lost_reply_and_owner_review_status() {
        use crate::service::{LocalClient, LocalService, ServiceClientConfig};
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ws = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let db = root.path().join("garden.redb");
        let endpoint = root.path().join("service.json");
        let store = GardenStore::initialize(&db, &ws, &generation).unwrap();
        store.v1_initialize("Synthetic persona").unwrap();
        let auth = store
            .v1_grant(
                "capture-service",
                &["read".into(), "context:propose".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        store.set_memory_controls(json!({"workspaceId":ws,"generation":generation,"operationId":Uuid::new_v4().to_string(),
            "expectedRevision":0,"action":"preferences","clientId":auth.client_id,"preferences":{
                "personalSaving":"ask","workSaving":"off","workspaces":[],"conversations":{
                    "capture:one":{"useContext":"none","saveMemories":"ask","destination":{"area":"personal"}}
                }}})).unwrap();
        drop(store);
        let service = LocalService::bind(&db, &endpoint).unwrap();
        let stop = AtomicBool::new(false);
        let config = ServiceClientConfig {
            version: 3,
            backend: "garden_service".into(),
            endpoint_path: endpoint,
            workspace_id: ws.clone(),
            generation: generation.clone(),
            client_id: auth.client_id.clone(),
            token: auth.token,
            conversation_id: Some("capture:one".into()),
        };
        let operation = Uuid::new_v4();
        let input = json!({"operationId":operation.to_string(),"title":"Private selected moment",
            "originals":[{"speaker":"user","text":"PRIVATE_LOCAL_SERVICE_MARKER"}]})
        .to_string();
        let candidate =
            Candidate::Selected(crate::capture::selected::read(input.as_bytes()).unwrap());
        std::thread::scope(|scope| {
            scope.spawn(|| service.serve(&stop).unwrap());
            let _stop = Stop(&stop);
            let client = LocalClient::new(config).unwrap();
            let raw = |name: &str, args: &Value| client.call(name, args);
            let selected = crate::capture::controls::Selection::read(&raw, Some("capture:one"))
                .unwrap()
                .unwrap();
            let binding = selected.binding();
            let committed = std::cell::Cell::new(false);
            let first = |name: &str, args: &Value| -> Result<Value> {
                if committed.get() {
                    return Err(Error::domain(
                        "STORE_UNAVAILABLE",
                        "Injected lost receipt reply",
                    ));
                }
                let result = crate::capture::controls::call(
                    &raw,
                    Some("capture:one"),
                    Some(&selected),
                    name,
                    args,
                )?;
                if name == "mother_propose_memory" {
                    assert!(!result.to_string().contains("PRIVATE_LOCAL_SERVICE_MARKER"));
                    committed.set(true);
                    return Err(Error::domain(
                        "STORE_UNAVAILABLE",
                        "Injected lost commit reply",
                    ));
                }
                Ok(result)
            };
            let sink = Inbox::new(&first, root.path(), &auth.client_id, &ws, &generation)
                .with_binding(Some(binding.clone()));
            assert_eq!(
                sink.submit(&candidate, || Ok(true)).err().unwrap().code(),
                "CAPTURE_UNCONFIRMED"
            );
            let second = |name: &str, args: &Value| {
                crate::capture::controls::call(
                    &raw,
                    Some("capture:one"),
                    Some(&selected),
                    name,
                    args,
                )
            };
            let sink = Inbox::new(&second, root.path(), &auth.client_id, &ws, &generation)
                .with_binding(Some(binding));
            assert!(matches!(
                sink.submit(&candidate, || Ok(true)).unwrap(),
                Outcome::AlreadyReceived
            ));
            let pending = sink.recover(Some(operation), true, || Ok(true)).unwrap();
            assert_eq!(pending["operations"][0]["status"], "awaiting_review");
            assert!(!pending.to_string().contains("PRIVATE_LOCAL_SERVICE_MARKER"));
            let proposal = &pending["operations"][0]["proposalId"];
            assert_eq!(
                service.store().v1_inbox_list().unwrap()["proposals"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            service.store().v1_review_proposal(json!({"workspaceId":ws,"generation":generation,
                "operationId":Uuid::new_v4().to_string(),"proposalId":proposal,"expectedRevision":1,"action":"save"})).unwrap();
            let saved = sink.recover(Some(operation), true, || Ok(true)).unwrap();
            assert_eq!(saved["operations"][0]["status"], "saved");
            assert!(saved["operations"][0]["recordId"].is_string());
            assert!(!saved.to_string().contains("PRIVATE_LOCAL_SERVICE_MARKER"));
            let original_proposal = service
                .store()
                .v1_inbox_get(proposal.as_str().unwrap())
                .unwrap();
            assert_eq!(original_proposal["status"], "saved");
            assert_eq!(
                original_proposal["receipt"]["receipt"]["record"]["id"],
                saved["operations"][0]["recordId"]
            );
            assert_eq!(
                sink.recover(Some(operation), true, || Ok(true)).unwrap(),
                saved
            );
            assert_eq!(
                service.store().v1_inbox_list().unwrap()["proposals"]
                    .as_array()
                    .unwrap()
                    .len(),
                0
            );
        });
    }

    #[test]
    fn explicit_selection_queues_offline_and_resumes_only_the_same_passages() {
        let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let operation = Uuid::new_v4();
        let select = |text: &str| {
            let input = json!({"operationId":operation.to_string(),"title":"Selected",
                "originals":[{"speaker":"other","author":"Witness","text":text}]})
            .to_string();
            Candidate::Selected(crate::capture::selected::read(input.as_bytes()).unwrap())
        };
        let offline = |_: &str, _: &Value| Err(Error::domain("STORE_UNAVAILABLE", "Offline"));
        let sink = Inbox::new(
            &offline,
            root.path(),
            "synthetic",
            "workspace",
            "generation",
        );
        let first = select("  The original.\n");
        assert!(sink.submit(&first, || Ok(true)).is_err());
        let path = root.path().join(format!("{operation}.json"));
        let pending = load(&path).unwrap().unwrap();
        let body: Value =
            serde_json::from_str(pending.request["record"]["content"].as_str().unwrap()).unwrap();
        assert_eq!(body["originals"][0]["text"], "  The original.\n");
        assert!(body.get("eventDate").is_none());
        assert!(body.get("summary").is_none());
        assert!(sink.submit(&select("different"), || Ok(true)).is_err());
        assert_eq!(load(&path).unwrap().unwrap().request, pending.request);
        let too_large = select(&"x".repeat(12_000));
        let Candidate::Selected(too_large) = too_large else {
            unreachable!()
        };
        assert!(too_large.request(&sink.workspace).is_err());
    }

    #[test]
    fn interrupted_submission_resumes_original_request_with_receipt_first() {
        let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ws = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store =
            GardenStore::initialize(root.path().join("capture.redb"), &ws, &generation).unwrap();
        store.v1_initialize("Synthetic owner").unwrap();
        let auth = store
            .v1_grant(
                "capture-synthetic",
                &["read".into(), "context:propose".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();

        // Drop the reply after one committed write. Drop the next write before it reaches
        // storage. In both cases the original invocation also loses the receipt response.
        for committed in [true, false] {
            let candidate = Candidate::Claude(ClaudeTurn {
                session: Uuid::new_v4(),
                turn: Uuid::new_v4(),
                timestamp: "2026-09-04T20:00:00Z".parse().unwrap(),
                kind: Kind::Milestone,
                title: if committed {
                    "First milestone"
                } else {
                    "Second milestone"
                }
                .into(),
                summary: "The synthetic check passed.".into(),
                original: "Milestone reached [Synthetic]: The synthetic check passed.".into(),
            });
            let calls = RefCell::new(Vec::new());
            let unavailable = || Error::domain("STORE_UNAVAILABLE", "Synthetic disconnection");
            let first = |method: &str, args: &Value| {
                let sent = calls
                    .borrow()
                    .iter()
                    .any(|(name, _): &(String, Value)| name == "mother_propose_memory");
                calls.borrow_mut().push((method.into(), args.clone()));
                if method == "mother_propose_memory" {
                    if committed {
                        store.v1_call(&auth, method, args.clone())?;
                    }
                    return Err(unavailable());
                }
                if method == "mother_get_receipt" && sent {
                    return Err(unavailable());
                }
                store.v1_call(&auth, method, args.clone())
            };
            let sink = Inbox::new(&first, root.path(), &auth.client_id, &ws, &generation);
            assert_eq!(
                sink.submit(&candidate, || Ok(true)).err().unwrap().code(),
                "CAPTURE_UNCONFIRMED"
            );
            let written = calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == "mother_propose_memory")
                .map(|(_, args)| args.clone())
                .collect::<Vec<_>>();
            assert_eq!(written.len(), 1);
            assert_eq!(calls.borrow().last().unwrap().0, "mother_get_receipt");

            let resumed = RefCell::new(Vec::new());
            let second = |method: &str, args: &Value| {
                resumed.borrow_mut().push((method.to_owned(), args.clone()));
                store.v1_call(&auth, method, args.clone())
            };
            let sink = Inbox::new(&second, root.path(), &auth.client_id, &ws, &generation);
            let outcome = sink.submit(&candidate, || Ok(true)).unwrap();
            let resumed = resumed.borrow();
            assert_eq!(resumed[0].0, "mother_get_receipt");
            if committed {
                assert!(matches!(outcome, Outcome::AlreadyReceived));
                assert_eq!(resumed.len(), 1);
            } else {
                assert!(matches!(outcome, Outcome::Submitted));
                assert_eq!(resumed.last().unwrap().0, "mother_propose_memory");
                assert_eq!(resumed.last().unwrap().1, written[0]);
            }
        }
        assert_eq!(
            store.v1_inbox_list().unwrap()["proposals"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn a_page_without_a_valid_omitted_count_may_hide_an_exact_title() {
        let records = json!([{"title":"Blue cover","recallReason":{"lexical":"query phrase","semantic":false}}]);
        assert!(exact_title_may_be_hidden(&json!({"records":records})));
        assert!(exact_title_may_be_hidden(
            &json!({"omitted":"0","records":records})
        ));
        assert!(exact_title_may_be_hidden(
            &json!({"omitted":-1,"records":records})
        ));
        assert!(!exact_title_may_be_hidden(
            &json!({"omitted":0,"records":records})
        ));
    }

    #[test]
    fn a_cut_search_page_hides_exact_titles_unless_it_ends_on_a_word_hit() {
        let page = |omitted: u64, last: Value| {
            json!({"omitted":omitted,"records":[
            {"title":"Blue cover","recallReason":{"lexical":"query phrase","semantic":false}},
            {"title":"Cover notes","recallReason":{"lexical":last,"semantic":false}}]})
        };
        // Phrase hits sort first, so a page that ends on a word hit already holds every exact title.
        assert!(!exact_title_may_be_hidden(&page(
            40,
            json!({"queryWords":["blue","cover"]})
        )));
        assert!(exact_title_may_be_hidden(&page(40, json!("query phrase"))));
        // An older service may give other reasons; any page it cut could still hide a title.
        assert!(exact_title_may_be_hidden(&page(
            40,
            json!({"projectName":"x"})
        )));
        assert!(exact_title_may_be_hidden(&page(40, Value::Null)));
        assert!(exact_title_may_be_hidden(&json!({"omitted":40,"records":[
            {"title":"Cover notes","recallReason":{"semantic":false}}]})));
        assert!(exact_title_may_be_hidden(&json!({"omitted":40,"records":[
            {"title":"Cover notes"}]})));
        assert!(!exact_title_may_be_hidden(&page(0, json!("query phrase"))));
        assert!(!exact_title_may_be_hidden(&page(
            0,
            json!({"projectName":"x"})
        )));
        assert!(!exact_title_may_be_hidden(
            &json!({"omitted":0,"records":[]})
        ));
        assert!(exact_title_may_be_hidden(
            &json!({"omitted":3,"records":[]})
        ));
    }
}
