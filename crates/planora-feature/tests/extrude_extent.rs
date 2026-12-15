//! Grenztypen der Extrusion (TP 5a, Task 4): „Auf Objekt“ (Ebene, ebene Fläche, Eckpunkt, auch
//! schräg) und „Alle“. Profil: Rechteck 10 × 20 auf XY.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::model::Sketch;

fn z_range(s: &Solid) -> (f64, f64) {
    let zs: Vec<f64> = s.vertices.iter().map(|(_, v)| v.point.z).collect();
    (
        zs.iter().cloned().fold(f64::MAX, f64::min),
        zs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn assert_z(s: &Solid, lo: f64, hi: f64) {
    let (a, b) = z_range(s);
    assert!(
        close(a, lo) && close(b, hi),
        "z ∈ [{a}, {b}] statt [{lo}, {hi}]"
    );
}

/// Dokument mit Skizze (Rechteck 10 × 20 auf XY).
fn base() -> (Document, FeatureId, Vec<planora_sketch::ProfileRef>) {
    let mut d = Document::new();
    let (s, refs) = add_sketch(&mut d);
    (d, s, refs)
}

fn add_sketch(d: &mut Document) -> (FeatureId, Vec<planora_sketch::ProfileRef>) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 20.0))
        .unwrap();
    let refs = sk.profiles().refs;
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
    (s, refs)
}

fn extrude(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    options: ExtrudeOptions,
) -> FeatureId {
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs),
            height: 10.0,
            taper: 0.0,
            options: Some(Box::new(options)),
        },
    )
    .unwrap()
}

fn to_object(target: ExtentTarget, offset: f64) -> ExtrudeOptions {
    ExtrudeOptions {
        extent: Extent::ToObject {
            target,
            extend: ExtendMode::SelectedFace,
            offset,
        },
        ..Default::default()
    }
}

fn offset_plane(d: &mut Document, z: f64) -> FeatureId {
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: z,
            },
        }),
    )
    .unwrap()
}

/// Der Körper, den das Feature `e` angelegt hat.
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
        FeatureStatus::Error(m) => assert!(m.contains(key_text), "{m}"),
        s => panic!("{s:?}"),
    }
}

fn plane_target(z: f64, offset: f64) -> (Document, FeatureId) {
    let (mut d, s, refs) = base();
    let p = offset_plane(&mut d, z);
    let o = to_object(ExtentTarget::Base(PlaneBase::Plane(p)), offset);
    let e = extrude(&mut d, s, refs, o);
    (d, e)
}

#[test]
fn to_parallel_plane() {
    let (d, e) = plane_target(12.0, 0.0);
    assert_z(body_of(&d, e), 0.0, 12.0);
}

#[test]
fn to_plane_with_offset() {
    let (d, e) = plane_target(12.0, 2.0);
    assert_z(body_of(&d, e), 0.0, 14.0);
}

#[test]
fn to_standard_plane_through_face() {
    // Ebene Fläche eines Quaders (Deckel bei z = 8) als Ziel.
    let (mut d, s, refs) = base();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 8.0),
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let face = FaceRef {
        origin: cube.0,
        role: "Deckel".into(),
        hint: DVec3::new(102.5, 2.5, 8.0),
    };
    let e = extrude(
        &mut d,
        s,
        refs,
        to_object(ExtentTarget::Base(PlaneBase::Face(face)), 0.0),
    );
    assert_z(body_of(&d, e), 0.0, 8.0);
}

#[test]
fn to_vertex() {
    let (mut d, s, refs) = base();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 25.0),
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    // Eine Deckelkante des Quaders; ihre beiden Enden liegen bei z = 25.
    let deckel = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cube)
        .unwrap()
        .solid
        .clone();
    let roles: Vec<String> = deckel
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect();
    let wall = roles
        .iter()
        .find(|r| r.starts_with("Wand"))
        .unwrap()
        .clone();
    let edge = EdgeRef {
        a: FaceRef {
            origin: cube.0,
            role: "Deckel".into(),
            hint: DVec3::new(102.5, 2.5, 25.0),
        },
        b: FaceRef {
            origin: cube.0,
            role: wall,
            hint: DVec3::ZERO,
        },
        hint: DVec3::new(102.5, 0.0, 25.0),
    };
    let target = ExtentTarget::Vertex(VertexRef { edge, end: false });
    let e = extrude(&mut d, s, refs, to_object(target, 0.0));
    assert_z(body_of(&d, e), 0.0, 25.0);
}

