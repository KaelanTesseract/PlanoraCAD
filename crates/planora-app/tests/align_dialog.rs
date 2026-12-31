//! Fenster „Ausrichten“ (TP 9 E2, Messung O14 bis O18, Festlegungen F4, F8, F9): was ein Klick
//! wählt, die Felder „Von“ und „Nach“, Vorschau ohne Neuberechnung, OK als ein Rückgängig-Schritt,
//! Abbrechen ohne Spur und das Bearbeiten eines fertigen Schritts.

mod common;

use std::sync::Arc;

use common::Seen;
use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::align_dialog::{ALIGN_CATCH_PX, AlignDialog, AlignSlot, align_pick};
use planora_app::app::PlanoraApp;
use planora_app::browser;
use planora_app::command_box::{self, HitAction};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::history_bar;
use planora_app::icons::FeatureIcon;
use planora_app::keymap::{Action, Area};
use planora_app::move_dialog::MoveDialog;
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::AppState;
use planora_app::theme;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_exchange::ExchangeMesh;
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef, StdAxis};
use planora_feature::points::PointDef;
use planora_feature::{
    AlignRef, AxisDef, BodyMove, BodyRef, FaceAt, FeatureId, FeatureKind, FeatureStatus, FieldKey,
    Formulas, Motion, ProfileSel, SketchFeature, SketchPlane, SnapRef, Space, StandardPlane,
    UcsFeature, UcsPart, recompute_runs,
};
use planora_i18n::{english, tr, with_lang};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;
use planora_render::{EdgeRef, FaceRef, OrbitCamera, Pick};
use planora_sketch::model::{CurveId, Sketch};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn settled(w: &mut Workspace) {
    st(w).refresh();
    w.observe_history(false);
}

/// Quader „A“ (0–40, 0–30, 0–20) und „B“ (100–110, 0–20, 0–30), schräg von oben gesehen.
fn boxes() -> (Workspace, [BodyRef; 2]) {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let parts = [
        ("A", v(0.0, 0.0, 0.0), v(40.0, 30.0, 20.0)),
        ("B", v(100.0, 0.0, 0.0), v(10.0, 20.0, 30.0)),
    ];
    let bodies = parts.map(|(name, origin, size)| {
        let kind = FeatureKind::Box { size, origin };
        body(s.document.add_feature(name, kind).unwrap())
    });
    settled(&mut w);
    look(st(&mut w));
    (w, bodies)
}

fn look(s: &mut AppState) {
    *s.camera_mut() =
        OrbitCamera::from_yaw_pitch(glam::Vec3::new(55.0, 15.0, 10.0), 200.0, -0.9, 0.7);
    s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
}

const SCREEN: Rect = Rect {
    min: Pos2::new(0.0, 0.0),
    max: Pos2::new(1200.0, 900.0),
};

/// Bildpunkt der Stelle `p` im Rechteck `rect`.
fn px(s: &AppState, rect: Rect, p: DVec3) -> Pos2 {
    let size = glam::Vec2::new(rect.width(), rect.height());
    let c = s.camera().project(p.as_vec3(), size).expect("im Bild");
    rect.min + vec2(c.x, c.y)
}

/// Bildpunkt `away` Pixel neben `p` in Richtung `to`.
fn beside(s: &AppState, rect: Rect, p: DVec3, to: DVec3, away: f32) -> Pos2 {
    let (a, b) = (px(s, rect, p), px(s, rect, to));
    a + (b - a).normalized() * away
}

fn index(s: &AppState, r: BodyRef) -> usize {
    s.body_index(r).expect("Körper")
}

/// Die ebene Fläche des Körpers `r` mit der Normalen `n`.
fn face(s: &AppState, r: BodyRef, n: DVec3) -> PlaneClick {
    let body = index(s, r);
    let solid = &s.bodies[body].solid;
    let of = |f| planora_sketch::plane_of_face(solid, f);
    let found = solid.faces.iter().map(|(id, _)| id);
    let face = found
        .into_iter()
        .find(|f| of(*f).is_some_and(|p| p.z.distance(n) < 1e-9))
        .expect("Fläche");
    PlaneClick::View(Pick::Face(FaceRef { body, face }))
}

/// Klick auf die Ecke des Körpers `r` bei `p`.
fn corner(s: &AppState, r: BodyRef, p: DVec3) -> PlaneClick {
    let body = index(s, r);
    let solid = &s.bodies[body].solid;
    let (edge, end) = solid
        .edges
        .iter()
        .find_map(|(id, e)| {
            let at = |v| solid.vertices[v].point.distance(p) < 1e-9;
            at(e.start)
                .then_some((id, false))
                .or(at(e.end).then_some((id, true)))
        })
        .expect("Ecke");
    PlaneClick::View(Pick::Vertex { body, edge, end })
}

/// Klick auf eine Kante des Körpers `r` durch `p` (Kantenmitte).
fn edge(s: &AppState, r: BodyRef, mid: DVec3) -> PlaneClick {
    let body = index(s, r);
    let solid = &s.bodies[body].solid;
    let (edge, _) = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let m = (solid.vertices[e.start].point + solid.vertices[e.end].point) * 0.5;
            m.distance(mid) < 1e-9
        })
        .expect("Kante");
    let e = planora_render::EdgeRef { body, edge };
    PlaneClick::View(Pick::Edge(e))
}

fn low(s: &AppState, r: BodyRef) -> DVec3 {
    s.body_extent(index(s, r)).unwrap().min
}

fn at(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} statt {b}");
}

fn undo_len(w: &mut Workspace) -> usize {
    w.observe_history(false);
    w.active_tab().history().undo_len()
}

/// Ecke (100, 0, 0) von B auf Ecke (40, 30, 20) von A: B wandert um (−60, 30, 20).
fn picked(s: &AppState, [a, b]: [BodyRef; 2]) -> AlignDialog {
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    assert!(d.take_click(s, corner(s, a, v(40.0, 30.0, 20.0))));
    d
}

// ---- Was der Klick wählt (F9) -----------------------------------------------------------------

