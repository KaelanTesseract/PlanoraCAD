//! Grenztyp „Auf Objekt“ der Drehung (TP 5b, Task 5): Ebene durch die Achse, Eckpunkt, Fehlerfälle.
//! Profil: Rechteck x 10..20, y 0..10 auf XY, Achse = Skizzenlinie (0,0)–(0,10) (die y-Achse); die
//! volle Drehung hat das Volumen 3000π.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::CurveId;
use planora_sketch::model::Sketch;

const PI: f64 = std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn assert_vol(s: &Solid, want: f64) {
    let got = volume(s);
    assert!((got - want).abs() <= want * 1e-3, "{got} statt {want}");
}

fn base() -> (Document, FeatureId, CurveId) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(0.0, 10.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(20.0, 10.0))
        .unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (d, s, axis)
}

fn to_object(t: ExtentTarget) -> RevolveOptions {
    RevolveOptions {
        extent: RevolveExtent::ToObject(t),
        ..Default::default()
    }
}

fn revolve(d: &mut Document, s: FeatureId, axis: CurveId, o: RevolveOptions) -> FeatureId {
    d.add_feature(
        "Drehen 1",
        FeatureKind::Revolve {
            sketch: s,
            profiles: ProfileSel::Index(0),
            axis,
            options: Some(Box::new(o)),
        },
    )
    .unwrap()
}

fn body_of(d: &Document, e: FeatureId) -> &Solid {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let b: Vec<_> = d
        .visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .collect();
    assert_eq!(b.len(), 1);
    b[0].solid
}

fn assert_error(d: &Document, e: FeatureId, key_text: &str) {
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(!key_text.is_empty() && m.contains(key_text), "{m}"),
        s => panic!("{s:?}"),
    }
}

/// Konstruktionsebene durch die y-Achse, um `deg` gegen XY gedreht.
fn plane_about_y(d: &mut Document, deg: f64) -> FeatureId {
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
            axis: planes::AxisRef::Standard(planes::StdAxis::Y),
            angle: deg,
        })),
    )
    .unwrap()
}

fn plane_target(id: FeatureId) -> ExtentTarget {
    ExtentTarget::Base(PlaneBase::Plane(id))
}

#[test]
fn to_object_plane_through_axis_takes_the_first_half_plane() {
    // Ebene ±60° gegen XY gedreht: Die Halbebenen liegen bei {60°, 120°} gegenüber dem Profil;
    // das Vorzeichen der Ebene und ROTATION_SIGN legen fest, welche zuerst kommt.
    let (mut d, s, axis) = base();
    let plus = plane_about_y(&mut d, 60.0);
    let minus = plane_about_y(&mut d, -60.0);
    let a = revolve(&mut d, s, axis, to_object(plane_target(plus)));
    let b = revolve(&mut d, s, axis, to_object(plane_target(minus)));
    let (want_a, want_b) = if ROTATION_SIGN > 0.0 {
        (500.0, 1000.0)
    } else {
        (1000.0, 500.0)
    };
    assert_vol(body_of(&d, a), want_a * PI);
    assert_vol(body_of(&d, b), want_b * PI);
}

#[test]
fn to_object_plane_in_the_profile_plane_is_a_named_error() {
    let (mut d, s, axis) = base();
    let t = ExtentTarget::Base(PlaneBase::Standard(StandardPlane::XY));
    let r = revolve(&mut d, s, axis, to_object(t));
    assert_error(&d, r, &tr!("revolve-target-in-profile-plane"));
}

#[test]
fn to_object_plane_not_through_the_axis_is_a_named_error() {
    // YZ-Ebene um 5 mm in x versetzt: parallel zur Achse, aber nicht durch sie.
    let (mut d, s, axis) = base();
    let p = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::YZ),
                distance: 5.0,
                to: None,
            })),
        )
        .unwrap();
    let r = revolve(&mut d, s, axis, to_object(plane_target(p)));
    assert_error(&d, r, &tr!("revolve-target-not-through-axis"));
}

