//! Behavior and rendering tests for the interactive UI.

use super::app::{App, Confirm, Metric, Overlay, SortColumn, Tier, View};
use super::testkit::*;
use super::theme::Depth;
use super::{apply, Effect};
use crate::model::{Command, Engine, FailureKind, Lang, LiveFrame, Notice, Phase};
use etw_dpc::{DpcAggregator, EtwIntegrity, PerfEventKind, TraceSnapshot, MAX_RECENT_SPIKES};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::{Color, Modifier};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZES: [(u16, u16); 4] = [(120, 36), (80, 24), (60, 20), (35, 8)];

fn names(app: &App) -> Vec<String> {
    app.visible_drivers()
        .iter()
        .map(|d| d.driver_name.clone())
        .collect()
}

fn selected(app: &App) -> String {
    let drivers = app.visible_drivers();
    drivers[app.driver_index(&drivers)].driver_name.clone()
}

fn next_frame(seq: u64, trace: TraceSnapshot) -> Arc<LiveFrame> {
    Arc::new(LiveFrame {
        seq,
        trace,
        ..frame()
    })
}

/// Presses a key and carries out its effect against `engine`, as the event loop does.
fn drive(app: &mut App, engine: &FakeEngine, code: KeyCode) {
    let effect = press(app, code);
    apply(effect, app, engine, || Ok(()), Instant::now());
    while let Some(notice) = engine.try_notice() {
        app.on_notice(notice, Instant::now());
        app.set_frame(engine.latest());
    }
}

fn toast(app: &App) -> &str {
    app.toast.as_ref().map_or("", |t| t.text.as_str())
}

// --- Sorting, filtering, selection ---

#[test]
fn default_order_is_worst_peak_first() {
    let app = app();
    assert_eq!(app.sort, SortColumn::Max);
    let names = names(&app);
    assert_eq!(names[0], "nvlddmkm.sys");
    // Measured only as ISR, so it has no DPC maximum and sorts last.
    assert_eq!(names.last().unwrap(), "hdaudbus.sys");
}

#[test]
fn arrows_change_the_column_and_s_reverses_it() {
    let mut app = app();
    app.tier = Tier::Normal;
    press(&mut app, KeyCode::Right);
    assert_eq!(app.sort, SortColumn::Cpu);
    press(&mut app, KeyCode::Right);
    assert_eq!((app.sort, app.descending), (SortColumn::Name, false));
    let ascending = names(&app);
    assert!(ascending.is_sorted());
    type_keys(&mut app, "s");
    let mut reversed = names(&app);
    reversed.reverse();
    assert_eq!(reversed, ascending);
    press(&mut app, KeyCode::Left);
    assert_eq!((app.sort, app.descending), (SortColumn::Cpu, true));
}

#[test]
fn unreliable_percentiles_sort_last_in_both_directions() {
    let mut app = app();
    app.sort = SortColumn::P99;
    for descending in [true, false] {
        app.descending = descending;
        let names = names(&app);
        let mut tail = names[names.len() - 4..].to_vec();
        tail.sort();
        // Under 1,000 DPC samples each.
        assert_eq!(
            tail,
            ["hdaudbus.sys", "storport.sys", "vendor.sys", "wdf01000.sys"]
        );
    }
}

#[test]
fn a_sort_column_hidden_by_a_resize_restarts_from_max() {
    let mut app = app();
    app.sort = SortColumn::P999;
    app.tier = Tier::Mini;
    press(&mut app, KeyCode::Right);
    assert_eq!(app.sort, SortColumn::Max);
}

#[test]
fn filter_matches_name_localized_label_and_category() {
    let mut app = app_with(frame(), Lang::Fr, Depth::Mono, false);
    type_keys(&mut app, "/réseau");
    assert_eq!(names(&app), ["ndis.sys"]);
    press(&mut app, KeyCode::Esc);
    assert!(!app.searching);
    assert_eq!(names(&app).len(), 9);
    type_keys(&mut app, "fDXG");
    press(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["dxgkrnl.sys"]);
    assert!(!app.searching);
    press(&mut app, KeyCode::Esc);
    assert!(app.filter.is_empty());
}

