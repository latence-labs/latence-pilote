//! UI state and keyboard handling. Contains no terminal I/O, so every rule is unit-tested.

use super::format::{self, Percentile};
use super::i18n::{self, fill, strings, Strings};
use super::notes_fr;
use super::theme::Theme;
use super::UiConfig;
use crate::model::{Command, Lang, LiveFrame, Notice, Phase};
use etw_dpc::{DriverStats, HistogramBucket, PerfEventKind, SpikeRecord, TraceSnapshot};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::Rect;
use std::cmp::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOAST_LIFETIME: Duration = Duration::from_secs(4);
/// How long the UI polls quickly for the acknowledgement of a command.
const NOTICE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_FILTER_CHARS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Live,
    Distribution,
    Spikes,
    System,
}

impl View {
    pub const ALL: [Self; 4] = [Self::Live, Self::Distribution, Self::Spikes, Self::System];

    pub fn title(self, s: &Strings) -> &'static str {
        match self {
            Self::Live => s.view_live,
            Self::Distribution => s.view_distribution,
            Self::Spikes => s.view_spikes,
            Self::System => s.view_system,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    fn cycle(self, step: usize) -> Self {
        Self::ALL[(self.index() + step) % Self::ALL.len()]
    }
}

/// Responsive layout tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    TooSmall,
    Mini,
    Normal,
    Large,
}

impl Tier {
    pub const fn of(area: Rect) -> Self {
        match (area.width, area.height) {
            (w, h) if w < 40 || h < 10 => Self::TooSmall,
            (w, h) if w >= 110 && h >= 30 => Self::Large,
            (w, h) if w >= 80 && h >= 24 => Self::Normal,
            _ => Self::Mini,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Dpc,
    Isr,
}

impl Metric {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dpc => "DPC",
            Self::Isr => "ISR",
        }
    }

    pub const fn from_kind(kind: PerfEventKind) -> Self {
        match kind {
            PerfEventKind::Dpc => Self::Dpc,
            PerfEventKind::Isr => Self::Isr,
        }
    }
}

/// Uniform view of the DPC or ISR statistics of one driver or of the whole trace.
#[derive(Clone, Copy, Debug)]
pub struct Series<'a> {
    pub count: u64,
    pub mean: f64,
    pub max: f64,
    pub over_watch: u64,
    pub over_critical: u64,
    pub histogram: &'a [HistogramBucket],
    percentiles: [f64; 4],
}

impl<'a> Series<'a> {
    pub fn of_driver(d: &'a DriverStats, metric: Metric) -> Self {
        match metric {
            Metric::Dpc => Self {
                count: d.dpc_count,
                mean: d.avg_dpc_us,
                max: d.max_dpc_us,
                over_watch: d.dpc_over_500us,
                over_critical: d.dpc_over_1000us,
                histogram: &d.dpc_histogram,
                percentiles: [d.p50_dpc_us, d.p95_dpc_us, d.p99_dpc_us, d.p999_dpc_us],
            },
            Metric::Isr => Self {
                count: d.isr_count,
                mean: d.avg_isr_us,
                max: d.max_isr_us,
                over_watch: d.isr_over_500us,
                over_critical: d.isr_over_1000us,
                histogram: &d.isr_histogram,
                percentiles: [d.p50_isr_us, d.p95_isr_us, d.p99_isr_us, d.p999_isr_us],
            },
        }
    }

    pub fn of_trace(t: &'a TraceSnapshot, metric: Metric) -> Self {
        let sum = |f: fn(&Series<'_>) -> f64| -> f64 {
            t.drivers
                .iter()
                .map(|d| f(&Series::of_driver(d, metric)))
                .sum()
        };
        let (count, max, histogram, percentiles) = match metric {
            Metric::Dpc => (
                t.total_dpc_events,
                t.highest_dpc_us,
                &t.dpc_histogram,
                [t.p50_dpc_us, t.p95_dpc_us, t.p99_dpc_us, t.p999_dpc_us],
            ),
            Metric::Isr => (
                t.total_isr_events,
                t.highest_isr_us,
                &t.isr_histogram,
                [t.p50_isr_us, t.p95_isr_us, t.p99_isr_us, t.p999_isr_us],
            ),
        };
        Self {
            count,
            mean: sum(|s| s.mean * s.count as f64) / count.max(1) as f64,
            max,
            over_watch: sum(|s| s.over_watch as f64) as u64,
            over_critical: sum(|s| s.over_critical as f64) as u64,
            histogram,
            percentiles,
        }
    }

