//! TP 11, Task 10: Kosmetische Gewinde in der Ansicht. Die Schraubenlinie liegt 0,02 mm innerhalb
//! der Bohrungswand; Körper aus oder Schalter aus zeichnen nichts, der Schalter steht in der
//! Programmeinstellung (`hidden_objects`), und ein Bild ohne Änderung rechnet nichts neu.
//! 1920×1080.

mod common;

use planora_app::commands;
use planora_app::hole_dialog::{HoleForm, HoleTapKind};
use planora_app::move_dialog::MovePreview;
use planora_app::object_visibility::ObjectKind;
use planora_app::state::AppState;
use planora_app::theme;
use planora_app::thread_strokes::{
    self, MAX_LINE_STEPS, MAX_TOTAL_STEPS, MIN_POINTS_PER_TURN, POINTS_PER_TURN, WALL_INSET,
    thread_polyline, thread_polylines,
};
use planora_app::viewport::stroke_view;
use planora_app::workspace::Workspace;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::{
    BodyRef, CombineSpec, CosmeticThread, Document, FacePick, FaceRef, FeatureId, FeatureKind,
    FeatureStatus, HoleExtent, HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap,
    Participants, SketchFeature, SketchPlane, SplitBodySpec, SplitTool, ThreadFeature, ThreadSpec,
    cosmetic_threads,
};
use planora_kernel::{BoolOp, Surface};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::StrokeVertex;
use planora_sketch::model::{PointId, Sketch};
use std::f64::consts::TAU;

const SCREEN: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));

fn thread(right_handed: bool, half_angle: f64) -> CosmeticThread {
    CosmeticThread {
        feature: FeatureId(1),
        body: BodyRef {
            feature: FeatureId(1),
            index: 0,
        },
        origin: DVec3::new(5.0, 6.0, 40.0),
        dir: -DVec3::Z,
        start: 2.0,
        end: 12.0,
        radius: 4.2,
        pitch: 1.5,
        half_angle,
        right_handed,
        internal: true,
        placed: DMat4::IDENTITY,
    }
}

fn depth(t: &CosmeticThread, p: DVec3) -> f64 {
    (p - t.origin).dot(t.dir)
}

fn radius_of(t: &CosmeticThread, p: DVec3) -> f64 {
    let d = p - t.origin;
    (d - t.dir * d.dot(t.dir)).length()
}

/// Drehwinkel von `a` nach `b` um die Achse `dir`.
fn turn(t: &CosmeticThread, a: DVec3, b: DVec3) -> f64 {
    let (a, b) = (a - t.origin, b - t.origin);
    let (a, b) = (a - t.dir * a.dot(t.dir), b - t.dir * b.dot(t.dir));
    t.dir.dot(a.cross(b)).atan2(a.dot(b))
}

#[test]
fn polyline_runs_from_start_to_end_with_24_points_per_turn() {
    let t = thread(true, 0.0);
    let line = thread_polyline(&t);
    // 10 mm / 1,5 mm = 6,67 Gänge · 24 = 160 Schritte.
    assert_eq!(line.len(), 161);
    assert!((depth(&t, line[0]) - t.start).abs() < 1e-9);
    assert!((depth(&t, line[160]) - t.end).abs() < 1e-9);
    for p in &line {
        assert!((radius_of(&t, *p) - (t.radius - WALL_INSET)).abs() < 1e-9);
    }
    // Gleicher Winkelabstand: 15° je Schritt.
    let step = std::f64::consts::TAU / POINTS_PER_TURN as f64;
    for w in line.windows(2) {
        assert!((turn(&t, w[0], w[1]).abs() - step).abs() < 1e-9);
    }
    // Die Drehung hängt von der Tiefe ab, nicht von `start`: eine Länge mehr ändert die Punkte
    // davor nicht.
    let longer = thread_polyline(&CosmeticThread { end: 14.0, ..t });
    assert!((longer[3] - line[3]).length() < 1e-9);
}

