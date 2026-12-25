//! Fenster „Maßstab“ (TP 9 E3, Messung O19 bis O22, Festlegung F5): Felder je Typ, vorbelegter
//! Punkt, Pfeile ohne Raster, Vorschau ohne Neuberechnung, OK als ein Rückgängig-Schritt und das
//! Bearbeiten eines fertigen Schritts.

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
use planora_app::history_bar;
use planora_app::keymap::{Action, Area};
use planora_app::plane_dialog::PlaneClick;
use planora_app::scale_dialog::{ScaleDialog, ScaleField, ScaleSlot, ScaleType};
use planora_app::scale_grip::grip_point;
use planora_app::state::{AppState, mesh_locked_hint};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme, viewport};
use planora_exchange::ExchangeMesh;
use planora_feature::planes::PointRef;
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{
    BlendArt, BodyRef, BodyScale, CameraMode, EdgeRef, FeatureId, FeatureKind, FeatureStatus,
    FieldKey, Formulas, ParamUnit, ScaleFactors, SketchPlane, SnapRef, StandardPlane, UcsFeature,
    UcsPart, recompute_runs, snap_frame,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Edge};
use planora_math::{DVec3, Tolerance};
use planora_project::config::Config;
use planora_render::{FaceRef, OrbitCamera, Pick};

use FieldKey::{Massstab, MassstabX, MassstabY, MassstabZ};
const AXES: [FieldKey; 3] = [MassstabX, MassstabY, MassstabZ];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn settled(w: &mut Workspace) {
    st(w).refresh();
    w.observe_history(false);
}

/// Quader „A“ (0–40, 0–30, 0–20), „B“ (ab x = 100) und „C“ (ab x = 200); keiner ist gewählt.
fn boxes() -> (Workspace, [BodyRef; 3]) {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let bodies = [("A", 0.0), ("B", 100.0), ("C", 200.0)].map(|(name, x)| {
        let kind = FeatureKind::Box {
            size: v(40.0, 30.0, 20.0),
            origin: v(x, 0.0, 0.0),
        };
        body(s.document.add_feature(name, kind).unwrap(), 0)
    });
    settled(&mut w);
    (w, bodies)
}

/// Ein Dokument nur mit dem Körper `kind`.
fn single(kind: FeatureKind) -> (Workspace, BodyRef) {
    let mut w = Workspace::new(None, Config::default());
    let id = st(&mut w).document.add_feature("Teil", kind).unwrap();
    settled(&mut w);
    (w, body(id, 0))
}

fn ball() -> (Workspace, BodyRef) {
    single(FeatureKind::Sphere {
        radius: 10.0,
        origin: DVec3::ZERO,
    })
}

fn index(s: &AppState, r: BodyRef) -> usize {
    s.body_index(r).expect("Körper")
}

/// Klick auf die Browserzeile des Körpers.
fn row(s: &AppState, r: BodyRef) -> PlaneClick {
    PlaneClick::View(Pick::Body(index(s, r)))
}

/// Die ebene Fläche von `r` mit der Normalen `n`.
fn face(s: &AppState, r: BodyRef, n: DVec3) -> PlaneClick {
    let body = index(s, r);
    let solid = &s.bodies[body].solid;
    let mut faces = solid.faces.iter().map(|(id, _)| id);
    let flat = |f| planora_sketch::plane_of_face(solid, f);
    let face = faces
        .find(|f| flat(*f).is_some_and(|p| p.z.distance(n) < 1e-9))
        .expect("Fläche");
    PlaneClick::View(Pick::Face(FaceRef { body, face }))
}

/// Die Ecke von `r` bei `p`.
fn corner(s: &AppState, r: BodyRef, p: DVec3) -> PlaneClick {
    let body = index(s, r);
    let solid = &s.bodies[body].solid;
    let at = |v| solid.vertices[v].point.distance(p) < 1e-9;
    let mut edges = solid.edges.iter();
    let (edge, end) = edges
        .find_map(|(id, e)| {
            let start = at(e.start).then_some((id, false));
            start.or(at(e.end).then_some((id, true)))
        })
        .expect("Ecke");
    PlaneClick::View(Pick::Vertex { body, edge, end })
}

/// Konstruktionspunkt an `at`.
fn point_at_ref(at: PointRef) -> FeatureKind {
    let def = PointDef::AtPoint(at);
    FeatureKind::Point(PointFeature { def })
}

/// Lage des Punkts im Fenster.
fn point_at(s: &AppState, d: &ScaleDialog) -> Option<DVec3> {
    let solids: Vec<_> = s.bodies.iter().map(|b| &*b.solid).collect();
    let snap = SnapRef::Point(d.point()?.clone());
    let frame = snap_frame(&s.document, &snap, &solids, &s.kernel.tolerance);
    Some(frame.unwrap().origin)
}

fn extent(s: &AppState, r: BodyRef) -> (DVec3, DVec3) {
    let e = s.body_extent(index(s, r)).unwrap();
    (e.min, e.max)
}

#[track_caller]
fn at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 1e-6, "{got} statt {want}");
}

/// Fenster mit den vorgewählten Körpern.
fn dialog(s: &mut AppState, bodies: &[BodyRef]) -> ScaleDialog {
    let bodies = bodies.iter().map(|r| index(s, *r)).collect();
    s.set_body_selection(bodies);
    ScaleDialog::new(s)
}

// ---- Felder -----------------------------------------------------------------------------------

/// O19: Objekte, Punkt und Skalierungstyp; dazu ein Faktor oder drei, vorbelegt mit 1,00.
#[test]
fn fields_match_the_type() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a]);
    let head = [
        ScaleField::Slot(ScaleSlot::Bodies),
        ScaleField::Slot(ScaleSlot::Point),
        ScaleField::Type,
    ];
    let with = |keys: &[FieldKey]| -> Vec<ScaleField> {
        let keys = keys.iter().map(|k| ScaleField::Factor(*k));
        head.iter().copied().chain(keys).collect()
    };
    assert_eq!(d.scale_type(), ScaleType::Uniform);
    assert_eq!(d.fields(), with(&[Massstab]));
    assert_eq!(d.text(Massstab), "1,00");
    d.set_type(ScaleType::NonUniform);
    assert_eq!(d.fields(), with(&AXES));
    assert_eq!(AXES.map(|k| d.text(k)), ["1,00"; 3]);
    assert_eq!(
        ScaleType::ALL.map(ScaleType::label),
        ["Einheitlich", "Nicht einheitlich"]
    );
    // Das leere Fenster hat dieselben Felder.
    let empty = dialog(s, &[]);
    assert_eq!(empty.fields(), with(&[Massstab]));
    assert_eq!(empty.title(), "Maßstab");
}

