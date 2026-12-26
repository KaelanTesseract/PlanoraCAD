//! TP 7 E3, Task 5: Fangpunkte (`snap_pick`) und Fenster „Benutzerkoordinatensystem (BKS)“:
//! welcher Fangpunkt unter dem Zeiger gilt (Ecke, Punkt, Kante, Kurve, Fläche, Strg hält die
//! Fläche), Felder und ihre Reihenfolge, Anlegen und Bearbeiten als ein Schritt mit Formeln,
//! Abbrechen ohne Spur, eigene Kinder und spätere Features nicht wählbar. 1920×1080, ohne Fenster.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::plane_dialog::PlaneClick;
use planora_app::sketch_triad::{TriadAxis, TriadPart};
use planora_app::snap_pick::{SnapHit, snap_at, snap_candidates};
use planora_app::state::{AppState, StandardPlane};
use planora_app::testing::{point_strokes, ucs_strokes};
use planora_app::ucs_dialog::{UcsDialog, UcsSlot};
use planora_app::workspace::Workspace;
use planora_app::{app, viewport};
use planora_feature::axes::AxisEdgeRef;
use planora_feature::planes::{AxisRef, PlaneBase, PointRef, StdAxis};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{
    BlendArt, BodyRef, CurveAt, DirRef, EdgeRef, FaceAt, FeatureId, FeatureKind, FieldKey,
    Formulas, SketchPlane, SnapRef, UcsFeature, UcsPart,
};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, OrbitCamera, Pick};
use planora_sketch::model::{CurveId, PointId, Sketch};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const NUMBERS: [FieldKey; 6] = [
    FieldKey::WinkelX,
    FieldKey::WinkelY,
    FieldKey::WinkelZ,
    FieldKey::VersatzX,
    FieldKey::VersatzY,
    FieldKey::VersatzZ,
];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Blick schräg von oben auf die Mitte des Quaders.
fn look(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() =
        OrbitCamera::from_yaw_pitch(Vec3::splat(10.0), 120.0, OrbitCamera::DEFAULT_YAW, 0.6);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn screen(s: &AppState, p: DVec3) -> Vec2 {
    s.camera().project(p.as_vec3(), VIEW).unwrap()
}

/// Ein Quader 20 mm am Ursprung.
fn box_state() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    look(&mut s);
    s
}

fn at(s: &AppState, p: DVec3) -> Option<SnapHit> {
    snap_at(s, screen(s, p), VIEW, None)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

/// Die ebene Fläche des Körpers `body` mit der Normale `n`.
fn flat(s: &AppState, body: usize, n: DVec3) -> FaceRef {
    let solid = &s.bodies[body].solid;
    let face = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| {
            planora_sketch::plane_of_face(solid, *id).is_some_and(|f| f.z.distance(n) < 1e-9)
        })
        .expect("Fläche");
    FaceRef { body, face }
}

/// Die erste Fläche des Körpers `body`, deren Oberfläche `want` erfüllt.
fn surface(s: &AppState, body: usize, want: impl Fn(&Surface) -> bool) -> FaceRef {
    let faces = &s.bodies[body].solid.faces;
    let (face, _) = faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .expect("Fläche");
    FaceRef { body, face }
}

fn vertex(s: &AppState, p: DVec3) -> Pick {
    let solid = &s.bodies[0].solid;
    solid
        .edges
        .iter()
        .flat_map(|(edge, e)| [(edge, e.start, false), (edge, e.end, true)])
        .find(|(_, at, _)| near(solid.vertices[*at].point, p))
        .map(|(edge, _, end)| Pick::Vertex { body: 0, edge, end })
        .expect("Ecke")
}

/// Die gerade Kante des ersten Körpers zwischen `a` und `b`.
fn edge(s: &AppState, a: DVec3, b: DVec3) -> Pick {
    let solid = &s.bodies[0].solid;
    let (edge, _) = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let (p, q) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
        })
        .expect("Kante");
    Pick::Edge(planora_render::EdgeRef { body: 0, edge })
}

/// Fertige Skizze auf XY mit dem Inhalt von `draw`.
fn sketch<T>(s: &mut AppState, draw: impl FnOnce(&mut Sketch) -> T) -> (FeatureId, T) {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    let out = draw(s.session_sketch_mut().unwrap().1);
    s.observe_sketch(false);
    s.close_sketch();
    look(s);
    (id, out)
}

/// Konstruktionspunkt auf der Ecke `p` des Quaders.
fn point_on(s: &mut AppState, p: DVec3) -> FeatureId {
    let Pick::Vertex { body, edge, end } = vertex(s, p) else {
        unreachable!()
    };
    let edge = EdgeRef::from_edge(&s.bodies[body].solid, edge, &s.kernel.tolerance).unwrap();
    let def = PointDef::AtPoint(PointRef::EdgeEnd { edge, end });
    let kind = FeatureKind::Point(PointFeature { def });
    s.add_feature_with(None, kind, Formulas::new()).unwrap()
}

fn ucs_at(s: &mut AppState, snap: SnapRef) -> FeatureId {
    let kind = FeatureKind::Ucs(UcsFeature::new(snap));
    let id = s.add_feature_with(None, kind, Formulas::new()).unwrap();
    s.selected_feature = None;
    id
}

// --- Fangpunkte -----------------------------------------------------------------------------

#[test]
fn a_vertex_and_points_give_the_point() {
    let mut s = box_state();
    let corner = v(20.0, 0.0, 20.0);
    let hit = at(&s, corner).expect("Ecke");
    assert!(near(hit.pos, corner), "{hit:?}");
    assert!(matches!(hit.snap, SnapRef::Point(PointRef::EdgeEnd { .. })));
    // Konstruktionspunkt auf der Ecke geht vor.
    let id = point_on(&mut s, corner);
    look(&mut s);
    let hit = at(&s, corner).expect("Punkt");
    assert_eq!(hit.snap, SnapRef::Point(PointRef::Construction(id)));
    assert!(near(hit.pos, corner));
    // Skizzenpunkt neben dem Quader.
    let (sk, p) = sketch(&mut s, |k| k.add_point(-12.0, -9.0).unwrap());
    let hit = at(&s, v(-12.0, -9.0, 0.0)).expect("Skizzenpunkt");
    let want = PointRef::SketchPoint {
        sketch: sk,
        point: p,
    };
    assert_eq!(hit.snap, SnapRef::Point(want));
    assert!(near(hit.pos, v(-12.0, -9.0, 0.0)));
}

#[test]
fn the_origin_of_an_earlier_ucs_counts_but_not_its_arrows() {
    let mut s = AppState::new();
    let (sk, line) = sketch(&mut s, |k| {
        let a = k.add_point(0.0, 0.0).unwrap();
        let b = k.add_point(40.0, 0.0).unwrap();
        k.add_line(a, b).unwrap()
    });
    let id = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    look(&mut s);
    let hit = at(&s, DVec3::ZERO).expect("Ursprung");
    assert_eq!(hit.snap, SnapRef::Point(PointRef::Ucs(id)));
    // Der X-Pfeil liegt auf der Linie: Dort zählt die Linie, nicht das BKS.
    let frame = s.document.ucs_frame(id).unwrap();
    let tip = s.ucs_arrow_tips(s.camera(), &frame, VIEW).unwrap()[0];
    let hit = at(&s, tip * 0.8).expect("Linie");
    let SnapRef::Curve { curve, .. } = &hit.snap else {
        panic!("{hit:?}")
    };
    assert_eq!(
        *curve,
        AxisEdgeRef::Sketch {
            sketch: sk,
            curve: line
        }
    );
}

