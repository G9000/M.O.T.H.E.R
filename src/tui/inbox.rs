//! Owner-only review controller. Pending drafts never enter normal context here.
mod diff;
#[cfg(test)]
mod tests;

use super::{Viewport, panel};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mother::{error::Result, garden::store::GardenStore};
use ratatui::{Frame, layout::Rect, style::Style, text::Span, widgets::Paragraph};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InboxPage {
    List,
    Review,
    Edit,
    ConfirmSave,
    ConfirmDismiss,
    SaveReceipt,
    SavedRevision,
}

pub(super) struct Inbox {
    path: PathBuf,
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
    pub(super) message: String,
}
impl Inbox {
    fn empty(path: PathBuf) -> Self {
        Self {
            path,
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
            message: "Proposals stay outside shared recall until saved.".into(),
        }
    }
    pub(super) fn open_native(path: PathBuf) -> Result<Self> {
        let mut inbox = Self::empty(path);
        inbox.reload()?;
        Ok(inbox)
    }
    pub(super) fn uncertain(&self) -> bool {
        self.pending.is_some()
    }
    fn list(&self) -> Result<Value> {
        GardenStore::open_active(&self.path)?.v1_inbox_list()
    }
    fn get(&self, id: &str) -> Result<Value> {
        GardenStore::open_active(&self.path)?.v1_inbox_get(id)
    }
    fn review(&self, request: Value) -> Result<Value> {
        GardenStore::open_active(&self.path)?.v1_review_proposal(request)
    }
    fn reload(&mut self) -> Result<()> {
        let list = self.list()?;
        self.workspace = list["workspace"].clone();
        self.items = list["proposals"].as_array().cloned().unwrap_or_default();
        self.omitted = list["omitted"].as_u64().unwrap_or(0);
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
        Ok(())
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
        self.proposal["conflict"] == true
            || (!self.workspace.is_null()
                && self.proposal["generation"] != self.workspace["generation"])
    }
    fn commit(&mut self, action: &str) -> Result<()> {
        let request = self.pending.get_or_insert_with(|| {
            let mut request = json!({"workspaceId":self.workspace["id"],"generation":self.workspace["generation"],
                "operationId":uuid::Uuid::new_v4().to_string(),"proposalId":self.proposal["id"],
                "expectedRevision":self.proposal["revision"],"action":action});
            if action == "save" && !self.proposal["lifecycle"].is_object() {
                request["record"] = self.candidate.clone();
            }
            request
        }).clone();
        let outcome = self.review(request);
        match outcome {
            Ok(receipt) => {
                self.pending = None;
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
                if error.code() == "STORE_UNAVAILABLE" {
                    self.message="Result uncertain. Enter checks/retries the identical operation. Do not submit another review.".into();
                } else {
                    self.pending = None;
                    self.page = InboxPage::Review;
                    self.message = format!(
                        "Not saved: {error}. Refresh to inspect current state; stale proposals need a new capture."
                    );
                }
            }
        }
        Ok(())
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
                KeyCode::Enter => {
                    if let Some(id) = self.items.get(self.selected).and_then(|p| p["id"].as_str()) {
                        let proposal = self.get(id)?;
                        self.open_proposal(proposal);
                    }
                }
                code => {
                    self.selected =
                        self.view
                            .navigate(code, self.selected, self.items.len().saturating_sub(1))
                }
            },
            InboxPage::Review => match key.code {
                KeyCode::Esc => {
                    self.reload()?;
                    self.page = InboxPage::List;
                    self.message = "Proposals stay outside shared recall until saved.".into();
                }
                KeyCode::Char('r') => {
                    let id = self.proposal["id"].as_str().unwrap_or_default();
                    let current = self.get(id)?;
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
                    self.commit(action)?;
                }
                _ => {}
            },
            InboxPage::SaveReceipt => match key.code {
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
            let count = self.items.len();
            let position = (self.selected + 1).min(count);
            let mut title = format!("Memory Inbox · {position}/{count}");
            if self.omitted > 0 {
                title.push_str(&format!(" · {} more pending", self.omitted));
            }
            let keys = match (self.last_save.is_some(), area.width >= 72) {
                (true, true) => {
                    "↑↓ select   Enter review   v last save receipt   r refresh   Esc exit"
                }
                (false, true) => "↑↓ select   PgUp/PgDn jump   Enter review   r refresh   Esc exit",
                (true, false) => "Enter review  v receipt  r refresh  Esc exit",
                (false, false) => "↑↓ select  Enter review  r refresh  Esc exit",
            };
            let content = panel(frame, area, &title, keys, &self.message);
            let rows = self
                .items
                .iter()
                .map(|p| format!("{}  ·  {}", value(p, "title"), value(p, "actor")));
            self.view.list(
                frame,
                content,
                self.selected,
                rows,
                "Nothing waiting for review.",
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
                "s approve all  d dismiss  r refresh  Esc inbox  ↑↓ scroll",
                self.message.as_str(),
            ),
            InboxPage::Review => (
                "Review memory",
                "s save  e edit  d dismiss  r refresh  Esc inbox  ↑↓ scroll  Home/End",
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
            InboxPage::SaveReceipt => (
                "Save receipt",
                "Enter saved revision   Esc inbox   ↑↓ scroll",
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
        let body = match self.page {
            InboxPage::List => unreachable!(),
            InboxPage::Review | InboxPage::ConfirmSave | InboxPage::ConfirmDismiss
                if self.proposal["lifecycle"].is_object() =>
            {
                archive_review(&self.proposal, self.page, self.stale())
            }
            InboxPage::Review => {
                let mut lines = vec![
                    format!("From: {}", value(&self.proposal, "actor")),
                    format!("Source: {}", value(&self.proposal, "source")),
                    format!("Attribution: {}", value(&self.proposal, "basis")),
                    format!("State: {}", value(&self.proposal, "status")),
                ];
                if self.stale() {
                    lines.push("CONFLICT: target/workspace changed. Save is blocked; request a fresh proposal.".into());
                }
                if self.proposal["duplicateRecordId"].is_string() {
                    lines.push(format!(
                        "Possible duplicate: {}. Inspect the existing record before saving.",
                        value(&self.proposal, "duplicateRecordId")
                    ));
                }
                if let Some(similar) = self.proposal["similarRecordIds"].as_array() {
                    for id in similar {
                        lines.push(format!(
                            "Related title/content: {}. Compare before saving.",
                            id.as_str().unwrap_or("")
                        ));
                    }
                }
                lines.push(String::new());
                diff::append_changes(&mut lines, &self.proposal["before"], &self.candidate);
                lines.push("Before (at capture)".into());
                append_record(&mut lines, &self.proposal["before"]);
                if self.proposal["currentRecord"] != self.proposal["before"] {
                    lines.push("Current record (changed since capture)".into());
                    append_record(&mut lines, &self.proposal["currentRecord"]);
                }
                lines.push(String::new());
                lines.push(
                    if self.candidate != self.proposal["record"] {
                        "After · Edited candidate"
                    } else {
                        "After · Proposed candidate"
                    }
                    .into(),
                );
                append_record(&mut lines, &self.candidate);
                if self.candidate != self.proposal["record"] {
                    lines.push(String::new());
                    lines.push("Original proposal before your edits".into());
                    append_record(&mut lines, &self.proposal["record"]);
                }
                lines.join("\n")
            }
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
                } else if self.page == InboxPage::SavedRevision {
                    append_record(&mut lines, record);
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
                lines.join("\n")
            }
            InboxPage::ConfirmSave | InboxPage::ConfirmDismiss => {
                let verb = if self.page == InboxPage::ConfirmSave {
                    "Save this candidate to shared context?"
                } else {
                    "Dismiss this proposal?"
                };
                format!(
                    "{verb}\n\n{}\n\n{}\n\nEnter confirms this one item. Esc returns to review.",
                    value(&self.candidate, "title"),
                    if self.page == InboxPage::ConfirmSave {
                        "Other connected harnesses can retrieve the approved record."
                    } else {
                        "The proposal stays in audit history. It will not become active context."
                    }
                )
            }
        };
        self.view.text(frame, content, &body);
    }
}
fn archive_review(p: &Value, page: InboxPage, stale: bool) -> String {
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
        if let Some(primary) = item.get("consolidatedInto") {
            lines.push(format!(
                "Primary · {} · {} · revision {}",
                value(row, "primaryTitle"),
                value(primary, "id"),
                primary["expectedRevision"]
            ));
        }
    }
    lines.join("\n")
}

