//! Elliptische Zylinder und Kegel (TP 9 E3) als Bezug: Achse, Richtung, Ausrichten, Drehachse,
//! Konstruktionsebenen und Umriss. Die Körper kommen aus `Solid::scaled`.

use planora_drawing::dimension::GeoRef;
use planora_feature::planes::{PerpBase, PlaneBase, PlaneDef, PlaneFeature, UvDirection};
use planora_feature::ucs::{DirRef, FaceAt, SnapRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Kernel, Solid, Surface};
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use planora_sketch::helpers::ProjectStyle;
use planora_sketch::{CurveKind, Sketch};
use std::f64::consts::TAU;
use std::sync::Arc;

const EPS: f64 = 1e-9;
const LINKED: ProjectStyle = ProjectStyle {
    construction: false,
};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn is_mantle(s: &Surface) -> bool {
    s.is_elliptic()
}

fn mantle(s: &Solid) -> &Surface {
    let mut all = s.faces.iter().filter(|(_, f)| is_mantle(&f.surface));
    &all.next().unwrap().1.surface
}

/// Zylinder (`cone == false`) oder Kegel, quer gestreckt, verschoben und auf Wunsch gekippt.
fn body(cone: bool, tilted: bool) -> Solid {
    let k = AnalyticKernel::default();
    let round = if cone {
        k.make_cone(5.0, 12.0)
    } else {
        k.make_cylinder(5.0, 12.0)
    }
    .unwrap();
    let turn = if tilted {
        DMat4::from_rotation_x(0.5) * DMat4::from_rotation_y(0.3)
    } else {
        DMat4::IDENTITY
    };
    round
        .scaled(DVec3::ZERO, DVec3::new(1.0, 0.4, 1.0))
        .unwrap()
        .transformed(&(DMat4::from_translation(DVec3::new(20.0, 7.0, 3.0)) * turn))
        .unwrap()
}

/// Dokument mit dem Körper; dazu sein Mantel als Verweis und als Fläche.
fn doc(cone: bool, tilted: bool) -> (Document, FeatureId, FaceRef, Surface) {
    let mut d = Document::new();
    let shape = Arc::new(StepShape::with_solid(
        String::new(),
        1e-6,
        body(cone, tilted),
    ));
    let name = "Oval".to_string();
    let id = d
        .add_step_bodies(vec![NewStepBody { name, shape }])
        .unwrap()[0];
    let (face, surface) = {
        let bodies = d.visible_bodies();
        let solid = bodies[0].solid;
        let (face, f) = solid
            .faces
            .iter()
            .find(|(_, f)| is_mantle(&f.surface))
            .unwrap();
        (
            FaceRef::from_face(solid, face, &tol()).unwrap(),
            f.surface.clone(),
        )
    };
    (d, id, face, surface)
}

/// Prüft `f` an Zylinder und Kegel, gerade und gekippt.
fn each(f: impl Fn(Document, FeatureId, FaceRef, Surface)) {
    for (cone, tilted) in [(false, false), (false, true), (true, false), (true, true)] {
        let (d, id, face, surface) = doc(cone, tilted);
        f(d, id, face, surface);
    }
}

fn ok(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
}

#[test]
fn the_axis_runs_through_an_elliptic_face() {
    each(|mut d, _, face, surface| {
        let axis = FeatureKind::Axis(AxisFeature {
            def: AxisDef::Revolved(face),
        });
        let id = d.add_feature("Achse", axis).unwrap();
        ok(&d, id);
        let line = d.axis_line(id).unwrap();
        let frame = surface.frame();
        assert!(line.dir.cross(frame.z).length() < EPS);
        assert!((line.point - frame.origin).cross(frame.z).length() < EPS);
        let (lo, hi) = line.span.unwrap();
        // Fläche 0 bis 12, wie bei runden Flächen je Seite um die Hälfte verlängert.
        assert!(
            (lo + 6.0).abs() < 1e-6 && (hi - 18.0).abs() < 1e-6,
            "{lo} … {hi}"
        );
    });
}

