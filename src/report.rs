//! Deterministic report exporters (JSON, CSV, shareable Markdown, CLI text summary).
//!
//! Deliberately excludes machine hostnames, usernames, and local paths inside report content.

use crate::model::{effective_verdict, EffectiveVerdict, Lang, LiveFrame, SystemContext};
use etw_dpc::{DriverStats, HistogramBucket, PerfEventKind, SpikeRecord};
use serde::Serialize;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonReport<'a> {
    tool: &'static str,
    version: &'static str,
    effective_verdict: EffectiveVerdict,
    elapsed_secs: f64,
    duration_secs: Option<u32>,
    total_dpc_events: u64,
    total_isr_events: u64,
    highest_dpc_us: f64,
    highest_isr_us: f64,
    p50_dpc_us: f64,
    p95_dpc_us: f64,
    p99_dpc_us: f64,
    p999_dpc_us: f64,
    p50_isr_us: f64,
    p95_isr_us: f64,
    p99_isr_us: f64,
    p999_isr_us: f64,
    over_500us_count: u64,
    over_1000us_count: u64,
    total_spikes_recorded: u64,
    integrity: etw_dpc::EtwIntegrity,
    overhead: crate::model::SelfOverhead,
    system_context: &'a SystemContext,
    top_culprit: Option<JsonDriver<'a>>,
    drivers: Vec<JsonDriver<'a>>,
    dpc_histogram: &'a [HistogramBucket],
    isr_histogram: &'a [HistogramBucket],
    recent_spikes: &'a [SpikeRecord],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonDriver<'a> {
    driver_name: &'a str,
    category: &'a str,
    label: &'a str,
    note: &'a str,
    dpc_count: u64,
    isr_count: u64,
    p50_dpc_us: f64,
    p95_dpc_us: f64,
    p99_dpc_us: f64,
    p999_dpc_us: f64,
    max_dpc_us: f64,
    avg_dpc_us: f64,
    p50_isr_us: f64,
    p95_isr_us: f64,
    p99_isr_us: f64,
    p999_isr_us: f64,
    max_isr_us: f64,
    avg_isr_us: f64,
    dpc_over_500us: u64,
    dpc_over_1000us: u64,
    isr_over_500us: u64,
    isr_over_1000us: u64,
    total_exec_us: f64,
    cpu_pct: f64,
}

fn to_json_driver<'a>(frame: &LiveFrame, d: &'a DriverStats) -> JsonDriver<'a> {
    JsonDriver {
        driver_name: &d.driver_name,
        category: &d.category,
        label: &d.label,
        note: &d.note,
        dpc_count: d.dpc_count,
        isr_count: d.isr_count,
        p50_dpc_us: d.p50_dpc_us,
        p95_dpc_us: d.p95_dpc_us,
        p99_dpc_us: d.p99_dpc_us,
        p999_dpc_us: d.p999_dpc_us,
        max_dpc_us: d.max_dpc_us,
        avg_dpc_us: d.avg_dpc_us,
        p50_isr_us: d.p50_isr_us,
        p95_isr_us: d.p95_isr_us,
        p99_isr_us: d.p99_isr_us,
        p999_isr_us: d.p999_isr_us,
        max_isr_us: d.max_isr_us,
        avg_isr_us: d.avg_isr_us,
        dpc_over_500us: d.dpc_over_500us,
        dpc_over_1000us: d.dpc_over_1000us,
        isr_over_500us: d.isr_over_500us,
        isr_over_1000us: d.isr_over_1000us,
        total_exec_us: d.total_exec_us,
        cpu_pct: round4(frame.driver_cpu_pct(d.total_exec_us)),
    }
}

