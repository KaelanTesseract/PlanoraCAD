//! Werkzeugkörper der Drehung (TP 5b, Task 5): Achse, Winkel, Richtung, Flächenprofile. Profil:
//! Rechteck x 10..20, y 0..10 auf XY, Achse = Skizzenlinie (0,0)–(0,10) (die y-Achse).

use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, plane_of_face};

const PI: f64 = std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn centre_z(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap())
        .centroid
        .z
}

fn assert_vol(s: &Solid, want: f64) {
    let got = volume(s);
    assert!((got - want).abs() <= want * 1e-3, "{got} statt {want}");
}

fn faces(s: &Solid) -> usize {
    s.faces.len()
}

/// Skizze auf XY mit Rechteck `x0..x1` × `y0..y1` und der Achse (0,0)–(0,10); liefert Dokument,
/// Skizzen-Feature und Achslinie.
fn sketch_doc(rect: (f64, f64, f64, f64)) -> (Document, FeatureId, CurveId) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(0.0, 10.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(rect.0, rect.2), DVec2::new(rect.1, rect.3))
        .unwrap();
    let s = add_sketch(&mut d, sk);
    (d, s, axis)
}

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

fn base() -> (Document, FeatureId, CurveId) {
    sketch_doc((10.0, 20.0, 0.0, 10.0))
}

fn revolve_kind(
    s: FeatureId,
    axis: CurveId,
    profiles: ProfileSel,
    options: Option<RevolveOptions>,
) -> FeatureKind {
    FeatureKind::Revolve {
        sketch: s,
        profiles,
        axis,
        options: options.map(Box::new),
    }
}

fn revolve(d: &mut Document, s: FeatureId, axis: CurveId, o: Option<RevolveOptions>) -> FeatureId {
    d.add_feature("Drehen 1", revolve_kind(s, axis, ProfileSel::Index(0), o))
        .unwrap()
}

fn angle(a: f64) -> RevolveOptions {
    RevolveOptions {
        extent: RevolveExtent::Angle,
        angle: a,
        ..Default::default()
    }
}

/// Der einzige Körper des Features `e`.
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
        FeatureStatus::Error(m) => {
            assert!(!key_text.is_empty() && m.contains(key_text), "{m}");
        }
        s => panic!("{s:?}"),
    }
}

#[test]
fn ring_360_has_four_faces() {
    let (mut d, s, axis) = base();
    let r = revolve(&mut d, s, axis, None);
    let b = body_of(&d, r);
    assert_eq!(faces(b), 4);
    assert_vol(b, 3000.0 * PI);
}

#[test]
fn partial_90_has_six_faces_and_minus_90_has_the_same_volume() {
    let (mut d, s, axis) = base();
    let r = revolve(&mut d, s, axis, Some(angle(90.0)));
    let n = revolve(&mut d, s, axis, Some(angle(-90.0)));
    let (b, b_neg) = (body_of(&d, r), body_of(&d, n));
    assert_eq!(faces(b), 6);
    assert_vol(b, 750.0 * PI);
    assert_vol(b_neg, 750.0 * PI);
    // +90° dreht wie in Fusion (gemessen) von +x nach +z; −90° liegt auf der anderen Seite.
    assert!(centre_z(b) > 0.0 && centre_z(b_neg) < 0.0);
    assert!((centre_z(b).abs() - centre_z(b_neg).abs()).abs() < 1e-6);
}

#[test]
fn symmetric_90_per_side_is_180_total() {
    let (mut d, s, axis) = base();
    let o = RevolveOptions {
        direction: RevolveDirection::Symmetric,
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, axis, Some(o));
    let b = body_of(&d, r);
    assert_vol(b, 1500.0 * PI);
    // Gleichmäßig um die Profilebene: der Schwerpunkt liegt in ihr.
    assert!(centre_z(b).abs() < 1e-6);
}

#[test]
fn two_sides_90_and_45_is_135() {
    let (mut d, s, axis) = base();
    let o = RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Angle,
            angle: 45.0,
        }),
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, axis, Some(o));
    assert_vol(body_of(&d, r), 1125.0 * PI);
}

