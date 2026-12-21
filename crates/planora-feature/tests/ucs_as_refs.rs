//! Kinder eines Benutzerkoordinatensystems als Bezug (TP 7 E3, Task 2): O, X, Y, Z, XY, XZ, YZ in
//! Skizzenebene, Ebene, Achse, Punkt, Extrusion, Drehung und BKS (harte Bezüge), eingezogen oder
//! als Ziel einer Projektion (schwache Bezüge).
//!
//! Alle Fälle nutzen das BKS an der Ecke (40, 30, 20), um X um 30° gedreht: X = (1, 0, 0),
//! Y = (0; 0,866; 0,5), Z = (0; −0,5; 0,866).

use planora_feature::planes::{
    AxisRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis, UvDirection,
};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::CurveId;
use planora_sketch::helpers::Included;
use planora_sketch::model::Sketch;

const EPS: f64 = 1e-6;
/// Genauigkeit der gerundeten Fusion-Werte.
const TABLE: f64 = 5e-3;
/// cos 30°.
const C: f64 = 0.866_025_403_784_438_6;
const O: DVec3 = DVec3::new(40.0, 30.0, 20.0);
const Y: DVec3 = DVec3::new(0.0, C, 0.5);
const Z: DVec3 = DVec3::new(0.0, -0.5, C);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn near(a: DVec3, b: DVec3, eps: f64) {
    assert!(a.distance(b) < eps, "{a} ≠ {b}");
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn add(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    assert_eq!(status(d, id), FeatureStatus::Ok, "{name}");
    id
}

/// Das BKS auf dem Konstruktionspunkt (40, 30, 20), X-Winkel 30°.
fn ucs(d: &mut Document) -> FeatureId {
    let mut u = UcsFeature::new(SnapRef::Point(PointRef::Construction(corner(d))));
    u.angles = [30.0, 0.0, 0.0];
    let id = add(d, "BKS 1", FeatureKind::Ucs(u));
    let f = d.ucs_frame(id).unwrap();
    near(f.origin, O, EPS);
    near(f.x, DVec3::X, EPS);
    near(f.y, Y, EPS);
    near(f.z, Z, EPS);
    id
}

fn offset(d: &mut Document, name: &str, base: PlaneBase, distance: f64) -> FeatureId {
    add(
        d,
        name,
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
            base,
            distance,
            to: None,
        })),
    )
}

/// Konstruktionspunkt (40, 30, 20) als Schnitt dreier Versatzebenen.
fn corner(d: &mut Document) -> FeatureId {
    let x = offset(d, "EX", PlaneBase::Standard(StandardPlane::YZ), 40.0);
    // Unser XZ zeigt nach −Y.
    let y = offset(d, "EY", PlaneBase::Standard(StandardPlane::XZ), -30.0);
    let z = offset(d, "EZ", PlaneBase::Standard(StandardPlane::XY), 20.0);
    add(
        d,
        "Ecke",
        FeatureKind::Point(PointFeature {
            def: PointDef::ThreePlanes([
                PlaneBase::Plane(x),
                PlaneBase::Plane(y),
                PlaneBase::Plane(z),
            ]),
        }),
    )
}

/// Setzt den X-Winkel des BKS.
fn turn(d: &mut Document, u: FeatureId, deg: f64) {
    d.update(u, |k| {
        if let FeatureKind::Ucs(f) = k {
            f.angles[0] = deg;
        }
    })
    .unwrap();
    d.check_invariants().unwrap();
}

fn sketch_kind(sketch: Sketch, plane: SketchPlane, copies: Vec<EdgeCopy>) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

fn rect_sketch(a: DVec2, b: DVec2) -> Sketch {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(a, b).unwrap();
    sk
}

