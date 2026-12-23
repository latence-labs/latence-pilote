//! View 1: per-second peaks, sortable driver table with latency profiles, and driver sheet.

use super::{
    columns, mark_selected, put, row, scroll_offset, section, series_style, stats_table, Col,
};
use crate::ui::app::{App, Metric, Series, SortColumn, Tier};
use crate::ui::format::{self, ProfileCell};
use crate::ui::i18n::category;
use crate::ui::notes_fr;
use etw_dpc::{DriverStats, WATCH_THRESHOLD_US};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

/// Heading, statistics header, two series, and two lines of note.
const SHEET_ROWS: u16 = 6;
const AXIS_WIDTH: u16 = 6;

/// Draws the view and returns the number of driver rows on screen.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> usize {
    let mut table = area;
    match app.tier {
        Tier::Large => {
            let chart_rows = if area.height >= 46 { 8 } else { 4 };
            let height = chart_rows + 1;
            let gap = 3;
            let half = (area.width - gap) / 2;
            let left = Rect::new(area.x, area.y, half, height);
            let right = Rect::new(area.right() - half, area.y, half, height);
            timeline(buf, left, app, Metric::Dpc);
            timeline(buf, right, app, Metric::Isr);
            table.y += height;
            table.height -= height;
        }
        Tier::Normal => {
            timeline(buf, Rect { height: 3, ..area }, app, app.metric);
            table.y += 3;
            table.height -= 3;
        }
        Tier::Mini if area.height >= 14 => {
            timeline(buf, Rect { height: 3, ..area }, app, app.metric);
            table.y += 3;
            table.height -= 3;
        }
        Tier::Mini | Tier::TooSmall => {}
    }

    let drivers = app.visible_drivers();
    let selected = app.driver_index(&drivers);
    if app.tier != Tier::Mini {
        let sheet = Rect {
            y: table.bottom() - SHEET_ROWS,
            height: SHEET_ROWS,
            ..table
        };
        table.height -= SHEET_ROWS;
        if let Some(driver) = drivers.get(selected) {
            driver_sheet(buf, sheet, app, driver);
        }
    }
    driver_table(buf, table, app, &drivers, selected)
}

/// Log-scaled column chart, one column per second, newest on the right.
fn timeline(buf: &mut Buffer, area: Rect, app: &App, metric: Metric) {
    let (s, theme, t) = (app.strings(), app.theme, &app.frame().trace);
    let color = series_style(theme, metric);
    let (values, peak) = match metric {
        Metric::Dpc => (&t.timeline_dpc_max_us, t.highest_dpc_us),
        Metric::Isr => (&t.timeline_isr_max_us, t.highest_isr_us),
    };
    let chart = Rect::new(
        area.x + AXIS_WIDTH,
        area.y + 1,
        area.width - AXIS_WIDTH,
        area.height - 1,
    );
    let shown = values.len().min(chart.width as usize);
    let window = format::stopwatch(shown as f64);
    section(
        buf,
        row(area, 0),
        theme,
        Line::from(vec![
            Span::styled(metric.label(), color.patch(theme_bold())),
            Span::styled(format!("  {}  {window}", s.per_second), theme.muted()),
        ]),
        Line::from(vec![
            Span::styled(format!("{} ", s.max), theme.muted()),
            Span::styled(
                format!("{} µs", format::micros(peak, app.lang)),
                theme.level(peak, theme.text()),
            ),
        ]),
    );

    let rows = chart.height as usize;
    let axis = Col {
        x: area.x,
        width: AXIS_WIDTH - 1,
        right: true,
    };
    // The axis spans four decades, so labels name the top edge of evenly spaced rows.
    for (i, label) in ["10 ms", "1 ms", "100", "10"].into_iter().enumerate() {
        if (i * rows).is_multiple_of(4) {
            let y = chart.y + (i * rows / 4) as u16;
            axis.put(buf, y, label, theme.faint());
        }
    }

    let start = values.len() - shown;
    let left = chart.right() - shown as u16;
    for (i, &value) in values[start..].iter().enumerate() {
        let height = format::spark_eighths(value, rows);
        let style = theme.level(value, color);
        for r in 0..rows {
            let below = (rows - 1 - r) * 8;
            let glyph = format::block_glyph(height.saturating_sub(below));
            if glyph != ' ' {
                buf[(left + i as u16, chart.y + r as u16)]
                    .set_char(glyph)
                    .set_style(style);
            }
        }
    }
}