#[test]
fn switching_the_type_resets_to_one() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a]);
    d.set_text(Massstab, "2,5");
    // Derselbe Typ noch einmal ändert nichts.
    d.set_type(ScaleType::Uniform);
    assert_eq!(d.text(Massstab), "2,5");
    d.set_type(ScaleType::NonUniform);
    assert_eq!(AXES.map(|k| d.text(k)), ["1,00"; 3]);
    d.set_text(MassstabY, "3");
    d.set_type(ScaleType::Uniform);
    assert_eq!(d.text(Massstab), "1,00");
    d.set_type(ScaleType::NonUniform);
    assert_eq!(d.text(MassstabY), "1,00");
}

/// 0 und negative Werte nennt die Zeile mit dem Feld; „OK“ und die Vorschau warten.
#[test]
fn zero_and_negative_factors_are_named_at_the_field() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a]);
    d.set_type(ScaleType::NonUniform);
    for (text, shown) in [("0", "0"), ("-2", "-2"), ("1-1", "0")] {
        d.set_text(MassstabY, text);
        let field = tr!("scale-field-y");
        let want = tr!("feature-value-scale-positive", field = field, value = shown);
        assert_eq!(d.preview(s).unwrap_err().text(), want, "{text}");
        assert!(!d.ready(s), "{text}");
    }
    d.set_text(MassstabY, "quatsch(");
    assert!(d.preview(s).is_err() && !d.ready(s));
    // Die gemessenen Grenzen gehen (S3).
    for text in ["0,0001", "100000"] {
        d.set_text(MassstabY, text);
        assert!(d.ready(s), "{text}");
    }
}

/// OK ist gesperrt, solange alle Faktoren genau 1 sind.
#[test]
fn ok_is_locked_at_factor_one() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a]);
    assert!(!d.ready(s));
    assert!(d.ok(s).is_err());
    d.set_text(Massstab, "1,000001");
    assert!(d.ready(s));
    d.set_type(ScaleType::NonUniform);
    assert!(!d.ready(s));
    d.set_text(MassstabZ, "2");
    assert!(d.ready(s));
    // Ein Faktor, der erst aus einer Formel 1 wird, sperrt ebenso.
    d.set_text(MassstabZ, "3-2");
    assert!(!d.ready(s));
    d.set_text(MassstabZ, "2");
    d.clear_bodies();
    assert!(!d.ready(s), "ohne Körper");
}

// ---- Punkt ------------------------------------------------------------------------------------

/// F5: die Ecke der angeklickten Fläche, die dem Klick am nächsten liegt, sonst die erste Ecke des
/// Körpers.
#[test]
fn the_point_starts_at_a_corner() {
    let (mut w, [a, b, _]) = boxes();
    let s = st(&mut w);
    // Vorgewählt oder im Browser gewählt: die erste Ecke.
    let d = dialog(s, &[a, b]);
    let first = point_at(s, &d).expect("vorbelegt");
    let is_corner = |p: DVec3, x: f64| {
        let on = |v: f64, ends: [f64; 2]| ends.iter().any(|e| (v - e).abs() < 1e-9);
        on(p.x, [x, x + 40.0]) && on(p.y, [0.0, 30.0]) && on(p.z, [0.0, 20.0])
    };
    assert!(is_corner(first, 0.0), "{first}");
    let mut d = dialog(s, &[]);
    assert!(d.point().is_none());
    assert_eq!(d.active(), ScaleSlot::Bodies);
    assert!(d.take_click(s, row(s, a)));
    at(point_at(s, &d).unwrap(), first);

    // In der Ansicht angeklickt: die nächste Ecke der Fläche.
    for (hit, want) in [
        (v(35.0, 4.0, 20.0), v(40.0, 0.0, 20.0)),
        (v(3.0, 28.0, 20.0), v(0.0, 30.0, 20.0)),
    ] {
        let mut d = dialog(s, &[]);
        d.take_click_at(s, face(s, a, DVec3::Z), Some(hit));
        assert_eq!(d.bodies(), [a]);
        at(point_at(s, &d).unwrap(), want);
        // Ein weiterer Körper lässt den Punkt, wo er ist; geht der erste, folgt er dem nächsten.
        d.take_click_at(s, face(s, b, DVec3::Z), Some(v(101.0, 1.0, 20.0)));
        assert_eq!(d.bodies(), [a, b]);
        at(point_at(s, &d).unwrap(), want);
        d.take_click_at(s, face(s, a, DVec3::Z), Some(hit));
        assert_eq!(d.bodies(), [b]);
        let next = point_at(s, &d).unwrap();
        assert!(is_corner(next, 100.0), "{next}");
        // Ohne Körper gibt es keinen vorbelegten Punkt.
        d.clear_bodies();
        assert!(d.point().is_none());
    }

    // Ein selbst gewählter Punkt bleibt, was auch immer mit den Körpern geschieht.
    let mut d = dialog(s, &[a]);
    d.set_active(ScaleSlot::Point);
    let chosen = v(140.0, 30.0, 0.0);
    assert!(d.take_click(s, corner(s, b, chosen)));
    assert_eq!(d.active(), ScaleSlot::Bodies);
    d.take_click_at(s, face(s, b, DVec3::Z), Some(v(101.0, 1.0, 20.0)));
    d.take_click(s, row(s, a));
    assert_eq!(d.bodies(), [b]);
    at(point_at(s, &d).unwrap(), chosen);
    d.clear_bodies();
    at(point_at(s, &d).unwrap(), chosen);
}

/// Ein Zylinder hat nur den Nahtpunkt seiner Kreise (O20, Z); eine Bohrung im Quader zählt nicht
/// als Ecke, solange er echte hat.
#[test]
fn a_round_rim_offers_its_seam_only_without_real_corners() {
    let (mut w, z) = single(FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::ZERO,
    });
    let s = st(&mut w);
    let d = dialog(s, &[z]);
    let p = point_at(s, &d).expect("Nahtpunkt");
    assert!((p.truncate().length() - 5.0).abs() < 1e-9, "{p}");
    let mut d = dialog(s, &[]);
    d.take_click_at(s, face(s, z, DVec3::Z), Some(v(1.0, 0.0, 10.0)));
    let p = point_at(s, &d).expect("Nahtpunkt");
    assert!((p.z - 10.0).abs() < 1e-9, "oben: {p}");

    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 40.0,
        origin: v(20.0, 15.0, -5.0),
    };
    let tool = body(s.document.add_feature("Bohrer", kind).unwrap(), 0);
    let op = planora_kernel::boolean::BoolOp::Difference;
    let cut = FeatureKind::Boolean {
        target: a,
        tool,
        op,
    };
    let bored = body(s.document.add_feature("Abziehen 1", cut).unwrap(), 0);
    s.refresh();
    let mut d = dialog(s, &[]);
    d.take_click_at(s, face(s, bored, DVec3::Z), Some(v(26.0, 15.5, 20.0)));
    at(point_at(s, &d).unwrap(), v(40.0, 30.0, 20.0));
}

