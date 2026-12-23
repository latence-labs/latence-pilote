//! Screen composition: header, tabs, banner, body dispatch, state screens, and shared widgets.

mod distribution;
mod help;
mod live;
mod spikes;
mod system;

use super::app::{App, Metric, Overlay, Series, Tier, View};
use super::format::{self, Percentile, MISSING};
use super::i18n::{fill, verdict_tag};
use super::theme::{asciify, Theme};
use crate::model::{effective_verdict, FailureKind, Lang, Phase};
use etw_dpc::{HIGH_THRESHOLD_US, WATCH_THRESHOLD_US};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

/// Draws one complete screen and records layout facts (tier, page size) back into `app`.
pub fn draw(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    app.tier = Tier::of(area);
    let theme = app.theme;
    let buf = frame.buffer_mut();
    buf.set_style(area, theme.base());

    let mut cursor = None;
    if app.tier == Tier::TooSmall {
        too_small(buf, area, app);
    } else {
        let mini = app.tier == Tier::Mini;
        let margin = u16::from(!mini);
        let inner = Rect::new(margin, area.y, area.width - 2 * margin, area.height);
        status_bar(buf, row(inner, 0), app);
        verdict_band(buf, row(inner, 1), app);
        let mut y = 2;
        if !mini {
            tabs(buf, row(inner, y), app);
            y += 1;
        }
        banner(buf, row(inner, y), app);
        y += 1;
        let body = Rect::new(inner.x, y, inner.width, inner.height - y - 1);
        draw_body(buf, body, app);
        cursor = footer(buf, row(inner, inner.height - 1), app);
        match app.overlay {
            Overlay::None => {}
            Overlay::Help { scroll } => {
                let (page, scroll) = help::draw(buf, area, app, scroll);
                app.page = page;
                app.overlay = Overlay::Help { scroll };
            }
            Overlay::Confirm(confirm) => {
                let (title, body) = app.confirm_text(confirm);
                let s = app.strings();
                let actions = format!("{}    {}", s.confirm_action, s.cancel_action);
                let lines = [
                    Line::styled(title, theme.strong()),
                    Line::styled(body, theme.text()),
                    Line::default(),
                    Line::styled(actions, theme.muted()),
                ];
                let area = popup(buf, area, 56, lines.len() as u16, theme);
                for (i, line) in lines.iter().enumerate() {
                    put(buf, row(area, i as u16), line);
                }
            }
        }
    }
    if theme.ascii {
        asciify(buf);
    }
    if let Some(position) = cursor {
        frame.set_cursor_position(position);
    }
}

fn draw_body(buf: &mut Buffer, body: Rect, app: &mut App) {
    if app.view == View::System {
        let (page, scroll) = system::draw(buf, body, app);
        app.page = page;
        app.system_scroll = scroll;
        return;
    }
    if !app.has_data() {
        if app.frame().phase == Phase::Failed {
            failure(buf, body, app);
        } else {
            let s = app.strings();
            match app.frame().phase {
                Phase::Finished => {
                    let actions = [Line::styled(s.retry_action, app.theme.strong())];
                    message(buf, body, app.theme, s.empty_title, "", &actions);
                }
                Phase::Starting => {
                    message(buf, body, app.theme, s.waiting_title, s.waiting_body, &[]);
                }
                _ => message(buf, body, app.theme, s.waiting_title, s.open_body, &[]),
            }
        }
        return;
    }
    if app.visible_drivers().is_empty() {
        let s = app.strings();
        let title = fill(s.filter_empty_title, 'f', app.filter.trim());
        let actions = [Line::styled(s.filter_empty_action, app.theme.strong())];
        message(buf, body, app.theme, &title, "", &actions);
        return;
    }
    app.page = match app.view {
        View::Live => live::draw(buf, body, app),
        View::Distribution => distribution::draw(buf, body, app),
        View::Spikes => spikes::draw(buf, body, app),
        View::System => unreachable!("handled above"),
    }
    .max(1);
}

// --- Header and footer ---

