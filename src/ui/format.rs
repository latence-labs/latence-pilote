//! Pure number, time, and log-scale formatting helpers (no terminal I/O).

use crate::model::Lang;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Placeholder for a value that is absent or not statistically meaningful.
pub const MISSING: &str = "·";

/// Number of decades covered by every log axis (1 µs to 10 ms).
const DECADES: f64 = 4.0;

/// Percentiles shown by the UI, each with its own minimum sample size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Percentile {
    P50,
    P95,
    P99,
    P999,
}

impl Percentile {
    /// Minimum number of samples below which the percentile is mostly noise.
    pub const fn min_samples(self) -> u64 {
        match self {
            Self::P50 => 20,
            Self::P95 => 200,
            Self::P99 => 1_000,
            Self::P999 => 10_000,
        }
    }

    /// Returns `value` only when `count` samples are enough to support it.
    pub fn reliable(self, value: f64, count: u64) -> Option<f64> {
        (count >= self.min_samples() && value.is_finite()).then_some(value)
    }

    pub const fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::P50, _) => "p50",
            (Self::P95, _) => "p95",
            (Self::P99, _) => "p99",
            (Self::P999, Lang::En) => "p99.9",
            (Self::P999, Lang::Fr) => "p99,9",
        }
    }
}

fn localize_decimal(text: String, lang: Lang) -> String {
    match lang {
        Lang::En => text,
        Lang::Fr => text.replace('.', ","),
    }
}

/// Fixed-point number with the locale decimal separator.
pub fn decimal(value: f64, digits: usize, lang: Lang) -> String {
    localize_decimal(format!("{value:.digits$}"), lang)
}

