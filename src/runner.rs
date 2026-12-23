//! Background ETW trace orchestration, Ctrl+C / console-close handling, and `Engine` implementation.

use crate::cli::Cli;
use crate::model::{
    Command, Engine, FailureKind, LiveFrame, Notice, Phase, SelfOverhead, SystemContext,
};
use crate::report;
use crate::sysinfo::{self, OverheadSampler};
use etw_dpc::{DpcError, DpcTracer, TraceConfig, TraceSnapshot};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

static GLOBAL_STOP: OnceLock<Arc<AtomicBool>> = OnceLock::new();

/// Returns the process-wide Ctrl+C / console-close cancellation flag.
pub fn global_stop_flag() -> Arc<AtomicBool> {
    Arc::clone(GLOBAL_STOP.get_or_init(|| Arc::new(AtomicBool::new(false))))
}

/// Installs a Windows console control handler (`CTRL_C_EVENT`, `CTRL_BREAK_EVENT`,
/// `CTRL_CLOSE_EVENT`) that sets [`global_stop_flag`] for clean ETW teardown.
pub fn install_ctrl_handler() {
    let _ = global_stop_flag();
    #[cfg(target_os = "windows")]
    {
        win_ctrl::install();
    }
}

/// Builds an [`etw_dpc::TraceConfig`] from CLI flags.
pub fn build_trace_config(
    cli: &Cli,
    duration: Option<Duration>,
    publish_interval: Duration,
) -> TraceConfig {
    let pid = std::process::id();
    TraceConfig {
        session_name: format!("latence-pilote-{pid}"),
        session_guid: etw_dpc::DEFAULT_SESSION_GUID_U128
            ^ (u128::from(pid) << 32)
            ^ u128::from(pid),
        duration,
        buffer_size_kb: cli.buffer_kb,
        min_buffers: cli.min_buffers,
        max_buffers: cli.max_buffers,
        publish_interval,
        ..TraceConfig::default()
    }
}

/// Runs a bounded headless capture (no TUI), returning the final immutable [`LiveFrame`].
pub fn run_headless(cli: &Cli) -> Result<Arc<LiveFrame>, DpcError> {
    let stop = global_stop_flag();
    let context = Arc::new(sysinfo::detect_system_context());
    let duration = Duration::from_secs(cli.duration.unwrap_or(30));
    let config = build_trace_config(cli, Some(duration), Duration::from_millis(500));
    let started_at = SystemTime::now();

    let tracer = DpcTracer::start(config)?;
    let mut sampler = OverheadSampler::new();
    let mut cpu_sum = 0.0f32;
    let mut cpu_samples = 0u32;
    let mut peak_private_bytes = 0u64;

    while tracer.is_running() && !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(200));
        let ov = sampler.sample();
        cpu_sum += ov.cpu_pct;
        cpu_samples += 1;
        peak_private_bytes = peak_private_bytes.max(ov.private_bytes);
    }

    let trace = if stop.load(Ordering::Acquire) {
        tracer.stop()
    } else {
        tracer.wait()?
    };
    let final_ov = sampler.sample();
    cpu_sum += final_ov.cpu_pct;
    cpu_samples += 1;
    peak_private_bytes = peak_private_bytes.max(final_ov.private_bytes);
    let last_overhead = SelfOverhead {
        cpu_pct: ((cpu_sum / cpu_samples as f32) * 100.0).round() / 100.0,
        private_bytes: peak_private_bytes,
    };

    Ok(Arc::new(LiveFrame {
        seq: 1,
        epoch: 0,
        phase: Phase::Finished,
        failure_kind: None,
        started_at,
        trace,
        overhead: last_overhead,
        context,
    }))
}

/// Background runner implementing [`Engine`] for the interactive TUI.
pub struct LiveRunner {
    latest: Arc<Mutex<Arc<LiveFrame>>>,
    cmd_tx: mpsc::Sender<Command>,
    notice_rx: Mutex<mpsc::Receiver<Notice>>,
    worker: Option<JoinHandle<()>>,
}