#[test]
fn a_body_without_corners_leaves_the_point_empty() {
    let (mut w, r) = ball();
    let s = st(&mut w);
    let mut d = dialog(s, &[r]);
    assert!(d.point().is_none());
    // Das leere Feld wartet gleich auf den Klick und sagt, warum „OK“ gesperrt ist.
    assert_eq!(d.active(), ScaleSlot::Point);
    d.set_text(Massstab, "2");
    let want = tr!("move-slot-empty", what = tr!("move-slot-point"));
    assert_eq!(d.preview(s).unwrap_err().text(), want);
    assert!(!d.ready(s) && d.ok(s).is_err());
    assert_eq!(d.error().as_deref(), Some(want.as_str()));
    assert!(d.take_point(s, PointRef::Origin));
    assert!(d.ready(s));
}

/// Eine vergebliche Suche nach der Ecke gilt nur für diesen Stand: Bekommt der Körper Ecken, sitzt
/// der Punkt im nächsten Bild an einer.
#[test]
fn a_body_that_gains_corners_fills_the_point() {
    let (mut other, boxed) = single(FeatureKind::Box {
        size: DVec3::splat(10.0),
        origin: DVec3::ZERO,
    });
    let (mut w, r) = ball();
    assert_eq!(boxed, r);
    let s = st(&mut w);
    let mut d = dialog(s, &[r]);
    for _ in 0..2 {
        let _ = d.sync(s);
        assert!(d.point().is_none());
    }
    let boxed = st(&mut other).document.snapshot();
    s.document.restore(boxed).unwrap();
    s.refresh();
    let _ = d.sync(s);
    assert!(d.point().is_some());
}

/// Körperecke, Skizzenpunkt, Konstruktionspunkt und Ursprung eines BKS gehen als Punkt; Flächen,
/// ganze Körper und Ebenen nennen den Grund.
#[test]
fn every_kind_of_point_is_taken() {
    let (mut w, [a, b, _]) = boxes();
    let s = st(&mut w);
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(plane).unwrap();
    s.open_sketch(sketch).unwrap();
    let (_, sk) = s.session_sketch_mut().unwrap();
    let p = sk.add_point(-20.0, 7.0).unwrap();
    s.close_sketch();
    let at_corner = {
        let solid = s.document.body(b).unwrap();
        let (id, e) = solid.edges.iter().next().unwrap();
        let edge = EdgeRef::from_edge(solid, id, &Tolerance::default()).unwrap();
        let want = solid.vertices[e.end].point;
        (PointRef::EdgeEnd { edge, end: true }, want)
    };
    let point = s.document.add_feature("Punkt 1", point_at_ref(at_corner.0));
    let point = point.unwrap();
    let ucs = FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin)));
    let ucs = s.document.add_feature("BKS 1", ucs).unwrap();
    s.refresh();
    for (pick, want) in [
        (Pick::SketchPoint { sketch, point: p }, v(-20.0, 7.0, 0.0)),
        (Pick::Point(point), at_corner.1),
        (Pick::Ucs(ucs), DVec3::ZERO),
    ] {
        let mut d = dialog(s, &[a]);
        d.set_active(ScaleSlot::Point);
        assert!(d.take_click(s, PlaneClick::View(pick)), "{pick:?}");
        at(point_at(s, &d).unwrap(), want);
        d.set_text(Massstab, "2");
        d.ok(s).unwrap();
        s.document
            .delete(s.document.features().last().unwrap().id)
            .unwrap();
        s.refresh();
    }
    let mut d = dialog(s, &[a]);
    d.set_active(ScaleSlot::Point);
    let before = d.point().cloned();
    for click in [
        face(s, a, DVec3::Z),
        row(s, b),
        PlaneClick::Standard(StandardPlane::XY),
    ] {
        assert!(!d.take_click(s, click));
        assert_eq!(d.error(), Some(tr!("scale-error-pick")));
        assert_eq!(d.point().cloned(), before);
        assert_eq!(d.active(), ScaleSlot::Point, "das Feld wartet weiter");
    }
}

// ---- Vorschau und OK --------------------------------------------------------------------------

#[test]
fn the_preview_does_not_recompute_and_hides_the_original() {
    let (mut w, [a, b, _]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a, b]);
    d.take_point(s, PointRef::Origin);
    d.sync(s).unwrap();
    assert!(s.move_preview.is_none(), "Faktor 1 zeigt den Körper selbst");
    let (runs, edits) = (recompute_runs(), s.document.edit_count());
    d.set_type(ScaleType::NonUniform);
    for x in ["2", "3", "4"] {
        d.set_text(MassstabX, x);
        d.sync(s).unwrap();
    }
    assert_eq!((recompute_runs(), s.document.edit_count()), (runs, edits));
    let shown = s.moved_bodies().expect("Vorschau");
    assert_eq!(shown.bodies, [index(s, a), index(s, b)]);
    assert!(!shown.keep_original);
    let m = s.move_preview.as_ref().unwrap().matrix;
    at(m.transform_point3(v(10.0, 5.0, 2.0)), v(40.0, 5.0, 2.0));
    // Der Punkt gilt der Lage davor: Solange das Feld auf ihn wartet, steht sie da.
    d.set_active(ScaleSlot::Point);
    d.sync(s).unwrap();
    assert!(s.move_preview.is_none());
    d.set_active(ScaleSlot::Bodies);
    d.set_text(MassstabX, "0");
    assert!(d.sync(s).is_err());
    assert!(s.move_preview.is_none());
}

/// Die Vorschau zeigt, was „OK“ rechnet.
#[test]
fn the_preview_matches_the_result() {
    let (mut w, [_, b, _]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[]);
    d.take_click_at(s, face(s, b, DVec3::Z), Some(v(139.0, 1.0, 20.0)));
    d.set_type(ScaleType::NonUniform);
    for (key, text) in AXES.into_iter().zip(["2", "0,5", "3"]) {
        d.set_text(key, text);
    }
    let m = d.preview(s).unwrap();
    let (lo, hi) = extent(s, b);
    let out = d.ok(s).unwrap();
    let (new_lo, new_hi) = extent(s, out[0]);
    at(m.transform_point3(lo), new_lo);
    at(m.transform_point3(hi), new_hi);
    at(new_lo, v(60.0, 0.0, -40.0));
    at(new_hi, v(140.0, 15.0, 20.0));
}

#[test]
fn one_undo_and_the_name_massstab1() {
    let (mut w, [a, b, c]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a, b]);
    d.take_point(s, PointRef::Origin);
    d.set_text(Massstab, "2");
    let out = d.ok(s).unwrap();
    let steps = w.active_tab().history().undo_len();
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
    let s = st(&mut w);
    let f = s.document.features().last().unwrap();
    assert_eq!(
        (f.name.as_str(), &f.status),
        ("Maßstab 1", &FeatureStatus::Ok)
    );
    assert_eq!(out, [body(f.id, 0), body(f.id, 1)]);
    let FeatureKind::ScaleBodies(scale) = &f.kind else {
        panic!("{:?}", f.kind);
    };
    assert_eq!(scale.factors, ScaleFactors::Uniform(2.0));
    assert_eq!(s.selected_body_refs(), out, "das Ergebnis ist gewählt");
    assert!(s.body_index(c).is_some());
    let mut d = dialog(s, &out);
    d.set_type(ScaleType::NonUniform);
    d.set_text(MassstabZ, "0,5");
    d.ok(s).unwrap();
    assert_eq!(s.document.features().last().unwrap().name, "Maßstab 2");
}

