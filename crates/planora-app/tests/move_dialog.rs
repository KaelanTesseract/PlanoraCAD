//! Fenster „Verschieben/Kopieren“ (TP 9 E1, Messung O1 bis O13): Felder je Typ, Vorschau als
//! Matrix ohne Neuberechnung, OK als ein Rückgängig-Schritt, Abbrechen ohne Spur, die Wege zum
//! Fenster und die Kopien nach Strg+V.

mod common;

use std::sync::Arc;

use common::Seen;
use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::browser;
use planora_app::command_box::{self, HitAction};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::{Action, Area};
use planora_app::marking_menu::{Slot, slot_action};
use planora_app::move_dialog::{MoveDialog, MoveDirection, MoveField, MoveSlot, MoveType};
use planora_app::plane_dialog::PlaneClick;
use planora_app::snap_pick::snap_candidates;
use planora_app::state::{AppState, BodyKind, StandardPlane, mesh_locked_hint};
use planora_app::theme;
use planora_app::workspace::{DocTab, Workspace};
use planora_drawing::{Paper, Projection, Sheet};
use planora_exchange::ExchangeMesh;
use planora_feature::planes::PointRef;
use planora_feature::{
    BodyRef, CurveAt, FeatureKind, FieldKey, Motion, SnapRef, Space, recompute_runs,
};
use planora_i18n::tr;
use planora_math::{DMat4, DVec3};
use planora_project::config::Config;
use planora_render::{EdgeRef, FaceRef, Pick};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Arbeitsbereich mit den Quadern „A“ (Kante 20) und „B“ (Kante 10): A steht am
/// Ursprung, B daneben. A ist gewählt.
fn two_boxes() -> Workspace {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    for (name, size) in [("A", 20.0), ("B", 10.0)] {
        let id = s.create_box(DVec3::splat(size)).unwrap();
        s.rename_feature(id, name).unwrap();
    }
    s.set_body_selection(vec![0]);
    w.active_tab_mut().observe_history(false);
    w
}

fn undo_len(w: &mut Workspace) -> usize {
    let tab = w.active_tab_mut();
    tab.observe_history(false);
    tab.history().undo_len()
}

/// Die Kopier- und Verschiebeschritte des Dokuments der Reihe nach.
fn kinds(s: &AppState) -> Vec<&'static str> {
    let kind = |k: &FeatureKind| match k {
        FeatureKind::CopyBodies(_) => Some("Kopie"),
        FeatureKind::MoveBodies(_) => Some("Verschieben"),
        _ => None,
    };
    let all = s.document.features().iter();
    all.filter_map(|f| kind(&f.kind)).collect()
}

