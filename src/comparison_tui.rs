//! Owner comparison of two authorized record snapshots. Only explicit confirmation
//! invokes the reviewed-proposal callback, including when reconciling a lost reply.
use crate::tui::{TerminalGuard, append_record, sanitize, wrap_cells};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use mother::error::Result;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    widgets::{Block, Paragraph, Wrap},
};
use serde_json::Value;

const SIDES: [&str; 2] = ["Left", "Right"];

fn scroll_key(position: &mut usize, key: KeyCode) -> bool {
    *position = match key {
        KeyCode::Up => position.saturating_sub(1),
        KeyCode::Down => position.saturating_add(1),
        KeyCode::PageUp => position.saturating_sub(10),
        KeyCode::PageDown => position.saturating_add(10),
        KeyCode::Home => 0,
        KeyCode::End => usize::MAX,
        _ => return false,
    };
    true
}

#[derive(PartialEq, Eq)]
enum Page {
    Compare,
    Edit,
    Confirm,
    Uncertain,
    Finished,
}

struct Comparison<'a> {
    accounts: [&'a Value; 2],
    reviewer: &'a str,
    selected: usize,
    scroll: [usize; 2],
    history_line: [usize; 2],
    page: Page,
    wording: String,
    cursor: usize,
    confirmation_scroll: usize,
    message: String,
}

impl<'a> Comparison<'a> {
    fn new(report: &'a Value) -> Self {
        Self {
            accounts: [&report["left"], &report["right"]],
            reviewer: report["reviewer"].as_str().unwrap_or_default(),
            selected: 0,
            scroll: [0; 2],
            history_line: [0; 2],
            page: Page::Compare,
            wording: String::new(),
            cursor: 0,
            confirmation_scroll: 0,
            message: String::new(),
        }
    }

    fn record(&self) -> &Value {
        &self.accounts[self.selected]["record"]
    }

    fn insert(&mut self, text: &str) {
        if self.page != Page::Edit {
            return;
        }
        let text = sanitize(&text.replace("\r\n", "\n"));
        if self.wording.encode_utf16().count() + text.encode_utf16().count() > 12_000 {
            self.message =
                "Correction wording exceeds 12,000 UTF-16 units. Shorten the text.".into();
            return;
        }
        self.wording.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.message.clear();
    }