/// Renders a structured JSON diagnostic report (keys are always English and locale-independent).
pub fn render_json(frame: &LiveFrame) -> Result<String, serde_json::Error> {
    let t = &frame.trace;
    let report = JsonReport {
        tool: "latence-pilote",
        version: env!("CARGO_PKG_VERSION"),
        effective_verdict: effective_verdict(t),
        elapsed_secs: t.elapsed_secs,
        duration_secs: t.duration_secs,
        total_dpc_events: t.total_dpc_events,
        total_isr_events: t.total_isr_events,
        highest_dpc_us: t.highest_dpc_us,
        highest_isr_us: t.highest_isr_us,
        p50_dpc_us: t.p50_dpc_us,
        p95_dpc_us: t.p95_dpc_us,
        p99_dpc_us: t.p99_dpc_us,
        p999_dpc_us: t.p999_dpc_us,
        p50_isr_us: t.p50_isr_us,
        p95_isr_us: t.p95_isr_us,
        p99_isr_us: t.p99_isr_us,
        p999_isr_us: t.p999_isr_us,
        over_500us_count: t.over_500us_count,
        over_1000us_count: t.over_1000us_count,
        total_spikes_recorded: t.total_spikes_recorded,
        integrity: t.integrity,
        overhead: frame.overhead,
        system_context: &frame.context,
        top_culprit: t.top_culprit.as_ref().map(|d| to_json_driver(frame, d)),
        drivers: t.drivers.iter().map(|d| to_json_driver(frame, d)).collect(),
        dpc_histogram: &t.dpc_histogram,
        isr_histogram: &t.isr_histogram,
        recent_spikes: &t.recent_spikes,
    };
    serde_json::to_string_pretty(&report)
}

/// Renders all observed drivers as RFC-4180 CSV.
pub fn render_csv(frame: &LiveFrame) -> String {
    let mut out = String::from(
        "driver,category,dpc_count,isr_count,p50_dpc_us,p95_dpc_us,p99_dpc_us,p999_dpc_us,max_dpc_us,avg_dpc_us,max_isr_us,total_exec_us,cpu_pct\n",
    );
    for d in &frame.trace.drivers {
        let cpu_pct = frame.driver_cpu_pct(d.total_exec_us);
        let _ = writeln!(
            out,
            "{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.4}",
            csv_escape(&d.driver_name),
            csv_escape(&d.category),
            d.dpc_count,
            d.isr_count,
            d.p50_dpc_us,
            d.p95_dpc_us,
            d.p99_dpc_us,
            d.p999_dpc_us,
            d.max_dpc_us,
            d.avg_dpc_us,
            d.max_isr_us,
            d.total_exec_us,
            cpu_pct
        );
    }
    out
}