#[test]
fn outer_lines_lie_outside_the_wall() {
    for (internal, radius, want) in [
        (false, 4.925, 4.925 + WALL_INSET),
        (true, 4.263, 4.263 - WALL_INSET),
    ] {
        let t = CosmeticThread {
            internal,
            radius,
            ..thread(true, 0.0)
        };
        let line = thread_polyline(&t);
        assert!(!line.is_empty());
        for p in line {
            assert!((radius_of(&t, p) - want).abs() < 1e-9);
        }
    }
}

#[test]
fn a_left_hand_thread_turns_the_other_way() {
    let right = thread(true, 0.0);
    let left = thread(false, 0.0);
    let (r, l) = (thread_polyline(&right), thread_polyline(&left));
    assert_eq!(r.len(), l.len());
    let (tr, tl) = (turn(&right, r[0], r[1]), turn(&left, l[0], l[1]));
    assert!(tr > 0.0 && tl < 0.0, "{tr} {tl}");
    // Rechtsgewinde: Rechte-Hand-Regel um `dir`.
    assert!((tr + tl).abs() < 1e-9);
}

#[test]
fn a_tapered_thread_follows_the_shrinking_wall() {
    let t = thread(true, 1.7899);
    let line = thread_polyline(&t);
    let slope = t.half_angle.to_radians().tan();
    for p in &line {
        let want = t.radius - (depth(&t, *p) - t.start) * slope - WALL_INSET;
        assert!((radius_of(&t, *p) - want).abs() < 1e-9);
    }
    assert!(radius_of(&t, line[160]) < radius_of(&t, line[0]));
}

/// Eine winzige Steigung (auch aus einer fremden Datei) belegt keinen beliebigen Speicher. Die
/// gekürzte Linie läuft weiter von Anfang bis Ende auf der Wand, mit weniger, aber runden Gängen.
#[test]
fn a_tiny_pitch_or_a_very_long_thread_stays_within_the_limit() {
    for (pitch, end) in [(1e-3, 12.0), (0.25, 5_000.0), (1.5, 6_500.0)] {
        let mut t = thread(true, 0.0);
        (t.pitch, t.end) = (pitch, end);
        let line = thread_polyline(&t);
        assert_eq!(line.len(), MAX_LINE_STEPS + 1, "Steigung {pitch}");
        assert!((depth(&t, line[0]) - t.start).abs() < 1e-9);
        assert!((depth(&t, line[MAX_LINE_STEPS]) - t.end).abs() < 1e-9);
        let most = TAU / MIN_POINTS_PER_TURN as f64 + 1e-6;
        for w in line.windows(2) {
            assert!((radius_of(&t, w[0]) - (t.radius - WALL_INSET)).abs() < 1e-6);
            let a = turn(&t, w[0], w[1]);
            assert!(a > 0.0 && a <= most, "Steigung {pitch}: {a}");
        }
    }
    // Außerhalb jedes Zahlenbereichs: ebenfalls begrenzt.
    let mut t = thread(true, 0.0);
    t.pitch = 1e-300;
    assert_eq!(thread_polyline(&t).len(), MAX_LINE_STEPS + 1);
}

/// T-A10: Eine lange Gewindestange (M3, 1 m, 2000 Gänge) zeigt alle Gänge fein, solange das Dokument
/// Schritte übrig hat.
#[test]
fn a_long_rod_keeps_its_fine_line() {
    let mut t = thread(true, 0.0);
    (t.pitch, t.start, t.end) = (0.5, 0.0, 1000.0);
    assert_eq!(thread_polyline(&t).len(), 2000 * POINTS_PER_TURN + 1);
    let [line] = &thread_polylines(&[t])[..] else {
        panic!("eine Linie erwartet");
    };
    assert_eq!(line.len(), 2000 * POINTS_PER_TURN + 1);
}

#[test]
fn many_threads_share_the_limit() {
    // Unter der Grenze ist jede Linie so genau wie allein.
    let few = vec![thread(true, 0.0); 100];
    assert!(thread_polylines(&few).iter().all(|l| l.len() == 161));
    // 2000 · 160 Schritte liegen darüber: Alle werden gleich viel gröber.
    let mut many = vec![thread(true, 0.0); 2000];
    many[0].end = 22.0;
    let lines = thread_polylines(&many);
    let steps: usize = lines.iter().map(|l| l.len() - 1).sum();
    assert!(steps <= MAX_TOTAL_STEPS, "{steps}");
    assert!(steps > MAX_TOTAL_STEPS * 9 / 10, "{steps}");
    assert!(lines[0].len() > lines[1].len());
    for (t, l) in many.iter().zip(&lines) {
        assert!((depth(t, l[0]) - t.start).abs() < 1e-9);
        assert!((depth(t, l[l.len() - 1]) - t.end).abs() < 1e-9);
    }
}

