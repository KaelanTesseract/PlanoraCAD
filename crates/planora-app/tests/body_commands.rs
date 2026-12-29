//! Befehle an Körpern (TP 9 E1): Entfernen, Kopieren und Einfügen, die Taste M; dazu das Löschen
//! einzelner Kopien und die Zeilen der Körper im Baum.

mod common;

use std::sync::Arc;

use egui::{Event, Key, Modifiers};
use planora_app::browser::{self, BodyRowFacts, body_row_facts};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::find_in::{FindIn, FindRow, row_entries, run_row};
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, SetResult, dispatch};
use planora_app::select_tools::NameDialog;
use planora_app::selection::SelectMode;
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_app::{app, history_bar, icons, undo_labels};
use planora_exchange::ExchangeMesh;
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::{
    BlendArt, BodyMove, BodyOp, BodyRef, ExtrudeOptions, FaceRef, FeatureId, FeatureKind,
    FeatureStatus, Formulas, HoleExtent, HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap,
    Motion, NewPluginBody, NewRecipe, Participants, PluginBodyOp, ProfileSel, SketchPlane, SnapRef,
    Space, StandardPlane, UcsFeature,
};
use planora_i18n::tr;
use planora_kernel::boolean::BoolOp;
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
use planora_project::config::Config;
use planora_render::Pick;

/// Arbeitsbereich mit zwei Quadern „KoerperA“ und „KoerperB“, nichts gewählt.
fn two_boxes() -> Workspace {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    for name in ["KoerperA", "KoerperB"] {
        let id = s.create_box(DVec3::splat(10.0)).unwrap();
        s.rename_feature(id, name).unwrap();
    }
    s.select_single_body(None);
    w.active_tab_mut().observe_history(false);
    w
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Beendet das Bild; liefert die Zahl der Rückgängig-Schritte.
fn undo_len(w: &mut Workspace) -> usize {
    let tab = w.active_tab_mut();
    tab.observe_history(false);
    tab.history().undo_len()
}

fn names(s: &AppState) -> Vec<String> {
    s.bodies.iter().map(|b| b.name.clone()).collect()
}

fn step_names(s: &AppState) -> Vec<String> {
    let steps = s.document.features().iter();
    steps.map(|f| f.name.clone()).collect()
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

/// Ein Schritt „Verschieben“ für `bodies` um 5 mm in X.
fn move_bodies(s: &mut AppState, bodies: Vec<BodyRef>) -> FeatureId {
    let motion = Motion::Translate {
        space: Space::Design,
        delta: DVec3::new(5.0, 0.0, 0.0),
    };
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    let id = s.add_feature(None, kind).unwrap();
    let status = &s.document.feature(id).unwrap().status;
    assert_eq!(*status, FeatureStatus::Ok);
    id
}

/// Zwei Körper aus einer Extrusion (zwei getrennte Rechtecke).
fn two_from_one_step(s: &mut AppState) -> FeatureId {
    let plane = planora_feature::SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    for x in [0.0, 20.0] {
        let lo = DVec2::new(x, 0.0);
        let sketch = s.session_sketch_mut().unwrap().1;
        sketch.add_rectangle(lo, lo + DVec2::splat(10.0)).unwrap();
    }
    s.close_sketch();
    let profiles = {
        let sketch = s.document.sketch_of(sk).unwrap();
        planora_feature::ProfileSel::Refs(sketch.profiles().refs)
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles,
        height: 5.0,
        taper: 0.0,
        options: None,
    };
    let e = s.add_feature(None, kind).unwrap();
    assert_eq!(s.bodies.len(), 2);
    e
}

fn tetra() -> Arc<ExchangeMesh> {
    Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    })
}

fn row<'a>(rows: &'a [BodyRowFacts], name: &str) -> &'a BodyRowFacts {
    let found: Vec<_> = rows.iter().filter(|r| r.name == name).collect();
    assert_eq!(found.len(), 1, "genau eine Zeile „{name}“: {rows:?}");
    found[0]
}

// ---- Entfernen --------------------------------------------------------------------------------

#[test]
fn remove_adds_one_step_per_body_and_one_undo() {
    let mut w = two_boxes();
    let before = undo_len(&mut w);
    st(&mut w).set_body_selection(vec![0, 1]);
    commands::run_action_from(&mut w, Action::RemoveBody, Origin::Menu);
    assert_eq!(undo_len(&mut w), before + 1, "ein Rückgängig-Schritt");
    let label = w.active_tab().history().undo_label().map(str::to_string);
    assert_eq!(label, Some(tr!("feature-label-remove-body")));
    let s = st(&mut w);
    assert_eq!(
        step_names(s)[2..],
        ["Körper entfernen-KoerperA", "Körper entfernen-KoerperB"]
    );
    assert!(s.bodies.is_empty());
    assert!(s.body_selection().is_empty());
    // Löschen des Schritts bringt den Körper zurück.
    let step = s.document.features()[2].id;
    s.delete_feature(step).unwrap();
    assert_eq!(names(s), ["KoerperA"]);
    undo_len(&mut w);
    commands::run_action(&mut w, Action::Undo);
    commands::run_action(&mut w, Action::Undo);
    assert_eq!(names(st(&mut w)), ["KoerperA", "KoerperB"]);
}

/// Klickt mit `button` auf `pos`; `show` zeichnet je ein Bild. Liefert die Texte danach.
fn click_in(
    ctx: &egui::Context,
    pos: egui::Pos2,
    button: egui::PointerButton,
    show: impl FnMut(&mut egui::Ui),
) -> Vec<common::Seen> {
    let ev = |pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let events = [
        vec![Event::PointerMoved(pos)],
        vec![ev(true)],
        vec![ev(false)],
        vec![],
        vec![],
    ];
    frames(ctx, events, show)
}

/// Zeichnet je ein Bild mit den Ereignissen; die Texte des letzten.
fn frames<const N: usize>(
    ctx: &egui::Context,
    events: [Vec<Event>; N],
    mut show: impl FnMut(&mut egui::Ui),
) -> Vec<common::Seen> {
    let mut seen = Vec::new();
    for events in events {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920.0, 1080.0),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| show(ui));
        seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }
    seen
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx
}

fn place_of(seen: &[common::Seen], text: &str) -> egui::Pos2 {
    let found = seen.iter().rfind(|s| s.text == text);
    let found = found.unwrap_or_else(|| panic!("„{text}“: {}", common::join(seen)));
    found.rect.center()
}

/// „Entfernen“ im Menü „Bearbeiten“ gilt den gewählten Körpern.
#[test]
fn remove_from_the_edit_menu() {
    let mut w = two_boxes();
    st(&mut w).set_body_selection(vec![0]);
    let ctx = context();
    let primary = egui::PointerButton::Primary;
    let far = egui::pos2(1900.0, 1000.0);
    let seen = click_in(&ctx, far, primary, |ui| app::edit_menu(ui, &mut w));
    let at = place_of(&seen, &Action::RemoveBody.label());
    click_in(&ctx, at, primary, |ui| app::edit_menu(ui, &mut w));
    let left: Vec<_> = st(&mut w).bodies.iter().map(|b| b.name.clone()).collect();
    assert_eq!(left, ["KoerperB"]);
}