#[test]
fn corner_before_edge_before_snap_before_face() {
    let (mut w, [a, _]) = boxes();
    let s = st(&mut w);
    let pick = |p: Pos2| align_pick(s, SCREEN, p).expect("Treffer");
    let near = ALIGN_CATCH_PX - 1.0;
    let (top, front) = (v(20.0, 15.0, 20.0), v(40.0, 0.0, 20.0));
    // Ecke, auch neben ihr auf der Kante.
    let along = beside(s, SCREEN, front, v(0.0, 0.0, 20.0), near);
    let (of, at) = pick(along);
    assert_eq!(of, a);
    assert!(matches!(at, AlignRef::Point(_)), "{at:?}");
    // Kantenmitte: Die Kante geht vor ihrem Fangpunkt, 7 Pixel daneben liegt sie noch.
    let mid = v(20.0, 0.0, 20.0);
    for p in [px(s, SCREEN, mid), beside(s, SCREEN, mid, top, near)] {
        let (of, at) = pick(p);
        assert_eq!(of, a);
        assert!(matches!(at, AlignRef::Edge(_)), "{at:?}");
    }
    // Flächenmitte: der Fangpunkt, weiter weg die Fläche.
    let (_, at) = pick(beside(s, SCREEN, top, front, near));
    assert!(
        matches!(
            at,
            AlignRef::Snap(SnapRef::Face {
                at: FaceAt::Center,
                ..
            })
        ),
        "{at:?}"
    );
    let (_, at) = pick(beside(s, SCREEN, top, front, ALIGN_CATCH_PX + 1.0));
    assert!(matches!(at, AlignRef::Face(_)), "{at:?}");
    // Neben den Körpern liegt nichts.
    assert_eq!(align_pick(s, SCREEN, Pos2::new(3.0, 3.0)), None);
}

#[test]
fn a_corner_is_stored_as_a_point() {
    let (mut w, [a, _]) = boxes();
    let s = st(&mut w);
    for p in [v(40.0, 0.0, 20.0), v(0.0, 0.0, 20.0), v(40.0, 30.0, 20.0)] {
        let (of, at) = align_pick(s, SCREEN, px(s, SCREEN, p)).unwrap();
        assert_eq!(of, a);
        assert!(
            matches!(at, AlignRef::Point(PointRef::EdgeEnd { .. })),
            "{at:?}"
        );
    }
}

/// Eine runde Kante zählt überall als Kreis, auch an ihrer Naht: Dort ist keine Ecke.
#[test]
fn a_round_edge_is_a_circle_even_at_its_seam() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let kind = FeatureKind::Cylinder {
        radius: 20.0,
        height: 30.0,
        origin: v(55.0, 15.0, 0.0),
    };
    s.document.add_feature("Z", kind).unwrap();
    s.refresh();
    look(s);
    let mut edges = 0;
    for k in 0..36 {
        let (sin, cos) = (f64::from(k) * 10.0).to_radians().sin_cos();
        let p = v(55.0 + 20.0 * cos, 15.0 + 20.0 * sin, 30.0);
        let (_, at) = align_pick(s, SCREEN, px(s, SCREEN, p)).unwrap();
        assert!(matches!(at, AlignRef::Edge(_)), "{k}: {at:?}");
        edges += 1;
    }
    assert_eq!(edges, 36);
}

/// „Nach“ nimmt auch den Ursprung und Punkte ohne Körper; „Von“ nicht.
#[test]
fn only_the_target_may_lie_off_a_body() {
    let (mut w, [_, b]) = boxes();
    let s = st(&mut w);
    let mut d = AlignDialog::new(s);
    assert!(!d.take_origin(s));
    assert_eq!(d.error(), Some(tr!("align-error-from-no-body")));
    assert!(d.from().is_none());
    assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    assert!(d.take_origin(s));
    assert_eq!(d.to(), Some(&AlignRef::Point(PointRef::Origin)));
    at(d.preview(s).unwrap().w_axis.truncate(), v(-100.0, 0.0, 0.0));
}

/// Extrusion mit einer Freiformfläche (Spline) weit neben den Quadern.
fn freeform(s: &mut AppState) -> BodyRef {
    outline(s, |sk| {
        let p = [
            (0.0, 60.0),
            (20.0, 60.0),
            (20.0, 70.0),
            (10.0, 78.0),
            (0.0, 70.0),
        ];
        let p = p.map(|(x, y)| sk.add_point(x, y).unwrap());
        sk.add_line(p[0], p[1]).unwrap();
        sk.add_line(p[1], p[2]).unwrap();
        sk.add_spline(&p[2..5]).unwrap();
        sk.add_line(p[4], p[0]).unwrap();
    })
}

/// Körper aus dem einen Profil einer Skizze auf XY, 10 mm hoch.
fn outline(s: &mut AppState, draw: impl FnOnce(&mut Sketch)) -> BodyRef {
    let mut sk = Sketch::new(Frame::WORLD, "Umriss", Tolerance::default());
    draw(&mut sk);
    let sketch = add_sketch(s, sk);
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: 10.0,
        taper: 0.0,
        options: None,
    };
    let id = s.document.add_feature("Form", kind).unwrap();
    s.refresh();
    body(id)
}

/// Ovaler Zylinder, 10 hoch, Halbachsen 10 (X) und 5, Mitte des Bodens in `at`: ein ungleich
/// gestreckter Zylinder.
fn oval(s: &mut AppState, at: DVec3) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: at,
    };
    let round = s.document.add_feature("Rund", kind).unwrap();
    s.refresh();
    let kind = FeatureKind::ScaleBodies(planora_feature::BodyScale {
        bodies: vec![body(round)],
        point: PointRef::Origin,
        factors: planora_feature::ScaleFactors::Axes(DVec3::new(2.0, 1.0, 1.0)),
    });
    let id = s.document.add_feature("Oval", kind).unwrap();
    s.refresh();
    body(id)
}

/// Ring um die Achse durch `center` in Y, Halbmesser 20 und 5.
fn ring(s: &mut AppState, center: DVec2) -> BodyRef {
    let mut sk = Sketch::new(Frame::WORLD, "Ring", Tolerance::default());
    let mut p = |x, y| sk.add_point(center.x + x, center.y + y).unwrap();
    let (a, b, c) = (p(0.0, -10.0), p(0.0, 10.0), p(20.0, 0.0));
    let axis: CurveId = sk.add_line(a, b).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_circle(c, 5.0).unwrap();
    let sketch = add_sketch(s, sk);
    let kind = FeatureKind::Revolve {
        sketch,
        profiles: ProfileSel::Index(0),
        axis,
        options: None,
    };
    let id = s.document.add_feature("Ring", kind).unwrap();
    s.refresh();
    body(id)
}

fn add_sketch(s: &mut AppState, sk: Sketch) -> FeatureId {
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    s.document.add_feature("Umriss", kind).unwrap()
}

fn first_face(s: &AppState, r: BodyRef, want: impl Fn(&Surface) -> bool) -> Pick {
    let body = index(s, r);
    let mut faces = s.bodies[body].solid.faces.iter();
    let (face, _) = faces.find(|(_, f)| want(&f.surface)).expect("Fläche");
    Pick::Face(FaceRef { body, face })
}

#[test]
fn unsupported_picks_say_why() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let blob = freeform(s);
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    let round = first_face(s, blob, |f| matches!(f, Surface::Nurbs(_)));
    for (click, why) in [
        (PlaneClick::View(round), tr!("align-error-face-kind")),
        (
            PlaneClick::Standard(StandardPlane::XY),
            tr!("align-error-pick"),
        ),
        (
            PlaneClick::View(Pick::Body(index(s, a))),
            tr!("align-error-pick"),
        ),
    ] {
        assert!(!d.take_click(s, click));
        let said = d.error().unwrap();
        assert!(said.contains(&why), "{said}");
        assert!(d.to().is_none());
    }
}