fn status_bar(buf: &mut Buffer, area: Rect, app: &App) {
    let (s, t, theme) = (app.strings(), &app.frame().trace, app.theme);
    let phase = app.frame().phase;
    let (state, style) = match phase {
        Phase::Starting => (s.starting, theme.muted()),
        Phase::Capturing => (s.capturing, theme.ok()),
        Phase::Finished => (s.finished, theme.text()),
        Phase::Failed => (s.failed, theme.critical()),
    };
    let mini = app.tier == Tier::Mini;
    let mut left = Vec::new();
    if mini {
        let title = format!("{} {}  ", app.view.index() + 1, app.view.title(s));
        left.push(Span::styled(title, theme.strong()));
    } else {
        left.push(Span::styled("latence-pilote  ", theme.strong()));
    }
    left.push(Span::styled(format!("● {state}"), style));
    if app.has_data() || phase == Phase::Capturing {
        let mut clock = format!(" {}", format::stopwatch(t.elapsed_secs));
        if let Some(total) = t.duration_secs {
            clock.push_str(&format!(" / {}", format::stopwatch(f64::from(total))));
        }
        left.push(Span::styled(clock, theme.text()));
    }
    let left = Line::from(left);
    let used = left.width() as u16;
    put(buf, area, &left);

    let mut right = Vec::new();
    if app.has_data() {
        right.push(if t.integrity.is_lossless() {
            Span::styled(s.lossless, theme.muted())
        } else {
            let lost = format!(
                "{} {}",
                s.lossy,
                format::compact(t.integrity.events_lost, app.lang)
            );
            Span::styled(lost, theme.watch())
        });
    }
    let overhead = app.frame().overhead;
    if overhead.private_bytes > 0 {
        let cpu = format::percent(f64::from(overhead.cpu_pct), app.lang);
        right.push(Span::styled(format!("CPU {cpu} %"), theme.muted()));
        let ram = format::mebibytes(overhead.private_bytes, app.lang);
        let ram = format!("{} {ram}", s.memory_short);
        right.push(Span::styled(ram, theme.muted()));
    }
    if app.quiet {
        right.push(Span::styled(s.quiet, theme.text()));
    }
    right.push(Span::styled(
        match app.lang {
            Lang::En => "EN",
            Lang::Fr => "FR",
        },
        theme.faint(),
    ));
    // The leftmost items matter most, so drop from the end until the rest fits.
    let gap = 3;
    loop {
        let width = right.iter().map(Span::width).sum::<usize>() + gap * right.len();
        if width as u16 + used <= area.width {
            break;
        }
        if right.pop().is_none() {
            return;
        }
    }
    let line = Line::from(join(right, gap));
    put_right(buf, area, &line);
}

fn verdict_band(buf: &mut Buffer, area: Rect, app: &App) {
    let (s, t, theme) = (app.strings(), &app.frame().trace, app.theme);
    let verdict = effective_verdict(t);
    let mut spans = vec![
        Span::styled(verdict_tag(verdict, app.lang), theme.verdict(verdict)),
        Span::raw("  "),
    ];
    let Some(culprit) = t.top_culprit.as_ref().filter(|_| app.has_data()) else {
        spans.push(Span::styled(s.no_measure, theme.muted()));
        put(buf, area, &Line::from(spans));
        return;
    };
    let (kind, peak) = if t.highest_isr_us > t.highest_dpc_us {
        (Metric::Isr, t.highest_isr_us)
    } else {
        (Metric::Dpc, t.highest_dpc_us)
    };
    // A lossy trace only gives a lower bound.
    let bound = if t.integrity.is_lossless() {
        ""
    } else {
        "≥ "
    };
    spans.push(Span::styled(format!("{} ", s.peak), theme.muted()));
    spans.push(Span::styled(
        format!("{bound}{} µs", format::micros(peak, app.lang)),
        theme.level(peak, theme.strong()),
    ));
    spans.push(Span::styled(
        format!("  {}  ", kind.label()),
        series_style(theme, kind),
    ));
    let counters = [
        (WATCH_THRESHOLD_US, t.over_500us_count),
        (HIGH_THRESHOLD_US, t.over_1000us_count),
    ]
    .map(|(threshold, n)| {
        let label = format!("≥ {} µs  ", format::micros_whole(threshold, app.lang));
        let style = if n > 0 {
            theme.level(threshold, theme.text())
        } else {
            theme.muted()
        };
        [
            Span::styled(label, theme.muted()),
            Span::styled(format::compact(n, app.lang), style),
        ]
    });
    let counters = Line::from(join_groups(counters.into_iter().map(Vec::from), 4));
    let used: usize = spans.iter().map(Span::width).sum();
    let room = (area.width as usize).saturating_sub(used);
    let with_counters = room >= counters.width() + 3 + 12;
    let name_room = if with_counters {
        room - counters.width() - 3
    } else {
        room
    };
    spans.push(Span::styled(
        format::truncate(&culprit.driver_name, name_room),
        theme.strong(),
    ));
    put(buf, area, &Line::from(spans));
    if with_counters {
        put_right(buf, area, &counters);
    }
}

