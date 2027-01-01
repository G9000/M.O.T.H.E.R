//! Native owner review interfaces for canonical and graph proposals.
mod garden_inbox;
mod inbox;
mod source;
mod text;
pub(crate) use inbox::append_record;
pub(crate) use source::{OpenInbox, Source};
pub(crate) use text::{sanitize, wrap_cells, wrap_words};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use mother::error::{Error, Result};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, Paragraph},
};
use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    time::{Duration, Instant},
};
use text::{Passage, Tone, fit_line};

/// How often a waiting list asks the running Garden for new proposals.
const REFRESH: Duration = Duration::from_secs(4);

/// The Garden's quiet frame: the terminal's own ink, thin rounded rules and no accent color,
/// so it reads equally well on light and dark terminals.
pub(crate) fn frame_block(active: bool) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if active {
            Style::default()
        } else {
            Style::default().fg(Color::DarkGray)
        })
}

/// The native inboxes only change in response to input or a terminal resize.
/// Never turn a held Enter into a second confirmation or an uncertain retry.
fn next_event() -> Result<Event> {
    loop {
        if let Some(event) = event_within(Duration::MAX)? {
            return Ok(event);
        }
    }
}

fn event_within(limit: Duration) -> Result<Option<Event>> {
    let start = Instant::now();
    loop {
        if limit != Duration::MAX && !event::poll(limit.saturating_sub(start.elapsed()))? {
            return Ok(None);
        }
        let event = event::read()?;
        match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => continue,
            Event::Key(key)
                if key.kind == KeyEventKind::Repeat
                    && (key.code == KeyCode::Enter
                        || key.modifiers.contains(KeyModifiers::CONTROL)) =>
            {
                continue;
            }
            _ => return Ok(Some(event)),
        }
    }
}

/// Keep shortcuts and owner feedback outside the scrollable proposal text.
fn panel(frame: &mut Frame, area: Rect, title: &str, keys: &str, status: &str) -> Rect {
    let block = frame_block(false)
        .title(Line::from(format!(" {title} ")).reset().bold())
        .title_bottom(Line::from(format!(" {keys} ")).reset());
    let mut content = block.inner(area);
    frame.render_widget(block, area);
    if !status.is_empty() && content.height > 1 {
        let notice = fit_line(status, usize::from(content.width));
        frame.render_widget(
            Line::from(notice).yellow(),
            Rect {
                height: 1,
                ..content
            },
        );
        content.y += 1;
        content.height -= 1;
    }
    content
}

#[derive(Default)]
struct Viewport {
    top: usize,
    height: usize,
}

impl Viewport {
    fn navigate(&self, code: KeyCode, position: usize, last: usize) -> usize {
        let page = self.height.max(1);
        match code {
            KeyCode::Up => position.saturating_sub(1),
            KeyCode::Down => position.saturating_add(1).min(last),
            KeyCode::PageUp => position.saturating_sub(page),
            KeyCode::PageDown => position.saturating_add(page).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => position,
        }
    }

    fn scroll(&mut self, code: KeyCode) {
        self.top = self.navigate(code, self.top, usize::MAX);
    }

    fn list(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        selected: usize,
        rows: impl ExactSizeIterator<Item = String>,
        empty: &str,
    ) {
        self.height = usize::from(area.height);
        if rows.len() == 0 {
            frame.render_widget(Paragraph::new(empty), area);
            return;
        }
        let start = selected
            .saturating_sub(self.height / 2)
            .min(rows.len().saturating_sub(self.height));
        let lines: Vec<_> = rows
            .enumerate()
            .skip(start)
            .take(self.height)
            .map(|(i, row)| {
                let mark = if i == selected { "> " } else { "  " };
                let text = fit_line(&format!("{mark}{row}"), usize::from(area.width));
                if i == selected {
                    Line::from(text).reversed().bold()
                } else {
                    Line::raw(text)
                }
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    /// Show text for reading: wrapped between words, with quiet emphasis.
    fn passage(&mut self, frame: &mut Frame, area: Rect, body: &Passage) {
        let width = usize::from(area.width).max(1);
        let rows: Vec<(Tone, String)> = body
            .iter()
            .flat_map(|(tone, text)| {
                wrap_words(&sanitize(text), width)
                    .into_iter()
                    .map(|row| (*tone, row))
            })
            .collect();
        self.height = usize::from(area.height);
        self.top = self.top.min(rows.len().saturating_sub(self.height));
        let lines: Vec<_> = rows
            .into_iter()
            .skip(self.top)
            .take(self.height)
            .map(|(tone, row)| tone.line(row))
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn text(&mut self, frame: &mut Frame, area: Rect, body: &str) {
        let rows = wrap_cells(&sanitize(body), usize::from(area.width).max(1));
        self.height = usize::from(area.height);
        self.top = self.top.min(rows.len().saturating_sub(self.height));
        let end = (self.top + self.height).min(rows.len());
        frame.render_widget(Paragraph::new(rows[self.top..end].join("\n")), area);
    }
}

pub(crate) struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = crossterm::execute!(std::io::stdout(), event::DisableBracketedPaste);
        ratatui::restore();
    }
}

/// Open the explicit graph owner inbox without loading the v1 connection dashboard.
pub fn run_garden(path: PathBuf) -> Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(Error::domain(
            "TERMINAL_REQUIRED",
            "The garden inbox needs an interactive terminal.",
        ));
    }
    let mut inbox = garden_inbox::Inbox::open(path)?;
    let mut terminal = ratatui::try_init()?;
    let _guard = TerminalGuard;
    crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste)?;
    loop {
        terminal.draw(|frame| inbox.render(frame, frame.area()))?;
        match next_event()? {
            Event::Paste(text) => inbox.paste(&text),
            Event::Key(key) => {
                if key.code == KeyCode::Char('c')
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                    && !inbox.uncertain()
                {
                    break;
                }
                match inbox.input(key) {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(error) => inbox.report(error),
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Open the default inbox, or list it as JSON when input or output is piped.
pub(crate) fn open_inbox(args: OpenInbox) -> Result<()> {
    let hold = args.hold;
    let result = Source::find(args).and_then(run_native_inbox);
    if hold && let Err(error) = &result {
        println!("{error}\n\nPress Enter to close this window.");
        std::io::stdout().flush()?;
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    result
}

/// Review proposals interactively on a terminal, or print the list as JSON.
pub(crate) fn run_native_inbox(source: Source) -> Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        println!("{}", serde_json::to_string_pretty(&source.list()?)?);
        return Ok(());
    }
    let mut inbox = inbox::Inbox::open_native(source)?;
    let mut terminal = ratatui::try_init()?;
    let _guard = TerminalGuard;
    crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste)?;
    loop {
        terminal.draw(|frame| inbox.render(frame, frame.area()))?;
        let wait = if inbox.waiting() {
            REFRESH
        } else {
            Duration::MAX
        };
        match event_within(wait)? {
            None => inbox.catch_up(),
            Some(Event::Paste(text)) => inbox.paste(&text),
            Some(Event::Key(key)) => {
                if key.code == KeyCode::Char('c')
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                    && !inbox.uncertain()
                {
                    break;
                }
                match inbox.input(key) {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(error) => inbox.message = error.into_message(),
                }
            }
            _ => {}
        }
    }
    Ok(())
}
