//! View 2: log-scaled latency classes for one driver or for the whole trace.

use super::{
    columns, mark_selected, put, row, scroll_offset, section, series_style, stats_table, Col,
};
use crate::model::Lang;
use crate::ui::app::{App, Series, Tier};
use crate::ui::format::{self, Percentile};
use crate::ui::i18n::fill;
use etw_dpc::{DriverStats, HistogramBucket};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

const LIST_WIDTH: u16 = 34;
/// Heading, header, and one series.
const STATS_ROWS: u16 = 3;

/// Draws the view and returns the number of list rows used by page keys.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> usize {
    let drivers = app.visible_drivers();
    let selected = app.driver_index(&drivers);
    let mut main = area;
    let mut page = 10;
    if app.tier == Tier::Large {
        let list = Rect {
            width: LIST_WIDTH,
            ..area
        };
        page = driver_list(buf, list, app, &drivers, selected);
        main.x += LIST_WIDTH + 3;
        main.width -= LIST_WIDTH + 3;
    }

    let (s, theme) = (app.strings(), app.theme);
    let (name, series) = match drivers.get(selected) {
        Some(d) if !app.global_scope => (d.driver_name.as_str(), Series::of_driver(d, app.metric)),
        _ => (
            s.all_drivers,
            Series::of_trace(&app.frame().trace, app.metric),
        ),
    };
    let samples = format!(
        "  {} {}",
        format::integer(series.count, app.lang),
        s.samples
    );
    let color = series_style(theme, app.metric);
    section(
        buf,
        row(main, 0),
        theme,
        Line::from(vec![
            Span::styled(name, theme.strong()),
            Span::styled(
                format!("  {}", app.metric.label()),
                color.add_modifier(Modifier::BOLD),
            ),
            Span::styled(samples, theme.muted()),
        ]),
        Line::styled(s.log_scale, theme.muted()),
    );
    let mut bars = Rect {
        y: main.y + 1,
        height: main.height - 1,
        ..main
    };
    if series.count == 0 {
        let text = fill(s.no_samples, 'k', app.metric.label());
        for (i, line) in format::wrap(&text, bars.width as usize, 2)
            .into_iter()
            .chain([s.switch_metric.to_string()])
            .enumerate()
        {
            put(
                buf,
                row(bars, i as u16 + 1),
                &Line::styled(line, theme.muted()),
            );
        }
        return page;
    }
    if app.tier != Tier::Mini {
        bars.height -= STATS_ROWS;
        let stats = Rect {
            y: bars.bottom(),
            height: STATS_ROWS,
            ..main
        };
        super::rule(buf, row(stats, 0), theme);
        let table = Rect {
            y: stats.y + 1,
            height: STATS_ROWS - 1,
            ..stats
        };
        stats_table(buf, table, app, &[(app.metric, series)]);
    }
    classes(buf, bars, app, &series);
    page
}

fn driver_list(
    buf: &mut Buffer,
    area: Rect,
    app: &App,
    drivers: &[&DriverStats],
    selected: usize,
) -> usize {
    let (s, theme) = (app.strings(), app.theme);
    section(
        buf,
        row(area, 0),
        theme,
        Line::from(vec![
            Span::styled(s.drivers, theme.strong()),
            Span::styled(format!(" {}", drivers.len()), theme.muted()),
        ]),
        Line::styled(format!("{} µs", s.max), theme.muted()),
    );
    let rows = area.height.saturating_sub(1) as usize;
    let offset = scroll_offset(selected, drivers.len(), rows);
    let [name, max] = columns(area.x + 2, [(area.width - 2 - 9, false), (8, true)]);
    for (i, driver) in drivers.iter().enumerate().skip(offset).take(rows) {
        let line = row(area, (i - offset) as u16 + 1);
        let series = Series::of_driver(driver, app.metric);
        let peak = series.observed(series.max);
        let name_style = if peak.is_some() {
            theme.text()
        } else {
            theme.muted()
        };
        name.put(buf, line.y, &driver.driver_name, name_style);
        let style = peak.map_or(theme.faint(), |v| theme.level(v, theme.text()));
        max.put(buf, line.y, &format::micros_opt(peak, app.lang), style);
        if i == selected && !app.global_scope {
            mark_selected(buf, line, theme);
        }
    }
    rows
}