// ---- Felder -----------------------------------------------------------------------------------

#[test]
fn the_first_pick_chooses_the_body() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let mut d = AlignDialog::new(s);
    assert_eq!((d.active(), d.bodies()), (AlignSlot::From, &[][..]));
    assert!(d.take_click(s, face(s, b, DVec3::Z)));
    assert_eq!((d.active(), d.bodies()), (AlignSlot::To, &[b][..]));
    assert!(!d.ready(s));
    let _ = d.sync(s);
    assert_eq!(s.selected_body_refs(), [b]);
    assert!(d.take_click(s, face(s, a, DVec3::Z)));
    assert!(d.ready(s));
    // Fläche auf Fläche: nur in die Höhe.
    at(d.preview(s).unwrap().w_axis.truncate(), v(0.0, 0.0, -10.0));
}

#[test]
fn the_target_must_be_another_body() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, face(s, b, DVec3::Z)));
    assert!(!d.take_click(s, face(s, b, DVec3::X)));
    assert_eq!(d.error(), Some(tr!("align-error-to-same-body")));
    assert!(d.to().is_none());
    assert_eq!(d.active(), AlignSlot::To);
    assert!(d.take_click(s, face(s, a, DVec3::X)));
    assert_eq!(d.error(), None);
}

/// Sind beide gewählt, ersetzt ein Klick das zuletzt aktive Feld. Liegt „Nach“ danach am
/// bewegten Körper, wird es geleert und wartet auf eine neue Wahl.
#[test]
fn a_further_click_replaces_the_active_field() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let mut d = picked(s, [a, b]);
    assert_eq!(d.active(), AlignSlot::To);
    let from = d.from().cloned();
    assert!(d.take_click(s, corner(s, a, v(0.0, 0.0, 0.0))));
    assert_eq!(d.from().cloned(), from);
    at(d.preview(s).unwrap().w_axis.truncate(), v(-100.0, 0.0, 0.0));
    d.activate(AlignSlot::From);
    assert!(d.take_click(s, corner(s, b, v(110.0, 0.0, 0.0))));
    assert_eq!(d.active(), AlignSlot::From);
    at(d.preview(s).unwrap().w_axis.truncate(), v(-110.0, 0.0, 0.0));
    assert!(d.take_click(s, corner(s, a, v(0.0, 0.0, 0.0))));
    assert_eq!((d.bodies(), d.to()), (&[a][..], None));
    assert_eq!(d.active(), AlignSlot::To);
    assert_eq!(d.error(), Some(tr!("align-to-cleared")));
}

#[test]
fn angle_button_only_for_point_and_snap_pairs() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let mut d = picked(s, [a, b]);
    assert!(d.angle_shown(s));
    d.turn();
    // −90° um Z: aus +X wird −Y.
    at(d.preview(s).unwrap().transform_vector3(DVec3::X), -DVec3::Y);
    for _ in 0..3 {
        d.turn();
    }
    at(d.preview(s).unwrap().transform_vector3(DVec3::X), DVec3::X);
    d.turn();
    // Zu einer Kante, einer Fläche: kein „Winkel“, und der alte zählt nicht mehr.
    for click in [edge(s, a, v(20.0, 0.0, 20.0)), face(s, a, DVec3::Z)] {
        assert!(d.take_click(s, click));
        assert!(!d.angle_shown(s));
        let Motion::Align { quarter_turns, .. } = d.motion().unwrap() else {
            panic!("Ausrichten");
        };
        assert_eq!(quarter_turns, 0);
    }
    // Fangpunkt auf Fangpunkt, über die Ansicht gewählt.
    let center = |p: DVec3| align_pick(s, SCREEN, px(s, SCREEN, p)).unwrap();
    let (from, to) = (center(v(105.0, 10.0, 30.0)), center(v(20.0, 15.0, 20.0)));
    let mut d = AlignDialog::new(s);
    assert!(d.take_pick(s, Some(from.0), from.1));
    assert!(d.take_pick(s, Some(to.0), to.1));
    assert!(d.angle_shown(s));
    // „Umkehren“ gibt es immer; es stellt den Körper auf den Kopf.
    d.toggle_flip();
    at(d.preview(s).unwrap().transform_vector3(DVec3::Z), -DVec3::Z);
}

/// Eine eindeutige Vorauswahl füllt „Von“; ein ganzer Körper oder mehreres nicht.
#[test]
fn a_single_selected_face_or_edge_fills_from() {
    let (mut w, [_, b]) = boxes();
    let s = st(&mut w);
    for click in [face(s, b, DVec3::Z), edge(s, b, v(105.0, 0.0, 30.0))] {
        let PlaneClick::View(pick) = click else {
            unreachable!()
        };
        s.set_selection(Some(pick));
        let d = AlignDialog::new(s);
        assert_eq!((d.bodies(), d.active()), (&[b][..], AlignSlot::To));
    }
    for bodies in [vec![1], vec![0, 1]] {
        s.set_body_selection(bodies);
        let d = AlignDialog::new(s);
        assert!(d.from().is_none() && d.bodies().is_empty());
        assert_eq!(d.error(), None);
    }
}

// ---- Vorschau und OK --------------------------------------------------------------------------

#[test]
fn the_preview_recomputes_nothing() {
    let (mut w, [a, b]) = boxes();
    let undo = undo_len(&mut w);
    let s = st(&mut w);
    let before = s.document.snapshot();
    let mut d = picked(s, [a, b]);
    let runs = recompute_runs();
    let first = d.sync(s).unwrap();
    assert_eq!(s.move_preview.as_ref().unwrap().bodies, [b]);
    d.toggle_flip();
    assert_ne!(d.sync(s).unwrap(), first);
    d.turn();
    let _ = d.sync(s).unwrap();
    assert_eq!(recompute_runs(), runs);
    assert!(s.document.snapshot().same_content(&before));
    AlignDialog::finish(s);
    assert!(s.move_preview.is_none() && s.plane_pick.is_none() && s.snap_pick.is_none());
    assert_eq!(undo_len(&mut w), undo);
}

#[test]
fn one_undo_and_the_name_ausrichten1() {
    let (mut w, [a, b]) = boxes();
    let undo = undo_len(&mut w);
    let s = st(&mut w);
    let mut d = picked(s, [a, b]);
    let shown = d.preview(s).unwrap();
    let done = d.ok(s).unwrap();
    AlignDialog::finish(s);
    assert_eq!(s.selected_body_refs(), done);
    at(low(s, done[0]), shown.transform_point3(v(100.0, 0.0, 0.0)));
    let f = s.document.features().last().unwrap();
    assert_eq!(f.name, "Ausrichten 1");
    assert_eq!(f.kind.label(), "Ausrichten");
    assert_eq!(FeatureIcon::of(&f.kind), FeatureIcon::Align);
    assert_eq!(undo_len(&mut w), undo + 1);
    let label = |w: &Workspace| w.active_tab().history().undo_label().map(str::to_string);
    assert_eq!(label(&w).as_deref(), Some("Ausrichten"));
    // Der nächste Schritt zählt weiter, „Verschieben“ zählt für sich.
    let s = st(&mut w);
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, face(s, done[0], DVec3::Z)));
    assert!(d.take_click(s, face(s, a, DVec3::Z)));
    d.ok(s).unwrap();
    assert_eq!(s.document.features().last().unwrap().name, "Ausrichten 2");
    with_lang(&english(), || {
        let kind = &s.document.features().last().unwrap().kind;
        assert_eq!(kind.label(), "Align");
        assert_eq!(Action::Align.label(), "Align");
    });
}