/// Lässt sich der Körper nicht skalieren, bleibt das Fenster mit dem Grund offen und das Dokument,
/// wie es war; mit einem anderen Wert geht es weiter.
#[test]
fn a_failing_scale_keeps_the_window_and_the_document() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let before = s.snapshot();
    let mut d = dialog(s, &[a]);
    d.take_point(s, PointRef::Origin);
    d.set_text(Massstab, "1e12");
    assert!(d.ready(s), "erst die Rechnung lehnt ab");
    let error = d.ok(s).unwrap_err();
    assert!(
        error.contains('A') && error.contains("skalieren"),
        "{error}"
    );
    assert_eq!(d.error(), Some(error));
    assert!(s.snapshot().same_content(&before));
    d.set_text(Massstab, "2");
    assert!(d.error().is_none());
    d.ok(s).unwrap();
    assert_eq!(s.document.features().last().unwrap().name, "Maßstab 1");
}

#[test]
fn a_formula_stays_in_the_step() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    s.document
        .add_parameter("f", "2", ParamUnit::Number, "")
        .unwrap();
    let mut d = dialog(s, &[a]);
    d.set_text(Massstab, "f + 1");
    let out = d.ok(s).unwrap();
    let f = s.document.feature(out[0].feature).unwrap();
    assert_eq!(
        f.formulas().get(&Massstab).map(String::as_str),
        Some("f + 1")
    );
    let FeatureKind::ScaleBodies(scale) = &f.kind else {
        panic!();
    };
    assert_eq!(scale.factors, ScaleFactors::Uniform(3.0));
}

fn add_mesh(s: &mut AppState) -> usize {
    let mesh = Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    s.document
        .add_mesh_body("Netz", mesh, Default::default())
        .unwrap();
    s.refresh();
    s.bodies.len() - 1
}

/// Netz-Körper: derselbe Grund wie in den anderen Fenstern.
#[test]
fn mesh_bodies_cannot_be_scaled() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let j = add_mesh(s);
    s.set_body_selection(vec![j, index(s, a)]);
    let mut d = ScaleDialog::new(s);
    assert_eq!(d.bodies(), [a], "die Vorauswahl nimmt nur Volumenkörper");
    assert!(!d.take_click(s, PlaneClick::View(Pick::Body(j))));
    assert_eq!(d.error(), Some(tr!("state-mesh-locked")));
    s.set_body_selection(vec![j]);
    assert_eq!(availability(&w, Action::Scale), Err(mesh_locked_hint()));
    let empty = Workspace::new(None, Config::default());
    assert_eq!(
        availability(&empty, Action::Scale),
        Err(tr!("scale-no-body"))
    );
}

// ---- Bearbeiten -------------------------------------------------------------------------------

fn add_scale(w: &mut Workspace, bodies: &[BodyRef], factors: ScaleFactors) -> FeatureId {
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: bodies.to_vec(),
        point: PointRef::Origin,
        factors,
    });
    let id = st(w).document.add_feature("Maßstab 1", kind).unwrap();
    settled(w);
    id
}

