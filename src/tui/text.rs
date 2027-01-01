//! Plain-text layout shared by the owner review screens.
use chrono::{DateTime, Local, Utc};
use ratatui::{
    style::{Color, Style, Stylize},
    text::{Line, Span},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Plain,
    Heading,
    Added,
    Removed,
    Quiet,
    Alert,
}

impl Tone {
    pub(super) fn line(self, text: String) -> Line<'static> {
        let line = Line::raw(text);
        match self {
            Self::Plain => line,
            Self::Heading => line.bold(),
            Self::Added => line.fg(Color::Green),
            Self::Removed => line.fg(Color::Red),
            Self::Quiet => line.dim(),
            Self::Alert => line.yellow().bold(),
        }
    }
}

pub(super) type Passage = Vec<(Tone, String)>;

pub(crate) fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}

fn cells(text: &str) -> usize {
    Span::raw(text).width()
}

/// Pad or shorten to an exact column width.
pub(super) fn column(text: &str, width: usize) -> String {
    let text = fit_line(text, width);
    let gap = width.saturating_sub(cells(&text));
    text + &" ".repeat(gap)
}

pub(super) fn fit_line(text: &str, width: usize) -> String {
    let plain = sanitize(text).replace('\n', " ");
    if cells(&plain) <= width {
        return plain;
    }
    let mut out = String::new();
    let mut used = 0;
    for grapheme in Span::raw(&plain).styled_graphemes(Style::default()) {
        let size = cells(grapheme.symbol);
        if used + size >= width {
            break;
        }
        out.push_str(grapheme.symbol);
        used += size;
    }
    out.push('\u{2026}');
    out
}

/// Break at an exact cell width. Editors need this so a cursor maps to one row.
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
            let size = cells(grapheme.symbol);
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

/// Break between words for reading. Only words wider than a row are split.
pub(crate) fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for line in text.split('\n') {
        if cells(line) <= width {
            rows.push(line.to_owned());
            continue;
        }
        let body = line.trim_start_matches(' ');
        let indent = (line.len() - body.len()).min(width / 2);
        let marked = ["- ", "* ", "+ ", "> ", "\u{2212} "]
            .iter()
            .any(|mark| body.starts_with(mark));
        let hang = (indent + if marked { 2 } else { 0 }).min(width / 2);
        let mut row = " ".repeat(indent);
        let mut used = indent;
        for word in body.split_inclusive(' ') {
            let size = cells(word.trim_end_matches(' '));
            if used + size > width && used > hang && size <= width - hang {
                rows.push(row.trim_end().to_owned());
                row = " ".repeat(hang);
                used = hang;
            }
            for grapheme in Span::raw(word).styled_graphemes(Style::default()) {
                let size = cells(grapheme.symbol);
                if used + size > width {
                    if grapheme.symbol == " " {
                        continue;
                    }
                    rows.push(row.trim_end().to_owned());
                    row = " ".repeat(hang);
                    used = hang;
                }
                row.push_str(grapheme.symbol);
                used += size;
            }
        }
        rows.push(row);
    }
    rows
}

/// A saved timestamp in the owner's own time zone.
pub(super) fn moment(saved: &str) -> String {
    DateTime::parse_from_rfc3339(saved).map_or_else(
        |_| saved.to_owned(),
        |time| {
            time.with_timezone(&Local)
                .format("%-d %b %Y, %H:%M")
                .to_string()
        },
    )
}

/// How long ago something was submitted, for scanning a list.
pub(super) fn age(saved: &str, now: DateTime<Utc>) -> String {
    let Ok(time) = DateTime::parse_from_rfc3339(saved) else {
        return String::new();
    };
    let minutes = now.signed_duration_since(time).num_minutes();
    match minutes {
        ..1 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        1440..43200 => format!("{} d ago", minutes / 1440),
        _ => time.with_timezone(&Local).format("%-d %b %Y").to_string(),
    }
}

/// Say who stands behind a statement without the stored identifier.
pub(crate) fn basis(value: &str) -> &str {
    match value {
        "owner_statement" => "said by the owner",
        "source" => "taken from a source",
        "model_inference" => "inferred by the assistant",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_rows_break_between_words_and_lose_no_text() {
        assert_eq!(
            wrap_words("The last lantern was lit", 12),
            ["The last", "lantern was", "lit"]
        );
        assert_eq!(
            wrap_words("  - one two three", 11),
            ["  - one two", "    three"]
        );
        let text = "Tea \u{8336}\u{8336}\u{8336}\u{8336}\u{8336}\u{8336} https://example.test/a/very/long/address  end\n\n   indented words that wrap";
        let solid = |s: &str| s.split_whitespace().collect::<String>();
        for width in 1..60 {
            let rows = wrap_words(text, width);
            assert_eq!(solid(&rows.concat()), solid(text), "width {width}");
            // A two-cell character cannot fit a one-cell row.
            assert!(rows.iter().all(|row| cells(row) <= width.max(2)));
        }
    }

    #[test]
    fn ages_stay_short_and_old_dates_are_written_out() {
        let now = DateTime::parse_from_rfc3339("2027-01-01T12:00:00Z")
            .unwrap()
            .to_utc();
        for (saved, expected) in [
            ("2027-01-01T12:00:30Z", "just now"),
            ("2027-01-01T11:55:00Z", "5 min ago"),
            ("2027-01-01T09:00:00Z", "3 h ago"),
            ("2026-12-30T12:00:00Z", "2 d ago"),
            ("not a date", ""),
        ] {
            assert_eq!(age(saved, now), expected);
        }
        assert!(age("2026-06-15T12:00:00Z", now).ends_with("Jun 2026"));
    }
}