#[test]
fn typing_in_the_filter_never_triggers_shortcuts() {
    let mut app = app();
    type_keys(&mut app, "/q1rnzlm&é ?");
    assert_eq!(app.filter, "q1rnzlm&é ?");
    assert!(!app.should_quit && !app.quiet && !app.frozen);
    assert_eq!((app.view, app.lang), (View::Live, Lang::En));
    assert_eq!(app.overlay, Overlay::None);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.filter, "q1rnzlm&é ");
    let now = Instant::now();
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    app.on_key(ctrl('u'), now);
    assert!(app.filter.is_empty());
    // AltGr arrives as Ctrl+Alt on Windows and must type.
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    app.on_key(KeyEvent::new(KeyCode::Char('@'), alt_gr), now);
    assert_eq!(app.filter, "@");
    app.on_key(ctrl('c'), now);
    assert!(app.should_quit);
}

#[test]
fn selection_follows_the_driver_name_across_updates() {
    let mut app = app();
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    let chosen = selected(&app);
    assert_ne!(chosen, "nvlddmkm.sys");

    // The chosen driver becomes the worst one, so its row moves to the top.
    let mut trace = trace();
    for d in &mut trace.drivers {
        if d.driver_name == chosen {
            d.max_dpc_us = 9_000.0;
        }
    }
    assert!(app.set_frame(next_frame(2, trace)));
    assert_eq!(names(&app)[0], chosen);
    assert_eq!(selected(&app), chosen);

    // Hidden by a filter, then back.
    type_keys(&mut app, "/nvidia");
    assert_eq!(selected(&app), "nvlddmkm.sys");
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), chosen);
}

#[test]
fn an_untouched_selection_follows_the_worst_driver() {
    let mut app = app();
    let mut trace = trace();
    trace.drivers[3].max_dpc_us = 9_000.0;
    let worst = trace.drivers[3].driver_name.clone();
    app.set_frame(next_frame(2, trace));
    assert_eq!(selected(&app), worst);
}

#[test]
fn navigation_stays_in_bounds() {
    for view in View::ALL {
        let mut app = app();
        app.view = view;
        for code in [
            KeyCode::Up,
            KeyCode::PageUp,
            KeyCode::End,
            KeyCode::Down,
            KeyCode::PageDown,
            KeyCode::Home,
        ] {
            press(&mut app, code);
            render(&mut app, 80, 24);
        }
    }
    let mut app = app();
    press(&mut app, KeyCode::End);
    assert_eq!(selected(&app), "hdaudbus.sys");
}

// --- Keyboard map ---

#[test]
fn views_open_from_qwerty_azerty_and_tab() {
    for keys in ["1234", "&é\"'", "&É\"'"] {
        let mut app = app();
        app.view = View::System;
        for (key, view) in keys.chars().zip(View::ALL) {
            press(&mut app, KeyCode::Char(key));
            assert_eq!(app.view, view, "key {key}");
        }
    }
    let mut app = app();
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.view, View::System);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.view, View::Live);
}

#[test]
fn toggles_and_help() {
    let mut app = app();
    type_keys(&mut app, "mlz");
    assert_eq!(app.metric, Metric::Isr);
    assert_eq!(app.lang, Lang::Fr);
    assert!(app.quiet);
    type_keys(&mut app, "2g");
    assert!(app.global_scope);
    press(&mut app, KeyCode::Down);
    assert!(!app.global_scope, "moving picks a driver again");
    for open in [KeyCode::Char('?'), KeyCode::Char('h'), KeyCode::F(1)] {
        press(&mut app, open);
        assert!(matches!(app.overlay, Overlay::Help { .. }));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.overlay, Overlay::None);
    }
    type_keys(&mut app, "Q");
    assert!(app.should_quit);
}

#[test]
fn key_releases_are_ignored() {
    let mut app = app();
    let mut key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
    key.kind = KeyEventKind::Release;
    app.on_key(key, Instant::now());
    assert!(!app.should_quit);
}

#[test]
fn enter_opens_the_distribution_of_the_selection() {
    let mut app = app();
    press(&mut app, KeyCode::Down);
    let chosen = selected(&app);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.view, View::Distribution);
    assert_eq!(selected(&app), chosen);

    // The newest spike is an ISR of another driver.
    app.global_scope = true;
    type_keys(&mut app, "3");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.view, View::Distribution);
    assert_eq!(app.metric, Metric::Isr);
    assert!(!app.global_scope);
    assert_eq!(selected(&app), "hdaudbus.sys");
}

// --- Commands ---

