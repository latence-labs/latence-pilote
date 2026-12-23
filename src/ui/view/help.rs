//! Help overlay: complete keyboard map and how to read the latency profile.

use super::{popup, put, row};
use crate::ui::app::{App, Metric};
use crate::ui::format::{self, ProfileCell, MISSING};
use crate::ui::i18n::fill;
use etw_dpc::WATCH_THRESHOLD_US;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

const WIDTH: u16 = 76;
const KEY_WIDTH: usize = 20;

/// Draws the overlay and returns the page size and the clamped scroll offset.
pub fn draw(buf: &mut Buffer, screen: Rect, app: &App, scroll: usize) -> (usize, usize) {
    let theme = app.theme;
    let lines = content(app, screen.width.saturating_sub(4).min(WIDTH) as usize);
    let available = screen.height.saturating_sub(4);
    let height = (lines.len() as u16).min(available);
    let area = popup(buf, screen, WIDTH, height, theme);
    let rows = area.height as usize;
    let scroll = scroll.min(lines.len().saturating_sub(rows));
    for (i, line) in lines.iter().skip(scroll).take(rows).enumerate() {
        put(buf, row(area, i as u16), line);
    }
    if scroll + rows < lines.len() {
        let more = Line::styled(" ↓", theme.strong());
        super::put_right(buf, row(area, area.height - 1), &more);
    }
    (rows, scroll)
}

fn content(app: &App, width: usize) -> Vec<Line<'static>> {
    let (s, theme) = (app.strings(), app.theme);
    // Long explanations continue under their own column instead of being cut.
    let entry = |head: &str, style: Style, text: &str| -> Vec<Line<'static>> {
        format::wrap(text, width.saturating_sub(KEY_WIDTH), 3)
            .into_iter()
            .enumerate()
            .map(|(i, part)| {
                let head = if i == 0 { head } else { "" };
                Line::from(vec![
                    Span::styled(format!("{head:KEY_WIDTH$}"), style),
                    Span::styled(part, theme.muted()),
                ])
            })
            .collect()
    };
    let keys = [
        ("1 2 3 4", s.help_views),
        ("Tab  Shift+Tab", s.help_tab),
        ("↑ ↓", s.help_move),
        ("PgUp PgDn Home End", s.help_page),
        ("← →  s", s.help_sort),
        (s.key_enter, s.help_enter),
        (s.key_space, s.help_freeze),
        ("/  f", s.help_filter),
        ("m", s.help_metric),
        ("g", s.help_scope),
        ("r", s.help_reset),
        ("n", s.help_new),
        ("e  /  y", s.help_export),
        ("l", s.help_lang),
        ("z", s.help_quiet),
        ("q  Ctrl+C", s.help_quit),
    ];
    let mut lines = vec![Line::styled(s.help_title, theme.strong())];
    for (key, text) in keys {
        lines.extend(entry(key, theme.strong(), text));
    }
    lines.push(Line::default());
    lines.push(Line::styled(s.help_reading, theme.strong()));
    let limit = fill(
        s.help_limit,
        't',
        &format::micros_whole(WATCH_THRESHOLD_US, app.lang),
    );
    let legend = [
        (
            ProfileCell::Core.glyph().to_string().repeat(3),
            super::series_style(theme, Metric::Dpc),
            s.help_core.to_string(),
        ),
        (
            ProfileCell::Tail.glyph().to_string().repeat(3),
            theme.muted(),
            s.help_tail.to_string(),
        ),
        (
            ProfileCell::Max.glyph().to_string(),
            theme.strong(),
            s.help_mark.to_string(),
        ),
        ("┊".to_string(), theme.faint(), limit),
        (
            MISSING.to_string(),
            theme.faint(),
            s.help_missing.to_string(),
        ),
    ];
    for (glyph, style, text) in &legend {
        lines.extend(entry(glyph, *style, text));
    }
    lines
}