fn tabs(buf: &mut Buffer, area: Rect, app: &App) {
    let (s, theme) = (app.strings(), app.theme);
    let groups = View::ALL.into_iter().map(|view| {
        let title = format!("{} {}", view.index() + 1, view.title(s));
        let style = if view == app.view {
            theme.strong().add_modifier(Modifier::UNDERLINED)
        } else {
            theme.muted()
        };
        let mut spans = vec![Span::styled(title, style)];
        let spikes = app.frame().trace.total_spikes_recorded;
        if view == View::Spikes && spikes > 0 {
            let badge = format!(" {}", format::compact(spikes, app.lang));
            spans.push(Span::styled(badge, theme.watch()));
        }
        spans
    });
    put(buf, area, &Line::from(join_groups(groups, 4)));
}

/// The rule under the header doubles as the banner row, so state changes never shift the layout.
fn banner(buf: &mut Buffer, area: Rect, app: &App) {
    let (s, t, theme) = (app.strings(), &app.frame().trace, app.theme);
    let incomplete = (app.has_data() && !t.integrity.is_lossless()).then(|| {
        let text = fill(
            s.incomplete,
            'e',
            &format::integer(t.integrity.events_lost, app.lang),
        );
        fill(
            &text,
            'b',
            &format::integer(t.integrity.buffers_lost, app.lang),
        )
    });
    let (mut parts, hint) = if app.frozen {
        let state = match app.live_phase() {
            Phase::Finished => s.frozen_finished,
            Phase::Failed => s.frozen_failed,
            Phase::Starting | Phase::Capturing => s.frozen_capturing,
        };
        let at = fill(s.frozen, 't', &format::stopwatch(t.elapsed_secs));
        (vec![at, state.to_string()], Some(s.resume))
    } else {
        match app.frame().phase {
            Phase::Finished => (vec![s.done.to_string()], Some(s.done_hint)),
            Phase::Failed if app.has_data() => {
                let mut parts = vec![s.stopped.to_string()];
                parts.extend(t.error.clone());
                (parts, Some(s.done_hint))
            }
            _ => (Vec::new(), None),
        }
    };
    let state_banner = !parts.is_empty();
    parts.extend(incomplete);
    if parts.is_empty() {
        rule(buf, area, theme);
        return;
    }
    let style = if state_banner {
        theme.banner()
    } else {
        theme.banner_watch()
    };
    buf.set_style(area, style);
    let hint = hint.map_or_else(String::new, |h| format!("{h} "));
    let hint_width = hint.chars().count();
    let room = (area.width as usize).saturating_sub(hint_width + 2);
    let text = format::truncate(&format!(" {}", parts.join("  ·  ")), room);
    put(buf, area, &Line::styled(text, style));
    put_right(buf, area, &Line::styled(hint, style));
}