/// Ebene 30° um die x-Achse geneigt, durch (0, 0, 10); liefert Dokument, Feature und Ebene.
fn tilted() -> (Document, FeatureId, Frame) {
    tilted_with(0.0, ExtrudeDirection2::OneSide)
}

fn tilted_with(taper: f64, direction: ExtrudeDirection2) -> (Document, FeatureId, Frame) {
    let (mut d, s, refs) = base();
    let a = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Angle {
                    axis: AxisRef::Standard(StdAxis::X),
                    angle: 30.0,
                },
            }),
        )
        .unwrap();
    let fa = d.plane_frame(a).unwrap();
    let dist = (DVec3::new(0.0, 0.0, 10.0) - fa.origin).dot(fa.z);
    let p = d
        .add_feature(
            "Ebene 2",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Offset {
                    base: PlaneBase::Plane(a),
                    distance: dist,
                },
            }),
        )
        .unwrap();
    let fp = d.plane_frame(p).unwrap();
    let mut o = to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0);
    o.direction = direction;
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 10.0,
                taper,
                options: Some(Box::new(o)),
            },
        )
        .unwrap();
    (d, e, fp)
}

/// Alle Punkte der Fläche(n) mit der Rolle `role` liegen in der Ebene `plane`.
fn assert_in_plane(s: &Solid, role: &str, plane: &Frame) {
    let faces = face_points(s, role);
    assert_eq!(faces.len(), 1, "{role}: {faces:?}");
    for p in &faces[0] {
        let off = (*p - plane.origin).dot(plane.z).abs();
        assert!(off < 1e-9, "{role}: Abstand {off} bei {p:?}");
    }
}

#[test]
fn to_tilted_plane_with_taper_ends_in_plane() {
    let (d, e, fp) = tilted_with(5.0, ExtrudeDirection2::OneSide);
    let s = body_of(&d, e);
    assert_in_plane(s, "Deckel", &fp);
    assert_in_plane(s, "Boden", &Frame::WORLD);
}

fn face_points(s: &Solid, role: &str) -> Vec<Vec<DVec3>> {
    s.faces
        .iter()
        .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .map(|(_, f)| {
            f.outer
                .half_edges
                .iter()
                .flat_map(|h| {
                    let e = &s.edges[h.edge];
                    [s.vertices[e.start].point, s.vertices[e.end].point]
                })
                .collect()
        })
        .collect()
}

#[test]
fn to_tilted_plane_ends_in_plane() {
    let (d, e, fp) = tilted();
    let s = body_of(&d, e);
    // Genau ein Deckel, und er liegt in der Zielebene.
    let deckel = face_points(s, "Deckel");
    assert_eq!(deckel.len(), 1, "Deckel: {deckel:?}");
    for p in &deckel[0] {
        let off = (*p - fp.origin).dot(fp.z).abs();
        assert!(off < 1e-9, "Abstand {off} von der Zielebene bei {p:?}");
    }
    // Der Boden bleibt in der Profilebene, nichts ragt über die Zielebene hinaus.
    assert_eq!(face_points(s, "Boden").len(), 1);
    let (lo, _) = z_range(s);
    assert!(close(lo, 0.0), "{lo}");
    let side = (DVec3::ZERO - fp.origin).dot(fp.z).signum();
    for (_, v) in s.vertices.iter() {
        assert!(
            (v.point - fp.origin).dot(fp.z) * side > -1e-9,
            "{:?}",
            v.point
        );
    }
    // Ecke bei y = 20: z = 10 + 20 · tan 30°.
    let (_, hi) = z_range(s);
    assert!(close(hi, 10.0 + 20.0 * 30f64.to_radians().tan()), "{hi}");
    // Keine Rollen des Hilfsquaders im Ergebnis.
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == e.0))
    );
}

