//! The report as plain text and as Markdown.

use super::{Report, Row};

/// Labels longer than this get their value on the same line anyway, unaligned.
const WIDEST_LABEL: usize = 24;
/// Where the sentences of the notes are broken.
const WRAP: usize = 96;

pub fn text(report: &Report) -> String {
    let mut out = format!(
        "{} {} · {} · {}\n\n  {}\n",
        crate::NAME,
        crate::VERSION,
        report.target,
        report.resolver,
        report.verdict
    );
    for section in report.sections() {
        out.push_str(&format!("\n{}\n", section.title));
        let width = section
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Pair(label, _) => Some(label.chars().count()),
                Row::Line(_) => None,
            })
            .filter(|len| *len <= WIDEST_LABEL)
            .max()
            .unwrap_or(0);
        for row in &section.rows {
            match row {
                Row::Pair(label, value) => {
                    out.push_str(&format!("  {label:<width$}  {value}\n"));
                }
                // Registry lines keep their own layout; only prose is broken.
                Row::Line(line) if section.title == "NOTES" => {
                    for (i, part) in wrap(line, WRAP).iter().enumerate() {
                        let lead = if i == 0 { "- " } else { "  " };
                        out.push_str(&format!("  {lead}{part}\n"));
                    }
                }
                Row::Line(line) => {
                    out.push_str(format!("  {line}").trim_end());
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// `text` in lines of at most `width` characters, broken at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("starts with one line");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

pub fn markdown(report: &Report) -> String {
    let mut out = format!(
        "# {}\n\n**{}**\n\nResolver: {}\n",
        report.target, report.verdict, report.resolver
    );
    for section in report.sections() {
        out.push_str(&format!("\n## {}\n\n", section.title));
        // Whois lines are laid out with spaces, which only a code block keeps.
        let lines: Vec<&str> = section
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Line(line) => Some(line.as_str()),
                Row::Pair(..) => None,
            })
            .collect();
        let block = section.title.starts_with("REGISTRATION") && lines.len() > 1;
        for row in &section.rows {
            match row {
                Row::Pair(label, value) => out.push_str(&format!("- **{label}**: {value}\n")),
                Row::Line(line) if !block => out.push_str(&format!("- {line}\n")),
                Row::Line(_) => {}
            }
        }
        if block {
            out.push_str(&format!("\n```\n{}\n```\n", lines.join("\n")));
        }
    }
    out
}