#[test]
fn an_edge_gives_the_nearest_of_start_middle_end() {
    let s = box_state();
    // Kante (0,0,20)–(20,0,20).
    let mut seen = Vec::new();
    for (x, want) in [(3.0, 0.0), (9.0, 10.0), (17.0, 20.0)] {
        let hit = at(&s, v(x, 0.0, 20.0)).expect("Kante");
        assert!(near(hit.pos, v(want, 0.0, 20.0)), "{x}: {hit:?}");
        let SnapRef::Curve {
            curve: AxisEdgeRef::Body(_),
            at,
        } = hit.snap
        else {
            panic!("{hit:?}")
        };
        seen.push(at);
    }
    assert_eq!(seen[1], CurveAt::Middle);
    assert!(seen.contains(&CurveAt::Start) && seen.contains(&CurveAt::End));
}

#[test]
fn closed_circles_and_ellipses_give_only_the_center() {
    let mut s = AppState::new();
    let (id, [circle, ellipse, arc]) = sketch(&mut s, |k| {
        let a = k.add_point(0.0, 0.0).unwrap();
        let b = k.add_point(30.0, 0.0).unwrap();
        let c = k.add_point(-30.0, 0.0).unwrap();
        let p = k.add_point(-25.0, 0.0).unwrap();
        let q = k.add_point(-30.0, 5.0).unwrap();
        [
            k.add_circle(a, 5.0).unwrap(),
            k.add_ellipse(b, DVec2::new(6.0, 0.0), 3.0).unwrap(),
            k.add_arc(c, p, q).unwrap(),
        ]
    });
    let of = |curve: CurveId| snap_candidates(&s, &Pick::SketchCurve { sketch: id, curve });
    let places = |hits: &[SnapHit]| -> Vec<CurveAt> {
        hits.iter()
            .map(|h| match h.snap {
                SnapRef::Curve { at, .. } => at,
                _ => panic!("{h:?}"),
            })
            .collect()
    };
    assert_eq!(places(&of(circle)), [CurveAt::Center]);
    assert_eq!(places(&of(ellipse)), [CurveAt::Center]);
    assert!(near(of(ellipse)[0].pos, v(30.0, 0.0, 0.0)));
    assert_eq!(
        places(&of(arc)),
        [CurveAt::Start, CurveAt::Middle, CurveAt::End]
    );
    // Auch in der Ansicht: am Rand des Kreises gilt sein Mittelpunkt.
    let hit = at(&s, v(5.0, 0.0, 0.0)).expect("Kreis");
    assert!(near(hit.pos, DVec3::ZERO), "{hit:?}");
}

#[test]
fn a_flat_face_gives_center_and_edge_points() {
    let s = box_state();
    let top = flat(&s, 0, DVec3::Z);
    let hits = snap_candidates(&s, &Pick::Face(top));
    // Mitte, vier Ecken, vier Kantenmitten; jede Stelle einmal.
    assert_eq!(hits.len(), 9, "{hits:?}");
    assert!(hits.iter().all(|h| (h.pos.z - 20.0).abs() < 1e-9));
    let hit = at(&s, v(11.0, 9.0, 20.0)).expect("Mitte");
    assert!(near(hit.pos, v(10.0, 10.0, 20.0)));
    assert!(matches!(
        hit.snap,
        SnapRef::Face {
            at: FaceAt::Center,
            ..
        }
    ));
    // Nahe der Kante, aber auf der Fläche: die Kantenmitte als Stelle der Fläche.
    let hit = at(&s, v(10.0, 3.0, 20.0)).expect("Kantenmitte");
    assert!(near(hit.pos, v(10.0, 0.0, 20.0)), "{hit:?}");
    assert!(matches!(
        hit.snap,
        SnapRef::Face {
            at: FaceAt::OnEdge {
                at: CurveAt::Middle,
                ..
            },
            ..
        }
    ));
}

#[test]
fn curved_faces_give_axis_points_or_the_center() {
    let mut s = AppState::new();
    let cyl = s.create_cylinder(10.0, 30.0).unwrap();
    s.create_cone(5.0, 20.0).unwrap();
    s.create_sphere(5.0).unwrap();
    let places = |s: &AppState, f: FaceRef| -> Vec<FaceAt> {
        snap_candidates(s, &Pick::Face(f))
            .into_iter()
            .map(|h| match h.snap {
                SnapRef::Face { at, .. } => at,
                o => panic!("{o:?}"),
            })
            .collect()
    };
    let axis = [FaceAt::AxisStart, FaceAt::AxisMiddle, FaceAt::AxisEnd];
    let wall = surface(&s, 0, |f| matches!(f, Surface::Cylinder { .. }));
    assert_eq!(places(&s, wall), axis);
    for (hit, z) in snap_candidates(&s, &Pick::Face(wall))
        .iter()
        .zip([0.0, 15.0, 30.0])
    {
        assert!((hit.pos.z - z).abs() < 1e-9, "{hit:?}");
    }
    let cone = surface(&s, 1, |f| matches!(f, Surface::Cone { .. }));
    assert_eq!(places(&s, cone), axis);
    let ball = surface(&s, 2, |f| matches!(f, Surface::Sphere { .. }));
    assert_eq!(places(&s, ball), [FaceAt::Center]);
    // Torus: obere Kreiskante des Zylinders verrundet.
    let solid = &s.bodies[0].solid;
    let (rim, _) = solid
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Circle { .. })
                && (solid.vertices[e.start].point.z - 30.0).abs() < 1e-9
        })
        .expect("Kreiskante");
    let rim = EdgeRef::from_edge(solid, rim, &s.kernel.tolerance).unwrap();
    let kind = FeatureKind::Verrunden {
        body: BodyRef {
            feature: cyl,
            index: 0,
        },
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    s.add_feature_with(None, kind, Formulas::new()).unwrap();
    let is_torus = |f: &Surface| matches!(f, Surface::Torus { .. });
    let body = (0..s.bodies.len())
        .find(|b| {
            let faces = &s.bodies[*b].solid.faces;
            faces.iter().any(|(_, f)| is_torus(&f.surface))
        })
        .expect("Torus");
    let torus = surface(&s, body, is_torus);
    assert_eq!(places(&s, torus), [FaceAt::Center]);
}

#[test]
fn planes_and_axes_are_no_snap_points() {
    let mut s = box_state();
    let id = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    assert_eq!(snap_candidates(&s, &Pick::Ucs(id)).len(), 1);
    for pick in [
        Pick::Plane(id),
        Pick::Axis(id),
        Pick::OriginPlane(StandardPlane::XY),
        Pick::UcsPart(id, UcsPart::Axis(StdAxis::X)),
        Pick::UcsPart(id, UcsPart::Plane(StandardPlane::XY)),
        Pick::Body(0),
    ] {
        assert!(snap_candidates(&s, &pick).is_empty(), "{pick:?}");
    }
    assert_eq!(snap_at(&s, Vec2::new(2.0, 2.0), VIEW, None), None);
}

#[test]
fn a_held_face_counts_alone() {
    let s = box_state();
    let top = flat(&s, 0, DVec3::Z);
    let points: Vec<DVec3> = snap_candidates(&s, &Pick::Face(top))
        .iter()
        .map(|h| h.pos)
        .collect();
    // Zeiger neben dem Körper, auf einer anderen Fläche und auf der Ecke.
    for p in [v(60.0, 0.0, 20.0), v(10.0, 0.0, 2.0), v(20.0, 0.0, 20.0)] {
        let hit = snap_at(&s, screen(&s, p), VIEW, Some(&top)).expect("Fangpunkt");
        assert!(matches!(hit.snap, SnapRef::Face { .. }), "{hit:?}");
        let d = |q: DVec3| screen(&s, q).distance(screen(&s, p));
        let best = points.iter().map(|q| d(*q)).fold(f32::INFINITY, f32::min);
        assert!((d(hit.pos) - best).abs() < 1e-3, "{hit:?}");
    }
}

