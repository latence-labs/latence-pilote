//! Deterministic fixtures shared by the UI tests.

use super::app::App;
use super::theme::{Depth, Theme};
use super::{view, UiConfig};
use crate::model::{
    ColorMode, Command, Engine, FailureKind, Lang, LiveFrame, Notice, Phase, SelfOverhead,
    SystemContext, ThemeName,
};
use etw_dpc::{DpcAggregator, DriverStats, PerfEventKind, TraceSnapshot};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Statistics of one driver measured `count` times at exactly `us`.
pub fn driver(name: &str, count: u64, us: f64) -> DriverStats {
    let mut agg = DpcAggregator::continuous();
    for _ in 0..count {
        agg.record(Some(name), PerfEventKind::Dpc, us, 0.0);
    }
    agg.snapshot(true, 1.0, None).drivers.remove(0)
}

/// Sixty seconds of synthetic activity over several drivers, with DPC and ISR spikes.
pub fn trace() -> TraceSnapshot {
    static TRACE: OnceLock<TraceSnapshot> = OnceLock::new();
    TRACE.get_or_init(build_trace).clone()
}

fn build_trace() -> TraceSnapshot {
    let mut agg = DpcAggregator::continuous();
    let mut seed: u32 = 7;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 16) / 65_536.0
    };
    // Name, kind, samples per second, base duration, spread.
    let sources = [
        ("nvlddmkm.sys", PerfEventKind::Dpc, 220, 9.0, 60.0),
        ("nvlddmkm.sys", PerfEventKind::Isr, 60, 3.0, 9.0),
        ("ndis.sys", PerfEventKind::Dpc, 40, 4.0, 30.0),
        ("dxgkrnl.sys", PerfEventKind::Dpc, 30, 2.0, 25.0),
        ("usbxhci.sys", PerfEventKind::Dpc, 25, 3.0, 14.0),
        ("hdaudbus.sys", PerfEventKind::Isr, 20, 2.0, 6.0),
        ("storport.sys", PerfEventKind::Dpc, 5, 6.0, 40.0),
        ("wdf01000.sys", PerfEventKind::Dpc, 4, 5.0, 20.0),
        ("ntoskrnl.exe", PerfEventKind::Dpc, 50, 1.0, 5.0),
    ];
    for sec in 0..60u32 {
        for (name, kind, per_sec, base, spread) in sources {
            for i in 0..per_sec {
                let at = f64::from(sec) + f64::from(i) / f64::from(per_sec);
                let us = base + spread * noise().powi(6);
                agg.record_with_cpu(Some(name), kind, us, at, Some((i % 16) as u16));
            }
        }
        if sec % 13 == 5 {
            let us = 520.0 + f64::from(sec) * 14.0;
            let at = f64::from(sec) + 0.4;
            agg.record_with_cpu(Some("nvlddmkm.sys"), PerfEventKind::Dpc, us, at, Some(0));
        }
    }
    agg.record_with_cpu(Some("vendor.sys"), PerfEventKind::Dpc, 88.0, 59.0, None);
    agg.record_with_cpu(
        Some("hdaudbus.sys"),
        PerfEventKind::Isr,
        612.0,
        59.5,
        Some(4),
    );
    let mut trace = agg.snapshot(true, 60.0, None);
    trace.integrity.buffers_written = 184;
    trace.integrity.number_of_buffers = 8;
    trace.integrity.free_buffers = 6;
    trace
}

pub fn frame() -> LiveFrame {
    LiveFrame {
        seq: 1,
        epoch: 0,
        phase: Phase::Capturing,
        failure_kind: None,
        started_at: UNIX_EPOCH + Duration::from_secs(14 * 3600),
        trace: trace(),
        overhead: SelfOverhead {
            cpu_pct: 0.31,
            private_bytes: 12 * 1024 * 1024,
        },
        context: Arc::new(SystemContext {
            cpu: "Example 8-Core Processor".into(),
            physical_cores: Some(8),
            logical_cpus: 16,
            windows: "Windows 11 (build 26100)".into(),
            power_plan: Some("Balanced".into()),
            timer_resolution_us: Some(1000.0),
            vbs: Some(true),
            hvci: None,
            is_admin: true,
        }),
    }
}

pub fn failed(kind: FailureKind) -> LiveFrame {
    LiveFrame {
        phase: Phase::Failed,
        failure_kind: Some(kind),
        trace: TraceSnapshot {
            error: Some("simulated failure (code 5)".into()),
            ..TraceSnapshot::default()
        },
        ..frame()
    }
}

/// Engine double: serves a fixed frame, records commands, and replays queued notices.
pub struct FakeEngine {
    pub latest: RefCell<Arc<LiveFrame>>,
    pub sent: RefCell<Vec<&'static str>>,
    pub exported_seq: RefCell<Option<u64>>,
    pub notices: RefCell<VecDeque<Notice>>,
}

impl FakeEngine {
    pub fn new(frame: LiveFrame) -> Self {
        Self {
            latest: RefCell::new(Arc::new(frame)),
            sent: RefCell::default(),
            exported_seq: RefCell::default(),
            notices: RefCell::default(),
        }
    }
}

impl Engine for FakeEngine {
    fn latest(&self) -> Arc<LiveFrame> {
        Arc::clone(&self.latest.borrow())
    }

    fn try_notice(&self) -> Option<Notice> {
        self.notices.borrow_mut().pop_front()
    }

    fn send(&self, command: Command) {
        let (name, notice) = match command {
            Command::Reset => ("reset", Notice::Done),
            Command::Restart => ("restart", Notice::Done),
            Command::Export(frame, _) => {
                *self.exported_seq.borrow_mut() = Some(frame.seq);
                ("export", Notice::Exported(vec!["out/report.json".into()]))
            }
            Command::CopyMarkdown(_, _) => ("copy", Notice::Copied),
            Command::Shutdown => ("shutdown", Notice::Done),
        };
        self.sent.borrow_mut().push(name);
        self.notices.borrow_mut().push_back(notice);
    }
}

pub fn app_with(frame: LiveFrame, lang: Lang, depth: Depth, ascii: bool) -> App {
    let config = UiConfig {
        lang,
        color: ColorMode::Auto,
        theme: ThemeName::Dark,
        ascii,
        quiet: false,
    };
    let theme = Theme::new(config.theme, depth, ascii);
    App::new(config, theme, 0, Arc::new(frame))
}

pub fn app() -> App {
    app_with(frame(), Lang::En, Depth::TrueColor, false)
}

pub fn press(app: &mut App, code: KeyCode) -> super::Effect {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE), Instant::now())
}

pub fn type_keys(app: &mut App, keys: &str) {
    for c in keys.chars() {
        press(app, KeyCode::Char(c));
    }
}

pub fn render(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| view::draw(frame, app))
        .expect("draw succeeds");
    terminal.backend().buffer().clone()
}

/// Buffer content as text, one line per row.
pub fn text(buf: &Buffer) -> String {
    buf.content
        .chunks(buf.area.width as usize)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