fn body(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

#[test]
fn child_planes_and_axes_of_the_document() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let xz = d.ucs_plane(u, StandardPlane::XZ).unwrap();
    near(xz.x, DVec3::X, EPS);
    near(xz.y, Z, EPS);
    near(xz.z, -Y, EPS);
    let z = d.ucs_axis(u, StdAxis::Z).unwrap();
    near(z.point, O, EPS);
    near(z.dir, Z, EPS);
    // Für andere Features gibt es keine Kinder.
    assert_eq!(d.ucs_plane(FeatureId(1), StandardPlane::XY), None);
    assert_eq!(d.ucs_axis(FeatureId(1), StdAxis::X), None);
}

/// Skizze auf XY, XZ, YZ: der Rahmen ist der der Kinderebene, der Skizzenursprung liegt im
/// Ursprung des BKS; die Skizze folgt dem Winkel.
#[test]
fn sketches_on_the_child_planes() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    for (p, x, y, z, fusion) in [
        (StandardPlane::XY, DVec3::X, Y, Z, Z),
        (StandardPlane::XZ, DVec3::X, Z, -Y, Y),
        (StandardPlane::YZ, Y, Z, DVec3::X, DVec3::X),
    ] {
        let sk = rect_sketch(DVec2::ZERO, DVec2::new(10.0, 10.0));
        let kind = sketch_kind(sk, SketchPlane::OnUcs(u, p), vec![]);
        assert_eq!(kind.dependencies(), vec![u]);
        let s = add(&mut d, "Skizze", kind);
        let f = *d.sketch_of(s).unwrap().frame();
        near(f.origin, O, EPS);
        near(f.x, x, EPS);
        near(f.y, y, EPS);
        near(f.z, z, EPS);
        // Drehsinn wie in Fusion: XZ dort mit +Y.
        let n = planes::sketch_turn_normal(&d, s, &f, &[], &Tolerance::default());
        near(n, fusion, EPS);
        turn(&mut d, u, 0.0);
        near(d.sketch_of(s).unwrap().frame().z, p.frame().z, EPS);
        turn(&mut d, u, 30.0);
    }
}

/// `set_sketch_plane` nimmt nur ein BKS vor der Skizze.
#[test]
fn redefine_a_sketch_onto_a_child_plane() {
    let mut d = Document::new();
    let early = add(
        &mut d,
        "Früh",
        sketch_kind(
            rect_sketch(DVec2::ZERO, DVec2::ONE),
            SketchPlane::Standard(StandardPlane::XY),
            vec![],
        ),
    );
    let u = ucs(&mut d);
    let s = add(
        &mut d,
        "Spät",
        sketch_kind(
            rect_sketch(DVec2::ZERO, DVec2::ONE),
            SketchPlane::Standard(StandardPlane::XY),
            vec![],
        ),
    );
    d.set_sketch_plane(s, SketchPlane::OnUcs(u, StandardPlane::XY))
        .unwrap();
    near(d.sketch_of(s).unwrap().frame().z, Z, EPS);
    assert_eq!(
        d.set_sketch_plane(early, SketchPlane::OnUcs(u, StandardPlane::XY)),
        Err(FeatureError::ForwardReference)
    );
    let err = d
        .set_sketch_plane(s, SketchPlane::OnUcs(early, StandardPlane::XY))
        .unwrap_err();
    assert!(
        err.to_string()
            .contains(&tr!("feature-ucs-not-ucs", name = "Früh")),
        "{err}"
    );
}

#[test]
fn offset_plane_from_xy_follows() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let p = offset(&mut d, "Ebene", PlaneBase::Ucs(u, StandardPlane::XY), 10.0);
    let f = d.plane_frame(p).unwrap();
    near(f.origin, v(40.0, 25.0, 28.66), TABLE);
    near(f.z, Z, EPS);
    turn(&mut d, u, 0.0);
    near(d.plane_frame(p).unwrap().origin, v(40.0, 30.0, 30.0), EPS);
}