/// Kleinste und größte Ecke des Körpers `body`.
fn extent(s: &AppState, body: BodyRef) -> (DVec3, DVec3) {
    let e = s.body_extent(s.body_index(body).unwrap()).unwrap();
    (e.min, e.max)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

fn face(s: &AppState, body: usize) -> PlaneClick {
    let (face, _) = s.bodies[body].solid.faces.iter().next().unwrap();
    PlaneClick::View(Pick::Face(FaceRef { body, face }))
}

/// Klick auf die Kante des Körpers `body` zwischen `a` und `b`.
fn edge(s: &AppState, body: usize, a: DVec3, b: DVec3) -> PlaneClick {
    let solid = &s.bodies[body].solid;
    let found = solid.edges.iter().find(|(_, e)| {
        let (p, q) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
        (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
    });
    let edge = found.expect("Kante").0;
    PlaneClick::View(Pick::Edge(EdgeRef { body, edge }))
}

/// Fangpunkt am Ende einer Kante des Körpers `body`, das bei `p` liegt.
fn corner(s: &AppState, body: usize, p: DVec3) -> SnapRef {
    let edges = s.bodies[body].solid.edges.iter();
    let mut hits =
        edges.flat_map(|(edge, _)| snap_candidates(s, &Pick::Edge(EdgeRef { body, edge })));
    let end = |snap: &SnapRef| {
        matches!(
            snap,
            SnapRef::Curve {
                at: CurveAt::Start | CurveAt::End,
                ..
            }
        )
    };
    hits.find(|h| near(h.pos, p) && end(&h.snap))
        .expect("Ecke")
        .snap
}

fn origin() -> SnapRef {
    SnapRef::Point(PointRef::Origin)
}

// ---- Felder -----------------------------------------------------------------------------------

#[test]
fn fields_match_each_type() {
    use FieldKey::{Abstand, Winkel, WinkelX, WinkelY, WinkelZ, X, Y, Z};
    use MoveField::{Copy, Direction, Number, Pivot, ResetPosition, Slot, Space, Type};
    let mut w = two_boxes();
    let s = st(&mut w);
    let head = [Slot(MoveSlot::Bodies), Type];
    let of = |d: &MoveDialog| {
        let all = d.fields();
        // Nur eine Objektart: kein Feld „Objekt verschieben“.
        assert_eq!(all[..2], head);
        all[2..].to_vec()
    };
    let mut d = MoveDialog::new(s);
    assert_eq!(d.move_type(), MoveType::Free);
    let xyz = [Number(X), Number(Y), Number(Z)];
    let angles = [Number(WinkelX), Number(WinkelY), Number(WinkelZ)];
    assert_eq!(of(&d), [&[Pivot][..], &xyz, &angles, &[Copy]].concat());

    d.set_type(s, MoveType::Translate);
    assert_eq!(d.direction(), MoveDirection::Component);
    assert_eq!(of(&d), [&[Direction][..], &xyz, &[Copy]].concat());
    d.set_direction(MoveDirection::Design);
    assert_eq!(of(&d), [&[Direction][..], &xyz, &[Copy]].concat());
    d.set_direction(MoveDirection::Pick);
    let along = [Direction, Slot(MoveSlot::Direction), Number(Abstand), Copy];
    assert_eq!(of(&d), along);
    assert_eq!(d.active(), MoveSlot::Direction);

    d.set_type(s, MoveType::Rotate);
    assert_eq!(of(&d), [Slot(MoveSlot::Axis), Copy]);
    assert!(d.take_click(s, edge(s, 0, v(20.0, 0.0, 0.0), v(20.0, 0.0, 20.0))));
    assert_eq!(of(&d), [Slot(MoveSlot::Axis), Number(Winkel), Copy]);

    d.set_type(s, MoveType::PointToPoint);
    assert_eq!(of(&d), [Slot(MoveSlot::From), Slot(MoveSlot::To), Copy]);

    d.set_type(s, MoveType::PointToPosition);
    assert_eq!(of(&d), [Slot(MoveSlot::Point), Copy]);
    assert!(d.take_snap(s, origin()));
    let point = [Slot(MoveSlot::Point), Space];
    assert_eq!(of(&d), [&point[..], &xyz, &[ResetPosition, Copy]].concat());

    // Ohne Körper steht nur da, was zur Auswahl gehört.
    d.clear_bodies();
    assert_eq!(d.fields(), head);
}

#[test]
fn type_and_direction_are_remembered_but_not_the_copy() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_direction(MoveDirection::Design);
    d.set_copy(true);
    d.set_text(s, FieldKey::X, "4");
    let _ = d.sync(s);
    // Auch nach „Abbrechen“.
    MoveDialog::finish(s);
    let d = MoveDialog::new(s);
    assert_eq!(d.move_type(), MoveType::Translate);
    assert_eq!(d.direction(), MoveDirection::Design);
    assert!(!d.copy());
    assert!(!d.ready(s), "die Zahlen beginnen wieder bei 0");
}

#[test]
fn the_copy_box_locks_once_a_free_move_has_moved() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_copy(true);
    d.set_text(s, FieldKey::WinkelZ, "30");
    assert!(d.copy_locked());
    d.set_copy(false);
    assert!(d.copy(), "gesperrt: der Haken bleibt");
    d.set_type(s, MoveType::Translate);
    d.set_text(s, FieldKey::X, "4");
    assert!(!d.copy_locked());
}

// ---- OK ---------------------------------------------------------------------------------------

#[test]
fn ok_is_locked_without_motion() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let features = s.document.features().len();
    let mut d = MoveDialog::new(s);
    for kind in MoveType::ALL {
        d.set_type(s, kind);
        assert!(!d.ready(s), "{kind:?}");
        assert!(d.ok(s).is_err(), "{kind:?}");
        assert!(d.error().is_some(), "{kind:?}");
    }
    assert!(d.take_snap(s, corner(s, 0, DVec3::splat(20.0))));
    assert!(!d.ready(s), "die heutigen Koordinaten sind keine Bewegung");
    assert_eq!(s.document.features().len(), features);
    d.set_type(s, MoveType::Free);
    d.set_text(s, FieldKey::X, "1");
    assert!(d.ready(s));
    d.clear_bodies();
    assert!(!d.ready(s), "ohne Körper");
}

#[test]
fn copy_without_motion_adds_only_the_copy_step() {
    let mut w = two_boxes();
    let undo = undo_len(&mut w);
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_copy(true);
    assert!(d.ready(s));
    let copies = d.ok(s).unwrap();
    assert_eq!(kinds(s), ["Kopie"]);
    assert_eq!(s.selected_body_refs(), copies);
    assert_eq!(s.bodies.len(), 3);
    assert_eq!(undo_len(&mut w), undo + 1);
}

#[test]
fn copy_and_move_are_two_steps_and_one_undo() {
    let mut w = two_boxes();
    let undo = undo_len(&mut w);
    let s = st(&mut w);
    s.set_body_selection(vec![0, 1]);
    let originals = s.selected_body_refs();
    let b = extent(s, originals[1]).0;
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_copy(true);
    d.set_text(s, FieldKey::Y, "50");
    let done = d.ok(s).unwrap();
    assert_eq!(kinds(s), ["Kopie", "Verschieben"]);
    assert_eq!(done.len(), 2);
    assert_eq!(s.selected_body_refs(), done);
    assert!(near(extent(s, done[0]).0, v(0.0, 50.0, 0.0)));
    assert!(near(extent(s, done[1]).0, b + v(0.0, 50.0, 0.0)));
    assert!(near(extent(s, originals[0]).0, DVec3::ZERO));
    let features = s.document.features().iter();
    let names: Vec<_> = features.map(|f| f.name.clone()).collect();
    assert_eq!(names[2..], ["Körper kopieren/einfügen 1", "Verschieben 1"]);
    assert_eq!(undo_len(&mut w), undo + 1);
    w.active_tab_mut().undo().unwrap();
    let s = st(&mut w);
    assert!(kinds(s).is_empty());
    assert_eq!(s.bodies.len(), 2);
}