/// „Entfernen“ im Rechtsklickmenü: der Körper der Zeile oder, gehört er dazu, die Auswahl.
#[test]
fn remove_from_the_tree_menu() {
    for (chosen, left) in [(vec![0], vec!["KoerperA"]), (vec![0, 1], vec![])] {
        let mut w = two_boxes();
        let s = st(&mut w);
        s.set_body_selection(chosen.clone());
        let ctx = context();
        let far = egui::pos2(1900.0, 1000.0);
        let primary = egui::PointerButton::Primary;
        click_in(&ctx, far, egui::PointerButton::Middle, |ui| {
            browser::show(ui, s);
        });
        let rows = browser::eye_rects(&ctx);
        let eye = rows.iter().find(|(n, _)| n == "KoerperB").expect("Zeile").1;
        let row = eye.center() + egui::vec2(80.0, 0.0);
        let menu = click_in(&ctx, row, egui::PointerButton::Secondary, |ui| {
            browser::show(ui, s);
        });
        let at = place_of(&menu, &Action::RemoveBody.label());
        click_in(&ctx, at, primary, |ui| browser::show(ui, s));
        let names: Vec<_> = s.bodies.iter().map(|b| b.name.clone()).collect();
        assert_eq!(names, left, "gewählt {chosen:?}");
    }
}

/// Vor einem späteren Verbraucher eingefügt: Der spätere Schritt nennt den Grund, das Entfernen
/// selbst gelingt.
#[test]
fn remove_in_the_middle_names_the_later_step() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let a = s.bodies[0].source;
    let m = move_bodies(s, vec![a]);
    history_bar::move_marker(s, 2).unwrap();
    s.select_single_body(Some(0));
    s.remove_bodies().unwrap();
    assert_eq!(names(s), ["KoerperB"]);
    browser::roll_to_end(s).unwrap();
    let status = s.document.feature(m).unwrap().status.clone();
    assert!(
        matches!(&status, FeatureStatus::Error(e) if e.contains("Körper entfernen-KoerperA")),
        "{status:?}"
    );
}

#[test]
fn mesh_only_selection_gives_a_reason() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.import_mesh("Netz", tetra(), 1.0).unwrap();
    let mesh = s.bodies.iter().position(|b| b.kind == BodyKind::Mesh);
    s.select_single_body(mesh);
    let steps = s.document.features().len();
    assert!(s.selected_body_refs().is_empty());
    assert_eq!(s.copy_bodies(), 0);
    assert_eq!(s.remove_bodies(), Err(mesh_locked_hint()));
    assert_eq!(s.document.features().len(), steps);
    for a in [Action::RemoveBody, Action::BodyCopy] {
        assert_eq!(availability(&w, a), Err(mesh_locked_hint()), "{a:?}");
    }
    // Mit einem gewöhnlichen Körper dabei gilt der Befehl für diesen.
    let s = st(&mut w);
    s.set_body_selection(vec![0, mesh.unwrap()]);
    assert_eq!(s.selected_body_refs(), [s.bodies[0].source]);
    assert_eq!(availability(&w, Action::RemoveBody), Ok(()));
    // Ohne Wahl nennt der Befehl, was fehlt.
    st(&mut w).select_single_body(None);
    st(&mut w).selection.clear();
    let need = commands::need_body();
    assert_eq!(availability(&w, Action::RemoveBody), Err(need.clone()));
    commands::run_action(&mut w, Action::RemoveBody);
    assert_eq!(st(&mut w).info, Some(need));
}

// ---- Kopieren und Einfügen --------------------------------------------------------------------

#[test]
fn paste_adds_the_copy_step_at_once() {
    let mut w = two_boxes();
    let before = undo_len(&mut w);
    let s = st(&mut w);
    s.set_body_selection(vec![0, 1]);
    assert_eq!(s.copy_bodies(), 2);
    assert_eq!(undo_len(&mut w), before, "Kopieren ändert nichts");
    let s = st(&mut w);
    let copies = s.paste_bodies().unwrap();
    let step = s.document.features().last().unwrap();
    assert_eq!(step.name, "Körper kopieren/einfügen 1");
    assert_eq!(copies, [body(step.id, 0), body(step.id, 1)]);
    assert_eq!(names(s)[2..], ["KoerperA (1)", "KoerperB (1)"]);
    assert_eq!(s.selected_body_refs(), copies, "die Kopien sind gewählt");
    assert_eq!(undo_len(&mut w), before + 1, "ein Rückgängig-Schritt");
}

#[test]
fn paste_without_copy_does_nothing() {
    let mut w = two_boxes();
    let before = undo_len(&mut w);
    assert_eq!(st(&mut w).paste_bodies(), Ok(Vec::new()));
    let empty = tr!("sketch-paste-empty");
    assert_eq!(availability(&w, Action::BodyPaste), Err(empty.clone()));
    commands::run_action(&mut w, Action::BodyPaste);
    assert_eq!(st(&mut w).info, Some(empty));
    assert_eq!(undo_len(&mut w), before);
    // Kopieren ohne Wahl lässt die Zwischenablage, wie sie ist.
    let s = st(&mut w);
    s.select_single_body(Some(0));
    assert_eq!(s.copy_bodies(), 1);
    s.select_single_body(None);
    s.selection.clear();
    assert_eq!(s.copy_bodies(), 0);
    assert_eq!(s.paste_bodies().unwrap().len(), 1);
}

#[test]
fn a_vanished_body_is_skipped_on_paste() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.set_body_selection(vec![0, 1]);
    s.copy_bodies();
    // Ein seitdem verschobener Körper zählt an seinem neuen Platz, ein entfernter nicht.
    let b = s.bodies[1].source;
    let m = move_bodies(s, vec![b]);
    s.select_single_body(Some(0));
    s.remove_bodies().unwrap();
    s.paste_bodies().unwrap();
    let last = s.document.features().last().unwrap();
    let FeatureKind::CopyBodies(c) = &last.kind else {
        panic!("{:?}", last.kind);
    };
    assert_eq!(c.bodies().collect::<Vec<_>>(), [body(m, 0)]);
    // Ist keiner mehr da, entsteht kein Schritt.
    s.set_body_selection(vec![0, 1]);
    s.remove_bodies().unwrap();
    let steps = s.document.features().len();
    assert_eq!(s.paste_bodies(), Ok(Vec::new()));
    assert_eq!(s.document.features().len(), steps);
    assert_eq!(s.info, Some(tr!("body-paste-gone")));
}

/// Rückgängig gibt Kennungen wieder frei: Ein neuer Körper mit der alten Kennung ist nicht der
/// kopierte.
#[test]
fn a_body_with_a_reused_id_is_not_pasted() {
    let mut w = two_boxes();
    st(&mut w).create_sphere(3.0).unwrap();
    undo_len(&mut w);
    let s = st(&mut w);
    s.select_single_body(Some(2));
    let old = s.bodies[2].source;
    assert_eq!(s.copy_bodies(), 1);
    commands::run_action(&mut w, Action::Undo);
    let s = st(&mut w);
    s.create_cylinder(1.0, 2.0).unwrap();
    assert_eq!(s.bodies[2].source, old, "dieselbe Kennung");
    assert_eq!(s.paste_bodies(), Ok(Vec::new()));
    assert_eq!(s.bodies.len(), 3);
}