#[test]
fn reset_asks_first_and_escape_cancels() {
    let engine = FakeEngine::new(frame());
    let mut app = app();
    drive(&mut app, &engine, KeyCode::Char('r'));
    assert_eq!(app.overlay, Overlay::Confirm(Confirm::Reset));
    assert!(engine.sent.borrow().is_empty());
    drive(&mut app, &engine, KeyCode::Char('n'));
    drive(&mut app, &engine, KeyCode::Char('x'));
    assert_eq!(app.overlay, Overlay::Confirm(Confirm::Reset));
    drive(&mut app, &engine, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None);
    assert!(engine.sent.borrow().is_empty());

    for confirm in [KeyCode::Char('r'), KeyCode::Enter] {
        drive(&mut app, &engine, KeyCode::Char('r'));
        drive(&mut app, &engine, confirm);
        assert_eq!(engine.sent.borrow_mut().pop(), Some("reset"));
        assert_eq!(app.overlay, Overlay::None);
        assert_eq!(toast(&app), "Measurements reset");
    }
}

#[test]
fn new_capture_only_asks_when_data_would_be_lost() {
    let engine = FakeEngine::new(frame());
    let mut app = app();
    drive(&mut app, &engine, KeyCode::Char('n'));
    assert_eq!(app.overlay, Overlay::Confirm(Confirm::Restart));
    drive(&mut app, &engine, KeyCode::Enter);
    assert_eq!(*engine.sent.borrow(), ["restart"]);

    let done = LiveFrame {
        phase: Phase::Finished,
        ..frame()
    };
    let mut app = app_with(done, Lang::En, Depth::Mono, false);
    drive(&mut app, &engine, KeyCode::Char('r'));
    assert_eq!(app.overlay, Overlay::None);
    assert!(toast(&app).contains("press n"));
    drive(&mut app, &engine, KeyCode::Char('n'));
    assert_eq!(*engine.sent.borrow(), ["restart", "restart"]);
}

#[test]
fn freeze_keeps_the_frame_and_exports_what_is_shown() {
    let engine = FakeEngine::new(frame());
    let mut app = app();
    press(&mut app, KeyCode::Char(' '));
    assert!(app.frozen);
    assert!(!app.set_frame(next_frame(2, trace())));
    assert_eq!(app.frame().seq, 1);
    drive(&mut app, &engine, KeyCode::Char('e'));
    assert_eq!(*engine.exported_seq.borrow(), Some(1));
    assert_eq!(toast(&app), "Exported to out");
    drive(&mut app, &engine, KeyCode::Char('y'));
    assert_eq!(*engine.sent.borrow(), ["export", "copy"]);

    app.set_frame(next_frame(3, trace()));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.frame().seq, 3);
}

#[test]
fn a_new_epoch_unfreezes_and_clears_the_spike_selection() {
    let mut app = app();
    app.view = View::Spikes;
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Char(' '));
    let reset = LiveFrame {
        seq: 2,
        epoch: 1,
        ..frame()
    };
    assert!(app.set_frame(Arc::new(reset)));
    assert!(!app.frozen);
    assert_eq!(app.spike_index(&app.visible_spikes()), 0);
}

#[test]
fn nothing_is_exported_without_data() {
    let mut app = app_with(
        failed(FailureKind::Other),
        Lang::En,
        Depth::TrueColor,
        false,
    );
    assert!(matches!(press(&mut app, KeyCode::Char('e')), Effect::None));
    assert_eq!(toast(&app), "Nothing measured yet");
}

#[test]
fn access_denied_offers_elevation_and_quits_only_on_success() {
    let engine = FakeEngine::new(failed(FailureKind::AccessDenied));
    let denied = || {
        app_with(
            failed(FailureKind::AccessDenied),
            Lang::Fr,
            Depth::TrueColor,
            false,
        )
    };
    let mut app = denied();
    let effect = press(&mut app, KeyCode::Enter);
    assert!(matches!(effect, Effect::Elevate));
    let refused = || Err("declined".to_string());
    apply(effect, &mut app, &engine, refused, Instant::now());
    assert!(!app.should_quit);
    assert_eq!(toast(&app), "Échec : declined");

    let mut app = denied();
    let effect = press(&mut app, KeyCode::Enter);
    apply(effect, &mut app, &engine, || Ok(()), Instant::now());
    assert!(app.should_quit);
}

#[test]
fn failed_commands_and_expired_toasts() {
    let mut app = app();
    let now = Instant::now();
    app.on_notice(Notice::Failed("disk full".into()), now);
    assert!(app.toast.as_ref().unwrap().is_error);
    assert_eq!(toast(&app), "Failed: disk full");
    assert!(!app.tick(now + Duration::from_secs(1)));
    assert!(app.tick(now + Duration::from_secs(10)));
    assert!(app.toast.is_none());
}