#[test]
fn angles_adding_to_360_or_more_give_the_full_body() {
    let (mut d, s, axis) = base();
    let one = revolve(&mut d, s, axis, Some(angle(432.0)));
    let sym = RevolveOptions {
        direction: RevolveDirection::Symmetric,
        ..angle(240.0)
    };
    let two = revolve(&mut d, s, axis, Some(sym));
    for e in [one, two] {
        let b = body_of(&d, e);
        assert_eq!(faces(b), 4);
        assert_vol(b, 3000.0 * PI);
    }
}

#[test]
fn profile_touching_the_axis_90_has_five_faces() {
    let (mut d, s, axis) = sketch_doc((0.0, 20.0, 0.0, 10.0));
    let r = revolve(&mut d, s, axis, Some(angle(90.0)));
    let b = body_of(&d, r);
    assert_eq!(faces(b), 5);
    assert_vol(b, 1000.0 * PI);
}

/// Skizze mit Ring-Profil (Rechteck r 10..40, z 0..10 mit Loch r 20..30, z 2..8); die Auswahl
/// ist das Profil mit Loch.
fn hole_doc() -> (Document, FeatureId, CurveId, ProfileSel) {
    let (mut d, _, _) = base();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(0.0, 10.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(40.0, 10.0))
        .unwrap();
    sk.add_rectangle(DVec2::new(20.0, 2.0), DVec2::new(30.0, 8.0))
        .unwrap();
    let extracted = sk.profiles();
    let i = extracted
        .profiles
        .iter()
        .position(|p| !p.holes.is_empty())
        .unwrap();
    let sel = ProfileSel::Refs(vec![extracted.refs[i].clone()]);
    let s = add_sketch(&mut d, sk);
    (d, s, axis, sel)
}

#[test]
fn profile_with_hole_180_has_ten_faces() {
    let (mut d, s, axis, sel) = hole_doc();
    let r = d
        .add_feature("Drehen 1", revolve_kind(s, axis, sel, Some(angle(180.0))))
        .unwrap();
    let b = body_of(&d, r);
    assert_eq!(faces(b), 10);
    assert_vol(b, 6000.0 * PI);
}

#[test]
fn profile_crossing_the_axis_is_a_named_error() {
    let (mut d, s, axis) = sketch_doc((-10.0, 20.0, 0.0, 10.0));
    let r = revolve(&mut d, s, axis, None);
    assert_error(&d, r, &tr!("kernel-revolve-both-sides"));
}

