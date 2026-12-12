//! Graph owner review UI; authorization and batch policy remain in the graph writer.
#[cfg(test)]
mod tests;

use super::{Viewport, panel, sanitize, wrap_cells};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mother::{
    error::{Error, Result},
    garden::{
        config::domain_error,
        contracts::{
            BatchItem, BatchRequest, GardenError, GardenErrorCode, MAX_JSON_BYTES, OutcomeResponse,
            OutcomeStatus, bounded_json,
        },
        inbox::validate_reviewed_items,
        media_tools::{
            AcquisitionInput, AttachmentReview, IngestOptions, MediaOrigin, PENDING_URI,
        },
        store::GardenStore,
    },
};
use ratatui::{Frame, layout::Rect};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    List,
    Review,
    Edit,
    ConfirmApprove,
    ConfirmDismiss,
    AttachPath,
    ConfirmAttach,
}

pub(super) struct Inbox {
    path: PathBuf,
    page: Page,
    workspace: Value,
    items: Vec<Value>,
    omitted: u64,
    page_cursor: Option<String>,
    next_cursor: Option<String>,
    cursor_history: Vec<Option<String>>,
    selected: usize,
    proposal: Value,
    candidate: Value,
    editor: String,
    cursor: usize,
    view: Viewport,
    follow_cursor: bool,
    pending: Option<Value>,
    blocked: bool,
    message: String,
    attach_path: String,
    accept_description: bool,
    strip_metadata: bool,
    target_media: Vec<String>,
}
impl Inbox {
    fn empty(path: PathBuf) -> Self {
        Self {
            path,
            page: Page::List,
            workspace: Value::Null,
            items: vec![],
            omitted: 0,
            page_cursor: None,
            next_cursor: None,
            cursor_history: vec![],
            selected: 0,
            proposal: Value::Null,
            candidate: Value::Null,
            editor: String::new(),
            cursor: 0,
            view: Viewport::default(),
            follow_cursor: false,
            pending: None,
            blocked: false,
            message: "Graph proposals stay outside canonical recall until approved.".into(),
            attach_path: String::new(),
            accept_description: false,
            strip_metadata: true,
            target_media: vec![],
        }
    }
    pub(super) fn open(path: PathBuf) -> Result<Self> {
        let mut inbox = Self::empty(path);
        inbox.reload()?;
        Ok(inbox)
    }
    fn reload(&mut self) -> Result<()> {
        let list = self.read_page(self.page_cursor.as_deref())?;
        self.install_page(list);
        Ok(())
    }
    fn read_page(&self, cursor: Option<&str>) -> Result<Value> {
        GardenStore::open_active(&self.path)?
            .owner_inbox_page(cursor)
            .map_err(domain_error)
    }
    fn install_page(&mut self, list: Value) {
        self.workspace = list["workspace"].clone();
        self.items = list["proposals"].as_array().cloned().unwrap_or_default();
        self.omitted = list["omitted"].as_u64().unwrap_or(0);
        self.next_cursor = list["nextCursor"].as_str().map(str::to_owned);
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
    }
    fn next_page(&mut self) -> bool {
        let Some(next) = self.next_cursor.take() else {
            return false;
        };
        self.cursor_history.push(self.page_cursor.take());
        self.page_cursor = Some(next);
        self.selected = 0;
        self.view.top = 0;
        true
    }
    fn previous_page(&mut self) -> bool {
        let Some(previous) = self.cursor_history.pop() else {
            return false;
        };
        self.page_cursor = previous;
        self.selected = 0;
        self.view.top = 0;
        true
    }
    fn reset_page(&mut self) {
        self.page_cursor = None;
        self.next_cursor = None;
        self.cursor_history.clear();
        self.selected = 0;
        self.view.top = 0;
    }
    fn open_proposal(&mut self, proposal: Value) {
        self.candidate = proposal["request"]["items"].clone();
        self.blocked = proposal["status"] != "pending"
            || !proposal["blockedError"].is_null()
            || proposal["generation"] != self.workspace["generation"];
        self.proposal = proposal;
        self.page = Page::Review;
        self.view.top = 0;
        self.message =
            "Review every original and reviewed item, evidence and revision before approval."
                .into();
    }
    /// The pending attachment item of the open proposal, if it awaits an original image.
    fn pending_attachment(&self) -> Option<&Value> {
        self.proposal["request"]["items"]
            .as_array()?
            .iter()
            .find(|item| item["draft"]["source"]["uri"] == PENDING_URI)
            .map(|item| &item["draft"]["extensions"]["mother.media:pending"]["payload"])
    }
    fn load_target_media(&mut self) {
        let target = self
            .pending_attachment()
            .and_then(|p| p["target"]["id"].as_str())
            .map(str::to_owned);
        self.target_media = match target.map(|id| {
            GardenStore::open_active(&self.path)
                .and_then(|store| store.media_owner_list(Some(&id)).map_err(domain_error))
        }) {
            Some(Ok(list)) => list["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|entry| {
                    let asset = &entry["asset"];
                    format!(
                        "  {}…  {}  {} bytes  {}x{}  embedded: {}",
                        asset["sha256"]
                            .as_str()
                            .unwrap_or("")
                            .get(..12)
                            .unwrap_or(""),
                        asset["mediaType"].as_str().unwrap_or("?"),
                        asset["sizeBytes"],
                        asset["width"],
                        asset["height"],
                        asset["embeddedMetadata"]
                    )
                })
                .collect(),
            Some(Err(error)) => vec![format!("  Attachments unavailable: {error}")],
            None => vec![],
        };
    }
    fn commit_attachment(&mut self) {
        let request = json!({"version":2,"workspaceId":self.workspace["id"],
            "generation":self.workspace["generation"],"operationId":uuid::Uuid::new_v4().to_string(),
            "proposalId":self.proposal["id"],"expectedRevision":self.proposal["revision"],"action":"approve"});
        let path = PathBuf::from(self.attach_path.trim());
        let mut input = AcquisitionInput::new(MediaOrigin::Uploaded);
        input.original_filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned);
        let result = GardenStore::open_active(&self.path).and_then(|store| {
            store
                .review_attachment(
                    request,
                    &AttachmentReview {
                        path: &path,
                        input,
                        options: IngestOptions {
                            strip_metadata: self.strip_metadata,
                            ..IngestOptions::default()
                        },
                        accept_description: self.accept_description,
                    },
                )
                .map_err(domain_error)
        });
        match result {
            Ok((_, ingest)) => {
                self.page = Page::List;
                self.reset_page();
                let text = format!(
                    "Image {} attached and proposal approved in one transaction.",
                    ingest.sha256.get(..12).unwrap_or(&ingest.sha256)
                );
                self.message = match self.reload() {
                    Ok(()) => text,
                    Err(error) => format!("{text} Refresh failed: {error}"),
                };
            }
            Err(error) if error.code() == "STORE_UNAVAILABLE" => {
                self.page = Page::Review;
                self.message = "Result uncertain. Return to the inbox and reopen this proposal to check its status before retrying.".into();
            }
            Err(error) => {
                self.page = Page::Review;
                self.message = format!("Attachment not applied; nothing was stored: {error}");
            }
        }
    }
    fn validate_candidate(&self) -> Result<()> {
        let original: BatchRequest = serde_json::from_value(self.proposal["request"].clone())?;
        let reviewed: Vec<BatchItem> = serde_json::from_value(self.candidate.clone())?;
        validate_reviewed_items(&original, &reviewed).map_err(domain_error)
    }
    fn prepare_request(&mut self, action: &str) -> Result<()> {
        if self.pending.is_some() {
            return Ok(());
        }
        let mut request = json!({"version":2,"workspaceId":self.workspace["id"],
            "generation":self.workspace["generation"],"operationId":uuid::Uuid::new_v4().to_string(),
            "proposalId":self.proposal["id"],"expectedRevision":self.proposal["revision"],"action":action});
        if action == "approve" && self.candidate != self.proposal["request"]["items"] {
            request["reviewedItems"] = self.candidate.clone();
        }
        bounded_json(&request).map_err(domain_error)?;
        self.pending = Some(request);
        Ok(())
    }
    fn commit(&mut self) {
        let action = if self.page == Page::ConfirmDismiss {
            "dismiss"
        } else {
            "approve"
        };
        if let Err(error) = self.prepare_request(action) {
            self.message = error.to_string();
            self.page = Page::Review;
            return;
        }
        if let Some(request) = self.pending.as_ref() {
            let outcome = GardenStore::open_active(&self.path)
                .map_err(|error| GardenError {
                    code: if error.code() == "MIGRATION_FENCED" {
                        GardenErrorCode::GenerationMismatch
                    } else {
                        GardenErrorCode::StoreUnavailable
                    },
                    message: error.to_string(),
                    restart_required: false,
                })
                .and_then(|store| store.review_proposal(request.clone()));
            self.finish(outcome);
        }
    }
    fn finish(&mut self, result: std::result::Result<OutcomeResponse, GardenError>) {
        match result {
            Err(error) if error.code == GardenErrorCode::StoreUnavailable => {
                self.message = "Result uncertain. Enter reconciles the identical operation UUID and request. Navigation and editing are locked.".into();
            }
            Err(error) => {
                self.pending = None;
                self.blocked = !matches!(
                    error.code,
                    GardenErrorCode::InvalidInput | GardenErrorCode::LimitExceeded
                );
                self.page = Page::Review;
                self.message = format!(
                    "Review not applied: {error}. Conflicts require a new proposal; revisions are never refreshed automatically."
                );
            }
            Ok(outcome) if outcome.receipt.status == OutcomeStatus::Blocked => {
                self.pending = None;
                self.blocked = true;
                self.page = Page::Review;
                self.message = "Approval blocked by changed authority, generation or graph state. Return to inspect the proposal; obtain a new proposal to approve.".into();
            }
            Ok(outcome) => {
                self.pending = None;
                self.page = Page::List;
                self.reset_page();
                let text = if outcome.receipt.status == OutcomeStatus::Approved {
                    "Graph batch approved atomically."
                } else {
                    "Proposal dismissed. Canonical graph and evidence history were not erased."
                };
                self.message = text.into();
                if let Err(error) = self.reload() {
                    self.message = format!("{text} Refresh failed: {error}");
                }
            }
        }
    }
    /// Return true only when leaving the graph inbox with no uncertain write.
    pub(super) fn input(&mut self, key: KeyEvent) -> Result<bool> {
        if self.pending.is_some() {
            if key.code == KeyCode::Enter {
                self.commit();
            }
            return Ok(false);
        }
        match self.page {
            Page::List => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => return Ok(true),
                KeyCode::Char('r') => {
                    let list = self.read_page(None)?;
                    self.reset_page();
                    self.install_page(list);
                    self.message = "Inbox refreshed.".into();
                }
                KeyCode::Char('n') => {
                    if let Some(cursor) = self.next_cursor.as_deref() {
                        let list = self.read_page(Some(cursor))?;
                        self.next_page();
                        self.install_page(list);
                    }
                }
                KeyCode::Char('p') => {
                    if let Some(cursor) = self.cursor_history.last() {
                        let list = self.read_page(cursor.as_deref())?;
                        self.previous_page();
                        self.install_page(list);
                    }
                }
                KeyCode::Enter => {
                    if let Some(id) = self
                        .items
                        .get(self.selected)
                        .and_then(|item| item["id"].as_str())
                    {
                        let proposal = GardenStore::open_active(&self.path)?
                            .owner_inbox_get(id)
                            .map_err(domain_error)?;
                        self.open_proposal(proposal);
                    }
                }
                code => {
                    self.selected =
                        self.view
                            .navigate(code, self.selected, self.items.len().saturating_sub(1))
                }
            },
            Page::Review => match key.code {
                KeyCode::Esc => {
                    self.reload()?;
                    self.page = Page::List;
                    self.message =
                        "Graph proposals stay outside canonical recall until approved.".into();
                    self.view.top = 0;
                }
                KeyCode::Char('e') if !self.blocked && self.pending_attachment().is_none() => {
                    self.editor = serde_json::to_string_pretty(&self.candidate)?;
                    self.cursor = self.editor.len();
                    self.page = Page::Edit;
                    self.follow_cursor = true;
                    self.message = "Keep original item keys, targets and revisions.".into();
                    self.view.top = 0;
                }
                KeyCode::Char('a') if !self.blocked && self.pending_attachment().is_some() => {
                    self.message =
                        "This proposal awaits the original image. Press f to choose the file."
                            .into();
                }
                KeyCode::Char('f')
                    if !self.blocked
                        && self.proposal["status"] == "pending"
                        && self.pending_attachment().is_some() =>
                {
                    self.editor.clear();
                    self.cursor = 0;
                    self.attach_path.clear();
                    self.strip_metadata = true;
                    self.accept_description = false;
                    self.follow_cursor = true;
                    self.message = "Choose the original image on this computer.".into();
                    self.load_target_media();
                    self.page = Page::AttachPath;
                    self.view.top = 0;
                }
                KeyCode::Char('a') if !self.blocked => match self.validate_candidate() {
                    Ok(()) => {
                        self.page = Page::ConfirmApprove;
                        self.view.top = 0;
                    }
                    Err(error) => self.message = error.to_string(),
                },
                KeyCode::Char('d') if self.proposal["status"] == "pending" => {
                    self.page = Page::ConfirmDismiss;
                    self.view.top = 0;
                }
                KeyCode::Char('r') => {
                    self.message="Return to the inbox and reopen to inspect current state. Existing proposals and expected revisions are never rebased.".into();
                }
                _ => self.view.scroll(key.code),
            },
            Page::Edit => match key.code {
                KeyCode::Esc => {
                    self.page = Page::Review;
                    self.message = "Discarded editor changes.".into();
                    self.view.top = 0;
                }
                KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    match serde_json::from_str::<Value>(&self.editor) {
                        Ok(candidate) => {
                            let previous = std::mem::replace(&mut self.candidate, candidate);
                            if let Err(error) = self.validate_candidate() {
                                self.candidate = previous;
                                self.message = error.to_string();
                            } else {
                                self.page = Page::Review;
                                self.view.top = 0;
                                self.message="Owner changes remain local. Review the complete batch before approval.".into();
                            }
                        }
                        Err(error) => self.message = format!("Invalid item-array JSON: {error}"),
                    }
                }
                _ => self.edit(key),
            },
            Page::AttachPath => match key.code {
                KeyCode::Esc => {
                    self.page = Page::Review;
                    self.message = "Image selection cancelled.".into();
                    self.view.top = 0;
                }
                KeyCode::Enter if !self.editor.trim().is_empty() => {
                    self.attach_path = self.editor.trim().to_owned();
                    self.page = Page::ConfirmAttach;
                    self.message.clear();
                    self.view.top = 0;
                }
                KeyCode::Enter => {}
                _ => self.edit(key),
            },
            Page::ConfirmAttach => match key.code {
                KeyCode::Esc => {
                    self.page = Page::Review;
                    self.message = "Image selection cancelled.".into();
                    self.view.top = 0;
                }
                KeyCode::Char('x') => self.accept_description = !self.accept_description,
                KeyCode::Char('s') => self.strip_metadata = !self.strip_metadata,
                KeyCode::Enter => self.commit_attachment(),
                _ => self.view.scroll(key.code),
            },
            Page::ConfirmApprove | Page::ConfirmDismiss => match key.code {
                KeyCode::Esc => {
                    self.page = Page::Review;
                    self.view.top = 0;
                }
                KeyCode::Enter => self.commit(),
                _ => self.view.scroll(key.code),
            },
        }
        Ok(false)
    }
    fn edit(&mut self, key: KeyEvent) {
        if matches!(
            key.code,
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
        ) {
            self.follow_cursor = false;
            self.view.scroll(key.code);
            return;
        }
        self.follow_cursor = true;
        let previous = self.editor[..self.cursor]
            .char_indices()
            .last()
            .map_or(0, |(i, _)| i);
        let next = self.editor[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8());
        match key.code {
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.editor.clear();
                self.cursor = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.insert(&c.to_string())
            }
            KeyCode::Enter => self.insert("\n"),
            KeyCode::Left => self.cursor = previous,
            KeyCode::Right => self.cursor = next,
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.editor.len(),
            KeyCode::Backspace if self.cursor > 0 => {
                self.editor.replace_range(previous..self.cursor, "");
                self.cursor = previous;
            }
            KeyCode::Delete if self.cursor < self.editor.len() => {
                self.editor.replace_range(self.cursor..next, "");
            }
            _ => {}
        }
    }
    fn insert(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control() || *c == '\n') {
            if self.editor.len() + c.len_utf8() > MAX_JSON_BYTES {
                break;
            }
            self.editor.insert(self.cursor, c);
            self.cursor += c.len_utf8();
        }
    }
    pub(super) fn paste(&mut self, text: &str) {
        if matches!(self.page, Page::Edit | Page::AttachPath) && self.pending.is_none() {
            self.follow_cursor = true;
            self.insert(text);
        }
    }
    fn body(&self) -> String {
        if self.page == Page::Edit {
            return "Edit the JSON array. Give added items distinct keys. Home and End move to the start and end.".into();
        }
        let mut lines = Vec::new();
        if matches!(self.page, Page::AttachPath | Page::ConfirmAttach) {
            let pending = self.pending_attachment().cloned().unwrap_or(Value::Null);
            lines.push(format!(
                "Attach the original image to assertion {} (expected revision {}).",
                pending["target"]["id"], pending["expectedRevision"]
            ));
            lines.push(format!(
                "Proposer {} described it as: {}",
                self.proposal["proposer"], pending["description"]
            ));
            lines.push("Images already attached to this assertion:".into());
            if self.target_media.is_empty() {
                lines.push("  (none)".into());
            }
            lines.extend(self.target_media.iter().cloned());
            if self.page == Page::AttachPath {
                lines.push("Type or paste the path of the original file on this computer. Enter continues; Esc returns.".into());
            } else {
                lines.push(format!("File: {}", self.attach_path));
                lines.push(format!(
                    "s  store a copy without location/device metadata: {}",
                    if self.strip_metadata { "yes" } else { "no" }
                ));
                lines.push(format!(
                    "x  keep the proposer's description as an attributed interpretation: {}",
                    if self.accept_description { "yes" } else { "no" }
                ));
                lines.push("Enter stores and links the image with the selected options, then approves in one transaction. Esc returns.".into());
            }
            return lines.join("\n");
        }
        lines.push(
            "Shared changes require an explicit retract or supersede to preserve history.".into(),
        );
        if self.page == Page::ConfirmApprove {
            lines.push("Confirm approval of ALL reviewed items below: Enter approves atomically; Esc returns.".into());
        } else if self.page == Page::ConfirmDismiss {
            lines.push("Dismiss this proposal only: Enter confirms; Esc returns. Canonical evidence and history remain.".into());
        } else {
            lines.push(
                if self.proposal["status"] != "pending" {
                    "Resolved proposal   ↑↓ / PgUp PgDn scroll   Esc inbox"
                } else if self.blocked {
                    "Approval blocked   d dismiss proposal   ↑↓ / PgUp PgDn scroll   Esc inbox"
                } else if self.pending_attachment().is_some() {
                    "f attach the original file   d dismiss   ↑↓ / PgUp PgDn scroll   Esc inbox"
                } else {
                    "a approve   e edit/add items   d dismiss   ↑↓ / PgUp PgDn scroll   Esc inbox"
                }
                .into(),
            );
        }
        lines.push(format!(
            "Original proposer: {}   subject: {}",
            self.proposal["proposer"], self.proposal["subject"]
        ));
        lines.push(format!(
            "Proposal {} revision {}   status {}",
            self.proposal["id"], self.proposal["revision"], self.proposal["status"]
        ));
        lines.push(format!(
            "Current targets (no revision rebasing): {}",
            self.proposal["currentTargets"]
        ));
        lines.push(format!("Blocked state: {}", self.proposal["blockedError"]));
        let original = self.proposal["request"]["items"].as_array();
        if let Some(items) = original {
            for item in items {
                lines.push(format!(
                    "Original item {} (including evidence):\n{}",
                    item["itemKey"],
                    pretty(item)
                ));
            }
        }
        if let Some(items) = self.candidate.as_array() {
            for item in items {
                let previous = original
                    .and_then(|items| items.iter().find(|old| old["itemKey"] == item["itemKey"]));
                let label = match previous {
                    None => "owner-added",
                    Some(old) if old != item => "owner-edited",
                    _ => "original unchanged",
                };
                lines.push(format!(
                    "Reviewed item {} [{label}] (including evidence):\n{}",
                    item["itemKey"],
                    pretty(item)
                ));
            }
        }
        lines.join("\n")
    }
    pub(super) fn render(&mut self, frame: &mut Frame, area: Rect) {
        if self.page == Page::List {
            let count = self.items.len();
            let title = format!(
                "Garden inbox · Page {} · {}/{} · {} outside · next {}",
                self.cursor_history.len() + 1,
                (self.selected + 1).min(count),
                count,
                self.omitted,
                if self.next_cursor.is_some() {
                    "available"
                } else {
                    "none"
                }
            );
            let keys = if area.width >= 90 {
                "↑↓ select   Enter review   n next page   p previous page   r first page / refresh   Esc exit"
            } else {
                "Enter review  n next  p prev  r first  Esc exit"
            };
            let content = panel(frame, area, &title, keys, &self.message);
            let rows = self.items.iter().map(|item| {
                let id = item["id"].as_str().unwrap_or("(missing ID)");
                let id = super::inbox::fit_line(id, if area.width < 78 { 12 } else { 36 });
                format!(
                    "{}  {}  items:{}  {}",
                    id,
                    item["status"].as_str().unwrap_or("unknown"),
                    item["itemCount"].as_u64().unwrap_or(0),
                    item["proposer"].as_str().unwrap_or("unknown")
                )
            });
            self.view.list(
                frame,
                content,
                self.selected,
                rows,
                "No proposals on this page.",
            );
            return;
        }
        if self.pending.is_some() {
            let content = panel(
                frame,
                area,
                "Result uncertain",
                "Enter reconcile same operation",
                "",
            );
            self.view.top = 0;
            self.view.text(frame, content, &self.message);
            return;
        }
        let (title, keys) = match self.page {
            Page::Review if self.proposal["status"] != "pending" => (
                "Graph review · resolved",
                "Esc inbox  ↑↓ scroll  PgUp/PgDn  Home/End",
            ),
            Page::Review if self.blocked => (
                "Graph review · blocked",
                "d dismiss  Esc inbox  ↑↓ scroll  Home/End",
            ),
            Page::Review if self.pending_attachment().is_some() => (
                "Graph review · image",
                "f attach  d dismiss  Esc inbox  ↑↓ scroll  Home/End",
            ),
            Page::Review => (
                "Graph review",
                "a approve  e edit  d dismiss  Esc inbox  ↑↓ scroll  PgUp/PgDn  Home/End",
            ),
            Page::ConfirmApprove => (
                "Confirm batch approval",
                "Enter approve all  Esc cancel  ↑↓ scroll  Home/End",
            ),
            Page::ConfirmDismiss => (
                "Confirm dismissal",
                "Enter dismiss  Esc cancel  ↑↓ scroll  Home/End",
            ),
            Page::Edit => (
                "Edit graph items · local",
                "Ctrl+S review  Esc discard  ←→ move  ↑↓ scroll  Ctrl+U clear",
            ),
            Page::AttachPath => (
                "Image path",
                "Enter continue  Esc cancel  ←→ move  ↑↓ scroll",
            ),
            Page::ConfirmAttach => ("Confirm image", "Enter approve  Esc cancel  ↑↓ scroll"),
            Page::List => unreachable!(),
        };
        let options;
        let status = if self.page == Page::ConfirmAttach {
            let metadata = if self.strip_metadata { "Strip" } else { "Keep" };
            let description = if self.accept_description {
                "Keep"
            } else {
                "Skip"
            };
            options = format!("s {metadata} metadata   x {description} description");
            &options
        } else {
            &self.message
        };
        let content = panel(frame, area, title, keys, status);
        let mut body = self.body();
        if matches!(self.page, Page::Edit | Page::AttachPath) {
            body.push('\n');
            body.push_str(&self.editor[..self.cursor]);
            body.push('▏');
            if self.follow_cursor {
                let width = usize::from(content.width).max(1);
                let cursor_row = wrap_cells(&sanitize(&body), width).len() - 1;
                let last = cursor_row.saturating_sub(usize::from(content.height.saturating_sub(1)));
                self.view.top = self.view.top.clamp(last, cursor_row);
            }
            body.push_str(&self.editor[self.cursor..]);
        }
        self.view.text(frame, content, &body);
    }
    pub(super) fn report(&mut self, error: Error) {
        self.message = error.to_string();
    }
    pub(super) fn uncertain(&self) -> bool {
        self.pending.is_some()
    }
}
fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "Unavailable JSON".into())
}