/// Renders a self-contained shareable Markdown diagnostic report (bilingual EN/FR).
pub fn render_markdown(frame: &LiveFrame, lang: Lang) -> String {
    let t = &frame.trace;
    let ctx = &frame.context;
    let verdict = effective_verdict(t);
    let mut out = String::with_capacity(2048);

    match lang {
        Lang::Fr => {
            let _ = writeln!(
                out,
                "# Rapport de latence noyau — `latence-pilote` v{}\n",
                env!("CARGO_PKG_VERSION")
            );
            let _ = writeln!(out, "## Verdict : **{}**", verdict_label(verdict, lang));
            if !t.integrity.is_lossless() {
                let _ = writeln!(
                    out,
                    "\n> **Capture incomplète :** {} événements perdus, {} tampons perdus (les pics observés constituent un minimum).",
                    t.integrity.events_lost, t.integrity.buffers_lost
                );
            }
            let _ = writeln!(out, "\n### Résumé de capture");
            let _ = writeln!(out, "| Métrique | Valeur |");
            let _ = writeln!(out, "| :--- | :--- |");
            let _ = writeln!(out, "| Durée mesurée | {:.2} s |", t.elapsed_secs);
            let _ = writeln!(
                out,
                "| DPC (nombre / p50 / p95 / p99 / p99.9 / max) | {} / {:.1} / {:.1} / {:.1} / {:.1} / **{:.1} µs** |",
                t.total_dpc_events,
                t.p50_dpc_us,
                t.p95_dpc_us,
                t.p99_dpc_us,
                t.p999_dpc_us,
                t.highest_dpc_us
            );
            let _ = writeln!(
                out,
                "| ISR (nombre / max) | {} / **{:.1} µs** |",
                t.total_isr_events, t.highest_isr_us
            );
            let _ = writeln!(
                out,
                "| Pics ≥ 500 µs / ≥ 1 000 µs | {} / {} |",
                t.over_500us_count, t.over_1000us_count
            );
            let _ = writeln!(
                out,
                "| Intégrité ETW | {} perte(s) événement, {} tampon(s) perdu(s), {} tampons écrits |",
                t.integrity.events_lost, t.integrity.buffers_lost, t.integrity.buffers_written
            );
            let _ = writeln!(
                out,
                "| Empreinte de l'outil | CPU {:.2} %, RAM privée {:.1} Mo |",
                frame.overhead.cpu_pct,
                bytes_to_mib(frame.overhead.private_bytes)
            );

            let _ = writeln!(out, "\n### Contexte système (lecture seule)");
            let _ = writeln!(out, "| Paramètre | Valeur |");
            let _ = writeln!(out, "| :--- | :--- |");
            let _ = writeln!(
                out,
                "| Processeur | {} ({} threads) |",
                ctx.cpu, ctx.logical_cpus
            );
            let _ = writeln!(out, "| Windows | {} |", ctx.windows);
            let _ = writeln!(
                out,
                "| Mode d'alimentation | {} |",
                ctx.power_plan.as_deref().unwrap_or("Non disponible")
            );
            let _ = writeln!(
                out,
                "| Résolution du timer | {} |",
                format_timer_opt(ctx.timer_resolution_us, lang)
            );
            let _ = writeln!(out, "| VBS | {} |", format_bool_opt(ctx.vbs, lang));
            let _ = writeln!(
                out,
                "| Intégrité mémoire (HVCI) | {} |",
                format_bool_opt(ctx.hvci, lang)
            );

            let _ = writeln!(out, "\n### Top pilotes (triés par pic max)");
            let _ = writeln!(
                out,
                "| Pilote | Catégorie | DPC | p50 (µs) | p95 (µs) | p99 (µs) | p99.9 (µs) | Max DPC (µs) | Max ISR (µs) | CPU % |"
            );
            let _ = writeln!(
                out,
                "| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
            );
            for d in t.drivers.iter().take(15) {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {:.1} | {:.1} | {:.1} | {:.1} | **{:.1}** | {:.1} | {:.2}% |",
                    d.driver_name,
                    d.category,
                    d.dpc_count,
                    d.p50_dpc_us,
                    d.p95_dpc_us,
                    d.p99_dpc_us,
                    d.p999_dpc_us,
                    d.max_dpc_us,
                    d.max_isr_us,
                    frame.driver_cpu_pct(d.total_exec_us)
                );
            }

            if !t.recent_spikes.is_empty() {
                let _ = writeln!(out, "\n### Derniers pics enregistrés");
                let _ = writeln!(out, "| Depuis | Pilote | Type | Durée (µs) | CPU |");
                let _ = writeln!(out, "| ---: | :--- | :--- | ---: | ---: |");
                for s in t.recent_spikes.iter().rev().take(10) {
                    let kind = match s.kind {
                        PerfEventKind::Dpc => "DPC",
                        PerfEventKind::Isr => "ISR",
                    };
                    let cpu = s
                        .cpu
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "-".to_string());
                    let _ = writeln!(
                        out,
                        "| {:.2} s | `{}` | {} | **{:.1}** | {} |",
                        s.elapsed_secs, s.driver_name, kind, s.duration_us, cpu
                    );
                }
            }
        }
        Lang::En => {
            let _ = writeln!(
                out,
                "# Kernel Latency Report — `latence-pilote` v{}\n",
                env!("CARGO_PKG_VERSION")
            );
            let _ = writeln!(out, "## Verdict: **{}**", verdict_label(verdict, lang));
            if !t.integrity.is_lossless() {
                let _ = writeln!(
                    out,
                    "\n> **Incomplete capture:** {} events lost, {} buffers lost (observed peaks are a lower bound).",
                    t.integrity.events_lost, t.integrity.buffers_lost
                );
            }
            let _ = writeln!(out, "\n### Capture Summary");
            let _ = writeln!(out, "| Metric | Value |");
            let _ = writeln!(out, "| :--- | :--- |");
            let _ = writeln!(out, "| Measured duration | {:.2} s |", t.elapsed_secs);
            let _ = writeln!(
                out,
                "| DPC (count / p50 / p95 / p99 / p99.9 / max) | {} / {:.1} / {:.1} / {:.1} / {:.1} / **{:.1} us** |",
                t.total_dpc_events,
                t.p50_dpc_us,
                t.p95_dpc_us,
                t.p99_dpc_us,
                t.p999_dpc_us,
                t.highest_dpc_us
            );
            let _ = writeln!(
                out,
                "| ISR (count / max) | {} / **{:.1} us** |",
                t.total_isr_events, t.highest_isr_us
            );
            let _ = writeln!(
                out,
                "| Spikes >= 500 us / >= 1,000 us | {} / {} |",
                t.over_500us_count, t.over_1000us_count
            );
            let _ = writeln!(
                out,
                "| ETW integrity | {} events lost, {} buffers lost, {} buffers written |",
                t.integrity.events_lost, t.integrity.buffers_lost, t.integrity.buffers_written
            );
            let _ = writeln!(
                out,
                "| Tool self-overhead | CPU {:.2}%, Private RAM {:.1} MiB |",
                frame.overhead.cpu_pct,
                bytes_to_mib(frame.overhead.private_bytes)
            );

            let _ = writeln!(out, "\n### System Context (read-only)");
            let _ = writeln!(out, "| Setting | Value |");
            let _ = writeln!(out, "| :--- | :--- |");
            let _ = writeln!(
                out,
                "| Processor | {} ({} threads) |",
                ctx.cpu, ctx.logical_cpus
            );
            let _ = writeln!(out, "| Windows | {} |", ctx.windows);
            let _ = writeln!(
                out,
                "| Power plan | {} |",
                ctx.power_plan.as_deref().unwrap_or("Unavailable")
            );
            let _ = writeln!(
                out,
                "| Timer resolution | {} |",
                format_timer_opt(ctx.timer_resolution_us, lang)
            );
            let _ = writeln!(out, "| VBS | {} |", format_bool_opt(ctx.vbs, lang));
            let _ = writeln!(
                out,
                "| Memory Integrity (HVCI) | {} |",
                format_bool_opt(ctx.hvci, lang)
            );

            let _ = writeln!(out, "\n### Top Drivers (by peak latency)");
            let _ = writeln!(
                out,
                "| Driver | Category | DPCs | p50 (us) | p95 (us) | p99 (us) | p99.9 (us) | Max DPC (us) | Max ISR (us) | CPU % |"
            );
            let _ = writeln!(
                out,
                "| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
            );
            for d in t.drivers.iter().take(15) {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {:.1} | {:.1} | {:.1} | {:.1} | **{:.1}** | {:.1} | {:.2}% |",
                    d.driver_name,
                    d.category,
                    d.dpc_count,
                    d.p50_dpc_us,
                    d.p95_dpc_us,
                    d.p99_dpc_us,
                    d.p999_dpc_us,
                    d.max_dpc_us,
                    d.max_isr_us,
                    frame.driver_cpu_pct(d.total_exec_us)
                );
            }

            if !t.recent_spikes.is_empty() {
                let _ = writeln!(out, "\n### Recent Spikes");
                let _ = writeln!(out, "| Elapsed | Driver | Kind | Duration (us) | CPU |");
                let _ = writeln!(out, "| ---: | :--- | :--- | ---: | ---: |");
                for s in t.recent_spikes.iter().rev().take(10) {
                    let kind = match s.kind {
                        PerfEventKind::Dpc => "DPC",
                        PerfEventKind::Isr => "ISR",
                    };
                    let cpu = s
                        .cpu
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "-".to_string());
                    let _ = writeln!(
                        out,
                        "| {:.2} s | `{}` | {} | **{:.1}** | {} |",
                        s.elapsed_secs, s.driver_name, kind, s.duration_us, cpu
                    );
                }
            }
        }
    }

    out
}