fn classes(buf: &mut Buffer, area: Rect, app: &App, series: &Series<'_>) {
    let (theme, lang) = (app.theme, app.lang);
    let buckets = series.histogram;
    let rows = area.height as usize;
    // On short terminals keep the slow end, which is what the tool is for.
    let skipped = if buckets.len() > rows {
        let last = buckets.iter().rposition(|b| b.count > 0).unwrap_or(0);
        (last + 1).saturating_sub(rows)
    } else {
        0
    };
    let step = if rows >= buckets.len() * 2 { 2 } else { 1 };
    let mini = app.tier == Tier::Mini;
    let (count_width, share_width, marks_width) = if mini { (7, 6, 0) } else { (9, 7, 14) };
    let fixed = 13 + 1 + 1 + count_width + 1 + share_width + 1 + marks_width;
    let bar_width = area.width.saturating_sub(fixed);
    let [label, bar, count, share, marks]: [Col; 5] = columns(
        area.x,
        [
            (13, true),
            (bar_width, false),
            (count_width, true),
            (share_width, true),
            (marks_width, false),
        ],
    );
    let max = buckets.iter().map(|b| b.count).max().unwrap_or(0);
    let first_row = u16::from(step == 2);
    for (i, bucket) in buckets.iter().skip(skipped).enumerate() {
        let line = row(area, first_row + (i * step) as u16);
        if line.height == 0 {
            break;
        }
        let used = bucket.count > 0;
        let text_style = if used { theme.text() } else { theme.faint() };
        let color = theme.level(bucket.lower_us, series_style(theme, app.metric));
        let name = class_label(bucket, lang);
        let name_style = theme.level(bucket.lower_us, theme.muted());
        label.put(buf, line.y, &name, name_style);
        let blocks = format::count_bar(bucket.count, max, bar_width as usize);
        bar.put(buf, line.y, &blocks, color);
        let number = format::count(bucket.count, count_width as usize, lang);
        count.put(buf, line.y, &number, text_style);
        let pct = bucket.count as f64 * 100.0 / series.count.max(1) as f64;
        let pct = format!("{} %", format::percent(pct, lang));
        share.put(buf, line.y, if used { &pct } else { "" }, theme.muted());
        if !mini {
            let text = marks_in(bucket, series, lang);
            marks.put(buf, line.y, &format!(" {text}"), theme.muted());
        }
    }
}

/// Statistics that fall inside a class, such as `p95 p99`.
fn marks_in(bucket: &HistogramBucket, series: &Series<'_>, lang: Lang) -> String {
    let inside = |us: f64| us >= bucket.lower_us && bucket.upper_us.is_none_or(|hi| us < hi);
    let mut marks: Vec<&str> = [
        Percentile::P50,
        Percentile::P95,
        Percentile::P99,
        Percentile::P999,
    ]
    .into_iter()
    .filter(|p| series.percentile(*p).is_some_and(inside))
    .map(|p| p.label(lang))
    .collect();
    if inside(series.max) {
        marks.push("max");
    }
    // At most two labels fit; the outermost ones say where the range starts and ends.
    match marks.as_slice() {
        [first, _, .., last] => format!("{first}…{last}"),
        _ => marks.join(" "),
    }
}

/// Class bounds in the interface language, built from the numeric limits.
fn class_label(bucket: &HistogramBucket, lang: Lang) -> String {
    let unit = |us: f64| if us >= 1000.0 { "ms" } else { "µs" };
    let number = |us: f64| {
        let value = if us >= 1000.0 { us / 1000.0 } else { us };
        format::integer(value as u64, lang)
    };
    let (lo, hi) = (bucket.lower_us, bucket.upper_us);
    match hi {
        None => format!("≥ {} {}", number(lo), unit(lo)),
        Some(hi) if lo <= 0.0 => format!("< {} {}", number(hi), unit(hi)),
        Some(hi) if unit(lo) == unit(hi) => {
            format!("{}–{} {}", number(lo), number(hi), unit(hi))
        }
        Some(hi) => format!("{} {}–{} {}", number(lo), unit(lo), number(hi), unit(hi)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testkit::frame;

    #[test]
    fn class_labels_are_localized_from_bounds() {
        let labels: Vec<String> = frame()
            .trace
            .dpc_histogram
            .iter()
            .map(|b| class_label(b, Lang::Fr))
            .collect();
        assert_eq!(labels.len(), 12);
        assert_eq!(labels[0], "< 5 µs");
        assert_eq!(labels[6], "200–500 µs");
        assert_eq!(labels[7], "500 µs–1 ms");
        assert_eq!(labels[8], "1–2 ms");
        assert_eq!(labels[11], "≥ 10 ms");
    }
}