#[test]
fn refresh_cadence_matches_the_state() {
    let ms = |app: &App| app.data_interval().as_millis();
    let mut app = app();
    assert_eq!(ms(&app), 250);
    app.focused = false;
    assert_eq!(ms(&app), 1_000);
    app.focused = true;
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(ms(&app), 1_000);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('z'));
    assert_eq!(ms(&app), 5_000);
    // A command is acknowledged promptly even in quiet mode, but not forever.
    assert!(matches!(
        press(&mut app, KeyCode::Char('e')),
        Effect::Send(Command::Export(_, _))
    ));
    assert_eq!(ms(&app), 100);
    app.tick(Instant::now() + Duration::from_secs(60));
    assert_eq!(ms(&app), 5_000);

    let done = LiveFrame {
        phase: Phase::Finished,
        ..frame()
    };
    assert_eq!(ms(&app_with(done, Lang::En, Depth::Mono, false)), 1_000);
}

// --- Spikes ---

fn spike_trace(count: u32) -> TraceSnapshot {
    let mut agg = DpcAggregator::continuous();
    for i in 0..count {
        let at = f64::from(i) * 0.25;
        agg.record_with_cpu(Some("a.sys"), PerfEventKind::Dpc, 700.0, at, Some(1));
    }
    agg.snapshot(true, f64::from(count) * 0.25, None)
}

#[test]
fn the_selected_spike_survives_new_ones() {
    let mut app = app();
    app.set_frame(next_frame(2, spike_trace(20)));
    app.view = View::Spikes;
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    let before = app.visible_spikes()[2].1.elapsed_secs;

    app.set_frame(next_frame(3, spike_trace(25)));
    let spikes = app.visible_spikes();
    let index = app.spike_index(&spikes);
    assert_eq!(index, 7);
    assert_eq!(spikes[index].1.elapsed_secs, before);

    // Evicted from the bounded log: fall back to the oldest one kept.
    app.set_frame(next_frame(4, spike_trace(2_000)));
    let spikes = app.visible_spikes();
    assert_eq!(app.spike_index(&spikes), spikes.len() - 1);
}

#[test]
fn a_truncated_spike_log_says_so() {
    let mut app = app();
    app.set_frame(next_frame(2, spike_trace(1_234)));
    app.view = View::Spikes;
    let screen = text(&render(&mut app, 120, 36));
    let expected = format!("{MAX_RECENT_SPIKES} of 1,234");
    assert!(screen.contains(&expected), "{screen}");
    assert!(screen.contains("250 ms"), "{screen}");
}

// --- Rendering ---

#[test]
fn every_view_renders_at_every_reference_size() {
    for (width, height) in SIZES {
        for lang in [Lang::En, Lang::Fr] {
            for (depth, ascii) in [
                (Depth::TrueColor, false),
                (Depth::Ansi16, false),
                (Depth::Mono, false),
                (Depth::Mono, true),
            ] {
                for (key, view) in "1234".chars().zip(View::ALL) {
                    let mut app = app_with(frame(), lang, depth, ascii);
                    press(&mut app, KeyCode::Char(key));
                    let buf = render(&mut app, width, height);
                    let screen = text(&buf);
                    let context = format!("{width}x{height} {lang:?} {depth:?} {ascii}\n{screen}");
                    if ascii {
                        assert!(screen.is_ascii(), "{context}");
                    }
                    if depth == Depth::Mono {
                        let plain = |c: &ratatui::buffer::Cell| {
                            c.fg == Color::Reset && c.bg == Color::Reset
                        };
                        assert!(buf.content.iter().all(plain), "{context}");
                    }
                    if width < 40 {
                        let expected = match lang {
                            Lang::En => "Enlarge the window",
                            Lang::Fr => "Agrandissez la fen",
                        };
                        assert!(screen.contains(expected), "{context}");
                        continue;
                    }
                    let verdict = match lang {
                        Lang::En => "[ CRITICAL ]",
                        Lang::Fr => "[ CRITIQUE ]",
                    };
                    assert!(screen.contains(verdict), "{context}");
                    let expected = match view {
                        View::Live | View::Distribution => "nvlddmkm.sys",
                        View::Spikes => "hdaudbus.sys",
                        View::System => "Example 8-Core Processor",
                    };
                    assert!(screen.contains(expected), "{context}");
                }
            }
        }
    }
}