const fn theme_bold() -> ratatui::style::Style {
    ratatui::style::Style::new().add_modifier(ratatui::style::Modifier::BOLD)
}

const fn numeric_width(column: SortColumn) -> u16 {
    match column {
        SortColumn::Name => 0,
        SortColumn::Count | SortColumn::Max => 7,
        _ => 6,
    }
}

fn driver_table(
    buf: &mut Buffer,
    area: Rect,
    app: &App,
    drivers: &[&DriverStats],
    selected: usize,
) -> usize {
    let (s, theme) = (app.strings(), app.theme);
    let arrow = if app.descending { "▼" } else { "▲" };
    let mut heading = vec![
        Span::styled(s.drivers, theme.strong()),
        Span::styled(format!(" {}", drivers.len()), theme.muted()),
    ];
    if !app.filter.trim().is_empty() {
        let filter = format!("  {} {}", s.filter, app.filter.trim());
        heading.push(Span::styled(filter, theme.watch()));
    }
    let order = vec![
        Span::styled(
            app.metric.label(),
            series_style(theme, app.metric).patch(theme_bold()),
        ),
        Span::styled(
            format!("  {} {} {arrow}", s.sort, app.sort.label(app.lang)),
            theme.muted(),
        ),
    ];
    section(
        buf,
        row(area, 0),
        theme,
        Line::from(heading),
        Line::from(order),
    );

    // Layout: marker, name, numbers up to Max, profile, remaining numbers.
    let visible = SortColumn::visible(app.tier);
    let numbers: u16 = visible
        .iter()
        .filter(|c| **c != SortColumn::Name)
        .map(|c| numeric_width(*c) + 1)
        .sum();
    let flexible = area.width - 2 - numbers;
    let (name_width, profile_width) = match app.tier {
        Tier::Mini | Tier::TooSmall => (flexible, 0),
        Tier::Normal => (20, flexible - 20 - 2),
        Tier::Large => {
            let name = (flexible * 9 / 20).clamp(22, 32);
            (name, flexible - name - 2)
        }
    };
    let [name_col] = columns(area.x + 2, [(name_width, false)]);
    let mut cols = Vec::with_capacity(visible.len());
    let mut profile_x = 0;
    let mut x = name_col.x + name_width;
    for column in visible {
        if *column == SortColumn::Name {
            cols.push((*column, name_col));
            continue;
        }
        let width = numeric_width(*column);
        cols.push((
            *column,
            Col {
                x: x + 1,
                width,
                right: true,
            },
        ));
        x += width + 1;
        if *column == SortColumn::Max && profile_width > 0 {
            profile_x = x + 2;
            x += profile_width + 2;
        }
    }

    let header = row(area, 1);
    if header.height == 0 {
        return 0;
    }
    for (column, col) in &cols {
        let style = if *column == app.sort {
            theme.strong()
        } else {
            theme.muted()
        };
        let label = if *column == app.sort {
            format!("{}{arrow}", column.label(app.lang))
        } else {
            column.label(app.lang).to_string()
        };
        col.put(buf, header.y, &label, style);
    }
    let profile_area = |y: u16| Rect::new(profile_x, y, profile_width, 1);
    if profile_width > 0 {
        profile_axis(buf, profile_area(header.y), app);
    }

    let rows = area.height.saturating_sub(2) as usize;
    let offset = scroll_offset(selected, drivers.len(), rows);
    for (i, driver) in drivers.iter().enumerate().skip(offset).take(rows) {
        let line = row(area, (i - offset) as u16 + 2);
        let series = Series::of_driver(driver, app.metric);
        for (column, col) in &cols {
            let (text, style) = cell(app, driver, &series, *column);
            col.put(buf, line.y, &text, style);
        }
        if profile_width > 0 {
            profile(buf, profile_area(line.y), app, &series);
        }
        if i == selected {
            mark_selected(buf, line, theme);
        }
    }
    rows
}

