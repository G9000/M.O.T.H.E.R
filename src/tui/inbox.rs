//! Owner-only review controller. Pending drafts never enter normal context here.
mod diff;
#[cfg(test)]
mod tests;

use super::{
    Viewport, panel,
    source::{NOT_SENT, Source},
    text::{Passage, Tone, age, basis, column, fit_line, moment, sanitize, wrap_cells},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mother::error::{Error, Result};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    widgets::{Block, Borders, Padding, Paragraph},
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};

/// The list keeps room for a preview only on a window this wide.
const PREVIEW_WIDTH: u16 = 110;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InboxPage {
    List,
    Review,
    Edit,
    ConfirmSave,
    ConfirmDismiss,
    ConfirmTags,
    SaveReceipt,
    SavedRevision,
}

pub(super) struct Inbox {
    source: Source,
    page: InboxPage,
    workspace: Value,
    items: Vec<Value>,
    omitted: u64,
    selected: usize,
    proposal: Value,
    candidate: Value,
    editor: Option<Editor>,
    view: Viewport,
    // Retain the exact request after uncertain I/O. Enter retries it explicitly.
    pending: Option<Value>,
    last_save: Option<Value>,
    /// Tag changes picked for approval together, by proposal ID.
    marked: BTreeSet<String>,
    /// Titles and exact requests still to send. Each keeps its own operation ID.
    queue: VecDeque<(String, Value)>,
    tally: Tally,
    /// The proposal shown beside the list, or null when it could not be read.
    preview: Option<(String, Value)>,
    lost: bool,
    pub(super) message: String,
}