#[test]
fn no_size_or_state_panics() {
    let states: [fn() -> LiveFrame; 4] = [
        frame,
        || failed(FailureKind::AccessDenied),
        || LiveFrame {
            phase: Phase::Starting,
            trace: TraceSnapshot::default(),
            ..frame()
        },
        || LiveFrame {
            phase: Phase::Failed,
            ..frame()
        },
    ];
    for state in states {
        for overlay in ["", "?", "r", "/zz", "/nv"] {
            for key in ["1", "2", "3", "4"] {
                let mut app = app_with(state(), Lang::Fr, Depth::TrueColor, false);
                type_keys(&mut app, key);
                type_keys(&mut app, overlay);
                for (w, h) in [
                    (1, 1),
                    (39, 40),
                    (40, 10),
                    (40, 24),
                    (79, 30),
                    (80, 23),
                    (80, 24),
                    (109, 60),
                    (110, 30),
                    (200, 10),
                    (250, 70),
                ] {
                    render(&mut app, w, h);
                }
            }
        }
    }
}

#[test]
fn tiers_switch_at_the_documented_sizes() {
    let tier = |w, h| Tier::of(ratatui::layout::Rect::new(0, 0, w, h));
    assert_eq!(tier(110, 30), Tier::Large);
    assert_eq!(tier(109, 30), Tier::Normal);
    assert_eq!(tier(110, 29), Tier::Normal);
    assert_eq!(tier(80, 24), Tier::Normal);
    assert_eq!(tier(79, 24), Tier::Mini);
    assert_eq!(tier(40, 10), Tier::Mini);
    assert_eq!(tier(39, 10), Tier::TooSmall);
    assert_eq!(tier(40, 9), Tier::TooSmall);
}

#[test]
fn live_view_shows_profiles_and_hides_weak_percentiles() {
    let mut app = app();
    let screen = text(&render(&mut app, 120, 36));
    let line = |name: &str| {
        screen
            .lines()
            .find(|l| l.trim_start_matches([' ', '▸']).starts_with(name))
            .unwrap_or_else(|| panic!("{name} missing:\n{screen}"))
            .to_string()
    };
    let gpu = line("nvlddmkm.sys");
    assert!(
        gpu.contains("══") && gpu.contains('─') && gpu.contains('┤'),
        "{gpu}"
    );
    // A single sample: a maximum, no percentile, no box.
    let vendor = line("vendor.sys");
    assert_eq!(vendor.matches('·').count(), 4, "{vendor}");
    assert!(vendor.contains('┤') && !vendor.contains('═'), "{vendor}");
    // 300 samples: p50 and p95 only.
    assert_eq!(line("storport.sys").matches('·').count(), 2);
}

#[test]
fn ascii_profile_uses_the_documented_glyphs() {
    let mut app = app_with(frame(), Lang::En, Depth::Mono, true);
    let screen = text(&render(&mut app, 80, 24));
    let row = screen.lines().find(|l| l.contains("> nvlddmkm")).unwrap();
    assert!(row.contains("==") && row.contains("--|"), "{row}");
}

#[test]
fn a_lossy_capture_is_never_reported_as_clean() {
    let mut agg = DpcAggregator::continuous();
    for i in 0..500 {
        agg.record(Some("a.sys"), PerfEventKind::Dpc, 5.0, f64::from(i) / 100.0);
    }
    let mut trace = agg.snapshot(true, 5.0, None);
    let mut app = app();
    app.set_frame(next_frame(2, trace.clone()));
    let clean = text(&render(&mut app, 80, 24));
    assert!(
        clean.contains("[ OK ]") && clean.contains("lossless"),
        "{clean}"
    );

    trace.integrity = EtwIntegrity {
        events_lost: 12,
        buffers_lost: 1,
        ..trace.integrity
    };
    app.set_frame(next_frame(3, trace));
    for (width, height) in &SIZES[..3] {
        let lossy = text(&render(&mut app, *width, *height));
        assert!(lossy.contains("[ PARTIAL ]"), "{lossy}");
        assert!(!lossy.contains("[ OK ]"), "{lossy}");
        assert!(lossy.contains("Incomplete capture: 12 events"), "{lossy}");
        assert!(lossy.contains("peak ≥ 5.0 µs"), "{lossy}");
    }
}