/// Quader mit einer Ecke bei `at` (Größe 5); liefert den Verweis auf diese Ecke.
fn vertex_at(d: &mut Document, at: DVec3) -> ExtentTarget {
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 5.0),
                origin: at,
            },
        )
        .unwrap();
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cube)
        .unwrap()
        .solid
        .clone();
    let mut roles: Vec<String> = solid
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect();
    roles.sort();
    roles.dedup();
    let tol = Tolerance::default();
    for a in &roles {
        for b in &roles {
            if a == b {
                continue;
            }
            let edge = EdgeRef {
                a: FaceRef {
                    origin: cube.0,
                    role: a.clone(),
                    hint: at,
                },
                b: FaceRef {
                    origin: cube.0,
                    role: b.clone(),
                    hint: at,
                },
                hint: at,
            };
            let Ok(found) = resolve_edge(&[&solid], &edge, &tol) else {
                continue;
            };
            let e = &solid.edges[found.edge];
            for end in [false, true] {
                let p = solid.vertices[if end { e.end } else { e.start }].point;
                if (p - at).length() < 1e-6 {
                    return ExtentTarget::Vertex(VertexRef { edge, end });
                }
            }
        }
    }
    panic!("keine Ecke bei {at:?}");
}

#[test]
fn to_object_vertex_gives_the_angle_to_its_half_plane() {
    // 90° in Drehrichtung: Die Ecke liegt bei (0, 0, −10·ROTATION_SIGN); 270° gegenüber.
    let (mut d, s, axis) = base();
    let near = vertex_at(&mut d, DVec3::new(0.0, 0.0, -10.0 * ROTATION_SIGN));
    let a = revolve(&mut d, s, axis, to_object(near));
    assert_vol(body_of(&d, a), 750.0 * PI);

    let (mut d, s, axis) = base();
    let far = vertex_at(&mut d, DVec3::new(0.0, 0.0, 10.0 * ROTATION_SIGN));
    let b = revolve(&mut d, s, axis, to_object(far));
    assert_vol(body_of(&d, b), 2250.0 * PI);
}

#[test]
fn to_object_vertex_on_the_axis_is_a_named_error() {
    let (mut d, s, axis) = base();
    let on_axis = vertex_at(&mut d, DVec3::ZERO);
    let r = revolve(&mut d, s, axis, to_object(on_axis));
    assert_error(&d, r, &tr!("revolve-target-on-axis"));
}

#[test]
fn to_object_curved_face_is_refused_by_name() {
    let (mut d, s, axis) = base();
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 2.0,
                height: 5.0,
                origin: DVec3::new(0.0, 0.0, -20.0),
            },
        )
        .unwrap();
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cyl)
        .unwrap()
        .solid
        .clone();
    let role = solid
        .faces
        .iter()
        .find_map(|(_, f)| match f.surface {
            Surface::Cylinder { .. } => f.tag.as_ref().map(|t| t.role.clone()),
            _ => None,
        })
        .unwrap();
    let face = FaceRef {
        origin: cyl.0,
        role,
        hint: DVec3::new(2.0, 0.0, -18.0),
    };
    let r = revolve(
        &mut d,
        s,
        axis,
        to_object(ExtentTarget::Base(PlaneBase::Face(face))),
    );
    assert_error(&d, r, &tr!("revolve-target-unsupported"));
}

#[test]
fn to_object_with_two_sides_uses_opposite_directions() {
    // Seite 1: Ebene bei 60° in Drehrichtung, Seite 2: YZ-Ebene (90°) in Gegenrichtung: 150°.
    let (mut d, s, axis) = base();
    let sixty = plane_about_y(&mut d, 60.0 * ROTATION_SIGN);
    let o = RevolveOptions {
        extent: RevolveExtent::ToObject(plane_target(sixty)),
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Standard(
                StandardPlane::YZ,
            ))),
            angle: 0.0,
        }),
        ..Default::default()
    };
    let r = revolve(&mut d, s, axis, o);
    assert_vol(body_of(&d, r), 1250.0 * PI);
}

/// Kleinster und größter Punkt des Netzes (die Bogenmitte ist keine Ecke des Körpers).
fn bounds(s: &Solid) -> (DVec3, DVec3) {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    let mesh = tessellate(s, &options).unwrap();
    mesh.positions.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

fn assert_near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 0.05, "{what}: {got} statt {want}");
}