/// Schon ausgerichtet: „OK“ geht trotzdem, denn der Schritt hält den Körper am Ziel (O15).
#[test]
fn an_align_without_motion_still_follows_the_target() {
    let (mut w, [a, b]) = boxes();
    let s = st(&mut w);
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, face(s, b, -DVec3::Z)));
    assert!(d.take_click(s, face(s, a, -DVec3::Z)));
    let _ = d.sync(s);
    assert!(s.move_preview.is_none());
    assert!(d.ready(s));
    let done = d.ok(s).unwrap();
    at(low(s, done[0]), v(100.0, 0.0, 0.0));
    // A rückt 7 mm nach oben: B folgt seiner Unterseite.
    let raised = FeatureKind::Box {
        size: v(40.0, 30.0, 20.0),
        origin: v(0.0, 0.0, 7.0),
    };
    s.document.update(a.feature, |k| *k = raised).unwrap();
    s.refresh();
    at(low(s, done[0]), v(100.0, 0.0, 7.0));
}

// ---- Bearbeiten -------------------------------------------------------------------------------

/// Legt einen Schritt „Ausrichten“ an (Ecke B auf Ecke A, umgekehrt, eine Vierteldrehung).
fn aligned(w: &mut Workspace, bodies: [BodyRef; 2]) -> FeatureId {
    let s = st(w);
    let mut d = picked(s, bodies);
    d.toggle_flip();
    d.turn();
    d.ok(s).unwrap();
    AlignDialog::finish(s);
    w.observe_history(false);
    st(w).document.features().last().unwrap().id
}

fn open(w: &mut Workspace, id: FeatureId) {
    history_bar::open_step(w, id);
    w.observe_history(false);
    let d = st(w).align_dialog.as_ref();
    assert_eq!(d.expect("Fenster").editing(), Some(id));
}

fn with<T>(w: &mut Workspace, f: impl FnOnce(&mut AlignDialog, &mut AppState) -> T) -> T {
    let s = st(w);
    let mut d = s.align_dialog.take().expect("Fenster");
    let out = f(&mut d, s);
    s.align_dialog = Some(d);
    out
}

fn confirm(w: &mut Workspace) {
    with(w, |d, s| {
        assert!(d.ready(s), "{:?}", d.preview(s));
        d.ok(s).unwrap();
        AlignDialog::finish(s);
    });
    st(w).align_dialog = None;
    w.observe_history(false);
}

#[test]
fn editing_restores_both_picks() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    let (before, undo) = (st(&mut w).document.snapshot(), undo_len(&mut w));
    let kind = st(&mut w).document.feature(id).unwrap().kind.clone();
    let FeatureKind::MoveBodies(BodyMove { bodies, motion }) = kind else {
        panic!("Ausrichten");
    };
    // Zeitleiste, Baum und direkter Aufruf öffnen dieses Fenster, nie „Verschieben/Kopieren“.
    for way in 0..3 {
        match way {
            0 => history_bar::open_step(&mut w, id),
            1 => {
                let tab = w.active_tab_mut();
                browser::edit(&mut tab.state, id);
                let id = tab.state.edit_request.take().unwrap();
                tab.open_edit(id);
            }
            _ => w.active_tab_mut().open_edit(id),
        }
        w.observe_history(false);
        assert!(w.active_tab().edit_window_open(), "{way}");
        let s = st(&mut w);
        assert!(s.move_dialog.is_none() && MoveDialog::edit(s, id).is_none());
        with(&mut w, |d, s| {
            assert_eq!(d.title(), tr!("edit-title", name = "Ausrichten 1"));
            assert_eq!(d.bodies(), bodies);
            assert_eq!(d.motion().unwrap(), motion);
            assert!(d.angle_shown(s) && d.sync(s).is_ok() && d.ready(s));
            assert_eq!(s.document.marker(), s.document.index_of(id).unwrap());
        });
        assert!(w.active_tab_mut().cancel_edit_window());
        let s = st(&mut w);
        assert!(s.align_dialog.is_none() && s.move_preview.is_none());
        assert!(s.document.snapshot().same_content(&before), "{way}");
        assert_eq!(undo_len(&mut w), undo);
    }
    // Unverändertes „OK“ schreibt nichts.
    open(&mut w, id);
    confirm(&mut w);
    assert!(st(&mut w).document.snapshot().same_content(&before));
    assert_eq!(undo_len(&mut w), undo);
    // Eine Änderung ist genau ein Schritt an derselben Stelle.
    open(&mut w, id);
    with(&mut w, |d, _| d.toggle_flip());
    confirm(&mut w);
    assert_eq!(undo_len(&mut w), undo + 1);
    let s = st(&mut w);
    let f = s.document.feature(id).unwrap();
    assert_eq!(f.name, "Ausrichten 1");
    assert!(matches!(f.status, FeatureStatus::Ok));
    assert!(matches!(&f.kind, FeatureKind::MoveBodies(m)
        if matches!(m.motion, Motion::Align { flip: false, quarter_turns: 1, .. })));
    let label = w.active_tab().history().undo_label().map(str::to_string);
    assert_eq!(label.as_deref(), Some("Ausrichten"));
}

/// Der bewegte Körper lässt sich beim Bearbeiten wechseln.
#[test]
fn editing_can_choose_another_body() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    open(&mut w, id);
    with(&mut w, |d, s| {
        d.activate(AlignSlot::From);
        assert!(d.take_click(s, corner(s, a, v(0.0, 0.0, 0.0))));
        assert!(!d.ready(s));
        assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    });
    confirm(&mut w);
    let s = st(&mut w);
    let FeatureKind::MoveBodies(m) = &s.document.feature(id).unwrap().kind else {
        panic!("Ausrichten");
    };
    assert_eq!(m.bodies, [a]);
    at(low(s, b), v(100.0, 0.0, 0.0));
}