#[test]
fn legacy_revolve_keeps_old_path() {
    use planora_kernel::{AnalyticKernel, Kernel};
    // Profil mit Kante auf der Achse, ohne Optionen: derselbe Körper wie der alte Aufruf.
    let (mut d, s, axis) = sketch_doc((0.0, 20.0, 0.0, 10.0));
    let r = revolve(&mut d, s, axis, None);
    let got = body_of(&d, r);
    let sk = match &d.feature(s).unwrap().kind {
        FeatureKind::Sketch(f) => f.sketch.clone(),
        _ => unreachable!(),
    };
    let profile = sk.profiles().profiles.remove(0);
    let (chain, frame) = sk.revolve_input(&profile, axis).unwrap();
    let want = AnalyticKernel::default().revolve(&chain, &frame).unwrap();
    let roles = |s: &Solid| {
        let mut v: Vec<String> = s
            .faces
            .iter()
            .map(|(_, f)| f.tag.as_ref().map_or(String::new(), |t| t.role.clone()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(roles(got), roles(&want));
    // Bitgleich im Aufbau: gleiche Zahl an Ecken und Kanten, gleiche Flächen mit gleichen
    // Rollen, Formen und Maßen (nicht nur das Volumen).
    assert_eq!(got.vertices.len(), want.vertices.len());
    assert_eq!(got.edges.len(), want.edges.len());
    let shape = |s: &Solid| {
        s.faces
            .iter()
            .map(|(_, f)| {
                let role = f.tag.as_ref().map_or(String::new(), |t| t.role.clone());
                format!("{role}: {:?}", f.surface)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(shape(got), shape(&want));
    assert!((volume(got) - volume(&want)).abs() < 1e-9 * volume(&want));
}

#[test]
fn zero_negative_nan_infinite_angles_are_errors_or_flip() {
    let (mut d, s, axis) = base();
    let zero = revolve(&mut d, s, axis, Some(angle(0.0)));
    assert_error(&d, zero, &tr!("revolve-angle-zero"));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let e = revolve(&mut d, s, axis, Some(angle(bad)));
        assert_error(&d, e, &tr!("revolve-angle-invalid"));
    }
    let flipped = revolve(&mut d, s, axis, Some(angle(-90.0)));
    assert_vol(body_of(&d, flipped), 750.0 * PI);
}

#[test]
fn sides_that_cancel_are_an_error() {
    let (mut d, s, axis) = base();
    let o = RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Angle,
            angle: -90.0,
        }),
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, axis, Some(o));
    assert_error(&d, r, &tr!("revolve-angle-zero"));
}

/// Quader, dessen Kante parallel zur y-Achse liegt: Ecke bei `at`, Maße `size`.
fn add_box(d: &mut Document, at: DVec3, size: DVec3) -> FeatureId {
    d.add_feature("Quader 1", FeatureKind::Box { size, origin: at })
        .unwrap()
}

/// Kante des Quaders `cube` von `from` nach `to` als Achse (Kante entlang einer Richtung).
fn edge_axis(d: &Document, cube: FeatureId, from: DVec3, to: DVec3) -> AxisRef {
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cube)
        .unwrap()
        .solid
        .clone();
    let roles: Vec<String> = {
        let mut v: Vec<String> = solid
            .faces
            .iter()
            .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let tol = Tolerance::default();
    let mid = (from + to) / 2.0;
    for a in &roles {
        for b in &roles {
            if a == b {
                continue;
            }
            let r = EdgeRef {
                a: FaceRef {
                    origin: cube.0,
                    role: a.clone(),
                    hint: mid,
                },
                b: FaceRef {
                    origin: cube.0,
                    role: b.clone(),
                    hint: mid,
                },
                hint: mid,
            };
            let Ok(found) = resolve_edge(&[&solid], &r, &tol) else {
                continue;
            };
            let e = &solid.edges[found.edge];
            let (p0, p1) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            let same = |x: DVec3, y: DVec3| (x - y).length() < 1e-6;
            if (same(p0, from) && same(p1, to)) || (same(p0, to) && same(p1, from)) {
                return AxisRef::Edge(r);
            }
        }
    }
    panic!("keine Kante von {from:?} nach {to:?}");
}

fn option_axis(axis: AxisRef, project: bool, a: f64) -> RevolveOptions {
    RevolveOptions {
        axis: Some(RevolveAxisRef::Axis(axis)),
        project_axis: project,
        ..angle(a)
    }
}

#[test]
fn axis_off_plane_with_projection_on_projects() {
    // Kante parallel zur y-Achse, 10 mm vor der Profilebene (z = 10).
    let (mut d, s, axis) = base();
    let cube = add_box(
        &mut d,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(5.0, 10.0, 5.0),
    );
    let edge = edge_axis(
        &d,
        cube,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(0.0, 10.0, 10.0),
    );
    let r = revolve(&mut d, s, axis, Some(option_axis(edge, true, 90.0)));
    assert_vol(body_of(&d, r), 750.0 * PI);
}

#[test]
fn axis_off_plane_with_projection_off_turns_about_the_space_axis() {
    let (mut d, s, axis) = base();
    let cube = add_box(
        &mut d,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(5.0, 10.0, 5.0),
    );
    let edge = edge_axis(
        &d,
        cube,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(0.0, 10.0, 10.0),
    );
    // Die Kante liegt parallel zur Ebene: Ohne Projektion dreht der Körper um die Raumachse.
    let r = revolve(&mut d, s, axis, Some(option_axis(edge, false, 90.0)));
    assert_vol(body_of(&d, r), 750.0 * PI);
}

#[test]
fn axis_along_the_normal_is_a_named_error() {
    let (mut d, s, axis) = base();
    let cube = add_box(
        &mut d,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(5.0, 10.0, 5.0),
    );
    // Kante senkrecht zur Profilebene XY.
    let edge = edge_axis(
        &d,
        cube,
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(0.0, 0.0, 15.0),
    );
    let r = revolve(&mut d, s, axis, Some(option_axis(edge, true, 90.0)));
    assert_error(&d, r, &tr!("revolve-axis-along-normal"));
}

#[test]
fn zero_length_axis_is_a_named_error() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let p = sk.add_point(0.0, 0.0).unwrap();
    let q = sk.add_point(0.0, 5.0).unwrap();
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    // Die Skizze lässt keine Linie der Länge 0 zu; der Endpunkt wird nachträglich auf den
    // Anfang gesetzt (so etwas kann eine Bemaßung oder eine Formel bewirken).
    sk.set_point_xy(q, 0.0, 0.0).unwrap();
    sk.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(20.0, 10.0))
        .unwrap();
    let s = add_sketch(&mut d, sk);
    let r = revolve(&mut d, s, axis, None);
    assert_error(&d, r, &tr!("kernel-revolve-axis-zero"));
}