/// Draws the footer and returns the text cursor position while the filter is being edited.
fn footer(buf: &mut Buffer, area: Rect, app: &App) -> Option<(u16, u16)> {
    let (s, theme) = (app.strings(), app.theme);
    let width = area.width as usize;
    if app.searching {
        let prefix = format!("{} ", s.filter);
        let input = Line::from(vec![
            Span::styled(prefix, theme.muted()),
            Span::styled(app.filter.as_str(), theme.strong()),
        ]);
        let x = (area.x + input.width() as u16).min(area.right() - 1);
        let keys = [(s.key_enter, s.act_apply), (s.key_esc, s.act_clear)];
        let hints = shortcut_line(&keys, width.saturating_sub(input.width() + 3), theme);
        put(buf, area, &input);
        put_right(buf, area, &hints);
        return Some((x, area.y));
    }
    if let Some(toast) = &app.toast {
        let style = if toast.is_error {
            theme.critical()
        } else {
            theme.strong()
        };
        let text = format::truncate(&toast.text, width);
        put(buf, area, &Line::styled(text, style));
        return None;
    }

    let mut keys: Vec<(&str, &str)> = Vec::new();
    if app.needs_elevation() {
        keys.extend([("?", s.act_help), ("q", s.act_quit)]);
    } else if !app.has_data() {
        keys.extend([("?", s.act_help), ("q", s.act_quit)]);
        if matches!(app.live_phase(), Phase::Finished | Phase::Failed) {
            keys.push(("n", s.act_new));
        }
    } else if app.view == View::System {
        keys.extend([
            ("↑↓", s.act_scroll),
            ("?", s.act_help),
            ("q", s.act_quit),
            ("e", s.act_export),
            ("y", s.act_copy),
        ]);
    } else {
        let freeze = if app.frozen {
            s.act_resume
        } else {
            s.act_freeze
        };
        // Help and quit come first in priority; the rest appears as width allows.
        keys.extend([("?", s.act_help), ("q", s.act_quit)]);
        if !app.filter.trim().is_empty() {
            keys.push((s.key_esc, s.act_clear_filter));
        }
        if app.live_phase() == Phase::Capturing {
            keys.push((s.key_space, freeze));
        } else {
            keys.push(("n", s.act_new));
        }
        match app.view {
            View::Live => keys.extend([
                ("m", "DPC/ISR"),
                (s.key_enter, s.act_details),
                ("←→", s.act_sort),
            ]),
            View::Distribution => {
                keys.extend([("m", "DPC/ISR"), ("g", s.act_scope), ("↑↓", s.act_select)])
            }
            View::Spikes => keys.extend([(s.key_enter, s.act_details), ("↑↓", s.act_select)]),
            View::System => {}
        }
        keys.extend([("/", s.act_filter), ("e", s.act_export), ("y", s.act_copy)]);
        if app.live_phase() == Phase::Capturing {
            keys.push(("r", s.act_reset));
        }
    }
    put(buf, area, &shortcut_line(&keys, width, theme));
    None
}

fn shortcut_line(keys: &[(&str, &str)], width: usize, theme: Theme) -> Line<'static> {
    let mut spans = Vec::new();
    let mut used = 0;
    for (key, action) in keys {
        let gap = if used == 0 { 0 } else { 3 };
        let needed = gap + key.chars().count() + 1 + action.chars().count();
        if used + needed > width {
            break;
        }
        used += needed;
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled((*key).to_string(), theme.strong()));
        spans.push(Span::styled(format!(" {action}"), theme.muted()));
    }
    Line::from(spans)
}

// --- State screens ---

fn too_small(buf: &mut Buffer, area: Rect, app: &App) {
    let s = app.strings();
    let top = area.height.saturating_sub(2) / 2;
    let lines = [
        Line::styled(s.too_small, app.theme.strong()),
        Line::styled(s.too_small_min, app.theme.muted()),
    ];
    for (i, line) in lines.iter().enumerate() {
        let y = top + i as u16;
        if y < area.height {
            let x = (area.width as usize).saturating_sub(line.width()) as u16 / 2;
            put(buf, Rect::new(x, y, area.width - x, 1), line);
        }
    }
}

fn failure(buf: &mut Buffer, area: Rect, app: &App) {
    let (s, theme) = (app.strings(), app.theme);
    let kind = app.frame().failure_kind.unwrap_or(FailureKind::Other);
    let (title, body) = match kind {
        FailureKind::AccessDenied => (s.denied_title, s.denied_body),
        FailureKind::SystemLoggerSlotsExhausted => (s.slots_title, s.slots_body),
        FailureKind::HealthAbort => (s.health_title, s.health_body),
        FailureKind::UnsupportedPlatform => (s.platform_title, s.platform_body),
        FailureKind::Other if session_exists(app) => (s.busy_title, s.busy_body),
        FailureKind::Other => (s.other_title, s.other_body),
    };
    let mut lines = Vec::new();
    match kind {
        FailureKind::AccessDenied => {
            lines.push(Line::styled(s.denied_action, theme.strong()));
            lines.push(Line::styled(s.retry_action, theme.muted()));
        }
        FailureKind::UnsupportedPlatform => {}
        _ => lines.push(Line::styled(s.retry_action, theme.strong())),
    }
    if let Some(error) = &app.frame().trace.error {
        let width = area.width.min(MESSAGE_WIDTH) as usize;
        lines.push(Line::default());
        let detail = format!("{} {error}", s.detail);
        for part in format::wrap(&detail, width, 3) {
            lines.push(Line::styled(part, theme.faint()));
        }
    }
    message(buf, area, theme, title, body, &lines);
}