fn angle(deg: f64) -> RevolveOptions {
    RevolveOptions {
        extent: RevolveExtent::Angle,
        angle: deg,
        ..Default::default()
    }
}

#[test]
fn fusion_partial_plus_90_turns_towards_plus_z() {
    // In Fusion gemessen (2026-12-16): +90° um die y-Achse ergibt z 0..+20 mm, −90° z −20..0.
    let (mut d, s, axis) = base();
    let plus = revolve(&mut d, s, axis, angle(90.0));
    let (lo, hi) = bounds(body_of(&d, plus));
    assert_near(lo.z, 0.0, "+90° z min");
    assert_near(hi.z, 20.0, "+90° z max");

    let (mut d, s, axis) = base();
    let minus = revolve(&mut d, s, axis, angle(-90.0));
    let (lo, hi) = bounds(body_of(&d, minus));
    assert_near(lo.z, -20.0, "−90° z min");
    assert_near(hi.z, 0.0, "−90° z max");
}

#[test]
fn fusion_plane_at_plus_60_about_y_has_the_measured_normal() {
    // In Fusion gemessen: „Ebene unter Winkel“ +60° um die y-Achse, Bezug XY, Normale
    // (0,866; 0; 0,5).
    let (mut d, _, _) = base();
    let p = plane_about_y(&mut d, 60.0);
    let n = d.plane_frame(p).unwrap().z;
    let want = DVec3::new(60f64.to_radians().sin(), 0.0, 0.5);
    assert!((n - want).length() < 1e-9, "{n:?}");
}

#[test]
fn fusion_to_object_plus_60_plane_gives_120_degrees_on_the_plus_z_side() {
    // In Fusion gemessen: Ebene +60° ⇒ 3,1416 cm³ (120°), x −10..20, z 0..20 mm;
    // Ebene −60° ⇒ 1,5708 cm³ (60°), z 0..17,32 mm.
    let (mut d, s, axis) = base();
    let plus = plane_about_y(&mut d, 60.0);
    let a = revolve(&mut d, s, axis, to_object(plane_target(plus)));
    assert_vol(body_of(&d, a), 3141.59);
    let (lo, hi) = bounds(body_of(&d, a));
    assert_near(lo.x, -10.0, "+60 x min");
    assert_near(hi.x, 20.0, "+60 x max");
    assert_near(lo.z, 0.0, "+60 z min");
    assert_near(hi.z, 20.0, "+60 z max");

    let (mut d, s, axis) = base();
    let minus = plane_about_y(&mut d, -60.0);
    let b = revolve(&mut d, s, axis, to_object(plane_target(minus)));
    assert_vol(body_of(&d, b), 1570.80);
    let (lo, hi) = bounds(body_of(&d, b));
    assert_near(lo.z, 0.0, "−60 z min");
    assert_near(hi.z, 20.0 * 60f64.to_radians().sin(), "−60 z max");
}

// --- Drehsinn nach der Skizzennormalen wie in Fusion (TP 5c, Task 1, Spec §5.1).
// Ein positiver Winkel schwenkt das Profil zuerst zur Skizzennormalen; die Richtung der Achslinie
// und die Seite des Profils ändern daran nichts.

/// Skizze auf `plane` mit dem Rechteck `x0..x1` × `y0..y1` und der Achslinie `a`–`b` (Skizzen-
/// koordinaten).
fn sketch_on(
    d: &mut Document,
    plane: SketchPlane,
    frame: Frame,
    rect: (f64, f64, f64, f64),
    axis: ((f64, f64), (f64, f64)),
) -> (FeatureId, CurveId) {
    let mut sk = Sketch::new(frame, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(axis.0.0, axis.0.1).unwrap(),
        sk.add_point(axis.1.0, axis.1.1).unwrap(),
    );
    let line = sk.add_line(p, q).unwrap();
    sk.set_construction(line, true).unwrap();
    sk.add_rectangle(DVec2::new(rect.0, rect.2), DVec2::new(rect.1, rect.3))
        .unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane,
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (s, line)
}