#[test]
fn axis_from_body_edge_origin_axis_and_cylinder_face_agree() {
    let want = 750.0 * PI;
    // Skizzenlinie (der Platzhalter `axis` zählt dann nicht).
    let (mut d, s, axis) = base();
    let line = revolve(&mut d, s, axis, Some(angle(90.0)));
    assert_vol(body_of(&d, line), want);
    // Ursprungsachse Y.
    let origin = revolve(
        &mut d,
        s,
        axis,
        Some(option_axis(AxisRef::Standard(StdAxis::Y), true, 90.0)),
    );
    assert_vol(body_of(&d, origin), want);
    // Körperkante von (0,0,0) nach (0,10,0).
    let cube = add_box(
        &mut d,
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(5.0, 10.0, 5.0),
    );
    let edge = edge_axis(&d, cube, DVec3::ZERO, DVec3::new(0.0, 10.0, 0.0));
    let by_edge = revolve(&mut d, s, axis, Some(option_axis(edge, true, 90.0)));
    assert_vol(body_of(&d, by_edge), want);
    // Zylinderfläche um die y-Achse: Kreis auf XZ, 10 mm entlang y extrudiert.
    let mut ck = Sketch::new(StandardPlane::XZ.frame(), "K", Tolerance::default());
    let c = ck.add_point(0.0, 0.0).unwrap();
    ck.add_circle(c, 1.0).unwrap();
    let cs = d
        .add_feature(
            "Skizze 2",
            FeatureKind::Sketch(SketchFeature {
                sketch: ck,
                plane: SketchPlane::Standard(StandardPlane::XZ),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let cyl = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cs,
                profiles: ProfileSel::Index(0),
                height: 10.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let face = cylinder_face(&d, cyl);
    let o = RevolveOptions {
        axis: Some(RevolveAxisRef::CylinderFace(face)),
        ..angle(90.0)
    };
    let by_face = revolve(&mut d, s, axis, Some(o));
    assert_vol(body_of(&d, by_face), want);
}

/// Die Zylinderfläche des Körpers von `f` als Verweis.
fn cylinder_face(d: &Document, f: FeatureId) -> FaceRef {
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == f)
        .unwrap()
        .solid
        .clone();
    let role = solid
        .faces
        .iter()
        .find_map(|(_, face)| match face.surface {
            Surface::Cylinder { .. } => face.tag.as_ref().map(|t| t.role.clone()),
            _ => None,
        })
        .unwrap();
    FaceRef {
        origin: f.0,
        role,
        hint: DVec3::new(1.0, 5.0, 0.0),
    }
}

#[test]
fn cylinder_face_axis_revolves_a_face_profile() {
    // Zylinder um die z-Achse; Seitenfläche y = 0 des Quaders als Profil, gedreht um die
    // Zylinderachse (z): Rechteck r 10..20, z 0..10, 90° → 750π.
    let mut d = Document::new();
    let cube = add_box(
        &mut d,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 10.0),
    );
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 1.0,
                height: 10.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let axis_face = cylinder_face(&d, cyl);
    let front = front_face(&d, cube);
    let r = d
        .add_feature(
            "Drehen 1",
            FeatureKind::Revolve {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![front]),
                axis: CurveId::from_index(0),
                options: Some(Box::new(RevolveOptions {
                    axis: Some(RevolveAxisRef::CylinderFace(axis_face)),
                    ..angle(90.0)
                })),
            },
        )
        .unwrap();
    assert_vol(body_of(&d, r), 750.0 * PI);
}