#[test]
fn unknown_security_state_is_not_reported_as_disabled() {
    let mut app = app();
    type_keys(&mut app, "4");
    let en = text(&render(&mut app, 120, 36));
    let hvci = en.lines().find(|l| l.contains("HVCI")).unwrap();
    assert!(hvci.contains("Unavailable"), "{hvci}");
    assert!(!en.contains("Disabled"), "{en}");
    type_keys(&mut app, "l");
    let fr = text(&render(&mut app, 120, 36));
    let hvci = fr.lines().find(|l| l.contains("HVCI")).unwrap();
    assert!(hvci.contains("Non disponible"), "{hvci}");
    assert!(!fr.contains("Inactive"), "{fr}");
    assert!(fr.contains("Lecture seule"), "{fr}");
}

#[test]
fn state_banners_and_screens() {
    let screen = |state: LiveFrame, keys: &str| {
        let mut app = app_with(state, Lang::Fr, Depth::TrueColor, false);
        render(&mut app, 80, 24);
        type_keys(&mut app, keys);
        let buf = render(&mut app, 80, 24);
        (text(&buf), buf)
    };
    let (frozen, buf) = screen(frame(), " ");
    assert!(frozen.contains("FIGÉ à 01:00"), "{frozen}");
    assert!(buf[(1, 3)].modifier.contains(Modifier::REVERSED));

    let done = LiveFrame {
        phase: Phase::Finished,
        ..frame()
    };
    let (done, _) = screen(done, "");
    assert!(done.contains("CAPTURE TERMINÉE") && done.contains("n nouvelle capture"));

    let starting = LiveFrame {
        phase: Phase::Starting,
        trace: TraceSnapshot::default(),
        ..frame()
    };
    let (starting, _) = screen(starting, "");
    assert!(starting.contains("[ EN ATTENTE ]") && starting.contains("En attente"));

    for (kind, expected) in [
        (
            FailureKind::AccessDenied,
            "Entrée  relancer en administrateur",
        ),
        (
            FailureKind::SystemLoggerSlotsExhausted,
            "Aucune session ETW",
        ),
        (FailureKind::HealthAbort, "aucune donnée exploitable"),
        (FailureKind::UnsupportedPlatform, "Windows uniquement"),
        (FailureKind::Other, "n'a pas pu fonctionner"),
    ] {
        let (failure, _) = screen(failed(kind), "");
        assert!(failure.contains(expected), "{failure}");
        assert!(failure.contains("simulated failure"), "{failure}");
    }

    let mut busy = failed(FailureKind::Other);
    busy.trace.error = Some("failed to start ETW session (WIN32_ERROR 183)".into());
    let (busy, _) = screen(busy, "");
    assert!(
        busy.contains("Une autre capture est déjà en cours"),
        "{busy}"
    );

    let (empty, _) = screen(frame(), "/zzz");
    assert!(empty.contains("Aucun résultat pour « zzz »"), "{empty}");
    assert!(empty.contains("Échap  effacer le filtre"), "{empty}");
    let (confirm, _) = screen(frame(), "r");
    assert!(
        confirm.contains("Remettre les mesures à zéro ?"),
        "{confirm}"
    );
}

#[test]
fn distribution_covers_every_class_and_both_scopes() {
    let mut app = app();
    type_keys(&mut app, "2");
    let one = text(&render(&mut app, 120, 36));
    for class in ["< 5 µs", "200–500 µs", "500 µs–1 ms", "≥ 10 ms"] {
        assert!(one.contains(class), "{one}");
    }
    assert!(one.contains("nvlddmkm.sys  DPC  13,205 samples"), "{one}");
    type_keys(&mut app, "g");
    let all = text(&render(&mut app, 120, 36));
    assert!(all.contains("All drivers  DPC"), "{all}");
    // On the shortest layout the slow end wins over the fast one.
    let mini = text(&render(&mut app, 40, 10));
    assert!(
        mini.contains("1–2 ms") && !mini.contains("< 5 µs"),
        "{mini}"
    );
}

#[test]
fn help_scroll_reaches_the_legend() {
    let mut app = app();
    type_keys(&mut app, "?");
    render(&mut app, 60, 20);
    press(&mut app, KeyCode::End);
    let end = text(&render(&mut app, 60, 20));
    assert!(end.contains("500 µs watch threshold"), "{end}");
    let Overlay::Help { scroll } = app.overlay else {
        panic!("help closed");
    };
    press(&mut app, KeyCode::Up);
    render(&mut app, 60, 20);
    assert_eq!(app.overlay, Overlay::Help { scroll: scroll - 1 });
}