#[test]
fn hovering_the_same_face_computes_once() {
    let mut s = box_state();
    let before = s.snap_computed();
    for x in 0..10 {
        assert!(at(&s, v(8.0 + 0.2 * f64::from(x), 10.0, 20.0)).is_some());
    }
    assert_eq!(s.snap_computed(), before + 1);
    // Nach einer Änderung am Dokument gilt der alte Stand nicht mehr.
    let id = s.document.features()[0].id;
    s.document
        .update(id, |k| {
            if let FeatureKind::Box { size, .. } = k {
                size.z = 10.0;
            }
        })
        .unwrap();
    s.refresh();
    look(&mut s);
    let hit = at(&s, v(10.0, 10.0, 10.0)).expect("Mitte");
    assert!(near(hit.pos, v(10.0, 10.0, 10.0)), "{hit:?}");
}

#[test]
fn own_children_and_later_features_are_not_snap_points_when_editing() {
    let mut s = box_state();
    let own = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    s.set_ucs_part_shown(own, UcsPart::Origin, true);
    let corner = v(20.0, 0.0, 20.0);
    let later_point = point_on(&mut s, corner);
    let later_ucs = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    let (later_sketch, p): (_, PointId) = sketch(&mut s, |k| k.add_point(-12.0, -9.0).unwrap());
    let picks = [
        Pick::Point(later_point),
        Pick::Ucs(later_ucs),
        Pick::SketchPoint {
            sketch: later_sketch,
            point: p,
        },
        Pick::Ucs(own),
        Pick::UcsPart(own, UcsPart::Origin),
    ];
    for pick in &picks {
        assert_eq!(
            snap_candidates(&s, pick).len(),
            1,
            "ohne Bearbeiten {pick:?}"
        );
    }
    let mut d = UcsDialog::edit(&s, own).expect("Fenster");
    let _ = d.sync(&mut s);
    assert_eq!(s.construct_editing, Some(own));
    for pick in &picks {
        assert!(snap_candidates(&s, pick).is_empty(), "{pick:?}");
    }
    // Der spätere Punkt liegt auf der Ecke: Die Ecke dahinter bleibt wählbar.
    let hit = at(&s, corner).expect("Ecke");
    assert!(
        matches!(hit.snap, SnapRef::Point(PointRef::EdgeEnd { .. })),
        "{hit:?}"
    );
    assert_eq!(at(&s, v(-12.0, -9.0, 0.0)), None, "spätere Skizze");
    // Auch an der Ansicht vorbei (Baum) bleibt das Feld, wie es ist, mit Meldung.
    let old = d.snap().cloned();
    assert!(old.is_some());
    assert!(!d.take_click(&s, PlaneClick::View(Pick::Point(later_point))));
    assert!(!d.take_snap(&s, SnapRef::Point(PointRef::Ucs(later_ucs))));
    assert!(!d.take_snap(&s, SnapRef::Point(PointRef::Ucs(own))));
    assert!(d.error().is_some());
    assert_eq!(d.snap().cloned(), old);
    // Achsfelder ebenso: Kinder des eigenen und eines späteren BKS nicht.
    d.set_active(UcsSlot::ZAxis);
    for id in [own, later_ucs] {
        for part in [UcsPart::Axis(StdAxis::X), UcsPart::Plane(StandardPlane::XY)] {
            assert!(!d.take_click(&s, PlaneClick::View(Pick::UcsPart(id, part))));
        }
    }
    assert_eq!(d.axis(UcsSlot::ZAxis), None);
}

/// L-Profil (Skizze auf XY): Mitte des Begrenzungsrechtecks (20,15), Schwerpunkt (15,10).
fn l_sketch(s: &mut AppState) -> FeatureId {
    let corners = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 10.0),
        (10.0, 10.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ];
    sketch(s, |k| {
        let p: Vec<PointId> = corners
            .iter()
            .map(|&(x, y)| k.add_point(x, y).unwrap())
            .collect();
        for i in 0..p.len() {
            k.add_line(p[i], p[(i + 1) % p.len()]).unwrap();
        }
    })
    .0
}

/// Schaltet das Auge des Features `id` um.
fn toggle(s: &mut AppState, id: FeatureId) {
    s.selected_feature = Some(id);
    assert!(s.toggle_selected_visibility());
    s.selected_feature = None;
}

fn is_profile(hit: &SnapHit, of: FeatureId) -> bool {
    matches!(&hit.snap, SnapRef::Profile { sketch, .. } if *sketch == of)
}

#[test]
fn a_profile_gives_the_center_of_its_bounding_box() {
    let mut s = AppState::new();
    let l = l_sketch(&mut s);
    let hit = at(&s, v(5.0, 5.0, 0.0)).expect("Profil");
    assert!(is_profile(&hit, l), "{hit:?}");
    assert!(near(hit.pos, v(20.0, 15.0, 0.0)), "{hit:?}");
    // Gerechnet wird nur beim Betreten des Profils.
    let before = s.snap_computed();
    for x in 0..5 {
        assert!(at(&s, v(4.0 + 0.2 * f64::from(x), 5.0, 0.0)).is_some());
    }
    assert_eq!(s.snap_computed(), before);
    // Zeiger auf der Kurve oder einem Eckpunkt: Sie gewinnen gegen das Profil.
    let hit = at(&s, v(21.0, 0.0, 0.0)).expect("Kurve");
    assert!(matches!(hit.snap, SnapRef::Curve { .. }), "{hit:?}");
    assert!(near(hit.pos, v(20.0, 0.0, 0.0)));
    let hit = at(&s, v(40.0, 0.0, 0.0)).expect("Punkt");
    assert!(matches!(hit.snap, SnapRef::Point(_)), "{hit:?}");
    // Außerhalb des L, aber im Begrenzungsrechteck: nichts.
    assert_eq!(at(&s, v(25.0, 20.0, 0.0)), None);
    // Eine ausgeblendete Skizze hat keine Fangpunkte.
    toggle(&mut s, l);
    assert_eq!(at(&s, v(5.0, 5.0, 0.0)), None);
}

#[test]
fn a_profile_wins_against_a_face_only_when_it_is_not_hidden() {
    let mut s = box_state();
    let l = l_sketch(&mut s);
    // Von oben verdeckt der Quader die Skizze an seiner Unterseite.
    let hit = at(&s, v(5.0, 5.0, 20.0)).expect("Deckfläche");
    assert!(matches!(hit.snap, SnapRef::Face { .. }), "{hit:?}");
    // Von unten liegt das Profil in der Ebene der Unterseite: Es gewinnt.
    s.camera_mut().set_pitch(-0.6);
    let hit = at(&s, v(5.0, 5.0, 0.0)).expect("Profil");
    assert!(is_profile(&hit, l), "{hit:?}");
}

#[test]
fn the_profile_of_a_later_sketch_is_not_a_snap_point_when_editing() {
    let mut s = AppState::new();
    let early = l_sketch(&mut s);
    let own = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    let late = l_sketch(&mut s);
    let p = v(5.0, 5.0, 0.0);
    toggle(&mut s, early);
    assert!(is_profile(&at(&s, p).expect("ohne Bearbeiten"), late));
    let mut d = UcsDialog::edit(&s, own).unwrap();
    let _ = d.sync(&mut s);
    assert_eq!(at(&s, p), None, "nur das spätere Profil");
    // Es steht dem früheren an derselben Stelle auch nicht im Weg.
    toggle(&mut s, early);
    assert!(is_profile(&at(&s, p).expect("früheres Profil"), early));
}