/// Eine Nummer wird auch nach dem Löschen des letzten Schritts nicht noch einmal vergeben.
#[test]
fn copy_steps_are_numbered_like_every_other_step() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.select_single_body(Some(0));
    s.copy_bodies();
    for _ in 0..2 {
        s.paste_bodies().unwrap();
    }
    let last = s.document.features().last().unwrap().id;
    s.delete_feature(last).unwrap();
    s.paste_bodies().unwrap();
    assert_eq!(
        step_names(s)[2..],
        ["Körper kopieren/einfügen 1", "Körper kopieren/einfügen 3"]
    );
}

// ---- Tasten -----------------------------------------------------------------------------------

/// Ein Bild mit Strg gehalten: die Aktionen und die übrigen Ereignisse. `want` wie in der App.
fn frame(area: Area, event: Event, want: impl Fn(Action) -> bool) -> (Vec<Action>, Vec<Event>) {
    let raw = egui::RawInput {
        events: vec![Event::ModifiersChanged(Modifiers::COMMAND), event],
        ..Default::default()
    };
    let mut got = (Vec::new(), Vec::new());
    let out = egui::Context::default().run_ui(raw, |ui| {
        got.0 = dispatch::pressed_if(ui.ctx(), &Keymap::defaults(), area, &want);
        got.1 = ui.input(|i| i.events[1..].to_vec());
    });
    out.drop_without_applying_deltas();
    got
}

fn chord(key: Key, command: bool) -> KeyChord {
    KeyChord {
        key,
        ctrl: command,
        shift: false,
        alt: false,
    }
}

#[test]
fn m_moves_bodies_in_the_model_and_curves_in_the_sketch() {
    let km = Keymap::defaults();
    let at = |area, key, ctrl| km.action_for_key(area, &chord(key, ctrl));
    assert_eq!(at(Area::Model, Key::M, false), Some(Action::MoveCopy));
    assert_eq!(
        at(Area::Sketch, Key::M, false),
        Some(Action::SketchMoveCopy)
    );
    assert_eq!(at(Area::Model, Key::C, true), Some(Action::BodyCopy));
    assert_eq!(at(Area::Model, Key::V, true), Some(Action::BodyPaste));
    assert_eq!(at(Area::Sketch, Key::C, true), Some(Action::SketchCopy));
    assert_eq!(at(Area::Sketch, Key::V, true), Some(Action::SketchPaste));
}

/// egui meldet Strg+C und Strg+V nicht als Tasten: Auch im Modell werden sie umgewandelt.
#[test]
fn copy_and_paste_events_reach_the_model() {
    let all = |_: Action| true;
    let paste = || Event::Paste("x".into());
    assert_eq!(frame(Area::Model, Event::Copy, all).0, [Action::BodyCopy]);
    assert_eq!(frame(Area::Model, paste(), all).0, [Action::BodyPaste]);
    assert_eq!(
        frame(Area::Sketch, Event::Copy, all).0,
        [Action::SketchCopy]
    );
    // Ist ein Fenster offen, gelten die Tasten des Modells nicht: Das Ereignis bleibt ihm.
    let none = |a: Action| a.area() == Area::All;
    assert_eq!(
        frame(Area::Model, Event::Copy, none),
        (vec![], vec![Event::Copy])
    );
}

#[test]
fn the_new_keys_can_be_rebound() {
    let mut km = Keymap::defaults();
    let actions = [
        Action::MoveCopy,
        Action::BodyCopy,
        Action::BodyPaste,
        Action::RemoveBody,
    ];
    for (a, key) in actions
        .into_iter()
        .zip([Key::F2, Key::F3, Key::F4, Key::F7])
    {
        assert_eq!(a.area(), Area::Model);
        assert_eq!(Action::from_id(a.id()), Some(a));
        for b in a.default_bindings() {
            assert_eq!(Keymap::defaults().conflict_for(a, b), None, "{a:?}");
        }
        let new = Binding::Key(chord(key, true));
        assert_eq!(km.set(a, 0, new), SetResult::Ok, "{a:?}");
        assert_eq!(
            km.action_for_key(Area::Model, &chord(key, true)),
            Some(a),
            "{a:?}"
        );
    }
    assert_eq!(km.action_for_key(Area::Model, &chord(Key::M, false)), None);
}

// ---- Löschen einzelner Kopien -----------------------------------------------------------------

/// Kopierschritt mit zwei Kopien; liefert ihn. Die Kopien sind die Körper 2 und 3.
fn two_copies(w: &mut Workspace) -> FeatureId {
    let s = st(w);
    s.set_body_selection(vec![0, 1]);
    s.copy_bodies();
    let step = s.paste_bodies().unwrap()[0].feature;
    undo_len(w);
    step
}

#[test]
fn deleting_one_of_several_copies_keeps_the_others() {
    let mut w = two_boxes();
    let step = two_copies(&mut w);
    let before = undo_len(&mut w);
    st(&mut w).select_single_body(Some(2));
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    assert_eq!(s.pending_delete, None, "keine Rückfrage");
    assert_eq!(names(s), ["KoerperA", "KoerperB", "KoerperB (1)"]);
    let last = s.document.features().last().unwrap();
    assert_eq!(last.name, "Körper entfernen-KoerperA (1)");
    assert_eq!(undo_len(&mut w), before + 1);
    commands::run_action(&mut w, Action::Undo);
    // Über den Zustand genauso.
    let s = st(&mut w);
    s.delete_body(3).unwrap();
    assert_eq!(names(s), ["KoerperA", "KoerperB", "KoerperA (1)"]);
    assert!(s.document.feature(step).is_some());
}

#[test]
fn deleting_every_copy_deletes_the_step() {
    let mut w = two_boxes();
    let step = two_copies(&mut w);
    st(&mut w).set_body_selection(vec![2, 3]);
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    assert!(s.document.feature(step).is_none());
    assert_eq!(s.document.features().len(), 2);
    // Ein Schritt mit nur einer Kopie geht wie bisher ganz.
    s.select_single_body(Some(0));
    s.copy_bodies();
    s.paste_bodies().unwrap();
    commands::run_action(&mut w, Action::DeleteSelection);
    assert_eq!(st(&mut w).document.features().len(), 2);
}