/// Renders a crisp plain-text summary for headless CLI runs.
pub fn render_cli_summary(frame: &LiveFrame, lang: Lang) -> String {
    let t = &frame.trace;
    let verdict = effective_verdict(t);
    let mut out = String::with_capacity(1024);

    let _ = writeln!(
        out,
        "latence-pilote v{} | [ {} ] | {:.1}s | DPC: {} (p99 {:.1} us, max {:.1} us) | ISR: {} (max {:.1} us)",
        env!("CARGO_PKG_VERSION"),
        verdict_label(verdict, lang),
        t.elapsed_secs,
        t.total_dpc_events,
        t.p99_dpc_us,
        t.highest_dpc_us,
        t.total_isr_events,
        t.highest_isr_us,
    );
    let _ = writeln!(
        out,
        "ETW: lost={} events, {} buffers (written={}) | Tool: CPU {:.2}%, RAM {:.1} MiB",
        t.integrity.events_lost,
        t.integrity.buffers_lost,
        t.integrity.buffers_written,
        frame.overhead.cpu_pct,
        bytes_to_mib(frame.overhead.private_bytes),
    );
    let _ = writeln!(
        out,
        "{:<24} {:<10} {:>10} {:>8} {:>8} {:>9} {:>9} {:>9} {:>7}",
        "DRIVER", "CATEGORY", "DPC", "P50", "P99", "P99.9", "MAX DPC", "MAX ISR", "CPU %"
    );
    for d in t.drivers.iter().take(15) {
        let _ = writeln!(
            out,
            "{:<24} {:<10} {:>10} {:>8.1} {:>8.1} {:>9.1} {:>9.1} {:>9.1} {:>6.2}%",
            d.driver_name,
            d.category,
            d.dpc_count,
            d.p50_dpc_us,
            d.p99_dpc_us,
            d.p999_dpc_us,
            d.max_dpc_us,
            d.max_isr_us,
            frame.driver_cpu_pct(d.total_exec_us),
        );
    }
    out
}