#[test]
fn a_clicked_profile_is_stored_and_edited() {
    let mut w = scene();
    let s = &mut w.active_tab_mut().state;
    let l = l_sketch(s);
    w.observe_history(false);
    let before = undo_len(&w);
    app::open_ucs(&mut w);
    let tab = w.active_tab_mut();
    let mut d = tab.ucs_dialog.take().unwrap();
    let s = &mut tab.state;
    let _ = d.sync(s);
    let c = ctx();
    let none = Modifiers::default();
    // Neben dem Quader.
    let p = screen(s, v(35.0, 5.0, 0.0));
    let p = pos2(p.x, p.y);
    view(&c, s, vec![Event::PointerMoved(p)], none);
    view(&c, s, vec![], none);
    let pick = s.snap_pick.as_ref().unwrap();
    assert_eq!(pick.hits.len(), 1);
    assert_eq!(
        pick.profile.map(|h| (h.sketch, h.index)),
        Some((l, 0)),
        "hervorgehoben"
    );
    view(&c, s, vec![button(p, true)], none);
    view(&c, s, vec![button(p, false)], none);
    let f = d.sync(s).unwrap();
    assert!(near(f.origin, v(20.0, 15.0, 0.0)));
    let id = d.ok(s).unwrap();
    UcsDialog::finish(s);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    // Datei schreiben und lesen; Bearbeiten geht vorher wie nachher mit demselben Profil.
    let s = &mut w.active_tab_mut().state;
    assert_eq!(UcsDialog::edit(s, id).unwrap().snap(), d.snap());
    let text = planora_project::encode_version(&s.snapshot()).unwrap();
    let back = planora_project::decode_version(&text, "x.json").unwrap();
    let mut back = AppState::from_snapshot(back).unwrap();
    for s in [s, &mut back] {
        let f = s.document.ucs_frame(id).expect("berechnet");
        assert!(near(f.origin, v(20.0, 15.0, 0.0)), "{f:?}");
        let mut e = UcsDialog::edit(s, id).unwrap();
        assert!(matches!(e.snap(), Some(SnapRef::Profile { sketch, .. }) if *sketch == l));
        e.set_text(FieldKey::VersatzX, "5");
        e.ok(s).unwrap();
        UcsDialog::finish(s);
        let f = s.document.ucs_frame(id).unwrap();
        assert!(near(f.origin, v(25.0, 15.0, 0.0)), "{f:?}");
    }
}

#[test]
fn a_click_on_later_geometry_says_so_and_a_wrong_click_says_that() {
    let mut s = box_state();
    let own = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    let later_point = point_on(&mut s, v(20.0, 0.0, 20.0));
    s.create_box(DVec3::splat(5.0)).unwrap();
    let mut d = UcsDialog::edit(&s, own).unwrap();
    let _ = d.sync(&mut s);
    let later = planora_i18n::tr!("ucs-later-geometry");
    let top = Pick::Face(flat(&s, 1, DVec3::Z));
    for pick in [
        Pick::Point(later_point),
        Pick::Ucs(own),
        Pick::UcsPart(own, UcsPart::Origin),
        top,
    ] {
        assert!(!d.take_click(&s, PlaneClick::View(pick)));
        assert_eq!(d.error(), Some(later.clone()), "{pick:?}");
    }
    // Keine Fangpunkte oder mehrere: falsche Auswahl.
    let own_axis = Pick::UcsPart(own, UcsPart::Axis(StdAxis::X));
    for click in [
        PlaneClick::Standard(StandardPlane::XY),
        PlaneClick::View(own_axis),
        PlaneClick::View(Pick::Face(flat(&s, 0, DVec3::Z))),
    ] {
        assert!(!d.take_click(&s, click));
        let e = d.error().unwrap();
        assert!(e != later && e.contains("passt hier nicht"), "{e}");
    }
}

#[test]
fn the_snap_field_names_the_spot() {
    let mut s = box_state();
    let l = l_sketch(&mut s);
    let (disc, _) = sketch(&mut s, |k| {
        let c = k.add_point(-30.0, 0.0).unwrap();
        k.add_circle(c, 5.0).unwrap()
    });
    s.extrude_sketch(disc, 0, 8.0).unwrap();
    let top = snap_candidates(&s, &Pick::Face(flat(&s, 0, DVec3::Z)));
    let line = edge(&s, v(0.0, 0.0, 0.0), v(20.0, 0.0, 0.0));
    let line = snap_candidates(&s, &line);
    let wall = surface(&s, 1, |f| matches!(f, Surface::Cylinder { .. }));
    let wall = snap_candidates(&s, &Pick::Face(wall));
    let rim = s.bodies[1]
        .solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(edge, _)| Pick::Edge(planora_render::EdgeRef { body: 1, edge }))
        .unwrap();
    let rim = snap_candidates(&s, &rim);
    s.camera_mut().set_pitch(-0.6);
    let profile = at(&s, v(5.0, 5.0, 0.0)).unwrap();
    assert!(is_profile(&profile, l));
    let c = ctx();
    let mut shown = |hit: &SnapHit| -> String {
        let mut d = UcsDialog::new();
        assert!(d.take_snap(&s, hit.snap.clone()));
        let _ = frame(&c, &mut d, &mut s, vec![]);
        common::join(&frame(&c, &mut d, &mut s, vec![]).1)
    };
    let on = |hits: &[SnapHit], want: FaceAtKind| {
        hits.iter()
            .find(|h| kind(&h.snap) == Some(want))
            .cloned()
            .unwrap_or_else(|| panic!("{want:?}"))
    };
    for (hit, want) in [
        (top[0].clone(), ", Mitte"),
        (on(&top, FaceAtKind::Edge(CurveAt::Start)), ", Kantenanfang"),
        (on(&top, FaceAtKind::Edge(CurveAt::Middle)), ", Kantenmitte"),
        (line[0].clone(), ", Anfang"),
        (line[1].clone(), ", Mitte"),
        (line[2].clone(), ", Ende"),
        (rim[0].clone(), ", Mittelpunkt"),
        (wall[0].clone(), ", Achsenanfang"),
        (wall[1].clone(), ", Achsenmitte"),
        (wall[2].clone(), ", Achsenende"),
        (profile, ", Mitte"),
    ] {
        let text = shown(&hit);
        assert!(text.contains(want), "{want}: {text}");
    }
}

/// Stelle auf einer Fläche, ohne die Kante.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FaceAtKind {
    Edge(CurveAt),
    Other,
}

fn kind(snap: &SnapRef) -> Option<FaceAtKind> {
    match snap {
        SnapRef::Face {
            at: FaceAt::OnEdge { at, .. },
            ..
        } => Some(FaceAtKind::Edge(*at)),
        SnapRef::Face { .. } => Some(FaceAtKind::Other),
        _ => None,
    }
}

// --- Fenster --------------------------------------------------------------------------------

/// Ein Tab mit einem Quader 20 mm.
fn scene() -> Workspace {
    let root = common::temp_root("planora-ucs-dialog");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    look(s);
    w.observe_history(false);
    w
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn ctx() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(planora_app::fonts::definitions());
    c
}

