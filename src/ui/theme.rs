//! Color capability detection, palettes, and glyph policy for the interactive UI.

use crate::model::{ColorMode, EffectiveVerdict, ThemeName};
use etw_dpc::{HIGH_THRESHOLD_US, WATCH_THRESHOLD_US};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

/// Color depth actually emitted to the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    TrueColor,
    Ansi256,
    Ansi16,
    Mono,
}

/// Resolves the effective color depth. An explicit `--color` always wins, then `NO_COLOR`,
/// then terminal hints.
pub fn resolve_depth<F>(mode: ColorMode, windows: bool, env: F) -> Depth
where
    F: Fn(&str) -> Option<String>,
{
    match mode {
        ColorMode::TrueColor => return Depth::TrueColor,
        ColorMode::Ansi256 => return Depth::Ansi256,
        ColorMode::Ansi16 => return Depth::Ansi16,
        ColorMode::Never => return Depth::Mono,
        ColorMode::Auto => {}
    }
    if env("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return Depth::Mono;
    }
    let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
    if term == "dumb" {
        return Depth::Mono;
    }
    let colorterm = env("COLORTERM").unwrap_or_default().to_ascii_lowercase();
    if colorterm.contains("truecolor")
        || colorterm.contains("24bit")
        || env("WT_SESSION").is_some_and(|v| !v.is_empty())
    {
        return Depth::TrueColor;
    }
    if term.contains("256color") {
        return Depth::Ansi256;
    }
    // The Windows 10+ console host renders 24-bit color and does not set `TERM`.
    if windows && term.is_empty() {
        return Depth::TrueColor;
    }
    Depth::Ansi16
}

/// Semantic palette. `Color::Reset` means "leave the terminal default".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Palette {
    bg: Color,
    text: Color,
    muted: Color,
    faint: Color,
    rule: Color,
    dpc: Color,
    isr: Color,
    ok: Color,
    watch: Color,
    critical: Color,
    selection: Color,
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const MONO: Palette = Palette {
    bg: Color::Reset,
    text: Color::Reset,
    muted: Color::Reset,
    faint: Color::Reset,
    rule: Color::Reset,
    dpc: Color::Reset,
    isr: Color::Reset,
    ok: Color::Reset,
    watch: Color::Reset,
    critical: Color::Reset,
    selection: Color::Reset,
};

const fn palette(name: ThemeName, depth: Depth) -> Palette {
    match (depth, name) {
        (Depth::Mono, _) => MONO,
        (Depth::TrueColor, ThemeName::Dark) => Palette {
            bg: rgb(0x101418),
            text: rgb(0xD6DCE0),
            muted: rgb(0x8A959E),
            faint: rgb(0x5E6A73),
            rule: rgb(0x2C343B),
            dpc: rgb(0x5CC8D7),
            isr: rgb(0xB79CF0),
            ok: rgb(0x7FC08A),
            watch: rgb(0xE5B04A),
            critical: rgb(0xF5716A),
            selection: rgb(0x222C35),
        },
        (Depth::TrueColor, ThemeName::Light) => Palette {
            bg: rgb(0xF4F6F7),
            text: rgb(0x1B2227),
            muted: rgb(0x56626B),
            faint: rgb(0x87929A),
            rule: rgb(0xCBD2D7),
            dpc: rgb(0x006C7A),
            isr: rgb(0x6A45B8),
            ok: rgb(0x18682F),
            watch: rgb(0x855400),
            critical: rgb(0xB8231C),
            selection: rgb(0xDAE3E8),
        },
        (Depth::Ansi256, ThemeName::Dark) => Palette {
            bg: Color::Indexed(233),
            text: Color::Indexed(253),
            muted: Color::Indexed(246),
            faint: Color::Indexed(241),
            rule: Color::Indexed(237),
            dpc: Color::Indexed(80),
            isr: Color::Indexed(141),
            ok: Color::Indexed(114),
            watch: Color::Indexed(179),
            critical: Color::Indexed(203),
            selection: Color::Indexed(236),
        },
        (Depth::Ansi256, ThemeName::Light) => Palette {
            bg: Color::Indexed(255),
            text: Color::Indexed(235),
            muted: Color::Indexed(240),
            faint: Color::Indexed(245),
            rule: Color::Indexed(251),
            dpc: Color::Indexed(24),
            isr: Color::Indexed(55),
            ok: Color::Indexed(22),
            watch: Color::Indexed(94),
            critical: Color::Indexed(124),
            selection: Color::Indexed(253),
        },
        // 16-color terminals own their background, so only foregrounds are set.
        (Depth::Ansi16, ThemeName::Dark) => Palette {
            bg: Color::Reset,
            text: Color::Reset,
            muted: Color::Gray,
            faint: Color::DarkGray,
            rule: Color::DarkGray,
            dpc: Color::LightCyan,
            isr: Color::LightMagenta,
            ok: Color::LightGreen,
            watch: Color::LightYellow,
            critical: Color::LightRed,
            selection: Color::Reset,
        },
        (Depth::Ansi16, ThemeName::Light) => Palette {
            bg: Color::Reset,
            text: Color::Reset,
            muted: Color::DarkGray,
            faint: Color::DarkGray,
            rule: Color::DarkGray,
            dpc: Color::Blue,
            isr: Color::Magenta,
            ok: Color::Green,
            watch: Color::Yellow,
            critical: Color::Red,
            selection: Color::Reset,
        },
    }
}