fn assert_range(got: (f64, f64), want: (f64, f64)) {
    assert!(
        (got.0 - want.0).abs() < 0.05 && (got.1 - want.1).abs() < 0.05,
        "{got:?} statt {want:?}"
    );
}

/// 90°-Drehung des Rechtecks auf XY (x 10..20, y 0..10) um die Linie `axis`.
fn turn_on_xy(rect: (f64, f64, f64, f64), axis: ((f64, f64), (f64, f64))) -> (Document, FeatureId) {
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::XY),
        Frame::WORLD,
        rect,
        axis,
    );
    let r = revolve(&mut d, s, line, angle(90.0));
    (d, r)
}

#[test]
fn fusion_reversed_axis_line_still_turns_towards_plus_z() {
    let (d, r) = turn_on_xy((10.0, 20.0, 0.0, 10.0), ((0.0, 10.0), (0.0, 0.0)));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    assert_range((bounds(b).0.z, bounds(b).1.z), (0.0, 20.0));
}

#[test]
fn fusion_profile_left_of_the_axis_turns_towards_plus_z() {
    let (d, r) = turn_on_xy((-20.0, -10.0, 0.0, 10.0), ((0.0, 0.0), (0.0, 10.0)));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.z, hi.z), (0.0, 20.0));
    assert_range((lo.x, hi.x), (-20.0, 0.0));
}

#[test]
fn fusion_sketch_on_xz_turns_towards_plus_y() {
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::XZ),
        StandardPlane::XZ.frame(),
        (10.0, 20.0, 0.0, 10.0),
        ((0.0, 0.0), (0.0, 10.0)),
    );
    let r = revolve(&mut d, s, line, angle(90.0));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.y, hi.y), (0.0, 20.0));
    assert_range((lo.x, hi.x), (0.0, 20.0));
}

#[test]
fn sketch_on_an_xz_offset_plane_turns_towards_plus_y() {
    let mut d = Document::new();
    let plane = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XZ),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let frame = d.plane_frame(plane).unwrap();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::OnPlane(plane),
        frame,
        (10.0, 20.0, 0.0, 10.0),
        ((0.0, 0.0), (0.0, 10.0)),
    );
    let r = revolve(&mut d, s, line, angle(90.0));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    // Der Rahmen der Ebene hat z = −Y; gedreht wird trotzdem von der Ebene aus nach +Y.
    let (lo, hi) = bounds(b);
    assert_range((lo.y, hi.y), (frame.origin.y, frame.origin.y + 20.0));
}

#[test]
fn fusion_sketch_on_yz_turns_towards_plus_x() {
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::YZ),
        StandardPlane::YZ.frame(),
        (10.0, 20.0, 0.0, 10.0),
        ((0.0, 0.0), (0.0, 10.0)),
    );
    let r = revolve(&mut d, s, line, angle(90.0));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.x, hi.x), (0.0, 20.0));
}

#[test]
fn fusion_axis_x_turns_towards_plus_z() {
    let (d, r) = turn_on_xy((0.0, 10.0, 10.0, 20.0), ((0.0, 0.0), (10.0, 0.0)));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    assert_range((bounds(b).0.z, bounds(b).1.z), (0.0, 20.0));
}

/// Auf XY (Rechteck x 10..20, y 0..10) und mit dem Eckpunkt `at` als Ziel; Achse nach oben oder
/// nach unten gezeichnet.
fn vertex_turn(at: DVec3, axis_down: bool) -> (Document, FeatureId) {
    let axis = if axis_down {
        ((0.0, 10.0), (0.0, 0.0))
    } else {
        ((0.0, 0.0), (0.0, 10.0))
    };
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::XY),
        Frame::WORLD,
        (10.0, 20.0, 0.0, 10.0),
        axis,
    );
    let target = vertex_at(&mut d, at);
    let r = revolve(&mut d, s, line, to_object(target));
    (d, r)
}

#[test]
fn fusion_vertex_opposite_gives_180_degrees() {
    for down in [false, true] {
        let (d, r) = vertex_turn(DVec3::new(-15.0, 5.0, 0.0), down);
        assert_vol(body_of(&d, r), 1500.0 * PI);
    }
}

