//! Skizzen 12, Task 6: Slice an der Skizzenebene. Nur bei geöffneter Skizze mit Haken, die Seite
//! der positiven Skizzennormalen fällt weg (gemessen 2026-12-30); Anklicken trifft erst hinter der Ebene; ein Umschalten ist ein Schritt.

use std::time::Instant;

use glam::{Vec2, Vec3};
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::section_analysis::slice_draw;
use planora_app::section_cache::update_view;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::workspace::Workspace;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{FeatureId, SketchPlane};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_render::{Pick, SLICE_FILL, SectionFill, slice_cuts};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

/// Quader 10 × 20 × 5 im Ursprung (z 0..5) und eine Skizze auf der Ebene z = 2,5 mitten durch.
fn box_with_mid_sketch(s: &mut AppState) -> FeatureId {
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 2.5,
            to: None,
        })
        .unwrap();
    s.add_sketch(SketchPlane::OnPlane(plane)).unwrap()
}

fn set_slice(s: &mut AppState, id: FeatureId, on: bool) {
    let mut d = s.document.sketch_display(id);
    d.slice = on;
    s.document.set_sketch_display(id, d);
}

/// Blick fast senkrecht von oben auf die Mitte des Quaders.
fn look_from_above(s: &mut AppState) {
    s.camera_mut().target = Vec3::new(5.0, 10.0, 2.5);
    s.camera_mut().distance = 100.0;
    s.camera_mut().set_yaw(0.3);
    s.camera_mut().set_pitch(1.3);
}

#[test]
fn slice_only_while_sketch_open() {
    let mut s = AppState::new();
    let id = box_with_mid_sketch(&mut s);
    set_slice(&mut s, id, true);
    assert!(s.active_slice().is_none(), "ohne offene Skizze kein Slice");
    s.open_sketch(id).unwrap();
    look_from_above(&mut s);
    let plane = s.active_slice().expect("offene Skizze mit Haken").plane;
    // Ebene z = 2,5: oben wird geschnitten, unten nicht.
    assert!(slice_cuts(plane, DVec3::new(5.0, 10.0, 4.0)));
    assert!(!slice_cuts(plane, DVec3::new(5.0, 10.0, 1.0)));
    assert!(
        !slice_cuts(plane, DVec3::new(5.0, 10.0, 2.5)),
        "Ebene selbst bleibt"
    );
    // Kamera unter der Ebene: Die Seite bleibt, auch wenn Slice erst jetzt eingeschaltet wird.
    s.camera_mut().set_pitch(-1.3);
    assert_eq!(s.active_slice().unwrap().plane, plane);
    set_slice(&mut s, id, false);
    set_slice(&mut s, id, true);
    assert_eq!(s.active_slice().unwrap().plane, plane);
    s.close_sketch();
    assert!(s.active_slice().is_none(), "nach dem Beenden kein Slice");
    assert!(
        s.document.sketch_display(id).slice,
        "Haken bleibt an der Skizze"
    );
    s.open_sketch(id).unwrap();
    assert!(
        s.active_slice().is_some(),
        "wirkt beim nächsten Öffnen wieder"
    );
    set_slice(&mut s, id, false);
    assert!(s.active_slice().is_none(), "Haken aus");
}