fn fillet(w: &mut Workspace, r: BodyRef) -> FeatureId {
    let s = st(w);
    let solid = s.document.body(r).unwrap();
    let straight = |e: &Edge| matches!(e.curve, Curve::Line { .. });
    let line = solid.edges.iter().find(|(_, e)| straight(e));
    let (id, _) = line.unwrap();
    let edge = EdgeRef::from_edge(solid, id, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Verrunden {
        body: r,
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: false,
    };
    let id = s.document.add_feature("Rundung 1", kind).unwrap();
    settled(w);
    id
}

/// Doppelklick in der Zeitleiste.
fn open(w: &mut Workspace, id: FeatureId) {
    history_bar::open_step(w, id);
    w.observe_history(false);
    let d = st(w).scale_dialog.as_ref().expect("Fenster");
    assert_eq!(d.editing(), Some(id));
}

fn with<R>(w: &mut Workspace, f: impl FnOnce(&mut ScaleDialog, &mut AppState) -> R) -> R {
    let s = st(w);
    let mut d = s.scale_dialog.take().expect("Fenster");
    let out = f(&mut d, s);
    s.scale_dialog = Some(d);
    out
}

fn confirm(w: &mut Workspace) -> Result<Vec<BodyRef>, String> {
    let out = with(w, |d, s| d.ok(s));
    if out.is_ok() {
        w.active_tab_mut().close_construct_dialog();
        w.observe_history(false);
    }
    out
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn input(w: &mut Workspace, id: FeatureId) -> BodyRef {
    st(w).document.feature(id).unwrap().kind.consumed_bodies()[0]
}

/// O22: Körper, Punkt, Typ und Faktoren; spätere Schritte bleiben an ihrem Körper. Ein
/// Rückgängig-Schritt.
#[test]
fn everything_can_be_edited() {
    let (mut w, [a, b, c]) = boxes();
    let m = add_scale(&mut w, &[a, b], ScaleFactors::Uniform(2.0));
    let on_a = fillet(&mut w, body(m, 0));
    let on_b = fillet(&mut w, body(m, 1));
    let on_c = fillet(&mut w, c);
    let (steps, end) = (undo_len(&w), st(&mut w).document.marker());
    open(&mut w, m);
    let s = st(&mut w);
    // Der Marker steht vor dem Schritt: Gezeigt werden die Körper davor.
    assert!(s.body_index(a).is_some() && s.body_index(body(m, 0)).is_none());
    with(&mut w, |d, s| {
        assert_eq!(d.title(), tr!("edit-title", name = "Maßstab 1"));
        assert_eq!(
            (d.bodies(), d.scale_type()),
            (&[a, b][..], ScaleType::Uniform)
        );
        assert_eq!(d.text(Massstab), "2,00");
        d.sync(s).unwrap();
        assert!(s.moved_bodies().is_some(), "Vorschau");
        assert!(d.ready(s), "unverändert geht OK");
        assert!(d.take_click(s, row(s, a)));
        assert!(d.take_click(s, row(s, c)));
        at(point_at(s, d).unwrap(), DVec3::ZERO);
        d.set_active(ScaleSlot::Point);
        assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
        d.set_type(ScaleType::NonUniform);
        assert!(!d.ready(s), "alle Faktoren sind 1");
        d.set_text(MassstabX, "3");
    });
    confirm(&mut w).unwrap();
    assert_eq!(undo_len(&w), steps + 1);
    let s = st(&mut w);
    assert!(s.edit_marker.is_none() && s.document.marker() == end);
    assert!(s.move_preview.is_none() && s.construct_editing.is_none());
    let FeatureKind::ScaleBodies(scale) = s.document.feature(m).unwrap().kind.clone() else {
        panic!();
    };
    assert_eq!(scale.bodies, [b, c]);
    assert_eq!(scale.factors, ScaleFactors::Axes(v(3.0, 1.0, 1.0)));
    for f in s.document.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    at(extent(s, body(on_b, 0)).1, v(220.0, 30.0, 20.0));
    at(extent(s, body(on_a, 0)).1, v(40.0, 30.0, 20.0));
    at(extent(s, body(on_c, 0)).0, v(400.0, 0.0, 0.0));
    assert_eq!(input(&mut w, on_a), a);
    assert_eq!(input(&mut w, on_b), body(m, 0));
    assert_eq!(input(&mut w, on_c), body(m, 1));
    // Rückgängig bringt alles auf einmal zurück.
    w.active_tab_mut().undo().unwrap();
    assert_eq!(input(&mut w, on_a), body(m, 0));
    assert_eq!(input(&mut w, on_c), c);
}

/// Unverändert übernommen oder abgebrochen bleibt nichts zurück, auch nicht bei Faktor 1.
#[test]
fn an_unchanged_or_cancelled_edit_leaves_nothing() {
    for factors in [
        ScaleFactors::Uniform(1.0),
        ScaleFactors::Axes(v(1.0 / 3.0, 2.0, 1.0)),
    ] {
        for cancel in [false, true] {
            let (mut w, [a, b, _]) = boxes();
            let m = add_scale(&mut w, &[a], factors);
            fillet(&mut w, body(m, 0));
            let (before, steps) = (st(&mut w).snapshot(), undo_len(&w));
            open(&mut w, m);
            if cancel {
                with(&mut w, |d, s| {
                    d.take_click(s, row(s, b));
                    d.set_type(ScaleType::NonUniform);
                    d.set_text(MassstabZ, "7");
                    let _ = d.sync(s);
                });
                w.active_tab_mut().close_construct_dialog();
                w.observe_history(false);
            } else {
                confirm(&mut w).unwrap();
            }
            let what = format!("{factors:?}, Abbrechen {cancel}");
            assert!(st(&mut w).snapshot().same_content(&before), "{what}");
            assert_eq!(undo_len(&w), steps, "{what}");
            let s = st(&mut w);
            assert!(
                s.edit_marker.is_none() && s.move_preview.is_none(),
                "{what}"
            );
            assert!(s.scale_dialog.is_none() && s.plane_pick.is_none(), "{what}");
        }
    }
}

/// Lehnt die Rechnung die Änderung ab, bleiben Dokument und Fenster; danach geht es noch einmal.
#[test]
fn a_refused_edit_can_be_tried_again() {
    let (mut w, [a, ..]) = boxes();
    let m = add_scale(&mut w, &[a], ScaleFactors::Uniform(2.0));
    open(&mut w, m);
    let before = st(&mut w).document.feature(m).unwrap().kind.clone();
    with(&mut w, |d, _| d.set_text(Massstab, "1e12"));
    let error = confirm(&mut w).unwrap_err();
    assert!(error.contains("skalieren"), "{error}");
    assert_eq!(st(&mut w).document.feature(m).unwrap().kind, before);
    with(&mut w, |d, _| d.set_text(Massstab, "3"));
    confirm(&mut w).unwrap();
    at(extent(st(&mut w), body(m, 0)).1, v(120.0, 90.0, 60.0));
}

/// Verlorene Körper und Punkte nennt das Fenster; spätere Geometrie geht nicht als Punkt.
#[test]
fn lost_and_later_geometry_is_named() {
    let (mut w, [a, b, _]) = boxes();
    let s = st(&mut w);
    let mut d = dialog(s, &[a]);
    d.set_active(ScaleSlot::Point);
    d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0)));
    d.set_text(Massstab, "2");
    let m = d.ok(s).unwrap()[0].feature;
    w.observe_history(false);
    let s = st(&mut w);
    let kind = point_at_ref(PointRef::Origin);
    let late = s.document.add_feature("Punkt 1", kind).unwrap();
    s.document.set_suppressed(b.feature, true).unwrap();
    settled(&mut w);
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert_eq!(d.active(), ScaleSlot::Point, "wartet auf die neue Wahl");
        let error = d.preview(s).unwrap_err().text();
        assert!(error.contains(&tr!("move-slot-point")), "{error}");
        assert!(!d.ready(s));
        let _ = d.sync(s);
        assert!(!d.take_click(s, PlaneClick::View(Pick::Point(late))));
        assert_eq!(d.error(), Some(tr!("scale-later-geometry")));
        assert!(d.take_point(s, PointRef::Origin));
        assert!(d.ready(s));
    });
    confirm(&mut w).unwrap();
    let f = st(&mut w).document.feature(m).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert_eq!(f.formulas(), &Formulas::new());
}

// ---- Griffe und Ansicht -----------------------------------------------------------------------

const SCREEN: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(1200.0, 900.0),
};

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Ansicht mit offenem Fenster; das Modell steht links neben ihm.
struct View {
    ctx: egui::Context,
    w: Workspace,
    time: f64,
    /// Texte des letzten Bilds.
    seen: Vec<common::Seen>,
}

impl View {
    fn new(mut w: Workspace, chosen: &[BodyRef]) -> View {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let s = st(&mut w);
        s.set_camera_mode(CameraMode::Perspective);
        *s.camera_mut() =
            OrbitCamera::from_yaw_pitch(glam::Vec3::new(150.0, 110.0, 0.0), 420.0, -0.8, 0.5);
        s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
        s.scale_dialog = Some(dialog(s, chosen));
        let mut r = View {
            ctx,
            w,
            time: 0.0,
            seen: Vec::new(),
        };
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }

    fn s(&mut self) -> &mut AppState {
        st(&mut self.w)
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let s = st(&mut self.w);
        let out = self.ctx.run_ui(raw, |ui| {
            viewport::show_in(ui, s, None);
            if let Some(mut d) = s.scale_dialog.take()
                && d.show(ui.ctx(), s)
            {
                s.scale_dialog = Some(d);
            }
        });
        self.seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }

    /// Parallelprojektion mit Blick entlang der Raumdiagonale aus der Richtung `side`·(1, 1, 1),
    /// um `off` (Bogenmaß) davon weg gekippt. Der Ursprung steht links neben dem Fenster.
    fn look_from_corner(&mut self, side: f32, off: f32) {
        let from = glam::Vec3::splat(side).normalize();
        let at =
            |yaw: f32, pitch: f32| OrbitCamera::from_yaw_pitch(glam::Vec3::ZERO, 420.0, yaw, pitch);
        let tilt = from.z.abs().asin();
        let turns = (0..8).map(|k| k as f32 * std::f32::consts::FRAC_PI_4);
        let all = turns.flat_map(|yaw| [(yaw, tilt), (yaw, -tilt)]);
        let along = |&(yaw, pitch): &(f32, f32)| at(yaw, pitch).view_dir().dot(-from);
        let (yaw, pitch) = all.max_by(|a, b| along(a).total_cmp(&along(b))).unwrap();
        assert!(along(&(yaw, pitch)) > 0.9999);
        let mut camera = at(yaw, pitch - off * pitch.signum());
        camera.target = camera.rotation() * glam::Vec3::X * 170.0;
        camera.set_viewport(SCREEN.width(), SCREEN.height());
        let s = self.s();
        s.set_camera_mode(CameraMode::Orthographic);
        *s.camera_mut() = camera;
        self.frame(vec![]);
        self.frame(vec![]);
    }