/// Winkelebene um eine BKS-Achse. X, 45°: Normale (0; −0,966; 0,259) wie in Fusion. Z: Bezug ist
/// XZ des BKS, wie bei der Z-Achse des Ursprungs.
#[test]
fn angle_plane_about_a_child_axis() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let angle = |d: &mut Document, a, deg| {
        let def = PlaneDef::Angle {
            axis: AxisRef::Ucs(u, a),
            angle: deg,
        };
        let id = add(d, "Ebene", FeatureKind::Plane(PlaneFeature::new(def)));
        (id, d.plane_frame(id).unwrap())
    };
    let (_, f) = angle(&mut d, StdAxis::X, 45.0);
    near(f.origin, O, EPS);
    near(f.z, v(0.0, -0.966, 0.259), TABLE);
    let (_, f) = angle(&mut d, StdAxis::Y, 0.0);
    near(f.z, Z, EPS);
    let (id, f) = angle(&mut d, StdAxis::Z, 0.0);
    near(f.z, -Y, EPS);
    let n = planes::fusion_normal(&d, &PlaneBase::Plane(id), &[], &Tolerance::default()).unwrap();
    near(n, Y, EPS);
    // Gleich orientiertes BKS im Ursprung: genau die Ergebnisse der Ursprungsachsen.
    let w = add(
        &mut d,
        "Welt",
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin))),
    );
    for a in [StdAxis::X, StdAxis::Y, StdAxis::Z] {
        let frame = |d: &mut Document, axis| {
            let kind = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle { axis, angle: 25.0 }));
            let id = add(d, "Vergleich", kind);
            d.plane_frame(id).unwrap()
        };
        let own = frame(&mut d, AxisRef::Ucs(w, a));
        let std = frame(&mut d, AxisRef::Standard(a));
        near(own.z, std.z, EPS);
        near(own.x, std.x, EPS);
    }
}

/// Lotrechte Ebene auf den Kinderebenen: wie auf den Grundebenen, im System des BKS.
#[test]
fn perpendicular_plane_on_a_child_plane() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let w = add(
        &mut d,
        "Welt",
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin))),
    );
    let perp = |d: &mut Document, base, direction| {
        let def = PlaneDef::Perpendicular {
            base: PerpBase::Flat(base),
            direction,
            distance: 7.0,
            reference: None,
        };
        let id = add(d, "Lot", FeatureKind::Plane(PlaneFeature::new(def)));
        d.plane_frame(id).unwrap()
    };
    for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
        for dir in [UvDirection::U, UvDirection::V] {
            let std = perp(&mut d, PlaneBase::Standard(p), dir);
            let own = perp(&mut d, PlaneBase::Ucs(w, p), dir);
            near(own.origin, std.origin, EPS);
            near(own.x, std.x, EPS);
            near(own.z, std.z, EPS);
            let turned = perp(&mut d, PlaneBase::Ucs(u, p), dir);
            let world = |a: DVec3| DVec3::X * a.x + Y * a.y + Z * a.z;
            near(turned.origin, O + world(std.origin), EPS);
            near(turned.z, world(std.z), EPS);
        }
    }
}

#[test]
fn point_from_the_z_axis_and_world_xy() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let p = add(
        &mut d,
        "Punkt",
        FeatureKind::Point(PointFeature {
            def: PointDef::EdgePlane(
                AxisRef::Ucs(u, StdAxis::Z),
                PlaneBase::Standard(StandardPlane::XY),
            ),
        }),
    );
    near(d.point_pos(p).unwrap(), v(40.0, 41.547, 0.0), TABLE);
    turn(&mut d, u, 0.0);
    near(d.point_pos(p).unwrap(), v(40.0, 30.0, 0.0), EPS);
}

#[test]
fn axis_through_the_origin_and_from_two_child_planes() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let a = add(
        &mut d,
        "Achse",
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPoints(PointRef::Origin, PointRef::Ucs(u)),
        }),
    );
    let l = d.axis_line(a).unwrap();
    near(l.dir, O.normalize(), EPS);
    let b = add(
        &mut d,
        "Schnitt",
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPlanes(
                PlaneBase::Ucs(u, StandardPlane::XZ),
                PlaneBase::Ucs(u, StandardPlane::YZ),
            ),
        }),
    );
    let l = d.axis_line(b).unwrap();
    assert!(l.dir.cross(Z).length() < EPS, "{}", l.dir);
    assert!((O - l.point).cross(l.dir).length() < EPS, "{}", l.point);
    turn(&mut d, u, 0.0);
    assert!(d.axis_line(b).unwrap().dir.cross(DVec3::Z).length() < EPS);
}