/// Handtest D1 (wie Fusion): Liegt das Ziel hinter dem Start, dreht die Richtung selbst um.
#[test]
fn to_plane_behind_start_flips_direction() {
    // Fusion: Ebene z = −20, Richtung positiv → Körper z −20..0.
    let (d, e) = plane_target(-20.0, 0.0);
    assert_z(body_of(&d, e), -20.0, 0.0);
}

#[test]
fn to_plane_parallel_to_direction_is_error() {
    let (mut d, s, refs) = base();
    let o = to_object(
        ExtentTarget::Base(PlaneBase::Standard(StandardPlane::XZ)),
        0.0,
    );
    let e = extrude(&mut d, s, refs, o);
    assert_error(&d, e, &tr!("extrude-target-parallel"));
}

#[test]
fn to_body_or_curved_face_is_named_rejection() {
    let (mut d, s, refs) = base();
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 10.0,
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let mantle = d
        .visible_bodies()
        .into_iter()
        .find(|v| v.body.feature == cyl)
        .unwrap()
        .solid
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .find(|r| r != "Deckel" && r != "Boden")
        .unwrap();
    let face = FaceRef {
        origin: cyl.0,
        role: mantle,
        hint: DVec3::new(105.0, 0.0, 5.0),
    };
    let o = to_object(ExtentTarget::Base(PlaneBase::Face(face)), 0.0);
    let e = extrude(&mut d, s, refs, o);
    assert_error(&d, e, &tr!("extrude-target-unsupported"));
}

fn all_doc(box_z: (f64, f64), flip: bool) -> (Document, FeatureId) {
    let (mut d, s, refs) = base();
    d.add_feature(
        "Quader 1",
        FeatureKind::Box {
            size: DVec3::new(40.0, 40.0, box_z.1 - box_z.0),
            origin: DVec3::new(-15.0, -15.0, box_z.0),
        },
    )
    .unwrap();
    let o = ExtrudeOptions {
        extent: Extent::All { flip },
        ..Default::default()
    };
    let e = extrude(&mut d, s, refs, o);
    (d, e)
}

#[test]
fn all_goes_through_every_visible_body() {
    let (d, e) = all_doc((5.0, 30.0), false);
    let (lo, hi) = z_range(body_of(&d, e));
    assert!(close(lo, 0.0), "{lo}");
    assert!(hi > 30.0 && hi <= 31.0 + 1e-9, "{hi}");
}

#[test]
fn all_flip_goes_other_way() {
    let (d, e) = all_doc((-30.0, -5.0), true);
    let (lo, hi) = z_range(body_of(&d, e));
    assert!(close(hi, 0.0), "{hi}");
    assert!((-31.0 - 1e-9..-30.0).contains(&lo), "{lo}");
}

#[test]
fn all_without_bodies_is_error() {
    let (mut d, s, refs) = base();
    let o = ExtrudeOptions {
        extent: Extent::All { flip: false },
        ..Default::default()
    };
    let e = extrude(&mut d, s, refs, o);
    assert_error(&d, e, &tr!("extrude-all-no-bodies"));
}

#[test]
fn two_sides_to_plane_and_all() {
    // Seite 1 bis Ebene z = 12, Seite 2 „Alle“ durch einen Quader unterhalb.
    let (mut d, s, refs) = base();
    d.add_feature(
        "Quader 1",
        FeatureKind::Box {
            size: DVec3::new(40.0, 40.0, 10.0),
            origin: DVec3::new(-15.0, -15.0, -20.0),
        },
    )
    .unwrap();
    let p = offset_plane(&mut d, 12.0);
    let mut o = to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0);
    o.direction = ExtrudeDirection2::TwoSides(Side2 {
        extent: Extent::All { flip: false },
        distance: 5.0,
        taper: 0.0,
    });
    let e = extrude(&mut d, s, refs, o);
    let (lo, hi) = z_range(body_of(&d, e));
    assert!(close(hi, 12.0), "{hi}");
    assert!((-21.0 - 1e-9..-20.0).contains(&lo), "{lo}");
}