    fn input(
        &mut self,
        key: KeyEvent,
        propose: &mut impl FnMut(&str, &str) -> Result<Value>,
    ) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') && self.page != Page::Uncertain {
            return true;
        }
        let scroll = match self.page {
            Page::Compare => Some(&mut self.scroll[self.selected]),
            Page::Confirm | Page::Uncertain => Some(&mut self.confirmation_scroll),
            _ => None,
        };
        if scroll.is_some_and(|position| scroll_key(position, key.code)) {
            return false;
        }
        match self.page {
            Page::Compare => match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'Q') => return true,
                KeyCode::Tab | KeyCode::BackTab => {
                    self.selected = 1 - self.selected;
                    self.message.clear();
                }
                KeyCode::Left | KeyCode::Char('1') => {
                    self.selected = 0;
                    self.message.clear();
                }
                KeyCode::Right | KeyCode::Char('2') => {
                    self.selected = 1;
                    self.message.clear();
                }
                KeyCode::Char('h' | 'H') => {
                    self.scroll[self.selected] = self.history_line[self.selected]
                }
                KeyCode::Char('k' | 'K') => {
                    self.page = Page::Finished;
                    self.message = "Kept both accounts as recorded.".into();
                }
                KeyCode::Char('c' | 'C') if !ctrl => {
                    if self.accounts[self.selected]["proposalSupported"] == true {
                        self.page = Page::Edit;
                        self.wording.clear();
                        self.cursor = 0;
                        self.message.clear();
                    } else {
                        self.message =
                            "This account or grant does not support a reviewed correction.".into();
                    }
                }
                _ => {}
            },
            Page::Edit => match key.code {
                KeyCode::Esc => {
                    self.page = Page::Compare;
                    self.message.clear();
                }
                KeyCode::Char('s') if ctrl => {
                    if self.wording.trim().is_empty() {
                        self.message = "Enter the corrected wording first.".into();
                    } else {
                        self.page = Page::Confirm;
                        self.confirmation_scroll = 0;
                        self.message.clear();
                    }
                }
                KeyCode::Char('u') if ctrl => {
                    self.wording.clear();
                    self.cursor = 0;
                }
                KeyCode::Home => self.cursor = 0,
                KeyCode::End => self.cursor = self.wording.len(),
                KeyCode::Left | KeyCode::Backspace => {
                    if let Some((i, _)) = self.wording[..self.cursor].char_indices().next_back() {
                        if key.code == KeyCode::Backspace {
                            self.wording.drain(i..self.cursor);
                        }
                        self.cursor = i;
                    }
                }
                KeyCode::Right | KeyCode::Delete => {
                    if let Some(c) = self.wording[self.cursor..].chars().next() {
                        if key.code == KeyCode::Delete {
                            self.wording.remove(self.cursor);
                        } else {
                            self.cursor += c.len_utf8();
                        }
                    }
                }
                KeyCode::Enter => self.insert("\n"),
                KeyCode::Char(c) if !ctrl => self.insert(&c.to_string()),
                _ => {}
            },
            Page::Confirm | Page::Uncertain => match key.code {
                KeyCode::Esc if self.page == Page::Confirm => self.page = Page::Edit,
                KeyCode::Char('q' | 'Q') if self.page == Page::Uncertain => return true,
                KeyCode::Enter => {
                    match propose(
                        self.record()["id"].as_str().unwrap_or_default(),
                        &self.wording,
                    ) {
                        Ok(receipt) => {
                            self.page = Page::Finished;
                            let state = match receipt["status"].as_str() {
                                Some("awaiting_review") => "Awaiting owner review",
                                Some("saved") => "Previously saved by owner review",
                                Some("dismissed") => "Previously dismissed by owner review",
                                Some(other) => other,
                                None => "Original receipt",
                            };
                            self.message = format!(
                                "{state}\nProposal {}\nOperation {}",
                                receipt["proposalId"].as_str().unwrap_or_default(),
                                receipt["operationId"].as_str().unwrap_or_default()
                            );
                        }
                        Err(error)
                            if self.page == Page::Uncertain
                                || matches!(
                                    error.code(),
                                    "COMPARISON_UNCONFIRMED" | "STORE_UNAVAILABLE"
                                ) =>
                        {
                            self.page = Page::Uncertain;
                            self.confirmation_scroll = 0;
                            self.message = format!(
                                "{error}\nReconnect and press Enter to check the original operation."
                            );
                        }
                        Err(error) => {
                            self.page = Page::Edit;
                            self.message = error.to_string();
                        }
                    }
                }
                _ => {}
            },
            Page::Finished => {
                return matches!(
                    key.code,
                    KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q' | 'Q')
                );
            }
        }
        false
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let help = match self.page {
            Page::Compare => {
                "Tab or 1/2 select account | Up/Down or PgUp/PgDn scroll | H history | C correct | K keep both | Q close"
            }
            Page::Edit => "Type or paste corrected wording | Ctrl+S review | Esc cancel",
            Page::Confirm => "Up/Down scroll | Enter submit for owner review | Esc edit",
            Page::Uncertain => "Enter reconcile the same operation | Q close",
            Page::Finished => "Enter close",
        };
        let width = usize::from(area.width.max(1));
        let mut footer =
            if self.message.is_empty() || matches!(self.page, Page::Finished | Page::Uncertain) {
                String::new()
            } else {
                format!("{}\n", sanitize(&self.message))
            };
        footer.push_str(help);
        let footer_lines = wrap_cells(&footer, width);
        let footer_height = footer_lines
            .len()
            .min(usize::from(area.height.saturating_sub(2)))
            .min(6) as u16;
        let [body, footer_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(footer_height)]).areas(area);
        frame.render_widget(Paragraph::new(footer_lines.join("\n")), footer_area);
        match self.page {
            Page::Compare => {
                let constraints = [Constraint::Percentage(50); 2];
                let panes: [Rect; 2] = if body.width >= 90 {
                    Layout::horizontal(constraints).areas(body)
                } else {
                    Layout::vertical(constraints).areas(body)
                };
                for (side, pane) in panes.into_iter().enumerate() {
                    self.pane(frame, pane, side);
                }
            }
            Page::Edit | Page::Confirm | Page::Uncertain => {
                let record = self.record();
                let heading = format!(
                    " {} account: {} (revision {}) ",
                    SIDES[self.selected],
                    sanitize(record["title"].as_str().unwrap_or_default()).replace('\n', " "),
                    record["revision"]
                );
                let panel = Block::bordered().title(heading);
                let inner = panel.inner(body);
                frame.render_widget(panel, body);
                let w = usize::from(inner.width.max(1));
                let height = usize::from(inner.height);
                let preface = match self.page {
                    Page::Edit => "Enter a correction to add after owner approval.".to_string(),
                    Page::Confirm => format!(
                        "Submit this wording for owner review?\nTarget {} at revision {}\nProposed by {}",
                        record["id"].as_str().unwrap_or_default(),
                        record["revision"],
                        sanitize(self.reviewer)
                    ),
                    _ => "Original submission awaiting confirmation".to_string(),
                };
                let mut text = if self.page == Page::Uncertain {
                    format!("{preface}\n{}\n\n{}", sanitize(&self.message), self.wording)
                } else {
                    format!("{preface}\n\n{}", self.wording)
                };
                let mut first = 0;
                if self.page == Page::Edit {
                    let position = preface.len() + 2 + self.cursor;
                    text.insert(position, '\u{258f}');
                    let through_cursor = &text[..position + '\u{258f}'.len_utf8()];
                    first = wrap_cells(through_cursor, w).len().saturating_sub(height);
                }
                let rows = wrap_cells(&text, w);
                if self.page != Page::Edit {
                    self.confirmation_scroll = self
                        .confirmation_scroll
                        .min(rows.len().saturating_sub(height));
                    first = self.confirmation_scroll;
                }
                frame.render_widget(
                    Paragraph::new(
                        rows.into_iter()
                            .skip(first)
                            .take(height)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    inner,
                );
            }
            Page::Finished => {
                frame.render_widget(
                    Paragraph::new(sanitize(&self.message))
                        .wrap(Wrap { trim: false })
                        .block(Block::bordered().title(" Comparison result ")),
                    body,
                );
            }
        }
    }

    fn pane(&mut self, frame: &mut Frame, area: Rect, side: usize) {
        let account = self.accounts[side];
        let record = &account["record"];
        let title = format!(
            " {}{}: {} ",
            if side == self.selected { "> " } else { "" },
            SIDES[side],
            sanitize(record["title"].as_str().unwrap_or_default()).replace('\n', " ")
        );
        let panel = Block::bordered()
            .title(title)
            .border_style(if self.selected == side {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default()
            });
        let inner = panel.inner(area);
        frame.render_widget(panel, area);
        let w = usize::from(inner.width.max(1));
        let h = usize::from(inner.height);
        let mut original = Vec::new();
        append_record(&mut original, record);
        let mut lines = wrap_cells(&sanitize(&original.join("\n")), w);
        lines.push(String::new());
        self.history_line[side] = lines.len();
        let history = history_text(account);
        lines.extend(wrap_cells(&sanitize(&history), w));
        self.scroll[side] = self.scroll[side].min(lines.len().saturating_sub(h));
        let text = lines
            .into_iter()
            .skip(self.scroll[side])
            .take(h)
            .collect::<Vec<_>>()
            .join("\n");
        frame.render_widget(Paragraph::new(text), inner);
    }
}

