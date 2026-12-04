//! Zeitleiste Task 6: Mehrfachauswahl (Spec §4.7). Klick, Strg-Klick und Umschalt-Klick im
//! Modell und in der Leiste, Leeren durch Klick ins Leere und Esc, gelöschte Kennungen fallen aus
//! der Wahl (auch nach Rückgängig), die Tasten der Zeitleiste (Spec §4.9).

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::commands::run_action;
use planora_app::history_bar::{self, SelectMods, clear_selection, click_step};
use planora_app::keymap::{Action, Area, Keymap};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, theme};
use planora_feature::FeatureId;
use planora_math::DVec3;
use planora_project::config::Config;

const SIZE: Vec2 = vec2(1400.0, 900.0);

/// Ein Tab mit `n` unabhängigen Quadern (je ein Rückgängig-Schritt) und ihre Kennungen.
fn boxes(n: usize) -> (Workspace, Vec<FeatureId>) {
    let mut ws = Workspace::new(None, Config::default());
    let mut ids = Vec::new();
    for _ in 0..n {
        let tab = ws.active_tab_mut();
        ids.push(tab.state.create_box(DVec3::splat(1.0)).unwrap());
        tab.observe_history(false);
    }
    (ws, ids)
}

fn ctrl() -> SelectMods {
    SelectMods {
        ctrl: true,
        ..Default::default()
    }
}

fn shift() -> SelectMods {
    SelectMods {
        shift: true,
        ..Default::default()
    }
}

#[test]
fn klick_strg_umschalt() {
    let (mut ws, ids) = boxes(5);
    let s = &mut ws.active_tab_mut().state;
    let [a, b, c, d, e] = [ids[0], ids[1], ids[2], ids[3], ids[4]];
    click_step(s, a, SelectMods::default());
    assert_eq!(s.timeline_selection, [a]);
    assert_eq!(s.selected_feature, Some(a));
    click_step(s, c, ctrl());
    assert_eq!(s.timeline_selection, [a, c]);
    assert_eq!(s.selected_feature, Some(a), "die erste Kennung bleibt");
    click_step(s, a, ctrl());
    assert_eq!(s.timeline_selection, [c]);
    click_step(s, e, shift());
    assert_eq!(s.timeline_selection, [c, d, e]);
    assert_eq!(s.selected_feature, Some(c));
    // Ein einfacher Klick danach wählt nur diesen Schritt.
    click_step(s, b, SelectMods::default());
    assert_eq!(s.timeline_selection, [b]);
    // Der Bereich zählt auch rückwärts und steht in Listenordnung.
    click_step(s, a, shift());
    assert_eq!(s.timeline_selection, [a, b]);
    assert_eq!(s.selected_feature, Some(b));
}

#[test]
fn der_anker_geht_beim_abwaehlen_an_den_naechsten_gewaehlten_schritt() {
    let (mut ws, ids) = boxes(5);
    let s = &mut ws.active_tab_mut().state;
    click_step(s, ids[1], SelectMods::default());
    click_step(s, ids[3], ctrl());
    assert_eq!(s.timeline_anchor, Some(ids[3]));
    click_step(s, ids[3], ctrl());
    assert_eq!(s.timeline_selection, [ids[1]]);
    assert_eq!(s.timeline_anchor, Some(ids[1]));
    click_step(s, ids[4], shift());
    assert_eq!(s.timeline_selection, [ids[1], ids[2], ids[3], ids[4]]);
}

#[test]
fn umschalt_ohne_anker_waehlt_nur_den_schritt() {
    let (mut ws, ids) = boxes(3);
    let s = &mut ws.active_tab_mut().state;
    click_step(s, ids[1], shift());
    assert_eq!(s.timeline_selection, [ids[1]]);
    assert_eq!(s.selected_feature, Some(ids[1]));
}