    /// Percentile value, or `None` when too few samples support it.
    pub fn percentile(&self, p: Percentile) -> Option<f64> {
        p.reliable(self.percentiles[p as usize], self.count)
    }

    /// Mean and maximum are only meaningful once something was measured.
    pub fn observed(&self, value: f64) -> Option<f64> {
        (self.count > 0).then_some(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Count,
    P50,
    P95,
    P99,
    P999,
    Max,
    Over,
    Cpu,
}

impl SortColumn {
    /// Columns displayed, and therefore reachable with the arrow keys, for a layout tier.
    pub const fn visible(tier: Tier) -> &'static [Self] {
        match tier {
            Tier::Large => &[
                Self::Name,
                Self::Count,
                Self::P50,
                Self::P95,
                Self::P99,
                Self::P999,
                Self::Max,
                Self::Over,
                Self::Cpu,
            ],
            Tier::Normal => &[
                Self::Name,
                Self::Count,
                Self::P50,
                Self::P99,
                Self::Max,
                Self::Cpu,
            ],
            Tier::Mini | Tier::TooSmall => &[Self::Name, Self::P99, Self::Max],
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        let s = strings(lang);
        match self {
            Self::Name => s.driver,
            Self::Count => s.count,
            Self::P50 => Percentile::P50.label(lang),
            Self::P95 => Percentile::P95.label(lang),
            Self::P99 => Percentile::P99.label(lang),
            Self::P999 => Percentile::P999.label(lang),
            Self::Max => s.max,
            Self::Over => "≥500",
            Self::Cpu => "CPU %",
        }
    }

    /// Numeric sort key. `None` (unreliable or missing) always sorts last.
    fn key(self, d: &DriverStats, metric: Metric) -> Option<f64> {
        let series = Series::of_driver(d, metric);
        match self {
            Self::Name => None,
            Self::Count => Some(series.count as f64),
            Self::P50 => series.percentile(Percentile::P50),
            Self::P95 => series.percentile(Percentile::P95),
            Self::P99 => series.percentile(Percentile::P99),
            Self::P999 => series.percentile(Percentile::P999),
            Self::Max => series.observed(series.max),
            Self::Over => Some(series.over_watch as f64),
            Self::Cpu => Some(d.total_exec_us),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    Reset,
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Help { scroll: usize },
    Confirm(Confirm),
}

/// Work requested by a key press that the event loop must carry out.
pub enum Effect {
    None,
    Send(Command),
    /// Relaunch the tool with administrator rights.
    Elevate,
}

pub struct Toast {
    pub text: String,
    pub is_error: bool,
    pub expires: Instant,
}

pub struct App {
    pub lang: Lang,
    pub theme: Theme,
    pub quiet: bool,
    pub utc_offset_secs: i64,
    pub view: View,
    pub tier: Tier,
    pub overlay: Overlay,
    pub metric: Metric,
    /// Distribution scope: every driver instead of the selected one.
    pub global_scope: bool,
    pub sort: SortColumn,
    pub descending: bool,
    pub filter: String,
    pub searching: bool,
    pub frozen: bool,
    pub focused: bool,
    pub should_quit: bool,
    pub toast: Option<Toast>,
    pub system_scroll: usize,
    /// Number of list rows shown by the last draw; page keys move by this amount.
    pub page: usize,
    /// Most recent frame published by the engine.
    live: Arc<LiveFrame>,
    /// Frame on screen, which stays put while frozen.
    shown: Arc<LiveFrame>,
    /// Selected driver name. `None` follows the first row until the user moves.
    selected_driver: Option<String>,
    /// Ordinal of the selected spike since the last reset. `None` follows the newest.
    selected_spike: Option<u64>,
    requested: Option<Confirm>,
    awaiting_until: Option<Instant>,
}

impl App {
    pub fn new(cfg: UiConfig, theme: Theme, utc_offset_secs: i64, frame: Arc<LiveFrame>) -> Self {
        Self {
            lang: cfg.lang,
            theme,
            quiet: cfg.quiet,
            utc_offset_secs,
            view: View::Live,
            tier: Tier::Normal,
            overlay: Overlay::None,
            metric: Metric::Dpc,
            global_scope: false,
            sort: SortColumn::Max,
            descending: true,
            filter: String::new(),
            searching: false,
            frozen: false,
            focused: true,
            should_quit: false,
            toast: None,
            system_scroll: 0,
            page: 10,
            live: Arc::clone(&frame),
            shown: frame,
            selected_driver: None,
            selected_spike: None,
            requested: None,
            awaiting_until: None,
        }
    }

    pub fn strings(&self) -> &'static Strings {
        strings(self.lang)
    }

    /// Frame on screen.
    pub fn frame(&self) -> &LiveFrame {
        &self.shown
    }

    pub fn live_phase(&self) -> Phase {
        self.live.phase
    }

    pub fn has_data(&self) -> bool {
        let t = &self.shown.trace;
        t.total_dpc_events + t.total_isr_events > 0
    }

    /// Accepts the engine's latest frame. Returns `true` when the screen must be redrawn.
    pub fn set_frame(&mut self, frame: Arc<LiveFrame>) -> bool {
        if frame.seq == self.live.seq {
            return false;
        }
        let phase_changed = frame.phase != self.live.phase;
        if frame.epoch != self.live.epoch {
            self.selected_spike = None;
            self.frozen = false;
        }
        self.live = frame;
        if self.frozen {
            return phase_changed;
        }
        self.shown = Arc::clone(&self.live);
        true
    }

    /// Time between two engine reads.
    pub fn data_interval(&self) -> Duration {
        let settled = self.frozen || matches!(self.live.phase, Phase::Finished | Phase::Failed);
        if self.awaiting_until.is_some() {
            Duration::from_millis(100)
        } else if self.quiet && self.has_data() {
            Duration::from_secs(5)
        } else if self.quiet || settled || !self.focused {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(250)
        }
    }

    /// Expires timed state. Returns `true` when the screen must be redrawn.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.awaiting_until.is_some_and(|t| now >= t) {
            self.awaiting_until = None;
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.expires) {
            self.toast = None;
            return true;
        }
        false
    }

    pub fn notify(&mut self, text: impl Into<String>, is_error: bool, now: Instant) {
        self.toast = Some(Toast {
            text: text.into(),
            is_error,
            expires: now + TOAST_LIFETIME,
        });
    }

    pub fn on_notice(&mut self, notice: Notice, now: Instant) {
        let s = self.strings();
        self.awaiting_until = None;
        let requested = self.requested.take();
        let (text, is_error) = match notice {
            Notice::Exported(paths) => {
                let target = paths.first().map_or_else(String::new, |p| {
                    let shown = p.parent().filter(|d| !d.as_os_str().is_empty());
                    shown.unwrap_or(p).display().to_string()
                });
                (format!("{} {target}", s.toast_exported), false)
            }
            Notice::Copied => (s.toast_copied.to_string(), false),
            Notice::Done => {
                let text = match requested {
                    Some(Confirm::Reset) => s.toast_reset,
                    Some(Confirm::Restart) => s.toast_restarted,
                    None => s.toast_done,
                };
                (text.to_string(), false)
            }
            Notice::Failed(reason) => (format!("{} {reason}", s.toast_failed), true),
        };
        self.notify(text, is_error, now);
    }

    // --- Driver list ---

    fn matches_filter(&self, d: &DriverStats, needle: &str) -> bool {
        let (label, _) = notes_fr::describe(d, self.lang);
        [
            d.driver_name.as_str(),
            &label,
            i18n::category(&d.category, self.lang),
        ]
        .iter()
        .any(|field| field.to_lowercase().contains(needle))
    }

    /// Drivers passing the filter, in display order.
    pub fn visible_drivers(&self) -> Vec<&DriverStats> {
        let needle = self.filter.trim().to_lowercase();
        let mut drivers: Vec<&DriverStats> = self
            .shown
            .trace
            .drivers
            .iter()
            .filter(|d| needle.is_empty() || self.matches_filter(d, &needle))
            .collect();
        drivers.sort_by(|a, b| {
            let by_name = a.driver_name.cmp(&b.driver_name);
            if self.sort == SortColumn::Name {
                return if self.descending {
                    by_name.reverse()
                } else {
                    by_name
                };
            }
            let keys = (self.sort.key(a, self.metric), self.sort.key(b, self.metric));
            let by_key = match keys {
                (Some(x), Some(y)) if self.descending => y.total_cmp(&x),
                (Some(x), Some(y)) => x.total_cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            by_key.then(by_name)
        });
        drivers
    }

    /// Index of the selected driver, or the first row when it is not in the list.
    pub fn driver_index(&self, drivers: &[&DriverStats]) -> usize {
        self.selected_driver
            .as_ref()
            .and_then(|name| drivers.iter().position(|d| d.driver_name == *name))
            .unwrap_or(0)
    }

    // --- Spike list ---

    /// Spikes passing the filter, newest first, each with its ordinal since the last reset.
    pub fn visible_spikes(&self) -> Vec<(u64, &SpikeRecord)> {
        let trace = &self.shown.trace;
        let newest = trace.total_spikes_recorded;
        let all = trace
            .recent_spikes
            .iter()
            .rev()
            .zip(1u64..)
            .map(|(spike, back)| (newest.saturating_sub(back), spike));
        if self.filter.trim().is_empty() {
            return all.collect();
        }
        let names: Vec<&str> = self
            .visible_drivers()
            .iter()
            .map(|d| d.driver_name.as_str())
            .collect();
        all.filter(|(_, s)| names.contains(&s.driver_name.as_str()))
            .collect()
    }

    /// Index of the selected spike. One evicted from the bounded log falls back to the oldest.
    pub fn spike_index(&self, spikes: &[(u64, &SpikeRecord)]) -> usize {
        self.selected_spike.map_or(0, |id| {
            spikes
                .iter()
                .position(|(ordinal, _)| *ordinal <= id)
                .unwrap_or(spikes.len().saturating_sub(1))
        })
    }

    fn select_row(&mut self, target: impl Fn(usize, usize) -> usize) {
        match self.view {
            View::Live | View::Distribution => {
                let drivers = self.visible_drivers();
                let Some(last) = drivers.len().checked_sub(1) else {
                    return;
                };
                let next = target(self.driver_index(&drivers), last).min(last);
                let name = drivers[next].driver_name.clone();
                self.selected_driver = Some(name);
                self.global_scope = false;
            }
            View::Spikes => {
                let spikes = self.visible_spikes();
                let Some(last) = spikes.len().checked_sub(1) else {
                    return;
                };
                let next = target(self.spike_index(&spikes), last).min(last);
                let ordinal = spikes[next].0;
                // The first row keeps following new spikes.
                self.selected_spike = (next > 0).then_some(ordinal);
            }
            // The view clamps the offset to its content.
            View::System => self.system_scroll = target(self.system_scroll, usize::MAX),
        }
    }

    // --- Keyboard ---

    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Effect {
        if key.kind == KeyEventKind::Release {
            return Effect::None;
        }
        // Windows reports AltGr as Ctrl+Alt, which must still type characters.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if ctrl != alt {
            if ctrl && matches!(key.code, KeyCode::Char('c' | 'C')) {
                self.should_quit = true;
            } else if ctrl && self.searching && matches!(key.code, KeyCode::Char('u' | 'U')) {
                self.filter.clear();
            }
            return Effect::None;
        }
        if self.searching {
            self.on_search_key(key.code);
            return Effect::None;
        }
        match self.overlay {
            Overlay::Confirm(confirm) => self.on_confirm_key(confirm, key.code, now),
            Overlay::Help { scroll } => {
                self.on_help_key(scroll, key.code);
                Effect::None
            }
            Overlay::None => self.on_normal_key(key.code, now),
        }
    }

    fn on_search_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.filter.clear();
                self.searching = false;
            }
            KeyCode::Enter => self.searching = false,
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c)
                if !c.is_control() && self.filter.chars().count() < MAX_FILTER_CHARS =>
            {
                self.filter.push(c);
            }
            KeyCode::Up => self.select_row(|i, _| i.saturating_sub(1)),
            KeyCode::Down => self.select_row(|i, _| i.saturating_add(1)),
            _ => {}
        }
    }

    fn on_confirm_key(&mut self, confirm: Confirm, code: KeyCode, now: Instant) -> Effect {
        let accepted = match code {
            KeyCode::Enter => true,
            KeyCode::Char('r' | 'R') => confirm == Confirm::Reset,
            KeyCode::Char('n' | 'N') => confirm == Confirm::Restart,
            _ => false,
        };
        if accepted {
            self.overlay = Overlay::None;
            return self.request(confirm, now);
        }
        match code {
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Char('q' | 'Q') => self.should_quit = true,
            _ => {}
        }
        Effect::None
    }

    fn on_help_key(&mut self, scroll: usize, code: KeyCode) {
        let page = self.page.max(1);
        let next = match code {
            KeyCode::Up => scroll.saturating_sub(1),
            KeyCode::Down => scroll.saturating_add(1),
            KeyCode::PageUp => scroll.saturating_sub(page),
            KeyCode::PageDown => scroll.saturating_add(page),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            KeyCode::Char('l' | 'L') => {
                self.toggle_lang();
                scroll
            }
            KeyCode::Char('q' | 'Q') => {
                self.should_quit = true;
                return;
            }
            _ => {
                self.overlay = Overlay::None;
                return;
            }
        };
        self.overlay = Overlay::Help { scroll: next };
    }

    fn on_normal_key(&mut self, code: KeyCode, now: Instant) -> Effect {
        let page = self.page.max(1);
        match code {
            KeyCode::Tab => self.view = self.view.cycle(1),
            KeyCode::BackTab => self.view = self.view.cycle(View::ALL.len() - 1),
            KeyCode::Up => self.select_row(|i, _| i.saturating_sub(1)),
            KeyCode::Down => self.select_row(|i, _| i.saturating_add(1)),
            KeyCode::PageUp => self.select_row(|i, _| i.saturating_sub(page)),
            KeyCode::PageDown => self.select_row(|i, _| i.saturating_add(page)),
            KeyCode::Home => self.select_row(|_, _| 0),
            KeyCode::End => self.select_row(|_, last| last),
            KeyCode::Left => self.move_sort(false),
            KeyCode::Right => self.move_sort(true),
            KeyCode::Esc => self.filter.clear(),
            KeyCode::F(1) => self.overlay = Overlay::Help { scroll: 0 },
            KeyCode::Enter => return self.on_enter(now),
            KeyCode::Char(c) => return self.on_shortcut(c, now),
            _ => {}
        }
        Effect::None
    }

    fn on_shortcut(&mut self, c: char, now: Instant) -> Effect {
        // Caps Lock must not disable shortcuts.
        let c = c.to_lowercase().next().unwrap_or(c);
        match c {
            // Unshifted top row of an AZERTY keyboard.
            '1' | '&' => self.view = View::Live,
            '2' | 'é' => self.view = View::Distribution,
            '3' | '"' => self.view = View::Spikes,
            '4' | '\'' => self.view = View::System,
            ' ' => self.toggle_freeze(),
            's' if self.view == View::Live => self.descending = !self.descending,
            '/' | 'f' => self.searching = true,
            'm' => {
                self.metric = match self.metric {
                    Metric::Dpc => Metric::Isr,
                    Metric::Isr => Metric::Dpc,
                };
            }
            'g' if self.view == View::Distribution => self.global_scope = !self.global_scope,
            'r' => self.ask_reset(now),
            'n' => {
                if self.live.phase == Phase::Capturing && self.has_data() {
                    self.overlay = Overlay::Confirm(Confirm::Restart);
                } else if self.live.phase != Phase::Starting {
                    return self.request(Confirm::Restart, now);
                }
            }
            'e' => return self.send_frame(Command::Export, now),
            'y' => return self.send_frame(Command::CopyMarkdown, now),
            'l' => self.toggle_lang(),
            'z' => {
                self.quiet = !self.quiet;
                let s = self.strings();
                let text = if self.quiet {
                    s.toast_quiet_on
                } else {
                    s.toast_quiet_off
                };
                self.notify(text, false, now);
            }
            '?' | 'h' => self.overlay = Overlay::Help { scroll: 0 },
            'q' => self.should_quit = true,
            _ => {}
        }
        Effect::None
    }

    fn on_enter(&mut self, now: Instant) -> Effect {
        if self.needs_elevation() {
            self.notify(self.strings().toast_elevating, false, now);
            return Effect::Elevate;
        }
        match self.view {
            View::Live => {
                let drivers = self.visible_drivers();
                let index = self.driver_index(&drivers);
                if let Some(name) = drivers.get(index).map(|d| d.driver_name.clone()) {
                    self.open_distribution(name);
                }
            }
            View::Spikes => {
                let spikes = self.visible_spikes();
                let index = self.spike_index(&spikes);
                if let Some((name, kind)) = spikes
                    .get(index)
                    .map(|(_, s)| (s.driver_name.clone(), s.kind))
                {
                    self.metric = Metric::from_kind(kind);
                    self.open_distribution(name);
                }
            }
            View::Distribution | View::System => {}
        }
        Effect::None
    }

    fn open_distribution(&mut self, driver: String) {
        self.selected_driver = Some(driver);
        self.global_scope = false;
        self.view = View::Distribution;
    }

    /// `true` when the capture was refused and only administrator rights can unblock it.
    pub fn needs_elevation(&self) -> bool {
        self.live.phase == Phase::Failed
            && self.live.failure_kind == Some(crate::model::FailureKind::AccessDenied)
    }

    fn toggle_lang(&mut self) {
        self.lang = match self.lang {
            Lang::En => Lang::Fr,
            Lang::Fr => Lang::En,
        };
    }

    fn toggle_freeze(&mut self) {
        if self.frozen {
            self.frozen = false;
            self.shown = Arc::clone(&self.live);
        } else {
            self.frozen = self.live.phase == Phase::Capturing && self.has_data();
        }
    }

    fn move_sort(&mut self, forward: bool) {
        if self.view != View::Live {
            return;
        }
        let columns = SortColumn::visible(self.tier);
        let last = columns.len() - 1;
        let current = columns.iter().position(|c| *c == self.sort);
        let next = match current {
            Some(i) if forward => (i + 1) % columns.len(),
            Some(0) => last,
            Some(i) => i - 1,
            // The active column is hidden at this size: restart from the maximum.
            None => columns
                .iter()
                .position(|c| *c == SortColumn::Max)
                .unwrap_or(0),
        };
        self.sort = columns[next];
        // Names read best A to Z, measurements worst first.
        self.descending = self.sort != SortColumn::Name;
    }

    fn ask_reset(&mut self, now: Instant) {
        let s = self.strings();
        if self.live.phase != Phase::Capturing {
            self.notify(s.toast_not_running, true, now);
        } else if self.has_data() {
            self.overlay = Overlay::Confirm(Confirm::Reset);
        } else {
            self.notify(s.toast_nothing, true, now);
        }
    }

    fn request(&mut self, confirm: Confirm, now: Instant) -> Effect {
        self.requested = Some(confirm);
        self.awaiting_until = Some(now + NOTICE_TIMEOUT);
        self.frozen = false;
        Effect::Send(match confirm {
            Confirm::Reset => Command::Reset,
            Confirm::Restart => Command::Restart,
        })
    }

    /// Exports exactly what is on screen, including a frozen frame, in the current UI language.
    fn send_frame(&mut self, command: fn(Arc<LiveFrame>, Lang) -> Command, now: Instant) -> Effect {
        if !self.has_data() {
            self.notify(self.strings().toast_nothing, true, now);
            return Effect::None;
        }
        self.awaiting_until = Some(now + NOTICE_TIMEOUT);
        Effect::Send(command(Arc::clone(&self.shown), self.lang))
    }

    /// Text of the pending confirmation: title, then what will be lost.
    pub fn confirm_text(&self, confirm: Confirm) -> (&'static str, String) {
        let s = self.strings();
        let t = &self.live.trace;
        let title = match confirm {
            Confirm::Reset => s.reset_title,
            Confirm::Restart => s.restart_title,
        };
        let events = format::integer(t.total_dpc_events + t.total_isr_events, self.lang);
        (title, fill(s.discard_body, 'n', &events))
    }
}