#[test]
fn a_lost_reference_is_named_and_locks_ok() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    // A fällt weg: Die Zielecke gibt es nicht mehr.
    let doc = &mut st(&mut w).document;
    doc.set_suppressed(a.feature, true).unwrap();
    settled(&mut w);
    open(&mut w, id);
    with(&mut w, |d, s| {
        assert_eq!(d.active(), AlignSlot::To);
        let why = d.preview(s).unwrap_err().text();
        assert!(why.contains(&tr!("align-slot-to")), "{why}");
        assert!(!d.ready(s) && d.ok(s).is_err());
        assert!(d.take_origin(s));
    });
    confirm(&mut w);
    let f = st(&mut w).document.feature(id).unwrap();
    assert!(matches!(f.status, FeatureStatus::Ok));
}

/// Solange „Nach“ verloren ist, bleibt „Winkel“ bei einer neuen Wahl von „Von“ stehen. Erst ein
/// Paar ohne „Winkel“ setzt ihn zurück.
#[test]
fn a_lost_target_keeps_the_angle() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    let doc = &mut st(&mut w).document;
    doc.set_suppressed(a.feature, true).unwrap();
    settled(&mut w);
    open(&mut w, id);
    with(&mut w, |d, s| {
        d.activate(AlignSlot::From);
        assert!(d.take_click(s, corner(s, b, v(110.0, 20.0, 30.0))));
        d.activate(AlignSlot::To);
        assert!(d.take_origin(s));
    });
    confirm(&mut w);
    let turns = |w: &mut Workspace| match &st(w).document.feature(id).unwrap().kind {
        FeatureKind::MoveBodies(BodyMove {
            motion: Motion::Align { quarter_turns, .. },
            ..
        }) => *quarter_turns,
        other => panic!("{other:?}"),
    };
    assert_eq!(turns(&mut w), 1);
    open(&mut w, id);
    with(&mut w, |d, s| {
        d.activate(AlignSlot::From);
        assert!(d.take_click(s, face(s, b, DVec3::Z)));
    });
    confirm(&mut w);
    assert_eq!(turns(&mut w), 0);
}

/// Nach einem abgelehnten „OK“ geht es mit einer anderen Eingabe weiter.
#[test]
fn ok_works_again_after_a_rejected_change() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    open(&mut w, id);
    // Der Schritt ändert sich hinter dem Fenster nicht; die Ablehnung kommt vom leeren „Nach“.
    with(&mut w, |d, s| {
        d.activate(AlignSlot::From);
        assert!(d.take_click(s, corner(s, a, v(0.0, 0.0, 0.0))));
        assert!(d.ok(s).is_err());
        assert!(d.error().is_some());
        assert!(d.take_origin(s));
    });
    confirm(&mut w);
    let f = st(&mut w).document.feature(id).unwrap();
    assert!(matches!(f.status, FeatureStatus::Ok));
}

/// Der Ursprung eines BKS ist ein Ziel, aber nur, wenn es im Verlauf vor dem Schritt steht.
#[test]
fn a_later_coordinate_system_is_rejected() {
    let (mut w, [a, b]) = boxes();
    let mut place = v(0.0, 0.0, 0.0);
    let mut ucs = |w: &mut Workspace| {
        let mut uf = UcsFeature::new(SnapRef::Point(PointRef::Origin));
        place.z += 5.0;
        uf.offsets = place.to_array();
        let id = st(w).document.add_feature("BKS", FeatureKind::Ucs(uf));
        settled(w);
        id.unwrap()
    };
    let early = ucs(&mut w);
    let id = aligned(&mut w, [a, b]);
    let late = ucs(&mut w);
    open(&mut w, id);
    with(&mut w, |d, s| {
        // Das Fenster hat schon ein Bild gezeigt.
        let _ = d.sync(s);
        let to = d.to().cloned();
        assert!(!d.take_click(s, PlaneClick::View(Pick::Ucs(late))));
        assert_eq!(d.error(), Some(tr!("align-later-geometry")));
        assert_eq!(d.to().cloned(), to);
        assert!(d.take_click(s, PlaneClick::View(Pick::Ucs(early))));
        assert_eq!(d.to(), Some(&AlignRef::Point(PointRef::Ucs(early))));
    });
    confirm(&mut w);
    at(
        low(
            st(&mut w),
            BodyRef {
                feature: id,
                index: 0,
            },
        )
        .with_x(0.0)
        .with_y(0.0),
        v(0.0, 0.0, -25.0),
    );
}

/// Verschwindet der Schritt, schließt das Fenster.
#[test]
fn the_window_closes_when_its_step_disappears() {
    let (mut w, [a, b]) = boxes();
    let id = aligned(&mut w, [a, b]);
    open(&mut w, id);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    theme::apply(&ctx, true);
    let kept = |w: &mut Workspace| {
        with(w, |d, s| {
            let mut keep = false;
            let out = ctx.run_ui(egui::RawInput::default(), |ui| keep = d.show(ui.ctx(), s));
            out.drop_without_applying_deltas();
            keep
        })
    };
    assert!(kept(&mut w));
    st(&mut w).document.delete(id).unwrap();
    st(&mut w).refresh();
    assert!(!kept(&mut w));
}

// ---- Ansicht ----------------------------------------------------------------------------------

/// Ansicht und Fenster ohne den Rest des Programms.
struct View {
    ctx: egui::Context,
    s: AppState,
    time: f64,
}

impl View {
    fn new(mut s: AppState) -> View {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        s.align_dialog = Some(AlignDialog::new(&s));
        let mut view = View { ctx, s, time: 0.0 };
        view.frame(vec![]);
        view.frame(vec![]);
        view
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let s = &mut self.s;
        let out = self.ctx.run_ui(raw, |ui| {
            viewport::show_in(ui, s, None);
            if let Some(mut d) = s.align_dialog.take() {
                let _ = d.sync(s);
                s.align_dialog = Some(d);
            }
        });
        out.drop_without_applying_deltas();
    }

    fn at(&self, p: DVec3) -> Pos2 {
        px(&self.s, self.s.panes().active().rect, p)
    }

    fn hover(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn click(&mut self, p: Pos2) {
        self.time += 1.0;
        self.hover(p);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            }]);
        }
        self.frame(vec![]);
    }

    fn d(&self) -> &AlignDialog {
        self.s.align_dialog.as_ref().expect("Fenster")
    }
}