/// `ERROR_ALREADY_EXISTS`: every instance uses the same ETW session GUID.
fn session_exists(app: &App) -> bool {
    let error = app.frame().trace.error.as_deref();
    error.is_some_and(|e| e.contains("WIN32_ERROR 183"))
}

const MESSAGE_WIDTH: u16 = 72;

/// Left-aligned text block, placed slightly above the middle of `area`.
fn message(
    buf: &mut Buffer,
    area: Rect,
    theme: Theme,
    title: &str,
    body: &str,
    actions: &[Line<'_>],
) {
    let width = area.width.min(MESSAGE_WIDTH);
    let mut lines = vec![Line::styled(title.to_string(), theme.strong())];
    let body = format::wrap(body, width as usize, 6);
    lines.extend(body.into_iter().map(|l| Line::styled(l, theme.muted())));
    if !actions.is_empty() {
        lines.push(Line::default());
        lines.extend(actions.iter().cloned());
    }
    // Drop optional spacing first when the area is very short.
    if lines.len() > area.height as usize {
        lines.retain(|l| l.width() > 0);
    }
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height as usize).saturating_sub(lines.len()) as u16 / 3;
    let block = Rect::new(x, y, width, area.bottom() - y);
    for (i, line) in lines.iter().enumerate().take(block.height as usize) {
        put(buf, row(block, i as u16), line);
    }
}

// --- Shared widgets ---

/// One-row slice of `area`, empty when `offset` is out of range.
fn row(area: Rect, offset: u16) -> Rect {
    let height = u16::from(offset < area.height);
    Rect::new(area.x, area.y.saturating_add(offset), area.width, height)
}

fn put(buf: &mut Buffer, area: Rect, line: &Line<'_>) {
    if area.height > 0 {
        buf.set_line(area.x, area.y, line, area.width);
    }
}

fn put_right(buf: &mut Buffer, area: Rect, line: &Line<'_>) {
    let width = (line.width() as u16).min(area.width);
    let area = Rect {
        x: area.right() - width,
        width,
        ..area
    };
    put(buf, area, line);
}

fn rule(buf: &mut Buffer, area: Rect, theme: Theme) {
    let line = Line::styled("─".repeat(area.width as usize), theme.rule());
    put(buf, area, &line);
}

/// Section heading: text, a horizontal rule filling the row, and an optional right-hand note.
fn section(buf: &mut Buffer, area: Rect, theme: Theme, left: Line<'_>, right: Line<'_>) {
    rule(buf, area, theme);
    let mut right = right;
    if right.width() > 0 {
        right.spans.insert(0, Span::raw(" "));
    }
    let mut left = left;
    left.spans.push(Span::raw(" "));
    if left.width() + right.width() <= area.width as usize {
        put_right(buf, area, &right);
    }
    put(buf, area, &left);
}

fn join(spans: Vec<Span<'_>>, gap: usize) -> Vec<Span<'_>> {
    join_groups(spans.into_iter().map(|s| vec![s]), gap)
}

fn join_groups<'a>(groups: impl Iterator<Item = Vec<Span<'a>>>, gap: usize) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    for group in groups {
        if !out.is_empty() {
            out.push(Span::raw(" ".repeat(gap)));
        }
        out.extend(group);
    }
    out
}

fn series_style(theme: Theme, metric: Metric) -> Style {
    match metric {
        Metric::Dpc => theme.dpc(),
        Metric::Isr => theme.isr(),
    }
}

