//! Bewegung von Körpern rechnen (TP 9 E1, Task 1): [`Motion::matrix`] und [`LineRef::resolve`].

use planora_feature::planes::{AxisRef, PointRef, StdAxis};
use planora_feature::*;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DMat3, DMat4, DQuat, DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

/// Genauigkeit der Lagen in mm.
const EPS: f64 = 1e-9;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

/// Quader (0, 0, 0)–(40, 30, 20).
fn add_box(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Quader1",
        FeatureKind::Box {
            size: v(40.0, 30.0, 20.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

/// Zylinder r = 10, h = 30, Boden bei (80, 0, 0), Achse +Z.
fn add_cylinder(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Zylinder1",
        FeatureKind::Cylinder {
            radius: 10.0,
            height: 30.0,
            origin: v(80.0, 0.0, 0.0),
        },
    )
    .unwrap()
}

/// Gerade Kante von `p` nach `q` in genau dieser Richtung des Kernels.
fn edge(s: &Solid, p: DVec3, q: DVec3) -> EdgeRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            s.vertices[e.start].point.distance(p) < EPS && s.vertices[e.end].point.distance(q) < EPS
        })
        .unwrap_or_else(|| panic!("Kante {p} → {q} fehlt"));
    EdgeRef::from_edge(s, id, &tol).unwrap()
}

fn face(s: &Solid, want: impl Fn(&Surface) -> bool) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

fn matrix(m: &Motion, d: &Document, solids: &[&Solid]) -> DMat4 {
    m.matrix(d, solids, &Tolerance::default()).unwrap()
}

#[track_caller]
fn maps(m: DMat4, from: DVec3, to: DVec3) {
    let got = m.transform_point3(from);
    assert!(got.distance(to) < EPS, "{from} → {got}, erwartet {to}");
}

fn rotate(axis: LineRef, angle_deg: f64) -> Motion {
    Motion::Rotate { axis, angle_deg }
}

#[test]
fn free_rotates_about_the_origin_then_translates() {
    let d = Document::default();
    let m = Motion::Free {
        rotation: DQuat::from_rotation_z(90f64.to_radians()),
        translation: v(10.0, 0.0, 0.0),
    };
    maps(matrix(&m, &d, &[]), DVec3::X, v(10.0, 1.0, 0.0));
}

#[test]
fn free_normalises_the_rotation_and_rejects_invalid_values() {
    let d = Document::default();
    let tol = Tolerance::default();
    let free = |rotation, translation| Motion::Free {
        rotation,
        translation,
    };
    let q = DQuat::from_rotation_z(90f64.to_radians());
    for k in [3.0, 1e-170, 1e200] {
        let scaled = DQuat::from_xyzw(q.x * k, q.y * k, q.z * k, q.w * k);
        maps(
            matrix(&free(scaled, DVec3::ZERO), &d, &[]),
            DVec3::X,
            DVec3::Y,
        );
    }
    for bad in [
        free(DQuat::from_xyzw(0.0, 0.0, 0.0, 0.0), DVec3::ZERO),
        free(DQuat::from_xyzw(f64::NAN, 0.0, 0.0, 1.0), DVec3::ZERO),
        free(DQuat::IDENTITY, v(f64::INFINITY, 0.0, 0.0)),
        Motion::Translate {
            space: Space::Design,
            delta: v(0.0, f64::NAN, 0.0),
        },
        Motion::Along {
            dir: DirRef::Axis(AxisRef::Standard(StdAxis::X)),
            distance: f64::INFINITY,
        },
        rotate(LineRef::Axis(AxisRef::Standard(StdAxis::X)), f64::NAN),
        Motion::PointToPosition {
            point: SnapRef::Point(PointRef::Origin),
            space: Space::Design,
            position: v(0.0, 0.0, f64::NAN),
        },
    ] {
        assert!(
            matches!(
                bad.matrix(&d, &[], &tol),
                Err(FeatureError::InvalidInput(_))
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn translate_component_and_design_are_equal_until_tp17() {
    let d = Document::default();
    let of = |space| {
        matrix(
            &Motion::Translate {
                space,
                delta: v(1.0, 2.0, 3.0),
            },
            &d,
            &[],
        )
    };
    assert_eq!(of(Space::Component), of(Space::Design));
    maps(of(Space::Design), DVec3::ZERO, v(1.0, 2.0, 3.0));
}

#[test]
fn along_an_edge_uses_its_direction() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let s = solid(&d, b);
    // Die Y-Kante, die im Kernel in +Y läuft.
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            let way = s.vertices[e.end].point - s.vertices[e.start].point;
            way.distance(v(0.0, 30.0, 0.0)) < EPS
        })
        .expect("Y-Kante");
    let e = EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap();
    let m = Motion::Along {
        dir: DirRef::Axis(AxisRef::Edge(e)),
        distance: 7.0,
    };
    maps(matrix(&m, &d, &[s]), DVec3::ZERO, v(0.0, 7.0, 0.0));
    assert!(m.dependencies().contains(&b));
}

#[test]
fn rotate_about_an_edge_keeps_the_edge() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let s = solid(&d, b);
    let (p, q) = (v(40.0, 0.0, 0.0), v(40.0, 0.0, 20.0));
    let m = rotate(LineRef::Axis(AxisRef::Edge(edge(s, p, q))), 90.0);
    let t = matrix(&m, &d, &[s]);
    maps(t, p, p);
    maps(t, q, q);
    maps(t, DVec3::ZERO, v(40.0, -40.0, 0.0));
    assert!(m.dependencies().contains(&b));
}

