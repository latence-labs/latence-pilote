//! `latence-pilote` — Open-source Windows kernel DPC/ISR latency profiler (Latence Labs).

mod bench;
mod cli;
mod model;
mod report;
mod runner;
mod sysinfo;
mod ui;

use clap::Parser;
use cli::{Cli, OutputFormat, RunMode};
use model::Lang;
use std::fs;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use ui::UiConfig;

const EXIT_OK: u8 = 0;
const EXIT_ERR: u8 = 1;
const EXIT_THRESHOLD_EXCEEDED: u8 = 2;

fn main() -> ExitCode {
    runner::install_ctrl_handler();

    let cli = Cli::parse();
    if let Err(msg) = cli.validate() {
        eprintln!("error: {msg}");
        return ExitCode::from(EXIT_ERR);
    }

    let lang: Lang = cli
        .lang
        .map(Lang::from)
        .unwrap_or_else(sysinfo::detect_default_lang);

    let mode = cli.resolve_mode(io::stdout().is_terminal());

    match mode {
        RunMode::SysinfoOnly => {
            let ctx = sysinfo::detect_system_context();
            let output = if cli.json {
                serde_json::to_string_pretty(&ctx)
                    .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
            } else {
                report::render_sysinfo_text(&ctx, lang)
            };
            if let Err(err) = emit_output(&output, cli.out.as_deref()) {
                eprintln!("error: {err}");
                return ExitCode::from(EXIT_ERR);
            }
            ExitCode::from(EXIT_OK)
        }
        RunMode::Bench => match bench::run_self_benchmark(&cli) {
            Ok(res) => {
                let json = match serde_json::to_string_pretty(&res) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("error: failed to serialize benchmark result: {err}");
                        return ExitCode::from(EXIT_ERR);
                    }
                };
                if let Err(err) = emit_output(&json, cli.out.as_deref()) {
                    eprintln!("error: {err}");
                    return ExitCode::from(EXIT_ERR);
                }
                ExitCode::from(EXIT_OK)
            }
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::from(EXIT_ERR)
            }
        },
        RunMode::Headless(format) => match runner::run_headless(&cli) {
            Ok(frame) => {
                let rendered = match format {
                    OutputFormat::Json => match report::render_json(&frame) {
                        Ok(s) => s,
                        Err(err) => {
                            eprintln!("error: failed to serialize JSON report: {err}");
                            return ExitCode::from(EXIT_ERR);
                        }
                    },
                    OutputFormat::Csv => report::render_csv(&frame),
                    OutputFormat::Markdown => report::render_markdown(&frame, lang),
                    OutputFormat::Text => report::render_cli_summary(&frame, lang),
                };
                if let Err(err) = emit_output(&rendered, cli.out.as_deref()) {
                    eprintln!("error: {err}");
                    return ExitCode::from(EXIT_ERR);
                }
                if let Some(limit_us) = cli.fail_over_us {
                    let peak = frame.trace.highest_dpc_us.max(frame.trace.highest_isr_us);
                    if peak > limit_us {
                        return ExitCode::from(EXIT_THRESHOLD_EXCEEDED);
                    }
                }
                ExitCode::from(EXIT_OK)
            }
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::from(EXIT_ERR)
            }
        },
        RunMode::Interactive => {
            let runner = runner::LiveRunner::spawn(&cli);
            let ui_cfg = UiConfig {
                lang,
                color: cli.color.into(),
                theme: cli.theme.into(),
                ascii: cli.ascii,
                quiet: cli.quiet,
            };
            if let Err(err) = ui::run(&runner, ui_cfg) {
                eprintln!("error: {err}");
                wait_if_own_console();
                return ExitCode::from(EXIT_ERR);
            }
            ExitCode::from(EXIT_OK)
        }
    }
}

fn emit_output(content: &str, out_path: Option<&std::path::Path>) -> io::Result<()> {
    if let Some(path) = out_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, content)?;
    } else {
        print!("{content}");
        if !content.ends_with('\n') {
            println!();
        }
    }
    Ok(())
}

fn wait_if_own_console() {
    if sysinfo::launched_in_own_console() {
        eprintln!("Press Enter to close...");
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
    }
}