/// Ring um Z: Rechteck x 5–10, z 0–4 auf der XZ-Kinderebene. Er folgt dem Winkel.
#[test]
fn revolve_about_the_z_axis() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let sk = rect_sketch(DVec2::new(5.0, 0.0), DVec2::new(10.0, 4.0));
    let s = add(
        &mut d,
        "Skizze",
        sketch_kind(sk, SketchPlane::OnUcs(u, StandardPlane::XZ), vec![]),
    );
    let kind = FeatureKind::Revolve {
        sketch: s,
        profiles: ProfileSel::Index(0),
        axis: CurveId::from_index(0),
        options: Some(Box::new(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(AxisRef::Ucs(u, StdAxis::Z))),
            angle: 360.0,
            ..Default::default()
        })),
    };
    assert_eq!(kind.dependencies(), vec![u, s]);
    let r = add(&mut d, "Drehung", kind);
    let want = std::f64::consts::PI * 75.0 * 4.0;
    let center = |d: &Document| {
        let m = tessellate(body(d, r), &TessellationOptions::default()).unwrap();
        mass_properties(&m).centroid
    };
    assert!((volume(body(&d, r)) - want).abs() < 1.0);
    near(center(&d), O + Z * 2.0, 0.05);
    turn(&mut d, u, 0.0);
    assert!((volume(body(&d, r)) - want).abs() < 1.0);
    near(center(&d), O + DVec3::Z * 2.0, 0.05);
}

/// Quader 10×10 um (40, 30) von Welt-XY „Auf Objekt“ bis zur geneigten XY-Ebene: mittlere Höhe 20.
#[test]
fn extrude_to_the_xy_plane() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let s = add(
        &mut d,
        "Skizze",
        sketch_kind(
            rect_sketch(DVec2::new(35.0, 25.0), DVec2::new(45.0, 35.0)),
            SketchPlane::Standard(StandardPlane::XY),
            vec![],
        ),
    );
    let extrude = |options| FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Index(0),
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let kind = extrude(ExtrudeOptions {
        extent: Extent::ToObject {
            target: ExtentTarget::Base(PlaneBase::Ucs(u, StandardPlane::XY)),
            extend: ExtendMode::SelectedFace,
            offset: 0.0,
        },
        ..Default::default()
    });
    assert_eq!(kind.dependencies(), vec![u, s]);
    let e = add(&mut d, "Extrusion", kind);
    let top = |d: &Document| {
        let z = body(d, e).vertices.iter().map(|(_, v)| v.point.z);
        z.fold(f64::MIN, f64::max)
    };
    assert!((volume(body(&d, e)) - 2000.0).abs() < 1e-3);
    assert!(
        (top(&d) - (20.0 + 5.0 * 0.5 / C)).abs() < EPS,
        "{}",
        top(&d)
    );
    turn(&mut d, u, 0.0);
    assert!((top(&d) - 20.0).abs() < EPS, "{}", top(&d));
    // Auch als Startobjekt: von der (jetzt waagrechten) Ebene 10 mm nach oben.
    let from = add(
        &mut d,
        "Ab Objekt",
        extrude(ExtrudeOptions {
            start: ExtrudeStart::Object(PlaneBase::Ucs(u, StandardPlane::XY)),
            ..Default::default()
        }),
    );
    let zs = body(&d, from).vertices.iter().map(|(_, v)| v.point.z);
    assert!((zs.fold(f64::MAX, f64::min) - 20.0).abs() < EPS);
}

