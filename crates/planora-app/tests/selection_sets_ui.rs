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
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{
    FeatureId, FieldKey, Formulas, ParamEdit, ParamId, SelectionSetId, SetItem, StandardPlane,
};
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_render::{FaceRef, Pick};
use std::sync::Arc;

mod common;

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

/// Was das Testfenster zeichnet: den Browser (auf einer alten Version: `read_only`) oder das
/// Rechtsklickmenü der Ansicht für Ebenen, Achsen, Grundebenen und Leinwände.
#[derive(Clone, Copy)]
enum Show {
    Browser { read_only: bool },
    SetMenu,
}

struct Win {
    ctx: egui::Context,
    time: f64,
    show: Show,
    seen: Vec<common::Seen>,
}

impl Win {
    fn new() -> Win {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Win {
            ctx,
            time: 0.0,
            show: Show::Browser { read_only: false },
            seen: Vec::new(),
        }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> String {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let show = self.show;
        let out = self.ctx.run_ui(raw, |ui| match show {
            Show::Browser { read_only } => browser::show_with(ui, s, read_only),
            Show::SetMenu => planora_app::marking_menu::view::show(ui, s),
        });
        let texts = planora_app::testing::collect_texts(&out);
        self.seen = common::collect_seen(&out.shapes);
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
        self.press(s, p, PointerButton::Primary, modifiers);
    }

    /// Rechtsklick (öffnet ein Kontextmenü).
    fn secondary(&mut self, s: &mut AppState, p: Pos2) {
        self.press(s, p, PointerButton::Secondary, Modifiers::NONE);
    }

    fn press(&mut self, s: &mut AppState, p: Pos2, button: PointerButton, modifiers: Modifiers) {
        let button = |pressed| Event::PointerButton {
            pos: p,
            button,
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

    /// Mitte des gezeichneten Texts `text` (zuletzt gezeichnetes Bild).
    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .find(|x| x.text == text)
            .map(|x| x.rect.center())
            .unwrap_or_else(|| panic!("{text:?} fehlt: {}", common::join(&self.seen)))
    }

    /// Klickt den Menüeintrag `text` (nach einem Rechtsklick).
    fn click_text(&mut self, s: &mut AppState, text: &str) {
        let p = self.at(text);
        self.click(s, p, Modifiers::NONE);
        self.settle(s);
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

/// Eine Konstruktionsebene über der XY-Ebene (ein Schritt).
fn plane(w: &mut Workspace) -> FeatureId {
    let id = st(w)
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 5.0,
            to: None,
        })
        .unwrap();
    observe(w);
    id
}

fn plane_name(s: &AppState, id: FeatureId) -> String {
    s.document.feature(id).unwrap().name.clone()
}

/// Die Elemente des einzigen Satzes.
fn only_set_items(s: &AppState) -> Vec<SetItem> {
    let sets = &s.document.selection_sets().sets;
    assert_eq!(sets.len(), 1, "genau ein Satz");
    sets[0].items.clone()
}

#[test]
fn browser_plane_row_menu_creates_set() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let id = plane(&mut w);
    let s = st(&mut w);
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    let name = plane_name(s, id);
    let mut win = Win::new();
    win.settle(st(&mut w));
    // Rechtsklick auf die Ebenenzeile (nicht gewählt): „Auswahlsatz erstellen“ wählt sie und legt
    // den Satz an.
    let p = win.row(&name);
    win.secondary(st(&mut w), p);
    win.settle(st(&mut w));
    win.click_text(st(&mut w), &tr("selection-set-create"));
    let s = st(&mut w);
    assert_eq!(only_set_items(s), vec![SetItem::Plane(id)]);
    assert_eq!(s.selection.items(), &[Pick::Plane(id)]);
    assert!(s.selection_set_rename.is_some(), "Zeile im Umbenennen");
    observe(&mut w);
}

/// Rechtsklick der Ansicht auf `pick` (TP 8 E3): wählen wie dort, dann Rad und Liste öffnen.
fn open_set_menu(s: &mut AppState, pick: Pick) {
    s.select_set_pick(pick);
    planora_app::marking_menu::view::open(
        s,
        egui::pos2(100.0, 100.0),
        Rect::from_min_size(Pos2::ZERO, SIZE),
    );
}

#[test]
fn view_right_click_on_plane_creates_set_and_keeps_selection() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let id = plane(&mut w);
    let s = st(&mut w);
    // Die Ebene gehört zu einer Mehrfachauswahl: Sie bleibt, der Satz enthält beides.
    s.apply_selection(&[Pick::Body(0), Pick::Plane(id)], SelectMode::Replace);
    open_set_menu(s, Pick::Plane(id));
    assert_eq!(s.selection.items(), &[Pick::Body(0), Pick::Plane(id)]);
    let mut win = Win::new();
    win.show = Show::SetMenu;
    win.settle(st(&mut w));
    win.click_text(st(&mut w), &tr("selection-set-create"));
    let s = st(&mut w);
    assert!(s.marking.is_none(), "Menü zu");
    assert_eq!(only_set_items(s).len(), 2);
    assert!(only_set_items(s).contains(&SetItem::Plane(id)));
    // Eine Grundebene außerhalb der Auswahl wird allein gewählt.
    open_set_menu(s, Pick::OriginPlane(StandardPlane::XZ));
    assert_eq!(s.selection.items(), &[Pick::OriginPlane(StandardPlane::XZ)]);
    assert_eq!(s.selected_body, None);
    assert!(s.has_set_selection());
}