/// Die Schnittflächen: hellgelb mit Schraffur, dazu ein dunkler Umriss aus dem Kernel.
#[test]
fn slice_draws_filled_cuts_with_outline() {
    let mut s = AppState::new();
    let id = box_with_mid_sketch(&mut s);
    assert!(slice_draw(&s).is_none());
    s.open_sketch(id).unwrap();
    set_slice(&mut s, id, true);
    let draw = slice_draw(&s).expect("Slice an");
    assert_eq!(draw.plane, s.active_slice().unwrap().plane);
    assert_eq!(draw.fill, SectionFill::Custom(SLICE_FILL));
    assert!(draw.hatch);
    update_view(&mut s, Instant::now());
    s.slice_cache.settle();
    let paths = s.slice_cache.contour_paths();
    assert!(!paths.is_empty(), "Umriss der Schnittfläche");
    assert!(paths.iter().flatten().all(|p| (p.z - 2.5).abs() < 1e-9));
    let length: f64 = paths
        .iter()
        .flat_map(|p| p.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    assert!((length - 60.0).abs() < 1e-6, "Umfang 10 × 20: {length}");
    assert!(
        s.section_cache.contour_paths().is_empty(),
        "kein Querschnitt"
    );
    // Haken aus: Umriss weg.
    set_slice(&mut s, id, false);
    update_view(&mut s, Instant::now());
    assert!(s.slice_cache.contour_paths().is_empty());
}

#[test]
fn pick_skips_sliced_faces() {
    let mut s = AppState::new();
    let id = box_with_mid_sketch(&mut s);
    s.open_sketch(id).unwrap();
    look_from_above(&mut s);
    let cursor = VIEW / 2.0;
    let (_, top, at) = s.face_point_under(cursor, VIEW).expect("trifft den Quader");
    assert!((at.z - 5.0).abs() < 1e-3, "ohne Slice die Deckfläche: {at}");
    let Some(Pick::Face(f)) = s.pick_with(cursor, VIEW, PickFilter::GEOMETRY) else {
        panic!("Fläche erwartet");
    };
    assert_eq!(f.face, top);

    set_slice(&mut s, id, true);
    let (_, bottom, at) = s
        .face_point_under(cursor, VIEW)
        .expect("trifft hinter der Ebene");
    assert!((at.z - 0.0).abs() < 1e-3, "mit Slice die Bodenfläche: {at}");
    assert_ne!(bottom, top);
    let Some(Pick::Face(f)) = s.pick_with(cursor, VIEW, PickFilter::GEOMETRY) else {
        panic!("Fläche erwartet");
    };
    assert_eq!(f.face, bottom, "Klick trifft die Fläche hinter der Ebene");
    assert_eq!(
        s.pick_face_under(cursor, VIEW).map(|f| f.face),
        Some(bottom)
    );
}

#[test]
fn slice_toggle_is_one_undo_step() {
    let mut w = Workspace::new(None, Config::default());
    let id = box_with_mid_sketch(&mut w.active_tab_mut().state);
    w.active_tab_mut().state.open_sketch(id).unwrap();
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    commands::run_action(&mut w, Action::SketchSlice);
    w.observe_history(false);
    let tab = w.active_tab();
    assert!(
        tab.state.document.sketch_display(id).slice,
        "Befehl schaltet ein"
    );
    assert_eq!(tab.history().undo_len(), steps + 1, "genau ein Schritt");
    assert!(tab.state.active_slice().is_some());
    // Wieder aus: zurück zur Vorgabe, wieder genau ein Schritt; dann wieder an.
    commands::run_action(&mut w, Action::SketchSlice);
    w.observe_history(false);
    assert!(!w.active_tab().state.document.sketch_display(id).slice);
    assert_eq!(w.active_tab().history().undo_len(), steps + 2);
    commands::run_action(&mut w, Action::SketchSlice);
    w.observe_history(false);
    // Nach dem Beenden (die Skizze ist unverändert) nimmt ein Rückgängig genau das letzte
    // Umschalten zurück.
    w.active_tab_mut().state.close_sketch();
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 3);
    w.active_tab_mut().undo().unwrap();
    assert!(!w.active_tab().state.document.sketch_display(id).slice);
    // Ohne offene Skizze tut der Befehl nichts.
    let before = w.active_tab().state.document.sketch_display(id);
    let len = w.active_tab().history().undo_len();
    commands::run_action(&mut w, Action::SketchSlice);
    w.observe_history(false);
    assert_eq!(w.active_tab().state.document.sketch_display(id), before);
    assert_eq!(w.active_tab().history().undo_len(), len);
}

/// Die Kante des ersten Körpers, deren Punkte alle `on` erfüllen.
fn edge_where(
    s: &AppState,
    on: impl Fn(DVec3) -> bool,
) -> planora_kernel::Id<planora_kernel::Edge> {
    s.bodies[0]
        .mesh
        .edge_lines
        .iter()
        .find(|l| l.points.iter().all(|p| on(*p)))
        .expect("Kante")
        .edge
}