#[derive(Default)]
struct Tally {
    saved: usize,
    refused: Vec<String>,
}
impl Inbox {
    fn empty(source: impl Into<Source>) -> Self {
        Self {
            source: source.into(),
            page: InboxPage::List,
            workspace: Value::Null,
            items: vec![],
            omitted: 0,
            selected: 0,
            proposal: Value::Null,
            candidate: Value::Null,
            editor: None,
            view: Viewport::default(),
            pending: None,
            last_save: None,
            marked: BTreeSet::new(),
            queue: VecDeque::new(),
            tally: Tally::default(),
            preview: None,
            lost: false,
            message: IDLE.into(),
        }
    }
    pub(super) fn open_native(source: impl Into<Source>) -> Result<Self> {
        let mut inbox = Self::empty(source);
        inbox.reload()?;
        Ok(inbox)
    }
    pub(super) fn uncertain(&self) -> bool {
        self.pending.is_some()
    }
    /// True while the list may receive proposals from the running Garden.
    pub(super) fn waiting(&self) -> bool {
        self.source.live() && self.page == InboxPage::List && self.pending.is_none()
    }
    /// Pick up new proposals without disturbing the selection or the last message.
    pub(super) fn catch_up(&mut self) {
        let before = self.items.len();
        match self.reload() {
            Ok(()) if std::mem::take(&mut self.lost) => self.message = "Connected again.".into(),
            Ok(()) => {
                if let Some(new @ 1..) = self.items.len().checked_sub(before) {
                    self.message = if new == 1 {
                        "A new proposal arrived.".into()
                    } else {
                        format!("{new} new proposals arrived.")
                    };
                }
            }
            Err(error) => {
                self.lost = true;
                self.message = error.into_message();
            }
        }
    }
    fn reload(&mut self) -> Result<()> {
        let list = self.source.list()?;
        let current = self.current()["id"].clone();
        self.workspace = list["workspace"].clone();
        self.items = list["proposals"].as_array().cloned().unwrap_or_default();
        self.omitted = list["omitted"].as_u64().unwrap_or(0);
        self.selected = self
            .items
            .iter()
            .position(|p| p["id"] == current)
            .unwrap_or(self.selected)
            .min(self.items.len().saturating_sub(1));
        self.marked
            .retain(|id| self.items.iter().any(|p| p["id"] == id.as_str()));
        self.preview = None;
        Ok(())
    }
    fn current(&self) -> &Value {
        self.items.get(self.selected).unwrap_or(&Value::Null)
    }
    fn open_selected(&mut self) -> Result<()> {
        if let Some(id) = self.current()["id"].as_str() {
            let proposal = self.source.get(id)?;
            self.open_proposal(proposal);
        }
        Ok(())
    }
    /// Open the neighboring proposal, unless that would drop an edit.
    fn step(&mut self, forward: bool) -> Result<()> {
        if self.candidate != self.proposal["record"] {
            self.message = "Save your edit, or press Esc to leave without it.".into();
            return Ok(());
        }
        let next = if forward {
            self.selected + 1
        } else {
            self.selected.wrapping_sub(1)
        };
        if next >= self.items.len() {
            self.message = if forward {
                "This is the last proposal."
            } else {
                "This is the first proposal."
            }
            .into();
            return Ok(());
        }
        self.selected = next;
        self.open_selected()
    }
    fn open_proposal(&mut self, proposal: Value) {
        self.candidate = proposal["record"].clone();
        self.proposal = proposal;
        self.page = InboxPage::Review;
        self.view.top = 0;
        self.editor = None;
        self.message = if self.proposal["status"] != "pending" {
            "Already resolved. Return to the inbox."
        } else if self.stale() {
            "Conflict. Request a fresh proposal or dismiss this one."
        } else if self.proposal["lifecycle"].is_object() {
            "Check every item. This decision applies to the whole list."
        } else {
            "Check the source and changes before sharing."
        }
        .into();
    }
    fn stale(&self) -> bool {
        self.conflicts(&self.proposal)
    }
    fn conflicts(&self, proposal: &Value) -> bool {
        proposal["conflict"] == true
            || (!self.workspace.is_null() && proposal["generation"] != self.workspace["generation"])
    }
    fn request(&self, proposal: &Value, action: &str) -> Value {
        json!({"workspaceId":self.workspace["id"],"generation":self.workspace["generation"],
            "operationId":uuid::Uuid::new_v4().to_string(),"proposalId":proposal["id"],
            "expectedRevision":proposal["revision"],"action":action})
    }
    /// Send the frozen request. None means the outcome is unknown and the request is kept.
    fn send(&mut self) -> Option<Result<Value>> {
        let request = self.pending.clone()?;
        let outcome = self.source.review(request);
        if let Err(error) = &outcome
            && error.code() == "STORE_UNAVAILABLE"
        {
            self.message = UNCERTAIN.into();
            return None;
        }
        self.pending = None;
        Some(outcome)
    }
    /// Reconcile an uncertain request before anything else. A stopped owner cannot settle it.
    fn retry(&mut self) -> Option<Result<Value>> {
        let request = self.pending.clone();
        let outcome = self.send();
        if let Some(Err(error)) = &outcome
            && error.code() == NOT_SENT
        {
            self.pending = request;
            self.message = format!("{UNCERTAIN} M.O.T.H.E.R has to be running first.");
            return None;
        }
        outcome
    }
    /// Approve the marked tag changes one operation at a time.
    fn commit_tags(&mut self) {
        let mut retry = self.pending.is_some();
        if !retry && self.queue.is_empty() {
            self.tally = Tally::default();
            self.queue = self
                .items
                .iter()
                .filter(|p| self.is_marked(p))
                .map(|p| (value(p, "title").to_owned(), self.request(p, "save")))
                .collect();
        }
        let mut stopped = None;
        while let Some((title, request)) = self.queue.front().cloned() {
            let outcome = if std::mem::take(&mut retry) {
                self.retry()
            } else {
                self.pending = Some(request);
                self.send()
            };
            match outcome {
                None => return,
                Some(Ok(_)) => self.tally.saved += 1,
                Some(Err(error)) if error.code() == NOT_SENT => {
                    stopped = Some(error.into_message());
                    break;
                }
                Some(Err(error)) => {
                    self.tally
                        .refused
                        .push(format!("{title}: {}", error.into_message()));
                }
            }
            self.queue.pop_front();
        }
        self.queue.clear();
        self.marked.clear();
        self.page = InboxPage::List;
        let Tally { saved, refused } = std::mem::take(&mut self.tally);
        let mut message = format!("Approved {}.", count(saved, "tag change"));
        if let Some(first) = refused.first() {
            message.push_str(&format!(" {} not approved. {first}", refused.len()));
        }
        if let Some(reason) = stopped {
            message.push_str(&format!(" {reason}"));
        }
        if let Err(error) = self.reload() {
            message.push_str(&format!(" Inbox refresh failed: {}", error.into_message()));
        }
        self.message = message;
    }
    fn is_marked(&self, row: &Value) -> bool {
        row["id"]
            .as_str()
            .is_some_and(|id| self.marked.contains(id))
    }
    fn commit(&mut self, action: &str) {
        let outcome = if self.pending.is_some() {
            self.retry()
        } else {
            let mut request = self.request(&self.proposal, action);
            if action == "save" && !self.proposal["lifecycle"].is_object() {
                request["record"] = self.candidate.clone();
            }
            self.pending = Some(request);
            self.send()
        };
        let Some(outcome) = outcome else {
            return;
        };
        match outcome {
            Ok(receipt) => {
                self.page = InboxPage::List;
                self.proposal = Value::Null;
                self.editor = None;
                let outcome = if receipt["receipt"]["lifecycle"].is_object() {
                    self.last_save = Some(receipt);
                    self.page = InboxPage::SaveReceipt;
                    self.view.top = 0;
                    "Discovery updated for all selected memories."
                } else if receipt["status"] == "saved" {
                    self.last_save = Some(receipt);
                    self.page = InboxPage::SaveReceipt;
                    self.view.top = 0;
                    "Saved to shared memory."
                } else {
                    "Dismissed. Shared memory was not changed."
                };
                self.message = outcome.into();
                if let Err(error) = self.reload() {
                    self.message = format!("{outcome} Inbox refresh failed: {error}");
                }
            }
            Err(error) => {
                self.page = InboxPage::Review;
                self.message = refusal(&error);
            }
        }
    }
    /// Returns true when the owner leaves this inbox.
    pub(super) fn input(&mut self, key: KeyEvent) -> Result<bool> {
        if matches!(
            self.page,
            InboxPage::Review
                | InboxPage::SaveReceipt
                | InboxPage::SavedRevision
                | InboxPage::ConfirmSave
                | InboxPage::ConfirmDismiss
                | InboxPage::ConfirmTags
        ) && self.pending.is_none()
        {
            self.view.scroll(key.code);
        }
        match self.page {
            InboxPage::List => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => return Ok(true),
                KeyCode::Char('v') if self.last_save.is_some() => {
                    self.page = InboxPage::SaveReceipt;
                    self.view.top = 0;
                }
                KeyCode::Char('r') => {
                    self.reload()?;
                    self.message = "Inbox refreshed.".into();
                }
                KeyCode::Enter => self.open_selected()?,
                KeyCode::Char(' ') => match self.current() {
                    row if row["change"] == "tags" => {
                        let id = value(row, "id").to_owned();
                        if !self.marked.remove(&id) {
                            self.marked.insert(id);
                        }
                        self.selected = (self.selected + 1).min(self.items.len() - 1);
                    }
                    row if row.is_null() => {}
                    _ => self.message =
                        "Only tag changes can be approved together. Press Enter to read this one."
                            .into(),
                },
                KeyCode::Char('a') => {
                    let tags: BTreeSet<_> = self
                        .items
                        .iter()
                        .filter(|p| p["change"] == "tags")
                        .map(|p| value(p, "id").to_owned())
                        .collect();
                    if tags.is_empty() {
                        self.message = "No tag changes are waiting.".into();
                    }
                    self.marked = if self.marked == tags {
                        BTreeSet::new()
                    } else {
                        tags
                    };
                }
                KeyCode::Char('s') if !self.marked.is_empty() => {
                    self.page = InboxPage::ConfirmTags;
                    self.view.top = 0;
                }
                code => {
                    self.selected =
                        self.view
                            .navigate(code, self.selected, self.items.len().saturating_sub(1))
                }
            },
            InboxPage::Review => match key.code {
                KeyCode::Esc => {
                    self.page = InboxPage::List;
                    self.message = IDLE.into();
                    self.reload()?;
                }
                KeyCode::Char('r') => {
                    let id = self.proposal["id"].as_str().unwrap_or_default();
                    let current = self.source.get(id)?;
                    // Keep the owner's unsaved edit. Refresh only current-state evidence.
                    self.proposal = current;
                    self.reload()?;
                    self.view.top = 0;
                    self.message = if self.proposal["status"] != "pending" {
                        "Already resolved. Return to the inbox."
                    } else {
                        "Current state refreshed. Your candidate edit is kept."
                    }
                    .into();
                }
                KeyCode::Char('n') => self.step(true)?,
                KeyCode::Char('p') => self.step(false)?,
                KeyCode::Char('s' | 'd' | 'e') if self.proposal["status"] != "pending" => {
                    self.message = "Already resolved. Return to the inbox.".into();
                }
                KeyCode::Char('e') if !self.proposal["lifecycle"].is_object() => {
                    self.editor = Some(Editor::new(&self.candidate));
                    self.page = InboxPage::Edit;
                }
                KeyCode::Char('s') => {
                    if self.stale() {
                        self.message="The target or workspace changed. Request a fresh proposal; this one can still be dismissed.".into();
                    } else {
                        self.page = InboxPage::ConfirmSave;
                        self.view.top = 0;
                    }
                }
                KeyCode::Char('d') => {
                    self.page = InboxPage::ConfirmDismiss;
                    self.view.top = 0;
                }
                _ => {}
            },
            InboxPage::Edit => {
                if key.code == KeyCode::Esc {
                    self.editor = None;
                    self.page = InboxPage::Review;
                } else if key.code == KeyCode::Char('s')
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                {
                    if let Some(editor) = self.editor.take() {
                        self.candidate = editor.draft(&self.candidate);
                    }
                    self.page = InboxPage::Review;
                    self.view.top = 0;
                    self.message = "Edited candidate. Review it, then press s to save.".into();
                } else if let Some(editor) = self.editor.as_mut() {
                    editor.input(key);
                }
            }
            InboxPage::ConfirmSave | InboxPage::ConfirmDismiss => match key.code {
                KeyCode::Esc if self.pending.is_none() => {
                    self.page = InboxPage::Review;
                    self.view.top = 0;
                }
                KeyCode::Enter => {
                    self.view.top = 0;
                    let action = if self.page == InboxPage::ConfirmSave {
                        "save"
                    } else {
                        "dismiss"
                    };
                    self.commit(action);
                }
                _ => {}
            },
            InboxPage::ConfirmTags => match key.code {
                KeyCode::Esc if self.pending.is_none() => {
                    self.page = InboxPage::List;
                    self.view.top = 0;
                }
                KeyCode::Enter => {
                    self.view.top = 0;
                    self.commit_tags();
                }
                _ => {}
            },
            InboxPage::SaveReceipt => match key.code {
                KeyCode::Char('n') if !self.items.is_empty() => self.open_selected()?,
                KeyCode::Enter
                    if !self
                        .last_save
                        .as_ref()
                        .is_some_and(|r| r["receipt"]["lifecycle"].is_object()) =>
                {
                    self.page = InboxPage::SavedRevision;
                    self.view.top = 0;
                }
                KeyCode::Esc => {
                    self.page = InboxPage::List;
                    self.view.top = 0;
                }
                _ => {}
            },
            InboxPage::SavedRevision if key.code == KeyCode::Esc => {
                self.page = InboxPage::SaveReceipt;
                self.view.top = 0;
            }
            InboxPage::SavedRevision => {}
        }
        Ok(false)
    }
    pub(super) fn paste(&mut self, text: &str) {
        if self.page == InboxPage::Edit
            && let Some(editor) = self.editor.as_mut()
        {
            editor.insert(text);
        }
    }
    pub(super) fn render(&mut self, frame: &mut Frame, area: Rect) {
        if self.page == InboxPage::List {
            self.render_list(frame, area);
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
        let (title, keys, status) = match self.page {
            InboxPage::Review if self.proposal["status"] != "pending" => (
                "Review memory · resolved",
                "↑↓ scroll   r refresh   Esc inbox",
                self.message.as_str(),
            ),
            InboxPage::Review if self.stale() => (
                "Review memory · conflict",
                "d dismiss   r refresh   Esc inbox",
                self.message.as_str(),
            ),
            InboxPage::Review if self.proposal["lifecycle"].is_object() => (
                "Review memory discovery",
                "s approve all  d dismiss  n/p next  r refresh  Esc inbox  ↑↓ scroll",
                self.message.as_str(),
            ),
            InboxPage::Review => (
                "Review memory",
                "s save  e edit  d dismiss  n/p next  r refresh  Esc inbox  ↑↓ scroll",
                self.message.as_str(),
            ),
            InboxPage::Edit => (
                "Edit candidate · local",
                "Tab field  Ctrl+S review  Esc cancel  ←→ change  Ctrl+U clear",
                "",
            ),
            InboxPage::SaveReceipt
                if self
                    .last_save
                    .as_ref()
                    .is_some_and(|r| r["receipt"]["lifecycle"].is_object()) =>
            {
                (
                    "Memory discovery receipt",
                    "Esc inbox   ↑↓ scroll",
                    self.message.as_str(),
                )
            }
            InboxPage::ConfirmTags => (
                "Approve tag changes",
                "Enter approve all shown   Esc back   ↑↓ scroll",
                "",
            ),
            InboxPage::SaveReceipt => (
                "Save receipt",
                if self.items.is_empty() {
                    "Enter saved revision   Esc inbox   ↑↓ scroll"
                } else {
                    "n next proposal   Enter saved revision   Esc inbox"
                },
                self.message.as_str(),
            ),
            InboxPage::SavedRevision => {
                ("Saved revision", "Esc receipt   ↑↓ scroll   Home/End", "")
            }
            InboxPage::ConfirmSave => ("Confirm save", "Enter save   Esc cancel   ↑↓ scroll", ""),
            InboxPage::ConfirmDismiss => (
                "Confirm dismissal",
                "Enter dismiss   Esc cancel   ↑↓ scroll",
                "",
            ),
            InboxPage::List => unreachable!(),
        };
        let content = panel(frame, area, title, keys, status);
        let body: Passage = match self.page {
            InboxPage::List => unreachable!(),
            InboxPage::Review => review(&self.proposal, &self.candidate, self.stale()),
            InboxPage::ConfirmSave | InboxPage::ConfirmDismiss
                if self.proposal["lifecycle"].is_object() =>
            {
                plain(archive_review(&self.proposal, self.page, self.stale()))
            }
            InboxPage::ConfirmTags => self.marked_changes(),
            InboxPage::Edit => {
                let body = self.editor.as_ref().map_or_else(String::new, |e| {
                    e.display(
                        usize::from(content.width).max(1),
                        usize::from(content.height).max(2),
                    )
                });
                frame.render_widget(Paragraph::new(sanitize(&body)), content);
                return;
            }
            InboxPage::SaveReceipt | InboxPage::SavedRevision => {
                let Some(result) = &self.last_save else {
                    frame.render_widget(Paragraph::new("No save receipt available."), content);
                    return;
                };
                let receipt = &result["receipt"];
                let record = &receipt["record"];
                let mut lines = Vec::new();
                if self.page == InboxPage::SavedRevision {
                    self.view.passage(frame, content, &record_passage(record));
                    return;
                }
                if let Some(items) = receipt["lifecycle"]["items"].as_array() {
                    lines.push(format!("Operation  {}", value(receipt, "operationId")));
                    lines.push(format!("Committed  {}", value(receipt, "committedAt")));
                    for item in items {
                        lines.push(format!(
                            "{}  {}  ·  curation {}",
                            value(item, "id"),
                            value(item, "state"),
                            item["curationRevision"]
                        ));
                    }
                } else {
                    lines.extend([
                        "Saved to shared memory.".into(),
                        format!("Record     {}", value(record, "id")),
                        format!("Revision   {}", record["revision"]),
                        format!("Operation  {}", value(receipt, "operationId")),
                        format!("Committed  {}", value(receipt, "committedAt")),
                        format!("Proposal   {}", value(result, "proposalId")),
                        format!("Generation {}", value(receipt, "generation")),
                    ]);
                }
                plain(lines)
            }
            InboxPage::ConfirmSave | InboxPage::ConfirmDismiss => {
                let verb = if self.page == InboxPage::ConfirmSave {
                    "Save this candidate to shared context?"
                } else {
                    "Dismiss this proposal?"
                };
                plain(vec![format!(
                    "{verb}\n\n{}\n\n{}\n\nEnter confirms this one item. Esc returns to review.",
                    value(&self.candidate, "title"),
                    if self.page == InboxPage::ConfirmSave {
                        "Other connected harnesses can retrieve the approved record."
                    } else {
                        "The proposal stays in audit history. It will not become active context."
                    }
                )])
            }
        };
        self.view.passage(frame, content, &body);
    }
    fn render_list(&mut self, frame: &mut Frame, area: Rect) {
        let total = self.items.len();
        let position = (self.selected + 1).min(total);
        let mut title = format!("Memory Inbox · {position}/{total}");
        if self.omitted > 0 {
            title.push_str(&format!(" · {} more pending", self.omitted));
        }
        if !self.marked.is_empty() {
            title.push_str(&format!(" · {} marked", self.marked.len()));
        }
        let tags = self.items.iter().any(|p| p["change"] == "tags");
        let wide = area.width >= 72;
        let keys = if !self.marked.is_empty() {
            "s approve marked   Space mark   a all or none   Enter review   Esc exit"
        } else if tags && wide {
            "↑↓ select   Enter review   Space mark tags   a mark all tags   Esc exit"
        } else {
            match (self.last_save.is_some(), wide) {
                (true, true) => {
                    "↑↓ select   Enter review   v last save receipt   r refresh   Esc exit"
                }
                (false, true) => "↑↓ select   PgUp/PgDn jump   Enter review   r refresh   Esc exit",
                (true, false) => "Enter review  v receipt  r refresh  Esc exit",
                (false, false) => "↑↓ select  Enter review  r refresh  Esc exit",
            }
        };
        let mut content = panel(frame, area, &title, keys, &self.message);
        let beside = area.width >= PREVIEW_WIDTH && content.height >= 8 && total > 0;
        if beside {
            let [list, side] =
                Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)])
                    .areas(content);
            content = list;
            let block = Block::new()
                .borders(Borders::LEFT)
                .border_style(Style::new().fg(Color::DarkGray))
                .padding(Padding::left(1));
            let inner = block.inner(side);
            frame.render_widget(block, side);
            Viewport::default().passage(frame, inner, &self.look_ahead());
        }
        let width = usize::from(content.width).saturating_sub(2);
        let now = chrono::Utc::now();
        let marked = &self.marked;
        let rows = self.items.iter().map(|p| {
            let mark = match (tags, p["change"] == "tags", marked.contains(value(p, "id"))) {
                (false, ..) => "",
                (true, false, _) => "    ",
                (true, true, true) => "[x] ",
                (true, true, false) => "[ ] ",
            };
            let title = format!("{mark}{}", value(p, "title"));
            let details = [
                summary(p),
                // The preview already names who sent it and when.
                if beside {
                    String::new()
                } else {
                    value(p, "actor").to_owned()
                },
                if beside {
                    String::new()
                } else {
                    age(value(p, "createdAt"), now)
                },
            ];
            let details = details
                .iter()
                .filter(|part| !part.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" · ");
            if width < 50 {
                return format!("{}  ·  {details}", fit_line(&title, width * 2 / 3));
            }
            format!("{}  {details}", column(&title, width / 2))
        });
        self.view.list(
            frame,
            content,
            self.selected,
            rows,
            if self.source.live() {
                "Nothing waiting for review. New proposals appear here on their own."
            } else {
                "Nothing waiting for review."
            },
        );
    }
    /// The selected proposal, read once and shown beside the list.
    fn look_ahead(&mut self) -> Passage {
        let id = value(self.current(), "id").to_owned();
        if self.preview.as_ref().is_none_or(|(shown, _)| *shown != id) {
            let proposal = self.source.get(&id).unwrap_or_default();
            self.preview = Some((id, proposal));
        }
        match &self.preview {
            Some((_, p)) if p.is_object() => review(p, &p["record"], self.conflicts(p)),
            _ => vec![(Tone::Quiet, "Press Enter to read this proposal.".into())],
        }
    }
    /// Every marked change in full. Approval covers exactly what this page lists.
    fn marked_changes(&self) -> Passage {
        let rows: Vec<_> = self.items.iter().filter(|p| self.is_marked(p)).collect();
        let mut lines = vec![(
            Tone::Plain,
            format!(
                "Approve {}? Titles, stories, sources and dates stay as they are.\n",
                count(rows.len(), "tag change")
            ),
        )];
        for row in rows {
            lines.push((
                Tone::Heading,
                format!("{}  ·  {}", value(row, "title"), value(row, "actor")),
            ));
            for change in tag_changes(row) {
                lines.push((tone(&change), format!("  {change}")));
            }
        }
        lines
    }
}