/// Integer with locale thousands separators.
pub fn integer(value: u64, lang: Lang) -> String {
    let digits = value.to_string();
    let separator = match lang {
        Lang::En => ',',
        Lang::Fr => ' ',
    };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// Event count shortened to at most six columns.
pub fn compact(value: u64, lang: Lang) -> String {
    let v = value as f64;
    if value < 10_000 {
        integer(value, lang)
    } else if v < 999_500.0 {
        format!("{:.0} k", v / 1e3)
    } else if v < 999.95e6 {
        format!("{} M", decimal(v / 1e6, 1, lang))
    } else {
        format!("{} G", decimal(v / 1e9, 1, lang))
    }
}

/// Exact event count when it fits in `width` columns, shortened otherwise.
pub fn count(value: u64, width: usize, lang: Lang) -> String {
    let exact = integer(value, lang);
    if exact.len() <= width {
        exact
    } else {
        compact(value, lang)
    }
}

/// Duration in microseconds without its unit: one decimal below 100, integer above.
pub fn micros(us: f64, lang: Lang) -> String {
    if !us.is_finite() || us < 0.0 {
        MISSING.to_string()
    } else if us < 99.95 {
        decimal(us, 1, lang)
    } else {
        integer(us.round() as u64, lang)
    }
}

/// Threshold in whole microseconds.
pub fn micros_whole(us: f64, lang: Lang) -> String {
    integer(us.max(0.0).round() as u64, lang)
}

/// Like [`micros`], for a value that may be unavailable.
pub fn micros_opt(us: Option<f64>, lang: Lang) -> String {
    us.map_or_else(|| MISSING.to_string(), |v| micros(v, lang))
}

/// CPU percentage. Tiny non-zero values read `<0.01` instead of a misleading zero.
pub fn percent(value: f64, lang: Lang) -> String {
    if value > 0.0 && value < 0.005 {
        localize_decimal("<0.01".to_string(), lang)
    } else if value < 10.0 {
        decimal(value, 2, lang)
    } else {
        decimal(value, 1, lang)
    }
}

pub fn mebibytes(bytes: u64, lang: Lang) -> String {
    let unit = match lang {
        Lang::En => "MiB",
        Lang::Fr => "Mio",
    };
    format!(
        "{} {unit}",
        decimal(bytes as f64 / (1024.0 * 1024.0), 1, lang)
    )
}

/// Elapsed time as `mm:ss`, or `h:mm:ss` from one hour.
pub fn stopwatch(secs: f64) -> String {
    let total = if secs.is_finite() {
        secs.max(0.0) as u64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Interval between two spikes, with a unit that suits its magnitude.
pub fn interval(secs: f64, lang: Lang) -> String {
    let secs = secs.max(0.0);
    if secs < 0.9995 {
        format!("{:.0} ms", secs * 1000.0)
    } else if secs < 99.95 {
        format!("{} s", decimal(secs, 1, lang))
    } else {
        stopwatch(secs)
    }
}

/// Time since the start of the capture, precise enough to separate neighbouring spikes.
pub fn since(secs: f64, lang: Lang) -> String {
    let secs = secs.max(0.0);
    if secs < 99.995 {
        format!("{} s", decimal(secs, 2, lang))
    } else {
        stopwatch(secs)
    }
}

/// Wall-clock time of day `elapsed_secs` after `start`, shifted by the local UTC offset.
pub fn clock(start: SystemTime, elapsed_secs: f64, utc_offset_secs: i64) -> String {
    let elapsed = Duration::try_from_secs_f64(elapsed_secs.max(0.0)).unwrap_or_default();
    let unix = start
        .checked_add(elapsed)
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    let day = (unix + utc_offset_secs).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, day / 60 % 60, day % 60)
}

/// Current local offset from UTC in seconds (0 when the platform does not expose it).
pub fn local_utc_offset_secs() -> i64 {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

        // SAFETY: both calls only fill a by-value `SYSTEMTIME`.
        let (utc, local) = unsafe { (GetSystemTime(), GetLocalTime()) };
        let minutes = |t: &SYSTEMTIME| i64::from(t.wHour) * 60 + i64::from(t.wMinute);
        // Offsets are quarter-hour aligned, so rounding absorbs a minute rollover between calls.
        // Folding into (-12 h, +12 h] is enough because only the time of day is displayed.
        let delta = (minutes(&local) - minutes(&utc) + 7).div_euclid(15) * 15;
        let folded = (delta + 720 - 1).rem_euclid(1440) - 720 + 1;
        folded * 60
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// Truncates to `width` characters, marking the cut with an ellipsis.
pub fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out: String = text.chars().take(width - 1).collect();
    out.push('…');
    out
}

/// Greedy word wrap into at most `max_lines` lines; the last one is truncated if needed.
pub fn wrap(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if width == 0 || max_lines == 0 {
        return lines;
    }
    let mut current = String::new();
    for word in text.split_whitespace() {
        let needed = current.chars().count() + usize::from(!current.is_empty());
        if !current.is_empty() && needed + word.chars().count() > width {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.len() > max_lines {
        let rest = lines.split_off(max_lines - 1).join(" ");
        lines.push(rest);
    }
    lines.iter().map(|l| truncate(l, width)).collect()
}

/// Position on the shared 1 µs..10 ms log axis, clamped to `0.0..=1.0`.
pub fn log_fraction(us: f64) -> f64 {
    if us.is_nan() || us <= 1.0 {
        return 0.0;
    }
    (us.log10() / DECADES).min(1.0)
}

/// Column index of `us` on a log axis `width` cells wide.
pub fn log_column(us: f64, width: usize) -> usize {
    (log_fraction(us) * width.saturating_sub(1) as f64).round() as usize
}

/// One cell of the per-driver latency profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileCell {
    Empty,
    /// `═` between p50 and p99.
    Core,
    /// `─` between p99 and the maximum.
    Tail,
    /// `┤` at the maximum.
    Max,
}

impl ProfileCell {
    pub const fn glyph(self) -> char {
        match self {
            Self::Empty => ' ',
            Self::Core => '═',
            Self::Tail => '─',
            Self::Max => '┤',
        }
    }
}

/// Builds the box-plot profile on the 1 µs..10 ms log axis.
///
/// Unreliable percentiles are never drawn as if they were known: without p99 the core collapses
/// to the p50 cell, and without p50 only the maximum is shown.
pub fn profile(p50: Option<f64>, p99: Option<f64>, max: f64, width: usize) -> Vec<ProfileCell> {
    let mut cells = vec![ProfileCell::Empty; width];
    if width == 0 || max.is_nan() || max <= 0.0 {
        return cells;
    }
    let max_col = log_column(max, width);
    if let Some(p50) = p50 {
        let start = log_column(p50, width).min(max_col);
        let core_end = log_column(p99.unwrap_or(p50), width).clamp(start, max_col);
        cells[start..=core_end].fill(ProfileCell::Core);
        cells[core_end + 1..=max_col].fill(ProfileCell::Tail);
    }
    cells[max_col] = ProfileCell::Max;
    cells
}

/// Height in eighths of a cell of a log-scaled bar in a chart `rows` cells high.
/// Any observed event stays visible with at least one eighth.
pub fn spark_eighths(us: f64, rows: usize) -> usize {
    if us.is_nan() || us <= 0.0 {
        return 0;
    }
    ((log_fraction(us) * (rows * 8) as f64).round() as usize).max(1)
}

/// Lower-block glyph for `0..=8` eighths.
pub fn block_glyph(eighths: usize) -> char {
    const BLOCKS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    BLOCKS[eighths.min(8)]
}

/// Horizontal bar for a count on a log scale, so rare slow classes remain visible next to
/// classes that are orders of magnitude more frequent.
pub fn count_bar(count: u64, max: u64, width: usize) -> String {
    const PARTIAL: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];
    if count == 0 || max == 0 || width == 0 {
        return String::new();
    }
    let fraction = (count as f64 + 1.0).ln() / (max as f64 + 1.0).ln();
    let eighths = ((fraction * (width * 8) as f64).round() as usize).clamp(1, width * 8);
    let mut bar = "█".repeat(eighths / 8);
    if !eighths.is_multiple_of(8) {
        bar.push(PARTIAL[eighths % 8]);
    }
    bar
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_need_enough_samples() {
        for (p, min) in [
            (Percentile::P50, 20),
            (Percentile::P95, 200),
            (Percentile::P99, 1_000),
            (Percentile::P999, 10_000),
        ] {
            assert_eq!(p.reliable(42.0, min - 1), None);
            assert_eq!(p.reliable(42.0, min), Some(42.0));
        }
        assert_eq!(micros_opt(None, Lang::En), "·");
    }

    #[test]
    fn numbers_follow_the_locale() {
        assert_eq!(micros(12.34, Lang::En), "12.3");
        assert_eq!(micros(12.34, Lang::Fr), "12,3");
        assert_eq!(micros(99.96, Lang::En), "100");
        assert_eq!(micros(1234.4, Lang::En), "1,234");
        assert_eq!(micros(1234.4, Lang::Fr), "1 234");
        assert_eq!(micros(f64::NAN, Lang::En), "·");
        assert_eq!(integer(1_234_567, Lang::En), "1,234,567");
        assert_eq!(integer(100, Lang::En), "100");
        assert_eq!(compact(9_999, Lang::En), "9,999");
        assert_eq!(compact(123_456, Lang::En), "123 k");
        assert_eq!(compact(999_600, Lang::En), "1.0 M");
        assert_eq!(compact(12_345_678, Lang::Fr), "12,3 M");
        assert_eq!(count(123_456, 7, Lang::Fr), "123 456");
        assert_eq!(count(1_234_567, 7, Lang::Fr), "1,2 M");
        assert_eq!(percent(0.001, Lang::Fr), "<0,01");
        assert_eq!(percent(0.0, Lang::En), "0.00");
        assert_eq!(mebibytes(3 * 1024 * 1024, Lang::Fr), "3,0 Mio");
    }

    #[test]
    fn times_are_formatted() {
        assert_eq!(stopwatch(83.9), "01:23");
        assert_eq!(stopwatch(3_723.0), "1:02:03");
        assert_eq!(interval(0.25, Lang::Fr), "250 ms");
        assert_eq!(interval(0.9999, Lang::En), "1.0 s");
        assert_eq!(interval(2.5, Lang::Fr), "2,5 s");
        assert_eq!(interval(125.0, Lang::En), "02:05");
        let start = UNIX_EPOCH + Duration::from_secs(86_400 + 23 * 3600 + 59 * 60);
        assert_eq!(clock(start, 61.5, 0), "00:00:01");
        assert_eq!(clock(start, 0.0, 3600), "00:59:00");
        assert_eq!(clock(UNIX_EPOCH, 0.0, -3600), "23:00:00");
        assert_eq!(clock(UNIX_EPOCH, f64::INFINITY, 0), "00:00:00");
    }

    #[test]
    fn local_offset_is_plausible() {
        let offset = local_utc_offset_secs();
        assert!((-43_200..=43_200).contains(&offset));
        assert_eq!(offset % 900, 0);
    }

    #[test]
    fn log_axis_places_decades_evenly() {
        assert_eq!(log_column(0.0, 41), 0);
        assert_eq!(log_column(1.0, 41), 0);
        assert_eq!(log_column(10.0, 41), 10);
        assert_eq!(log_column(100.0, 41), 20);
        assert_eq!(log_column(1_000.0, 41), 30);
        assert_eq!(log_column(10_000.0, 41), 40);
        assert_eq!(log_column(1e9, 41), 40);
        assert_eq!(log_fraction(f64::NAN), 0.0);
    }

    fn draw(p50: Option<f64>, p99: Option<f64>, max: f64, width: usize) -> String {
        profile(p50, p99, max, width)
            .into_iter()
            .map(ProfileCell::glyph)
            .collect()
    }

    #[test]
    fn profile_draws_core_tail_and_max() {
        assert_eq!(
            draw(Some(10.0), Some(100.0), 1_000.0, 17),
            "    ═════───┤    "
        );
        assert_eq!(draw(Some(10.0), None, 1_000.0, 17), "    ═───────┤    ");
        assert_eq!(draw(None, None, 1_000.0, 17), "            ┤    ");
        assert_eq!(draw(Some(1.0), Some(1.0), 1.0, 9), "┤        ");
        assert_eq!(draw(None, None, 0.0, 5), "     ");
        assert_eq!(draw(Some(1.0), Some(2.0), 5.0, 0), "");
        assert_eq!(draw(Some(5e4), Some(6e4), 7e4, 5), "    ┤");
    }

    #[test]
    fn sparkline_and_bars_keep_rare_values_visible() {
        assert_eq!(spark_eighths(0.0, 4), 0);
        assert_eq!(spark_eighths(0.3, 4), 1);
        assert_eq!(spark_eighths(100.0, 4), 16);
        assert_eq!(spark_eighths(1e6, 4), 32);
        assert_eq!(count_bar(0, 1_000_000, 20), "");
        assert!(!count_bar(1, 1_000_000, 20).is_empty());
        assert_eq!(count_bar(1_000_000, 1_000_000, 20), "█".repeat(20));
    }

    #[test]
    fn text_fits_its_column() {
        assert_eq!(truncate("nvlddmkm.sys", 20), "nvlddmkm.sys");
        assert_eq!(truncate("nvlddmkm.sys", 6), "nvldd…");
        assert_eq!(truncate("abc", 0), "");
        assert_eq!(wrap("un deux trois", 7, 3), ["un deux", "trois"]);
        assert_eq!(wrap("un deux trois quatre", 7, 2), ["un deux", "trois …"]);
        assert!(wrap("x", 0, 2).is_empty());
    }
}