#[test]
fn directions_and_the_coordinate_system_take_an_elliptic_face() {
    each(|mut d, _, face, surface| {
        let z = surface.frame().z;
        {
            let bodies = d.visible_bodies();
            let solids: Vec<&Solid> = bodies.iter().map(|b| b.solid).collect();
            let reference = DirectionRef::Face(face.clone());
            let dir = resolve_direction(&d, &reference, &solids, &tol()).unwrap();
            assert!(dir.distance(z) < EPS);
            let found = solids[0].faces.iter().find(|(_, f)| is_mantle(&f.surface));
            assert!(direction_kind_ok(solids[0], found.unwrap().0));
        }
        let mut ucs = UcsFeature::new(SnapRef::Face {
            face: face.clone(),
            at: FaceAt::AxisMiddle,
        });
        ucs.z_axis = Some(DirRef::Revolved(face));
        let id = d.add_feature("BKS", FeatureKind::Ucs(ucs)).unwrap();
        ok(&d, id);
        let frame = d.ucs_frame(id).unwrap();
        assert!(frame.z.distance(z) < EPS);
        let middle = surface.frame().origin + z * 6.0;
        assert!(frame.origin.distance(middle) < 1e-6, "{}", frame.origin);
    });
}

#[test]
fn bodies_turn_about_and_align_to_an_elliptic_axis() {
    each(|mut d, id, face, surface| {
        let bodies = vec![BodyRef {
            feature: id,
            index: 0,
        }];
        let frame = *surface.frame();
        let motion = Motion::Rotate {
            axis: LineRef::Revolved(face.clone()),
            angle_deg: 90.0,
        };
        let turned = FeatureKind::MoveBodies(BodyMove {
            bodies: bodies.clone(),
            motion,
        });
        let turned = d.add_feature("Drehen", turned).unwrap();
        ok(&d, turned);
        let after = *mantle(d.visible_bodies()[0].solid).frame();
        assert!(after.origin.distance(frame.origin) < EPS);
        assert!(after.z.distance(frame.z) < EPS && after.x.dot(frame.x).abs() < EPS);

        // Wie bei einer runden Fläche: Bezug ist die Gerade der Achse.
        let list = d.visible_bodies();
        let solids: Vec<&Solid> = list.iter().map(|b| b.solid).collect();
        let at = align_frame(&d, &AlignRef::Face(face), &solids, &tol()).unwrap();
        assert_eq!(at.kind, AlignKind::Axis);
        assert!(at.z.cross(frame.z).length() < EPS);
        assert!((at.origin - frame.origin).cross(frame.z).length() < EPS);
    });
}

/// Rahmen der Ebene `def`.
fn plane(d: &mut Document, def: PlaneDef) -> Frame {
    let feature = PlaneFeature::new(def);
    let id = d.add_feature("Ebene", FeatureKind::Plane(feature)).unwrap();
    ok(d, id);
    d.plane_frame(id).unwrap()
}

#[test]
fn a_tangent_plane_touches_the_elliptic_face_from_outside() {
    each(|mut d, _, face, surface| {
        for angle in [0.0, 35.0, 90.0, 200.0] {
            let def = PlaneDef::Tangent {
                face: face.clone(),
                base: PlaneBase::Standard(StandardPlane::XZ),
                angle,
            };
            let f = plane(&mut d, def);
            let (u, v) = surface.project(f.origin);
            assert!(surface.point(u, v).distance(f.origin) < EPS);
            let highest = (0..720)
                .flat_map(|i| [0.0, 11.0].map(|v| surface.point(TAU * i as f64 / 720.0, v)))
                .map(|p| (p - f.origin).dot(f.z))
                .fold(f64::NEG_INFINITY, f64::max);
            assert!(highest.abs() < 1e-4, "{angle}°: {highest}");
        }
    });
}