#[test]
fn rotate_about_a_3d_sketch_line_uses_its_height() {
    let mut d = Document::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let a = sk.add_point3(v(5.0, 0.0, 8.0)).unwrap();
    let b = sk.add_point3(v(5.0, 10.0, 8.0)).unwrap();
    let curve = sk.add_line(a, b).unwrap();
    let sketch = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let m = rotate(LineRef::Axis(AxisRef::SketchLine { sketch, curve }), 180.0);
    maps(matrix(&m, &d, &[]), DVec3::ZERO, v(10.0, 0.0, 16.0));
    assert_eq!(m.dependencies(), vec![sketch]);
}

#[test]
fn rotate_about_a_cylinder_face_uses_its_axis() {
    let mut d = Document::default();
    let c = add_cylinder(&mut d);
    let s = solid(&d, c);
    let f = face(s, |s| matches!(s, Surface::Cylinder { .. }));
    let m = rotate(LineRef::Revolved(f), 90.0);
    let t = matrix(&m, &d, &[s]);
    maps(t, v(80.0, 0.0, 12.0), v(80.0, 0.0, 12.0));
    maps(t, DVec3::ZERO, v(80.0, -80.0, 0.0));
    assert_eq!(m.dependencies(), vec![c]);
}

#[test]
fn a_flat_face_is_no_rotation_axis() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let s = solid(&d, b);
    let f = face(s, |s| matches!(s, Surface::Plane { .. }));
    let got = rotate(LineRef::Revolved(f), 90.0).matrix(&d, &[s], &Tolerance::default());
    assert_eq!(
        got,
        Err(FeatureError::InvalidInput(planora_i18n::tr!(
            "ucs-error-face-no-axis"
        )))
    );
}

#[test]
fn point_to_point_moves_only() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let s = solid(&d, b);
    let e = edge(s, v(40.0, 0.0, 0.0), v(40.0, 0.0, 20.0));
    let m = Motion::PointToPoint {
        from: SnapRef::Point(PointRef::Origin),
        to: SnapRef::Point(PointRef::EdgeEnd { edge: e, end: true }),
    };
    let t = matrix(&m, &d, &[s]);
    assert_eq!(DMat3::from_mat4(t), DMat3::IDENTITY);
    maps(t, DVec3::ZERO, v(40.0, 0.0, 20.0));
    assert!(m.dependencies().contains(&b));
}

#[test]
fn point_to_position_puts_the_point_there() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let s = solid(&d, b);
    let e = edge(s, v(40.0, 0.0, 0.0), v(40.0, 0.0, 20.0));
    let m = Motion::PointToPosition {
        point: SnapRef::Point(PointRef::EdgeEnd { edge: e, end: true }),
        space: Space::Design,
        position: v(-1.0, 2.0, -3.0),
    };
    let t = matrix(&m, &d, &[s]);
    assert_eq!(DMat3::from_mat4(t), DMat3::IDENTITY);
    maps(t, v(40.0, 0.0, 20.0), v(-1.0, 2.0, -3.0));
}

#[test]
fn a_round_edge_is_no_rotation_axis() {
    let mut d = Document::default();
    let c = add_cylinder(&mut d);
    let s = solid(&d, c);
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| !matches!(e.curve, Curve::Line { .. }))
        .expect("Rundkante");
    let e = EdgeRef::from_edge(s, id, &tol).unwrap();
    let got = rotate(LineRef::Axis(AxisRef::Edge(e)), 90.0).matrix(&d, &[s], &tol);
    assert_eq!(
        got,
        Err(FeatureError::InvalidInput(planora_i18n::tr!(
            "ucs-error-axis-not-line"
        )))
    );
}

/// Feste Zufallsfolge (SplitMix64), Werte in [−1, 1).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    fn vec(&mut self, size: f64) -> DVec3 {
        v(self.next(), self.next(), self.next()) * size
    }
}

