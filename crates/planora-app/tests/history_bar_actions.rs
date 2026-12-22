//! Verlaufsleiste: Doppelklick auf einen Schritt öffnet seine Einstellungen (auch bei
//! zurückgesetzten Schritten); neue Aktionen an einem zurückgesetzten Körper sind nicht gesperrt.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::browser;
use planora_app::history_bar;
use planora_app::shell_panels;
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{BlendArt, FeatureId, FeatureStatus, SketchPlane};
use planora_kernel::boolean::BoolOp;
use planora_kernel::{Edge, Face, Id};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_render::{FaceRef, Pick};

const SIZE: Vec2 = vec2(1400.0, 900.0);

/// Index des sichtbaren Körpers, den `feature` erzeugt.
fn body_of(s: &AppState, feature: FeatureId) -> usize {
    s.bodies
        .iter()
        .position(|b| b.source.feature == feature)
        .expect("Körper sichtbar")
}

/// Skizze, Extrusion (Höhe 2), Verschieben im Tab eines Arbeitsbereichs ohne Bibliothek.
/// Liefert `[s, e, m]`.
fn chain_ws() -> (Workspace, [FeatureId; 3]) {
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    s.move_body(body_of(s, e), DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    (ws, [sk, e, m])
}

/// Höhe (z-Ausdehnung) des sichtbaren Körpers von `feature`.
fn height(s: &AppState, feature: FeatureId) -> f64 {
    let b = &s.bodies[body_of(s, feature)];
    b.bounds.1.z - b.bounds.0.z
}

/// Quader und Verschieben; der Marker steht vor dem Verschieben (Körper zurückgesetzt, sichtbar
/// ist der Quader). Liefert `[b, m]`.
fn locked_box() -> (AppState, [FeatureId; 2]) {
    let mut s = AppState::new();
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    s.document.set_marker(1).unwrap();
    s.refresh();
    assert_eq!(s.bodies[body_of(&s, b)].source.feature, b);
    (s, [b, m])
}

fn any_edge(s: &AppState, i: usize) -> Id<Edge> {
    s.bodies[i].solid.edges.iter().next().unwrap().0
}

fn top_face(s: &AppState, i: usize) -> Id<Face> {
    let solid = &s.bodies[i].solid;
    let top_z = s.bodies[i].bounds.1.z;
    solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id)
                .is_some_and(|f| f.z.z > 0.5 && (f.origin.z - top_z).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Deckfläche")
}

// ---- Doppelklick -------------------------------------------------------------------------------

#[test]
fn double_click_on_extrude_opens_dialog_and_new_height_recomputes_dependents() {
    let (mut ws, [_, e, m]) = chain_ws();
    assert!((height(&ws.active_tab().state, m) - 2.0).abs() < 1e-9);
    history_bar::open_step(&mut ws, e);
    let tab = ws.active_tab_mut();
    assert_eq!(tab.state.selected_feature, Some(e));
    let mut dialog = tab.feature_dialog.take().expect("Dialog der Extrusion");
    assert_eq!(dialog.feature(), e);
    assert!(dialog.set_text("Höhe", "5"));
    dialog.apply(&mut tab.state).unwrap();
    let s = &tab.state;
    // Das spätere Verschieben rechnet mit der neuen Höhe.
    assert!((height(s, m) - 5.0).abs() < 1e-9, "{}", height(s, m));
    for id in [e, m] {
        assert_eq!(s.document.feature(id).unwrap().status, FeatureStatus::Ok);
    }
}

#[test]
fn double_click_on_a_rolled_back_step_edits_it_without_moving_the_marker() {
    let (mut ws, [_, e, m]) = chain_ws();
    history_bar::move_marker(&mut ws.active_tab_mut().state, 1).unwrap();
    assert_eq!(history_bar::marker_position(&ws.active_tab().state), 1);
    history_bar::open_step(&mut ws, e);
    let tab = ws.active_tab_mut();
    let mut dialog = tab
        .feature_dialog
        .take()
        .expect("Dialog auch zurückgesetzt");
    assert!(dialog.set_text("Höhe", "7"), "Feld Höhe gibt es");
    dialog.apply(&mut tab.state).unwrap();
    let s = &mut tab.state;
    assert_eq!(history_bar::marker_position(s), 1, "der Marker bleibt");
    assert!(s.bodies.is_empty(), "weiter zurückgesetzt");
    history_bar::to_end(s).unwrap();
    assert!((height(s, m) - 7.0).abs() < 1e-9, "{}", height(s, m));
}

#[test]
fn double_click_on_sketch_opens_the_sketch() {
    let (mut ws, [sk, ..]) = chain_ws();
    history_bar::open_step(&mut ws, sk);
    let tab = ws.active_tab();
    assert_eq!(tab.state.open_sketch_id(), Some(sk));
    assert!(tab.feature_dialog.is_none());
}

/// Fenster nur mit der Leiste; Rohereignisse je Bild.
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

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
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

    fn settle(&mut self, s: &mut AppState) {
        for _ in 0..3 {
            self.frame(s, vec![]);
        }
    }

    /// `clicks` Klicks bei `p`; vorher eine Sekunde Pause, damit egui frühere Klicks nicht
    /// mitzählt.
    fn press(&mut self, s: &mut AppState, p: Pos2, clicks: usize) {
        self.time += 1.0;
        self.frame(s, vec![Event::PointerMoved(p)]);
        for _ in 0..clicks {
            self.frame(s, vec![button(p, true)]);
            self.frame(s, vec![button(p, false)]);
        }
        self.frame(s, vec![]);
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn double_click_in_the_bar_requests_the_dialog_or_opens_the_sketch() {
    let (mut ws, [sk, e, _]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    let mut bar = Bar::new();
    bar.settle(s);
    let steps = history_bar::bar_rects(&bar.ctx).steps;
    bar.press(s, steps[1].1.center(), 2);
    assert_eq!(s.edit_request, Some(e), "Dialog angefordert");
    assert_eq!(s.selected_feature, Some(e));
    // Der Dialog wäre jetzt offen; solange die Bearbeitung läuft (Markersprung, Spec §4.10),
    // ist die Leiste gesperrt. Abbrechen beendet sie.
    s.edit_request = None;
    assert!(s.edit_marker.is_some(), "Bearbeitung läuft");
    s.end_edit_marker();
    bar.press(s, steps[0].1.center(), 2);
    assert_eq!(s.open_sketch_id(), Some(sk));
}

#[test]
fn clicking_at_a_steps_left_edge_selects_the_step_not_the_marker() {
    let (mut ws, [_, e, _]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    // Der Marker steht in der Lücke vor der Extrusion.
    history_bar::move_marker(s, 1).unwrap();
    let mut bar = Bar::new();
    bar.settle(s);
    let r = history_bar::bar_rects(&bar.ctx);
    let step = r.steps[1].1;
    assert!(r.marker.center().x < step.left());
    bar.press(s, pos2(step.left() + 1.0, step.center().y), 1);
    assert_eq!(s.selected_feature, Some(e));
    assert_eq!(history_bar::marker_position(s), 1);
}

#[test]
fn playback_does_not_resume_after_the_bar_was_hidden() {
    let (mut ws, [sk, _, _]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    // Die Skizze der Kette dient zum Wechseln in den Skizzen-Modus; der Marker steht dahinter,
    // damit sie aktiv ist.
    let free = sk;
    history_bar::move_marker(s, 1).unwrap();
    let mut app = PlanoraApp::for_tests(ws);
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let mut time = 0.0;
    let mut frame = |app: &mut PlanoraApp, events: Vec<Event>, dt: f64| {
        time += dt;
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                shell_panels::show_fields(ui.ctx(), app);
            },
        );
        out.drop_without_applying_deltas();
    };
    for _ in 0..3 {
        frame(&mut app, vec![], 1.0 / 60.0);
    }
    let play = history_bar::bar_rects(&ctx)
        .buttons
        .iter()
        .find(|(n, ..)| n == "Abspielen")
        .expect("Knopf Abspielen")
        .1
        .center();
    for events in [
        vec![Event::PointerMoved(play)],
        vec![button(play, true)],
        vec![button(play, false)],
    ] {
        frame(&mut app, events, 1.0 / 60.0);
    }
    let state =
        |app: &mut PlanoraApp| history_bar::marker_position(&app.ws_mut().active_tab().state);
    assert_eq!(state(&mut app), 1, "läuft, noch am Anfang");
    assert!(history_bar::is_playing(&ctx), "Abspielen läuft");
    // Skizzen-Modus: die Leiste fehlt; danach zurück ins Modell.
    app.ws_mut()
        .active_tab_mut()
        .state
        .open_sketch(free)
        .unwrap();
    frame(&mut app, vec![], 1.0 / 60.0);
    app.ws_mut().active_tab_mut().state.close_sketch();
    let before = history_bar::marker_position(&app.ws_mut().active_tab().state);
    for _ in 0..10 {
        frame(&mut app, vec![], 0.2);
    }
    let after = history_bar::marker_position(&app.ws_mut().active_tab().state);
    assert_eq!(after, before, "Abspielen geht nicht von selbst weiter");
}

// ---- Keine Sperre ------------------------------------------------------------------------------

#[test]
fn new_features_behind_the_marker_are_not_refused() {
    // Jede Aktion in einem frischen Modell mit Marker vor dem Verschieben; keine meldet etwas.
    let n = |s: &AppState| s.document.features().len();
    let (mut s, [b, _]) = locked_box();
    let (count, i) = (n(&s), body_of(&s, b));
    s.move_body(i, DVec3::Y).expect("Verschieben");
    assert_eq!((n(&s), s.message.clone()), (count + 1, None));

    let (mut s, [b, _]) = locked_box();
    let (count, i) = (n(&s), body_of(&s, b));
    let edge = any_edge(&s, i);
    s.add_blend(i, &[edge], BlendArt::Rundung { radius: 1.0 }, false)
        .expect("Verrunden");
    assert_eq!((n(&s), s.message.clone()), (count + 1, None));

    let (mut s, [b, _]) = locked_box();
    let i = body_of(&s, b);
    let other = s.create_box(DVec3::splat(4.0)).unwrap();
    let (count, j) = (n(&s), body_of(&s, other));
    s.add_boolean(i, j, BoolOp::Union).expect("Vereinigen");
    assert_eq!((n(&s), s.message.clone()), (count + 1, None));

    let (mut s, [b, _]) = locked_box();
    let (count, i) = (n(&s), body_of(&s, b));
    let face = top_face(&s, i);
    s.set_selection(Some(Pick::Face(FaceRef { body: i, face })));
    assert_eq!(s.sketch_on_face_blocked(), None);
    s.new_sketch_on_face(i, face).expect("Skizze auf Fläche");
    assert_eq!((n(&s), s.message.clone()), (count + 1, None));

    // Menüs und Knöpfe: nichts gesperrt.
    let (mut s, [b, _]) = locked_box();
    s.selected_body = Some(body_of(&s, b));
    assert_eq!(s.blend_blocked(), None);
}

#[test]
fn extruding_a_sketch_before_the_marker_is_allowed() {
    let (mut ws, [sk, _, m]) = chain_ws();
    let at = ws.active_tab().state.document.index_of(m).unwrap();
    ws.active_tab_mut().state.document.set_marker(at).unwrap();
    ws.active_tab_mut().state.refresh();
    let s = &mut ws.active_tab_mut().state;
    assert_eq!(s.document.marker(), at);
    s.extrude_sketch(sk, 0, 3.0).expect("Extrudieren");
    assert_eq!(s.message, None);
    s.selected_feature = Some(sk);
    assert_eq!(app::create_blocked(&ws, CreateKind::Extrusion), None);
    assert_eq!(app::create_blocked(&ws, CreateKind::Revolution), None);
    assert_eq!(app::create_blocked(&ws, CreateKind::Box), None);
}

#[test]
fn delete_hide_and_rename_still_work_behind_the_marker() {
    let (mut s, [b, m]) = locked_box();
    s.rename_feature(b, "Grundplatte").unwrap();
    assert_eq!(s.document.feature(b).unwrap().name, "Grundplatte");
    browser::toggle_suppress(&mut s, b).unwrap();
    assert!(s.document.feature(b).unwrap().suppressed);
    browser::toggle_suppress(&mut s, b).unwrap();
    assert!(!s.document.feature(b).unwrap().suppressed);
    // Löschen des zurückgesetzten Schritts.
    s.delete_feature(m).unwrap();
    assert!(s.document.feature(m).is_none());
}

/// Ein Bild der Leiste mit anschließender Beobachtung für Rückgängig, wie in `PlanoraApp`.
fn play_frame(ctx: &egui::Context, ws: &mut Workspace, time: f64, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        history_bar::show(ui.ctx(), &mut ws.active_tab_mut().state)
    });
    out.drop_without_applying_deltas();
    let gesture = history_bar::is_playing(ctx);
    ws.observe_history(gesture);
}

fn click_button(ctx: &egui::Context, ws: &mut Workspace, time: &mut f64, label: &str) {
    let rect = history_bar::bar_rects(ctx)
        .buttons
        .iter()
        .find(|b| b.0 == label)
        .unwrap_or_else(|| panic!("Knopf {label}"))
        .1;
    let p = rect.center();
    for pressed in [true, false] {
        *time += 0.1;
        let ev = vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        play_frame(ctx, ws, *time, ev);
    }
}

#[test]
fn playback_adds_at_most_one_undo_entry_and_keeps_earlier_ones() {
    let (mut ws, [_, e, _]) = chain_ws();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let mut time = 0.0;
    // Frühere Einträge (echte Arbeit) und ein Körper, den die Leiste anzeigt.
    ws.observe_history(false);
    ws.active_tab_mut()
        .state
        .rename_feature(e, "Platte")
        .unwrap();
    ws.observe_history(false);
    play_frame(&ctx, &mut ws, time, vec![]);
    let before = ws.active_tab().history().undo_len();
    assert!(before >= 2, "{before}");
    let content_before = ws.active_tab().history().current().clone();

    // Abspielen vom Ende: springt an den Anfang und läuft bis zum Ende durch.
    click_button(&ctx, &mut ws, &mut time, "Abspielen");
    let mut max_during = before;
    let mut was_playing = false;
    for _ in 0..60 {
        time += 0.1;
        play_frame(&ctx, &mut ws, time, vec![]);
        was_playing |= history_bar::is_playing(&ctx);
        max_during = max_during.max(ws.active_tab().history().undo_len());
        if !history_bar::is_playing(&ctx) {
            break;
        }
    }
    assert!(was_playing || !history_bar::is_playing(&ctx));
    assert!(!history_bar::is_playing(&ctx), "Wiedergabe ist zu Ende");
    assert_eq!(max_during, before, "während der Wiedergabe kein Eintrag");
    play_frame(&ctx, &mut ws, time + 0.1, vec![]);
    let h = ws.active_tab().history();
    assert!(
        h.undo_len() <= before + 1,
        "{} > {}",
        h.undo_len(),
        before + 1
    );
    // Ende wie Anfang: dasselbe Modell, also kein Eintrag.
    assert_eq!(h.undo_len(), before);
    assert!(h.current().same_model(&content_before));
}

// ---- Task 6: Kontextmenü, „In Browser suchen“, „In Zeitachse suchen“, Mehrfachwahl ---------

/// Die Menüfälle des Schritt-Kontextmenüs (Spec §4.6): Name, Schritt (Index in `[s, e, m]`) und
/// die Einträge in ihrer Reihenfolge. Das Menü der Gruppe steht in `timeline_groups_ui.rs`.
fn menu_cases() -> Vec<(&'static str, usize, Vec<&'static str>)> {
    vec![
        (
            "Extrusion",
            1,
            vec![
                "Bearbeiten",
                "Marker hierhin",
                "Umbenennen",
                "Unterdrücken",
                "In Browser suchen",
                "In Fenster suchen",
                "Gruppe erstellen",
                "Löschen",
            ],
        ),
        (
            "Skizze",
            0,
            vec![
                "Skizze bearbeiten",
                "Marker hierhin",
                "Umbenennen",
                "Unterdrücken",
                "In Browser suchen",
                "In Fenster suchen",
                "Gruppe erstellen",
                "Skizzenebene neu festlegen",
                "Löschen",
            ],
        ),
    ]
}

#[test]
fn kontextmenue_reihenfolge() {
    let (ws, ids) = chain_ws();
    for (name, i, want) in menu_cases() {
        assert_eq!(
            history_bar::step_menu_labels(&ws.active_tab().state, ids[i]),
            want,
            "{name}"
        );
    }
}

#[test]
fn kontextmenue_unterdrueckt_heisst_danach_aktivieren() {
    let (mut ws, [_, e, _]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    browser::toggle_suppress(s, e).unwrap();
    let labels = history_bar::step_menu_labels(s, e);
    assert_eq!(labels[3], "Aktivieren", "{labels:?}");
}

#[test]
fn im_browser_suchen_und_in_zeitleiste_suchen() {
    let (mut ws, [sk, e, m]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    // Skizze: eigene Baumzeile; ein Körperschritt: die Zeile der Körperspitze.
    history_bar::find_in_browser(s, &[sk, e]);
    assert_eq!(s.selected_feature, Some(sk));
    assert_eq!(s.browser_sketch_selection(), [sk]);
    assert_eq!(s.tree_reveal, Some(sk));
    history_bar::find_in_browser(s, &[e]);
    assert_eq!(s.selected_feature, Some(m), "die Zeile des Körpers");
    assert_eq!(s.tree_reveal, Some(m));
    // Körperzeile: alle Schritte der Kette gewählt, die Leiste rollt zum letzten.
    history_bar::find_in_timeline(s, m);
    assert_eq!(s.timeline_selection, [sk, e, m]);
    assert_eq!(s.timeline_reveal, Some(m));
    assert_eq!(s.selected_feature, Some(sk));
    // Danach gilt die Wahl in der Leiste (alle drei hervorgehoben).
    assert_eq!(history_bar::effective_selection(s), [sk, e, m]);
}

/// Die Leiste nimmt den Rollwunsch einmalig entgegen.
#[test]
fn der_rollwunsch_der_leiste_gilt_ein_bild() {
    let (mut ws, [.., m]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    let mut bar = Bar::new();
    bar.settle(s);
    history_bar::find_in_timeline(s, m);
    assert!(s.timeline_reveal.is_some());
    bar.settle(s);
    assert!(s.timeline_reveal.is_none());
}

#[test]
fn mehrere_schritte_unterdruecken_ist_ein_rueckgaengig_schritt() {
    let (mut ws, [_, e, m]) = chain_ws();
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    let before = tab.history().undo_len();
    browser::set_suppressed_many(&mut tab.state, &[e, m], true).unwrap();
    for id in [e, m] {
        assert!(tab.state.document.feature(id).unwrap().suppressed);
    }
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), before + 1, "ein Schritt");
    tab.undo().unwrap();
    for id in [e, m] {
        assert!(
            !tab.state.document.feature(id).unwrap().suppressed,
            "{id:?}"
        );
    }
}

#[test]
fn mehrere_schritte_loeschen_mit_einer_rueckfrage_und_einem_rueckgaengig_schritt() {
    let (mut ws, [sk, e, m]) = chain_ws();
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    let before = tab.history().undo_len();
    // Wahl: Skizze und Verschieben; die Extrusion dazwischen hängt an der Skizze.
    browser::request_delete_many(&mut tab.state, &[m, sk]);
    let plan = tab.state.pending_delete.clone().expect("Rückfrage");
    assert_eq!(plan.targets, [sk, m], "Listenordnung");
    assert_eq!(
        plan.dependents,
        [e],
        "nur Folgen, die nicht selbst Ziel sind"
    );
    assert_eq!(
        tab.state.document.features().len(),
        3,
        "noch nichts gelöscht"
    );
    browser::apply_delete(&mut tab.state, &plan).unwrap();
    assert!(tab.state.document.features().is_empty());
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), before + 1, "ein Schritt");
    tab.undo().unwrap();
    assert_eq!(tab.state.document.features().len(), 3);
}