#[test]
fn a_failing_move_takes_the_copy_back_and_keeps_the_message() {
    let mut w = two_boxes();
    let undo = undo_len(&mut w);
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_copy(true);
    // Der Weg selbst ist gerade noch erlaubt, der Körper läge danach außerhalb.
    d.set_text(s, FieldKey::X, &planora_feature::MAX_COORD_MM.to_string());
    assert!(d.preview(s).is_ok());
    assert!(d.ok(s).is_err());
    assert!(d.error().is_some() && s.message.is_some());
    assert!(kinds(s).is_empty(), "auch der Kopierschritt ist weg");
    assert_eq!(s.bodies.len(), 2);
    assert_eq!(undo_len(&mut w), undo);
    // Die Namen zählen weiter bei 1.
    let s = st(&mut w);
    d.set_text(s, FieldKey::X, "5");
    d.ok(s).unwrap();
    assert_eq!(s.document.features().last().unwrap().name, "Verschieben 1");
}

#[test]
fn a_formula_stays_in_the_step_but_not_in_a_free_move() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_text(s, FieldKey::X, "2*3");
    d.set_text(s, FieldKey::Y, "1 cm");
    let id = d.ok(s).unwrap()[0].feature;
    let f = s.document.feature(id).unwrap();
    assert!(f.formulas().contains_key(&FieldKey::X));
    let FeatureKind::MoveBodies(m) = &f.kind else {
        panic!("{:?}", f.kind);
    };
    let (space, delta) = (Space::Component, v(6.0, 10.0, 0.0));
    assert_eq!(m.motion, Motion::Translate { space, delta });
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Free);
    d.set_text(s, FieldKey::X, "2*3");
    let id = d.ok(s).unwrap()[0].feature;
    assert!(s.document.feature(id).unwrap().formulas().is_empty());
}

// ---- Bewegungen -------------------------------------------------------------------------------

#[test]
fn a_free_move_turns_about_the_smallest_corner() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_text(s, FieldKey::X, "30");
    let moved = d.ok(s).unwrap();
    // Jetzt liegt die kleinste Ecke bei x = 30.
    let mut d = MoveDialog::new(s);
    assert_eq!(d.bodies(), moved);
    d.set_type(s, MoveType::Free);
    d.set_text(s, FieldKey::WinkelZ, "90");
    d.set_text(s, FieldKey::Z, "5");
    let done = d.ok(s).unwrap();
    let (lo, hi) = extent(s, done[0]);
    assert!(near(lo, v(10.0, 0.0, 5.0)) && near(hi, v(30.0, 20.0, 25.0)));
}

/// Bewegt in einem neuen Dokument den Quader A nach `set`; liefert seine Ecken danach.
fn moved_a(kind: MoveType, set: impl FnOnce(&mut MoveDialog, &AppState)) -> (DVec3, DVec3) {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, kind);
    set(&mut d, s);
    let done = d.ok(s).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
    assert_eq!(kinds(s), ["Verschieben"]);
    extent(s, done[0])
}

#[test]
fn every_reference_type_moves_the_body() {
    // Entlang einer Kante: 7 mm in X, das Vorzeichen folgt der Richtung der Kante.
    let (lo, _) = moved_a(MoveType::Translate, |d, s| {
        d.set_direction(MoveDirection::Pick);
        let b = extent(s, s.bodies[1].source).0;
        assert!(d.take_click(s, edge(s, 1, b, b + v(10.0, 0.0, 0.0))));
        d.set_text(s, FieldKey::Abstand, "7");
    });
    assert!(near(lo.abs(), v(7.0, 0.0, 0.0)), "{lo}");
    // Um eine senkrechte Kante von B: eine halbe Drehung spiegelt A an ihr.
    let mut b = DVec3::ZERO;
    let (lo, hi) = moved_a(MoveType::Rotate, |d, s| {
        b = extent(s, s.bodies[1].source).0;
        assert!(d.take_click(s, edge(s, 1, b, b + v(0.0, 0.0, 10.0))));
        d.set_text(s, FieldKey::Winkel, "180");
    });
    let mirrored = v(2.0 * b.x, 2.0 * b.y, 20.0);
    assert!(near(hi, mirrored) && near(lo, mirrored - DVec3::splat(20.0)));
    let (lo, _) = moved_a(MoveType::PointToPoint, |d, s| {
        assert_eq!(d.active(), MoveSlot::From);
        assert!(d.take_snap(s, corner(s, 0, DVec3::splat(20.0))));
        assert_eq!(d.active(), MoveSlot::To, "das nächste leere Feld");
        assert!(d.take_snap(s, origin()));
    });
    assert!(near(lo, DVec3::splat(-20.0)));
    let (_, hi) = moved_a(MoveType::PointToPosition, |d, s| {
        assert!(d.take_snap(s, corner(s, 0, DVec3::splat(20.0))));
        d.set_text(s, FieldKey::Z, "35");
    });
    assert!(near(hi, v(20.0, 20.0, 35.0)));
}