fn raw(mut events: Vec<Event>, modifiers: Modifiers) -> egui::RawInput {
    events.insert(0, Event::ModifiersChanged(modifiers));
    egui::RawInput {
        screen_rect: Some(SCREEN),
        events,
        ..Default::default()
    }
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// Zeigt das Fenster ein Bild lang; ob es offen bleibt und was es zeigt.
fn frame(
    c: &egui::Context,
    d: &mut UcsDialog,
    s: &mut AppState,
    ev: Vec<Event>,
) -> (bool, Vec<common::Seen>) {
    let mut open = true;
    let out = c.run_ui(raw(ev, Modifiers::default()), |ui| {
        open = d.show(ui.ctx(), s);
    });
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    (open, seen)
}

fn click(c: &egui::Context, d: &mut UcsDialog, s: &mut AppState, p: Pos2) -> bool {
    let _ = frame(c, d, s, vec![Event::PointerMoved(p), button(p, true)]);
    frame(c, d, s, vec![button(p, false)]).0
}

/// Klickt im Fenster auf den Text `text`; ob es danach offen bleibt.
fn click_text(c: &egui::Context, d: &mut UcsDialog, s: &mut AppState, text: &str) -> bool {
    let _ = frame(c, d, s, vec![]);
    let (_, seen) = frame(c, d, s, vec![]);
    let p = common::find(&seen, text)
        .unwrap_or_else(|| panic!("{text}: {}", common::join(&seen)))
        .rect
        .center();
    click(c, d, s, p)
}

/// Klickt in das Feld „X-Winkel“ und tippt eine 7.
fn type_seven(c: &egui::Context, d: &mut UcsDialog, s: &mut AppState) {
    let _ = frame(c, d, s, vec![]);
    let (_, seen) = frame(c, d, s, vec![]);
    let row = common::find(&seen, "X-Winkel").expect("X-Winkel").rect;
    let field = seen
        .iter()
        .find(|t| (t.rect.center().y - row.center().y).abs() < 6.0 && t.rect.min.x > row.max.x)
        .expect("Feld");
    let _ = click(c, d, s, field.rect.center());
    let _ = frame(c, d, s, vec![Event::Text("7".into())]);
}

/// Ein Bild der 3D-Ansicht im ganzen Schirm.
fn view(c: &egui::Context, s: &mut AppState, ev: Vec<Event>, m: Modifiers) {
    let out = c.run_ui(raw(ev, m), |ui| viewport::show_in(ui, s, None));
    out.drop_without_applying_deltas();
}

/// BKS über das Fenster angelegt: Ecke (20,0,20), Winkel Z = „15*2“, Versatz X = 5, Z-Achse aus
/// der Kante entlang Y.
fn create(w: &mut Workspace) -> FeatureId {
    app::open_ucs(w);
    let tab = w.active_tab_mut();
    let mut d = tab.ucs_dialog.take().expect("Fenster");
    let s = &mut tab.state;
    let corner = PlaneClick::View(vertex(s, v(20.0, 0.0, 20.0)));
    assert!(d.take_click(s, corner), "{:?}", d.error());
    d.set_active(UcsSlot::ZAxis);
    let along = edge(s, v(0.0, 0.0, 0.0), v(0.0, 20.0, 0.0));
    assert!(d.take_click(s, PlaneClick::View(along)), "{:?}", d.error());
    d.set_text(FieldKey::WinkelZ, "15*2");
    d.set_text(FieldKey::VersatzX, "5");
    let want = d.preview(s).unwrap();
    let id = d.ok(s).unwrap();
    UcsDialog::finish(s);
    assert_eq!(s.document.ucs_frame(id), Some(want), "wie die Vorschau");
    w.observe_history(false);
    id
}

#[test]
fn fields_stand_in_fusion_order_and_numbers_wait_for_the_snap_point() {
    let mut w = scene();
    app::open_ucs(&mut w);
    let tab = w.active_tab_mut();
    let mut d = tab.ucs_dialog.take().unwrap();
    let s = &mut tab.state;
    let c = ctx();
    let _ = frame(&c, &mut d, s, vec![]);
    let (_, seen) = frame(&c, &mut d, s, vec![]);
    let y = |t: &str| {
        common::find(&seen, t)
            .unwrap_or_else(|| panic!("{t}: {}", common::join(&seen)))
            .rect
            .center()
            .y
    };
    let order = [
        "Benutzerkoordinatensystem (BKS)",
        "Fangpunkt",
        "X-Winkel",
        "Y-Winkel",
        "Z-Winkel",
        "Versatz X",
        "Versatz Y",
        "Versatz Z",
        "Achsausrichtung",
        "Z-Achse",
        "X-Achse",
        "OK",
    ];
    for p in order.windows(2) {
        assert!(y(p[0]) < y(p[1]), "{p:?}");
    }
    // Ohne Fangpunkt nimmt das Winkelfeld keinen Text und OK ist gesperrt.
    let before = d.text(FieldKey::WinkelX).to_string();
    type_seven(&c, &mut d, s);
    assert_eq!(d.text(FieldKey::WinkelX), before, "gesperrt");
    let features = s.document.features().len();
    assert!(click_text(&c, &mut d, s, "OK"), "OK ist gesperrt");
    assert!(frame(&c, &mut d, s, vec![key(Key::Enter)]).0);
    assert!(d.ok(s).is_err());
    assert_eq!(s.document.features().len(), features);
    // Mit Fangpunkt geht beides.
    assert!(d.take_snap(s, SnapRef::Point(PointRef::Origin)));
    type_seven(&c, &mut d, s);
    assert!(d.text(FieldKey::WinkelX).contains('7'));
    d.set_text(FieldKey::WinkelX, "30");
    assert!(!click_text(&c, &mut d, s, "OK"), "OK schließt");
    assert_eq!(s.document.features().len(), features + 1);
    assert!(s.plane_pick.is_none() && s.snap_pick.is_none());
}

#[test]
fn ok_is_one_step_with_its_own_undo_text() {
    let mut w = scene();
    let before = undo_len(&w);
    let id = create(&mut w);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Benutzerkoordinatensystem anlegen")
    );
    let f = w.active_tab().state.document.feature(id).unwrap();
    assert_eq!(f.name, "Benutzerkoordinatensystem 1");
    let FeatureKind::Ucs(u) = &f.kind else {
        panic!()
    };
    assert_eq!(u.angles, [0.0, 0.0, 30.0]);
    assert_eq!(u.offsets, [5.0, 0.0, 0.0]);
    assert!(matches!(u.z_axis, Some(DirRef::Axis(AxisRef::Edge(_)))));
    assert_eq!(u.x_axis, None);
    w.active_tab_mut().undo().unwrap();
    assert!(w.active_tab().state.document.feature(id).is_none());
}

#[test]
fn every_way_to_cancel_leaves_nothing() {
    let mut w = scene();
    let before = undo_len(&w);
    let features = w.active_tab().state.document.features().len();
    for way in 0..3 {
        app::open_ucs(&mut w);
        let tab = w.active_tab_mut();
        assert!(tab.dialog_open());
        let mut d = tab.ucs_dialog.take().unwrap();
        assert!(d.take_snap(&tab.state, SnapRef::Point(PointRef::Origin)));
        d.set_text(FieldKey::VersatzX, "3");
        let c = ctx();
        assert!(frame(&c, &mut d, &mut tab.state, vec![]).0);
        assert_grips_shown(&tab.state);
        match way {
            0 => assert!(!frame(&c, &mut d, &mut tab.state, vec![key(Key::Escape)]).0),
            1 => assert!(!click_text(&c, &mut d, &mut tab.state, "Abbrechen")),
            // Anderer Befehl.
            _ => {
                tab.ucs_dialog = Some(d);
                app::open_construct(
                    &mut w,
                    planora_app::construct_dialog::ConstructMethod::Point(
                        planora_app::point_info::PointCommand::AtPoint,
                    ),
                );
            }
        }
        let tab = w.active_tab_mut();
        assert!(tab.ucs_dialog.is_none());
        assert!(tab.state.snap_pick.is_none(), "Weg {way}");
        assert!(tab.state.plane_pick.is_none(), "Weg {way}");
        tab.close_construct_dialog();
        assert_eq!(tab.state.document.features().len(), features);
        w.observe_history(false);
        assert_eq!(undo_len(&w), before, "Weg {way}");
    }
}

/// Nach dem Schließen ist von der Fangwahl nichts übrig.
/// Die Vorschau steht in der Ansicht: alle Pfeile und Bögen haben dort eine Lage.
fn assert_grips_shown(s: &AppState) {
    for a in TriadAxis::ALL {
        for part in [TriadPart::Axis(a), TriadPart::Handle(a)] {
            let p = planora_app::ucs_grip::grip_point(s, SCREEN, part);
            assert!(p.is_some_and(|p| SCREEN.contains(p)), "{part:?}: {p:?}");
        }
    }
}

fn assert_released(s: &AppState, way: &str) {
    assert!(s.snap_pick.is_none(), "{way}: Fangzustand");
    assert!(s.plane_pick.is_none(), "{way}: Auswahl");
    assert!(s.ucs_grip.is_none(), "{way}: Griffe");
    assert_eq!(s.construct_editing, None, "{way}");
    assert_eq!(s.hover, None, "{way}: Hover");
}