const IDLE: &str = "Proposals stay outside shared recall until saved.";
const UNCERTAIN: &str =
    "Result uncertain. Enter checks/retries the identical operation. Do not submit another review.";

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn refusal(error: &Error) -> String {
    if error.code() == NOT_SENT {
        return format!("Not sent. {error}");
    }
    format!(
        "Not saved: {error}. Refresh to inspect current state; stale proposals need a new capture."
    )
}

fn plain(lines: impl IntoIterator<Item = String>) -> Passage {
    lines.into_iter().map(|line| (Tone::Plain, line)).collect()
}

fn tag_changes(row: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    for key in ["tags", "tagAliases"] {
        diff::append_link_changes(&mut lines, key, &row["before"][key], &row["after"][key]);
    }
    lines
}

/// What a listed proposal would do, short enough for one row.
fn summary(row: &Value) -> String {
    match value(row, "change") {
        "tags" => tag_changes(row)
            .iter()
            .map(|change| match change.split_once(": ") {
                Some((verb, name)) if verb.starts_with("Added") => format!("+{name}"),
                Some((_, name)) => format!("\u{2212}{name}"),
                None => change.clone(),
            })
            .collect::<Vec<_>>()
            .join(" "),
        "edit" => "correction".into(),
        other => other.into(),
    }
}