/// Die Hervorhebung zeigt genau, was der Klick nähme; was er ablehnt, leuchtet nicht.
#[test]
fn the_highlight_is_what_a_click_takes() {
    let (mut w, [_, b]) = boxes();
    let mut view = View::new(std::mem::take(st(&mut w)));
    let snap = |view: &View| {
        let p = view.s.snap_pick.as_ref()?;
        p.hover.as_ref().map(|h| h.pos)
    };
    let j = index(&view.s, b);
    // Ecke, Kante, Fangpunkt und Fläche von B.
    let p = v(110.0, 0.0, 30.0);
    view.hover(view.at(p));
    at(snap(&view).expect("Ecke"), p);
    view.hover(view.at(v(105.0, 0.0, 30.0)));
    assert!(matches!(view.s.hover, Some(Pick::Edge(e)) if e.body == j));
    assert_eq!(snap(&view), None);
    let center = v(105.0, 10.0, 30.0);
    view.hover(view.at(center));
    at(snap(&view).expect("Fangpunkt"), center);
    assert_eq!(view.s.hover, None);
    let plain = v(107.5, 5.0, 30.0);
    view.hover(view.at(plain));
    assert!(matches!(view.s.hover, Some(Pick::Face(f)) if f.body == j));
    assert_eq!(snap(&view), None);
    view.click(view.at(plain));
    assert_eq!(view.d().bodies(), [b]);
    assert!(matches!(view.d().from(), Some(AlignRef::Face(_))));
    // „Nach“ am bewegten Körper: nichts leuchtet, der Klick nennt den Grund.
    view.hover(view.at(plain));
    assert_eq!((view.s.hover, snap(&view)), (None, None));
    view.click(view.at(plain));
    assert_eq!(view.d().error(), Some(tr!("align-error-to-same-body")));
    view.click(view.at(v(10.0, 8.0, 20.0)));
    assert!(matches!(view.d().to(), Some(AlignRef::Face(_))));
    assert!(view.s.move_preview.is_some());
    // In der Vorschau gilt weiter die alte Lage von B.
    let mut d = view.s.align_dialog.take().unwrap();
    d.activate(AlignSlot::From);
    view.s.align_dialog = Some(d);
    view.click(view.at(p));
    assert!(matches!(view.d().from(), Some(AlignRef::Point(_))));
    assert_eq!(view.d().bodies(), [b]);
}

/// Fenster mit gewähltem „Von“ (Ecke von B), „Nach“ wartet.
fn waiting_for_target(mut s: AppState, b: BodyRef) -> View {
    look(&mut s);
    let mut view = View::new(s);
    let mut d = view.s.align_dialog.take().unwrap();
    assert!(d.take_click(&view.s, corner(&view.s, b, v(100.0, 0.0, 0.0))));
    view.s.align_dialog = Some(d);
    view.frame(vec![]);
    view
}

/// T-B21, in Fusion gemessen: Ring und ovale Kante stehen für ihre Mitte, ein ovaler Mantel für
/// seine Achse. Eine Freiformfläche leuchtet auf, hat aber keinen Fangpunkt.
#[test]
fn ring_oval_and_free_form() {
    let (mut w, [_, b]) = boxes();
    let s = st(&mut w);
    let ring = ring(s, DVec2::new(0.0, -150.0));
    let oval = oval(s, v(10.0, 60.0, 0.0));
    let blob = freeform(s);
    let frame = |s: &AppState, d: &AlignDialog| {
        let solids: Vec<_> = s.bodies.iter().map(|b| &*b.solid).collect();
        let to = d.to().expect("Nach");
        planora_feature::align_frame(&s.document, to, &solids, &s.kernel.tolerance).unwrap()
    };
    let mut d = AlignDialog::new(s);
    assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    let pick = first_face(s, ring, |f| matches!(f, Surface::Torus { .. }));
    assert!(d.take_click(s, PlaneClick::View(pick)), "{:?}", d.error());
    at(frame(s, &d).origin, v(0.0, -150.0, 0.0));

    let j = index(s, oval);
    let edges = s.bodies[j].solid.edges.iter();
    let ovals: Vec<_> = edges
        .filter(|(_, e)| matches!(e.curve, Curve::Ellipse { .. }))
        .collect();
    assert!(!ovals.is_empty());
    for (edge, e) in ovals {
        let Curve::Ellipse { frame: own, .. } = &e.curve else {
            unreachable!()
        };
        let own = own.origin;
        d.activate(AlignSlot::To);
        let pick = Pick::Edge(EdgeRef { body: j, edge });
        assert!(d.take_click(s, PlaneClick::View(pick)), "{:?}", d.error());
        at(frame(s, &d).origin, own);
    }
    d.activate(AlignSlot::To);
    let pick = first_face(s, oval, |f| f.is_elliptic());
    let places = planora_app::snap_pick::snap_candidates(s, &pick);
    at(places[1].pos, v(20.0, 60.0, 5.0));
    assert!(d.take_click(s, PlaneClick::View(pick)), "{:?}", d.error());
    let axis = frame(s, &d);
    assert_eq!((axis.origin.x, axis.origin.y), (20.0, 60.0));

    // Die Freiformfläche in der Ansicht.
    let pick = first_face(s, blob, |f| matches!(f, Surface::Nurbs(_)));
    let mut view = waiting_for_target(std::mem::take(s), b);
    let center = glam::Vec3::new(10.0, 75.0, 5.0);
    *view.s.camera_mut() = OrbitCamera::from_yaw_pitch(center, 200.0, 0.0, 0.0);
    view.s
        .camera_mut()
        .set_viewport(SCREEN.width(), SCREEN.height());
    view.s.camera_mut().look_along(glam::Vec3::Y, glam::Vec3::Z);
    view.frame(vec![]);
    let spot = view.at(v(15.0, 76.0, 5.0));
    view.hover(spot);
    assert_eq!(view.s.hover, Some(pick), "leuchtet auf");
    let marks = view.s.snap_pick.as_ref().unwrap();
    assert!(marks.hits.is_empty() && marks.hover.is_none());
    view.click(spot);
    let said = view.d().error().expect("Grund");
    assert!(said.contains(&tr!("align-error-face-kind")), "{said}");
}

/// Eine Kugelfläche steht für ihren Mittelpunkt (T-B21): Die Ansicht zeigt ihn, sobald der Zeiger
/// auf der Fläche steht, und der Klick nimmt ihn. Am bewegten Körper zeigt „Nach“ nichts.
#[test]
fn a_round_face_shows_its_snap_points() {
    let (mut w, [_, b]) = boxes();
    let s = st(&mut w);
    let center = v(70.0, 15.0, 10.0);
    let kind = FeatureKind::Sphere {
        radius: 10.0,
        origin: center,
    };
    let ball = body(s.document.add_feature("K", kind).unwrap());
    s.refresh();
    let mut view = waiting_for_target(std::mem::take(s), b);
    let hits = |view: &View| view.s.snap_pick.as_ref().map_or(0, |p| p.hits.len());
    let beside = view.at(center) + vec2(25.0, 0.0);
    view.hover(beside);
    assert!(hits(&view) > 0, "Fangpunkte der Kugel");
    assert!(matches!(view.s.hover, Some(Pick::Face(_))));
    let marked = view.s.snap_pick.as_ref().unwrap().hover.as_ref();
    at(marked.expect("Mitte").pos, center);
    view.click(beside);
    assert!(matches!(view.d().to(), Some(AlignRef::Snap(_))));
    // Die Kugel ist jetzt „Von“ und damit bewegt.
    let mut d = view.s.align_dialog.take().unwrap();
    d.activate(AlignSlot::From);
    view.s.align_dialog = Some(d);
    view.hover(beside);
    assert!(hits(&view) > 0, "auch für „Von“");
    view.click(view.at(center));
    assert_eq!(view.d().bodies(), [ball]);
    assert_eq!(view.d().active(), AlignSlot::To);
    view.hover(beside);
    assert_eq!(hits(&view), 0, "am bewegten Körper");
}

