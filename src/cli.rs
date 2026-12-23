//! Command-line interface parsing and execution-mode resolution.

use crate::model::{ColorMode, Lang, ThemeName};
use clap::{Parser, ValueEnum};
use std::path::PathBuf;

/// Open-source Windows kernel DPC/ISR latency profiler by Latence Labs.
#[derive(Debug, Clone, Parser)]
#[command(
    name = "latence-pilote",
    version,
    about = "Open-source Windows kernel DPC/ISR latency profiler (ETW)",
    long_about = "Measures Windows kernel Deferred Procedure Call (DPC) and Interrupt Service Routine (ISR) latency via ETW, reporting per-driver percentiles (p50/p95/p99/p99.9/max), capture integrity, and host context."
)]
pub struct Cli {
    /// Trace duration in seconds (bounded capture). Omit for continuous interactive mode, or defaults to 30s in headless CLI mode.
    #[arg(short = 'd', long = "duration", value_name = "SECS")]
    pub duration: Option<u64>,

    /// Launch interactive terminal UI (default when stdout is a TTY and no export format is requested).
    #[arg(short = 'w', long = "watch")]
    pub watch: bool,

    /// Output structured JSON report (disables TUI).
    #[arg(long = "json", conflicts_with_all = ["csv", "md"])]
    pub json: bool,

    /// Output per-driver CSV table (disables TUI).
    #[arg(long = "csv", conflicts_with_all = ["json", "md"])]
    pub csv: bool,

    /// Output shareable Markdown diagnostic report (disables TUI).
    #[arg(long = "md", conflicts_with_all = ["json", "csv"])]
    pub md: bool,

    /// Destination file (CLI mode) or directory (interactive `e` export).
    #[arg(short = 'o', long = "out", value_name = "PATH")]
    pub out: Option<PathBuf>,

    /// Exit with code 2 if peak DPC or ISR latency exceeds this threshold in microseconds.
    #[arg(long = "fail-over-us", value_name = "US")]
    pub fail_over_us: Option<f64>,

    /// Run reproducible self-benchmark mode measuring tool overhead and ETW capture integrity.
    #[arg(long = "bench")]
    pub bench: bool,

    /// ETW buffer size in KiB.
    #[arg(long = "buffer-kb", default_value_t = 64)]
    pub buffer_kb: u32,

    /// Minimum number of ETW buffers.
    #[arg(long = "min-buffers", default_value_t = 8)]
    pub min_buffers: u32,

    /// Maximum number of ETW buffers.
    #[arg(long = "max-buffers", default_value_t = 64)]
    pub max_buffers: u32,

    /// Interface and Markdown report language (auto-detected from OS locale if omitted).
    #[arg(long = "lang", value_enum)]
    pub lang: Option<CliLang>,

    /// Interactive UI color theme.
    #[arg(long = "theme", value_enum, default_value_t = CliTheme::Dark)]
    pub theme: CliTheme,

    /// Terminal color capability override.
    #[arg(long = "color", value_enum, default_value_t = CliColor::Auto)]
    pub color: CliColor,

    /// Use plain ASCII characters instead of Unicode box/sparkline glyphs.
    #[arg(long = "ascii")]
    pub ascii: bool,

    /// Low-overhead interactive mode (refreshes every 5 seconds to minimize terminal GPU/CPU impact).
    #[arg(short = 'q', long = "quiet")]
    pub quiet: bool,