impl LiveRunner {
    /// Spawns the background capture coordinator thread.
    pub fn spawn(cli: &Cli) -> Self {
        let context = Arc::new(sysinfo::detect_system_context());
        let initial = Arc::new(LiveFrame {
            seq: 0,
            epoch: 0,
            phase: Phase::Starting,
            failure_kind: None,
            started_at: SystemTime::now(),
            trace: TraceSnapshot::default(),
            overhead: SelfOverhead::default(),
            context: Arc::clone(&context),
        });
        let latest = Arc::new(Mutex::new(initial));
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let (notice_tx, notice_rx) = mpsc::channel::<Notice>();

        let latest_worker = Arc::clone(&latest);
        let cli_clone = cli.clone();
        let out_dir = cli.out.clone();

        let worker = thread::Builder::new()
            .name("latence-pilote-runner".to_string())
            .spawn(move || {
                runner_loop(
                    cli_clone,
                    out_dir,
                    context,
                    latest_worker,
                    cmd_rx,
                    notice_tx,
                );
            })
            .expect("failed to spawn runner thread");

        Self {
            latest,
            cmd_tx,
            notice_rx: Mutex::new(notice_rx),
            worker: Some(worker),
        }
    }
}

impl Engine for LiveRunner {
    fn latest(&self) -> Arc<LiveFrame> {
        self.latest
            .lock()
            .map(|g| Arc::clone(&*g))
            .expect("latest mutex poisoned")
    }

    fn try_notice(&self) -> Option<Notice> {
        self.notice_rx.lock().ok()?.try_recv().ok()
    }

    fn send(&self, command: Command) {
        let _ = self.cmd_tx.send(command);
    }
}