/// Skizze in der Grundebene XY mit einem freien Punkt.
fn point_sketch(s: &mut AppState, p: DVec3) -> (FeatureId, PointRef) {
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(plane).unwrap();
    s.open_sketch(sketch).unwrap();
    let point = s.session_sketch_mut().unwrap().1.add_point(p.x, p.y);
    s.observe_sketch(false);
    s.close_sketch();
    let point = point.unwrap();
    (sketch, PointRef::SketchPoint { sketch, point })
}

/// „Nach“ nimmt in der Ansicht auch Punkte, die an keinem Körper liegen.
#[test]
fn the_view_takes_free_points_as_target() {
    let place = v(65.0, -20.0, 0.0);
    type Make = fn(&mut AppState, DVec3) -> PointRef;
    let cases: [(&str, Make); 3] = [
        ("Skizzenpunkt", |s, p| point_sketch(s, p).1),
        ("Konstruktionspunkt", |s, p| {
            let (sketch, at) = point_sketch(s, p);
            let id = s.add_point(PointDef::AtPoint(at), Formulas::new()).unwrap();
            s.set_feature_hidden(sketch, true);
            PointRef::Construction(id)
        }),
        ("Ursprung eines BKS", |s, p| {
            let mut uf = UcsFeature::new(SnapRef::Point(PointRef::Origin));
            uf.offsets = p.to_array();
            PointRef::Ucs(s.add_ucs(uf, Formulas::new()).unwrap())
        }),
    ];
    for (name, make) in cases {
        let (mut w, [_, b]) = boxes();
        let s = st(&mut w);
        let want = AlignRef::Point(make(s, place));
        s.refresh();
        let mut view = waiting_for_target(std::mem::take(s), b);
        view.hover(view.at(place));
        let hover = view.s.snap_pick.as_ref().and_then(|p| p.hover.as_ref());
        at(
            hover.unwrap_or_else(|| panic!("{name} leuchtet")).pos,
            place,
        );
        view.click(view.at(place));
        assert_eq!(view.d().to(), Some(&want), "{name}: {:?}", view.d().error());
        assert!(view.s.move_preview.is_some(), "{name}");
    }
}

/// Auf einer gezeigten Ebene oder Achse nennt der Klick den Grund; daneben nimmt er ihn zurück.
#[test]
fn a_click_on_a_plane_or_axis_says_why() {
    type Make = fn(&mut AppState) -> DVec3;
    let cases: [(&str, Make); 2] = [
        ("Ebene", |s| {
            let id = s.add_plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 45.0,
                to: None,
            });
            let id = id.unwrap();
            assert!(s.plane_rects().iter().any(|(p, _)| *p == id));
            v(10.0, 10.0, 45.0)
        }),
        ("Achse", |s| {
            let from = v(70.0, -10.0, 0.0);
            let at = point_sketch(s, from).1;
            let axis = AxisDef::TwoPoints(PointRef::Origin, at);
            s.add_axis(axis).unwrap();
            from * 0.8
        }),
    ];
    for (name, make) in cases {
        let (mut w, [_, b]) = boxes();
        let s = st(&mut w);
        let place = make(s);
        s.refresh();
        let mut view = waiting_for_target(std::mem::take(s), b);
        view.click(view.at(place));
        let why = Some(tr!("align-error-pick"));
        assert_eq!(view.d().error(), why, "{name}");
        assert!(view.d().to().is_none(), "{name}");
        view.click(SCREEN.min + vec2(20.0, 20.0));
        assert_eq!(view.d().error(), None, "{name}: daneben");
    }
}

// ---- Ganze Oberfläche -------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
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
        rig.frames(None);
        rig
    }

    fn frames(&mut self, key: Option<Key>) -> Vec<Seen> {
        let key = key.map(|key| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        });
        self.play(key.into_iter().collect())
    }

    /// Vier Bilder; `events` kommen im ersten.
    fn play(&mut self, mut events: Vec<Event>) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..4 {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
                time: Some(self.time),
                events: std::mem::take(&mut events),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut f = eframe::Frame::_new_kittest();
            let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
            seen = common::collect_seen(&out.shapes);
            out.drop_without_applying_deltas();
        }
        seen
    }

    fn st(&mut self) -> &mut AppState {
        st(self.app.ws_mut())
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.frames(None);
    }

    /// Klickt auf die Zeile `name` des Browsers; die letzte mit diesem Namen gilt.
    fn click_row(&mut self, name: &str) {
        self.time += 1.0;
        self.frames(None);
        let rows = browser::row_rects(&self.ctx);
        let row = rows.iter().rfind(|(n, _)| n == name);
        let pos = row.unwrap_or_else(|| panic!("Zeile „{name}“")).1.center();
        self.play(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.play(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            }]);
        }
    }

    /// Füllt beide Felder des offenen Fensters.
    fn fill(&mut self, [a, b]: [BodyRef; 2]) {
        with(self.app.ws_mut(), |d, s| {
            assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
            assert!(d.take_click(s, corner(s, a, v(40.0, 30.0, 20.0))));
        });
        self.frames(None);
        assert!(self.st().moved_bodies().is_some(), "Vorschau");
    }

    fn assert_released(&mut self, way: &str) {
        let s = self.st();
        assert!(s.align_dialog.is_none(), "{way}: Fenster");
        assert!(s.move_preview.is_none(), "{way}: Vorschau");
        assert!(s.plane_pick.is_none(), "{way}: Wahlmodus");
        assert!(s.snap_pick.is_none(), "{way}: Fangpunkte");
        assert!(s.construct_editing.is_none(), "{way}: Bearbeiten");
    }
}

#[test]
fn every_way_opens_the_window() {
    let (w, [_, b]) = boxes();
    let mut rig = Rig::new(w);
    assert_eq!(Action::Align.label(), "Ausrichten");
    let hits = command_box::search("Ausrichten", Area::Model, rig.app.ws_mut());
    let hit = hits
        .into_iter()
        .find(|h| h.action == HitAction::App(Action::Align))
        .expect("in der Befehlsbox");
    assert_eq!(hit.enabled, Ok(()));
    let _ = command_box::run_hit(rig.app.ws_mut(), &hit.action);
    rig.frames(None);
    assert!(rig.st().align_dialog.is_some(), "Befehlsbox");
    assert_eq!(rig.st().running_window_key(), Some("align"));
    // Ein anderer Befehl schließt es, und umgekehrt.
    rig.run(Action::MoveCopy);
    assert!(rig.st().align_dialog.is_none() && rig.st().move_dialog.is_some());
    rig.run(Action::Align);
    assert!(rig.st().align_dialog.is_some() && rig.st().move_dialog.is_none());
    rig.frames(Some(Key::Escape));
    rig.assert_released("Esc");
    // Kontextmenü eines Körpers; die gewählte Fläche füllt „Von“.
    let PlaneClick::View(pick) = face(rig.st(), b, DVec3::Z) else {
        unreachable!()
    };
    rig.st().set_selection(Some(pick));
    rig.st().align_request = true;
    rig.frames(None);
    let d = rig.st().align_dialog.as_ref().expect("Kontextmenü");
    assert_eq!((d.bodies(), d.active()), (&[b][..], AlignSlot::To));
}

