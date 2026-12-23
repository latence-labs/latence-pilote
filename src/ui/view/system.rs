//! View 4: read-only machine context, capture integrity, and the tool's own footprint.

use super::{put, row, section};
use crate::ui::app::{App, Tier};
use crate::ui::format;
use etw_dpc::{HIGH_THRESHOLD_US, WATCH_THRESHOLD_US};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

enum Item {
    Heading(&'static str),
    Pair(&'static str, String, Style),
    Text(String),
    Blank,
}

/// Draws the view and returns the page size and the clamped scroll offset.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> (usize, usize) {
    if app.tier == Tier::Large {
        let gap = 3;
        let half = (area.width - gap) / 2;
        let left = Rect {
            width: half,
            ..area
        };
        let right = Rect {
            x: area.right() - half,
            width: half,
            ..area
        };
        let mut second = capture(app);
        second.push(Item::Blank);
        second.extend(tool(app, half));
        let page = area.height as usize;
        list(buf, left, app, &wrap_values(machine(app), half), 0);
        list(buf, right, app, &wrap_values(second, half), 0);
        return (page, 0);
    }
    // A single column scrolls when the terminal is short.
    let mut items = machine(app);
    items.extend(capture(app));
    items.extend(tool(app, area.width));
    let items = wrap_values(items, area.width);
    let rows = area.height as usize;
    let scroll = app.system_scroll.min(items.len().saturating_sub(rows));
    list(buf, area, app, &items, scroll);
    (rows, scroll)
}

const fn label_width(width: u16) -> usize {
    if width >= 50 {
        26
    } else {
        18
    }
}

/// Continues long values, such as processor names, on the next line instead of cutting them.
fn wrap_values(items: Vec<Item>, width: u16) -> Vec<Item> {
    let room = (width as usize).saturating_sub(label_width(width));
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Item::Pair(label, value, style) = item else {
            out.push(item);
            continue;
        };
        for (i, part) in format::wrap(&value, room, 3).into_iter().enumerate() {
            out.push(Item::Pair(if i == 0 { label } else { "" }, part, style));
        }
    }
    out
}

fn list(buf: &mut Buffer, area: Rect, app: &App, items: &[Item], scroll: usize) {
    let theme = app.theme;
    let label_width = label_width(area.width);
    let rows = area.height as usize;
    for (i, item) in items.iter().skip(scroll).take(rows).enumerate() {
        let line = row(area, i as u16);
        match item {
            Item::Heading(title) => {
                let title = Line::styled(*title, theme.strong());
                section(buf, line, theme, title, Line::default());
            }
            Item::Pair(label, value, style) => {
                let label = format::truncate(label, label_width - 1);
                let spans = vec![
                    Span::styled(format!("{label:label_width$}"), theme.muted()),
                    Span::styled(value.as_str(), *style),
                ];
                put(buf, line, &Line::from(spans));
            }
            Item::Text(text) => put(buf, line, &Line::styled(text.as_str(), theme.muted())),
            Item::Blank => {}
        }
    }
    // Tell the user that more rows exist below.
    if scroll + rows < items.len() {
        let more = Line::styled(" ↓", theme.strong());
        super::put_right(buf, row(area, area.height - 1), &more);
    }
}

fn machine(app: &App) -> Vec<Item> {
    let (s, theme, lang) = (app.strings(), app.theme, app.lang);
    let ctx = &app.frame().context;
    let known = |label, value: String| Item::Pair(label, value, theme.text());
    // Unknown stays "unavailable": claiming "disabled" would be a false statement.
    let optional = |label, value: Option<String>| match value {
        Some(value) => Item::Pair(label, value, theme.text()),
        None => Item::Pair(label, s.unavailable.to_string(), theme.faint()),
    };
    let switch =
        |value: Option<bool>| value.map(|on| if on { s.enabled } else { s.disabled }.to_string());
    let text = |value: &str| Some(value.trim().to_string()).filter(|v| !v.is_empty());
    let cores = ctx
        .physical_cores
        .map_or_else(|| format::MISSING.to_string(), |c| c.to_string());
    vec![
        Item::Heading(s.machine),
        optional(s.processor, text(&ctx.cpu)),
        known(s.cores_threads, format!("{cores} / {}", ctx.logical_cpus)),
        optional(s.windows, text(&ctx.windows)),
        known(
            s.administrator,
            if ctx.is_admin { s.yes } else { s.no }.to_string(),
        ),
        optional(s.power_plan, ctx.power_plan.clone()),
        optional(
            s.timer,
            ctx.timer_resolution_us
                .map(|us| format!("{} ms", format::decimal(us / 1000.0, 3, lang))),
        ),
        optional(s.vbs, switch(ctx.vbs)),
        optional(s.hvci, switch(ctx.hvci)),
    ]
}

fn capture(app: &App) -> Vec<Item> {
    let (s, theme, lang) = (app.strings(), app.theme, app.lang);
    let t = &app.frame().trace;
    let i = &t.integrity;
    let number = |label, n: u64| Item::Pair(label, format::integer(n, lang), theme.text());
    let loss = |label, n: u64| {
        let style = if n > 0 { theme.watch() } else { theme.text() };
        Item::Pair(label, format::integer(n, lang), style)
    };
    let integrity = if !app.has_data() {
        Item::Pair(s.integrity, s.no_measure.to_string(), theme.faint())
    } else if i.is_lossless() {
        Item::Pair(s.integrity, s.integrity_ok.to_string(), theme.ok())
    } else {
        Item::Pair(s.integrity, s.integrity_bad.to_string(), theme.watch())
    };
    let thresholds = format!(
        "{} / {} µs",
        format::micros_whole(WATCH_THRESHOLD_US, lang),
        format::micros_whole(HIGH_THRESHOLD_US, lang)
    );
    vec![
        Item::Heading(s.capture),
        integrity,
        loss(s.events_lost, i.events_lost),
        loss(s.buffers_lost, i.buffers_lost),
        number(s.buffers_written, i.buffers_written),
        Item::Pair(
            s.buffers_free,
            format!("{} / {}", i.free_buffers, i.number_of_buffers),
            theme.text(),
        ),
        number(s.dpc_events, t.total_dpc_events),
        number(s.isr_events, t.total_isr_events),
        Item::Pair(s.thresholds, thresholds, theme.text()),
    ]
}

fn tool(app: &App, width: u16) -> Vec<Item> {
    let (s, theme, lang) = (app.strings(), app.theme, app.lang);
    let overhead = app.frame().overhead;
    let measured = overhead.private_bytes > 0;
    let value = |label, text: String| {
        if measured {
            Item::Pair(label, text, theme.text())
        } else {
            Item::Pair(label, s.unavailable.to_string(), theme.faint())
        }
    };
    let cpu = format::percent(f64::from(overhead.cpu_pct), lang);
    let refresh = if app.quiet {
        s.refresh_quiet
    } else {
        s.refresh_normal
    };
    let mut items = vec![
        Item::Heading(s.tool),
        Item::Pair(
            s.version,
            format!("{}, Latence Labs", env!("CARGO_PKG_VERSION")),
            theme.text(),
        ),
        value(s.cpu_usage, format!("{cpu} %")),
        value(
            s.private_memory,
            format::mebibytes(overhead.private_bytes, lang),
        ),
        Item::Pair(s.refresh, refresh.to_string(), theme.text()),
    ];
    let note = format::wrap(s.read_only, width as usize, 3);
    items.extend(note.into_iter().map(Item::Text));
    items
}