/// Color only lines this screen wrote itself, by the words or signs they start with.
fn tone(line: &str) -> Tone {
    if line.starts_with("Added ") || line.starts_with("  + ") {
        Tone::Added
    } else if line.starts_with("Removed ") || line.starts_with("  \u{2212} ") {
        Tone::Removed
    } else {
        Tone::Plain
    }
}

/// The whole proposal in reading order: who and why, what changes, then the complete text.
fn review(p: &Value, candidate: &Value, stale: bool) -> Passage {
    if p["lifecycle"].is_object() {
        return plain(archive_review(p, InboxPage::Review, stale));
    }
    let before = &p["before"];
    let edited = *candidate != p["record"];
    let only_tags = !edited && *before == p["currentRecord"] && diff::only_tags(before, candidate);
    let mut lines: Passage = vec![(
        Tone::Heading,
        format!(
            "{} from {}",
            if before.is_null() {
                "New memory"
            } else if only_tags {
                "Tag change"
            } else {
                "Correction"
            },
            value(p, "actor")
        ),
    )];
    if value(&p["record"], "kind") != "memory" && before.is_null() {
        lines[0].1 = format!(
            "New {} from {}",
            value(&p["record"], "kind"),
            value(p, "actor")
        );
    }
    if let Some(time) = p["createdAt"].as_str() {
        lines[0].1.push_str(&format!(" · {}", moment(time)));
    }
    lines.push((Tone::Plain, format!("Source: {}", value(p, "source"))));
    lines.push((
        Tone::Plain,
        format!("Certainty: {}", basis(value(p, "basis"))),
    ));
    if p["status"] != "pending" {
        lines.push((Tone::Plain, format!("State: {}", value(p, "status"))));
    }
    if stale {
        lines.push((
            Tone::Alert,
            "CONFLICT: target/workspace changed. Save is blocked; request a fresh proposal.".into(),
        ));
    }
    if p["duplicateRecordId"].is_string() {
        lines.push((
            Tone::Alert,
            format!(
                "Possible duplicate: {}. Inspect the existing record before saving.",
                value(p, "duplicateRecordId")
            ),
        ));
    }
    // A tag change rewrites nothing, so a similar story elsewhere does not matter.
    let similar = if only_tags {
        &Value::Null
    } else {
        &p["similarRecordIds"]
    };
    for id in similar.as_array().into_iter().flatten() {
        lines.push((
            Tone::Alert,
            format!(
                "Related title/content: {}. Compare before saving.",
                id.as_str().unwrap_or("")
            ),
        ));
    }
    lines.push((Tone::Plain, String::new()));
    let mut changes = Vec::new();
    diff::append_changes(&mut changes, before, candidate);
    if let Some(heading) = (!before.is_null()).then(|| changes.remove(0)) {
        lines.push((Tone::Heading, heading));
    }
    lines.extend(changes.into_iter().map(|line| (tone(&line), line)));
    let mut section = |heading: String, record: &Value| {
        lines.push((Tone::Quiet, heading));
        lines.extend(record_passage(record));
        lines.push((Tone::Plain, String::new()));
    };
    if only_tags {
        section("The memory, with its new tags".into(), candidate);
        return lines;
    }
    if before.is_null() {
        section(
            if edited {
                "Edited candidate"
            } else {
                "Proposed memory"
            }
            .into(),
            candidate,
        );
    } else {
        section(
            if edited {
                "After · Edited candidate"
            } else {
                "After · Proposed candidate"
            }
            .into(),
            candidate,
        );
        section("Before (at capture)".into(), before);
    }
    if p["currentRecord"] != *before {
        section(
            "Current record (changed since capture)".into(),
            &p["currentRecord"],
        );
    }
    if edited {
        section("Original proposal before your edits".into(), &p["record"]);
    }
    if before.is_null() {
        lines.push((
            Tone::Quiet,
            "Before: nothing. No existing memory is replaced.".into(),
        ));
    } else {
        lines.pop();
    }
    lines
}