#[test]
fn a_flat_face_is_no_axis() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Rotate);
    let before = d.fields();
    assert!(!d.take_click(s, face(s, 0)));
    assert!(d.error().is_some());
    assert_eq!(d.fields(), before);
}

#[test]
fn position_fields_start_at_the_point() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    let zero = d.text(s, FieldKey::X);
    d.set_type(s, MoveType::PointToPosition);
    assert!(d.take_snap(s, corner(s, 0, v(20.0, 0.0, 20.0))));
    assert!(
        d.text(s, FieldKey::X).starts_with("20"),
        "{}",
        d.text(s, FieldKey::X)
    );
    assert_eq!(d.text(s, FieldKey::X), d.text(s, FieldKey::Z));
    assert_eq!(d.text(s, FieldKey::Y), zero);
    assert_eq!(d.preview(s), Ok(DMat4::IDENTITY));
}

/// Ein leeres Feld ist keine 0: OK ist gesperrt, nichts springt zum Ursprung.
#[test]
fn an_empty_coordinate_locks_ok() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let steps = s.document.features().len();
    for key in [FieldKey::X, FieldKey::Y, FieldKey::Z] {
        let mut d = MoveDialog::new(s);
        d.set_type(s, MoveType::PointToPosition);
        assert!(d.take_snap(s, corner(s, 0, v(20.0, 0.0, 20.0))));
        d.set_text(s, FieldKey::X, "30");
        assert!(d.ready(s));
        d.set_text(s, key, "");
        assert!(d.preview(s).is_err() && !d.ready(s), "{key:?}");
        assert!(d.ok(s).is_err());
        assert_eq!(s.document.features().len(), steps);
    }
}

#[test]
fn reset_position_restores_them() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::PointToPosition);
    assert!(d.take_snap(s, corner(s, 0, v(20.0, 0.0, 20.0))));
    let before = d.text(s, FieldKey::X);
    d.set_text(s, FieldKey::X, "99");
    d.set_text(s, FieldKey::Y, "kein Wert");
    assert!(d.preview(s).is_err());
    d.reset_position(s);
    assert_eq!(d.text(s, FieldKey::X), before);
    assert_eq!(d.preview(s), Ok(DMat4::IDENTITY));
}

// ---- Vorschau und Auswahl ---------------------------------------------------------------------

#[test]
fn the_preview_does_not_recompute() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    let _ = d.sync(s);
    assert!(s.move_preview.is_none(), "ohne Bewegung keine Vorschau");
    let (runs, edits, scene) = (recompute_runs(), s.document.edit_count(), s.scene_version);
    for x in 1..20 {
        d.set_text(s, FieldKey::X, &x.to_string());
        let m = d.sync(s).unwrap();
        let corner = m.transform_point3(DVec3::ZERO);
        assert!(near(corner, v(f64::from(x), 0.0, 0.0)), "{corner}");
        let moved = s.moved_bodies().expect("Vorschau");
        assert_eq!(moved.bodies, [0]);
        assert_eq!(moved.matrix, m.as_mat4());
    }
    assert_eq!(recompute_runs(), runs, "keine Neuberechnung");
    assert_eq!(s.document.edit_count(), edits);
    assert_eq!(s.scene_version, scene, "die Szene bleibt, wie sie ist");
    // Eine ungültige Zahl zeigt den Körper wieder an seinem Platz.
    d.set_text(s, FieldKey::X, "x y");
    assert!(d.sync(s).is_err() && s.moved_bodies().is_none());
}

/// „Kopie erstellen“ lässt das Original stehen: Die Vorschau zeigt es an beiden Stellen.
#[test]
fn a_copy_preview_keeps_the_original() {
    let keeps = |d: &mut MoveDialog, s: &mut AppState| {
        d.sync(s).unwrap();
        let shown = s.moved_bodies().expect("Vorschau").keep_original;
        assert_eq!(s.move_preview.as_ref().unwrap().keep_original, shown);
        shown
    };
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_text(s, FieldKey::X, "5");
    assert!(!keeps(&mut d, s));
    d.set_copy(true);
    assert!(keeps(&mut d, s), "mit Haken");
    d.set_copy(false);
    assert!(!keeps(&mut d, s), "ohne Haken");
    // Nach Strg+V bewegen sich die Kopien selbst; erst der Haken legt weitere an.
    let mut d = MoveDialog::after_paste(s, s.selected_body_refs());
    d.set_text(s, FieldKey::X, "5");
    assert!(!keeps(&mut d, s), "nach dem Einfügen");
    d.set_copy(true);
    assert!(keeps(&mut d, s), "nach dem Einfügen mit Haken");
}