/// Ready-to-use semantic styles.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    depth: Depth,
    pal: Palette,
    pub ascii: bool,
}

impl Theme {
    pub const fn new(name: ThemeName, depth: Depth, ascii: bool) -> Self {
        Self {
            depth,
            pal: palette(name, depth),
            ascii,
        }
    }

    const fn mono(&self) -> bool {
        matches!(self.depth, Depth::Mono)
    }

    pub fn base(&self) -> Style {
        Style::new().fg(self.pal.text).bg(self.pal.bg)
    }

    pub fn text(&self) -> Style {
        Style::new().fg(self.pal.text)
    }

    pub fn strong(&self) -> Style {
        self.text().add_modifier(Modifier::BOLD)
    }

    pub fn muted(&self) -> Style {
        Style::new().fg(self.pal.muted)
    }

    pub fn faint(&self) -> Style {
        let style = Style::new().fg(self.pal.faint);
        if self.mono() {
            style.add_modifier(Modifier::DIM)
        } else {
            style
        }
    }

    pub fn rule(&self) -> Style {
        let style = Style::new().fg(self.pal.rule);
        if self.mono() {
            style.add_modifier(Modifier::DIM)
        } else {
            style
        }
    }

    pub fn dpc(&self) -> Style {
        Style::new().fg(self.pal.dpc)
    }

    pub fn isr(&self) -> Style {
        Style::new().fg(self.pal.isr)
    }

    pub fn ok(&self) -> Style {
        Style::new().fg(self.pal.ok)
    }

    pub fn watch(&self) -> Style {
        Style::new().fg(self.pal.watch)
    }

    pub fn critical(&self) -> Style {
        Style::new()
            .fg(self.pal.critical)
            .add_modifier(Modifier::BOLD)
    }

    /// Full-row selection highlight.
    pub fn selection(&self) -> Style {
        if matches!(self.depth, Depth::Mono | Depth::Ansi16) {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new().bg(self.pal.selection)
        }
    }

    pub fn banner(&self) -> Style {
        self.strong().add_modifier(Modifier::REVERSED)
    }

    pub fn banner_watch(&self) -> Style {
        self.watch()
            .add_modifier(Modifier::BOLD | Modifier::REVERSED)
    }

    /// Style for a duration, or `normal` below the watch threshold.
    pub fn level(&self, us: f64, normal: Style) -> Style {
        if us >= HIGH_THRESHOLD_US {
            self.critical()
        } else if us >= WATCH_THRESHOLD_US {
            self.watch().add_modifier(Modifier::BOLD)
        } else {
            normal
        }
    }

    pub fn verdict(&self, verdict: EffectiveVerdict) -> Style {
        let style = match verdict {
            EffectiveVerdict::Pending => self.muted(),
            EffectiveVerdict::Ok => self.ok(),
            EffectiveVerdict::Partial | EffectiveVerdict::Watch => self.watch(),
            EffectiveVerdict::Critical => self.critical(),
        };
        style.add_modifier(Modifier::BOLD)
    }
}

/// Rewrites every non-ASCII cell to a one-column ASCII equivalent (`--ascii`).
///
/// Running once over the finished buffer keeps the views free of glyph conditionals and
/// guarantees that driver names or translated text cannot leak Unicode either.
pub fn asciify(buf: &mut Buffer) {
    for i in 0..buf.content.len() {
        let symbol = buf.content[i].symbol();
        if symbol.is_ascii() {
            continue;
        }
        let c = symbol.chars().next().unwrap_or(' ');
        // `≥` needs two columns, taken from an adjacent space, to stay an exact statement.
        if c == '≥' && buf.content.get(i + 1).is_some_and(|n| n.symbol() == " ") {
            buf.content[i].set_char('>');
            buf.content[i + 1].set_char('=');
        } else if c == '≥' && i > 0 && buf.content[i - 1].symbol() == " " {
            buf.content[i - 1].set_char('>');
            buf.content[i].set_char('=');
        } else {
            buf.content[i].set_char(ascii_equivalent(c));
        }
    }
}