#[test]
fn fusion_vertex_above_gives_45_degrees_for_both_line_directions() {
    for down in [false, true] {
        let (d, r) = vertex_turn(DVec3::new(15.0, 5.0, 15.0), down);
        assert_vol(body_of(&d, r), 375.0 * PI);
    }
}

#[test]
fn fusion_vertex_in_the_profile_half_plane_is_refused() {
    let (d, r) = vertex_turn(DVec3::new(25.0, 5.0, 0.0), false);
    assert_error(&d, r, &tr!("revolve-angle-zero"));
}

// --- Projektionsachse aus: Drehen um die Raumachse (TP 5c, Task 3, Spec §5.2).
// Die Achse liegt als Skizzenlinie (0,0)–(0,10) auf der Versatzebene XY +10 mm, das Profil ist das
// Rechteck x 10..20, y 0..10 auf XY (Abstand 10 mm von der Achse, Fußlinie x = 0).

/// Profilskizze auf XY, Platzhalterlinie und die Achse als Verweis auf eine Skizzenlinie `axis`
/// (Skizzenkoordinaten der Versatzebene).
fn offset_doc(axis: ((f64, f64), (f64, f64))) -> (Document, FeatureId, CurveId, planes::AxisRef) {
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::XY),
        Frame::WORLD,
        (10.0, 20.0, 0.0, 10.0),
        ((0.0, 0.0), (0.0, 10.0)),
    );
    let plane = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let frame = d.plane_frame(plane).unwrap();
    let (axis_sketch, axis_line) = sketch_on(
        &mut d,
        SketchPlane::OnPlane(plane),
        frame,
        (30.0, 31.0, 0.0, 1.0),
        axis,
    );
    let axis_ref = planes::AxisRef::SketchLine {
        sketch: axis_sketch,
        curve: axis_line,
    };
    (d, s, line, axis_ref)
}

/// Optionen mit der Raumachse `axis`, ohne Projektion, mit den Winkeln von `base`.
fn space_axis(axis: planes::AxisRef, base: RevolveOptions) -> RevolveOptions {
    RevolveOptions {
        axis: Some(RevolveAxisRef::Axis(axis)),
        project_axis: false,
        ..base
    }
}

#[test]
fn fusion_offset_axis_without_projection_turns_about_the_space_axis() {
    // In Fusion gemessen (2026-12-16): Projektionsachse aus, 90° ergibt V 2356,19 mm³,
    // x 10,000..22,361, z 0,000..30,000.
    let (mut d, s, line, axis) = offset_doc(((0.0, 0.0), (0.0, 10.0)));
    let r = revolve(&mut d, s, line, space_axis(axis, angle(90.0)));
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.x, hi.x), (10.0, 500f64.sqrt()));
    assert_range((lo.z, hi.z), (0.0, 30.0));
}

#[test]
fn fusion_offset_axis_with_projection_stays_as_today() {
    // Mit Projektionsachse wird die Achse in die Profilebene gelegt: x 0..20, z 0..20.
    let (mut d, s, line, axis) = offset_doc(((0.0, 0.0), (0.0, 10.0)));
    let o = RevolveOptions {
        axis: Some(RevolveAxisRef::Axis(axis)),
        project_axis: true,
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, line, o);
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.x, hi.x), (0.0, 20.0));
    assert_range((lo.z, hi.z), (0.0, 20.0));
}

#[test]
fn offset_axis_full_turn() {
    let (mut d, s, line, axis) = offset_doc(((0.0, 0.0), (0.0, 10.0)));
    let r = revolve(&mut d, s, line, space_axis(axis, RevolveOptions::default()));
    assert_vol(body_of(&d, r), 3000.0 * PI);
}

#[test]
fn offset_axis_turns_towards_the_sketch_normal_for_both_signs_and_directions() {
    // Positiver Winkel schwenkt das Profil zur Skizzennormalen (+z), negativer auf die andere
    // Seite; die Richtung der Achslinie ändert daran nichts.
    for (from, to) in [((0.0, 0.0), (0.0, 10.0)), ((0.0, 10.0), (0.0, 0.0))] {
        let (mut d, s, line, axis) = offset_doc((from, to));
        let plus = revolve(&mut d, s, line, space_axis(axis.clone(), angle(90.0)));
        let minus = revolve(&mut d, s, line, space_axis(axis, angle(-90.0)));
        let (lo, hi) = bounds(body_of(&d, plus));
        assert_range((lo.z, hi.z), (0.0, 30.0));
        let (lo, hi) = bounds(body_of(&d, minus));
        assert_range((lo.z, hi.z), (10.0 - 500f64.sqrt(), 0.0));
    }
}