#[test]
fn a_click_adds_and_removes_bodies() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let (a, b) = (s.bodies[0].source, s.bodies[1].source);
    s.select_single_body(None);
    let mut d = MoveDialog::new(s);
    assert!(d.bodies().is_empty());
    assert_eq!(d.active(), MoveSlot::Bodies);
    assert!(d.take_click(s, face(s, 1)) && d.take_click(s, face(s, 0)));
    assert_eq!(d.bodies(), [b, a]);
    let _ = d.sync(s);
    assert_eq!(
        s.selected_body_refs(),
        [b, a],
        "die Ansicht hebt sie hervor"
    );
    assert!(d.take_click(s, face(s, 1)));
    assert_eq!(d.bodies(), [a]);
    // Eine Ebene ist kein Körper: Das Feld bleibt, die Meldung sagt, was passt.
    assert!(!d.take_click(s, PlaneClick::Standard(StandardPlane::XY)));
    assert!(d.error().is_some());
    assert_eq!(d.bodies(), [a]);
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

#[test]
fn mesh_bodies_cannot_be_picked() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let PlaneClick::View(Pick::Face(on_box)) = face(s, 0) else {
        panic!("Fläche");
    };
    s.import_mesh("Netz", tetra(), 1.0).unwrap();
    let mesh = s.bodies.iter().position(|b| b.kind == BodyKind::Mesh);
    let mesh = mesh.unwrap();
    s.set_body_selection(vec![0, mesh]);
    let mut d = MoveDialog::new(s);
    assert_eq!(
        d.bodies(),
        [s.bodies[0].source],
        "vorgewählt nur der Quader"
    );
    let on_mesh = FaceRef {
        body: mesh,
        ..on_box
    };
    assert!(!d.take_click(s, PlaneClick::View(Pick::Face(on_mesh))));
    assert_eq!(d.error(), Some(mesh_locked_hint()));
    assert_eq!(d.bodies().len(), 1);
    s.select_single_body(Some(mesh));
    assert_eq!(availability(&w, Action::MoveCopy), Err(mesh_locked_hint()));
}

#[test]
fn a_vanished_body_leaves_the_selection() {
    let mut w = two_boxes();
    let s = st(&mut w);
    s.set_body_selection(vec![0, 1]);
    let (a, b) = (s.bodies[0].source, s.bodies[1].source);
    let mut d = MoveDialog::new(s);
    d.set_text(s, FieldKey::X, "5");
    let _ = d.sync(s);
    assert_eq!(s.moved_bodies().unwrap().bodies, [0, 1]);
    for (gone, left) in [(b, vec![a]), (a, vec![])] {
        let j = s.body_index(gone).unwrap();
        s.set_body_selection(vec![j]);
        s.remove_bodies().unwrap();
        let _ = d.sync(s);
        assert_eq!(d.bodies(), left);
        assert_eq!(s.moved_bodies().is_some(), !left.is_empty());
    }
    assert!(!d.ready(s));
}

// ---- Ganze Oberfläche -------------------------------------------------------------------------

/// Das Programm ohne Fenster bei 1920×1080.
struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

