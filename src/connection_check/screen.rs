//! Terminal view of the same read-only reports printed by `garden connections --json`.
use super::{Selection, start_checks};
use crate::tui::TerminalGuard;
use chrono::{DateTime, Local};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use mother::error::{Error, Result};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(15);

fn observed(activity: &Value) -> (&'static str, Color) {
    match activity["lastRead"]["outcome"].as_str() {
        Some("record") => ("Record", Color::Green),
        Some("too_large") => ("Too large", Color::Yellow),
        Some("failed") => ("Failed", Color::Red),
        Some("empty") => ("Empty", Color::Yellow),
        _ if activity.is_null() || activity["available"] == false => ("Unknown", Color::DarkGray),
        _ if activity["lastHostRequestAt"].is_string() => ("Request only", Color::Cyan),
        _ => ("No request", Color::DarkGray),
    }
}

fn local_time(value: &Value) -> String {
    value
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|time| {
            time.with_timezone(&Local)
                .format("%d %b %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}

// Validated client IDs are ASCII. Keep both ends of long agent identifiers.
fn label(row: &Value, width: usize) -> String {
    let id = row["client"].as_str().unwrap_or("—");
    if !id.is_ascii() || id.len() <= width {
        return id.to_owned();
    }
    let tail = (width / 3).min(6);
    format!("{}…{}", &id[..width - tail - 1], &id[id.len() - tail..])
}

fn agent_line(row: &Value, index: usize, width: u16, selected: bool) -> Line<'static> {
    let wide = width >= 74;
    let name_width = usize::from(width.saturating_sub(if wide { 55 } else { 29 })).clamp(8, 42);
    let prefix = if selected { "›" } else { " " };
    if index == 0 {
        let extra = if wide { " Last request      Probe" } else { "" };
        return Line::from(format!(
            "      {:<name_width$}  Local   Host read    {extra}",
            "Agent"
        ))
        .cyan()
        .bold();
    }
    let name = label(row, name_width);
    let mut fields = vec![Span::raw(format!(
        "{prefix}{index:>3}  {name:<name_width$}  "
    ))];
    let (probe, status) = match row["probe"].as_str() {
        Some("record") => ("Record", Color::Green),
        Some("empty") => ("Empty", Color::Green),
        _ if row.is_null() => ("…", Color::DarkGray),
        _ => ("Error", Color::Red),
    };
    let (host, tone) = observed(&row["hostActivity"]);
    fields.push(Span::styled(format!("{probe:<8}"), Style::new().fg(status)));
    fields.push(Span::styled(format!("{host:<13}"), Style::new().fg(tone)));
    if wide {
        fields.push(Span::raw(format!(
            " {:<16}",
            local_time(&row["hostActivity"]["lastHostRequestAt"])
        )));
        if let Some(ms) = row["elapsedMs"].as_u64() {
            fields.push(Span::raw(format!("{ms:>5} ms")));
        }
    }
    let line = Line::from(fields);
    if selected {
        line.bg(Color::Indexed(236)).bold()
    } else {
        line
    }
}

fn inspect(frame: &mut Frame, area: Rect, row: &Value) {
    let heading = if row.is_null() {
        " Checking… ".to_owned()
    } else {
        let slot = row["slot"].as_u64().unwrap_or_default();
        format!(
            " #{slot}  {} ",
            label(row, usize::from(area.width.saturating_sub(12)).max(8))
        )
    };
    let mut details = Vec::new();
    if let Some(error) = row["error"].as_str() {
        let stage = row["stage"].as_str().unwrap_or("unknown").replace('_', " ");
        details.push(Line::from(format!("{error} · {stage}")).red().bold());
    }
    details.push(Line::from(
        row["nextStep"]
            .as_str()
            .unwrap_or("Waiting for the local owner…"),
    ));
    if !row.is_null() {
        let activity = &row["hostActivity"];
        details.push(
            Line::from(format!(
                "Last host record {}   Checked {}",
                local_time(&activity["lastRecordReadAt"]),
                local_time(&row["checkedAt"])
            ))
            .cyan(),
        );
        if let Some(index) = row["indexing"]["state"].as_str() {
            let bounded = if row["boundedReads"] == true {
                "   Owner supports bounded reads"
            } else {
                ""
            };
            details.push(Line::from(format!(
                "Index {}{bounded}",
                index.replace('_', " ")
            )));
        }
        if row["client"] == "chatgpt" && row["stage"] == "complete" {
            details.push(
                Line::from(
                    "Missing tools? In ChatGPT, open the plugin settings and refresh tools.",
                )
                .yellow(),
            );
        }
    }
    frame.render_widget(
        Paragraph::new(details).wrap(Wrap { trim: true }).block(
            Block::bordered()
                .title(heading.bold())
                .border_style(Style::new().cyan()),
        ),
        area,
    );
}

fn render(frame: &mut Frame, rows: &[Value], selected: usize, auto: bool, pending: usize) {
    let area = frame.area();
    if area.width < 42 || area.height < 12 {
        frame.render_widget(Paragraph::new("Enlarge to 42 × 12\nq quit"), area);
        return;
    }
    let [heading, summary, list, detail, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(2),
        Constraint::Length(if area.height >= 17 { 8 } else { 6 }),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(
        Line::from(vec![
            " M.O.T.H.E.R ".black().on_cyan().bold(),
            "  Agent connections".bold(),
        ]),
        heading,
    );
    let ready = rows.iter().filter(|row| row["stage"] == "complete").count();
    let records = rows
        .iter()
        .filter(|row| row["hostActivity"]["lastRecordReadAt"].is_string())
        .count();
    let state = if pending > 0 {
        format!("Checking {pending}…")
    } else if auto {
        "Auto 15s".into()
    } else {
        "Manual".into()
    };
    let evidence = if area.width >= 79 {
        format!(
            "   ·   Record replies since startup {records}/{}",
            rows.len()
        )
    } else {
        String::new()
    };
    frame.render_widget(
        Line::from(format!(
            " {ready}/{} local reads OK   ·   {state}{evidence}",
            rows.len()
        )),
        summary,
    );
    let visible = usize::from(list.height.saturating_sub(1));
    let start = selected
        .saturating_sub(visible / 2)
        .min(rows.len().saturating_sub(visible));
    let mut lines = vec![agent_line(&Value::Null, 0, list.width, false)];
    lines.extend(
        rows.iter()
            .enumerate()
            .skip(start)
            .take(visible)
            .map(|(i, row)| agent_line(row, i + 1, list.width, i == selected)),
    );
    frame.render_widget(Paragraph::new(lines), list);
    inspect(frame, detail, &rows[selected]);
    let help = if area.width >= 68 {
        " ↑↓ or j/k select    r refresh    a auto on/off    q or Esc quit"
    } else {
        " ↑↓ select   r refresh   a auto   q quit"
    };
    frame.render_widget(Line::from(help).bold(), keys);
}

pub(super) fn run(paths: &[PathBuf], selection: Selection) -> Result<()> {
    let mut rows = vec![Value::Null; paths.len()];
    let mut selected: usize = 0;
    let mut auto = false;
    let mut pending = Some(start_checks(paths, selection)?);
    let mut remaining = rows.len();
    let mut next = Instant::now() + INTERVAL;
    let mut terminal = ratatui::try_init()?;
    let _guard = TerminalGuard;
    crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste)?;
    let mut redraw = true;
    loop {
        if let Some(rx) = &pending {
            while remaining > 0 {
                match rx.try_recv() {
                    Ok((index, row)) => {
                        rows[index] = row;
                        remaining -= 1;
                        redraw = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        return Err(Error::domain(
                            "CONNECTION_CHECK_FAILED",
                            "A connection worker stopped before all probes completed.",
                        ));
                    }
                }
            }
            if remaining == 0 {
                pending = None;
                next = Instant::now() + INTERVAL;
            }
        }
        if redraw {
            terminal.draw(|frame| render(frame, &rows, selected, auto, remaining))?;
            redraw = false;
        }
        let mut refresh = false;
        if pending.is_some() && !event::poll(Duration::from_millis(80))? {
            continue;
        }
        if pending.is_none()
            && auto
            && !event::poll(next.saturating_duration_since(Instant::now()))?
        {
            refresh = true;
        } else {
            match event::read()? {
                Event::Resize(..) => {}
                Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Char('k') | KeyCode::Up => selected = selected.saturating_sub(1),
                    KeyCode::Char('j') | KeyCode::Down => {
                        selected = (selected + 1).min(rows.len() - 1)
                    }
                    KeyCode::Home => selected = 0,
                    KeyCode::End => selected = rows.len() - 1,
                    KeyCode::Char('r') if key.kind == KeyEventKind::Press => refresh = true,
                    KeyCode::Char('a') if key.kind == KeyEventKind::Press => {
                        auto = !auto;
                        next = Instant::now() + INTERVAL;
                    }
                    _ => continue,
                },
                _ => continue,
            }
        }
        if refresh && pending.is_none() {
            remaining = rows.len();
            pending = Some(start_checks(paths, selection)?);
        }
        redraw = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    fn draw(rows: &[Value], selected: usize, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|f| render(f, rows, selected, false, 0)).unwrap();
        term.backend()
            .buffer()
            .content
            .chunks(width.into())
            .map(|cells| cells.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn distinguishes_local_success_from_failed_host_reads_at_all_sizes() {
        let rows = [
            json!({"stage":"complete","client":"chatgpt","probe":"record","elapsedMs":147,
            "hostActivity":{"lastRead":{"outcome":"too_large"}},"nextStep":"Ask for a smaller page."}),
        ];
        for (width, height) in [(42, 12), (66, 16), (74, 17), (80, 24), (132, 32)] {
            let view = draw(&rows, 0, width, height);
            for text in [
                "1/1 local reads OK",
                "chatgpt",
                "Record",
                "Too large",
                "smaller page",
                "quit",
            ] {
                assert!(view.contains(text), "{view}");
            }
            if width >= 74 {
                assert!(view.contains("147 ms"), "{view}");
            }
        }
    }

    #[test]
    fn follows_selection_and_shows_a_recovery_step_in_a_short_terminal() {
        let mut rows = vec![Value::Null; 32];
        rows[31] = json!({"client":"claude-desktop","stage":"owner_connection",
            "error":"OWNER_BUSY","nextStep":"Try again in a moment."});
        let view = draw(&rows, 31, 42, 12);
        for text in [
            "32",
            "claude-desktop",
            "OWNER_BUSY",
            "Try again in a moment.",
            "q quit",
        ] {
            assert!(view.contains(text), "{view}");
        }
        assert!(draw(&rows, 31, 30, 8).contains("Enlarge"));
        assert_ne!(
            observed(&json!({})).0,
            observed(&json!({"lastHostRequestAt":"now"})).0
        );
        assert_eq!(observed(&json!({"available":false})).0, "Unknown");
    }
}