#[test]
fn read_only_disables_set_edits() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let id = plane(&mut w);
    st(&mut w).apply_selection(&[Pick::Body(0)], SelectMode::Replace);
    let set = create(&mut w);
    let name = st(&mut w)
        .document
        .selection_sets()
        .get(set)
        .unwrap()
        .name
        .clone();
    let edits = st(&mut w).document.edit_count();
    let mut win = Win::new();
    win.show = Show::Browser { read_only: true };
    win.settle(st(&mut w));
    // Satzzeile: Aktualisieren, Umbenennen, Löschen gesperrt, Auswählen geht.
    st(&mut w).apply_selection(&[Pick::Plane(id)], SelectMode::Replace);
    for entry in ["selection-set-update", "tree-rename", "tree-delete"] {
        let p = win.row(&name);
        win.secondary(st(&mut w), p);
        win.settle(st(&mut w));
        win.click_text(st(&mut w), &tr(entry));
        win.frame(
            st(&mut w),
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        win.settle(st(&mut w));
    }
    let s = st(&mut w);
    assert_eq!(s.document.edit_count(), edits, "nichts geändert");
    assert_eq!(s.selection_set_rename, None);
    assert_eq!(s.document.selection_sets().get(set).unwrap().name, name);
    let p = win.row(&name);
    win.secondary(st(&mut w), p);
    win.settle(st(&mut w));
    win.click_text(st(&mut w), &tr("selection-set-select"));
    assert_eq!(
        st(&mut w).selection.items(),
        &[Pick::Body(0)],
        "Auswählen geht"
    );
    // Menü der Ansicht: „Auswahlsatz erstellen“ gesperrt.
    let s = st(&mut w);
    s.read_only_view = true;
    open_set_menu(s, Pick::Plane(id));
    win.show = Show::SetMenu;
    win.settle(st(&mut w));
    win.click_text(st(&mut w), &tr("selection-set-create"));
    assert_eq!(st(&mut w).document.selection_sets().sets.len(), 1);
    assert_eq!(st(&mut w).document.edit_count(), edits);
}

// ---- Nacharbeit aus der Abschlussprüfung ------------------------------------------------------

/// Abschlussprüfung Important 3: Ein Klick auf eine Körperzeile wählt den Körper auch in der
/// Auswahl; Strg-Klick oder Umschalt-Fenster in der Ansicht nehmen einen zweiten dazu, statt den
/// ersten still zu verlieren.
#[test]
fn browser_body_click_then_view_ctrl_click_gives_two_bodies() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let mut win = Win::new();
    win.settle(st(&mut w));
    let name = st(&mut w).bodies[0].name.clone();
    let p = win.row(&name);
    for mode in [SelectMode::Toggle, SelectMode::Add] {
        // Lange genug warten, dass der zweite Klick kein Doppelklick wird.
        for _ in 0..10 {
            win.settle(st(&mut w));
        }
        win.click(st(&mut w), p, Modifiers::NONE);
        let s = st(&mut w);
        assert_eq!(s.selected_body, Some(0));
        assert_eq!(s.selection.items(), &[Pick::Body(0)], "Browser wählt");
        // Strg-Klick bzw. Umschalt-Fenster in der Ansicht auf Körper 1.
        s.apply_selection(&[Pick::Body(1)], mode);
        assert_eq!(s.body_selection(), vec![0, 1], "{mode:?}: beide Körper");
    }
}