/// Text des Eintrags zu `action` im Rechtsklickmenü.
fn entry_label(action: Action) -> String {
    match action {
        Action::MoveCopy => tr!("menu-move-copy"),
        action => action.label(),
    }
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let app = PlanoraApp::for_tests(w);
        let mut rig = Rig {
            ctx,
            app,
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self) -> Vec<Seen> {
        self.frame(vec![]);
        self.frame(vec![]);
        self.frame(vec![])
    }

    /// Klickt auf `pos`; die Pause davor verhindert einen Doppelklick.
    fn click(&mut self, pos: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.time += 1.0;
        let ev = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        };
        self.frame(vec![
            Event::ModifiersChanged(modifiers),
            Event::PointerMoved(pos),
        ]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle();
    }

    /// Klickt auf den zuletzt gezeichneten Text `text` (Menüs liegen zuoberst).
    fn click_text(&mut self, text: &str) {
        let seen = self.settle();
        let at = seen.iter().rfind(|s| s.text == text);
        let at = at.unwrap_or_else(|| panic!("„{text}“: {}", common::join(&seen)));
        self.click(at.rect.center(), PointerButton::Primary, Modifiers::NONE);
    }

    /// Stelle in der Browserzeile des Körpers `name`, neben dem Auge.
    fn row(&mut self, name: &str) -> Pos2 {
        self.settle();
        let rows = browser::eye_rects(&self.ctx);
        let row = rows.iter().find(|(n, _)| n == name);
        let (_, eye) = row.unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"));
        eye.center() + vec2(80.0, 0.0)
    }

    fn click_row(&mut self, name: &str, modifiers: Modifiers) {
        let at = self.row(name);
        self.click(at, PointerButton::Primary, modifiers);
    }

    /// Wählt im Rechtsklickmenü der Zeile `name` „Verschieben/Kopieren“.
    fn move_from_menu(&mut self, name: &str) {
        let at = self.row(name);
        self.click(at, PointerButton::Secondary, Modifiers::NONE);
        self.click_text(&tr!("menu-move-copy"));
    }

    /// Der graue Eintrag `action` im Rechtsklickmenü der Zeile `name` zeigt beim Zeigen den Grund
    /// `text`; danach ist das Menü wieder zu.
    fn assert_menu_hint(&mut self, name: &str, action: Action, text: &str) {
        let at = self.row(name);
        self.click(at, PointerButton::Secondary, Modifiers::NONE);
        let seen = self.settle();
        let entry = seen.iter().rfind(|s| s.text == entry_label(action));
        let entry = entry.expect("Eintrag").rect.center();
        self.frame(vec![Event::PointerMoved(entry)]);
        self.frame(vec![Event::PointerMoved(entry + vec2(1.0, 0.0))]);
        self.time += 2.0;
        self.settle();
        let seen = self.settle();
        assert!(
            seen.iter().any(|s| s.text == text),
            "{}",
            common::join(&seen)
        );
        self.press(Key::Escape);
    }

    /// Die Körper im offenen Fenster.
    fn chosen(&mut self) -> Vec<BodyRef> {
        let dialog = self.st().move_dialog.as_ref();
        dialog.expect("Fenster").bodies().to_vec()
    }

    fn press(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
        self.settle();
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.settle();
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    /// Setzt „Abstand X“ des offenen Fensters auf 5 mm und zeigt die Vorschau.
    fn move_x(&mut self) {
        let s = self.st();
        let mut d = s.move_dialog.take().expect("Fenster");
        d.set_text(s, FieldKey::X, "5");
        s.move_dialog = Some(d);
        self.settle();
        assert!(self.st().moved_bodies().is_some(), "Vorschau");
    }

    fn assert_released(&mut self, way: &str) {
        let s = self.st();
        assert!(s.move_dialog.is_none(), "{way}: Fenster");
        assert!(s.move_preview.is_none(), "{way}: Vorschau");
        assert!(s.plane_pick.is_none(), "{way}: Wahlmodus");
        assert!(s.snap_pick.is_none(), "{way}: Fangpunkte");
    }
}

#[test]
fn every_way_opens_the_window() {
    // Markierungsmenü, Befehlsbox, Taste und Menü.
    assert_eq!(slot_action(Slot::MoveCopy, false), Some(Action::MoveCopy));
    let mut rig = Rig::new(two_boxes());
    let hits = command_box::search(&Action::MoveCopy.label(), Area::Model, rig.app.ws_mut());
    let hit = hits
        .into_iter()
        .find(|h| h.action == HitAction::App(Action::MoveCopy))
        .expect("in der Befehlsbox");
    assert_eq!(hit.enabled, Ok(()));
    let _ = command_box::run_hit(rig.app.ws_mut(), &hit.action);
    rig.settle();
    assert!(rig.st().move_dialog.is_some(), "Befehlsbox");
    rig.press(Key::Escape);
    rig.assert_released("Esc");
    rig.press(Key::M);
    assert!(rig.st().move_dialog.is_some(), "Taste M");
    assert_eq!(rig.st().running_window_key(), Some("move_bodies"));
    rig.press(Key::Escape);
    rig.run(Action::MoveCopy);
    assert!(rig.st().move_dialog.is_some(), "Menü");
}

/// Ein Klick auf eine Körperzeile des Browsers gilt dem Feld „Auswahl“, wie in der Ansicht.
#[test]
fn browser_rows_fill_the_selection() {
    let mut w = two_boxes();
    st(&mut w).import_mesh("Netz", tetra(), 1.0).unwrap();
    st(&mut w).set_body_selection(vec![0]);
    let mut rig = Rig::new(w);
    let [a, b] = [0, 1].map(|j| rig.st().bodies[j].source);
    let mesh = rig.st().bodies[2].name.clone();
    rig.run(Action::MoveCopy);
    assert_eq!(rig.chosen(), [a]);
    for (row, ctrl, want) in [
        ("B", false, vec![a, b]),
        ("A", false, vec![b]),
        ("A", true, vec![b, a]),
        ("B", true, vec![a]),
    ] {
        let modifiers = if ctrl {
            Modifiers::CTRL
        } else {
            Modifiers::NONE
        };
        rig.click_row(row, modifiers);
        assert_eq!(rig.chosen(), want, "{row}, Strg {ctrl}");
        assert_eq!(rig.st().selected_body_refs(), want, "{row}, Strg {ctrl}");
    }
    for modifiers in [Modifiers::NONE, Modifiers::CTRL] {
        rig.click_row(&mesh, modifiers);
        assert_eq!(rig.chosen(), [a]);
        let dialog = rig.st().move_dialog.as_ref().unwrap();
        assert_eq!(dialog.error(), Some(mesh_locked_hint()));
        // Ein gültiger Klick nimmt die Meldung weg; zweimal B lässt nur A.
        rig.click_row("B", Modifiers::NONE);
        rig.click_row("B", Modifiers::NONE);
        assert_eq!(rig.st().move_dialog.as_ref().unwrap().error(), None);
    }
}

/// Wartet ein anderes Feld, ändert der Klick auf eine Körperzeile keine Auswahl; das Fenster sagt,
/// was das Feld braucht (wie „Ausrichten“ und „Maßstab“).
#[test]
fn browser_rows_give_the_reason_in_other_fields() {
    let mut rig = Rig::new(two_boxes());
    rig.run(Action::MoveCopy);
    let s = rig.st();
    let a = s.bodies[0].source;
    let mut d = s.move_dialog.take().unwrap();
    d.set_type(s, MoveType::Rotate);
    s.move_dialog = Some(d);
    for modifiers in [Modifiers::NONE, Modifiers::CTRL] {
        rig.click_row("B", modifiers);
        assert_eq!(rig.chosen(), [a]);
        assert_eq!(rig.st().selected_body_refs(), [a]);
        let d = rig.st().move_dialog.as_ref().unwrap();
        assert_eq!(d.active(), MoveSlot::Axis);
        assert!(d.error().is_some());
    }
}

#[test]
fn the_browser_menu_opens_the_window() {
    let mut w = two_boxes();
    st(&mut w).import_mesh("Netz", tetra(), 1.0).unwrap();
    st(&mut w).set_body_selection(vec![0]);
    let mut rig = Rig::new(w);
    let [a, b] = [0, 1].map(|j| rig.st().bodies[j].source);
    let mesh = rig.st().bodies[2].name.clone();
    // Ein nicht gewählter Körper geht allein.
    rig.move_from_menu("B");
    assert_eq!(rig.chosen(), [b]);
    // Auch bei offenem Fenster: Es beginnt mit diesem Körper neu.
    rig.move_from_menu("A");
    assert_eq!(rig.chosen(), [a]);
    rig.press(Key::Escape);
    rig.assert_released("Esc");
    // Gehört der Körper zur Auswahl, gilt der Eintrag ihr.
    rig.st().set_body_selection(vec![0, 1]);
    rig.move_from_menu("B");
    assert_eq!(rig.chosen(), [a, b]);
    rig.press(Key::Escape);
    // Ein Netz-Körper lässt sich nicht verschieben: Der Eintrag ist grau.
    rig.st().select_single_body(None);
    rig.assert_menu_hint(&mesh, Action::MoveCopy, &mesh_locked_hint());
    rig.move_from_menu(&mesh);
    assert!(rig.st().move_dialog.is_none(), "Netz");
}

/// Bei offener Zeichnung sind „Verschieben/Kopieren“ und „Entfernen“ im Baum mit demselben Grund
/// gesperrt wie die Befehle.
#[test]
fn the_browser_menu_is_locked_in_a_drawing() {
    let mut rig = Rig::new(two_boxes());
    let s = rig.st();
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let drawing = s.document.add_drawing("Blatt 1", sheet, Projection::First);
    let d = drawing.unwrap();
    s.drawing_ui.area = WorkArea::Drawing(d);
    rig.settle();
    let reason = tr!("catalog-not-in-drawing");
    for action in [Action::MoveCopy, Action::RemoveBody] {
        assert_eq!(availability(rig.app.ws_mut(), action), Err(reason.clone()));
        rig.assert_menu_hint("B", action, &reason);
        let at = rig.row("B");
        rig.click(at, PointerButton::Secondary, Modifiers::NONE);
        rig.click_text(&entry_label(action));
        assert!(rig.st().move_dialog.is_none());
        assert_eq!(rig.st().bodies.len(), 2, "{action:?}");
        rig.press(Key::Escape);
    }
}

/// Der Haken im Fenster ändert die Vorschau sofort.
#[test]
fn the_copy_box_updates_the_preview() {
    let mut rig = Rig::new(two_boxes());
    rig.run(Action::MoveCopy);
    // In der freien Verschiebung sperrt die Bewegung den Haken.
    let s = rig.st();
    let mut d = s.move_dialog.take().unwrap();
    d.set_type(s, MoveType::Translate);
    s.move_dialog = Some(d);
    rig.move_x();
    for want in [true, false] {
        rig.click_text(&tr!("sketch-move-copy"));
        let shown = rig.st().moved_bodies().expect("Vorschau");
        assert_eq!(shown.keep_original, want);
    }
}

#[test]
fn without_a_body_the_command_says_why() {
    let mut w = Workspace::new(None, Config::default());
    assert_eq!(availability(&w, Action::MoveCopy), Err(tr!("move-no-body")));
    commands::run_action(&mut w, Action::MoveCopy);
    let s = st(&mut w);
    assert!(s.move_dialog.is_none());
    s.create_box(DVec3::splat(5.0)).unwrap();
    s.select_single_body(None);
    // Gewählt sein muss noch nichts.
    assert_eq!(availability(&w, Action::MoveCopy), Ok(()));
}

#[test]
fn escape_leaves_nothing_otherwise() {
    let mut rig = Rig::new(two_boxes());
    let before = (rig.steps(), rig.st().document.features().len());
    for way in ["Esc", "anderer Befehl", "Fenster schließen"] {
        rig.run(Action::MoveCopy);
        assert!(rig.tab().dialog_open());
        rig.move_x();
        match way {
            "Esc" => rig.press(Key::Escape),
            "anderer Befehl" => {
                rig.run(Action::Ucs);
                assert!(rig.tab().ucs_dialog.is_some());
                rig.press(Key::Escape);
            }
            _ => {
                rig.tab().close_dialogs();
                rig.assert_released(way);
                rig.settle();
            }
        }
        rig.assert_released(way);
        let now = (rig.steps(), rig.st().document.features().len());
        assert_eq!(now, before, "{way}");
    }
}

#[test]
fn enter_takes_the_move_over() {
    let mut rig = Rig::new(two_boxes());
    let steps = rig.steps();
    rig.run(Action::MoveCopy);
    rig.move_x();
    rig.press(Key::Enter);
    rig.assert_released("Enter");
    assert_eq!(kinds(rig.st()), ["Verschieben"]);
    assert_eq!(rig.steps(), steps + 1);
}

#[test]
fn escape_after_paste_keeps_the_copy() {
    let mut rig = Rig::new(two_boxes());
    let steps = rig.steps();
    rig.run(Action::BodyCopy);
    rig.run(Action::BodyPaste);
    let copies = rig.st().selected_body_refs();
    let dialog = rig.st().move_dialog.as_ref().expect("Fenster nach Strg+V");
    assert_eq!(dialog.bodies(), copies);
    assert_eq!(rig.steps(), steps + 1, "die Kopie ist ein eigener Schritt");
    rig.move_x();
    rig.press(Key::Escape);
    rig.assert_released("Esc");
    assert_eq!(kinds(rig.st()), ["Kopie"]);
    assert_eq!(rig.steps(), steps + 1);
    // OK ohne Bewegung: ebenso nur der Kopierschritt.
    rig.run(Action::BodyPaste);
    rig.press(Key::Enter);
    rig.assert_released("OK ohne Bewegung");
    assert_eq!(kinds(rig.st()), ["Kopie", "Kopie"]);
    assert_eq!(rig.steps(), steps + 2);
    // OK mit Bewegung ist der nächste Schritt.
    rig.run(Action::BodyPaste);
    rig.move_x();
    rig.press(Key::Enter);
    let all = ["Kopie", "Kopie", "Kopie", "Verschieben"];
    assert_eq!(kinds(rig.st()), all);
    assert_eq!(rig.steps(), steps + 4);
}

#[test]
fn undo_and_other_tabs_leave_no_preview() {
    let mut rig = Rig::new(two_boxes());
    let first = rig.app.ws_mut().active;
    rig.run(Action::MoveCopy);
    rig.move_x();
    // Ein anderer Tab zeigt weder Fenster noch Vorschau; zurück gilt beides weiter.
    let other = rig.app.ws_mut().new_tab();
    rig.app.ws_mut().activate(other);
    rig.settle();
    rig.assert_released("anderer Tab");
    rig.app.ws_mut().activate(first);
    rig.settle();
    assert!(rig.st().move_dialog.is_some() && rig.st().moved_bodies().is_some());
    // Ein Sprung im Verlauf (die Tasten sperrt das offene Fenster) schließt es.
    rig.tab().undo().unwrap();
    rig.assert_released("Rückgängig");
    rig.settle();
    rig.assert_released("danach");
}

/// Entfällt der letzte Körper, verschwindet das Feld „Achse“; der nächste Klick wählt wieder einen
/// Körper.
#[test]
fn without_a_body_the_selection_field_is_active_again() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Rotate);
    assert_eq!(d.active(), MoveSlot::Axis);
    s.remove_bodies().unwrap();
    let _ = d.sync(s);
    assert_eq!((d.bodies().len(), d.active()), (0, MoveSlot::Bodies));
    assert!(d.take_click(s, face(s, 0)), "{:?}", d.error());
    assert_eq!(d.bodies().len(), 1);
}