#[test]
fn lost_axis_edge_is_an_error_with_the_feature_name() {
    let (mut d, s, axis) = base();
    let cube = add_box(
        &mut d,
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(5.0, 10.0, 5.0),
    );
    let AxisRef::Edge(mut edge) = edge_axis(&d, cube, DVec3::ZERO, DVec3::new(0.0, 10.0, 0.0))
    else {
        unreachable!()
    };
    let r = revolve(
        &mut d,
        s,
        axis,
        Some(option_axis(AxisRef::Edge(edge.clone()), true, 90.0)),
    );
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    // Die Fläche, die die Kante begrenzte, gibt es nicht mehr: ein verlorener Bezug.
    edge.a.role = "Gibt es nicht".into();
    d.update(r, |k| {
        if let FeatureKind::Revolve {
            options: Some(o), ..
        } = k
        {
            o.axis = Some(RevolveAxisRef::Axis(AxisRef::Edge(edge)));
        }
    })
    .unwrap();
    assert_error(&d, r, &tr!("revolve-axis-lost", name = "Drehen 1"));
}

/// Die ebene Seitenfläche des Quaders `cube`, deren Außennormale `normal` ist.
fn face_with_normal(d: &Document, cube: FeatureId, normal: DVec3) -> FaceRef {
    let solid = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cube)
        .unwrap()
        .solid
        .clone();
    for (id, f) in solid.faces.iter() {
        let Some(fr) = plane_of_face(&solid, id) else {
            continue;
        };
        if fr.z.dot(normal) > 0.999
            && let Some(tag) = &f.tag
        {
            return FaceRef {
                origin: cube.0,
                role: tag.role.clone(),
                hint: fr.origin,
            };
        }
    }
    panic!("keine Fläche mit Normale {normal:?}");
}

fn front_face(d: &Document, cube: FeatureId) -> FaceRef {
    face_with_normal(d, cube, DVec3::new(0.0, -1.0, 0.0))
}