    /// Zeigt der eine Pfeil entlang (1, 1, 1)?
    fn main_diagonal(&mut self) -> bool {
        let (foot, tip) = self.arrow(Massstab).expect("Pfeil");
        let along = self.px(DVec3::splat(20.0)) - foot;
        along.length() > 1.0 && along.normalized().dot((tip - foot).normalized()) > 0.999
    }

    fn edit(&mut self, change: impl FnOnce(&mut ScaleDialog, &mut AppState)) {
        with(&mut self.w, change);
        self.frame(vec![]);
    }

    fn rect(&mut self) -> Rect {
        self.s().panes().active().rect
    }

    fn px(&mut self, p: DVec3) -> Pos2 {
        let rect = self.rect();
        let size = glam::Vec2::new(rect.width(), rect.height());
        let c = self.s().camera().project(p.as_vec3(), size);
        let c = c.expect("im Bild");
        rect.min + vec2(c.x, c.y)
    }

    /// Fuß und Spitze des Pfeils `key`.
    fn arrow(&mut self, key: FieldKey) -> Option<(Pos2, Pos2)> {
        let rect = self.rect();
        let s = self.s();
        let tip = grip_point(s, rect, key)?;
        let foot = point_at(s, s.scale_dialog.as_ref()?)?;
        Some((self.px(foot), tip))
    }

    fn press(&mut self, p: Pos2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }

    fn click(&mut self, p: Pos2) {
        self.press(p);
        self.release(p);
    }

    /// Fasst den Pfeil `key` in der Mitte und zieht ihn um `by` Pfeillängen; die Taste bleibt
    /// unten.
    fn pull(&mut self, key: FieldKey, by: f32) -> Pos2 {
        let (a, b) = self.arrow(key).expect("Pfeil");
        let start = a + (b - a) * 0.6;
        self.press(start);
        let end = start + (b - a) * by;
        self.move_to(end);
        end
    }

    fn drag(&mut self, key: FieldKey, by: f32) {
        let end = self.pull(key, by);
        self.release(end);
    }

    fn text(&mut self, key: FieldKey) -> String {
        with(&mut self.w, |d, _| d.text(key))
    }

    fn number(&mut self, key: FieldKey) -> f64 {
        self.text(key).replace(',', ".").parse().expect("Zahl")
    }

    fn d(&mut self) -> &ScaleDialog {
        self.s().scale_dialog.as_ref().expect("Fenster")
    }
}

/// O21: ein Pfeil bei „Einheitlich“, drei entlang der Weltachsen bei „Nicht einheitlich“.
#[test]
fn one_arrow_or_three() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[]);
    let shown = |r: &mut View| {
        let keys = [Massstab, MassstabX, MassstabY, MassstabZ];
        keys.map(|k| r.arrow(k).is_some())
    };
    assert_eq!(shown(&mut r), [false; 4], "ohne Punkt keiner");
    r.edit(|d, s| {
        d.take_click(s, row(s, a));
        d.take_point(s, PointRef::Origin);
    });
    assert_eq!(shown(&mut r), [true, false, false, false]);
    r.edit(|d, _| d.set_type(ScaleType::NonUniform));
    assert_eq!(shown(&mut r), [false, true, true, true]);
    for (key, dir) in AXES.into_iter().zip([DVec3::X, DVec3::Y, DVec3::Z]) {
        let (foot, tip) = r.arrow(key).unwrap();
        let along = r.px(dir * 5.0) - foot;
        let turn = along.normalized().dot((tip - foot).normalized());
        assert!(turn > 0.999, "{key:?}: {turn}");
    }
}

/// Auch genau über Eck ist der eine Pfeil zu sehen und zu ziehen; eine Pfeillänge zählt wie sonst
/// 1.
#[test]
fn the_uniform_arrow_works_in_the_corner_views() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.edit(|d, s| assert!(d.take_point(s, PointRef::Origin)));
    for side in [1.0, -1.0] {
        r.look_from_corner(side, 0.0);
        r.edit(|d, _| d.set_text(Massstab, "1"));
        let (foot, tip) = r.arrow(Massstab).expect("Pfeil");
        assert!(foot.distance(tip) > 60.0, "{side}: {foot} bis {tip}");
        r.drag(Massstab, 0.5);
        let f = r.number(Massstab);
        assert!((f - 1.5).abs() < 0.05, "{side}: {f}");
    }
}

/// Der eine Pfeil folgt (1, 1, 1), solange sie deutlich quer zum Blick steht. An der Grenze springt
/// er nicht hin und her: Zurück kommt er erst ein gutes Stück später.
#[test]
fn the_uniform_arrow_does_not_flicker() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.edit(|d, s| assert!(d.take_point(s, PointRef::Origin)));
    r.look_from_corner(1.0, 0.0);
    let steps: Vec<f32> = (0..=40).map(|i| i as f32 * 0.02).collect();
    let mut change = |order: &mut dyn Iterator<Item = &f32>, end: bool| {
        let mut at = None;
        for off in order {
            r.look_from_corner(1.0, *off);
            let main = r.main_diagonal();
            assert!(at.is_none() || main == end, "{off}: zweiter Wechsel");
            if main == end && at.is_none() {
                at = Some(*off);
            }
        }
        at.expect("Wechsel")
    };
    let there = change(&mut steps.iter(), true);
    let back = change(&mut steps.iter().rev(), false);
    assert!(there > 0.2 && back > 0.2, "{there} und {back}");
    assert!(there - back > 0.1, "{there} und {back}");
}

/// Dreht sich die Ansicht im Zug, bleibt der gefasste Pfeil; erst danach wählt er neu.
#[test]
fn the_uniform_arrow_stays_during_a_drag() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.edit(|d, s| assert!(d.take_point(s, PointRef::Origin)));
    r.look_from_corner(1.0, 0.0);
    let end = r.pull(Massstab, 0.3);
    r.look_from_corner(1.0, 0.8);
    assert!(!r.main_diagonal(), "im Zug");
    r.release(end);
    r.frame(vec![]);
    assert!(r.main_diagonal(), "nach dem Zug");
}