// ---- mit einem Dokument -----------------------------------------------------------------------

fn m10() -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(
            &ThreadLibrary::default(),
            ThreadStandard::IsoMetric,
            "M10x1.5",
            "6H",
            true,
            false,
        )
        .unwrap(),
        range: None,
        modeled: false,
    }
}

/// Quader 200×200×40 mit `n` Gewindebohrungen in einem Raster, Abstand 16 mm.
fn scene(n: usize) -> (AppState, FeatureId) {
    let mut s = AppState::new();
    let q = s
        .document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(200.0, 200.0, 40.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let solid = s
        .document
        .body(BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let face = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let mut frame = Frame::WORLD;
    frame.origin.z = 40.0;
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let ids: Vec<PointId> = (0..n)
        .map(|i| {
            let (x, y) = ((i % 10) as f64 * 16.0 + 20.0, (i / 10) as f64 * 16.0 + 20.0);
            sketch.add_point(x, y).unwrap()
        })
        .collect();
    let sk = s
        .document
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane: SketchPlane::OnFace(face),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::FromSketch(ids.iter().map(|p| (sk, *p)).collect()),
        shape: HoleShape::Simple,
        tap: m10(),
        diameter: 10.0,
        tip_angle: None,
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    let h = s
        .document
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(hole)))
        .unwrap();
    assert_eq!(s.document.feature(h).unwrap().status, FeatureStatus::Ok);
    s.refresh();
    s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
    s.camera_mut().set_iso_view();
    (s, q)
}

fn strokes(s: &AppState) -> Vec<StrokeVertex> {
    let mut out = Vec::new();
    thread_strokes::thread_strokes(s, &stroke_view(s.camera(), SCREEN, 1.0), &mut out);
    out
}

fn hide_body(s: &mut AppState, q: FeatureId, hidden: bool) {
    let key = s.document.body_key(BodyRef {
        feature: q,
        index: 0,
    });
    let mut v = s.document.visibility().clone();
    if hidden {
        v.bodies.insert(key);
    } else {
        v.bodies.remove(&key);
    }
    s.document.set_visibility(v);
}

#[test]
fn a_thread_is_drawn_in_the_theme_colour_and_follows_the_body_and_the_switch() {
    let (mut s, q) = scene(1);
    assert_eq!(cosmetic_threads(&s.document).len(), 1);
    for dark in [true, false] {
        s.dark = dark;
        let out = strokes(&s);
        assert!(!out.is_empty());
        let want = planora_app::sketch_view::stroke_rgba(theme::sketch_colors(dark).thread);
        assert!(out.iter().all(|v| v.color == want), "dark={dark}");
    }
    // Hell und dunkel unterscheiden sich.
    assert_ne!(
        theme::sketch_colors(true).thread,
        theme::sketch_colors(false).thread
    );
    hide_body(&mut s, q, true);
    assert!(strokes(&s).is_empty(), "Körper aus");
    hide_body(&mut s, q, false);
    assert!(!strokes(&s).is_empty());
    let edits = s.document.edit_count();
    s.toggle_object_kind(ObjectKind::CosmeticThreads);
    assert!(strokes(&s).is_empty(), "Schalter aus");
    assert_eq!(s.document.edit_count(), edits);
    s.toggle_object_kind(ObjectKind::CosmeticThreads);
    assert!(!strokes(&s).is_empty());
}

#[test]
fn the_switch_is_stored_in_the_program_setting() {
    let root = common::temp_root("planora-thread-switch");
    let config = Config::read_from(&root.join("config.json")).unwrap_or_default();
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), config);
    w.config_path = root.join("config.json");
    commands::observe(&mut w);
    w.active_tab_mut()
        .state
        .toggle_object_kind(ObjectKind::CosmeticThreads);
    commands::observe(&mut w);
    let c = Config::read_from(&w.config_path).unwrap();
    assert_eq!(c.hidden_objects, ["cosmetic_threads"]);
    assert!(!w.active_tab().state.object_visibility.cosmetic_threads);
}