/// Renders read-only host context for `--sysinfo`.
pub fn render_sysinfo_text(ctx: &SystemContext, lang: Lang) -> String {
    let mut out = String::new();
    match lang {
        Lang::Fr => {
            let _ = writeln!(
                out,
                "latence-pilote v{} — Contexte système (lecture seule)",
                env!("CARGO_PKG_VERSION")
            );
            let _ = writeln!(
                out,
                "  Processeur               : {} ({} threads)",
                ctx.cpu, ctx.logical_cpus
            );
            let _ = writeln!(out, "  Windows                  : {}", ctx.windows);
            let _ = writeln!(
                out,
                "  Privilèges Admin         : {}",
                if ctx.is_admin { "Oui" } else { "Non" }
            );
            let _ = writeln!(
                out,
                "  Mode d'alimentation      : {}",
                ctx.power_plan.as_deref().unwrap_or("Non disponible")
            );
            let _ = writeln!(
                out,
                "  Résolution du timer      : {}",
                format_timer_opt(ctx.timer_resolution_us, lang)
            );
            let _ = writeln!(
                out,
                "  VBS                      : {}",
                format_bool_opt(ctx.vbs, lang)
            );
            let _ = writeln!(
                out,
                "  Intégrité mémoire (HVCI) : {}",
                format_bool_opt(ctx.hvci, lang)
            );
        }
        Lang::En => {
            let _ = writeln!(
                out,
                "latence-pilote v{} — System Context (read-only)",
                env!("CARGO_PKG_VERSION")
            );
            let _ = writeln!(
                out,
                "  Processor                : {} ({} threads)",
                ctx.cpu, ctx.logical_cpus
            );
            let _ = writeln!(out, "  Windows                  : {}", ctx.windows);
            let _ = writeln!(
                out,
                "  Administrator            : {}",
                if ctx.is_admin { "Yes" } else { "No" }
            );
            let _ = writeln!(
                out,
                "  Power plan               : {}",
                ctx.power_plan.as_deref().unwrap_or("Unavailable")
            );
            let _ = writeln!(
                out,
                "  Timer resolution         : {}",
                format_timer_opt(ctx.timer_resolution_us, lang)
            );
            let _ = writeln!(
                out,
                "  VBS                      : {}",
                format_bool_opt(ctx.vbs, lang)
            );
            let _ = writeln!(
                out,
                "  Memory Integrity (HVCI)  : {}",
                format_bool_opt(ctx.hvci, lang)
            );
        }
    }
    out
}