/// Eine Kopie zusammen mit einem anderen Körper: der andere wird gelöscht, die Kopie entfernt,
/// alles in einem Rückgängig-Schritt.
#[test]
fn a_copy_and_a_box_go_together_in_one_undo_step() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.create_sphere(3.0).unwrap();
    let step = two_copies(&mut w);
    let before = undo_len(&mut w);
    let s = st(&mut w);
    assert_eq!(
        names(s),
        [
            "KoerperA",
            "KoerperB",
            "Kugel 1",
            "KoerperA (1)",
            "KoerperB (1)"
        ]
    );
    s.set_body_selection(vec![2, 3]);
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    assert_eq!(names(s), ["KoerperA", "KoerperB", "KoerperB (1)"]);
    assert!(s.document.feature(step).is_some());
    assert_eq!(undo_len(&mut w), before + 1);
    let label = w.active_tab().history().undo_label().map(str::to_string);
    assert_eq!(label, Some(tr!("undo-feature-delete")));
}

/// Mit Rückfrage: Sie nennt den Körper, und das Entfernen gehört zum bestätigten Schritt.
#[test]
fn the_question_covers_the_removed_copy() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.create_sphere(3.0).unwrap();
    two_copies(&mut w);
    let s = st(&mut w);
    let ball = s.bodies[2].source;
    let m = move_bodies(s, vec![ball]);
    s.set_body_selection(vec![2, 3]);
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    let plan = s.pending_delete.clone().expect("eine Rückfrage");
    assert_eq!(plan.dependents, [m]);
    assert!(plan.text().contains("KoerperA (1)"), "{}", plan.text());
    assert_eq!(s.bodies.len(), 5, "noch nichts geändert");
    browser::apply_delete(s, &plan).unwrap();
    assert_eq!(names(s), ["KoerperA", "KoerperB", "KoerperB (1)"]);
}

/// Scheitert das Entfernen nach dem Löschen der Schritte, bleibt alles stehen. Der Fehler wird
/// erzwungen: Der Plan nennt dieselbe Kopie zweimal.
#[test]
fn a_failed_delete_leaves_everything() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.create_sphere(3.0).unwrap();
    two_copies(&mut w);
    let s = st(&mut w);
    let ball = s.bodies[2].source;
    move_bodies(s, vec![ball]);
    s.set_body_selection(vec![2, 3]);
    let before = undo_len(&mut w);
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    let mut plan = s.pending_delete.clone().expect("eine Rückfrage");
    plan.remove.push(plan.remove[0]);
    let (bodies, steps) = (names(s), step_names(s));
    assert!(browser::apply_delete(s, &plan).is_err());
    assert_eq!((names(s), step_names(s)), (bodies, steps));
    assert!(s.message.is_some());
    assert_eq!(undo_len(&mut w), before);
}

/// Löschen eines Körpers nimmt sein Verschieben mit, aber keines, das noch andere bewegt.
#[test]
fn delete_body_takes_its_own_moves_only() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let a = s.bodies[0].source;
    move_bodies(s, vec![a]);
    s.delete_body(0).unwrap();
    assert_eq!(step_names(s), ["KoerperB"]);
    let mut w = two_boxes();
    let s = st(&mut w);
    let both = s.bodies.iter().map(|b| b.source).collect();
    move_bodies(s, both);
    assert!(s.delete_body(0).is_err());
    assert_eq!(s.bodies.len(), 2);
}

// ---- Körper durch den Schritt verfolgen -------------------------------------------------------

#[test]
fn the_chosen_body_follows_a_move_of_several_bodies() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let both: Vec<_> = s.bodies.iter().map(|b| b.source).collect();
    s.set_body_hidden(0, true);
    undo_len(&mut w);
    let s = st(&mut w);
    s.select_single_body(Some(1));
    move_bodies(s, both.clone());
    assert!(s.is_body_hidden(0) && !s.is_body_hidden(1));
    s.select_single_body(Some(1));
    undo_len(&mut w);
    commands::run_action(&mut w, Action::Undo);
    let s = st(&mut w);
    assert_eq!(s.bodies[1].source, both[1]);
    assert_eq!(s.selected_body, Some(1), "zurück zum Original");
    assert_eq!(s.chosen_body(), Some(1));
    assert!(s.is_body_hidden(0) && !s.is_body_hidden(1));
    commands::run_action(&mut w, Action::Redo);
    let s = st(&mut w);
    assert_eq!(s.bodies[1].source.index, 1);
    assert_eq!(s.selected_body, Some(1), "wieder zum verschobenen Körper");
    assert!(s.is_body_hidden(0) && !s.is_body_hidden(1));
}

// ---- Zeilen im Baum ---------------------------------------------------------------------------

/// Ein Körper einer Extrusion ist kopiert, der andere verschoben: jede Zeile einmal, mit eigener
/// Spitze und eigenem Status, auch mit dem Marker vor dem Verschieben.
#[test]
fn every_visible_body_has_one_row_and_its_own_chain() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let e = two_from_one_step(s);
    s.select_single_body(Some(0));
    s.copy_bodies();
    let c = s.paste_bodies().unwrap()[0].feature;
    let m = move_bodies(s, vec![body(e, 1)]);
    let (first, second) = ("Extrusion 1 1", "Extrusion 1 2");
    let copy = format!("{first} (1)");
    for back in [false, true] {
        if back {
            history_bar::move_marker(s, 3).unwrap();
        }
        let rows = body_row_facts(s);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert_eq!(row(&rows, first).tip, e);
        assert_eq!(row(&rows, first).status, FeatureStatus::Ok);
        assert_eq!(row(&rows, &copy).tip, c);
        assert_eq!(row(&rows, second).tip, m);
        assert_eq!(row(&rows, second).status == FeatureStatus::Ok, !back);
        assert!(rows.iter().all(|r| r.index.is_some()));
    }
    // Eine fehlgeschlagene Kopie färbt nicht auf das Original ab.
    browser::roll_to_end(s).unwrap();
    s.document.set_suppressed(c, true).unwrap();
    s.refresh();
    let rows = body_row_facts(s);
    assert_eq!(row(&rows, first).status, FeatureStatus::Ok);
    assert_eq!(row(&rows, &copy).status, FeatureStatus::Suppressed);
}

/// Mehrere Körper aus verschiedenen Schritten behalten durch ein gemeinsames Verschieben oder
/// Kopieren ihre eigene Farbe und Kette.
#[test]
fn bodies_moved_together_by_numbers_keep_their_colors() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let both: Vec<_> = s.bodies.iter().map(|b| b.source).collect();
    let before = body_row_facts(s);
    let (a, b) = (
        row(&before, "KoerperA").color,
        row(&before, "KoerperB").color,
    );
    assert_ne!(a, b);
    s.set_body_selection(vec![0, 1]);
    s.copy_bodies();
    s.paste_bodies().unwrap();
    let m = move_bodies(s, both.clone());
    let rows = body_row_facts(s);
    assert_eq!(rows.len(), 4);
    assert_eq!(row(&rows, "KoerperA").color, a);
    assert_eq!(row(&rows, "KoerperB").color, b);
    assert_eq!(
        history_bar::step_color(s, both[1].feature).get(s.dark),
        b,
        "Zeitleiste und Baum zeigen dieselbe Farbe"
    );
    // „In Zeitachse suchen“ nennt nur die eigenen Schritte, „Im Browser suchen“ das Ende.
    let j = s.body_index(body(m, 1)).unwrap();
    let find = FindRow::Body(m, Some(j));
    run_row(s, find, FindIn::Timeline);
    assert_eq!(history_bar::effective_selection(s), [both[1].feature, m]);
    assert_eq!(history_bar::browser_row_of(s, both[0].feature), Some(m));
}