#[test]
fn every_motion_is_rigid() {
    let tol = Tolerance::default();
    let mut rng = Rng(9);
    for i in 0..100 {
        // Schräge Linie als Achse bzw. Richtung, ihre Enden als Punkte.
        let mut d = Document::default();
        let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
        let start = rng.vec(100.0);
        let a = sk.add_point3(start).unwrap();
        let b = sk.add_point3(start + rng.vec(50.0)).unwrap();
        let curve = sk.add_line(a, b).unwrap();
        let sketch = d
            .add_feature(
                "Skizze1",
                FeatureKind::Sketch(SketchFeature {
                    sketch: sk,
                    plane: SketchPlane::Standard(StandardPlane::XY),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                }),
            )
            .unwrap();
        let line = AxisRef::SketchLine { sketch, curve };
        let point = |point| SnapRef::Point(PointRef::SketchPoint { sketch, point });
        let motions = [
            Motion::Free {
                rotation: DQuat::from_xyzw(rng.next(), rng.next(), rng.next(), rng.next()),
                translation: rng.vec(1000.0),
            },
            Motion::Translate {
                space: Space::Component,
                delta: rng.vec(1000.0),
            },
            Motion::Along {
                dir: DirRef::Axis(line.clone()),
                distance: rng.next() * 1000.0,
            },
            rotate(LineRef::Axis(line), rng.next() * 720.0),
            Motion::PointToPoint {
                from: point(a),
                to: point(b),
            },
            Motion::PointToPosition {
                point: point(a),
                space: Space::Design,
                position: rng.vec(1000.0),
            },
        ];
        for m in motions {
            let t = m.matrix(&d, &[], &tol).unwrap();
            let r = DMat3::from_mat4(t);
            let off = r.transpose() * r;
            assert!(
                off.abs_diff_eq(DMat3::IDENTITY, 1e-12),
                "Lage {i}: {m:?}: RᵀR = {off}"
            );
            assert!(
                (r.determinant() - 1.0).abs() < 1e-12,
                "Lage {i}: {m:?}: det = {}",
                r.determinant()
            );
            assert_eq!(t.row(3).to_array(), [0.0, 0.0, 0.0, 1.0]);
        }
    }
}

/// Punkt und Richtung einer Geraden gegen den Stand `solids`.
fn line(l: &LineRef, d: &Document, solids: &[&Solid]) -> (DVec3, DVec3) {
    l.resolve(d, solids, &Tolerance::default()).unwrap()
}

#[test]
fn rotate_about_a_cone_face_uses_its_axis() {
    let mut d = Document::default();
    let c = d
        .add_feature(
            "Kegel1",
            FeatureKind::Cone {
                radius: 10.0,
                height: 30.0,
                origin: v(80.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let s = solid(&d, c);
    let l = LineRef::Revolved(face(s, |s| matches!(s, Surface::Cone { .. })));
    let (p, dir) = line(&l, &d, &[s]);
    assert!((p - v(80.0, 0.0, p.z)).length() < EPS, "{p}");
    assert!((dir.z.abs() - 1.0).abs() < EPS, "{dir}");
    let t = matrix(&rotate(l, 90.0), &d, &[s]);
    maps(t, v(80.0, 0.0, 12.0), v(80.0, 0.0, 12.0));
    maps(t, DVec3::ZERO, v(80.0, -80.0 * dir.z, 0.0));
}

#[test]
fn a_construction_axis_gives_its_own_point() {
    let mut d = Document::default();
    let b = add_box(&mut d);
    let e = edge(solid(&d, b), v(40.0, 30.0, 0.0), v(40.0, 30.0, 20.0));
    let a = d
        .add_feature(
            "Achse1",
            FeatureKind::Axis(axes::AxisFeature {
                def: axes::AxisDef::Edge(axes::AxisEdgeRef::Body(e)),
            }),
        )
        .unwrap();
    let l = LineRef::Axis(AxisRef::Construction(a));
    let (p, dir) = line(&l, &d, &[]);
    assert!((p - v(40.0, 30.0, p.z)).length() < EPS, "{p}");
    assert!(dir.distance(DVec3::Z) < EPS, "{dir}");
    maps(
        matrix(&rotate(l, 180.0), &d, &[]),
        DVec3::ZERO,
        v(80.0, 60.0, 0.0),
    );
}

#[test]
fn a_ucs_axis_starts_at_the_ucs_origin() {
    let mut d = Document::default();
    let mut u = ucs::UcsFeature::new(SnapRef::Point(PointRef::Origin));
    u.offsets = [10.0, 20.0, 5.0];
    let u = d.add_feature("BKS1", FeatureKind::Ucs(u)).unwrap();
    let l = LineRef::Axis(AxisRef::Ucs(u, StdAxis::Z));
    let (p, dir) = line(&l, &d, &[]);
    assert!(p.distance(v(10.0, 20.0, 5.0)) < EPS, "{p}");
    assert!(dir.distance(DVec3::Z) < EPS, "{dir}");
    maps(
        matrix(&rotate(l, 180.0), &d, &[]),
        DVec3::ZERO,
        v(20.0, 40.0, 0.0),
    );
}