#[test]
fn face_profile_revolves_about_an_edge_axis() {
    // Quader origin (10,0,0), Größe (10,10,10): Seitenfläche y = 0 als Profil (Rechteck x 10..20,
    // z 0..10), Achse = Ursprungsachse Z, voll.
    let mut d = Document::new();
    let cube = add_box(
        &mut d,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 10.0),
    );
    let front = front_face(&d, cube);
    let r = d
        .add_feature(
            "Drehen 1",
            FeatureKind::Revolve {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![front.clone()]),
                axis: CurveId::from_index(0),
                options: Some(Box::new(RevolveOptions {
                    axis: Some(RevolveAxisRef::Axis(AxisRef::Standard(StdAxis::Z))),
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    let b = body_of(&d, r);
    assert_eq!(faces(b), 4);
    assert_vol(b, 3000.0 * PI);
    // Ohne Achse in den Optionen gibt es für eine Fläche keine Achse.
    let none = d
        .add_feature(
            "Drehen 2",
            FeatureKind::Revolve {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![front]),
                axis: CurveId::from_index(0),
                options: None,
            },
        )
        .unwrap();
    assert_error(&d, none, &tr!("revolve-axis-missing"));
}

#[test]
fn curves_as_revolve_profile_are_refused_by_name() {
    let (mut d, s, axis) = base();
    let r = d
        .add_feature(
            "Drehen 1",
            revolve_kind(s, axis, ProfileSel::Curves(vec![axis]), None),
        )
        .unwrap();
    assert_error(&d, r, &tr!("revolve-profile-curves-unsupported"));
}

/// Skizze mit zwei Rechtecken (Achse y); liefert Dokument, Skizze, Achse und alle Profil-Verweise.
fn two_rects(
    a: (f64, f64, f64, f64),
    b: (f64, f64, f64, f64),
) -> (Document, FeatureId, CurveId, ProfileSel) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(0.0, 10.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    for r in [a, b] {
        sk.add_rectangle(DVec2::new(r.0, r.2), DVec2::new(r.1, r.3))
            .unwrap();
    }
    let refs = sk.profiles().refs;
    assert_eq!(refs.len(), 2, "zwei getrennte Profile in der Skizze");
    let s = add_sketch(&mut d, sk);
    (d, s, axis, ProfileSel::Refs(refs))
}

fn bodies_of(d: &Document, e: FeatureId) -> Vec<&Solid> {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    d.visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .map(|v| v.solid)
        .collect()
}

#[test]
fn profiles_touching_at_a_corner_merge_into_one_body() {
    // r 10..15 / z 0..5 und r 15..20 / z 5..10 berühren sich nur an der Ecke (r 15, z 5): wie bei
    // der Extrusion ein Körper (Fusion). Volumen: π·(15²−10²)·5 + π·(20²−15²)·5 = 625π + 875π.
    let (mut d, s, axis, sel) = two_rects((10.0, 15.0, 0.0, 5.0), (15.0, 20.0, 5.0, 10.0));
    let r = d
        .add_feature("Drehen 1", revolve_kind(s, axis, sel, None))
        .unwrap();
    let bodies = bodies_of(&d, r);
    assert_eq!(bodies.len(), 1);
    assert_vol(bodies[0], 1500.0 * PI);
}

#[test]
fn separate_profiles_stay_separate_bodies() {
    let (mut d, s, axis, sel) = two_rects((10.0, 15.0, 0.0, 10.0), (20.0, 25.0, 0.0, 10.0));
    let r = d
        .add_feature("Drehen 1", revolve_kind(s, axis, sel, None))
        .unwrap();
    let bodies = bodies_of(&d, r);
    assert_eq!(bodies.len(), 2);
    assert_vol(bodies[0], 1250.0 * PI);
    assert_vol(bodies[1], 2250.0 * PI);
}

#[test]
fn second_side_with_full_extent_is_a_named_error() {
    let (mut d, s, axis) = base();
    let o = RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Full,
            angle: 0.0,
        }),
        ..angle(90.0)
    };
    let r = revolve(&mut d, s, axis, Some(o));
    assert_error(&d, r, &tr!("revolve-angle-invalid"));
}

#[test]
fn zero_length_axis_in_the_options_is_the_kernel_message() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let p = sk.add_point(0.0, 0.0).unwrap();
    let q = sk.add_point(0.0, 5.0).unwrap();
    let line = sk.add_line(p, q).unwrap();
    sk.set_construction(line, true).unwrap();
    sk.set_point_xy(q, 0.0, 0.0).unwrap();
    sk.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(20.0, 10.0))
        .unwrap();
    let s = add_sketch(&mut d, sk);
    let o = option_axis(
        AxisRef::SketchLine {
            sketch: s,
            curve: line,
        },
        true,
        90.0,
    );
    let r = revolve(&mut d, s, line, Some(o));
    assert_error(&d, r, &tr!("kernel-revolve-axis-zero"));
}

#[test]
fn formula_for_the_angle_changes_the_body() {
    let (mut d, s, axis) = base();
    let mut formulas = Formulas::new();
    formulas.insert(FieldKey::Winkel, "45+45".to_string());
    let r = d
        .add_feature_with_formulas(
            "Drehen 1",
            revolve_kind(s, axis, ProfileSel::Index(0), Some(angle(0.0))),
            formulas.clone(),
        )
        .unwrap();
    assert_vol(body_of(&d, r), 750.0 * PI);
    formulas.insert(FieldKey::Winkel, "120".to_string());
    d.update_with_formulas(
        r,
        |k| {
            if let FeatureKind::Revolve {
                options: Some(o), ..
            } = k
            {
                o.angle = 0.0;
            }
        },
        formulas,
    )
    .unwrap();
    assert_vol(body_of(&d, r), 1000.0 * PI);
}

// --- Drehsinn nach der Drehnormalen (TP 5c, Task 1).

/// Rollen aller Flächen eines Körpers, sortiert.
fn roles_of(s: &Solid) -> Vec<String> {
    let mut v: Vec<String> = s
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect();
    v.sort();
    v
}