/// Drehen „Auf Objekt“ bis zu einer Kinderebene, die die Achse enthält: Viertelring.
#[test]
fn revolve_to_a_child_plane() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let sk = rect_sketch(DVec2::new(5.0, 0.0), DVec2::new(10.0, 4.0));
    let s = add(
        &mut d,
        "Skizze",
        sketch_kind(sk, SketchPlane::OnUcs(u, StandardPlane::XZ), vec![]),
    );
    let kind = FeatureKind::Revolve {
        sketch: s,
        profiles: ProfileSel::Index(0),
        axis: CurveId::from_index(0),
        options: Some(Box::new(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(AxisRef::Ucs(u, StdAxis::Z))),
            extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Ucs(
                u,
                StandardPlane::YZ,
            ))),
            ..Default::default()
        })),
    };
    let r = add(&mut d, "Drehung", kind);
    let want = std::f64::consts::PI * 75.0;
    let got = volume(body(&d, r));
    assert!((got - want).abs() < 1.0, "{got} statt {want}");
}

/// Ein BKS auf dem Ursprung eines BKS, ausgerichtet an dessen Achsen und Ebenen.
#[test]
fn a_ucs_on_a_ucs() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let mut f = UcsFeature::new(SnapRef::Point(PointRef::Ucs(u)));
    f.z_axis = Some(DirRef::Axis(AxisRef::Ucs(u, StdAxis::Y)));
    f.x_axis = Some(DirRef::Plane(PlaneBase::Ucs(u, StandardPlane::XY)));
    let deps = f.dependencies();
    assert!(!deps.is_empty() && deps.iter().all(|x| *x == u), "{deps:?}");
    let w = add(&mut d, "BKS 2", FeatureKind::Ucs(f));
    let g = d.ucs_frame(w).unwrap();
    near(g.origin, O, EPS);
    near(g.z, Y, EPS);
    near(g.x, Z, EPS);
    turn(&mut d, u, 0.0);
    near(d.ucs_frame(w).unwrap().z, DVec3::Y, EPS);
    // Kein Kreis: Das erste BKS kann nicht auf dem zweiten oder auf sich selbst sitzen.
    for target in [w, u] {
        let err = d.update(u, |k| {
            if let FeatureKind::Ucs(f) = k {
                f.snap = SnapRef::Point(PointRef::Ucs(target));
            }
        });
        assert_eq!(err.unwrap_err(), FeatureError::ForwardReference);
    }
}

/// Review Focus 1: Unterdrückt überspringt die harten Abhängigen mit dem Namen des BKS, Löschen
/// samt Abhängigen nimmt sie mit; vor das BKS lassen sie sich nicht schieben.
#[test]
fn suppress_delete_and_move_like_planes() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let p = offset(&mut d, "Ebene", PlaneBase::Ucs(u, StandardPlane::XY), 10.0);
    let s = add(
        &mut d,
        "Skizze",
        sketch_kind(
            rect_sketch(DVec2::new(5.0, 0.0), DVec2::new(10.0, 4.0)),
            SketchPlane::OnUcs(u, StandardPlane::XZ),
            vec![],
        ),
    );
    let r = add(
        &mut d,
        "Drehung",
        FeatureKind::Revolve {
            sketch: s,
            profiles: ProfileSel::Index(0),
            axis: CurveId::from_index(0),
            options: Some(Box::new(RevolveOptions {
                axis: Some(RevolveAxisRef::Axis(AxisRef::Ucs(u, StdAxis::Z))),
                angle: 360.0,
                ..Default::default()
            })),
        },
    );
    d.set_suppressed(u, true).unwrap();
    for id in [p, s, r] {
        match status(&d, id) {
            FeatureStatus::Skipped(m) => assert!(id == r || m.contains("BKS 1"), "{m}"),
            other => panic!("{other:?}"),
        }
    }
    d.check_invariants().unwrap();
    d.set_suppressed(u, false).unwrap();
    for id in [p, s, r] {
        assert_eq!(status(&d, id), FeatureStatus::Ok);
    }
    let refused = |r: Result<RecomputeReport, FeatureError>| match r {
        Err(FeatureError::MoveRefused(m)) => m,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        refused(d.move_steps(&[p], DropTarget::Before(u), DropGroup::Outside)),
        MoveRefusal::ParentAfter { step: p, parent: u }
    );
    assert_eq!(
        refused(d.move_steps(&[u], DropTarget::End, DropGroup::Outside)),
        MoveRefusal::ChildBefore { step: u, child: p }
    );
    assert!(d.delete(u).is_err());
    assert_eq!(d.delete_with_dependents(u).unwrap(), vec![u, p, s, r]);
    d.check_invariants().unwrap();
}