/// Art und Symbol einer Kopie kommen vom Original, auch wenn sie gerade nicht zu sehen ist.
#[test]
fn a_copy_has_the_kind_of_its_source() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    s.create_cylinder(3.0, 10.0).unwrap();
    s.select_single_body(Some(0));
    s.copy_bodies();
    s.paste_bodies().unwrap();
    // Die Kopie der Kopie.
    s.copy_bodies();
    let c = s.paste_bodies().unwrap()[0].feature;
    assert!(s.bodies.iter().all(|b| b.kind == BodyKind::Cylinder));
    let icon = icons::FeatureIcon::Body(BodyKind::Cylinder);
    assert!(body_row_facts(s).iter().all(|r| r.icon == icon));
    s.document.set_suppressed(c, true).unwrap();
    s.refresh();
    assert_eq!(s.bodies.len(), 2);
    assert!(body_row_facts(s).iter().all(|r| r.icon == icon));
    // Eine Vereinigung ist keine Kopie eines Zylinders.
    s.add_boolean(0, 1, BoolOp::Union).unwrap();
    assert_eq!(s.bodies[0].kind, BodyKind::Combined);
}

#[test]
fn undo_names_the_removal() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let before = s.document.snapshot();
    s.select_single_body(Some(1));
    s.remove_bodies().unwrap();
    assert_eq!(
        undo_labels::describe_change(&before, &s.document.snapshot()),
        tr!("feature-label-remove-body")
    );
}

// ---- Suchen -----------------------------------------------------------------------------------

/// Rundet eine Kante des Körpers `j`; liefert den Schritt.
fn fillet(s: &mut AppState, j: usize) -> FeatureId {
    let edge = s.bodies[j].solid.edges.iter().next().unwrap().0;
    let art = BlendArt::Rundung { radius: 1.0 };
    s.add_blend(j, &[edge], art, false).unwrap()
}

/// „In Fenster suchen“ am Schritt `id`: die gewählten Körper.
fn found_in_window(s: &mut AppState, id: FeatureId) -> Vec<Pick> {
    s.set_selection(None);
    run_row(s, FindRow::Step(id), FindIn::Window);
    s.selection.items().to_vec()
}

/// „In Browser suchen“ am Körper `j` der Ansicht: die Zeile, zu der der Baum rollt.
fn found_in_browser(w: &mut Workspace, j: usize) -> Option<FeatureId> {
    let s = st(w);
    s.tree_reveal = None;
    s.set_selection(Some(Pick::Body(j)));
    commands::run_action_from(w, Action::FindInBrowser, Origin::Menu);
    st(w).tree_reveal
}

/// Zwei Körper einer Extrusion, nur der zweite ist gerundet: Der Schritt findet beide, jeder
/// Körper seine eigene Zeile, auch mit dem Marker vor der Rundung.
#[test]
fn find_follows_each_body_of_an_extrusion() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let e = two_from_one_step(s);
    let v = fillet(s, 1);
    // Eine Kopie gehört zu ihrem eigenen Schritt, nicht zu dem des Originals.
    s.select_single_body(Some(0));
    s.copy_bodies();
    let c = s.paste_bodies().unwrap()[0].feature;
    for back in [false, true] {
        let s = st(&mut w);
        if back {
            history_bar::move_marker(s, 2).unwrap();
        }
        assert_eq!(s.bodies.len(), if back { 2 } else { 3 });
        assert_eq!(found_in_window(s, e), [Pick::Body(0), Pick::Body(1)]);
        assert_eq!(found_in_window(s, v), [Pick::Body(1)]);
        assert_eq!(found_in_browser(&mut w, 0), Some(e));
        assert_eq!(found_in_browser(&mut w, 1), Some(v));
    }
    let s = st(&mut w);
    browser::roll_to_end(s).unwrap();
    assert_eq!(found_in_window(s, c), [Pick::Body(2)]);
    assert_eq!(found_in_browser(&mut w, 2), Some(c));
}

/// Wie oben mit einem gemeinsamen Verschieben, nach dem der erste Körper gerundet wird.
#[test]
fn find_follows_each_body_of_a_move() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let both: Vec<_> = s.bodies.iter().map(|b| b.source).collect();
    let m = move_bodies(s, both.clone());
    let v = fillet(s, 0);
    assert_eq!(found_in_window(s, m), [Pick::Body(0), Pick::Body(1)]);
    assert_eq!(found_in_window(s, v), [Pick::Body(0)]);
    assert_eq!(found_in_window(s, both[0].feature), [Pick::Body(0)]);
    assert_eq!(found_in_window(s, both[1].feature), [Pick::Body(1)]);
    assert_eq!(found_in_browser(&mut w, 0), Some(v));
    assert_eq!(found_in_browser(&mut w, 1), Some(m));
}

/// Ein neuer Körper aus einer Skizze auf einer Fläche von A gehört nicht zum Schritt von A.
#[test]
fn find_skips_bodies_built_on_the_body() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    s.create_box(DVec3::splat(10.0)).unwrap();
    let a = s.bodies[0].source;
    let solid = s.document.body(a).unwrap().clone();
    let mut faces = solid.faces.iter();
    let (id, _) = faces
        .find(|(_, f)| f.tag.as_ref().unwrap().role.starts_with("Deckel"))
        .unwrap();
    let top = FaceRef::from_face(&solid, id, &Tolerance::default()).unwrap();
    let sk = s.add_sketch(SketchPlane::OnFace(top)).unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    sketch
        .add_rectangle(DVec2::splat(1.0), DVec2::splat(4.0))
        .unwrap();
    s.close_sketch();
    let b = s.extrude_sketch(sk, 0, 5.0).unwrap();
    assert_eq!(s.bodies.len(), 2);
    assert_eq!(found_in_window(s, a.feature), [Pick::Body(0)]);
    assert_eq!(found_in_window(s, b), [Pick::Body(1)]);
}

/// Original und Kopie: jeder Schritt findet nur seinen Körper.
#[test]
fn find_keeps_original_and_copy_apart() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    s.create_box(DVec3::splat(10.0)).unwrap();
    let a = s.bodies[0].source.feature;
    s.select_single_body(Some(0));
    s.copy_bodies();
    let c = s.paste_bodies().unwrap()[0].feature;
    assert_eq!(found_in_window(s, a), [Pick::Body(0)]);
    assert_eq!(found_in_window(s, c), [Pick::Body(1)]);
}

/// „In Fenster suchen“ ist an der Zeile gesperrt, weil nichts berechnet ist, und wählt nichts.
fn window_is_locked(s: &mut AppState, row: FindRow) {
    let entries = row_entries(s, row);
    let window = entries.iter().find(|e| e.to == FindIn::Window).unwrap();
    assert_eq!(window.blocked, Some(tr!("find-not-computed")), "{row:?}");
    s.set_selection(None);
    run_row(s, row, FindIn::Window);
    assert!(s.selection.items().is_empty(), "{row:?}");
}