fn archive_review(p: &Value, page: InboxPage, stale: bool) -> Vec<String> {
    let mut lines = vec![format!(
        "{}  ·  requested by {}",
        value(p, "title"),
        value(p, "actor")
    )];
    if stale {
        lines.push("Conflict. Refresh or dismiss this proposal.".into());
    }
    lines.push(match page {
        InboxPage::ConfirmDismiss => "Dismiss this entire request? No memory will change.",
        _ if p["lifecycle"]["action"] == "restore" => "Return these memories to ordinary recall where privacy and keepsake settings allow.",
        _ if p["lifecycle"]["action"] == "classify" => "Change the recall space. Original wording and privacy stay unchanged.",
        _ if p["lifecycle"]["action"] == "link" => "Add a link for discovery. It does not establish a source or a fact.",
        _ if p["lifecycle"]["action"] == "unlink" => "Remove a discovery link. Source references stay unchanged.",
        _ if p["lifecycle"]["action"] == "reindex" => "Request a fresh local search index for this revision. The original stays unchanged.",
        _ => "Move these memories out of ordinary recall and the living Garden. Originals and revisions stay available.",
    }.into());
    if page == InboxPage::ConfirmSave {
        lines.push("Enter confirms the whole list. Esc returns to review.".into());
    }
    for (index, item) in p["lifecycle"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let row = &p["reviewItems"][index];
        lines.push(format!(
            "\n{}. {} · {}",
            index + 1,
            value(row, "title"),
            value(row, "actor")
        ));
        lines.push(format!(
            "{} · revision {} · curation {}",
            value(item, "id"),
            item["expectedRevision"],
            item["expectedCurationRevision"]
        ));
        if let Some(reason) = item["reason"].as_str() {
            lines.push(format!("Reason · {reason}"));
        }
        if let Some(space) = item["space"].as_str() {
            lines.push(format!("Recall space · {space}"));
        }
        if let Some(peer) = item.get("relatedTo") {
            lines.push(format!(
                "Related · {} · {} · revision {}",
                value(row, "primaryTitle"),
                value(peer, "id"),
                peer["expectedRevision"]
            ));
        }
        if let Some(primary) = item.get("consolidatedInto") {
            lines.push(format!(
                "Primary · {} · {} · revision {}",
                value(row, "primaryTitle"),
                value(primary, "id"),
                primary["expectedRevision"]
            ));
        }
    }
    lines
}