#[test]
fn offset_axis_with_two_sides_covers_both_directions() {
    let (mut d, s, line, axis) = offset_doc(((0.0, 0.0), (0.0, 10.0)));
    let o = RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Angle,
            angle: 45.0,
        }),
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, line, space_axis(axis, o));
    assert_vol(body_of(&d, r), 750.0 * PI * 1.5);
}

#[test]
fn tilted_axis_is_refused_by_name() {
    // Die Ursprungsachse Z steht senkrecht auf der Profilebene und trifft das Profil nicht.
    let (mut d, s, line) = base();
    let o = space_axis(planes::AxisRef::Standard(planes::StdAxis::Z), angle(90.0));
    let r = revolve(&mut d, s, line, o);
    assert_error(&d, r, &tr!("revolve-axis-tilted"));
}

#[test]
fn space_axis_through_the_profile_reports_both_sides() {
    // Zylinderfläche (r 2, Mitte (15, 5), Achse parallel z) durchstößt das Profil.
    let (mut d, s, line) = base();
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 2.0,
                height: 5.0,
                origin: DVec3::new(15.0, 5.0, 20.0),
            },
        )
        .unwrap();
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cyl)
        .unwrap()
        .solid
        .clone();
    let role = solid
        .faces
        .iter()
        .find_map(|(_, f)| match f.surface {
            Surface::Cylinder { .. } => f.tag.as_ref().map(|t| t.role.clone()),
            _ => None,
        })
        .unwrap();
    let face = FaceRef {
        origin: cyl.0,
        role,
        hint: DVec3::new(17.0, 5.0, 22.0),
    };
    let o = RevolveOptions {
        axis: Some(RevolveAxisRef::CylinderFace(face)),
        project_axis: false,
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, line, o);
    assert_error(&d, r, &tr!("kernel-revolve-both-sides"));
}

#[test]
fn skew_sketch_axis_through_the_profile_at_45_degrees_reports_both_sides() {
    // Achse in der Profilebene unter 45° durch das Profil (y = x − 5).
    let mut d = Document::new();
    let (s, line) = sketch_on(
        &mut d,
        SketchPlane::Standard(StandardPlane::XY),
        Frame::WORLD,
        (10.0, 20.0, 0.0, 10.0),
        ((0.0, -5.0), (20.0, 15.0)),
    );
    let r = revolve(&mut d, s, line, angle(90.0));
    assert_error(&d, r, &tr!("kernel-revolve-both-sides"));
}

#[test]
fn offset_axis_to_object_is_refused_by_name() {
    let (mut d, s, line, axis) = offset_doc(((0.0, 0.0), (0.0, 10.0)));
    let plane = plane_about_y(&mut d, 60.0);
    let r = revolve(
        &mut d,
        s,
        line,
        space_axis(axis, to_object(plane_target(plane))),
    );
    assert_error(&d, r, &tr!("revolve-offset-to-object"));
}

#[test]
fn offset_axis_with_arc_profile_is_refused_by_name() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let c = sk.add_point(15.0, 5.0).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let plane = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let frame = d.plane_frame(plane).unwrap();
    let (axis_sketch, curve) = sketch_on(
        &mut d,
        SketchPlane::OnPlane(plane),
        frame,
        (30.0, 31.0, 0.0, 1.0),
        ((0.0, 0.0), (0.0, 10.0)),
    );
    let axis = planes::AxisRef::SketchLine {
        sketch: axis_sketch,
        curve,
    };
    let r = revolve(&mut d, s, curve, space_axis(axis, angle(90.0)));
    assert_error(&d, r, &tr!("kernel-revolve-offset-shape"));
}