/// Ein BKS hat keinen Körper: Der Körper aus einer Skizze darauf gehört nicht zu ihm.
#[test]
fn find_on_a_ucs_gives_no_body() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let ucs = UcsFeature::new(SnapRef::Point(PointRef::Origin));
    let ucs = s.add_ucs(ucs, Formulas::new()).unwrap();
    let plane = SketchPlane::OnUcs(ucs, StandardPlane::XY);
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    sketch
        .add_rectangle(DVec2::ZERO, DVec2::splat(4.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 5.0).unwrap();
    assert_eq!(found_in_window(s, e), [Pick::Body(0)]);
    window_is_locked(s, FindRow::Step(ucs));
    window_is_locked(s, FindRow::Feature(ucs));
}

/// „Entfernen“ hat keinen Körper, auch nicht mit dem Marker davor.
#[test]
fn find_on_a_removal_gives_no_body() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.select_single_body(Some(0));
    s.remove_bodies().unwrap();
    let r = s.document.features().last().unwrap().id;
    window_is_locked(s, FindRow::Step(r));
    history_bar::move_marker(s, 2).unwrap();
    assert_eq!(s.bodies.len(), 2);
    window_is_locked(s, FindRow::Step(r));
}

/// Ein Netz aus einem Plug-in ist kein Kernel-Körper, steht aber in der Ansicht: Sein Schritt
/// findet es.
#[test]
fn find_on_a_plugin_mesh_gives_the_mesh() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let id = FeatureId(s.document.next_id());
    let body = NewPluginBody {
        recipe: NewRecipe::Mesh {
            mesh: tetra(),
            rotation: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        },
        color: None,
        folder: None,
        note: None,
        params: b"x".to_vec().into(),
        probe: None,
    };
    let name = "Netz".to_string();
    let ops = vec![PluginBodyOp::Insert { id, name, body }];
    s.document
        .apply_plugin_bodies("planora.test", "Test", ops)
        .unwrap();
    s.refresh();
    assert_eq!(s.bodies.len(), 3);
    assert_eq!(found_in_window(s, id), [Pick::Body(2)]);
}

/// „Nach Name wählen“ rollt zur Zeile des gefundenen Körpers, nicht zu der seines Nachbarn aus
/// demselben Schritt.
#[test]
fn select_by_name_reveals_the_row_of_the_body() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let e = two_from_one_step(s);
    let v = fillet(s, 0);
    let names = names(s);
    for (j, row) in [(0, v), (1, e)] {
        s.tree_reveal = None;
        let mut dialog = NameDialog::open(s);
        dialog.text = names[j].clone();
        dialog.search(s);
        assert!(s.selection.items().contains(&Pick::Body(j)), "{names:?}");
        assert_eq!(s.selection.items().len(), 1, "{names:?}");
        assert_eq!(s.tree_reveal, Some(row), "{names:?}");
    }
}

/// Ein unterdrücktes Verschieben an einem Körper, der anders weitergeht, bekommt keine zweite
/// Zeile für denselben Körper; sein Schritt bleibt in der Zeitleiste.
#[test]
fn a_suppressed_move_beside_the_line_has_no_row() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let a = s.bodies[0].source;
    let delta = DVec3::X;
    let first = s
        .add_feature(None, FeatureKind::Move { body: a, delta })
        .unwrap();
    s.document.set_suppressed(first, true).unwrap();
    s.refresh();
    let second = s
        .add_feature(None, FeatureKind::Move { body: a, delta })
        .unwrap();
    let rows = body_row_facts(s);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(row(&rows, "KoerperA").tip, second);
    assert_eq!(row(&rows, "KoerperA").status, FeatureStatus::Ok);
    let steps = history_bar::steps(s);
    assert!(steps.iter().any(|v| v.id == first));
}

/// Der Körper, an dem „Ausrichten“ oder „Maßstab“ seine Geometrie wählt, färbt den bewegten nicht
/// um.
#[test]
fn a_reference_to_another_body_does_not_change_the_color() {
    use planora_feature::{AlignRef, BodyMove, BodyScale, FaceRef as Face, ScaleFactors};
    let mut w = two_boxes();
    let s = st(&mut w);
    let [a, b] = [s.bodies[0].source, s.bodies[1].source];
    let before = body_row_facts(s);
    let colors = ["KoerperA", "KoerperB"].map(|n| row(&before, n).color);
    assert_ne!(colors[0], colors[1]);
    let face = |s: &AppState, j: usize| {
        let f = s.bodies[j].solid.faces.iter().next().unwrap().1;
        let tag = f.tag.clone().unwrap();
        Face {
            origin: tag.origin,
            role: tag.role,
            hint: DVec3::ZERO,
        }
    };
    let motion = Motion::Align {
        from: AlignRef::Face(face(s, 1)),
        to: AlignRef::Face(face(s, 0)),
        flip: false,
        quarter_turns: 0,
    };
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![b],
        motion,
    });
    s.document.add_feature("Ausrichten 1", kind).unwrap();
    s.refresh();
    let rows = body_row_facts(s);
    assert_eq!(
        ["KoerperA", "KoerperB"].map(|n| row(&rows, n).color),
        colors
    );
    // Auch die Reihenfolge im Baum bleibt.
    let order = |l: &[browser::BodyRowFacts]| l.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(order(&rows), order(&before));

    let b = s.document.body_ends().end(b);
    let j = s.body_index(a).unwrap();
    let solid = &s.bodies[j].solid;
    let edge = solid.edges.iter().next().unwrap().0;
    let point = PointRef::EdgeEnd {
        edge: planora_feature::EdgeRef::from_edge(solid, edge, &Tolerance::default()).unwrap(),
        end: false,
    };
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![b],
        point,
        factors: ScaleFactors::Uniform(2.0),
    });
    s.document.add_feature("Maßstab 1", kind).unwrap();
    s.refresh();
    let rows = body_row_facts(s);
    assert_eq!(
        ["KoerperA", "KoerperB"].map(|n| row(&rows, n).color),
        colors
    );
}

/// Kommt der kopierte Körper erst später im Verlauf, gibt es ihn noch: Die Meldung sagt das.
#[test]
fn a_copied_body_from_later_in_the_timeline_is_not_called_gone() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.set_body_selection(vec![1]);
    assert_eq!(s.copy_bodies(), 1);
    let ids: Vec<_> = s.document.features().iter().map(|f| f.id).collect();
    browser::roll_back_to(s, ids[0]).unwrap();
    assert_eq!(s.paste_bodies(), Ok(Vec::new()));
    assert_eq!(s.info, Some(tr!("body-paste-not-here")));
    browser::roll_to_end(s).unwrap();
    browser::set_suppressed_many(s, &ids[1..], true).unwrap();
    s.info = None;
    assert_eq!(s.paste_bodies(), Ok(Vec::new()));
    assert_eq!(s.info, Some(tr!("body-paste-not-here")));
    browser::set_suppressed_many(s, &ids[1..], false).unwrap();
    assert_eq!(s.paste_bodies().unwrap().len(), 1);
}