/// Bildpunkt eines Weltpunkts.
fn screen(s: &AppState, p: DVec3) -> Vec2 {
    s.camera().project(p.as_vec3(), VIEW).expect("im Bild")
}

/// Quader von (fast) senkrecht oben auf `target` mit Slice: obere und untere Kanten liegen im
/// Bild fast übereinander; die weggeschnittene obere darf die sichtbare untere nicht verdrängen.
fn steep_sliced(target: Vec3) -> AppState {
    let mut s = AppState::new();
    let id = box_with_mid_sketch(&mut s);
    s.open_sketch(id).unwrap();
    look_from_above(&mut s);
    s.camera_mut().set_pitch(1.55);
    s.camera_mut().target = target;
    set_slice(&mut s, id, true);
    s
}

#[test]
fn pick_finds_visible_edges_behind_sliced_ones() {
    let s = steep_sliced(Vec3::new(5.0, 0.0, 2.5));
    let bottom = edge_where(&s, |p| p.y.abs() < 1e-6 && p.z.abs() < 1e-6);
    let (b, t) = (
        screen(&s, DVec3::new(5.0, 0.0, 0.0)),
        screen(&s, DVec3::new(5.0, 0.0, 5.0)),
    );
    assert!((t - b).length() < 6.0, "fast deckungsgleich: {b} {t}");
    // Etwas näher an der weggeschnittenen oberen Kante, aber in Reichweite der unteren.
    let cursor = b + (t - b) * 0.7;
    match s.pick_with(cursor, VIEW, PickFilter::GEOMETRY) {
        Some(Pick::Edge(e)) => assert_eq!(e.edge, bottom, "die sichtbare Bodenkante"),
        other => panic!("Bodenkante erwartet, nicht {other:?}"),
    }
}

#[test]
fn pick_finds_visible_vertices_behind_sliced_ones() {
    let s = steep_sliced(Vec3::new(0.0, 0.0, 2.5));
    let (b, t) = (
        screen(&s, DVec3::new(0.0, 0.0, 0.0)),
        screen(&s, DVec3::new(0.0, 0.0, 5.0)),
    );
    let cursor = b + (t - b) * 0.7;
    let Some(Pick::Vertex { body, edge, end }) = s.pick_with(cursor, VIEW, PickFilter::POINTS)
    else {
        panic!("Ecke erwartet");
    };
    let line = s.bodies[body]
        .mesh
        .edge_lines
        .iter()
        .find(|l| l.edge == edge)
        .unwrap();
    let p = if end {
        *line.points.last().unwrap()
    } else {
        line.points[0]
    };
    assert!(p.length() < 1e-6, "die untere Ecke im Ursprung: {p}");
}

#[test]
fn pick_ignores_the_sliced_part_of_an_edge() {
    let mut s = AppState::new();
    let id = box_with_mid_sketch(&mut s);
    s.open_sketch(id).unwrap();
    look_from_above(&mut s);
    s.camera_mut().set_pitch(0.5);
    set_slice(&mut s, id, true);
    // Senkrechte Kante vorn bei (10, 20): unten sichtbar, oben weggeschnitten.
    let upright = edge_where(&s, |p| {
        (p.x - 10.0).abs() < 1e-6 && (p.y - 20.0).abs() < 1e-6
    });
    let at = |z: f64| {
        s.pick_with(
            screen(&s, DVec3::new(10.0, 20.0, z)),
            VIEW,
            PickFilter::GEOMETRY,
        )
    };
    assert!(
        matches!(at(1.0), Some(Pick::Edge(e)) if e.edge == upright),
        "sichtbarer Teil: {:?}",
        at(1.0)
    );
    assert!(
        !matches!(at(4.5), Some(Pick::Edge(e)) if e.edge == upright),
        "weggeschnittener Teil trifft die Kante nicht: {:?}",
        at(4.5)
    );
}
