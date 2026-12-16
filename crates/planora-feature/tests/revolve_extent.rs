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
        FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Angle {
                axis: planes::AxisRef::Standard(planes::StdAxis::Y),
                angle: deg,
            },
        }),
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
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::YZ),
                    distance: 5.0,
                },
            }),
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