/// Körper gehören ihrem Dokument: Im anderen Tab sagt „Einfügen“, wohin sie passen.
#[test]
fn bodies_copied_in_another_tab_name_their_document() {
    let mut w = two_boxes();
    st(&mut w).set_body_selection(vec![0]);
    assert_eq!(st(&mut w).copy_bodies(), 1);
    w.new_tab();
    let other = tr!("body-paste-other-document");
    assert_eq!(availability(&w, Action::BodyPaste), Err(other.clone()));
    commands::run_action(&mut w, Action::BodyPaste);
    assert_eq!(st(&mut w).info, Some(other));
    w.activate(0);
    assert_eq!(availability(&w, Action::BodyPaste), Ok(()));
}

// ---- Handtest TP 9 ----------------------------------------------------------------------------

fn row_names(s: &AppState) -> Vec<String> {
    body_row_facts(s).into_iter().map(|r| r.name).collect()
}

/// H3: Ein Körper behält seinen Platz im Baum, auch wenn ihn spätere Schritte ändern; Kopien
/// stehen in der Reihenfolge, in der sie entstanden sind.
#[test]
fn a_changed_body_keeps_its_row() {
    use planora_feature::{BodyScale, ScaleFactors};
    let mut w = two_boxes();
    let s = st(&mut w);
    s.set_body_selection(vec![0]);
    s.copy_bodies();
    let first = s.paste_bodies().unwrap()[0];
    s.copy_bodies();
    s.paste_bodies().unwrap();
    let want = ["KoerperA", "KoerperB", "KoerperA (1)", "KoerperA (1) (1)"];
    assert_eq!(row_names(s), want);
    let moved = move_bodies(s, vec![first]);
    assert_eq!(row_names(s), want, "Verschieben");
    let a = s.bodies[0].source;
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![a, body(moved, 0)],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    let scaled = s.add_feature(None, kind).unwrap();
    assert_eq!(row_names(s), want, "Maßstab");
    // Auch, solange der letzte Schritt ruht.
    s.document.set_suppressed(scaled, true).unwrap();
    s.refresh();
    assert_eq!(row_names(s), want, "Maßstab unterdrückt");
}

/// Bohrung Ø 4 in die Oberseite des Körpers `r`, `at` neben ihrer Ecke.
fn drill(s: &mut AppState, r: BodyRef, at: f64, participants: Participants) -> FeatureId {
    let solid = s.document.body(r).unwrap();
    let up = |f| planora_sketch::plane_of_face(solid, f).is_some_and(|p| p.z.z > 0.999);
    let ids: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    let top = ids.into_iter().find(|f| up(*f)).unwrap();
    let top = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Hole(Box::new(HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::splat(at)),
            edges: Vec::new(),
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 4.0,
        tip_angle: None,
        extent: HoleExtent::Distance(5.0),
        flip: false,
        participants,
        kept: Vec::new(),
    }));
    let id = s.document.add_feature("Bohrung", kind).unwrap();
    s.refresh();
    id
}

fn tips(s: &AppState) -> Vec<FeatureId> {
    body_row_facts(s).into_iter().map(|r| r.tip).collect()
}

/// H3: Ohne Ergebnis (Grundkörper unterdrückt) bleibt die Zeile, wo der Körper stand, auch mit
/// einem Schritt dahinter.
#[test]
fn a_body_without_a_result_keeps_its_row() {
    for then_move in [false, true] {
        let mut w = two_boxes();
        let s = st(&mut w);
        let [a, b] = [0, 1].map(|j| s.bodies[j].source);
        let mut last = drill(s, a, 5.0, Participants::Fixed(vec![a]));
        if then_move {
            last = move_bodies(s, vec![body(last, 0)]);
        }
        assert_eq!(tips(s), [last, b.feature]);
        s.document.set_suppressed(a.feature, true).unwrap();
        s.refresh();
        assert!(s.document.body(body(last, 0)).is_none());
        assert_eq!(tips(s), [last, b.feature], "Verschieben: {then_move}");
        s.document.set_suppressed(a.feature, false).unwrap();
        s.refresh();
        assert_eq!(tips(s), [last, b.feature]);
    }
}

/// Mit „Automatisch“ weiß ohne Rechnung niemand, welche Körper der Schritt ändert: Seine Zeile
/// steht hinter dem Körper, an dem er liegt.
#[test]
fn a_failed_automatic_step_stays_beside_its_body() {
    for outside in [false, true] {
        let mut w = two_boxes();
        let s = st(&mut w);
        let [a, b] = [0, 1].map(|j| s.bodies[j].source);
        let at = if outside { 500.0 } else { 5.0 };
        let hole = drill(s, a, at, Participants::Auto);
        if !outside {
            s.document.set_suppressed(a.feature, true).unwrap();
            s.refresh();
        }
        assert!(s.document.body(body(hole, 0)).is_none());
        assert_eq!(tips(s), [a.feature, hole, b.feature], "daneben: {outside}");
    }
}

/// Abgetrennte Stücke stehen in der Reihenfolge ihrer Nummern.
#[test]
fn split_pieces_are_listed_in_order() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let a = s.create_box(DVec3::new(40.0, 10.0, 10.0)).unwrap();
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(plane).unwrap();
    s.open_sketch(sketch).unwrap();
    let (_, sk) = s.session_sketch_mut().unwrap();
    for (from, to) in [(10.0, 12.0), (20.0, 23.0)] {
        sk.add_rectangle(DVec2::new(from, -5.0), DVec2::new(to, 15.0))
            .unwrap();
    }
    let profiles = ProfileSel::Refs(sk.profiles().refs);
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch,
        profiles,
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(a, 0)]),
            ..ExtrudeOptions::default()
        })),
    };
    s.document.add_feature("Ausschneiden", kind).unwrap();
    s.refresh();
    let rows = body_row_facts(s);
    let order: Vec<_> = rows.iter().map(|r| r.index).collect();
    assert_eq!(order, [Some(0), Some(1), Some(2)], "{rows:?}");
}

/// H3: Das Ergebnis von „Kombinieren“ steht am Platz des Zielkörpers, nicht an dem des Werkzeugs.
#[test]
fn a_combined_body_takes_the_row_of_its_target() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let c = s.create_box(DVec3::splat(20.0)).unwrap();
    s.rename_feature(c, "KoerperC").unwrap();
    // Ziel C, Werkzeug A.
    let id = s.add_boolean(2, 0, BoolOp::Union).unwrap();
    let rows = body_row_facts(s);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].name, "KoerperB");
    assert_eq!(rows[1].tip, id);
}

/// Der Eintrag `text` im Menü „Bearbeiten“: angeklickt, mit den Hinweisen, die dabei stehen.
fn edit_entry(w: &mut Workspace, text: &str) -> Vec<String> {
    let ctx = context();
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let seen = frames(&ctx, [vec![], vec![]], |ui| app::edit_menu(ui, w));
    let at = place_of(&seen, text);
    let moved = |x: f32| vec![Event::PointerMoved(at + egui::vec2(x, 0.0))];
    let hover = [moved(0.0), moved(1.0), moved(0.0), vec![]];
    let seen = frames(&ctx, hover, |ui| app::edit_menu(ui, w));
    let primary = egui::PointerButton::Primary;
    click_in(&ctx, at, primary, |ui| app::edit_menu(ui, w));
    seen.into_iter().map(|s| s.text).collect()
}