fn value<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
pub(crate) fn append_record(lines: &mut Vec<String>, record: &Value) {
    lines.extend(record_passage(record).into_iter().map(|(_, line)| line));
}

/// A complete record: the story first, then its bookkeeping.
fn record_passage(record: &Value) -> Passage {
    if record.is_null() {
        return vec![(Tone::Plain, "No record.".into())];
    }
    let mut lines = vec![(Tone::Heading, value(record, "title").to_owned())];
    let mut story = Vec::new();
    diff::append_content(&mut story, value(record, "content"));
    lines.extend(plain(story));
    lines.push((Tone::Plain, String::new()));
    let mut details = vec![format!(
        "{} · {} · {}",
        value(record, "kind"),
        value(record, "status"),
        basis(value(record, "basis"))
    )];
    let list = |key: &str| record[key].as_array().into_iter().flatten();
    let tags: Vec<_> = list("tags").filter_map(Value::as_str).collect();
    if !tags.is_empty() {
        details.push(format!("Tags: {}", tags.join(", ")));
    }
    for alias in list("tagAliases") {
        details.push(format!("Tag alias: {}", diff::describe(alias)));
    }
    for source in list("sources") {
        details.push(format!(
            "Source link: {} — {}",
            value(source, "label"),
            value(source, "uri")
        ));
    }
    for reference in list("references") {
        details.push(format!(
            "Related record: {}",
            reference.as_str().unwrap_or("")
        ));
    }
    if let Some(actor) = record["actor"].as_str() {
        details.push(format!("Written by: {actor}"));
    }
    for (key, label) in [("createdAt", "Created"), ("updatedAt", "Updated")] {
        if let Some(time) = record[key].as_str() {
            details.push(format!("{label}: {}", moment(time)));
        }
    }
    if let Some(revision) = record["revision"].as_u64() {
        details.push(format!("Revision {revision}"));
    }
    if let Some(id) = record["id"].as_str() {
        details.push(format!("Record: {id}"));
    }
    lines.extend(details.into_iter().map(|line| (Tone::Quiet, line)));
    lines
}

