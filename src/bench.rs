//! Reproducible self-benchmark mode (`--bench`) measuring tool CPU/RAM overhead and ETW integrity.

use crate::cli::Cli;
use crate::model::{effective_verdict, EffectiveVerdict, SystemContext};
use crate::runner::{build_trace_config, global_stop_flag};
use crate::sysinfo::{self, OverheadSampler};
use etw_dpc::{DpcError, DpcTracer, EtwIntegrity};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchResult {
    pub tool: &'static str,
    pub version: &'static str,
    pub duration_secs: f64,
    pub buffer_kb: u32,
    pub min_buffers: u32,
    pub max_buffers: u32,
    pub total_events: u64,
    pub events_per_sec: f64,
    pub highest_dpc_us: f64,
    pub highest_isr_us: f64,
    pub p50_dpc_us: f64,
    pub p95_dpc_us: f64,
    pub p99_dpc_us: f64,
    pub p999_dpc_us: f64,
    pub effective_verdict: EffectiveVerdict,
    pub integrity: EtwIntegrity,
    pub cpu_pct_avg: f32,
    pub cpu_pct_max: f32,
    pub private_ram_mib_avg: f64,
    pub private_ram_mib_max: f64,
    pub system_context: SystemContext,
}

/// Runs a headless self-benchmark capture and samples process CPU and private RAM every 500 ms.
pub fn run_self_benchmark(cli: &Cli) -> Result<BenchResult, DpcError> {
    let stop = global_stop_flag();
    let context = Arc::new(sysinfo::detect_system_context());
    let duration = Duration::from_secs(cli.duration.unwrap_or(30));
    let config = build_trace_config(cli, Some(duration), Duration::from_millis(500));

    let tracer = DpcTracer::start(config)?;
    let mut sampler = OverheadSampler::new();
    let mut cpu_samples: Vec<f32> = Vec::new();
    let mut ram_samples: Vec<u64> = Vec::new();

    while tracer.is_running() && !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(500));
        let ov = sampler.sample();
        cpu_samples.push(ov.cpu_pct);
        ram_samples.push(ov.private_bytes);
    }

    let snap = if stop.load(Ordering::Acquire) {
        tracer.stop()
    } else {
        tracer.wait()?
    };

    let cpu_pct_avg = if cpu_samples.is_empty() {
        0.0
    } else {
        cpu_samples.iter().copied().sum::<f32>() / cpu_samples.len() as f32
    };
    let cpu_pct_max = cpu_samples.iter().copied().fold(0.0f32, f32::max);
    let ram_avg_bytes = if ram_samples.is_empty() {
        0.0
    } else {
        ram_samples.iter().map(|&b| b as f64).sum::<f64>() / ram_samples.len() as f64
    };
    let ram_max_bytes = ram_samples.iter().copied().max().unwrap_or(0) as f64;
    let total_events = snap.total_dpc_events.saturating_add(snap.total_isr_events);
    let events_per_sec = if snap.elapsed_secs > 0.0 {
        total_events as f64 / snap.elapsed_secs
    } else {
        0.0
    };

    Ok(BenchResult {
        tool: "latence-pilote",
        version: env!("CARGO_PKG_VERSION"),
        duration_secs: snap.elapsed_secs,
        buffer_kb: cli.buffer_kb,
        min_buffers: cli.min_buffers,
        max_buffers: cli.max_buffers,
        total_events,
        events_per_sec: (events_per_sec * 10.0).round() / 10.0,
        highest_dpc_us: snap.highest_dpc_us,
        highest_isr_us: snap.highest_isr_us,
        p50_dpc_us: snap.p50_dpc_us,
        p95_dpc_us: snap.p95_dpc_us,
        p99_dpc_us: snap.p99_dpc_us,
        p999_dpc_us: snap.p999_dpc_us,
        effective_verdict: effective_verdict(&snap),
        integrity: snap.integrity,
        cpu_pct_avg: (cpu_pct_avg * 100.0).round() / 100.0,
        cpu_pct_max: (cpu_pct_max * 100.0).round() / 100.0,
        private_ram_mib_avg: ((ram_avg_bytes / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
        private_ram_mib_max: ((ram_max_bytes / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
        system_context: (*context).clone(),
    })
}