#[test]
fn offset_axis_kernel_refusals_arrive_as_readable_messages() {
    // Profil über der Fußlinie (x = 15), Teilwinkel, der das Profil mit sich selbst überdeckt,
    // und ein Winkel unterhalb der Kerntoleranz.
    let cases = [
        (
            ((15.0, 0.0), (15.0, 10.0)),
            90.0,
            "kernel-revolve-offset-side",
        ),
        (
            ((0.0, 0.0), (0.0, 10.0)),
            350.0,
            "kernel-revolve-offset-overlap",
        ),
        (((0.0, 0.0), (0.0, 10.0)), 1e-8, "kernel-revolve-angle"),
    ];
    for (line_xy, deg, key) in cases {
        let (mut d, s, line, axis) = offset_doc(line_xy);
        let r = revolve(&mut d, s, line, space_axis(axis, angle(deg)));
        let text = match key {
            "kernel-revolve-offset-side" => tr!("kernel-revolve-offset-side"),
            "kernel-revolve-offset-overlap" => tr!("kernel-revolve-offset-overlap"),
            _ => tr!("kernel-revolve-angle"),
        };
        assert_error(&d, r, &text);
    }
}

// --- Konstruktionsachse als Drehachse (TP 5c, Task 10, Spec §4.3).

/// Konstruktionsachse vom Ursprung zum Punkt (0, 10, 0) (die y-Achse), der Punkt liegt in einer
/// eigenen Skizze auf XY. Liefert Achse, Skizze und Punkt.
fn y_axis_feature(d: &mut Document) -> (FeatureId, FeatureId, planora_sketch::PointId) {
    use planora_feature::axes::{AxisDef, AxisFeature};
    use planora_feature::planes::PointRef;
    let mut sk = Sketch::new(Frame::WORLD, "Punkt", Tolerance::default());
    let pt = sk.add_point(0.0, 10.0).unwrap();
    let s = d
        .add_feature(
            "Skizze 2",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let a = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPoints(
                    PointRef::Origin,
                    PointRef::SketchPoint {
                        sketch: s,
                        point: pt,
                    },
                ),
            }),
        )
        .unwrap();
    (a, s, pt)
}

fn about_construction(axis: FeatureId, project_axis: bool, base: RevolveOptions) -> RevolveOptions {
    RevolveOptions {
        axis: Some(RevolveAxisRef::Axis(planes::AxisRef::Construction(axis))),
        project_axis,
        ..base
    }
}

#[test]
fn revolve_about_a_construction_axis_matches_the_y_axis() {
    // Die Konstruktionsachse liegt in der Profilebene: mit und ohne Projektionsachse dreht sie
    // wie die Skizzenlinie auf der y-Achse (V 750π = 2356,19 mm³, z 0..20).
    for project in [true, false] {
        let (mut d, s, line) = base();
        let (a, ..) = y_axis_feature(&mut d);
        let r = revolve(&mut d, s, line, about_construction(a, project, angle(90.0)));
        let b = body_of(&d, r);
        assert_vol(b, 750.0 * PI);
        let (lo, hi) = bounds(b);
        assert_range((lo.z, hi.z), (0.0, 20.0));
        assert_range((lo.x, hi.x), (0.0, 20.0));
    }
}

#[test]
fn revolve_about_a_failed_axis_reports_the_axis() {
    let (mut d, s, line) = base();
    let (a, sk, pt) = y_axis_feature(&mut d);
    let r = revolve(&mut d, s, line, about_construction(a, true, angle(90.0)));
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    // Der Bezug der Achse geht verloren: Die Achse meldet den Fehler, das Drehen wird mit ihrem
    // Namen übersprungen und erzeugt keinen Körper.
    d.update(sk, |k| {
        if let FeatureKind::Sketch(f) = k {
            f.sketch.remove_point(pt).unwrap();
        }
    })
    .unwrap();
    assert!(matches!(
        d.feature(a).unwrap().status,
        FeatureStatus::Error(_)
    ));
    match &d.feature(r).unwrap().status {
        FeatureStatus::Skipped(m) => {
            assert_eq!(m, &tr!("feature-dep-error", name = "Achse 1"))
        }
        s => panic!("{s:?}"),
    }
    assert!(
        d.visible_bodies().iter().all(|v| v.body.feature != r),
        "kein Körper"
    );
}