fn history_text(account: &Value) -> String {
    let mut lines = vec!["Revision history".to_string()];
    match account["historyStatus"].as_str() {
        Some("available") => {}
        Some("restricted") => return "Revision history\nRevision history is unavailable with this grant.".into(),
        Some("unavailable") => return "Revision history\nThe history exceeds the listing limit. Request an exact revision by number.".into(),
        _ => return "Revision history\nRevision history was not returned.".into(),
    }
    let history = &account["history"];
    for entry in history["revisions"].as_array().into_iter().flatten() {
        lines.push(format!(
            "Revision {} | Writer: {} | {}",
            entry["revision"],
            entry["actor"].as_str().unwrap_or_default(),
            entry["committedAt"].as_str().unwrap_or_default()
        ));
        if let Some(changed) = entry["changed"].as_array() {
            let names = changed.iter().filter_map(Value::as_str).collect::<Vec<_>>();
            if !names.is_empty() {
                lines.push(format!("Changed: {}", names.join(", ")));
            }
        }
        if let Some(text) = entry["excerpt"].as_str() {
            let end = if entry["truncated"] == true {
                "\u{2026}"
            } else {
                ""
            };
            lines.push(format!("{text}{end}"));
        }
    }
    if let Some(count) = history["omittedRevisions"].as_u64().filter(|n| *n > 0) {
        lines.push(format!("{count} older retained revisions omitted."));
    }
    if let Some(missing) = history["missingRevisions"]
        .as_array()
        .filter(|v| !v.is_empty())
    {
        lines.push(format!(
            "No retained receipt for revisions {}.",
            missing
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    lines.join("\n")
}

pub(crate) fn run(
    report: &Value,
    mut propose: impl FnMut(&str, &str) -> Result<Value>,
) -> Result<()> {
    let mut comparison = Comparison::new(report);
    let mut terminal = ratatui::try_init()?;
    let _guard = TerminalGuard;
    crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste)?;
    loop {
        terminal.draw(|frame| comparison.render(frame))?;
        match event::read()? {
            Event::Paste(text) => comparison.insert(&text),
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if comparison.input(key, &mut propose) {
                    break;
                }
            }
            Event::Key(key)
                if key.kind == KeyEventKind::Repeat
                    && matches!(
                        key.code,
                        KeyCode::Up
                            | KeyCode::Down
                            | KeyCode::Left
                            | KeyCode::Right
                            | KeyCode::PageUp
                            | KeyCode::PageDown
                            | KeyCode::Backspace
                            | KeyCode::Delete
                    ) =>
            {
                comparison.input(key, &mut propose);
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mother::error::Error;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;
    use std::cell::RefCell;

    fn fixture() -> Value {
        let account = |id: &str, title: &str, body: &str| {
            json!({
                "record":{"id":id,"title":title,"content":body,"kind":"memory","status":"active","basis":"source","revision":2,
                    "actor":"@owner-review","createdAt":"2026-03-01","updatedAt":"2026-03-08",
                    "sources":[{"label":"Field notes","uri":"https://example.test/notes"}],"references":[]},
                "historyStatus":"available","proposalSupported":true,
                "history":{"revisions":[{"revision":2,"actor":"@owner-review","committedAt":"2026-03-08","changed":["content"],"excerpt":"Last revision","truncated":false},{"revision":1,"actor":"archivist","committedAt":"2026-03-01","changed":null,"excerpt":"Earlier account","truncated":false}],
                    "omittedRevisions":0,"missingRevisions":[]}
            })
        };
        let selected = json!({"format":"mother.selected-conversation.v1","capturedAt":"2026-03-01","eventDate":"2026-02-25",
            "originals":[{"speaker":"user","author":"Alex","spokenAt":"2026-02-26","text":"These were my exact words."}],
            "corrections":[{"author":"reviewer","text":"A later clarification."}]});
        json!({"left":account("first","Morning notes",&selected.to_string()),"right":account("second","Evening notes","We arrived after dark.")})
    }

    fn rendered(view: &mut Comparison, w: u16, h: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|frame| view.render(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .chunks(usize::from(w))
            .map(|line| line.iter().map(|cell| cell.symbol()).collect())
            .collect()
    }
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    fn forbidden(_: &str, _: &str) -> Result<Value> {
        panic!("a read or unconfirmed edit attempted to submit")
    }

    #[test]
    fn both_panes_show_each_accounts_original_attribution_and_history_and_stack_when_narrow() {
        let report = fixture();
        let mut view = Comparison::new(&report);
        let rows = rendered(&mut view, 132, 46);
        assert!(rows[0].contains("Morning notes") && rows[0].contains("Evening notes"));
        let text = rows.join("\n");
        for expected in [
            "Written by: @owner-review",
            "Alex (user) at 2026-02-26",
            "These were my exact words.",
            "Correction by reviewer",
            "A later clarification.",
            "We arrived after dark.",
            "https://example.test/notes",
            "Revision 1 | Writer: archivist",
            "Earlier account",
        ] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
        let narrow = rendered(&mut view, 65, 62);
        let left = narrow
            .iter()
            .position(|r| r.contains("Morning notes"))
            .unwrap();
        let right = narrow
            .iter()
            .position(|r| r.contains("Evening notes"))
            .unwrap();
        assert!(right > left + 10);
    }

    #[test]
    fn scrolls_accounts_independently_and_keep_and_cancel_are_read_only() {
        let mut report = fixture();
        report["left"]["record"]["content"] = json!("long passage\n".repeat(35));
        report["right"]["historyStatus"] = json!("restricted");
        report["right"]["proposalSupported"] = json!(false);
        let mut view = Comparison::new(&report);
        rendered(&mut view, 120, 18);
        view.input(key(KeyCode::Char('h')), &mut forbidden);
        let text = rendered(&mut view, 120, 18).join("\n");
        assert!(text.contains("Earlier account"));
        assert_eq!(view.scroll[1], 0);
        view.input(key(KeyCode::Char('2')), &mut forbidden);
        view.input(key(KeyCode::Char('h')), &mut forbidden);
        assert!(
            rendered(&mut view, 120, 18)
                .join("\n")
                .contains("unavailable with this grant")
        );
        view.input(key(KeyCode::Char('c')), &mut forbidden);
        assert!(view.page == Page::Compare);
        view.input(key(KeyCode::Char('1')), &mut forbidden);
        view.input(key(KeyCode::Char('c')), &mut forbidden);
        view.insert("Draft");
        view.input(key(KeyCode::Esc), &mut forbidden);
        assert!(view.page == Page::Compare);
        view.input(key(KeyCode::Char('k')), &mut forbidden);
        assert!(view.page == Page::Finished && view.message.contains("Kept both"));
    }

    #[test]
    fn oversized_history_is_distinct_from_restricted_history() {
        let mut account = fixture()["left"].clone();
        account["historyStatus"] = json!("unavailable");
        let summary = history_text(&account);
        assert!(summary.contains("listing limit"));
        assert!(!summary.contains("archivist"));
    }

    #[test]
    fn a_lost_reply_freezes_target_and_exact_wording_for_receipt_first_recovery() {
        let report = fixture();
        let mut view = Comparison::new(&report);
        view.input(key(KeyCode::Char('2')), &mut forbidden);
        view.input(key(KeyCode::Char('c')), &mut forbidden);
        view.insert("Area was lit.\nEnter does not approve this paste.");
        let draft = view.wording.clone();
        view.input(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut forbidden,
        );
        assert!(view.page == Page::Confirm);
        view.insert("different draft");
        let calls = RefCell::new(Vec::new());
        let mut submit = |id: &str, body: &str| {
            calls.borrow_mut().push((id.to_string(), body.to_string()));
            if calls.borrow().len() == 1 {
                Err(Error::domain(
                    "COMPARISON_UNCONFIRMED",
                    "lost response for synthetic-operation",
                ))
            } else {
                Ok(
                    json!({"status":"saved","proposalId":"synthetic-p","operationId":"synthetic-operation"}),
                )
            }
        };
        view.input(key(KeyCode::Enter), &mut submit);
        assert!(view.page == Page::Uncertain);
        assert!(
            rendered(&mut view, 96, 18)
                .join("\n")
                .contains("synthetic-operation")
        );
        view.input(key(KeyCode::Esc), &mut forbidden);
        view.input(key(KeyCode::Char('1')), &mut forbidden);
        view.insert("different draft");
        view.input(key(KeyCode::Enter), &mut submit);
        assert_eq!(
            *calls.borrow(),
            vec![("second".into(), draft.clone()), ("second".into(), draft)]
        );
        assert!(
            view.page == Page::Finished
                && view.message.contains("Previously saved")
                && view.message.contains("synthetic-p")
        );
    }
}