#[test]
fn every_way_out_of_create_and_edit_leaves_nothing() {
    for editing in [false, true] {
        let mut w = scene();
        let id = create(&mut w);
        let before = undo_len(&w);
        let content = w.active_tab().state.snapshot();
        for way in ["Esc", "Abbrechen", "✕", "Fase", "close_dialogs", "Tab"] {
            let name = format!("{way}, Bearbeiten: {editing}");
            if editing {
                w.active_tab_mut().open_edit(id);
            } else {
                app::open_ucs(&mut w);
            }
            let tab = w.active_tab_mut();
            let s = &mut tab.state;
            let mut d = tab.ucs_dialog.take().expect("Fenster");
            d.set_active(UcsSlot::Snap);
            assert!(d.take_snap(s, SnapRef::Point(PointRef::Origin)));
            d.set_text(FieldKey::VersatzX, "3");
            let c = ctx();
            assert!(frame(&c, &mut d, s, vec![]).0);
            // Etwas unter dem Zeiger: Fangpunkte und Hervorhebung stehen.
            let p = screen(s, v(11.0, 9.0, 20.0));
            let none = Modifiers::default();
            let ev = vec![Event::PointerMoved(pos2(p.x, p.y))];
            view(&c, s, ev, none);
            view(&c, s, vec![], none);
            assert!(s.hover.is_some(), "{name}");
            assert!(!s.snap_pick.as_ref().unwrap().hits.is_empty(), "{name}");
            assert_eq!(s.construct_editing, editing.then_some(id), "{name}");
            let c = ctx();
            assert!(frame(&c, &mut d, s, vec![]).0);
            match way {
                "Esc" => assert!(!frame(&c, &mut d, s, vec![key(Key::Escape)]).0),
                "Abbrechen" => assert!(!click_text(&c, &mut d, s, "Abbrechen")),
                "✕" => {
                    let _ = frame(&c, &mut d, s, vec![]);
                    let (_, seen) = frame(&c, &mut d, s, vec![]);
                    let glyph =
                        planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string();
                    let x = seen
                        .iter()
                        .filter(|t| t.text == glyph)
                        .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
                        .expect("✕")
                        .rect
                        .center();
                    let open = click(&c, &mut d, s, x);
                    assert!(!open || !frame(&c, &mut d, s, vec![]).0, "✕ schließt");
                }
                "Fase" => {
                    tab.ucs_dialog = Some(d);
                    app::open_blend(&mut w, true);
                    assert!(w.active_tab().blend_dialog.is_some());
                }
                "close_dialogs" => {
                    tab.ucs_dialog = Some(d);
                    tab.close_dialogs();
                }
                // Das Fenster gehört zu seinem Tab (wie „Konstruktionsgeometrie“): Der neue Tab
                // weiß nichts davon, zurück ist es noch offen und lässt sich abbrechen.
                _ => {
                    tab.ucs_dialog = Some(d);
                    let old = 0;
                    let new = w.new_tab();
                    assert!(w.active_tab().ucs_dialog.is_none());
                    assert_released(&w.active_tab().state, &name);
                    w.observe_history(false);
                    assert_eq!(undo_len(&w), 0, "{name}: neuer Tab");
                    w.activate(old);
                    assert_ne!(old, new);
                    let tab = w.active_tab_mut();
                    let mut d = tab.ucs_dialog.take().expect("noch offen");
                    assert!(!frame(&c, &mut d, &mut tab.state, vec![key(Key::Escape)]).0);
                }
            }
            let tab = w.active_tab_mut();
            assert!(tab.ucs_dialog.is_none(), "{name}");
            assert_released(&tab.state, &name);
            tab.blend_dialog = None;
            tab.settle_edit_marker();
            assert!(tab.state.edit_marker.is_none(), "{name}");
            assert!(tab.state.snapshot().same_content(&content), "{name}");
            w.observe_history(false);
            assert_eq!(undo_len(&w), before, "{name}");
        }
    }
}

#[test]
fn a_lost_snap_point_blocks_ok_until_a_new_one_is_picked() {
    let mut w = scene();
    let s = &mut w.active_tab_mut().state;
    let (sk, line) = sketch(s, |k| {
        let a = k.add_point(-40.0, 0.0).unwrap();
        let b = k.add_point(-20.0, 0.0).unwrap();
        k.add_line(a, b).unwrap()
    });
    let snap = SnapRef::Curve {
        curve: AxisEdgeRef::Sketch {
            sketch: sk,
            curve: line,
        },
        at: CurveAt::Middle,
    };
    let id = ucs_at(s, snap);
    assert!(near(
        s.document.ucs_frame(id).unwrap().origin,
        v(-30.0, 0.0, 0.0)
    ));
    // Die Linie verschwindet.
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    s.session_sketch_mut()
        .unwrap()
        .1
        .remove_curve(line)
        .unwrap();
    s.observe_sketch(false);
    s.close_sketch();
    look(s);
    assert_eq!(s.document.ucs_frame(id), None, "Fehler am Feature");
    w.observe_history(false);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.ucs_dialog.take().expect("lässt sich bearbeiten");
    let s = &mut tab.state;
    let c = ctx();
    let _ = frame(&c, &mut d, s, vec![]);
    let (_, seen) = frame(&c, &mut d, s, vec![]);
    let text = common::join(&seen);
    let reason = planora_i18n::tr!("ucs-error-curve-missing");
    assert!(text.contains(&reason), "{text}");
    assert!(click_text(&c, &mut d, s, "OK"), "OK ist gesperrt");
    assert_eq!(s.document.ucs_frame(id), None);
    // Neuer Fangpunkt: OK ist ein Schritt, das BKS gilt wieder.
    let corner = PlaneClick::View(vertex(s, v(20.0, 0.0, 20.0)));
    assert!(d.take_click(s, corner), "{:?}", d.error());
    assert!(!click_text(&c, &mut d, s, "OK"), "{:?}", d.error());
    let f = s.document.ucs_frame(id).expect("gültig");
    assert!(near(f.origin, v(20.0, 0.0, 20.0)));
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
}

#[test]
fn edit_restores_every_field_and_an_unchanged_ok_is_no_step() {
    let mut w = scene();
    let id = create(&mut w);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    let saved = tab.state.document.feature(id).unwrap().clone();
    let FeatureKind::Ucs(u) = &saved.kind else {
        panic!()
    };
    tab.open_edit(id);
    assert!(tab.construct_dialog.is_none() && tab.feature_dialog.is_none());
    let mut d = tab.ucs_dialog.take().expect("Fenster des BKS");
    assert_eq!(d.editing(), Some(id));
    assert_eq!(d.snap(), Some(&u.snap));
    assert_eq!(d.axis(UcsSlot::ZAxis), u.z_axis.as_ref());
    assert_eq!(d.axis(UcsSlot::XAxis), None);
    assert_eq!(d.text(FieldKey::WinkelZ), "15*2");
    assert!(d.text(FieldKey::VersatzX).starts_with('5'));
    let s = &mut tab.state;
    assert_eq!(
        d.definition(s).unwrap(),
        (u.clone(), saved.formulas().clone())
    );
    // Währenddessen steht nur die Vorschau in der Ansicht.
    assert!(s.ucs_markers().iter().any(|m| m.0 == id));
    let _ = d.sync(s);
    assert_eq!(s.construct_editing, Some(id));
    assert!(s.ucs_markers().is_empty());
    assert!(ucs_strokes(s, SCREEN).is_empty(), "das alte BKS");
    assert_grips_shown(s);
    assert_eq!(d.ok(s).unwrap(), id);
    UcsDialog::finish(s);
    assert_eq!(s.construct_editing, None);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before, "unverändert kein Schritt");
    // Eine Änderung ist ein Schritt mit eigenem Text.
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.ucs_dialog.take().unwrap();
    d.clear_axis(UcsSlot::ZAxis);
    d.ok(&mut tab.state).unwrap();
    UcsDialog::finish(&mut tab.state);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Benutzerkoordinatensystem ändern")
    );
}