    /// Print read-only host system context without starting an ETW trace.
    #[arg(long = "sysinfo")]
    pub sysinfo_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliLang {
    En,
    Fr,
}

impl From<CliLang> for Lang {
    fn from(value: CliLang) -> Self {
        match value {
            CliLang::En => Lang::En,
            CliLang::Fr => Lang::Fr,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliTheme {
    Dark,
    Light,
}

impl From<CliTheme> for ThemeName {
    fn from(value: CliTheme) -> Self {
        match value {
            CliTheme::Dark => ThemeName::Dark,
            CliTheme::Light => ThemeName::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliColor {
    Auto,
    Truecolor,
    #[value(name = "256")]
    Ansi256,
    #[value(name = "16")]
    Ansi16,
    Never,
}

impl From<CliColor> for ColorMode {
    fn from(value: CliColor) -> Self {
        match value {
            CliColor::Auto => ColorMode::Auto,
            CliColor::Truecolor => ColorMode::TrueColor,
            CliColor::Ansi256 => ColorMode::Ansi256,
            CliColor::Ansi16 => ColorMode::Ansi16,
            CliColor::Never => ColorMode::Never,
        }
    }
}

/// Resolved execution mode after combining CLI flags and terminal detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    SysinfoOnly,
    Bench,
    Interactive,
    Headless(OutputFormat),
}

/// Output format for headless CLI runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Json,
    Csv,
    Markdown,
}

impl Cli {
    /// Determines which execution mode to enter given whether stdout is an interactive terminal.
    pub fn resolve_mode(&self, stdout_is_tty: bool) -> RunMode {
        if self.sysinfo_only {
            return RunMode::SysinfoOnly;
        }
        if self.bench {
            return RunMode::Bench;
        }
        if self.json {
            return RunMode::Headless(OutputFormat::Json);
        }
        if self.csv {
            return RunMode::Headless(OutputFormat::Csv);
        }
        if self.md {
            return RunMode::Headless(OutputFormat::Markdown);
        }
        if self.watch {
            return RunMode::Interactive;
        }
        if self.duration.is_some() || self.fail_over_us.is_some() || !stdout_is_tty {
            return RunMode::Headless(OutputFormat::Text);
        }
        RunMode::Interactive
    }

    /// Validates numeric invariants on CLI flags.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(d) = self.duration {
            if d == 0 {
                return Err("--duration must be at least 1 second".to_string());
            }
        }
        if let Some(limit) = self.fail_over_us {
            if !limit.is_finite() || limit <= 0.0 {
                return Err("--fail-over-us must be a positive finite number".to_string());
            }
        }
        if self.buffer_kb == 0 || self.min_buffers == 0 || self.max_buffers < self.min_buffers {
            return Err(
                "invalid ETW buffer configuration (--buffer-kb / --min-buffers / --max-buffers)"
                    .to_string(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_interactive_vs_headless_modes() {
        let default_cli = Cli::parse_from(["latence-pilote"]);
        assert_eq!(default_cli.resolve_mode(true), RunMode::Interactive);
        assert_eq!(
            default_cli.resolve_mode(false),
            RunMode::Headless(OutputFormat::Text)
        );

        let bounded = Cli::parse_from(["latence-pilote", "--duration", "15"]);
        assert_eq!(
            bounded.resolve_mode(true),
            RunMode::Headless(OutputFormat::Text)
        );

        let bounded_watch = Cli::parse_from(["latence-pilote", "--duration", "15", "--watch"]);
        assert_eq!(bounded_watch.resolve_mode(true), RunMode::Interactive);

        let json_cli = Cli::parse_from(["latence-pilote", "--json"]);
        assert_eq!(
            json_cli.resolve_mode(true),
            RunMode::Headless(OutputFormat::Json)
        );

        let csv_cli = Cli::parse_from(["latence-pilote", "--csv"]);
        assert_eq!(
            csv_cli.resolve_mode(true),
            RunMode::Headless(OutputFormat::Csv)
        );

        let md_cli = Cli::parse_from(["latence-pilote", "--md"]);
        assert_eq!(
            md_cli.resolve_mode(true),
            RunMode::Headless(OutputFormat::Markdown)
        );

        let bench_cli = Cli::parse_from(["latence-pilote", "--bench"]);
        assert_eq!(bench_cli.resolve_mode(true), RunMode::Bench);
    }

    #[test]
    fn rejects_invalid_numeric_flags() {
        let zero = Cli::parse_from(["latence-pilote", "--duration", "0"]);
        assert!(zero.validate().is_err());

        let bad_buf = Cli::parse_from([
            "latence-pilote",
            "--min-buffers",
            "32",
            "--max-buffers",
            "16",
        ]);
        assert!(bad_buf.validate().is_err());

        let neg_fail = Cli::parse_from(["latence-pilote", "--fail-over-us", "0"]);
        assert!(neg_fail.validate().is_err());
    }
}