/// Eine Meldung zu einem Klick gilt bis zum nächsten Klick, auch ins Leere, und bis das Feld
/// wechselt.
#[test]
fn a_message_goes_with_the_next_click() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Rotate);
    let _ = d.sync(s);
    let wrong = PlaneClick::View(Pick::Body(1));
    assert!(!d.take_click(s, wrong));
    assert!(d.error().is_some());
    s.plane_pick.as_mut().unwrap().missed = true;
    let _ = d.sync(s);
    assert_eq!(d.error(), None, "Klick ins Leere");
    assert!(!d.take_click(s, wrong));
    d.set_active(MoveSlot::Bodies);
    assert_eq!(d.error(), None, "anderes Feld");
}

/// Steht alles auf 0, nennt der gesperrte OK-Knopf den Grund.
#[test]
fn a_locked_ok_without_a_motion_says_why() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    let _ = d.sync(s);
    assert!(!d.ready(s));
    assert_eq!(d.idle_reason(s), Some(tr!("move-no-motion")));
    d.set_text(s, FieldKey::X, "5");
    assert_eq!(d.idle_reason(s), None);
}

/// Die Einheit wechselt bei offenem Fenster: Abstände und Winkel bleiben, die Texte folgen.
#[test]
fn changing_the_unit_keeps_the_motion() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Translate);
    d.set_direction(MoveDirection::Design);
    d.set_text(s, FieldKey::X, "5");
    d.set_text(s, FieldKey::Y, "2 mm + 1 mm");
    let _ = d.sync(s);
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let m = d.sync(s).unwrap();
        let moved = m.transform_point3(DVec3::ZERO);
        assert!(moved.distance(v(5.0, 3.0, 0.0)) < 1e-6, "{moved}");
    });
    // Die freie Verschiebung führt Abstände und Winkel zugleich.
    let mut d = MoveDialog::new(s);
    d.set_type(s, MoveType::Free);
    d.set_text(s, FieldKey::X, "5");
    d.set_text(s, FieldKey::WinkelZ, "30");
    let before = d.sync(s).unwrap();
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let after = d.sync(s).unwrap();
        assert!(after.abs_diff_eq(before, 1e-6), "{after} statt {before}");
        assert_eq!(d.text(s, FieldKey::WinkelZ), "30");
    });
}