#[test]
fn an_edit_window_blocks_and_ends_like_the_other_construction_windows() {
    let mut w = scene();
    let id = create(&mut w);
    let tab = w.active_tab_mut();
    planora_app::browser::edit(&mut tab.state, id);
    let wanted = tab.state.edit_request.take().expect("Doppelklick im Baum");
    tab.open_edit_in(wanted, None);
    assert!(tab.ucs_dialog.is_some());
    assert!(tab.dialog_open() && tab.edit_window_open());
    tab.settle_edit_marker();
    assert!(
        tab.state.edit_marker.is_some(),
        "Fenster offen: Marker steht"
    );
    assert!(tab.cancel_edit_window());
    assert!(tab.ucs_dialog.is_none() && tab.state.edit_marker.is_none());
    tab.open_edit(id);
    tab.after_parameter_change();
    assert!(tab.ucs_dialog.is_none(), "Parameteränderung schließt es");
}

#[test]
fn every_number_field_keeps_its_formula() {
    let mut w = scene();
    let s = &mut w.active_tab_mut().state;
    let mut d = UcsDialog::new();
    assert!(d.take_snap(s, SnapRef::Point(PointRef::Origin)));
    for (i, k) in NUMBERS.into_iter().enumerate() {
        d.set_text(k, &format!("{}*2", i + 1));
    }
    let (u, f) = d.definition(s).unwrap();
    assert_eq!(u.angles, [2.0, 4.0, 6.0]);
    assert_eq!(u.offsets, [8.0, 10.0, 12.0]);
    assert_eq!(f.len(), 6);
    let id = d.ok(s).unwrap();
    let d = UcsDialog::edit(s, id).unwrap();
    for (i, k) in NUMBERS.into_iter().enumerate() {
        assert_eq!(d.text(k), format!("{}*2", i + 1));
    }
    let mut d = UcsDialog::new();
    assert!(d.take_snap(s, SnapRef::Point(PointRef::Origin)));
    d.set_text(FieldKey::VersatzY, "abc(");
    assert!(d.definition(s).is_err());
    assert!(d.ok(s).is_err());
}

#[test]
fn axis_fields_take_what_a_direction_can_be() {
    let mut s = box_state();
    let other = ucs_at(&mut s, SnapRef::Point(PointRef::Origin));
    s.create_cylinder(5.0, 20.0).unwrap();
    s.create_sphere(5.0).unwrap();
    let (sk, [line, circle]) = sketch(&mut s, |k| {
        let a = k.add_point(0.0, -10.0).unwrap();
        let b = k.add_point(9.0, -10.0).unwrap();
        [k.add_line(a, b).unwrap(), k.add_circle(a, 2.0).unwrap()]
    });
    let mut d = UcsDialog::new();
    assert!(d.take_snap(&s, SnapRef::Point(PointRef::Origin)));
    d.set_active(UcsSlot::XAxis);
    let mut takes = |click: PlaneClick| {
        d.clear_axis(UcsSlot::XAxis);
        let ok = d.take_click(&s, click);
        assert_eq!(ok, d.axis(UcsSlot::XAxis).is_some());
        assert_eq!(d.active(), UcsSlot::XAxis);
        d.axis(UcsSlot::XAxis).cloned()
    };
    let view = PlaneClick::View;
    let straight = edge(&s, DVec3::ZERO, v(20.0, 0.0, 0.0));
    assert!(matches!(
        takes(view(straight)),
        Some(DirRef::Axis(AxisRef::Edge(_)))
    ));
    assert_eq!(
        takes(view(Pick::SketchCurve {
            sketch: sk,
            curve: line
        })),
        Some(DirRef::Axis(AxisRef::SketchLine {
            sketch: sk,
            curve: line
        }))
    );
    assert!(matches!(
        takes(view(Pick::Face(flat(&s, 0, DVec3::X)))),
        Some(DirRef::Plane(PlaneBase::Face(_)))
    ));
    let wall = surface(&s, 1, |f| matches!(f, Surface::Cylinder { .. }));
    assert!(matches!(
        takes(view(Pick::Face(wall))),
        Some(DirRef::Revolved(_))
    ));
    assert_eq!(
        takes(PlaneClick::Standard(StandardPlane::YZ)),
        Some(DirRef::Plane(PlaneBase::Standard(StandardPlane::YZ)))
    );
    assert_eq!(
        takes(view(Pick::UcsPart(other, UcsPart::Axis(StdAxis::Y)))),
        Some(DirRef::Axis(AxisRef::Ucs(other, StdAxis::Y)))
    );
    assert_eq!(
        takes(view(Pick::UcsPart(
            other,
            UcsPart::Plane(StandardPlane::XZ)
        ))),
        Some(DirRef::Plane(PlaneBase::Ucs(other, StandardPlane::XZ)))
    );
    // Rundes und Punkte geben keine Richtung.
    let ball = surface(&s, 2, |f| matches!(f, Surface::Sphere { .. }));
    let rim = s.bodies[1]
        .solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(edge, _)| planora_render::EdgeRef { body: 1, edge })
        .unwrap();
    for pick in [
        Pick::Face(ball),
        Pick::Edge(rim),
        Pick::SketchCurve {
            sketch: sk,
            curve: circle,
        },
        vertex(&s, DVec3::ZERO),
        Pick::UcsPart(other, UcsPart::Origin),
    ] {
        assert_eq!(takes(view(pick)), None, "{pick:?}");
    }
}

#[test]
fn the_view_shows_the_points_and_a_click_takes_the_hovered_one() {
    let mut s = box_state();
    let mut d = UcsDialog::new();
    let _ = d.sync(&mut s);
    let c = ctx();
    let none = Modifiers::default();
    let p = screen(&s, v(11.0, 9.0, 20.0));
    let p = pos2(p.x, p.y);
    let drawn = point_strokes(&s, SCREEN).len();
    view(&c, &mut s, vec![Event::PointerMoved(p)], none);
    view(&c, &mut s, vec![], none);
    let pick = s.snap_pick.clone().expect("Fangwahl");
    assert_eq!(pick.hits.len(), 9);
    assert!(near(pick.hover.as_ref().unwrap().pos, v(10.0, 10.0, 20.0)));
    let strokes = point_strokes(&s, SCREEN);
    assert!(strokes.len() > drawn, "Punktsymbole");
    let mut colors: Vec<[u32; 4]> = strokes.iter().map(|v| v.color.map(f32::to_bits)).collect();
    colors.sort_unstable();
    colors.dedup();
    assert_eq!(colors.len(), 2, "der getroffene ist hervorgehoben");
    view(&c, &mut s, vec![button(p, true)], none);
    view(&c, &mut s, vec![button(p, false)], none);
    let f = d.sync(&mut s).unwrap();
    assert!(near(f.origin, v(10.0, 10.0, 20.0)));
    assert!(matches!(
        d.snap(),
        Some(SnapRef::Face {
            at: FaceAt::Center,
            ..
        })
    ));
    assert_eq!(s.snap_pick.as_ref().unwrap().clicked, None, "abgeholt");
    // Zeiger ins Leere: keine Punkte mehr.
    let away = vec![Event::PointerMoved(pos2(300.0, 900.0))];
    view(&c, &mut s, away, none);
    view(&c, &mut s, vec![], none);
    let pick = s.snap_pick.clone().unwrap();
    assert!(pick.hits.is_empty() && pick.hover.is_none());
}