#[test]
fn mehrere_schritte_ohne_folgen_loeschen_sofort() {
    let (mut ws, [sk, e, m]) = chain_ws();
    let s = &mut ws.active_tab_mut().state;
    browser::request_delete_many(s, &[e, m]);
    assert!(s.pending_delete.is_none());
    assert_eq!(s.document.features().len(), 1);
    assert!(s.document.feature(sk).is_some());
}

#[test]
fn umschalten_mehrerer_schritte_folgt_dem_gemeinsamen_zustand() {
    let (mut ws, [_, e, m]) = chain_ws();
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    let before = tab.history().undo_len();
    // Nicht alle unterdrückt: alle werden unterdrückt.
    browser::set_suppressed_many(&mut tab.state, &[e], true).unwrap();
    tab.observe_history(false);
    let mid = tab.history().undo_len();
    assert_eq!(mid, before + 1);
    browser::toggle_suppress_many(&mut tab.state, &[e, m]).unwrap();
    for id in [e, m] {
        assert!(tab.state.document.feature(id).unwrap().suppressed, "{id:?}");
    }
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), mid + 1, "ein Schritt");
    // Alle unterdrückt: alle werden aktiviert.
    browser::toggle_suppress_many(&mut tab.state, &[e, m]).unwrap();
    for id in [e, m] {
        assert!(
            !tab.state.document.feature(id).unwrap().suppressed,
            "{id:?}"
        );
    }
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), mid + 2, "wieder ein Schritt");
}

#[test]
fn entf_auf_der_zeitleistenwahl_fragt_einmal_und_loescht_in_einem_schritt() {
    use planora_app::commands::run_action;
    use planora_app::history_bar::{SelectMods, click_step};
    use planora_app::keymap::Action;
    let (mut ws, [sk, e, m]) = chain_ws();
    ws.active_tab_mut().observe_history(false);
    let before = ws.active_tab().history().undo_len();
    {
        let s = &mut ws.active_tab_mut().state;
        click_step(s, m, SelectMods::default());
        click_step(
            s,
            sk,
            SelectMods {
                ctrl: true,
                shift: false,
            },
        );
    }
    run_action(&mut ws, Action::DeleteSelection);
    let tab = ws.active_tab_mut();
    let plan = tab.state.pending_delete.clone().expect("eine Rückfrage");
    assert_eq!(plan.dependents, [e]);
    assert_eq!(
        tab.state.document.features().len(),
        3,
        "noch nichts gelöscht"
    );
    browser::apply_delete(&mut tab.state, &plan).unwrap();
    assert!(tab.state.document.features().is_empty());
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), before + 1, "ein Schritt");
}
