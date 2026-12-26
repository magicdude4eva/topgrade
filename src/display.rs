//! Layout of step headers and the summary. Everything here returns strings, so it can be tested without a terminal.

use std::time::Duration;

use clap::ValueEnum;
use console::{Color, Style, measure_text_width, style, truncate_str};
use rust_i18n::t;
use serde::Deserialize;

use crate::runner::{ReportEntry, StepResult};

/// The width of step headers if `display.width` is not set.
const DEFAULT_WIDTH: u16 = 80;

/// The narrowest terminal in which a box is still readable.
const MIN_BOX_WIDTH: usize = 10;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum HeaderStyle {
    /// The title followed by a horizontal line
    #[default]
    Line,
    /// The title inside a box
    Box,
    /// Only the title
    Plain,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum SummaryStyle {
    /// One `step: result` line per step
    #[default]
    Simple,
    /// Aligned columns with icons and totals
    Table,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
}

impl From<AccentColor> for Color {
    fn from(color: AccentColor) -> Self {
        match color {
            AccentColor::Black => Color::Black,
            AccentColor::Red => Color::Red,
            AccentColor::Green => Color::Green,
            AccentColor::Yellow => Color::Yellow,
            AccentColor::Blue => Color::Blue,
            AccentColor::Magenta => Color::Magenta,
            AccentColor::Cyan => Color::Cyan,
            AccentColor::White => Color::White,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FullWidth {
    Full,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged, expecting = "expected a number of columns or \"full\"")]
pub enum HeaderWidth {
    Columns(u16),
    Full(FullWidth),
}

impl Default for HeaderWidth {
    fn default() -> Self {
        Self::Columns(DEFAULT_WIDTH)
    }
}

impl HeaderWidth {
    /// Headers never get wider than the terminal.
    fn columns(self, terminal_width: u16) -> usize {
        match self {
            Self::Columns(columns) => columns.min(terminal_width).into(),
            Self::Full(_) => terminal_width.into(),
        }
    }
}

/// The resolved `[display]` section of the config file.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayOptions {
    pub header_style: HeaderStyle,
    pub accent_color: Option<AccentColor>,
    pub width: HeaderWidth,
    pub step_counter: bool,
    pub step_duration: bool,
    pub summary: SummaryStyle,
}

impl DisplayOptions {
    fn header_text_style(&self) -> Style {
        let style = Style::new().bold();
        match self.accent_color {
            Some(color) => style.fg(color.into()),
            None => style,
        }
    }

    /// Renders a step header, including the blank line before it and the final newline.
    pub fn header(&self, message: &str, terminal_width: u16) -> String {
        let width = self.width.columns(terminal_width);
        let text_style = self.header_text_style();

        match self.header_style {
            HeaderStyle::Box if width >= MIN_BOX_WIDTH => {
                let message = truncate_str(message, width - 4, "…");
                let border = "─".repeat(width - 2);
                let padding = " ".repeat((width - 4).saturating_sub(measure_text_width(&message)));
                format!(
                    "\n{}\n{}\n{}\n",
                    text_style.apply_to(format_args!("╭{border}╮")),
                    text_style.apply_to(format_args!("│ {message}{padding} │")),
                    text_style.apply_to(format_args!("╰{border}╯")),
                )
            }
            HeaderStyle::Plain => format!("{}\n", text_style.apply_to(format_args!("\n{message}"))),
            HeaderStyle::Line | HeaderStyle::Box => {
                let border = width.saturating_sub(4 + measure_text_width(message)).max(2);
                format!(
                    "{}\n",
                    text_style.apply_to(format_args!("\n── {message} {}", "─".repeat(border)))
                )
            }
        }
    }

    /// Renders the `simple` summary line of one step.
    pub fn summary_line(&self, entry: &ReportEntry) -> String {
        let mut line = format!("{}: {}", entry.key, result_label(&entry.result));
        if let Some(detail) = result_detail(&entry.result) {
            line.push_str(&format!(": {detail}"));
        }
        if self.step_duration && has_run(&entry.result) {
            line.push_str(&format!(" ({})", format_duration(entry.duration)));
        }
        line.push('\n');
        line
    }

    /// Renders the `table` summary.
    pub fn summary_table(&self, report: &[ReportEntry]) -> String {
        let key_width = report.iter().map(|e| measure_text_width(&e.key)).max().unwrap_or(0);
        let label_width = report
            .iter()
            .map(|e| measure_text_width(&result_label(&e.result)))
            .max()
            .unwrap_or(0);

        let mut table = String::new();
        for entry in report {
            let label = result_label(&entry.result);
            let mut line = format!(
                " {} {}{}  {}{}",
                result_icon(&entry.result),
                entry.key,
                " ".repeat(key_width - measure_text_width(&entry.key)),
                label,
                " ".repeat(label_width - measure_text_width(&label)),
            );
            if self.step_duration {
                let duration = if has_run(&entry.result) {
                    format_duration(entry.duration)
                } else {
                    String::new()
                };
                line.push_str(&format!("  {duration:>7}"));
            }
            if let Some(detail) = result_detail(&entry.result) {
                line.push_str(&format!("  {detail}"));
            }
            table.push_str(line.trim_end());
            table.push('\n');
        }

        table.push('\n');
        table.push_str(&self.summary_totals(report));
        table.push('\n');
        table
    }

    /// The number of steps per kind of result. This only uses icons, so there is nothing to translate.
    fn summary_totals(&self, report: &[ReportEntry]) -> String {
        let mut totals: Vec<(String, usize)> = Vec::new();
        for entry in report {
            let icon = result_icon(&entry.result);
            match totals.iter_mut().find(|(i, _)| *i == icon) {
                Some((_, count)) => *count += 1,
                None => totals.push((icon, 1)),
            }
        }

        let mut line = String::new();
        for (icon, count) in totals {
            line.push_str(&format!(" {icon} {count} "));
        }
        if self.step_duration {
            let total = report.iter().map(|e| e.duration).sum();
            line.push_str(&format!(" {}", format_duration(total)));
        }
        line.trim_end().to_string()
    }
}

fn has_run(result: &StepResult) -> bool {
    match result {
        StepResult::Success | StepResult::Failure | StepResult::Ignored => true,
        StepResult::SkippedMissingSudo | StepResult::Skipped(_) => false,
    }
}

fn result_icon(result: &StepResult) -> String {
    match result {
        StepResult::Success => style("✓").bold().green(),
        StepResult::Failure => style("✗").bold().red(),
        StepResult::Ignored => style("!").bold().yellow(),
        StepResult::SkippedMissingSudo => style("-").bold().yellow(),
        StepResult::Skipped(_) => style("-").bold().blue(),
    }
    .to_string()
}

fn result_label(result: &StepResult) -> String {
    match result {
        StepResult::Success => style(t!("OK")).bold().green(),
        StepResult::Failure => style(t!("FAILED")).bold().red(),
        StepResult::Ignored => style(t!("IGNORED")).bold().yellow(),
        StepResult::SkippedMissingSudo => style(t!("SKIPPED")).bold().yellow(),
        StepResult::Skipped(_) => style(t!("SKIPPED")).bold().blue(),
    }
    .to_string()
}

fn result_detail(result: &StepResult) -> Option<String> {
    match result {
        StepResult::Success | StepResult::Failure | StepResult::Ignored => None,
        StepResult::SkippedMissingSudo => Some(t!("Could not find sudo").to_string()),
        StepResult::Skipped(reason) => Some(reason.clone()),
    }
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match seconds {
        0 => "<1s".to_string(),
        1..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use console::strip_ansi_codes;

    fn entry(key: &'static str, result: StepResult, seconds: u64) -> ReportEntry<'static> {
        ReportEntry {
            key: key.into(),
            result,
            duration: Duration::from_secs(seconds),
        }
    }

    fn header(options: DisplayOptions, message: &str, terminal_width: u16) -> String {
        strip_ansi_codes(&options.header(message, terminal_width)).into_owned()
    }

    #[test]
    fn default_header_is_a_line_of_at_most_80_columns() {
        let options = DisplayOptions::default();
        assert_eq!(
            header(options, "Cargo", 200),
            format!("\n── Cargo {}\n", "─".repeat(71))
        );
        assert_eq!(header(options, "Cargo", 20), format!("\n── Cargo {}\n", "─".repeat(11)));
        // A title that does not fit keeps a short line
        assert_eq!(header(options, "Cargo", 5), "\n── Cargo ──\n");
    }

    #[test]
    fn full_width_follows_the_terminal() {
        let options = DisplayOptions {
            width: HeaderWidth::Full(FullWidth::Full),
            header_style: HeaderStyle::Box,
            ..Default::default()
        };
        for line in header(options, "Cargo", 200).trim().lines() {
            assert_eq!(measure_text_width(line), 200);
        }
    }

    #[test]
    fn box_truncates_long_titles_and_needs_some_room() {
        let options = DisplayOptions {
            header_style: HeaderStyle::Box,
            ..Default::default()
        };
        assert_eq!(
            header(options, "A long title", 12),
            "\n╭──────────╮\n│ A long … │\n╰──────────╯\n"
        );
        assert_eq!(header(options, "Cargo", 9), "\n── Cargo ──\n");
    }

    #[test]
    fn plain_header_is_only_the_title() {
        let options = DisplayOptions {
            header_style: HeaderStyle::Plain,
            ..Default::default()
        };
        assert_eq!(header(options, "Cargo", 80), "\nCargo\n");
    }

    #[test]
    fn simple_summary_shows_duration_only_when_enabled() {
        let entry = entry("cargo", StepResult::Success, 102);
        let mut options = DisplayOptions::default();
        assert_eq!(strip_ansi_codes(&options.summary_line(&entry)), "cargo: OK\n");
        options.step_duration = true;
        assert_eq!(strip_ansi_codes(&options.summary_line(&entry)), "cargo: OK (1m 42s)\n");
    }

    #[test]
    fn table_summary_is_aligned() {
        let options = DisplayOptions {
            step_duration: true,
            ..Default::default()
        };
        let report = [
            entry("System update", StepResult::Success, 102),
            entry("cargo", StepResult::Failure, 3),
            entry("uv", StepResult::Skipped("not found".into()), 0),
        ];
        assert_eq!(
            strip_ansi_codes(&options.summary_table(&report)),
            " ✓ System update  OK        1m 42s
 ✗ cargo          FAILED        3s
 - uv             SKIPPED           not found

 ✓ 1  ✗ 1  - 1  1m 45s
"
        );
    }

    #[test]
    fn durations() {
        for (seconds, expected) in [
            (0, "<1s"),
            (59, "59s"),
            (60, "1m 00s"),
            (3599, "59m 59s"),
            (3725, "1h 02m"),
        ] {
            assert_eq!(format_duration(Duration::from_secs(seconds)), expected);
        }
    }
}