/// Handtest D2 (wie Fusion, `setSymmetricExtent`): Symmetrisch gibt es nur mit Abstand; das
/// Modell lehnt „Auf Objekt“ und „Alle“ dazu ab (Ruling 9 aufgehoben).
#[test]
fn symmetric_needs_distance() {
    let (mut d, s, refs) = base();
    let p = offset_plane(&mut d, 12.0);
    let mut to = to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0);
    to.direction = ExtrudeDirection2::Symmetric { full_length: false };
    let all = ExtrudeOptions {
        extent: Extent::All { flip: false },
        direction: ExtrudeDirection2::Symmetric { full_length: true },
        ..Default::default()
    };
    for o in [to, all] {
        let r = d.add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs.clone()),
                height: 10.0,
                taper: 0.0,
                options: Some(Box::new(o)),
            },
        );
        match r {
            Err(e) => assert!(
                e.to_string()
                    .contains(&tr!("extrude-symmetric-needs-distance")),
                "{e}"
            ),
            Ok(_) => panic!("Symmetrisch ohne Abstand angenommen"),
        }
    }
}

#[test]
fn taper_to_plane_uses_computed_length() {
    let (mut d, s, refs) = base();
    let p = offset_plane(&mut d, 12.0);
    let o = to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0);
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 10.0,
                taper: 5.0,
                options: Some(Box::new(o)),
            },
        )
        .unwrap();
    assert_z(body_of(&d, e), 0.0, 12.0);
}

#[test]
fn extend_mode_is_stored_and_both_modes_compute_same_for_planes() {
    let mut ranges = Vec::new();
    for extend in [ExtendMode::SelectedFace, ExtendMode::AdjacentFaces] {
        let (mut d, s, refs) = base();
        let p = offset_plane(&mut d, 12.0);
        let o = ExtrudeOptions {
            extent: Extent::ToObject {
                target: ExtentTarget::Base(PlaneBase::Plane(p)),
                extend,
                offset: 0.0,
            },
            ..Default::default()
        };
        let e = extrude(&mut d, s, refs, o);
        match &d.feature(e).unwrap().kind {
            FeatureKind::Extrude {
                options: Some(o), ..
            } => assert!(matches!(&o.extent, Extent::ToObject { extend: x, .. } if *x == extend)),
            k => panic!("{k:?}"),
        }
        ranges.push(z_range(body_of(&d, e)));
    }
    assert_eq!(ranges[0], ranges[1]);
    assert!(close(ranges[0].1, 12.0));
}

// ---------------------------------------------------------------------------------------------
// Abschluss-Fixwelle C2, M1, M2
// ---------------------------------------------------------------------------------------------

/// Ebene `angle` Grad um die x-Achse geneigt (steigt mit y um `tan(angle)`), durch `through`.
fn tilted_plane(d: &mut Document, angle: f64, through: DVec3) -> (FeatureId, Frame) {
    let a = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Angle {
                    axis: AxisRef::Standard(StdAxis::X),
                    angle,
                },
            }),
        )
        .unwrap();
    let fa = d.plane_frame(a).unwrap();
    let dist = (through - fa.origin).dot(fa.z);
    let p = d
        .add_feature(
            "Ebene 2",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Offset {
                    base: PlaneBase::Plane(a),
                    distance: dist,
                },
            }),
        )
        .unwrap();
    (p, d.plane_frame(p).unwrap())
}

fn sketch_feature(d: &mut Document, sk: Sketch) -> (FeatureId, Vec<planora_sketch::ProfileRef>) {
    let refs = sk.profiles().refs;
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
    (s, refs)
}