/// Dicht am Punkt gehört der Klick schon dem Pfeil: Er nimmt den Körper dahinter nicht heraus.
#[test]
fn a_click_close_to_the_foot_keeps_the_body() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    for (kind, keys) in [
        (ScaleType::Uniform, &[Massstab][..]),
        (ScaleType::NonUniform, &AXES[..]),
    ] {
        r.edit(|d, _| d.set_type(kind));
        for key in keys {
            let (foot, tip) = r.arrow(*key).unwrap();
            for px in [3.0, 9.0] {
                r.click(foot + (tip - foot).normalized() * px);
                assert_eq!(r.d().bodies(), [a], "{key:?} bei {px}");
                assert_eq!(r.text(*key), "1,00", "{key:?} bei {px}");
            }
        }
    }
}

/// Beim Faktor 1 sagt das graue „OK“ unter dem Zeiger, warum es nicht geht.
#[test]
fn the_locked_ok_names_the_factor_one() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    let mut hint = |text: &str| {
        r.edit(|d, _| d.set_text(Massstab, text));
        let ok = tr!("common-ok");
        let button = r.seen.iter().find(|s| s.text == ok).expect("OK").rect;
        for _ in 0..4 {
            r.time += 1.0;
            r.move_to(button.center());
        }
        let hint = r.seen.iter().any(|s| s.text == tr!("scale-factor-one"));
        r.move_to(Pos2::ZERO);
        hint
    };
    assert!(hint("1"));
    assert!(!hint("2"));
    assert!(!hint("0"), "das steht schon am Feld");
}

/// O21: Der gezogene Wert rastet nicht; er steht mit höchstens drei Nachkommastellen da.
#[test]
fn dragging_does_not_snap() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    let mut seen = Vec::new();
    for by in [0.31, 0.347, 0.383, 0.42] {
        r.edit(|d, _| d.set_text(Massstab, "1"));
        r.drag(Massstab, by);
        let f = r.number(Massstab);
        assert!(f > 1.2 && f < 1.6, "{by}: {f}");
        let text = r.text(Massstab);
        let decimals = text.split(',').nth(1).map_or(0, str::len);
        assert!((2..=3).contains(&decimals), "{text}");
        seen.push(f);
    }
    assert!(seen.windows(2).all(|p| p[0] < p[1]), "{seen:?}");
    let rests = seen.iter().map(|f| (f * 1000.0).round() as i64 % 50);
    assert!(rests.clone().any(|r| r != 0), "{seen:?}");
    // Der nächste Zug zählt vom erreichten Faktor weiter.
    let before = r.number(Massstab);
    r.drag(Massstab, 0.5);
    let gained = r.number(Massstab) - before;
    assert!((gained - 0.5).abs() < 0.1, "{gained}");
}

/// Nur der gezogene Faktor ändert sich, die Vorschau folgt im Zug, und der Zug zurück über den
/// Punkt hinaus macht ihn nie 0 oder negativ.
#[test]
fn a_drag_changes_its_own_factor_and_stays_positive() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.edit(|d, _| {
        d.set_type(ScaleType::NonUniform);
        d.set_text(MassstabX, "2");
        d.set_text(MassstabZ, "1/2");
    });
    r.pull(MassstabZ, 1.0);
    let z = r.number(MassstabZ);
    assert!((z - 1.5).abs() < 0.15, "die Formel ist fort: {z}");
    assert_eq!(
        (r.text(MassstabX), r.text(MassstabY)),
        ("2".into(), "1,00".into())
    );
    let m = r.s().move_preview.as_ref().expect("Vorschau im Zug").matrix;
    assert!((m.z_axis.z - z).abs() < 1e-9);
    let (a, b) = r.arrow(MassstabZ).unwrap();
    r.move_to(a - (b - a) * 4.0);
    assert_eq!(r.number(MassstabZ), 0.001);
    r.release(a);
    r.drag(MassstabZ, 1.0);
    assert!(r.number(MassstabZ) > 0.8, "kommt wieder heraus");
}

/// Ein bloßer Klick auf den Pfeil lässt den Wert und seine Formel; Esc nimmt nur den Zug zurück.
#[test]
fn a_click_or_escape_keeps_the_formula() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[a]);
    r.edit(|d, _| d.set_text(Massstab, "1+1"));
    let (foot, tip) = r.arrow(Massstab).unwrap();
    r.click(foot + (tip - foot) * 0.6);
    assert_eq!(r.text(Massstab), "1+1");
    let chosen = r.d().bodies().to_vec();
    assert_eq!(chosen, [a], "der Klick gehört dem Pfeil");
    let end = r.pull(Massstab, 0.5);
    assert_ne!(r.text(Massstab), "1+1");
    r.frame(vec![key(Key::Escape)]);
    r.release(end);
    assert_eq!(r.text(Massstab), "1+1");
    assert!((r.s().move_preview.as_ref().unwrap().matrix.x_axis.x - 2.0).abs() < 1e-9);
    r.frame(vec![key(Key::Escape)]);
    assert!(r.s().scale_dialog.is_none(), "das nächste Esc schließt");
    assert!(r.s().move_preview.is_none() && r.s().snap_pick.is_none());
}

/// Klicks in der Ansicht: der Körper an der getroffenen Stelle, dann der Punkt an einer Ecke mit
/// gezeigten Fangpunkten.
#[test]
fn clicks_in_the_view_fill_the_fields() {
    let (w, [a, ..]) = boxes();
    let mut r = View::new(w, &[]);
    let p = r.px(v(36.0, 3.0, 20.0));
    r.click(p);
    assert_eq!(r.d().bodies(), [a]);
    let s = r.s();
    at(
        point_at(s, s.scale_dialog.as_ref().unwrap()).unwrap(),
        v(40.0, 0.0, 20.0),
    );
    r.edit(|d, _| d.set_active(ScaleSlot::Point));
    // Über der Fläche stehen ihre Ecken da, hervorgehoben ist keine.
    let p = r.px(v(120.0, 15.0, 20.0));
    r.move_to(p);
    r.frame(vec![]);
    let marks = r.s().snap_pick.clone().expect("Fangpunkte");
    assert_eq!((marks.hits.len(), marks.hover), (4, None));
    r.click(p);
    assert_eq!(r.d().error(), Some(tr!("scale-error-pick")));
    let p = r.px(v(100.0, 0.0, 20.0)) + vec2(3.0, 1.0);
    r.move_to(p);
    r.frame(vec![]);
    let marks = r.s().snap_pick.clone().expect("Fangpunkte");
    at(marks.hover.expect("hervorgehoben").pos, v(100.0, 0.0, 20.0));
    r.click(p);
    let s = r.s();
    let d = s.scale_dialog.as_ref().unwrap();
    at(point_at(s, d).unwrap(), v(100.0, 0.0, 20.0));
    assert_eq!(
        (d.bodies(), d.active(), d.error()),
        (&[a][..], ScaleSlot::Bodies, None)
    );
}

