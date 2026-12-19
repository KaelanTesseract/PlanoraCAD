//! TP 8 Task 8: Auswahlsätze in Browser und Ansicht (Spec §4, §5.6). Erstellen aus der Auswahl,
//! Auflösen nach einer Neuberechnung, verlorene Bezüge als Warnung, je ein Rückgängig-Schritt für
//! Erstellen, Aktualisieren, Umbenennen und Löschen, Auswählen ohne Schritt, nicht bezugsfähige
//! Elemente werden ausgelassen; dazu der Ordner „Auswahlsätze“ im Browser.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::browser::{self, Folder};
use planora_app::selection::SelectMode;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_exchange::ExchangeMesh;
use planora_feature::{FeatureId, FieldKey, Formulas, ParamEdit, ParamId, SelectionSetId};
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_render::{FaceRef, Pick};
use std::sync::Arc;

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn ws() -> Workspace {
    Workspace::new(None, Config::default())
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn observe(w: &mut Workspace) {
    w.observe_history(false);
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

/// Deckfläche (ebene Fläche mit Normale +z ganz oben) des Körpers `i`.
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

fn face(body: usize, face: Id<Face>) -> Pick {
    Pick::Face(FaceRef { body, face })
}

/// Index in `bodies` des Körpers, der aus dem Feature `id` entsteht.
fn body_of(s: &AppState, id: FeatureId) -> usize {
    s.bodies
        .iter()
        .position(|b| b.source.feature == id)
        .expect("Körper des Features")
}

fn set_param(s: &mut AppState, id: ParamId, name: &str, formula: &str) {
    let p = s.document.parameter(id).unwrap().clone();
    s.edit_parameter(
        id,
        ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit: p.unit,
            comment: p.comment,
        },
    )
    .unwrap();
}

fn cube_mesh() -> ExchangeMesh {
    ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    }
}

/// Legt einen Satz an und beendet das Umbenennen in der Zeile (ohne Spur), dann ein Bild.
fn create(w: &mut Workspace) -> SelectionSetId {
    let s = st(w);
    let id = s.create_selection_set().unwrap();
    s.selection_set_rename = None;
    observe(w);
    id
}

#[test]
fn create_from_faces_and_reselect_after_recompute() {
    let mut w = ws();
    let p = st(&mut w).add_parameter().unwrap();
    set_param(st(&mut w), p, "Breite", "40");
    let q = st(&mut w)
        .create_box_with(
            DVec3::new(40.0, 20.0, 10.0),
            [(FieldKey::Breite, "Breite".to_string())]
                .into_iter()
                .collect::<Formulas>(),
        )
        .unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    let top = top_face(s, b);
    s.apply_selection(&[face(b, top)], SelectMode::Replace);
    let id = create(&mut w);
    let s = st(&mut w);
    assert_eq!(s.document.selection_sets().get(id).unwrap().items.len(), 1);
    assert_eq!(
        s.document.selection_sets().get(id).unwrap().name,
        format!("{}1", tr("selection-set-name-stem")),
        "Vorgabename wie Fusion"
    );
    // Parameter ändern: Der Körper wird neu berechnet.
    set_param(s, p, "Breite", "60");
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    assert!((s.bodies[b].bounds.1.x - s.bodies[b].bounds.0.x - 60.0).abs() < 1e-6);
    s.set_selection(None);
    s.select_set(id, SelectMode::Replace);
    let top = top_face(s, b);
    assert_eq!(s.selection.items(), &[face(b, top)], "dieselbe Fläche");
    assert_eq!(s.resolve_set(id), (vec![face(b, top)], 0));
}

#[test]
fn deleted_feature_keeps_set_and_warns() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let q = st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    s.apply_selection(&[Pick::Body(b)], SelectMode::Replace);
    let id = create(&mut w);
    assert_eq!(st(&mut w).resolve_set(id), (vec![Pick::Body(b)], 0));
    assert_eq!(browser::selection_set_warning(st(&mut w), id), None);
    st(&mut w).delete_feature(q).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let set = s.document.selection_sets().get(id).expect("Satz bleibt");
    assert_eq!(set.items.len(), 1, "der Bezug bleibt gespeichert");
    assert_eq!(s.resolve_set(id), (vec![], 1));
    assert_eq!(
        browser::selection_set_warning(s, id).as_deref(),
        Some("1 Element nicht gefunden")
    );
    // Auswählen wählt nur, was es gibt; kein Fehler.
    s.set_selection(None);
    s.select_set(id, SelectMode::Replace);
    assert!(s.selection.is_empty());
    assert_eq!(s.message, None);
}