#[test]
fn an_unchanged_frame_or_a_moving_camera_computes_nothing_again() {
    let (mut s, _) = scene(100);
    let first = strokes(&s);
    assert!(!first.is_empty());
    assert_eq!(cosmetic_threads(&s.document).len(), 100);
    assert_eq!(s.thread_cache.computations(), 1);
    // Zweites Bild und Kamerabewegung: kein neues Rechnen.
    let _ = strokes(&s);
    s.camera_mut().orbit(0.3, 0.1);
    let _ = strokes(&s);
    assert_eq!(s.thread_cache.computations(), 1);
    // Eine Änderung am Dokument rechnet einmal neu.
    s.document
        .add_feature(
            "Klotz",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 5.0),
                origin: DVec3::new(300.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let _ = strokes(&s);
    let _ = strokes(&s);
    assert_eq!(s.thread_cache.computations(), 2);
}

/// Befund 2: Eine Vorschau von „Extrudieren“ oder „Drehen“, die den Körper mit der Gewindebohrung
/// ersetzt, lässt dessen Linien stehen; nur die der Bohrung bringt eigene mit.
#[test]
fn previews_of_extrude_and_revolve_keep_the_thread_lines() {
    use planora_app::extrude_dialog::ExtrudeForm;
    use planora_app::revolve_dialog::RevolveForm;
    use planora_feature::BodyOp;
    use planora_math::DVec2;
    for revolve in [false, true] {
        let (mut s, _) = scene(1);
        let plane = SketchPlane::Standard(planora_feature::StandardPlane::XY);
        let sk = s.add_sketch(plane).unwrap();
        s.open_sketch(sk).unwrap();
        let session = s.session_sketch_mut().unwrap().1;
        session
            .add_rectangle(DVec2::new(60.0, 60.0), DVec2::new(80.0, 80.0))
            .unwrap();
        let a = session.add_point(100.0, 60.0).unwrap();
        let b = session.add_point(100.0, 80.0).unwrap();
        let axis = session.add_line(a, b).unwrap();
        session.set_construction(axis, true).unwrap();
        s.close_sketch();
        let body = cosmetic_threads(&s.document)[0].body;
        let before = strokes(&s);
        assert!(!before.is_empty());
        if revolve {
            let mut f = RevolveForm::new_create(&s, sk, None);
            f.set_op(BodyOp::Cut);
            f.sync_preview(&mut s);
        } else {
            let mut f = ExtrudeForm::new_create(&s, sk, None);
            f.set_op(BodyOp::Cut);
            f.sync_preview(&mut s);
        }
        let mut pv = s.extrude_preview.take().unwrap();
        pv.settle(&s);
        assert_eq!(pv.error(), None, "Drehen {revolve}");
        assert!(pv.hides(body), "Drehen {revolve}: Körper ersetzt");
        s.extrude_preview = Some(pv);
        assert_eq!(strokes(&s).len(), before.len(), "Drehen {revolve}");
    }
}

/// Ändert die Bohrung (das letzte Feature) auf die Tiefe `depth`.
fn set_depth(s: &mut AppState, depth: f64) {
    let h = s.document.features().last().unwrap().id;
    s.document
        .update(h, |k| {
            let FeatureKind::Hole(h) = k else {
                unreachable!()
            };
            h.extent = HoleExtent::Distance(depth);
        })
        .unwrap();
    s.refresh();
}

/// Tiefe, bis zu der die Linie des einzigen Gewindes reicht.
fn line_end(s: &AppState) -> f64 {
    let lines = s.thread_cache.get(&s.document);
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    depth(&l.thread, *l.points.last().unwrap())
}

#[test]
fn the_lines_follow_a_changed_hole_and_undo() {
    let (mut s, _) = scene(1);
    assert!((line_end(&s) - 25.0).abs() < 1e-6);
    let before = s.document.snapshot();
    set_depth(&mut s, 20.0);
    assert!((line_end(&s) - 20.0).abs() < 1e-6);
    // Rückgängig und gleich danach eine andere Änderung, ohne Bild dazwischen: Die Zähler des
    // zurückgenommenen Stands dürfen nicht noch einmal passen.
    s.restore_document(before.clone()).unwrap();
    set_depth(&mut s, 15.0);
    assert!((line_end(&s) - 15.0).abs() < 1e-6);
    s.restore_document(before).unwrap();
    assert!((line_end(&s) - 25.0).abs() < 1e-6);
}

#[test]
fn a_suppressed_or_rolled_back_hole_has_no_lines() {
    let (mut s, _) = scene(1);
    let h = s.document.features().last().unwrap().id;
    let all = strokes(&s).len();
    assert!(all > 0);
    for suppressed in [true, false] {
        s.document.set_suppressed(h, suppressed).unwrap();
        s.refresh();
        let want = if suppressed { 0 } else { all };
        assert_eq!(strokes(&s).len(), want, "unterdrückt: {suppressed}");
    }
    let n = s.document.features().len();
    for (marker, want) in [(n - 1, 0), (n, all)] {
        s.document.set_marker(marker).unwrap();
        s.refresh();
        assert_eq!(strokes(&s).len(), want, "Marker {marker}");
    }
}

#[test]
fn isolating_another_body_hides_the_lines() {
    let (mut s, _) = scene(1);
    s.document
        .add_feature(
            "Klotz",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 5.0),
                origin: DVec3::new(300.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    let own = cosmetic_threads(&s.document)[0].body;
    let own = s.bodies.iter().position(|b| b.source == own).unwrap();
    assert_eq!(s.bodies.len(), 2);
    let all = strokes(&s).len();
    assert!(all > 0);
    s.isolate(&[1 - own]);
    assert!(strokes(&s).is_empty());
    s.isolate(&[own]);
    assert_eq!(strokes(&s).len(), all);
    s.unisolate();
    assert_eq!(strokes(&s).len(), all);
}

/// Die Linie hebt sich in beiden Themen vom Hintergrund der Ansicht ab, den eine Durchgangsbohrung
/// zeigt (3:1 für Grafik nach WCAG).
#[test]
fn the_line_colour_stands_out_in_both_themes() {
    for dark in [true, false] {
        let line = theme::sketch_colors(dark).thread;
        let r = theme::contrast_ratio(line, theme::viewport_background(dark));
        assert!(r >= 3.0, "dunkel {dark}: {r}");
    }
}

/// Teilen sich die Gewinde des Dokuments die Grenze, zeigt schon die Vorschau die Linien so grob
/// wie das Ergebnis: Nach OK springt nichts.
#[test]
fn the_preview_shares_the_limit_like_the_result() {
    let (mut s, _) = scene(8);
    let id = s.document.features().last().unwrap().id;
    s.document
        .update(id, |k| {
            let FeatureKind::Hole(h) = k else { panic!() };
            let HoleTap::Tapped { thread, .. } = &mut h.tap else {
                panic!()
            };
            // Acht Linien zu je 20 000 Schritten.
            thread.dims.pitch = 0.002;
        })
        .unwrap();
    // Gebohrt wird ein anderer Körper.
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::new(-80.0, 0.0, 0.0),
    };
    let feature = s.document.add_feature("Zweiter", kind).unwrap();
    s.refresh();
    let solid = s.document.body(BodyRef { feature, index: 0 }).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let face = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let mut f = HoleForm::new_create(&s);
    f.set_placement(HolePlacement::AtPoint {
        plane: PlaneBase::Face(face),
        point: HolePoint::Free(DVec2::ZERO),
        edges: Vec::new(),
    });
    f.set_tap(&s, HoleTapKind::Tapped);
    f.publish_grip(&mut s);
    f.sync_preview(&mut s);
    let mut pv = s.extrude_preview.take().unwrap();
    pv.settle(&s);
    assert_eq!(pv.error(), None);
    s.extrude_preview = Some(pv);
    let before = strokes(&s).len();
    assert!(f.run(&mut s), "{:?}", s.message);
    HoleForm::finish(&mut s);
    assert_eq!(before, strokes(&s).len());
}

/// Während der Vorschau von „Verschieben/Kopieren“ und „Maßstab“ geht die Linie mit dem Körper;
/// mit „Kopie erstellen“ bleibt zusätzlich die alte stehen.
#[test]
fn a_thread_goes_along_with_the_preview_of_a_move() {
    let (mut s, _) = scene(1);
    let body = cosmetic_threads(&s.document)[0].body;
    let before = strokes(&s);
    let matrix = DMat4::from_translation(DVec3::new(30.0, 0.0, 0.0));
    let preview = |keep_original| MovePreview {
        keep_original,
        bodies: vec![body],
        matrix,
    };
    s.move_preview = Some(preview(false));
    let moved = strokes(&s);
    assert!(!moved.is_empty());
    assert!(moved[0].ndc != before[0].ndc, "wandert mit");
    s.move_preview = Some(preview(true));
    assert_eq!(strokes(&s).len(), before.len() + moved.len());
    // Ein anderer Körper wird bewegt: Die Linie bleibt.
    let other = BodyRef { index: 7, ..body };
    s.move_preview = Some(MovePreview {
        bodies: vec![other],
        ..preview(false)
    });
    let same = strokes(&s);
    assert_eq!(same.len(), before.len());
    assert!(same[0].ndc == before[0].ndc);
}

/// Die Abbildung seit der Bohrung gilt für die fertige Linie: gestreckt wird auch der Querschnitt.
/// Der Abstand zur Wand bleibt dabei `WALL_INSET`, gemessen am fertigen Körper: Verkleinert
/// verschwindet die Linie nicht in der Wand, vergrößert schwebt sie nicht davor. Außen an einem
/// Bolzen liegt sie genauso weit vor der Wand.
#[test]
fn the_line_is_stretched_like_its_body() {
    for internal in [true, false] {
        stretched(internal);
    }
}

#[track_caller]
fn stretched(internal: bool) {
    let t = CosmeticThread {
        internal,
        ..thread(true, 0.0)
    };
    let want = if internal { WALL_INSET } else { -WALL_INSET };
    let plain = thread_polyline(&t);
    for scale in [
        DVec3::new(2.0, 1.0, 3.0),
        DVec3::splat(0.1),
        DVec3::splat(20.0),
    ] {
        let placed = DMat4::from_scale(scale);
        let line = thread_polyline(&CosmeticThread { placed, ..t });
        assert_eq!(line.len(), plain.len());
        for (p, q) in plain.iter().zip(&line) {
            let q = *q / scale;
            assert!((depth(&t, *p) - depth(&t, q)).abs() < 1e-9);
            assert!(turn(&t, *p, q).abs() < 1e-9);
            // Ebene, die die Wand an dieser Stelle berührt, im gestreckten Körper.
            let d = q - t.origin;
            let out = (d - t.dir * d.dot(t.dir)).normalize();
            let gap = (t.radius - radius_of(&t, q)) / (out / scale).length();
            assert!((gap - want).abs() < 1e-9, "{scale}: {gap}");
        }
    }
}

/// Dokument mit einem Außengewinde M10x1,5 an den runden Flächen von `body`, die `wanted` annimmt.
fn threaded(
    d: &mut Document,
    body: BodyRef,
    wanted: impl Fn(&planora_kernel::Face) -> bool,
) -> BodyRef {
    let s = d.body(body).unwrap();
    let faces = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }) && wanted(f))
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    let thread = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6g",
        false,
        true,
    )
    .unwrap();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread,
        internal: false,
        part: None,
        modeled: false,
    }));
    added(d, "Gewinde", kind)
}