impl Drop for LiveRunner {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(Command::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn start_tracer_for_ui(cli: &Cli) -> Result<DpcTracer, DpcError> {
    let duration = cli.duration.map(Duration::from_secs);
    let config = build_trace_config(cli, duration, Duration::from_millis(250));
    DpcTracer::start(config)
}

fn runner_loop(
    cli: Cli,
    out_dir: Option<PathBuf>,
    context: Arc<SystemContext>,
    latest: Arc<Mutex<Arc<LiveFrame>>>,
    cmd_rx: mpsc::Receiver<Command>,
    notice_tx: mpsc::Sender<Notice>,
) {
    let global_stop = global_stop_flag();
    let mut seq: u64 = 0;
    let mut epoch: u32 = 0;
    let mut started_at = SystemTime::now();
    let mut sampler = OverheadSampler::new();
    let mut last_overhead = SelfOverhead::default();
    let mut tick: u32 = 0;

    let mut tracer: Option<DpcTracer> = None;
    let mut phase: Phase;
    let mut failure_kind: Option<FailureKind> = None;
    let mut last_trace = TraceSnapshot::default();

    let publish = |seq: &mut u64,
                   epoch: u32,
                   phase: Phase,
                   failure_kind: Option<FailureKind>,
                   started_at: SystemTime,
                   trace: TraceSnapshot,
                   overhead: SelfOverhead| {
        *seq = seq.saturating_add(1);
        let frame = Arc::new(LiveFrame {
            seq: *seq,
            epoch,
            phase,
            failure_kind,
            started_at,
            trace,
            overhead,
            context: Arc::clone(&context),
        });
        if let Ok(mut guard) = latest.lock() {
            *guard = frame;
        }
    };

    match start_tracer_for_ui(&cli) {
        Ok(t) => {
            phase = Phase::Capturing;
            last_trace = t.snapshot();
            tracer = Some(t);
        }
        Err(err) => {
            phase = Phase::Failed;
            failure_kind = Some(FailureKind::from_dpc_error(&err));
            last_trace.error = Some(err.to_string());
        }
    }
    publish(
        &mut seq,
        epoch,
        phase,
        failure_kind,
        started_at,
        last_trace.clone(),
        last_overhead,
    );

    loop {
        if global_stop.load(Ordering::Acquire) {
            if let Some(t) = tracer.take() {
                let _ = t.stop();
            }
            break;
        }

        match cmd_rx.recv_timeout(Duration::from_millis(125)) {
            Ok(Command::Shutdown) => {
                if let Some(t) = tracer.take() {
                    let _ = t.stop();
                }
                break;
            }
            Ok(Command::Reset) => {
                if let Some(t) = tracer.as_ref() {
                    t.reset_stats();
                    epoch = epoch.saturating_add(1);
                    started_at = SystemTime::now();
                    last_trace = t.snapshot();
                    publish(
                        &mut seq,
                        epoch,
                        phase,
                        None,
                        started_at,
                        last_trace.clone(),
                        last_overhead,
                    );
                    let _ = notice_tx.send(Notice::Done);
                } else {
                    let _ = notice_tx.send(Notice::Failed("No active trace to reset".to_string()));
                }
            }
            Ok(Command::Restart) => {
                if let Some(t) = tracer.take() {
                    let _ = t.stop();
                }
                epoch = epoch.saturating_add(1);
                started_at = SystemTime::now();
                failure_kind = None;
                last_trace = TraceSnapshot::default();
                match start_tracer_for_ui(&cli) {
                    Ok(t) => {
                        phase = Phase::Capturing;
                        last_trace = t.snapshot();
                        tracer = Some(t);
                        let _ = notice_tx.send(Notice::Done);
                    }
                    Err(err) => {
                        phase = Phase::Failed;
                        failure_kind = Some(FailureKind::from_dpc_error(&err));
                        last_trace.error = Some(err.to_string());
                        let _ = notice_tx.send(Notice::Failed(err.to_string()));
                    }
                }
                publish(
                    &mut seq,
                    epoch,
                    phase,
                    failure_kind,
                    started_at,
                    last_trace.clone(),
                    last_overhead,
                );
            }
            Ok(Command::Export(frame, export_lang)) => {
                match report::write_export_bundle(&frame, export_lang, out_dir.as_deref()) {
                    Ok(paths) => {
                        let _ = notice_tx.send(Notice::Exported(paths));
                    }
                    Err(err) => {
                        let _ = notice_tx.send(Notice::Failed(err.to_string()));
                    }
                }
            }
            Ok(Command::CopyMarkdown(frame, copy_lang)) => {
                let md = report::render_markdown(&frame, copy_lang);
                match sysinfo::copy_to_clipboard(&md) {
                    Ok(()) => {
                        let _ = notice_tx.send(Notice::Copied);
                    }
                    Err(err) => {
                        let _ = notice_tx.send(Notice::Failed(err));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(t) = tracer.take() {
                    let _ = t.stop();
                }
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        tick = tick.wrapping_add(1);
        if tick.is_multiple_of(4) {
            last_overhead = sampler.sample();
        }

        if let Some(active) = tracer.as_ref() {
            if active.is_running() {
                let snap = active.snapshot();
                last_trace = snap.clone();
                publish(
                    &mut seq,
                    epoch,
                    Phase::Capturing,
                    None,
                    started_at,
                    snap,
                    last_overhead,
                );
            } else if let Some(finished_tracer) = tracer.take() {
                match finished_tracer.wait() {
                    Ok(snap) => {
                        phase = Phase::Finished;
                        last_trace = snap.clone();
                        publish(
                            &mut seq,
                            epoch,
                            phase,
                            None,
                            started_at,
                            snap,
                            last_overhead,
                        );
                    }
                    Err(err) => {
                        phase = Phase::Failed;
                        let err_kind = Some(FailureKind::from_dpc_error(&err));
                        last_trace.running = false;
                        last_trace.error = Some(err.to_string());
                        publish(
                            &mut seq,
                            epoch,
                            phase,
                            err_kind,
                            started_at,
                            last_trace.clone(),
                            last_overhead,
                        );
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod win_ctrl {
    use super::global_stop_flag;
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::Console::{
        SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT,
    };

    unsafe extern "system" fn handler(ctrl_type: u32) -> BOOL {
        match ctrl_type {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => {
                global_stop_flag().store(true, Ordering::SeqCst);
                BOOL(1)
            }
            CTRL_CLOSE_EVENT => {
                global_stop_flag().store(true, Ordering::SeqCst);
                // Windows kills the process as soon as this handler returns, which would orphan
                // the ETW session. Hold it (below the 5 s system limit) while `main` tears down.
                std::thread::sleep(std::time::Duration::from_millis(4_500));
                BOOL(1)
            }
            _ => BOOL(0),
        }
    }

    pub(super) fn install() {
        // SAFETY: `handler` is a valid extern "system" console control callback.
        unsafe {
            let _ = SetConsoleCtrlHandler(Some(handler), true);
        }
    }
}