#[test]
fn revolve_about_a_missing_axis_names_the_revolve() {
    // Die Kennung gehört zu keiner Konstruktionsachse (hier die Skizze): Der Bezug ist verloren,
    // das Drehen meldet es mit seinem Namen.
    let (mut d, s, line) = base();
    let r = revolve(&mut d, s, line, about_construction(s, true, angle(90.0)));
    assert_error(&d, r, &tr!("revolve-axis-lost", name = "Drehen 1"));
}

#[test]
fn revolve_depends_on_its_construction_axis() {
    let (mut d, s, line) = base();
    let (a, ..) = y_axis_feature(&mut d);
    let r = revolve(&mut d, s, line, about_construction(a, true, angle(90.0)));
    let deps = d.feature(r).unwrap().kind.dependencies();
    assert!(deps.contains(&a), "{deps:?}");
    assert!(deps.contains(&s), "{deps:?}");
}

#[test]
fn revolve_about_a_construction_axis_parallel_to_the_profile_plane_is_a_space_axis() {
    // Die Achse (parallel zur y-Achse, 10 mm über XY) kommt aus den Ebenen YZ und XY + 10 mm. Wie
    // bei der Skizzenlinie auf der Versatzebene: ohne Projektionsachse dreht sie als Raumachse
    // (gemessen in Fusion: V 2356,19 mm³, x 10..22,361, z 0..30), mit Projektion liegt sie in XY.
    use planora_feature::axes::{AxisDef, AxisFeature};
    let build = |project: bool| {
        let (mut d, s, line) = base();
        let up = d
            .add_feature(
                "Ebene 1",
                FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::XY),
                    distance: 10.0,
                    to: None,
                })),
            )
            .unwrap();
        let a = d
            .add_feature(
                "Achse 1",
                FeatureKind::Axis(AxisFeature {
                    def: AxisDef::TwoPlanes(
                        PlaneBase::Standard(StandardPlane::YZ),
                        PlaneBase::Plane(up),
                    ),
                }),
            )
            .unwrap();
        let r = revolve(&mut d, s, line, about_construction(a, project, angle(90.0)));
        (d, r)
    };
    let (d, r) = build(false);
    let b = body_of(&d, r);
    assert_vol(b, 750.0 * PI);
    let (lo, hi) = bounds(b);
    assert_range((lo.x, hi.x), (10.0, 500f64.sqrt()));
    assert_range((lo.z, hi.z), (0.0, 30.0));
    let (d, r) = build(true);
    let (lo, hi) = bounds(body_of(&d, r));
    assert_range((lo.z, hi.z), (0.0, 20.0));
}

/// Anordnung des Schritts um die Drehachse: „Angepasst“ dreht jede Kopie neu bis zur Ebene,
/// „Identisch“ übernimmt die 60°.
#[test]
fn a_patterned_revolution_reaches_its_target_again_when_adjusted() {
    use planora_feature::pattern::features::{Compute, FeatureSet};
    use planora_feature::pattern::step::*;
    for compute in [Compute::Identical, Compute::Adjusted] {
        let (mut d, s, axis) = base();
        let plus = plane_about_y(&mut d, 60.0);
        let r = revolve(&mut d, s, axis, to_object(plane_target(plus)));
        let first = volume(body_of(&d, r));
        let kind = FeatureKind::Pattern(Box::new(PatternStep {
            objects: PlacedObjects::Features(FeatureSet {
                steps: vec![r],
                compute,
            }),
            layout: PatternLayout::Circle {
                axis: LineRef::Axis(planes::AxisRef::Standard(planes::StdAxis::Y)),
                count: 2.0,
                angle: 30.0,
                spread: CircleSpread::Angle,
            },
            suppressed: vec![],
            names: Default::default(),
        }));
        let p = d.add_feature("Anordnung", kind).unwrap();
        let copy = volume(body_of(&d, p));
        // 3000π je Umdrehung: 30° mehr oder weniger sind 250π.
        let change = if compute == Compute::Adjusted {
            250.0 * PI
        } else {
            0.0
        };
        assert!(
            ((copy - first).abs() - change).abs() < 1.0,
            "{compute:?}: {first} und {copy}"
        );
    }
}
