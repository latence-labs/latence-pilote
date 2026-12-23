//! Interactive terminal UI: event loop, refresh cadence, and command dispatch.

mod app;
mod format;
mod i18n;
mod notes_fr;
mod term;
#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;
mod theme;
mod view;

use crate::model::{ColorMode, Command, Engine, Lang, ThemeName};
use crate::{runner, sysinfo};
use app::{App, Effect};
use ratatui::crossterm::event::{self, Event};
use ratatui::crossterm::style::force_color_output;
use std::io;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use term::TermGuard;
use theme::{resolve_depth, Theme};

/// Minimum delay between two draws triggered by input (15 Hz).
const INPUT_FRAME: Duration = Duration::from_millis(66);
/// Upper bound on a wait, so that Ctrl+C and console close are noticed quickly.
const STOP_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug)]
pub struct UiConfig {
    pub lang: Lang,
    pub color: ColorMode,
    pub theme: ThemeName,
    pub ascii: bool,
    pub quiet: bool,
}

/// Runs the interactive UI until the user quits, then asks the engine to shut down.
pub fn run(engine: &dyn Engine, config: UiConfig) -> io::Result<()> {
    sysinfo::lower_current_thread_priority();
    let depth = resolve_depth(config.color, cfg!(windows), |key| std::env::var(key).ok());
    if config.color != ColorMode::Auto {
        // crossterm applies `NO_COLOR` on its own; an explicit `--color` must win over it.
        force_color_output(config.color != ColorMode::Never);
    }
    let theme = Theme::new(config.theme, depth, config.ascii);
    let offset = format::local_utc_offset_secs();
    let mut app = App::new(config, theme, offset, engine.latest());

    let result = TermGuard::enter().and_then(|mut guard| event_loop(&mut guard, engine, &mut app));
    engine.send(Command::Shutdown);
    result
}

fn event_loop(guard: &mut TermGuard, engine: &dyn Engine, app: &mut App) -> io::Result<()> {
    let stop = runner::global_stop_flag();
    let mut last_read = Instant::now();
    let mut last_draw: Option<Instant> = None;
    let mut dirty = true;

    while !app.should_quit && !stop.load(Ordering::Acquire) {
        if term::panicked() {
            return Err(io::Error::other("a background thread panicked"));
        }

        let now = Instant::now();
        dirty |= app.tick(now);
        while let Some(notice) = engine.try_notice() {
            app.on_notice(notice, now);
            // Show the effect of the command together with its acknowledgement.
            app.set_frame(engine.latest());
            dirty = true;
        }
        if now.duration_since(last_read) >= app.data_interval() {
            last_read = now;
            dirty |= app.set_frame(engine.latest());
        }

        let draw_wait = last_draw.map_or(Duration::ZERO, |t| {
            INPUT_FRAME.saturating_sub(now.duration_since(t))
        });
        if dirty && draw_wait.is_zero() {
            guard.terminal.draw(|frame| view::draw(frame, app))?;
            last_draw = Some(now);
            dirty = false;
        }

        let mut wait = app
            .data_interval()
            .saturating_sub(now.duration_since(last_read))
            .min(STOP_POLL);
        if dirty {
            wait = wait.min(draw_wait);
        }
        if let Some(toast) = &app.toast {
            wait = wait.min(toast.expires.saturating_duration_since(now));
        }
        // Drain everything already queued so held keys never lag behind the display.
        let mut ready = event::poll(wait)?;
        while ready && !app.should_quit {
            let now = Instant::now();
            match event::read()? {
                Event::Key(key) => {
                    let effect = app.on_key(key, now);
                    apply(effect, app, engine, elevate, now);
                    dirty = true;
                }
                Event::Resize(..) => dirty = true,
                Event::FocusGained => app.focused = true,
                Event::FocusLost => app.focused = false,
                _ => {}
            }
            ready = event::poll(Duration::ZERO)?;
        }
    }
    Ok(())
}

/// Restarts the tool elevated, unless it already is: a new prompt would not change anything.
fn elevate() -> Result<(), String> {
    if sysinfo::is_elevated() {
        return Err("already running as administrator".to_string());
    }
    sysinfo::relaunch_elevated()
}

/// Carries out the side effect requested by a key press.
fn apply(
    effect: Effect,
    app: &mut App,
    engine: &dyn Engine,
    elevate: impl FnOnce() -> Result<(), String>,
    now: Instant,
) {
    match effect {
        Effect::None => {}
        Effect::Send(command) => engine.send(command),
        Effect::Elevate => match elevate() {
            Ok(()) => app.should_quit = true,
            Err(reason) => {
                let text = format!("{} {reason}", app.strings().toast_failed);
                app.notify(text, true, now);
            }
        },
    }
}