/// H4: „Kopieren“ und „Einfügen“ im Menü „Bearbeiten“ gelten Körpern, sobald die Tasten es täten.
#[test]
fn copy_and_paste_from_the_edit_menu() {
    let (copy, paste) = (Action::BodyCopy.label(), Action::BodyPaste.label());
    let mut w = two_boxes();
    let seen = edit_entry(&mut w, &copy);
    let why = tr!("clip-needs-body-or-sketch");
    assert!(seen.contains(&why), "{seen:?}");
    let seen = edit_entry(&mut w, &paste);
    assert!(seen.contains(&tr!("sketch-paste-empty")), "{seen:?}");
    let seen = edit_entry(&mut w, &Action::SketchCut.label());
    let why = tr!("sketch-clip-needs-sketch");
    assert!(seen.contains(&why), "{seen:?}");

    st(&mut w).set_body_selection(vec![1]);
    edit_entry(&mut w, &copy);
    assert!(st(&mut w).can_paste_bodies());
    edit_entry(&mut w, &paste);
    assert_eq!(names(st(&mut w)), ["KoerperA", "KoerperB", "KoerperB (1)"]);
    assert!(st(&mut w).move_dialog.is_some(), "wie Strg+V");

    // Bei offenem Fenster ruhen die Tasten, der Eintrag ebenso.
    let steps = st(&mut w).document.features().len();
    let seen = edit_entry(&mut w, &paste);
    assert!(seen.contains(&tr!("command-box-busy")), "{seen:?}");
    assert_eq!(st(&mut w).document.features().len(), steps);

    // In alten Versionen gilt der Grund der Version.
    let mut w = two_boxes();
    st(&mut w).set_body_selection(vec![1]);
    w.active_tab_mut().read_only = true;
    let seen = edit_entry(&mut w, &copy);
    assert!(
        seen.contains(&tr!("shell-old-version-readonly")),
        "{seen:?}"
    );
}

/// 4832, in Fusion gemessen: Körper, Skizze und Ebene zusammen gewählt gehen mit Entf ohne
/// Rückfrage alle weg, ein Strg+Z holt alles zurück.
#[test]
fn a_mixed_selection_goes_in_one_step() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(plane).unwrap();
    let level = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 30.0,
        to: None,
    };
    let level = s.add_plane(level).unwrap();
    let all = step_names(s);
    let before = undo_len(&mut w);
    // Körper und Ebene in der Ansicht mit Strg, die Skizze im Baum mit Strg; in jeder Folge.
    let view = |s: &mut AppState, p| s.apply_selection(&[p], SelectMode::Toggle);
    for sketch_first in [false, true] {
        let s = st(&mut w);
        s.selected_feature = None;
        s.select_single_body(None);
        s.set_selection(None);
        if sketch_first {
            s.toggle_browser_mixed(None, Some(sketch));
        }
        view(s, Pick::Body(0));
        view(s, Pick::Plane(level));
        if !sketch_first {
            s.toggle_browser_mixed(None, Some(sketch));
        }
        assert_eq!(s.selected_steps().len(), 2, "{sketch_first}");
        commands::run_action(&mut w, Action::DeleteSelection);
        let s = st(&mut w);
        assert_eq!(s.pending_delete, None, "keine Rückfrage");
        assert_eq!(step_names(s), ["KoerperB"], "{sketch_first}");
        assert_eq!(undo_len(&mut w), before + 1);
        commands::run_action(&mut w, Action::Undo);
        assert_eq!(step_names(st(&mut w)), all);
        assert_eq!(undo_len(&mut w), before);
    }
}

/// Strg-Klicks im Baum sammeln Körper, Skizzen und Ebenen und nehmen sie wieder heraus.
#[test]
fn ctrl_clicks_in_the_tree_mix_kinds() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(plane).unwrap();
    let level = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 30.0,
        to: None,
    };
    let level = s.add_plane(level).unwrap();
    // Die Ebene ist nur als Zeile gewählt.
    s.set_selection(None);
    s.select_single_body(None);
    s.selected_feature = Some(level);
    s.toggle_browser_mixed(Some(Pick::Body(1)), None);
    s.toggle_browser_mixed(Some(Pick::Body(0)), None);
    s.toggle_browser_mixed(None, Some(sketch));
    assert_eq!(s.body_selection(), [1, 0]);
    assert_eq!(s.selected_steps(), [level, sketch]);
    s.toggle_browser_mixed(Some(Pick::Body(1)), None);
    s.toggle_browser_mixed(Some(Pick::Plane(level)), None);
    assert_eq!(s.body_selection(), [0]);
    assert_eq!(s.selected_steps(), [sketch]);
}

/// Hängt ein nicht gewählter Schritt an der Auswahl, fragt „Löschen“ weiter nach.
#[test]
fn a_mixed_selection_asks_before_it_takes_others_along() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let level = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 30.0,
        to: None,
    };
    let level = s.add_plane(level).unwrap();
    s.new_sketch_on_plane(level).unwrap();
    let n = s.document.features().len();
    s.set_selection(None);
    s.apply_selection(&[Pick::Body(0), Pick::Plane(level)], SelectMode::Toggle);
    commands::run_action(&mut w, Action::DeleteSelection);
    let s = st(&mut w);
    assert!(s.pending_delete.is_some());
    assert_eq!(s.document.features().len(), n);
}

/// H5: Einträge, die ein Fenster öffnen, enden mit „…“, im Menü und im Rechtsklickmenü.
#[test]
fn entries_with_a_window_end_with_dots() {
    let mut w = two_boxes();
    let ctx = context();
    let primary = egui::PointerButton::Primary;
    let far = egui::pos2(1900.0, 1000.0);
    let menu = click_in(&ctx, far, primary, |ui| app::edit_menu(ui, &mut w));
    let s = st(&mut w);
    let ctx = context();
    click_in(&ctx, far, egui::PointerButton::Middle, |ui| {
        browser::show(ui, s);
    });
    let rows = browser::eye_rects(&ctx);
    let eye = rows.iter().find(|(n, _)| n == "KoerperB").expect("Zeile").1;
    let row = eye.center() + egui::vec2(80.0, 0.0);
    let tree = click_in(&ctx, row, egui::PointerButton::Secondary, |ui| {
        browser::show(ui, s);
    });
    for seen in [menu, tree] {
        let has = |t: &str| seen.iter().any(|s| s.text == t);
        for a in [Action::MoveCopy, Action::Align, Action::Scale] {
            assert!(has(&format!("{} …", a.label())), "{a:?}");
            assert!(!has(&a.label()), "{a:?} ohne Punkte");
        }
        assert!(has(&Action::RemoveBody.label()));
    }
}
