//! View 3: journal of executions above the watch threshold, newest first.

use super::{mark_selected, put, row, scroll_offset, section, series_style, Col};
use crate::ui::app::{App, Metric, Tier};
use crate::ui::format::{self, MISSING};
use crate::ui::i18n::fill;
use etw_dpc::WATCH_THRESHOLD_US;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

/// Draws the view and returns the number of rows on screen.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> usize {
    let (s, theme, lang) = (app.strings(), app.theme, app.lang);
    let spikes = app.visible_spikes();
    let total = app.frame().trace.total_spikes_recorded;
    let threshold = format::micros_whole(WATCH_THRESHOLD_US, lang);

    let shown = spikes.len() as u64;
    let quantity = if total > shown {
        format!(
            "  {} {} {}",
            format::integer(shown, lang),
            s.of,
            format::integer(total, lang)
        )
    } else {
        format!("  {}", format::integer(total, lang))
    };
    let mut heading = vec![
        Span::styled(
            format!("{} ≥ {threshold} µs", s.view_spikes),
            theme.strong(),
        ),
        Span::styled(quantity, theme.muted()),
    ];
    if !app.filter.trim().is_empty() {
        let filter = format!("  {} {}", s.filter, app.filter.trim());
        heading.push(Span::styled(filter, theme.watch()));
    }
    section(
        buf,
        row(area, 0),
        theme,
        Line::from(heading),
        Line::styled(s.newest_first, theme.muted()),
    );
    if spikes.is_empty() {
        let text = fill(s.no_spikes, 't', &threshold);
        for (i, line) in format::wrap(&text, area.width as usize, 3)
            .into_iter()
            .enumerate()
        {
            put(
                buf,
                row(area, i as u16 + 2),
                &Line::styled(line, theme.muted()),
            );
        }
        return 1;
    }

    let mini = app.tier == Tier::Mini;
    let gap = if app.tier == Tier::Large { 3 } else { 1 };
    // Clock, elapsed, driver, kind, duration, CPU, gap to the previous spike.
    let widths: [u16; 7] = if mini {
        [0, 8, 0, 4, 9, 0, 0]
    } else {
        [8, 9, 0, 4, 11, 4, 9]
    };
    let used: u16 = widths.iter().filter(|w| **w > 0).map(|w| w + gap).sum();
    let driver_width = (area.width - 2).saturating_sub(used).min(44);
    let mut x = area.x + 2;
    let cols: Vec<Col> = widths
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let width = if i == 2 { driver_width } else { w };
            let col = Col {
                x,
                width,
                right: !matches!(i, 0 | 2 | 3),
            };
            if width > 0 {
                x += width + gap;
            }
            col
        })
        .collect();
    let headers = [
        s.time,
        s.since,
        s.driver,
        s.kind,
        if mini { s.unit_us } else { s.duration_us },
        "CPU",
        s.gap,
    ];
    let header = row(area, 1);
    if header.height == 0 {
        return 0;
    }
    for (col, text) in cols.iter().zip(headers) {
        if col.width > 0 {
            col.put(buf, header.y, text, theme.muted());
        }
    }

    let rows = area.height.saturating_sub(2) as usize;
    let selected = app.spike_index(&spikes);
    let offset = scroll_offset(selected, spikes.len(), rows);
    for (i, (_, spike)) in spikes.iter().enumerate().skip(offset).take(rows) {
        let line = row(area, (i - offset) as u16 + 2);
        let metric = Metric::from_kind(spike.kind);
        let started = app.frame().started_at;
        let previous = spikes.get(i + 1).map(|(_, p)| p.elapsed_secs);
        let cells = [
            (
                format::clock(started, spike.elapsed_secs, app.utc_offset_secs),
                theme.muted(),
            ),
            (format::since(spike.elapsed_secs, lang), theme.muted()),
            (spike.driver_name.clone(), theme.text()),
            (metric.label().to_string(), series_style(theme, metric)),
            (
                format::micros(spike.duration_us, lang),
                theme.level(spike.duration_us, theme.text()),
            ),
            (
                spike
                    .cpu
                    .map_or_else(|| MISSING.to_string(), |c| c.to_string()),
                theme.muted(),
            ),
            (
                previous.map_or_else(
                    || MISSING.to_string(),
                    |p| format::interval(spike.elapsed_secs - p, lang),
                ),
                theme.muted(),
            ),
        ];
        for (col, (text, style)) in cols.iter().zip(cells) {
            if col.width > 0 {
                col.put(buf, line.y, &text, style);
            }
        }
        if i == selected {
            mark_selected(buf, line, theme);
        }
    }
    rows
}