#[test]
fn a_perpendicular_plane_stands_on_the_elliptic_face() {
    each(|mut d, _, face, surface| {
        let make = |direction, distance| PlaneDef::Perpendicular {
            base: PerpBase::Curved(face.clone()),
            direction,
            distance,
            reference: None,
        };
        let start = plane(&mut d, make(UvDirection::U, 0.0));
        let moved = plane(&mut d, make(UvDirection::U, 3.0));
        for f in [&start, &moved] {
            let (u, v) = surface.project(f.origin);
            assert!(surface.point(u, v).distance(f.origin) < EPS);
            assert!(surface.normal(u, v).dot(f.z).abs() < EPS);
            assert!(surface.frame().z.dot(f.z).abs() < EPS);
        }
        // Der Abstand zählt als Bogenlänge auf der Ellipse.
        let (a, v) = surface.project(start.origin);
        let (b, _) = surface.project(moved.origin);
        let sweep = (b - a).rem_euclid(TAU);
        let n = 20_000;
        let at = |i: usize| surface.point(a + sweep * i as f64 / n as f64, v);
        let length: f64 = (0..n).map(|i| at(i).distance(at(i + 1))).sum();
        assert!((length - 3.0).abs() < 1e-6, "{length}");

        // Negativ läuft es zurück.
        let back = plane(&mut d, make(UvDirection::U, -3.0));
        let (c, _) = surface.project(back.origin);
        assert!((a - c).rem_euclid(TAU) < 3.0, "{a} {c}");

        let across = plane(&mut d, make(UvDirection::V, 1.5));
        assert!(across.z.distance(surface.frame().z) < EPS);
        let h = (across.origin - start.origin).dot(across.z);
        assert!((h - 1.5).abs() < EPS, "{h}");
    });
}

/// Drehachse eines Profils: nur Zylinder, wie bei runden Flächen.
#[test]
fn a_profile_revolves_about_an_elliptic_cylinder() {
    let (mut d, _, face, _) = doc(false, false);
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Skizze", tol());
    // Die Achse steht bei x = 20, y = 7: Das Profil liegt parallel zu ihr.
    let p = [(30.0, 4.0), (34.0, 4.0), (34.0, 9.0), (30.0, 9.0)]
        .map(|(x, y)| sk.add_point(x, y).unwrap());
    let lines: Vec<_> = (0..4)
        .map(|i| sk.add_line(p[i], p[(i + 1) % 4]).unwrap())
        .collect();
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XZ),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze", sketch).unwrap();
    let options = RevolveOptions {
        axis: Some(RevolveAxisRef::CylinderFace(face)),
        extent: RevolveExtent::Angle,
        angle: 90.0,
        ..Default::default()
    };
    let kind = FeatureKind::Revolve {
        sketch,
        profiles: ProfileSel::Index(0),
        axis: lines[0],
        options: Some(Box::new(options)),
    };
    let id = d.add_feature("Drehen", kind).unwrap();
    ok(&d, id);
}

/// Der Umriss kommt als zwei Strecken in die Skizze, auch auf einer schräg liegenden Ebene (T-B20).
#[test]
fn outlines_of_elliptic_faces_go_into_a_sketch() {
    let tilted = Frame::from_origin_normal(DVec3::ZERO, DVec3::new(0.0, 0.8, 0.6));
    for (cone, frame) in [false, true]
        .into_iter()
        .flat_map(|c| [(c, StandardPlane::XZ.frame()), (c, tilted)])
    {
        let s = body(cone, false);
        let face = s
            .faces
            .iter()
            .find(|(_, f)| is_mantle(&f.surface))
            .unwrap()
            .0;
        let pieces = planora_kernel::silhouette(&s, face, frame.z, &tol()).unwrap();
        assert_eq!(pieces.len(), 2);
        let mut sk = Sketch::new(frame, "Skizze", tol());
        for p in &pieces {
            let c = sk
                .add_projected_curve(&p.curve, p.t0, p.t1, LINKED)
                .unwrap();
            let line = sk.curves().find(|(id, _)| *id == c).unwrap().1;
            assert!(matches!(line.kind, CurveKind::Line { .. }));
        }
    }
}

/// Ein Durchmesser oder Radius ist an einer elliptischen Fläche kein Maß: benannte Ablehnung.
#[test]
fn an_elliptic_face_has_no_diameter() {
    let (d, _, _, _) = doc(false, false);
    let bodies = d.visible_bodies();
    let solid = bodies[0].solid;
    let face = solid
        .faces
        .iter()
        .find(|(_, f)| is_mantle(&f.surface))
        .unwrap()
        .0;
    let r = GeoRef::Face(geo_ref_for_face(solid, face, &tol()).unwrap());
    let e = resolve_geo(&[solid], &r, &tol()).unwrap_err();
    assert!(e.to_string().contains(&tr!("feature-geo-face-kind")), "{e}");
}