struct Editor {
    fields: [String; 4],
    cursors: [usize; 4],
    selected: usize,
    kind: String,
}
impl Editor {
    fn new(draft: &Value) -> Self {
        let fields = ["title", "content", "status", "basis"].map(|k| value(draft, k).to_owned());
        let cursors = fields.each_ref().map(|s| s.len());
        Self {
            fields,
            cursors,
            selected: 0,
            kind: value(draft, "kind").into(),
        }
    }
    fn count(&self) -> usize {
        if self.kind == "memory" { 4 } else { 3 }
    }
    fn choices(&self) -> &'static [&'static str] {
        if self.selected == 3 {
            &["owner_statement", "source", "model_inference"]
        } else {
            match self.kind.as_str() {
                "memory" => &["active", "retracted"],
                "decision" => &["proposed", "confirmed", "superseded", "retracted"],
                _ => &["todo", "doing", "blocked", "done", "cancelled"],
            }
        }
    }
    fn insert(&mut self, text: &str) {
        if self.selected >= 2 {
            return;
        }
        let max = if self.selected == 0 { 240 } else { 12000 };
        let field = &mut self.fields[self.selected];
        let cursor = &mut self.cursors[self.selected];
        let mut used = field.encode_utf16().count();
        for c in text
            .chars()
            .filter(|c| !c.is_control() || (*c == '\n' && self.selected == 1))
        {
            if used + c.len_utf16() > max {
                break;
            }
            field.insert(*cursor, c);
            *cursor += c.len_utf8();
            used += c.len_utf16();
        }
    }
    fn input(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Tab => self.selected = (self.selected + 1) % self.count(),
            KeyCode::BackTab => self.selected = (self.selected + self.count() - 1) % self.count(),
            KeyCode::Left | KeyCode::Right if self.selected >= 2 => {
                let choices = self.choices();
                let index = choices
                    .iter()
                    .position(|s| *s == self.fields[self.selected])
                    .unwrap_or(0);
                let next = if key.code == KeyCode::Left {
                    (index + choices.len() - 1) % choices.len()
                } else {
                    (index + 1) % choices.len()
                };
                self.fields[self.selected] = choices[next].into();
            }
            KeyCode::Char('u')
                if key.modifiers.contains(KeyModifiers::CONTROL) && self.selected < 2 =>
            {
                self.fields[self.selected].clear();
                self.cursors[self.selected] = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.insert(&c.to_string())
            }
            KeyCode::Enter if self.selected == 1 => self.insert("\n"),
            _ if self.selected < 2 => {
                let field = &mut self.fields[self.selected];
                let cursor = &mut self.cursors[self.selected];
                let previous = field[..*cursor].char_indices().last().map_or(0, |(i, _)| i);
                let next = field[*cursor..]
                    .chars()
                    .next()
                    .map_or(*cursor, |c| *cursor + c.len_utf8());
                match key.code {
                    KeyCode::Left => *cursor = previous,
                    KeyCode::Right => *cursor = next,
                    KeyCode::Backspace if *cursor > 0 => {
                        field.replace_range(previous..*cursor, "");
                        *cursor = previous;
                    }
                    KeyCode::Delete if *cursor < field.len() => {
                        field.replace_range(*cursor..next, "");
                    }
                    KeyCode::Home => *cursor = field[..*cursor].rfind('\n').map_or(0, |i| i + 1),
                    KeyCode::End => {
                        *cursor += field[*cursor..].find('\n').unwrap_or(field.len() - *cursor)
                    }
                    KeyCode::Up | KeyCode::Down => {
                        let start = field[..*cursor].rfind('\n').map_or(0, |i| i + 1);
                        let column = field[start..*cursor].chars().count();
                        let target = if key.code == KeyCode::Up {
                            start
                                .checked_sub(1)
                                .map(|end| (field[..end].rfind('\n').map_or(0, |i| i + 1), end))
                        } else {
                            field[*cursor..].find('\n').map(|offset| {
                                let begin = *cursor + offset + 1;
                                (
                                    begin,
                                    begin
                                        + field[begin..].find('\n').unwrap_or(field.len() - begin),
                                )
                            })
                        };
                        if let Some((start, end)) = target {
                            *cursor = start
                                + field[start..end]
                                    .char_indices()
                                    .nth(column)
                                    .map_or(end - start, |(i, _)| i);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn draft(self, original: &Value) -> Value {
        let mut draft = original.clone();
        draft["title"] = json!(self.fields[0]);
        draft["content"] = json!(self.fields[1]);
        draft["status"] = json!(self.fields[2]);
        if self.kind == "memory" {
            draft["basis"] = json!(self.fields[3]);
        }
        draft
    }
    fn display(&self, width: usize, height: usize) -> String {
        let labels = ["Title", "Content", "Status", "Certainty"];
        let compact = height < self.count() + 2;
        let mut lines = Vec::new();
        if !compact {
            lines.push(fit_line(
                "Edits stay local until you review and Save.",
                width,
            ));
        }
        let reserved = if compact { 1 } else { self.count() + 1 };
        let available = height.saturating_sub(reserved).max(1);
        for (i, label) in labels.iter().enumerate().take(self.count()) {
            if i != self.selected {
                if compact {
                    continue;
                }
                let preview = if i == 1 {
                    format!("{} characters", self.fields[i].chars().count())
                } else {
                    basis(&self.fields[i]).replace(['\n', '\r'], " ")
                };
                lines.push(fit_line(&format!("  {label}: {preview}"), width));
                continue;
            }
            lines.push(fit_line(&format!("> {label}"), width));
            if i >= 2 {
                lines.push(fit_line(&format!("< {} >", basis(&self.fields[i])), width));
                continue;
            }
            let mut shown = sanitize(&self.fields[i]);
            let at = sanitize(&self.fields[i][..self.cursors[i]]).len();
            shown.insert(at, '\u{258f}');
            let wrapped = wrap_cells(&shown, width);
            let cursor_line = wrap_cells(&shown[..at + '\u{258f}'.len_utf8()], width).len() - 1;
            let start = cursor_line.saturating_sub(available - 1);
            lines.extend(wrapped.into_iter().skip(start).take(available));
        }
        lines.join("\n")
    }
}