/// Skizze auf XY mit Rechteck `rect` und der Achslinie `a`–`b`.
fn sketch_axis_doc(
    rect: (f64, f64, f64, f64),
    a: (f64, f64),
    b: (f64, f64),
) -> (Document, FeatureId, CurveId) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(a.0, a.1).unwrap(),
        sk.add_point(b.0, b.1).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(rect.0, rect.2), DVec2::new(rect.1, rect.3))
        .unwrap();
    let s = add_sketch(&mut d, sk);
    (d, s, axis)
}

#[test]
fn full_turn_is_never_reoriented() {
    // Achslinie abwärts, Profil links: Die volle Drehung läuft unverändert über den alten Weg.
    let (mut d, s, axis) = sketch_axis_doc((-20.0, -10.0, 0.0, 10.0), (0.0, 10.0), (0.0, 0.0));
    let r = revolve(&mut d, s, axis, None);
    let b = body_of(&d, r);
    assert_eq!(faces(b), 4);
    assert_vol(b, 3000.0 * PI);
    // Rollen wie bei der Standard-Drehung (rechts, aufwärts): Eine volle Drehung wird nicht
    // umorientiert und läuft über den alten Weg des Kernels.
    let (mut d2, s2, axis2) = base();
    let r2 = revolve(&mut d2, s2, axis2, None);
    assert_eq!(roles_of(b), roles_of(body_of(&d2, r2)));
}

#[test]
fn face_profile_turns_towards_its_outer_normal() {
    // Würfel 0..20, Deckfläche z = 20 als Profil, Achse = obere Kante x = 0, z = 20 (y-Richtung):
    // Die Fläche schwenkt nach oben (+z), nicht in den Würfel hinein.
    let mut d = Document::new();
    let cube = add_box(&mut d, DVec3::ZERO, DVec3::splat(20.0));
    let top = face_with_normal(&d, cube, DVec3::Z);
    for (from, to) in [
        (DVec3::new(0.0, 0.0, 20.0), DVec3::new(0.0, 20.0, 20.0)),
        (DVec3::new(0.0, 20.0, 20.0), DVec3::new(0.0, 0.0, 20.0)),
    ] {
        let axis = edge_axis(&d, cube, from, to);
        let r = d
            .add_feature(
                "Drehen 1",
                FeatureKind::Revolve {
                    sketch: cube,
                    profiles: ProfileSel::Faces(vec![top.clone()]),
                    axis: CurveId::from_index(0),
                    options: Some(Box::new(option_axis(axis, false, 90.0))),
                },
            )
            .unwrap();
        let b = body_of(&d, r);
        assert_vol(b, 2000.0 * PI);
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for (_, v) in b.vertices.iter() {
            lo = lo.min(v.point);
            hi = hi.max(v.point);
        }
        assert!(
            (lo.z - 20.0).abs() < 1e-6 && (hi.z - 40.0).abs() < 1e-6,
            "{lo} {hi}"
        );
        assert!(
            (lo.x - 0.0).abs() < 1e-6 && (hi.x - 20.0).abs() < 1e-6,
            "{lo} {hi}"
        );
    }
}

#[test]
fn grips_follow_the_oriented_axis() {
    // Achslinie abwärts, Teilwinkel: Die Griffe zeigen zum Start zur Skizzennormalen (+z).
    let (mut d, s, axis) = sketch_axis_doc((10.0, 20.0, 0.0, 10.0), (0.0, 10.0), (0.0, 0.0));
    let r = revolve(&mut d, s, axis, Some(angle(90.0)));
    let kind = d.feature(r).unwrap().kind.clone();
    let g = revolve_axis_geometry(&d, &kind, Some(r)).unwrap();
    assert!((g.start_direction(90.0) - DVec3::Z).length() < 1e-9);
    assert!((g.start_direction(-90.0) + DVec3::Z).length() < 1e-9);
    // Volle Drehung: die Achse bleibt, wie gezeichnet (abwärts).
    let full = revolve(&mut d, s, axis, None);
    let kind = d.feature(full).unwrap().kind.clone();
    let g = revolve_axis_geometry(&d, &kind, Some(full)).unwrap();
    assert!((g.axis_dir + DVec3::Y).length() < 1e-9);
}