/// Writes both JSON and Markdown reports into `out_dir` (or current directory if `None`).
pub fn write_export_bundle(
    frame: &LiveFrame,
    lang: Lang,
    out_dir: Option<&Path>,
) -> io::Result<Vec<PathBuf>> {
    let dir = resolve_export_dir(out_dir);
    fs::create_dir_all(&dir)?;

    let stamp = timestamp_slug(SystemTime::now());
    let json_path = dir.join(format!("latence-pilote_{stamp}.json"));
    let md_path = dir.join(format!("latence-pilote_{stamp}.md"));

    let json = render_json(frame).map_err(|e| io::Error::other(e.to_string()))?;
    let md = render_markdown(frame, lang);

    fs::write(&json_path, json)?;
    fs::write(&md_path, md)?;
    Ok(vec![json_path, md_path])
}

fn resolve_export_dir(out_dir: Option<&Path>) -> PathBuf {
    if let Some(p) = out_dir {
        if p.extension().is_some() {
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    return parent.to_path_buf();
                }
            }
        }
        return p.to_path_buf();
    }
    if let Ok(cwd) = std::env::current_dir() {
        return cwd;
    }
    PathBuf::from(".")
}

fn timestamp_slug(now: SystemTime) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day, hour, min, sec) = unix_secs_to_utc_ymdhms(secs);
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{min:02}-{sec:02}")
}

/// Civil calendar conversion (Howard Hinnant's algorithm) with zero external date crate.
fn unix_secs_to_utc_ymdhms(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3600) as u32;
    let min = ((rem % 3600) / 60) as u32;
    let sec = (rem % 60) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32, hour, min, sec)
}

fn verdict_label(v: EffectiveVerdict, lang: Lang) -> &'static str {
    match (v, lang) {
        (EffectiveVerdict::Pending, Lang::Fr) => "EN ATTENTE",
        (EffectiveVerdict::Pending, Lang::En) => "PENDING",
        (EffectiveVerdict::Ok, _) => "OK",
        (EffectiveVerdict::Partial, Lang::Fr) => "PARTIEL",
        (EffectiveVerdict::Partial, Lang::En) => "PARTIAL",
        (EffectiveVerdict::Watch, Lang::Fr) => "ATTENTION",
        (EffectiveVerdict::Watch, Lang::En) => "WATCH",
        (EffectiveVerdict::Critical, Lang::Fr) => "CRITIQUE",
        (EffectiveVerdict::Critical, Lang::En) => "CRITICAL",
    }
}

fn format_bool_opt(v: Option<bool>, lang: Lang) -> &'static str {
    match (v, lang) {
        (Some(true), Lang::Fr) => "Active",
        (Some(false), Lang::Fr) => "Inactive",
        (None, Lang::Fr) => "Non disponible",
        (Some(true), Lang::En) => "Enabled",
        (Some(false), Lang::En) => "Disabled",
        (None, Lang::En) => "Unavailable",
    }
}