fn cell(
    app: &App,
    driver: &DriverStats,
    series: &Series<'_>,
    column: SortColumn,
) -> (String, ratatui::style::Style) {
    use crate::ui::format::Percentile;
    let (theme, lang) = (app.theme, app.lang);
    let duration = |value: Option<f64>| {
        let style = value.map_or(theme.faint(), |v| theme.level(v, theme.text()));
        (format::micros_opt(value, lang), style)
    };
    match column {
        SortColumn::Name if series.count == 0 => (driver.driver_name.clone(), theme.muted()),
        SortColumn::Name => (driver.driver_name.clone(), theme.text()),
        SortColumn::Count => {
            let width = numeric_width(column) as usize;
            (format::count(series.count, width, lang), theme.muted())
        }
        SortColumn::P50 => duration(series.percentile(Percentile::P50)),
        SortColumn::P95 => duration(series.percentile(Percentile::P95)),
        SortColumn::P99 => duration(series.percentile(Percentile::P99)),
        SortColumn::P999 => duration(series.percentile(Percentile::P999)),
        SortColumn::Max => duration(series.observed(series.max)),
        SortColumn::Over if series.over_watch == 0 => ("0".to_string(), theme.faint()),
        SortColumn::Over => (
            format::compact(series.over_watch, lang),
            theme.level(WATCH_THRESHOLD_US, theme.text()),
        ),
        SortColumn::Cpu => {
            let pct = app.frame().driver_cpu_pct(driver.total_exec_us);
            (format::percent(pct, lang), theme.muted())
        }
    }
}

/// Decade labels above the profile column. Labels that would touch another one are left out.
fn profile_axis(buf: &mut Buffer, area: Rect, app: &App) {
    let width = area.width as usize;
    let mut taken = vec![false; width];
    // Both ends first, then the decades that help most.
    for (us, label) in [
        (1.0, "1 µs"),
        (10_000.0, "10 ms"),
        (100.0, "100"),
        (1_000.0, "1 ms"),
        (10.0, "10"),
    ] {
        let len = label.chars().count();
        let x = format::log_column(us, width).min(width.saturating_sub(len));
        let around = x.saturating_sub(1)..(x + len + 1).min(width);
        if len > width || taken[around].contains(&true) {
            continue;
        }
        taken[x..x + len].fill(true);
        let tick = Rect::new(area.x + x as u16, area.y, len as u16, 1);
        put(buf, tick, &Line::styled(label, app.theme.faint()));
    }
}

/// Signature element: box plot of one driver, with the watch threshold as a limit line.
fn profile(buf: &mut Buffer, area: Rect, app: &App, series: &Series<'_>) {
    use crate::ui::format::Percentile;
    let theme = app.theme;
    let width = area.width as usize;
    let cells = format::profile(
        series.percentile(Percentile::P50),
        series.percentile(Percentile::P99),
        series.max,
        width,
    );
    let limit = format::log_column(WATCH_THRESHOLD_US, width);
    for (i, cell) in cells.into_iter().enumerate() {
        let (glyph, style) = match cell {
            ProfileCell::Empty if i == limit => ('┊', theme.rule()),
            ProfileCell::Empty => continue,
            ProfileCell::Core => (cell.glyph(), series_style(theme, app.metric)),
            ProfileCell::Tail => (cell.glyph(), theme.muted()),
            ProfileCell::Max => (cell.glyph(), theme.level(series.max, theme.strong())),
        };
        buf[(area.x + i as u16, area.y)]
            .set_char(glyph)
            .set_style(style);
    }
}

fn driver_sheet(buf: &mut Buffer, area: Rect, app: &App, driver: &DriverStats) {
    let theme = app.theme;
    let (label, note) = notes_fr::describe(driver, app.lang);
    section(
        buf,
        row(area, 0),
        theme,
        Line::from(vec![
            Span::styled(driver.driver_name.as_str(), theme.strong()),
            Span::styled(format!("  {label}"), theme.text()),
        ]),
        Line::styled(category(&driver.category, app.lang), theme.muted()),
    );
    let stats = Rect {
        y: area.y + 1,
        height: 3,
        ..area
    };
    let rows = [Metric::Dpc, Metric::Isr].map(|m| (m, Series::of_driver(driver, m)));
    stats_table(buf, stats, app, &rows);
    for (i, text) in format::wrap(&note, area.width as usize, 2)
        .into_iter()
        .enumerate()
    {
        put(
            buf,
            row(area, 4 + i as u16),
            &Line::styled(text, theme.muted()),
        );
    }
}