#[test]
fn ctrl_holds_the_face_until_it_is_released() {
    let mut s = box_state();
    let mut d = UcsDialog::new();
    let _ = d.sync(&mut s);
    let c = ctx();
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    let top = flat(&s, 0, DVec3::Z);
    let to = |s: &AppState, p: DVec3| {
        let q = screen(s, p);
        vec![Event::PointerMoved(pos2(q.x, q.y))]
    };
    let ev = to(&s, v(10.0, 10.0, 20.0));
    view(&c, &mut s, ev, ctrl);
    view(&c, &mut s, vec![], ctrl);
    let _ = d.sync(&mut s);
    assert_eq!(s.snap_pick.as_ref().unwrap().held, Some(top));
    // Weiter auf die Ecke: Es gilt der Punkt der gehaltenen Fläche, nicht die Ecke.
    let ev = to(&s, v(20.0, 0.0, 20.0));
    view(&c, &mut s, ev, ctrl);
    view(&c, &mut s, vec![], ctrl);
    let hover = s.snap_pick.as_ref().unwrap().hover.clone().unwrap();
    assert!(matches!(hover.snap, SnapRef::Face { .. }), "{hover:?}");
    assert!(near(hover.pos, v(20.0, 0.0, 20.0)));
    // Losgelassen zählt wieder die Ecke.
    view(&c, &mut s, vec![], Modifiers::default());
    let pick = s.snap_pick.as_ref().unwrap();
    assert_eq!(pick.held, None);
    assert!(matches!(
        pick.hover.as_ref().unwrap().snap,
        SnapRef::Point(_)
    ));
}

/// Fläche mit vielen Kanten: alle Stellen, genau dort, wo das Feature sie rechnet.
#[test]
fn a_face_with_many_edges_gives_all_points() {
    const N: usize = 200;
    let mut s = AppState::new();
    let (id, ()) = sketch(&mut s, |k| {
        let p: Vec<PointId> = (0..N)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / N as f64;
                k.add_point(50.0 * a.cos(), 50.0 * a.sin()).unwrap()
            })
            .collect();
        for i in 0..N {
            k.add_line(p[i], p[(i + 1) % N]).unwrap();
        }
    });
    s.extrude_sketch(id, 0, 10.0).unwrap();
    let top = flat(&s, 0, DVec3::Z);
    let hits = snap_candidates(&s, &Pick::Face(top));
    assert_eq!(hits.len(), 1 + 2 * N);
    let bodies: Vec<_> = s.bodies.iter().map(|b| &*b.solid).collect();
    for h in hits.iter().step_by(37) {
        let tol = &s.kernel.tolerance;
        let frame = planora_feature::snap_frame(&s.document, &h.snap, &bodies, tol).unwrap();
        assert_eq!(frame.origin, h.pos);
    }
}

// --- Eigenschaften (Task 8) ------------------------------------------------------------------

/// Wert der Eigenschaftszeile `label` (die erste mit dieser Bezeichnung).
fn prop<'a>(rows: &'a [(String, String)], label: &str) -> Option<&'a str> {
    rows.iter()
        .find(|(k, _)| k == label)
        .map(|(_, v)| v.as_str())
}

/// TP 7 E3: Die Eigenschaften eines BKS zeigen Fangpunkt, Ursprung, die drei Achsrichtungen,
/// Winkel und Versatz (mit Formel, wo das Feld eine hat) und die gesetzte Achsausrichtung.
#[test]
fn properties_show_snap_origin_axes_angles_offsets_and_alignment() {
    use planora_app::properties::{feature_rows, parameter_rows};
    use planora_app::sketch_view::format_number;
    use planora_i18n::{fmt_len, fmt_len_num};
    let mut w = scene();
    let id = create(&mut w);
    let s = &w.active_tab().state;
    let f = s.document.feature(id).unwrap();
    let frame = s.document.ucs_frame(id).unwrap();
    let rows = feature_rows(s, f);
    // Die Art allein (eine Kopie) sucht sich kein Feature mit gleicher Definition: ohne Lage und
    // Formeln.
    let bare = parameter_rows(s, &f.kind.clone());
    assert_eq!(prop(&bare, "Ursprung"), None);
    assert!(prop(&bare, "Z-Winkel").is_some_and(|z| !z.starts_with("15*2")));
    // Der Hinweis der Zeitachse nimmt die Zeilen des Features.
    let hover = planora_app::history_bar::hover_rows(s, f);
    assert!(hover.iter().all(|r| rows.contains(r)), "{hover:?}");
    let snap = prop(&rows, "Fangpunkt").expect("Fangpunkt");
    assert!(!snap.is_empty());
    let unit = planora_i18n::current_unit().symbol();
    let triple = |v: DVec3| {
        format!(
            "{} / {} / {} {unit}",
            fmt_len_num(v.x),
            fmt_len_num(v.y),
            fmt_len_num(v.z)
        )
    };
    assert_eq!(prop(&rows, "Ursprung"), Some(triple(frame.origin).as_str()));
    let dir = |v: DVec3| {
        format!(
            "{} / {} / {}",
            format_number(v.x, 4),
            format_number(v.y, 4),
            format_number(v.z, 4)
        )
    };
    assert_eq!(prop(&rows, "Richtung X"), Some(dir(frame.x).as_str()));
    assert_eq!(prop(&rows, "Richtung Y"), Some(dir(frame.y).as_str()));
    assert_eq!(prop(&rows, "Richtung Z"), Some(dir(frame.z).as_str()));
    // Winkel: mit Formel „15*2 = 30 °“, sonst die Zahl.
    let z = prop(&rows, "Z-Winkel").expect("Z-Winkel");
    assert!(z.starts_with("15*2") && z.contains("30"), "{z}");
    assert!(prop(&rows, "X-Winkel").is_some_and(|v| v.starts_with('0')));
    assert!(prop(&rows, "Y-Winkel").is_some());
    assert_eq!(prop(&rows, "Versatz X"), Some(fmt_len(5.0).as_str()));
    assert_eq!(prop(&rows, "Versatz Y"), Some(fmt_len(0.0).as_str()));
    assert!(prop(&rows, "Versatz Z").is_some());
    // Achsausrichtung: nur die gesetzte Z-Achse.
    assert!(prop(&rows, "Z-Achse").is_some_and(|v| !v.is_empty()));
    assert_eq!(prop(&rows, "X-Achse"), None);
    // Die Reihenfolge wie im Fenster: Fangpunkt zuerst, Achsausrichtung zuletzt.
    let pos = |label: &str| rows.iter().position(|(k, _)| k == label).unwrap();
    assert!(pos("Fangpunkt") < pos("Ursprung"));
    assert!(pos("Ursprung") < pos("Richtung X"));
    assert!(pos("Richtung Z") < pos("X-Winkel"));
    assert!(pos("Z-Winkel") < pos("Versatz X"));
    assert!(pos("Versatz Z") < pos("Z-Achse"));
}

/// TP 7 E3: Doppelklick auf den Schritt in der Zeitachse (wie im Baum, `browser::edit`) öffnet
/// das Fenster des BKS zum Bearbeiten; das alte BKS ist währenddessen ausgeblendet.
#[test]
fn double_click_on_the_timeline_step_opens_the_ucs_for_editing() {
    let mut w = scene();
    let id = create(&mut w);
    planora_app::history_bar::open_step(&mut w, id);
    let tab = w.active_tab_mut();
    let mut d = tab.ucs_dialog.take().expect("Fenster des BKS");
    assert_eq!(d.editing(), Some(id));
    assert!(tab.construct_dialog.is_none() && tab.feature_dialog.is_none());
    let _ = d.sync(&mut tab.state);
    assert_eq!(tab.state.construct_editing, Some(id));
    assert!(tab.state.ucs_markers().is_empty(), "das alte BKS ist aus");
}

/// Die Einheit wechselt bei offenem Fenster: Versätze und Winkel bleiben, die Texte folgen.
#[test]
fn changing_the_unit_keeps_offsets_and_angles() {
    let mut s = AppState::new();
    let mut d = UcsDialog::new();
    assert!(d.take_snap(&s, SnapRef::Point(PointRef::Origin)));
    d.set_text(FieldKey::VersatzX, "5");
    d.set_text(FieldKey::VersatzY, "2 mm + 1 mm");
    d.set_text(FieldKey::WinkelZ, "30");
    let _ = d.sync(&mut s);
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let _ = d.sync(&mut s);
        let (u, _) = d.definition(&s).unwrap();
        for (value, wanted) in u.offsets.iter().zip([5.0, 3.0, 0.0]) {
            assert!((value - wanted).abs() < 1e-6, "{value} statt {wanted}");
        }
        assert_eq!(u.angles[2], 30.0);
    });
}