/// Höchster Punkt des Körpers (genaue Hülle; NURBS-Kanten über Kurvenpunkte).
fn top_z(s: &Solid) -> f64 {
    planora_kernel::bounds::exact_bounds(s, &[], &Tolerance::default())
        .unwrap()
        .max
        .z
}

/// Großer Bogen (R = 200, 206°, durch eine Sehne geschlossen) bis zu einer um 80° geneigten
/// Ebene: Der höchste Punkt des Bogens (y = R) liegt zwischen zwei Abtastpunkten; das Werkzeug
/// muss trotzdem bis in die Ebene reichen.
#[test]
fn large_arc_to_steep_plane_reaches_the_plane() {
    let r = 200.0;
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let at = |deg: f64| DVec2::new(r * deg.to_radians().cos(), r * deg.to_radians().sin());
    let c = sk.add_point(0.0, 0.0).unwrap();
    let (a, b) = (at(-13.0), at(193.0));
    let pa = sk.add_point(a.x, a.y).unwrap();
    let pb = sk.add_point(b.x, b.y).unwrap();
    sk.add_arc(c, pa, pb).unwrap();
    sk.add_line(pb, pa).unwrap();
    let (s, refs) = sketch_feature(&mut d, sk);
    let z0 = 300.0;
    let (p, fp) = tilted_plane(&mut d, 80.0, DVec3::new(0.0, 0.0, z0));
    let e = extrude(
        &mut d,
        s,
        refs,
        to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0),
    );
    let body = body_of(&d, e);
    assert_no_flat_top(body);
    let want = z0 + r * 80f64.to_radians().tan();
    let got = top_z(body);
    assert!(
        (got - want).abs() < 1e-3,
        "höchster Punkt {got} statt {want}"
    );
    // Nichts ragt über die Zielebene hinaus.
    let side = (DVec3::ZERO - fp.origin).dot(fp.z).signum();
    for (_, v) in body.vertices.iter() {
        assert!(
            (v.point - fp.origin).dot(fp.z) * side > -1e-6,
            "{:?}",
            v.point
        );
    }
}

/// Großer Spline (Bogen aus Kontrollpunkten, × 100) bis zu einer um 89° geneigten Ebene: Die
/// obere Schranke kommt aus den Kontrollpunkten, das Werkzeug reicht bis in die Ebene.
#[test]
fn large_spline_to_steep_plane_reaches_the_plane() {
    let k = 100.0;
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p: Vec<_> = [
        (0.0, 0.0),
        (2.0, 5.0),
        (5.0, 7.0),
        (9.0, 6.0),
        (12.0, 3.0),
        (14.0, 0.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(x * k, y * k).unwrap())
    .collect();
    let curve = sk.add_control_spline(&p, 3).unwrap();
    sk.add_line(p[5], p[0]).unwrap();
    // Höchster Punkt der Kurve, dicht abgetastet.
    let (lo, hi) = sk.curve_domain(curve).unwrap();
    let n = 200_000;
    let ymax = (0..=n)
        .map(|i| {
            sk.curve_eval(curve, lo + (hi - lo) * i as f64 / n as f64)
                .unwrap()
                .y
        })
        .fold(f64::MIN, f64::max);
    let (s, refs) = sketch_feature(&mut d, sk);
    let z0 = 100.0;
    let (pl, _) = tilted_plane(&mut d, 89.0, DVec3::new(0.0, 0.0, z0));
    let e = extrude(
        &mut d,
        s,
        refs,
        to_object(ExtentTarget::Base(PlaneBase::Plane(pl)), 0.0),
    );
    let want = z0 + ymax * 89f64.to_radians().tan();
    let body = body_of(&d, e);
    assert_no_flat_top(body);
    // Das feine Netz reicht bis an den höchsten Punkt der Schnittkurve (die genaue Hülle tastet
    // NURBS-Kanten nur ab und taugt hier nicht als Maß).
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.2,
    };
    let mesh = planora_mesh::tessellate(body, &options).unwrap();
    let got = mesh.positions.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!(got > want - 2.0, "höchster Punkt {got} statt {want}");
}