#[track_caller]
fn added(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let feature = d.add_feature(name, kind).unwrap();
    assert_eq!(d.feature(feature).unwrap().status, FeatureStatus::Ok);
    BodyRef { feature, index: 0 }
}

fn pin(d: &mut Document, from: f64, to: f64) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: to - from,
        origin: DVec3::new(0.0, 0.0, from),
    };
    added(d, "Zylinder", kind)
}

/// Messung A7 (T-B5): Am schrägen Schnitt endet das Gewinde genau an der Schnittkante, an beiden
/// Hälften, und nach dem Verbinden ist es wieder ein einziges ohne Lücke.
#[test]
fn a_slanted_cut_ends_the_line_at_its_edge() {
    let mut d = Document::new();
    let bolt = pin(&mut d, -15.0, 15.0);
    let bolt = threaded(&mut d, bolt, |_| true);
    let plane = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::X),
        angle: 30.0,
    }));
    let plane = d.add_feature("Ebene", plane).unwrap();
    let normal = d.plane_frame(plane).unwrap().z;
    assert!(normal.z.abs() > 0.3 && normal.z.abs() < 0.95, "{normal}");
    let kind = FeatureKind::SplitBody(SplitBodySpec {
        bodies: vec![bolt],
        tools: vec![SplitTool::Plane(PlaneBase::Plane(plane))],
        extend: true,
    });
    let half = added(&mut d, "Körper teilen", kind);
    let lines = thread_strokes::thread_lines(&d);
    let bodies: std::collections::BTreeSet<usize> =
        lines.iter().map(|l| l.thread.body.index).collect();
    assert_eq!(bodies.len(), 2);
    for body in bodies {
        let own: Vec<_> = lines
            .iter()
            .filter(|l| l.thread.body.index == body)
            .collect();
        let heights: Vec<f64> = own
            .iter()
            .flat_map(|l| &l.points)
            .map(|p| p.dot(normal))
            .collect();
        let above = heights.iter().any(|h| *h > 1.0);
        let below = heights.iter().any(|h| *h < -1.0);
        assert!(above != below, "Körper {body}: Linie auf beiden Seiten");
        // Alle Stücke enden am Schnitt oder am Stirnrand des Bolzens.
        for l in &own {
            for p in [l.points[0], *l.points.last().unwrap()] {
                let at_cut = p.dot(normal).abs() < 0.03;
                assert!(at_cut || (p.z.abs() - 15.0).abs() < 1e-6, "Ende bei {p}");
            }
        }
        assert!(own.len() > 1, "der schräge Rand schneidet mehrere Gänge");
    }
    let other = BodyRef { index: 1, ..half };
    let kind = FeatureKind::Combine(CombineSpec {
        target: half,
        tools: vec![other],
        op: BoolOp::Union,
        keep_tools: false,
    });
    added(&mut d, "Kombinieren", kind);
    let lines = thread_strokes::thread_lines(&d);
    assert_eq!(lines.len(), 1);
    let z = |p: DVec3| p.z.abs();
    assert!((z(lines[0].points[0]) - 15.0).abs() < 1e-6);
    assert!((z(*lines[0].points.last().unwrap()) - 15.0).abs() < 1e-6);
}