// ---- In der App -------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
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

    fn st(&mut self) -> &mut AppState {
        st(self.app.ws_mut())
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

    fn click(&mut self, pos: Pos2, button: PointerButton) {
        self.time += 1.0;
        let ev = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle();
    }

    fn click_text(&mut self, text: &str) {
        let seen = self.settle();
        let at = seen.iter().rfind(|s| s.text == text);
        let at = at.unwrap_or_else(|| panic!("„{text}“: {}", common::join(&seen)));
        self.click(at.rect.center(), PointerButton::Primary);
    }

    /// Stelle in der Browserzeile `name`, neben dem Auge.
    fn row(&mut self, name: &str) -> Pos2 {
        self.settle();
        let rows = browser::eye_rects(&self.ctx);
        let row = rows.iter().find(|(n, _)| n == name);
        let (_, eye) = row.unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"));
        eye.center() + vec2(80.0, 0.0)
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k)]);
        self.settle();
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.settle();
    }

    fn undo_len(&mut self) -> usize {
        undo_len(self.app.ws_mut())
    }

    fn assert_released(&mut self, way: &str) {
        let s = self.st();
        assert!(s.scale_dialog.is_none(), "{way}: Fenster");
        assert!(s.move_preview.is_none(), "{way}: Vorschau");
        assert!(s.plane_pick.is_none(), "{way}: Wahlmodus");
        assert!(s.snap_pick.is_none(), "{way}: Fangpunkte");
    }
}

/// Menü, Befehlsbox, Rechtsklick im Browser (für alle gewählten Körper) und Doppelklick auf den
/// Schritt; eine Taste gibt es ab Werk nicht.
#[test]
fn every_way_opens_the_window() {
    let (w, [a, b, _]) = boxes();
    let mut rig = Rig::new(w);
    let label = Action::Scale.label();
    assert_eq!(label, "Maßstab");
    let hits = command_box::search(&label, Area::Model, rig.app.ws_mut());
    let hit = hits
        .into_iter()
        .find(|h| h.action == HitAction::App(Action::Scale))
        .expect("in der Befehlsbox");
    assert_eq!(hit.enabled, Ok(()));
    let _ = command_box::run_hit(rig.app.ws_mut(), &hit.action);
    rig.settle();
    assert!(rig.st().scale_dialog.is_some(), "Befehlsbox");
    assert_eq!(rig.st().running_window_key(), Some("scale_bodies"));
    rig.press(Key::Escape);
    rig.assert_released("Esc");

    rig.click_text(&tr!("menu-edit"));
    rig.click_text(&tr!("menu-scale"));
    assert!(rig.st().scale_dialog.is_some(), "Menü");
    rig.press(Key::Escape);

    let chosen = [a, b].map(|r| index(rig.st(), r)).to_vec();
    rig.st().set_body_selection(chosen);
    let row = rig.row("B");
    rig.click(row, PointerButton::Secondary);
    rig.click_text(&tr!("menu-scale"));
    let d = rig.st().scale_dialog.as_ref().expect("Rechtsklick");
    assert_eq!(d.bodies(), [a, b]);
    // Ein Klick auf eine Zeile nimmt den Körper heraus, Enter übernimmt.
    let row = rig.row("B");
    rig.click(row, PointerButton::Primary);
    let s = rig.st();
    let mut d = s.scale_dialog.take().expect("Fenster");
    assert_eq!(d.bodies(), [a]);
    d.set_text(Massstab, "2");
    s.scale_dialog = Some(d);
    let steps = rig.undo_len();
    rig.press(Key::Enter);
    rig.assert_released("Enter");
    assert_eq!(rig.undo_len(), steps + 1);
    let step = rig.st().document.features().last().unwrap().id;

    // „Letzten Befehl wiederholen“ merkt sich das Fenster.
    rig.run(Action::RepeatLast);
    let d = rig.st().scale_dialog.as_ref().expect("Wiederholen");
    assert_eq!(d.editing(), None);
    rig.press(Key::Escape);

    browser::open_editor(rig.st(), step);
    rig.settle();
    let d = rig.st().scale_dialog.as_ref().expect("Doppelklick");
    assert_eq!(d.editing(), Some(step));
    rig.press(Key::Escape);
    rig.assert_released("Bearbeiten");
    assert!(rig.st().edit_marker.is_none());
}

/// Ein Konstruktionspunkt und der Ursprung eines BKS lassen sich im Browser wählen.
#[test]
fn browser_rows_fill_the_point() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    let kind = point_at_ref(PointRef::Origin);
    let point = s.document.add_feature("Punkt 1", kind).unwrap();
    let ucs = FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin)));
    let ucs = s.document.add_feature("BKS 1", ucs).unwrap();
    s.tree_ucs_open.insert(ucs);
    settled(&mut w);
    let mut rig = Rig::new(w);
    let chosen = vec![index(rig.st(), a)];
    rig.st().set_body_selection(chosen);
    rig.run(Action::Scale);
    for (name, want) in [
        ("Punkt 1".to_string(), PointRef::Construction(point)),
        (browser::ucs_part_name(UcsPart::Origin), PointRef::Ucs(ucs)),
    ] {
        with(rig.app.ws_mut(), |d, _| d.set_active(ScaleSlot::Point));
        let row = rig.row(&name);
        rig.click(row, PointerButton::Primary);
        let d = rig.st().scale_dialog.as_ref().expect("Fenster");
        assert_eq!(d.point(), Some(&want), "{name}");
        assert_eq!(d.bodies(), [a]);
    }
    // Eine Körperzeile ist kein Punkt: Das Fenster sagt es, die Auswahl bleibt.
    with(rig.app.ws_mut(), |d, _| d.set_active(ScaleSlot::Point));
    let row = rig.row("B");
    rig.click(row, PointerButton::Primary);
    let d = rig.st().scale_dialog.as_ref().expect("Fenster");
    assert_eq!(
        (d.bodies(), d.error()),
        (&[a][..], Some(tr!("scale-error-pick")))
    );
}

/// Die Meldung zu einem Feld steht im Fenster, „OK“ bleibt gesperrt.
#[test]
fn the_window_shows_the_reason() {
    let (w, [a, ..]) = boxes();
    let mut rig = Rig::new(w);
    let chosen = vec![index(rig.st(), a)];
    rig.st().set_body_selection(chosen);
    rig.run(Action::Scale);
    let seen = rig.settle();
    let texts = [
        tr!("scale-slot-bodies"),
        tr!("move-slot-point"),
        tr!("scale-type"),
        tr!("scale-type-uniform"),
        tr!("scale-field-factor"),
    ];
    let wanted: Vec<&str> = texts.iter().map(String::as_str).collect();
    common::assert_has("Fenster", &seen, &wanted);
    with(rig.app.ws_mut(), |d, _| d.set_text(Massstab, "-1"));
    let seen = rig.settle();
    let field = tr!("scale-field-factor");
    let want = tr!("feature-value-scale-positive", field = field, value = "-1");
    let shown = seen.iter().filter(|s| s.text == want).count();
    assert_eq!(shown, 1, "{}", common::join(&seen));
    rig.press(Key::Enter);
    assert!(rig.st().scale_dialog.is_some(), "OK ist gesperrt");
}