#[test]
fn without_a_body_the_command_says_why() {
    let w = Workspace::new(None, Config::default());
    assert_eq!(availability(&w, Action::Align), Err(tr!("align-no-body")));
}

#[test]
fn escape_leaves_nothing() {
    let (mut w, bodies) = boxes();
    let undo = undo_len(&mut w);
    let mut rig = Rig::new(w);
    let before = rig.st().document.snapshot();
    for way in ["Esc", "anderer Befehl", "Fenster schließen"] {
        rig.run(Action::Align);
        assert!(rig.app.ws_mut().active_tab().dialog_open());
        rig.fill(bodies);
        match way {
            "Esc" => {
                rig.frames(Some(Key::Escape));
            }
            "anderer Befehl" => {
                rig.run(Action::Ucs);
                rig.frames(Some(Key::Escape));
            }
            _ => {
                rig.app.ws_mut().active_tab_mut().close_dialogs();
                rig.assert_released(way);
                rig.frames(None);
            }
        }
        rig.assert_released(way);
        assert!(rig.st().document.snapshot().same_content(&before), "{way}");
        assert_eq!(undo_len(rig.app.ws_mut()), undo, "{way}");
    }
}

/// Doppelklick-Weg im ganzen Programm: Werte stehen da, Esc bricht ab, Enter übernimmt.
#[test]
fn escape_cancels_and_enter_confirms_an_edit() {
    let (mut w, bodies) = boxes();
    let id = aligned(&mut w, bodies);
    let mut rig = Rig::new(w);
    let undo = undo_len(rig.app.ws_mut());
    for (key, more) in [(Key::Escape, 0), (Key::Enter, 1)] {
        browser::edit(rig.st(), id);
        let texts = common::join(&rig.frames(None));
        assert!(texts.contains("„Ausrichten 1“ bearbeiten"), "{texts}");
        for part in ["Von", "Nach", "Umkehren", "Winkel"] {
            assert!(texts.contains(part), "{part}: {texts}");
        }
        assert_eq!(rig.st().construct_editing, Some(id));
        with(rig.app.ws_mut(), |d, _| d.toggle_flip());
        rig.frames(Some(key));
        rig.assert_released("Bearbeiten");
        assert!(rig.st().edit_marker.is_none());
        assert_eq!(undo_len(rig.app.ws_mut()), undo + more, "{key:?}");
    }
}

/// „Letzten Befehl wiederholen“ öffnet nach „OK“ dasselbe Fenster noch einmal.
#[test]
fn repeat_last_opens_the_same_window_again() {
    let (w, bodies) = boxes();
    let mut rig = Rig::new(w);
    rig.run(Action::Align);
    rig.fill(bodies);
    rig.frames(Some(Key::Enter));
    rig.assert_released("Enter");
    rig.run(Action::RepeatLast);
    let s = rig.st();
    assert!(s.align_dialog.is_some() && s.move_dialog.is_none());
    rig.frames(Some(Key::Escape));
    // Abgebrochen zählt nicht, „Verschieben/Kopieren“ mit „OK“ schon.
    rig.st().set_body_selection(vec![0]);
    rig.run(Action::MoveCopy);
    let s = rig.st();
    let mut d = s.move_dialog.take().expect("Fenster");
    d.set_text(s, FieldKey::X, "5");
    s.move_dialog = Some(d);
    rig.frames(None);
    rig.frames(Some(Key::Enter));
    rig.assert_released("Verschieben");
    rig.run(Action::RepeatLast);
    let s = rig.st();
    assert!(s.move_dialog.is_some() && s.align_dialog.is_none());
}

/// Zeilen des Browsers, die kein Ziel sind, nennen den Grund: Körper, Netz-Körper und die Ebenen
/// und Achsen eines BKS. Sein Ursprung ist ein Ziel.
#[test]
fn browser_rows_say_why_they_are_no_target() {
    let (mut w, [_, b]) = boxes();
    let s = st(&mut w);
    let uf = UcsFeature::new(SnapRef::Point(PointRef::Origin));
    let ucs = s.add_ucs(uf, Formulas::new()).unwrap();
    s.tree_ucs_open.insert(ucs);
    let mesh = ExchangeMesh {
        positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    };
    s.import_mesh("Netz", Arc::new(mesh), 1.0).unwrap();
    // Allein gewählt, sperrte das Netz den Befehl.
    s.set_body_selection(vec![0]);
    settled(&mut w);
    let mut rig = Rig::new(w);
    let mesh = rig.st().bodies[2].name.clone();
    rig.run(Action::Align);
    with(rig.app.ws_mut(), |d, s| {
        assert!(d.take_click(s, corner(s, b, v(100.0, 0.0, 0.0))));
    });
    let part = browser::ucs_part_name;
    let no = tr!("align-error-pick");
    let rows = [
        ("A".to_string(), Some(no.clone())),
        (mesh, Some(tr!("state-mesh-locked"))),
        (part(UcsPart::Plane(StandardPlane::XY)), Some(no.clone())),
        (part(UcsPart::Plane(StandardPlane::YZ)), Some(no.clone())),
        (part(UcsPart::Axis(StdAxis::X)), Some(no)),
        (part(UcsPart::Origin), None),
    ];
    for (row, why) in rows {
        with(rig.app.ws_mut(), |d, _| d.activate(AlignSlot::To));
        rig.click_row(&row);
        let d = rig.st().align_dialog.as_ref().expect("Fenster");
        assert_eq!(d.error(), why, "{row}");
        assert_eq!(d.to().is_some(), why.is_none(), "{row}");
        assert_eq!(d.bodies(), [b], "{row}");
        assert_eq!(rig.st().selected_body_refs(), [b], "{row}");
    }
}

/// Ein Schritt „Verschieben“ öffnet weiter sein eigenes Fenster.
#[test]
fn a_move_step_never_opens_align() {
    let (mut w, [a, _]) = boxes();
    let motion = Motion::Translate {
        space: Space::Design,
        delta: v(5.0, 0.0, 0.0),
    };
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![a],
        motion,
    });
    let id = st(&mut w).document.add_feature("M", kind).unwrap();
    settled(&mut w);
    history_bar::open_step(&mut w, id);
    let s = st(&mut w);
    assert!(s.move_dialog.is_some() && s.align_dialog.is_none());
    assert!(AlignDialog::edit(s, id).is_none());
}