#[test]
fn klick_ins_leere_und_esc_leeren_die_auswahl() {
    let (mut ws, ids) = boxes(3);
    let s = &mut ws.active_tab_mut().state;
    click_step(s, ids[0], SelectMods::default());
    click_step(s, ids[2], ctrl());
    clear_selection(s);
    assert!(s.timeline_selection.is_empty());
    assert_eq!(s.timeline_anchor, None);
    assert_eq!(
        s.selected_feature, None,
        "die Baumwahl dieser Wahl geht mit"
    );
    // Eine Baumwahl, die nicht aus der Zeitleiste kam, bleibt.
    s.selected_feature = Some(ids[1]);
    clear_selection(s);
    assert_eq!(s.selected_feature, Some(ids[1]));
}

#[test]
fn auswahl_verliert_geloeschte_ids_auch_nach_rueckgaengig() {
    let (mut ws, ids) = boxes(3);
    {
        let s = &mut ws.active_tab_mut().state;
        click_step(s, ids[0], SelectMods::default());
        click_step(s, ids[2], ctrl());
        browser::request_delete(s, ids[2]);
        assert_eq!(
            s.timeline_selection,
            [ids[0]],
            "gelöscht, also nicht mehr gewählt"
        );
    }
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    tab.undo().unwrap();
    assert!(tab.state.document.feature(ids[2]).is_some(), "wieder da");
    assert_eq!(
        tab.state.timeline_selection,
        [ids[0]],
        "aber nicht wieder gewählt"
    );
    // Rückgängig, das einen gewählten Schritt entfernt (das Anlegen des dritten Quaders).
    click_step(&mut tab.state, ids[2], ctrl());
    assert_eq!(tab.state.timeline_selection, [ids[0], ids[2]]);
    tab.undo().unwrap();
    assert!(tab.state.document.feature(ids[2]).is_none());
    assert_eq!(tab.state.timeline_selection, [ids[0]]);
    assert!(
        tab.state
            .timeline_anchor
            .is_none_or(|a| tab.state.document.feature(a).is_some()),
        "der Anker zeigt auf nichts Gelöschtes"
    );
}

#[test]
fn die_tasten_der_zeitleiste_ohne_voreinstellung_bewegen_den_marker() {
    let (mut ws, ids) = boxes(3);
    let km = Keymap::defaults();
    for a in [
        Action::TimelineStart,
        Action::TimelineBack,
        Action::TimelineForward,
        Action::TimelineEnd,
        Action::TimelinePlay,
        Action::TimelineMarkerHere,
    ] {
        assert!(km.bindings(a).is_empty(), "{a:?} hat keine Voreinstellung");
        assert_eq!(a.area(), Area::Model, "{a:?}");
    }
    assert_eq!(Action::TimelineStart.id(), "zeitleiste.anfang");
    assert_eq!(Action::TimelineBack.id(), "zeitleiste.zurueck");
    assert_eq!(Action::TimelineForward.id(), "zeitleiste.vor");
    assert_eq!(Action::TimelineEnd.id(), "zeitleiste.ende");
    assert_eq!(Action::TimelinePlay.id(), "zeitleiste.abspielen");
    assert_eq!(Action::TimelineMarkerHere.id(), "zeitleiste.marker_hierhin");
    let pos = |ws: &Workspace| history_bar::marker_position(&ws.active_tab().state);
    assert_eq!(pos(&ws), 3);
    run_action(&mut ws, Action::TimelineStart);
    assert_eq!(pos(&ws), 0);
    run_action(&mut ws, Action::TimelineForward);
    assert_eq!(pos(&ws), 1);
    run_action(&mut ws, Action::TimelineBack);
    assert_eq!(pos(&ws), 0);
    run_action(&mut ws, Action::TimelineEnd);
    assert_eq!(pos(&ws), 3);
    // „Marker hinter den gewählten Schritt“.
    click_step(
        &mut ws.active_tab_mut().state,
        ids[0],
        SelectMods::default(),
    );
    run_action(&mut ws, Action::TimelineMarkerHere);
    assert_eq!(pos(&ws), 1);
    // „Abspielen“ meldet sich nur an; die Leiste setzt es im nächsten Bild um.
    run_action(&mut ws, Action::TimelinePlay);
    assert!(ws.active_tab().state.timeline_play_toggle);
}