/// Messung A6 (T-B1): Am Langloch trägt nur die gewählte runde Wand das Gewinde, in voller Höhe.
/// Quer durch die Luft läuft keine Linie.
#[test]
fn a_half_round_wall_keeps_the_line_on_itself() {
    let mut d = Document::new();
    let bolt = pin(&mut d, 0.0, 20.0);
    let kind = FeatureKind::Box {
        size: DVec3::new(20.0, 20.0, 20.0),
        origin: DVec3::new(0.0, -10.0, 0.0),
    };
    let tool = added(&mut d, "Quader", kind);
    let kind = FeatureKind::Boolean {
        target: bolt,
        tool,
        op: BoolOp::Union,
    };
    let body = added(&mut d, "Kombinieren", kind);
    threaded(&mut d, body, |_| true);
    let lines = thread_strokes::thread_lines(&d);
    // 20 mm / 1,5 mm: gut 13 Gänge, je einer ein Stück.
    assert!((13..=14).contains(&lines.len()), "{}", lines.len());
    for l in &lines {
        for p in &l.points {
            assert!(p.x < 0.01, "neben der Wand: {p}");
        }
    }
    let z =
        |f: fn(f64, f64) -> f64, s| lines.iter().flat_map(|l| &l.points).map(|p| p.z).fold(s, f);
    assert!(z(f64::min, 99.0) < 1.5 && z(f64::max, -99.0) > 18.5);
}