/// Ein zu kurzes Werkzeug ließe neben der geneigten Zielfläche einen Rest seines ebenen Deckels
/// (Normale ±z) stehen; außer dem Boden darf es keine solche Fläche geben.
fn assert_no_flat_top(body: &Solid) {
    for (_, f) in body.faces.iter() {
        let role = f.tag.as_ref().map(|t| t.role.clone()).unwrap_or_default();
        if let planora_kernel::Surface::Plane { frame } = &f.surface
            && role != "Boden"
        {
            assert!(
                frame.z.z.abs() < 1.0 - 1e-9,
                "ebene Fläche „{role}“ quer zur Richtung bei z = {}",
                frame.origin.z
            );
        }
    }
}

/// Handtest D1: auch ein schräges Ziel ganz hinter dem Start dreht die Richtung um; das Werkzeug
/// endet an der Zielebene unter dem Profil.
#[test]
fn tilted_plane_behind_start_flips_direction() {
    let (mut d, s, refs) = base();
    let (p, fp) = tilted_plane(&mut d, 30.0, DVec3::new(0.0, 0.0, -50.0));
    let e = extrude(
        &mut d,
        s,
        refs,
        to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0),
    );
    let b = body_of(&d, e);
    let (lo, hi) = z_range(b);
    assert!(close(hi, 0.0) && lo < -40.0, "z {lo}..{hi}");
    // Nichts ragt über die Zielebene hinaus (auf der Seite des Profils bleiben).
    let side = (DVec3::ZERO - fp.origin).dot(fp.z).signum();
    for (_, v) in b.vertices.iter() {
        assert!(
            (v.point - fp.origin).dot(fp.z) * side > -1e-9,
            "{:?}",
            v.point
        );
    }
}

/// Schneidet die Zielebene das Profil, gibt es keine eindeutige Richtung: benannter Fehler.
#[test]
fn tilted_plane_through_profile_is_error() {
    let (mut d, s, refs) = base();
    let (p, _) = tilted_plane(&mut d, 30.0, DVec3::new(0.0, 10.0, 0.0));
    let e = extrude(
        &mut d,
        s,
        refs,
        to_object(ExtentTarget::Base(PlaneBase::Plane(p)), 0.0),
    );
    assert_error(&d, e, &tr!("extrude-target-behind"));
}

/// Konus 20° und Ziel 60° geneigt (k = tan 20° · tan 60° ≈ 0,63): eigener, benannter Grund.
#[test]
fn taper_and_steep_target_is_named_error() {
    let (mut d, s, refs) = base();
    let (p, _) = tilted_plane(&mut d, 60.0, DVec3::new(0.0, 0.0, 10.0));
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 10.0,
                taper: 20.0,
                options: Some(Box::new(to_object(
                    ExtentTarget::Base(PlaneBase::Plane(p)),
                    0.0,
                ))),
            },
        )
        .unwrap();
    assert_error(&d, e, &tr!("extrude-target-too-steep"));
}

/// „Alle“ nimmt die genaue Hülle: Durch eine Kugel (oben bei z = 50) endet das Werkzeug genau
/// 1 mm über ihr, nicht am Netz.
#[test]
fn all_uses_exact_bounds_of_curved_bodies() {
    let (mut d, s, refs) = base();
    d.add_feature(
        "Kugel 1",
        FeatureKind::Sphere {
            radius: 20.0,
            origin: DVec3::new(5.0, 10.0, 30.0),
        },
    )
    .unwrap();
    let o = ExtrudeOptions {
        extent: Extent::All { flip: false },
        ..Default::default()
    };
    let e = extrude(&mut d, s, refs, o);
    let (lo, hi) = z_range(body_of(&d, e));
    assert!(close(lo, 0.0), "{lo}");
    assert!((hi - 51.0).abs() < 1e-9, "{hi}");
}