fn ascii_equivalent(c: char) -> char {
    match c {
        '─' | '–' | '—' | '−' => '-',
        '═' => '=',
        '┤' | '│' => '|',
        '┊' => ':',
        '·' => '.',
        '●' => '*',
        '▁' => '.',
        '▂' => ':',
        '▃' => '-',
        '▄' => '=',
        '▅' => '+',
        '▆' => '*',
        '▇' => '%',
        '█' | '▉' | '▊' | '▋' | '▌' | '▍' | '▎' | '▏' => '#',
        '▸' | '→' | '›' => '>',
        '←' | '‹' => '<',
        '▼' | '↓' => 'v',
        '▲' | '↑' => '^',
        '…' => '~',
        '×' => 'x',
        'µ' | 'μ' => 'u',
        '’' | '‘' => '\'',
        '«' | '»' | '“' | '”' => '"',
        'à' | 'â' | 'ä' | 'á' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'œ' => 'o',
        'À' | 'Â' => 'A',
        'Ç' => 'C',
        'É' | 'È' | 'Ê' => 'E',
        'Î' => 'I',
        'Ô' => 'O',
        'Ù' | 'Û' => 'U',
        '\u{a0}' | '\u{202f}' => ' ',
        _ => '?',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn depth(mode: ColorMode, windows: bool, vars: &[(&str, &str)]) -> Depth {
        resolve_depth(mode, windows, |key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_string())
        })
    }

    #[test]
    fn explicit_color_beats_no_color() {
        let env = [("NO_COLOR", "1"), ("COLORTERM", "truecolor")];
        assert_eq!(depth(ColorMode::Auto, true, &env), Depth::Mono);
        assert_eq!(depth(ColorMode::Ansi256, true, &env), Depth::Ansi256);
        assert_eq!(depth(ColorMode::TrueColor, true, &env), Depth::TrueColor);
        assert_eq!(depth(ColorMode::Never, true, &[]), Depth::Mono);
    }

    #[test]
    fn auto_depth_follows_terminal_hints() {
        let auto = ColorMode::Auto;
        assert_eq!(depth(auto, true, &[]), Depth::TrueColor);
        assert_eq!(depth(auto, false, &[]), Depth::Ansi16);
        assert_eq!(depth(auto, false, &[("TERM", "dumb")]), Depth::Mono);
        assert_eq!(
            depth(auto, false, &[("TERM", "xterm-256color")]),
            Depth::Ansi256
        );
        assert_eq!(
            depth(auto, true, &[("WT_SESSION", "id"), ("NO_COLOR", "")]),
            Depth::TrueColor
        );
    }

    #[test]
    fn mono_never_sets_a_color() {
        let t = Theme::new(ThemeName::Dark, Depth::Mono, false);
        for style in [
            t.base(),
            t.muted(),
            t.dpc(),
            t.isr(),
            t.critical(),
            t.watch(),
            t.selection(),
            t.banner_watch(),
        ] {
            assert!(matches!(style.fg, None | Some(Color::Reset)));
            assert!(matches!(style.bg, None | Some(Color::Reset)));
        }
        assert!(t.selection().add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn levels_use_the_shared_thresholds() {
        let t = Theme::new(ThemeName::Light, Depth::TrueColor, false);
        let normal = t.text();
        assert_eq!(t.level(WATCH_THRESHOLD_US - 0.1, normal), normal);
        assert_eq!(t.level(WATCH_THRESHOLD_US, normal).fg, t.watch().fg);
        assert_eq!(t.level(HIGH_THRESHOLD_US, normal), t.critical());
    }

    fn luminance(color: Color) -> f64 {
        let Color::Rgb(r, g, b) = color else {
            panic!("expected an RGB color");
        };
        let linear = |c: u8| {
            let v = f64::from(c) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    #[test]
    fn text_colors_keep_readable_contrast_on_both_backgrounds() {
        for name in [ThemeName::Dark, ThemeName::Light] {
            let p = palette(name, Depth::TrueColor);
            for bg in [p.bg, p.selection] {
                for fg in [p.text, p.muted, p.dpc, p.isr, p.ok, p.watch, p.critical] {
                    let (a, b) = (luminance(fg), luminance(bg));
                    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(ratio >= 4.5, "{name:?} {fg:?} on {bg:?}: {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn asciify_leaves_only_ascii() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 24, 1));
        buf.set_string(0, 0, "é═─┤▁█µ…▼日 ≥ 500 ≥500", Style::new());
        asciify(&mut buf);
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.is_ascii(), "{text}");
        assert!(text.starts_with("e=-|.#u~v?"), "{text}");
        assert!(text.contains(">=500>=500"), "{text}");
    }
}