/// Abschlussprüfung Important 4: Die Warnung einer Satzzeile wird je Dokument- und Rechenstand
/// nur einmal aufgelöst, stimmt aber nach jeder Änderung.
#[test]
fn set_warning_is_resolved_once_per_state() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let q = st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    s.apply_selection(&[Pick::Body(b)], SelectMode::Replace);
    let id = create(&mut w);
    let s = st(&mut w);
    let start = s.set_missing_misses();
    for _ in 0..5 {
        assert_eq!(browser::selection_set_warning(s, id), None);
    }
    assert_eq!(s.set_missing_misses(), start + 1, "einmal je Stand");
    s.delete_feature(q).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    for _ in 0..5 {
        assert_eq!(
            browser::selection_set_warning(s, id).as_deref(),
            Some("1 Element nicht gefunden"),
            "nach dem Löschen"
        );
    }
    assert_eq!(s.set_missing_misses(), start + 2);
    // Auch der Browser rechnet nicht je Bild neu.
    let mut win = Win::new();
    win.settle(st(&mut w));
    win.settle(st(&mut w));
    assert_eq!(st(&mut w).set_missing_misses(), start + 2, "Browser");
}

/// Welche Ecke des Quaders `b` ist es (je Achse oben oder unten)?
fn corner(s: &AppState, b: usize, edge: Id<planora_kernel::Edge>, end: bool) -> [bool; 3] {
    let solid = &s.bodies[b].solid;
    let e = solid.edges.get(edge).unwrap();
    let v = if end { e.end } else { e.start };
    let p = solid.vertices.get(v).unwrap().point;
    let (lo, hi) = s.bodies[b].bounds;
    let mid = (lo + hi) * 0.5;
    [p.x > mid.x, p.y > mid.y, p.z > mid.z]
}

/// 4836: Eine Körperecke im Auswahlsatz (Kante und Ende) trifft nach einer Neuberechnung dieselbe
/// Ecke: Bei einem Quader, dessen Breite sich ändert, bleibt jede der 24 Wahlen auf ihrer Ecke.
/// (Nicht nachstellbar; abgesichert. Ein Kippen des Endes bei umgekehrter Kantenrichtung bräuchte
/// einen Ortspunkt je Ecke im Dateiformat und ist deshalb nicht geändert.)
#[test]
fn a_set_vertex_keeps_its_corner_after_a_recompute() {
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
    let edges: Vec<_> = s.bodies[b].solid.edges.iter().map(|(id, _)| id).collect();
    assert_eq!(edges.len(), 12);
    let mut sets = Vec::new();
    for &edge in &edges {
        for end in [false, true] {
            let want = corner(s, b, edge, end);
            let pick = Pick::Vertex { body: b, edge, end };
            let id = s.create_selection_set_of(&[pick]).unwrap();
            sets.push((id, want));
        }
    }
    set_param(s, p, "Breite", "60");
    observe(&mut w);
    let s = st(&mut w);
    let b = body_of(s, q);
    for (id, want) in sets {
        let (picks, missing) = s.resolve_set(id);
        assert_eq!(missing, 0);
        let [Pick::Vertex { body, edge, end }] = picks[..] else {
            panic!("{picks:?}")
        };
        assert_eq!(corner(s, body, edge, end), want);
        assert_eq!(body, b);
    }
}

/// 4837: Ursprungsachsen sind in der Ansicht nicht wählbar (es gibt kein `Pick` dafür); ein Satz
/// aus einer Datei mit einer solchen Achse löst sie zu nichts auf, ohne sie als verloren zu zählen.
#[test]
fn an_origin_axis_in_a_set_is_skipped_without_a_warning() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    let id = s.create_selection_set_of(&[Pick::Body(0)]).unwrap();
    let mut items = s.document.selection_sets().get(id).unwrap().items.clone();
    items.push(SetItem::OriginAxis(planora_feature::planes::StdAxis::X));
    assert!(s.document.update_selection_set(id, items));
    let (picks, missing) = s.resolve_set(id);
    assert_eq!(picks, vec![Pick::Body(0)]);
    assert_eq!(missing, 0, "nicht gewählt und nicht verloren");
}