#[test]
fn entf_loescht_die_ganze_auswahl_in_einem_schritt() {
    let (mut ws, ids) = boxes(4);
    let s = &mut ws.active_tab_mut().state;
    click_step(s, ids[0], SelectMods::default());
    click_step(s, ids[2], ctrl());
    ws.active_tab_mut().observe_history(false);
    let before = ws.active_tab().history().undo_len();
    run_action(&mut ws, Action::DeleteSelection);
    let tab = ws.active_tab_mut();
    assert_eq!(tab.state.document.features().len(), 2);
    assert!(tab.state.document.feature(ids[0]).is_none());
    assert!(tab.state.document.feature(ids[2]).is_none());
    tab.observe_history(false);
    assert_eq!(
        tab.history().undo_len(),
        before + 1,
        "ein Rückgängig-Schritt"
    );
}

/// Fenster nur mit der Leiste; Rohereignisse je Bild, mit Umschalttasten.
struct Bar {
    ctx: egui::Context,
    time: f64,
}

impl Bar {
    fn new() -> Bar {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Bar { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, mods: Modifiers, mut events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        events.insert(0, Event::ModifiersChanged(mods));
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self
            .ctx
            .run_ui(raw, |ui| history_bar::show(ui.ctx(), &mut *s));
        out.drop_without_applying_deltas();
    }

    fn click(&mut self, s: &mut AppState, p: Pos2, mods: Modifiers) {
        self.time += 1.0;
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: mods,
        };
        self.frame(s, mods, vec![Event::PointerMoved(p)]);
        self.frame(s, mods, vec![button(true)]);
        self.frame(s, mods, vec![button(false)]);
        self.frame(s, Modifiers::NONE, vec![]);
    }

    fn key(&mut self, s: &mut AppState, key: Key) {
        let event = |pressed| Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, Modifiers::NONE, vec![event(true)]);
        self.frame(s, Modifiers::NONE, vec![event(false)]);
    }
}

#[test]
fn klicks_in_der_leiste_waehlen_mehrfach_und_leeren_wieder() {
    let (mut ws, ids) = boxes(4);
    let s = &mut ws.active_tab_mut().state;
    let mut bar = Bar::new();
    for _ in 0..3 {
        bar.frame(s, Modifiers::NONE, vec![]);
    }
    let rects = history_bar::bar_rects(&bar.ctx);
    let at = |i: usize| rects.steps[i].1.center();
    bar.click(s, at(0), Modifiers::NONE);
    assert_eq!(s.timeline_selection, [ids[0]]);
    bar.click(s, at(2), Modifiers::CTRL);
    assert_eq!(s.timeline_selection, [ids[0], ids[2]]);
    // Der Bereich beginnt beim letzten geklickten Schritt (Strg-Klick auf den dritten).
    bar.click(s, at(3), Modifiers::SHIFT);
    assert_eq!(s.timeline_selection, [ids[2], ids[3]]);
    // Esc leert, solange der Marker nach dem Klick die Tasten hat.
    bar.key(s, Key::Escape);
    assert!(s.timeline_selection.is_empty(), "Esc leert die Auswahl");
    // Ein Klick ins Leere der Reihe (rechts hinter dem letzten Schritt) leert ebenfalls.
    bar.click(s, at(1), Modifiers::NONE);
    assert_eq!(s.timeline_selection, [ids[1]]);
    let strip = rects.strip;
    let empty = Pos2::new(strip.max.x - 6.0, strip.center().y);
    assert!(
        empty.x > rects.steps[3].1.max.x + 20.0,
        "Platz hinter dem letzten Schritt"
    );
    bar.click(s, empty, Modifiers::NONE);
    assert!(s.timeline_selection.is_empty(), "Klick ins Leere leert");
}