/// Ein Bezug auf ein Feature, das kein BKS ist, ist ein Fehler mit seinem Namen.
#[test]
fn a_child_of_another_feature_is_an_error() {
    let mut d = Document::new();
    let e = offset(
        &mut d,
        "Falsch",
        PlaneBase::Standard(StandardPlane::XY),
        5.0,
    );
    let kinds = [
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
            base: PlaneBase::Ucs(e, StandardPlane::XY),
            distance: 1.0,
            to: None,
        })),
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
            axis: AxisRef::Ucs(e, StdAxis::X),
            angle: 1.0,
        })),
        FeatureKind::Point(PointFeature {
            def: PointDef::AtPoint(PointRef::Ucs(e)),
        }),
        sketch_kind(
            rect_sketch(DVec2::ZERO, DVec2::ONE),
            SketchPlane::OnUcs(e, StandardPlane::XY),
            vec![],
        ),
    ];
    for k in kinds {
        let id = d.add_feature("X", k).unwrap();
        match status(&d, id) {
            FeatureStatus::Error(m) => {
                assert!(
                    m.contains(&tr!("feature-ucs-not-ucs", name = "Falsch")),
                    "{m}"
                )
            }
            s => panic!("{s:?}"),
        }
    }
}

/// Einbeziehen: O ist ein Punkt, X eine Linie mittig auf O, XY die vier Randlinien nach der Regel
/// der Konstruktionsebene (Mitte: Fußpunkt des Weltursprungs).
#[test]
fn include_origin_axis_and_plane() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let at = d.features().len();
    let get = |r: &IncludeRef| included_pieces(&d, at, &Frame::WORLD, r).unwrap();
    let h = include_plane_half(&[]);
    let [Included::Point(o)] = get(&IncludeRef::UcsOrigin(u))[..] else {
        panic!()
    };
    near(o, O, EPS);
    let [Included::Line(a, b)] = get(&IncludeRef::UcsAxis(u, StdAxis::Y))[..] else {
        panic!()
    };
    near(a, O - Y * h, EPS);
    near(b, O + Y * h, EPS);
    // Dieselbe Ebene als Konstruktionsebene (Versatz 0) gibt dasselbe Rechteck.
    let r = IncludeRef::Plane(PlaneId::Ucs(u, StandardPlane::XY));
    let own = get(&r);
    let p = offset(&mut d, "Ebene", PlaneBase::Ucs(u, StandardPlane::XY), 0.0);
    let plane = IncludeRef::Plane(PlaneId::Feature(p));
    let want = included_pieces(&d, at + 1, &Frame::WORLD, &plane).unwrap();
    assert_eq!(own.len(), 4);
    assert_eq!(own, want);
    // Vor dem BKS im Verlauf gibt es nichts.
    let i = d.index_of(u).unwrap();
    for r in [
        r,
        IncludeRef::UcsOrigin(u),
        IncludeRef::UcsAxis(u, StdAxis::X),
    ] {
        assert!(included_pieces(&d, i, &Frame::WORLD, &r).is_none());
    }
}