fn format_timer_opt(us: Option<f64>, lang: Lang) -> String {
    match (us, lang) {
        (Some(v), Lang::Fr) => format!("{:.3} ms ({:.0} µs)", v / 1000.0, v),
        (Some(v), Lang::En) => format!("{:.3} ms ({:.0} us)", v / 1000.0, v),
        (None, Lang::Fr) => "Non disponible".to_string(),
        (None, Lang::En) => "Unavailable".to_string(),
    }
}

fn bytes_to_mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Phase, SelfOverhead};
    use etw_dpc::{DpcAggregator, EtwIntegrity};
    use std::sync::Arc;

    fn sample_frame(events_lost: u64) -> LiveFrame {
        let mut agg = DpcAggregator::bounded(30);
        for i in 0..200 {
            agg.record_with_cpu(
                Some("nvlddmkm.sys"),
                PerfEventKind::Dpc,
                25.0 + (i as f64) * 0.5,
                (i as f64) * 0.1,
                Some(2),
            );
        }
        agg.record_with_cpu(
            Some("nvlddmkm.sys"),
            PerfEventKind::Dpc,
            742.0,
            21.0,
            Some(4),
        );
        agg.record_with_cpu(Some("dxgkrnl.sys"), PerfEventKind::Isr, 61.0, 22.0, Some(1));
        let mut trace = agg.snapshot(false, 30.0, None);
        trace.integrity = EtwIntegrity {
            events_lost,
            buffers_lost: 0,
            buffers_written: 120,
            number_of_buffers: 16,
            free_buffers: 14,
        };
        LiveFrame {
            seq: 10,
            epoch: 0,
            phase: Phase::Finished,
            failure_kind: None,
            started_at: UNIX_EPOCH,
            trace,
            overhead: SelfOverhead {
                cpu_pct: 0.32,
                private_bytes: 6 * 1024 * 1024,
            },
            context: Arc::new(SystemContext {
                cpu: "AMD Ryzen 7 9800X3D".to_string(),
                physical_cores: Some(8),
                logical_cpus: 16,
                windows: "Windows 11 Pro 24H2 (build 26100)".to_string(),
                power_plan: Some("Balanced".to_string()),
                timer_resolution_us: Some(1000.0),
                vbs: Some(true),
                hvci: Some(false),
                is_admin: true,
            }),
        }
    }

    #[test]
    fn json_csv_and_markdown_reports_render_cleanly() {
        let frame = sample_frame(0);

        let json = render_json(&frame).expect("json report");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed["tool"], "latence-pilote");
        assert_eq!(parsed["effectiveVerdict"], "watch");
        assert_eq!(parsed["drivers"][0]["driverName"], "nvlddmkm.sys");
        assert_eq!(parsed["recentSpikes"].as_array().unwrap().len(), 1);

        let csv = render_csv(&frame);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("driver,category,dpc_count"));
        assert!(lines[1].starts_with("nvlddmkm.sys,gpu,201,0,"));

        let md_fr = render_markdown(&frame, Lang::Fr);
        assert!(md_fr.contains("ATTENTION"));
        assert!(md_fr.contains("nvlddmkm.sys"));
        assert!(md_fr.contains("1.000 ms"));

        let md_en = render_markdown(&frame, Lang::En);
        assert!(md_en.contains("WATCH"));
        assert!(md_en.contains("nvlddmkm.sys"));
    }

    #[test]
    fn markdown_flags_incomplete_capture_when_events_lost() {
        let frame = sample_frame(42);
        let md = render_markdown(&frame, Lang::Fr);
        assert!(md.contains("Capture incomplète"));
        assert!(md.contains("42 événements perdus"));
    }

    #[test]
    fn unix_timestamp_conversion_is_accurate() {
        assert_eq!(unix_secs_to_utc_ymdhms(0), (1970, 1, 1, 0, 0, 0));
        // 2026-12-23 00:00:00 UTC
        assert_eq!(
            unix_secs_to_utc_ymdhms(1_797_984_000),
            (2026, 12, 23, 0, 0, 0)
        );
    }
}