#[test]
fn undo_restores_lost_item() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let q = st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    let top = top_face(s, b);
    s.apply_selection(&[Pick::Body(b), face(b, top)], SelectMode::Replace);
    let id = create(&mut w);
    st(&mut w).delete_feature(q).unwrap();
    observe(&mut w);
    assert_eq!(st(&mut w).resolve_set(id), (vec![], 2));
    w.active_tab_mut().undo().unwrap();
    let s = st(&mut w);
    let b = body_of(s, q);
    let top = top_face(s, b);
    assert_eq!(s.resolve_set(id), (vec![Pick::Body(b), face(b, top)], 0));
}

#[test]
fn create_is_one_undo_step() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let steps = undo_len(&w);
    st(&mut w).apply_selection(&[Pick::Body(0)], SelectMode::Replace);
    let id = create(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some(tr("undo-selection-set-create").as_str())
    );
    // Umbenennen: ein Schritt; ungültig (leer) behält den alten Namen und meldet den Grund.
    let s = st(&mut w);
    let old = s.document.selection_sets().get(id).unwrap().name.clone();
    assert!(s.rename_selection_set(id, "   ").is_err());
    assert_eq!(s.document.selection_sets().get(id).unwrap().name, old);
    assert_eq!(
        s.message.as_deref(),
        Some(tr("selection-set-name-empty").as_str())
    );
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1, "nichts geändert");
    st(&mut w).rename_selection_set(id, "Deckel").unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 2);
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some(tr("undo-selection-set-rename").as_str())
    );
    // Aktualisieren ersetzt den Inhalt durch die aktuelle Auswahl: ein Schritt.
    let s = st(&mut w);
    let top = top_face(s, 0);
    s.apply_selection(&[face(0, top)], SelectMode::Replace);
    s.update_selection_set(id).unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 3);
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some(tr("undo-selection-set-update").as_str())
    );
    assert_eq!(st(&mut w).resolve_set(id), (vec![face(0, top)], 0));
    // Löschen: ein Schritt, nur der Satz.
    st(&mut w).delete_selection_set(id).unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 4);
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some(tr("undo-selection-set-delete").as_str())
    );
    assert!(st(&mut w).document.selection_sets().is_empty());
    assert_eq!(st(&mut w).bodies.len(), 1, "der Körper bleibt");
    // Rückgängig holt den Satz zurück; noch dreimal, dann ist er weg.
    w.active_tab_mut().undo().unwrap();
    assert!(st(&mut w).document.selection_sets().get(id).is_some());
    for _ in 0..3 {
        w.active_tab_mut().undo().unwrap();
    }
    assert!(st(&mut w).document.selection_sets().is_empty());
    assert_eq!(undo_len(&w), steps);
}

#[test]
fn select_set_is_no_undo_step() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    st(&mut w).apply_selection(&[Pick::Body(0)], SelectMode::Replace);
    let id = create(&mut w);
    let steps = undo_len(&w);
    let edits = st(&mut w).document.edit_count();
    let s = st(&mut w);
    s.apply_selection(&[Pick::Body(1)], SelectMode::Replace);
    s.select_set(id, SelectMode::Replace);
    assert_eq!(s.selection.items(), &[Pick::Body(0)]);
    // Umschalt fügt hinzu, Strg schaltet um (§5.2).
    s.apply_selection(&[Pick::Body(1)], SelectMode::Replace);
    s.select_set(id, SelectMode::Add);
    assert_eq!(s.selection.items(), &[Pick::Body(1), Pick::Body(0)]);
    s.select_set(id, SelectMode::Toggle);
    assert_eq!(s.selection.items(), &[Pick::Body(1)]);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps, "kein Rückgängig-Schritt");
    assert_eq!(st(&mut w).document.edit_count(), edits, "keine Änderung");
}