/// Eingezogen ist das BKS ein schwacher Bezug: Die Linie folgt; gelöscht bleibt sie mit Warnung.
#[test]
fn an_included_child_is_a_weak_reference() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let mut copies = vec![];
    let r = IncludeRef::UcsOrigin(u);
    let pieces = included_pieces(&d, d.features().len(), &Frame::WORLD, &r).unwrap();
    let point = sk.add_included(&pieces[0]).unwrap().points[0];
    copies.push(EdgeCopy {
        target: CopyTarget::Point(point),
        source: CopySource::Include(r),
        piece: 0,
        of: 1,
    });
    let r = IncludeRef::UcsAxis(u, StdAxis::Z);
    let pieces = included_pieces(&d, d.features().len(), &Frame::WORLD, &r).unwrap();
    let line = sk.add_included(&pieces[0]).unwrap();
    copies.push(EdgeCopy {
        target: CopyTarget::Curve(line.curves[0]),
        source: CopySource::Include(r),
        piece: 0,
        of: 1,
    });
    let s = add(
        &mut d,
        "Skizze",
        sketch_kind(sk, SketchPlane::Standard(StandardPlane::XY), copies),
    );
    let f = d.feature(s).unwrap();
    assert!(f.warning().is_none(), "{:?}", f.warning());
    assert!(f.kind.dependencies().is_empty());
    assert_eq!(f.kind.weak_dependencies(), vec![u]);
    assert!(d.chain(s).contains(&u));
    let dir = |d: &Document| {
        let (c, t0, t1) = d.sketch_of(s).unwrap().curve_world(line.curves[0]).unwrap();
        (c.point(t1) - c.point(t0)).normalize()
    };
    near(dir(&d), Z, EPS);
    turn(&mut d, u, 0.0);
    near(dir(&d), DVec3::Z, EPS);
    d.delete(u).unwrap();
    let f = d.feature(s).expect("die Skizze bleibt");
    assert_eq!(f.status, FeatureStatus::Ok);
    let w = f.warning().unwrap_or_default().to_string();
    assert!(
        w.contains(&tr!("feature-sketch-projection-lost", count = 2)),
        "{w}"
    );
    near(dir(&d), DVec3::Z, EPS);
    near(d.sketch_of(s).unwrap().point_xyz(point).unwrap(), O, EPS);
}

/// Kinderebenen als Ziel von „Auf Fläche projizieren“ und „Schnittkurve“, Kinderachse als Achse
/// des Drehprofils: schwache Bezüge, vor dem BKS verloren.
#[test]
fn child_planes_as_projection_targets() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let at = d.features().len();
    let i = d.index_of(u).unwrap();
    let corner = d.features()[i - 1].id;
    let spec = SurfaceProjection {
        sources: vec![CurveSource::ConstructionPoint(corner)],
        faces: vec![FaceTarget::Plane(PlaneId::Ucs(u, StandardPlane::YZ))],
        kind: ProjectType::ClosestPoint,
    };
    let tol = Tolerance::default();
    let late = DocView::new(&d, at, Frame::WORLD);
    let got = project_to_surface(&late, &spec, &tol, SURFACE_PROJECT_BUDGET).unwrap();
    assert_eq!(got.len(), 1);
    let early = DocView::new(&d, i, Frame::WORLD);
    assert_eq!(
        project_to_surface(&early, &spec, &tol, SURFACE_PROJECT_BUDGET),
        Err(planora_feature::surface_project::ProjectError::Lost)
    );
    let source = CopySource::OnSurface(spec);
    assert_eq!(source.origins(), vec![u]);
    let cut = CopySource::Intersection(IntersectionSpec {
        curves: vec![],
        targets: vec![IntersectTarget::Plane(PlaneId::Ucs(u, StandardPlane::XY))],
    });
    assert_eq!(cut.origins(), vec![u]);
    let spun = CopySource::SpunProfile(SpunSpec {
        selection: SpunSelection::Bodies(vec![]),
        axis: SpunAxis::Ref(AxisRef::Ucs(u, StdAxis::Z)),
        tolerance: 0.1,
        flip: false,
    });
    assert_eq!(spun.origins(), vec![u]);
}

/// Als Richtung einer Analyse gilt die Normale der Kinderebene.
#[test]
fn pull_direction_from_a_child_plane() {
    let mut d = Document::new();
    let u = ucs(&mut d);
    let r = DirectionRef::Plane(PlaneBase::Ucs(u, StandardPlane::XY));
    let dir = resolve_direction(&d, &r, &[], &Tolerance::default()).unwrap();
    near(dir, Z, EPS);
}