/// Clears a centered panel bounded by two rules and returns its content area.
fn popup(buf: &mut Buffer, screen: Rect, width: u16, height: u16, theme: Theme) -> Rect {
    // Without a comfortable margin, slivers of the view behind would read as noise.
    let width = if screen.width < width + 16 {
        screen.width
    } else {
        width + 4
    };
    let height = (height + 2).min(screen.height);
    let area = Rect::new(
        (screen.width - width) / 2,
        (screen.height - height) / 2,
        width,
        height,
    );
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].reset();
        }
    }
    buf.set_style(area, theme.base());
    for y in [area.top(), area.bottom() - 1] {
        let line = Line::styled("─".repeat(width as usize), theme.muted());
        put(buf, Rect::new(area.x, y, width, 1), &line);
    }
    Rect::new(area.x + 2, area.y + 1, width - 4, height - 2)
}

/// Fixed column of a hand-laid table.
#[derive(Clone, Copy)]
struct Col {
    x: u16,
    width: u16,
    right: bool,
}

impl Col {
    fn put(self, buf: &mut Buffer, y: u16, text: &str, style: Style) {
        let text = format::truncate(text, self.width as usize);
        let pad = if self.right {
            self.width - text.chars().count() as u16
        } else {
            0
        };
        buf.set_stringn(self.x + pad, y, text, (self.width - pad) as usize, style);
    }
}

/// Lays out `(width, right_aligned)` columns separated by one space.
fn columns<const N: usize>(x: u16, specs: [(u16, bool); N]) -> [Col; N] {
    let mut next = x;
    specs.map(|(width, right)| {
        let col = Col {
            x: next,
            width,
            right,
        };
        next += width + 1;
        col
    })
}

/// First visible row that keeps `selected` centered in a list of `len` rows.
fn scroll_offset(selected: usize, len: usize, rows: usize) -> usize {
    selected
        .saturating_sub(rows / 2)
        .min(len.saturating_sub(rows))
}

/// Selection is shown by a marker as well as by color.
fn mark_selected(buf: &mut Buffer, area: Rect, theme: Theme) {
    put(buf, area, &Line::styled("▸", theme.strong()));
    buf.set_style(area, theme.selection());
}

const STATS_WIDTH: u16 = 78;

/// Statistics table: a header row followed by one row per series.
fn stats_table(buf: &mut Buffer, area: Rect, app: &App, rows: &[(Metric, Series<'_>)]) {
    let (s, theme, lang) = (app.strings(), app.theme, app.lang);
    let width = area.width.min(STATS_WIDTH + 22);
    // Spread the nine numeric columns over the available width.
    let numeric = (width.saturating_sub(4) / 9).saturating_sub(1).max(4);
    let cols = columns(
        area.x,
        [
            (3, false),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
            (numeric, true),
        ],
    );
    let headers = [
        s.unit_us,
        s.count,
        Percentile::P50.label(lang),
        Percentile::P95.label(lang),
        Percentile::P99.label(lang),
        Percentile::P999.label(lang),
        s.max,
        s.mean,
        "≥500",
        "≥1000",
    ];
    if area.height == 0 {
        return;
    }
    for (col, header) in cols.iter().zip(headers) {
        col.put(buf, area.y, header, theme.muted());
    }
    for (i, (metric, series)) in rows.iter().enumerate() {
        let line = row(area, i as u16 + 1);
        if line.height == 0 {
            return;
        }
        let over = |n: u64, threshold: f64| {
            let text = if series.count == 0 {
                MISSING.to_string()
            } else {
                format::compact(n, lang)
            };
            let style = if n > 0 {
                theme.level(threshold, theme.text())
            } else {
                theme.muted()
            };
            (text, style)
        };
        let duration = |value: Option<f64>| {
            let style = value.map_or(theme.faint(), |v| theme.level(v, theme.text()));
            (format::micros_opt(value, lang), style)
        };
        let cells = [
            (
                metric.label().to_string(),
                series_style(theme, *metric).add_modifier(Modifier::BOLD),
            ),
            (
                format::count(series.count, numeric as usize, lang),
                theme.text(),
            ),
            duration(series.percentile(Percentile::P50)),
            duration(series.percentile(Percentile::P95)),
            duration(series.percentile(Percentile::P99)),
            duration(series.percentile(Percentile::P999)),
            duration(series.observed(series.max)),
            duration(series.observed(series.mean)),
            over(series.over_watch, WATCH_THRESHOLD_US),
            over(series.over_critical, HIGH_THRESHOLD_US),
        ];
        for (col, (text, style)) in cols.iter().zip(cells) {
            col.put(buf, line.y, &text, style);
        }
    }
}