#[test]
fn untagged_item_is_skipped_with_info() {
    let mut w = ws();
    let q = st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    st(&mut w)
        .import_mesh("Würfel", Arc::new(cube_mesh()), 10.0)
        .unwrap();
    observe(&mut w);
    let steps = undo_len(&w);
    // Leere Auswahl: Fehler, kein Satz.
    let s = st(&mut w);
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    assert_eq!(
        s.create_selection_set(),
        Err(tr("selection-set-nothing-selected"))
    );
    assert!(s.document.selection_sets().is_empty());
    let b = body_of(s, q);
    let m = (0..s.bodies.len()).find(|&i| s.is_mesh(i)).unwrap();
    let top = top_face(s, b);
    // Eine Netzfläche hat keine Marke: Sie wird ausgelassen, der Rest kommt in den Satz.
    s.apply_selection(
        &[face(m, Id::from_index(0)), face(b, top)],
        SelectMode::Replace,
    );
    let id = s.create_selection_set().unwrap();
    s.selection_set_rename = None;
    assert_eq!(s.document.selection_sets().get(id).unwrap().items.len(), 1);
    assert_eq!(
        s.info.as_deref(),
        Some("1 Element ohne stabilen Bezug wurde ausgelassen.")
    );
    assert_eq!(s.message, None);
    observe(&mut w);
    // Der ganze Netzkörper geht.
    let s = st(&mut w);
    s.apply_selection(&[Pick::Body(m)], SelectMode::Replace);
    let mesh_set = s.create_selection_set().unwrap();
    s.selection_set_rename = None;
    assert_eq!(s.resolve_set(mesh_set), (vec![Pick::Body(m)], 0));
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 2);
}

// ---- Browser ---------------------------------------------------------------------------------

const SIZE: Vec2 = vec2(400.0, 900.0);

struct Win {
    ctx: egui::Context,
    time: f64,
}

impl Win {
    fn new() -> Win {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Win { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> String {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| {
            browser::show_with(ui, s, false);
        });
        let texts = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
        texts
    }

    fn settle(&mut self, s: &mut AppState) -> String {
        let mut t = String::new();
        for _ in 0..3 {
            t = self.frame(s, vec![]);
        }
        t
    }

    fn click(&mut self, s: &mut AppState, p: Pos2, modifiers: Modifiers) {
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }

    fn row(&self, name: &str) -> Pos2 {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Zeile {name:?} fehlt"))
    }
}

#[test]
fn folder_only_with_sets_and_row_selects_content() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let mut win = Win::new();
    let has_folder = |win: &Win| {
        browser::folder_rects(&win.ctx)
            .iter()
            .any(|(f, _)| *f == Folder::SelectionSets)
    };
    win.settle(st(&mut w));
    assert!(!has_folder(&win), "ohne Sätze kein Ordner");
    st(&mut w).apply_selection(&[Pick::Body(0)], SelectMode::Replace);
    let id = st(&mut w).create_selection_set().unwrap();
    // Die neue Zeile steht im Umbenennen: Name tippen, Enter.
    win.settle(st(&mut w));
    assert!(has_folder(&win));
    win.frame(
        st(&mut w),
        vec![
            Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("Deckel".into()),
        ],
    );
    win.frame(
        st(&mut w),
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let texts = win.settle(st(&mut w));
    let s = st(&mut w);
    assert_eq!(s.selection_set_rename, None);
    assert_eq!(s.document.selection_sets().get(id).unwrap().name, "Deckel");
    assert!(texts.contains(&tr("tree-folder-selection-sets")), "{texts}");
    // Klick auf die Zeile wählt den Inhalt (ersetzt die Auswahl).
    s.apply_selection(&[Pick::Body(1)], SelectMode::Replace);
    let p = win.row("Deckel");
    win.click(st(&mut w), p, Modifiers::NONE);
    assert_eq!(st(&mut w).selection.items(), &[Pick::Body(0)]);
    // Umschalt fügt hinzu.
    st(&mut w).apply_selection(&[Pick::Body(1)], SelectMode::Replace);
    win.click(st(&mut w), p, Modifiers::SHIFT);
    assert_eq!(
        st(&mut w).selection.items(),
        &[Pick::Body(1), Pick::Body(0)]
    );
    // Löschen des letzten Satzes: Ordner weg.
    st(&mut w).delete_selection_set(id).unwrap();
    win.settle(st(&mut w));
    assert!(!has_folder(&win));
}