fn value<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
pub(crate) fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}
pub(crate) fn append_record(lines: &mut Vec<String>, record: &Value) {
    if record.is_null() {
        lines.push("New record; nothing is being replaced.".into());
        return;
    }
    for (key, label) in [
        ("id", "Record"),
        ("actor", "Written by"),
        ("createdAt", "Created"),
        ("updatedAt", "Updated"),
    ] {
        if let Some(text) = record[key].as_str() {
            lines.push(format!("{label}: {text}"));
        }
    }
    lines.push(format!(
        "{} · {} · {}",
        value(record, "kind"),
        value(record, "status"),
        value(record, "basis")
    ));
    if let Some(revision) = record["revision"].as_u64() {
        lines.push(format!("Revision {revision}"));
    }
    lines.push(value(record, "title").into());
    diff::append_content(lines, value(record, "content"));
    for key in ["tags", "tagAliases"] {
        if let Some(v) = record.get(key) {
            lines.push(format!("{key}: {v}"));
        }
    }
    if let Some(sources) = record["sources"].as_array() {
        for source in sources {
            lines.push(format!(
                "Source link: {} — {}",
                value(source, "label"),
                value(source, "uri")
            ));
        }
    }
    if let Some(references) = record["references"].as_array() {
        for reference in references {
            lines.push(format!(
                "Related record: {}",
                reference.as_str().unwrap_or("")
            ));
        }
    }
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
        let labels = ["Title", "Content", "Status", "Basis"];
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
                    self.fields[i].replace(['\n', '\r'], " ")
                };
                lines.push(fit_line(&format!("  {label}: {preview}"), width));
                continue;
            }
            lines.push(fit_line(&format!("> {label}"), width));
            if i >= 2 {
                lines.push(fit_line(&format!("< {} >", self.fields[i]), width));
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

pub(super) fn fit_line(text: &str, width: usize) -> String {
    let plain = sanitize(text).replace('\n', " ");
    if Span::raw(&plain).width() <= width {
        return plain;
    }
    let mut out = String::new();
    let mut used = 0;
    for grapheme in Span::raw(&plain).styled_graphemes(Style::default()) {
        let size = Span::raw(grapheme.symbol).width();
        if used + size >= width {
            break;
        }
        out.push_str(grapheme.symbol);
        used += size;
    }
    out.push('\u{2026}');
    out
}
pub(crate) fn wrap_cells(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for source in text.split('\n') {
        if !source.is_empty() && source.is_ascii() {
            for start in (0..source.len()).step_by(width.max(1)) {
                lines.push(
                    source[start..start.saturating_add(width.max(1)).min(source.len())].to_owned(),
                );
            }
            continue;
        }
        let mut line = String::new();
        let mut used = 0;
        for grapheme in Span::raw(source).styled_graphemes(Style::default()) {
            let size = Span::raw(grapheme.symbol).width();
            if used + size > width && used > 0 {
                lines.push(line);
                line = String::new();
                used = 0;
            }
            line.push_str(grapheme.symbol);
            used += size;
        }
        lines.push(line);
    }
    lines
}
