//! Shared immutable data model between the ETW runner, reporters, and interactive UI.

use etw_dpc::{DpcError, TraceSnapshot, TraceVerdict};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

/// Lifecycle phase of a capture session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Starting,
    Capturing,
    Finished,
    Failed,
}

/// Structured failure cause for actionable CLI/TUI error guidance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    AccessDenied,
    SystemLoggerSlotsExhausted,
    HealthAbort,
    UnsupportedPlatform,
    Other,
}

impl FailureKind {
    pub fn from_dpc_error(err: &DpcError) -> Self {
        match err {
            DpcError::AccessDenied { .. } => Self::AccessDenied,
            DpcError::SystemLoggerSlotsExhausted { .. } => Self::SystemLoggerSlotsExhausted,
            DpcError::HealthAbort(_) => Self::HealthAbort,
            DpcError::UnsupportedPlatform => Self::UnsupportedPlatform,
            _ => Self::Other,
        }
    }
}

/// Effective diagnostic verdict accounting for ETW capture integrity.
///
/// When `events_lost > 0` or `buffers_lost > 0`, `Clean` is disallowed and downgraded
/// to `Partial` so truncated traces are never reported as clean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectiveVerdict {
    Pending,
    Ok,
    Partial,
    Watch,
    Critical,
}

/// Computes the integrity-aware verdict from a [`TraceSnapshot`].
pub fn effective_verdict(trace: &TraceSnapshot) -> EffectiveVerdict {
    match trace.verdict {
        TraceVerdict::Pending => EffectiveVerdict::Pending,
        TraceVerdict::Clean => {
            if trace.integrity.is_lossless() {
                EffectiveVerdict::Ok
            } else {
                EffectiveVerdict::Partial
            }
        }
        TraceVerdict::Watch => EffectiveVerdict::Watch,
        TraceVerdict::High => EffectiveVerdict::Critical,
    }
}

/// Measured CPU and private memory overhead of the `latence-pilote` process itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfOverhead {
    /// Process CPU utilization as percentage of one logical core (`0.0..=100.0 * cores`).
    pub cpu_pct: f32,
    /// Process private working-set / commit bytes (`PrivateUsage`).
    pub private_bytes: u64,
}

/// Read-only Windows host context relevant to kernel DPC/ISR latency.
///
/// Deliberately excludes machine hostname and username for safe sharing.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemContext {
    pub cpu: String,
    pub physical_cores: Option<u16>,
    pub logical_cpus: u16,
    pub windows: String,
    pub power_plan: Option<String>,
    pub timer_resolution_us: Option<f64>,
    pub vbs: Option<bool>,
    pub hvci: Option<bool>,
    pub is_admin: bool,
}

/// Immutable, self-consistent snapshot consumed by both `src/ui/` and `src/report.rs`.
#[derive(Clone, Debug)]
pub struct LiveFrame {
    /// Monotonically increasing publication counter (`+1` on every update).
    pub seq: u64,
    /// Monotonically increasing counter incremented on every `reset_stats()`.
    pub epoch: u32,
    pub phase: Phase,
    pub failure_kind: Option<FailureKind>,
    pub started_at: SystemTime,
    pub trace: TraceSnapshot,
    pub overhead: SelfOverhead,
    pub context: Arc<SystemContext>,
}

impl LiveFrame {
    /// Computes the percentage of total machine CPU time consumed by `exec_us`
    /// over the current trace duration across all logical CPUs.
    pub fn driver_cpu_pct(&self, exec_us: f64) -> f64 {
        let elapsed_us = self.trace.elapsed_secs * 1_000_000.0;
        let cpus = f64::from(self.context.logical_cpus.max(1));
        let total_capacity_us = elapsed_us * cpus;
        if total_capacity_us <= 0.0 || !exec_us.is_finite() || exec_us <= 0.0 {
            return 0.0;
        }
        (exec_us / total_capacity_us) * 100.0
    }
}

/// Commands dispatched from the interactive UI to the background runner.
pub enum Command {
    Reset,
    Restart,
    Export(Arc<LiveFrame>, Lang),
    CopyMarkdown(Arc<LiveFrame>, Lang),
    Shutdown,
}

/// Asynchronous acknowledgement returned by the runner for UI commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Exported(Vec<PathBuf>),
    Copied,
    Done,
    Failed(String),
}

/// Decoupled interface between `src/runner.rs` and `src/ui/`.
pub trait Engine {
    fn latest(&self) -> Arc<LiveFrame>;
    fn try_notice(&self) -> Option<Notice>;
    fn send(&self, command: Command);
}

/// Display language for CLI summaries, Markdown reports, and interactive TUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

/// Terminal color capability policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    TrueColor,
    Ansi256,
    Ansi16,
    Never,
}

/// Interactive TUI color theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeName {
    Dark,
    Light,
}

#[cfg(test)]
mod tests {
    use super::*;
    use etw_dpc::EtwIntegrity;

    #[test]
    fn clean_verdict_downgrades_to_partial_when_etw_drops_events() {
        let mut snap = TraceSnapshot {
            verdict: TraceVerdict::Clean,
            integrity: EtwIntegrity::default(),
            ..TraceSnapshot::default()
        };
        assert_eq!(effective_verdict(&snap), EffectiveVerdict::Ok);

        snap.integrity.events_lost = 1;
        assert_eq!(effective_verdict(&snap), EffectiveVerdict::Partial);

        snap.verdict = TraceVerdict::Watch;
        assert_eq!(effective_verdict(&snap), EffectiveVerdict::Watch);

        snap.verdict = TraceVerdict::High;
        assert_eq!(effective_verdict(&snap), EffectiveVerdict::Critical);
    }

    #[test]
    fn driver_cpu_pct_scales_by_elapsed_and_logical_cpus() {
        let frame = LiveFrame {
            seq: 1,
            epoch: 0,
            phase: Phase::Capturing,
            failure_kind: None,
            started_at: SystemTime::UNIX_EPOCH,
            trace: TraceSnapshot {
                elapsed_secs: 10.0,
                ..TraceSnapshot::default()
            },
            overhead: SelfOverhead::default(),
            context: Arc::new(SystemContext {
                logical_cpus: 8,
                ..SystemContext::default()
            }),
        };
        // 80_000 us out of 80_000_000 total core-us = 0.1%
        let pct = frame.driver_cpu_pct(80_000.0);
        assert!((pct - 0.1).abs() < 1e-6, "pct={pct}");
    }
}
