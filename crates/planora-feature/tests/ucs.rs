//! Benutzerkoordinatensystem (TP 7 E3, Task 1): die gemessenen Fälle U1–U15 (Grundsystem), U20–U28
//! (Achsausrichtung) und U30–U34 (Winkel, Versatz) aus dem Fusion-Abgleich E3, die Regel `h`
//! (`hint_dir`) in ihren Grenzfällen, die Fehlerfälle und das Nachführen.
//!
//! Kanten: Die Kantenrichtung im PlanoraCAD-Kernel (Anfang → Ende) entspricht bei allen hier
//! benutzten Quaderkanten der Richtung der Tabelle; `edge_dir` sucht Anfang und Ende genau in
//! dieser Reihenfolge und bricht ab, wenn die Kante im Kernel umgekehrt steht.

#![allow(
    clippy::approx_constant,
    reason = "Tabellenwerte aus Fusion mit vier Nachkommastellen (0,7071 usw.)"
)]

use planora_feature::axes::AxisEdgeRef;
use planora_feature::planes::{AxisRef, PlaneBase, PointRef};
use planora_feature::*;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, PointId, Sketch};

/// Genauigkeit der Tabellenwerte (vier Nachkommastellen).
const EPS: f64 = 1e-4;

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

/// Der Testquader aus dem Fusion-Abgleich: (0, 0, 0)–(40, 30, 20).
fn fusion_box(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Quader1",
        FeatureKind::Box {
            size: v(40.0, 30.0, 20.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

/// Der Testzylinder: r = 10, h = 30, Boden bei (80, 0, 0), Achse +Z.
fn fusion_cylinder(d: &mut Document) -> FeatureId {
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

/// Gerade Kante von `p` nach `q` in genau dieser Richtung des Kernels (sonst Abbruch).
fn edge_dir(s: &Solid, p: DVec3, q: DVec3) -> EdgeRef {
    let tol = Tolerance::default();
    for (id, e) in s.edges.iter() {
        let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
        if a.distance(p) < 1e-9 && b.distance(q) < 1e-9 {
            return EdgeRef::from_edge(s, id, &tol).unwrap();
        }
        assert!(
            !(a.distance(q) < 1e-9 && b.distance(p) < 1e-9),
            "Kante {p} → {q} steht im Kernel umgekehrt"
        );
    }
    panic!("Kante {p} → {q} fehlt");
}

fn face_with_normal(s: &Solid, n: DVec3) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(f, _)| planora_sketch::plane_of_face(s, *f).is_some_and(|fr| fr.z.dot(n) > 0.999))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

fn face_of(s: &Solid, want: impl Fn(&Surface) -> bool) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

/// Ecke des Quaders `p` als Fangpunkt (Anfang der Kante nach `to`).
fn corner(d: &Document, q: FeatureId, p: DVec3, to: DVec3) -> SnapRef {
    SnapRef::Point(PointRef::EdgeEnd {
        edge: edge_dir(solid(d, q), p, to),
        end: false,
    })
}

/// Die Ecke (40, 30, 20) als Fangpunkt.
fn corner_top(d: &Document, q: FeatureId) -> SnapRef {
    corner(d, q, v(40.0, 30.0, 20.0), v(0.0, 30.0, 20.0))
}

fn corner_40_30_0(d: &Document, q: FeatureId) -> SnapRef {
    corner(d, q, v(40.0, 30.0, 0.0), v(0.0, 30.0, 0.0))
}

fn body_curve(d: &Document, q: FeatureId, p: DVec3, to: DVec3) -> AxisEdgeRef {
    AxisEdgeRef::Body(edge_dir(solid(d, q), p, to))
}

fn axis_edge(d: &Document, q: FeatureId, p: DVec3, to: DVec3) -> AxisRef {
    AxisRef::Edge(edge_dir(solid(d, q), p, to))
}

struct Lines {
    sketch: FeatureId,
    line: CurveId,
}

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze1",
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

/// Skizze mit einer (3D-)Linie von `a` nach `b`.
fn line_sketch(d: &mut Document, a: DVec3, b: DVec3) -> Lines {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let pa = sk.add_point3(a).unwrap();
    let pb = sk.add_point3(b).unwrap();
    let line = sk.add_line(pa, pb).unwrap();
    Lines {
        sketch: add_sketch(d, sk),
        line,
    }
}

fn ucs_of(snap: SnapRef) -> UcsFeature {
    UcsFeature::new(snap)
}

/// Legt das BKS an und liefert sein Koordinatensystem (der Status muss `Ok` sein).
fn frame_of(d: &mut Document, uf: UcsFeature) -> Frame {
    let id = d
        .add_feature("BKS 1", FeatureKind::Ucs(uf))
        .expect("anlegen");
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    d.ucs_frame(id).expect("kein Koordinatensystem")
}

/// Legt das BKS an und liefert die Fehlermeldung; es hat dann keine Lage.
fn error_of(d: &mut Document, uf: UcsFeature) -> String {
    let id = d.add_feature("BKS 1", FeatureKind::Ucs(uf)).unwrap();
    assert_eq!(d.ucs_frame(id), None, "ein Fehler hat keine Lage");
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        st => panic!("{st:?}"),
    }
}

fn near(a: DVec3, want: [f64; 3], what: &str) {
    assert!(
        a.distance(DVec3::from_array(want)) < EPS,
        "{what}: {a} ≠ {want:?}"
    );
}

/// Prüft Ursprung und die drei Achsen gegen die Tabelle.
fn check(f: Frame, o: [f64; 3], x: [f64; 3], y: [f64; 3], z: [f64; 3]) {
    near(f.origin, o, "O");
    near(f.x, x, "X");
    near(f.y, y, "Y");
    near(f.z, z, "Z");
    assert!(f.is_orthonormal(1e-9), "kein Rechtssystem: {f:?}");
}

/// Achsen der Welt am Ursprung `o`.
fn check_world_at(f: Frame, o: [f64; 3]) {
    check(f, o, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
}

fn edge_snap(curve: AxisEdgeRef, at: CurveAt) -> SnapRef {
    SnapRef::Curve { curve, at }
}

fn face_snap(face: FaceRef, at: FaceAt) -> SnapRef {
    SnapRef::Face { face, at }
}

// --- U1–U15: Grundsystem -----------------------------------------------------------------

#[test]
fn u1_corner_sketch_point_and_construction_point() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let snap = corner_top(&d, q);
    let f = frame_of(&mut d, ucs_of(snap));
    check_world_at(f, [40.0, 30.0, 20.0]);

    // Skizzenpunkt
    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let p: PointId = sk.add_point(10.0, 10.0).unwrap();
    let s = add_sketch(&mut d, sk);
    let snap = SnapRef::Point(PointRef::SketchPoint {
        sketch: s,
        point: p,
    });
    let f = frame_of(&mut d, ucs_of(snap));
    check_world_at(f, [10.0, 10.0, 0.0]);

    // Konstruktionspunkt
    let pt = d
        .add_feature(
            "Punkt 1",
            FeatureKind::Point(PointFeature {
                def: PointDef::AtPoint(PointRef::Origin),
            }),
        )
        .unwrap();
    let f = frame_of(&mut d, ucs_of(SnapRef::Point(PointRef::Construction(pt))));
    check_world_at(f, [0.0, 0.0, 0.0]);
}

#[test]
fn u2_edge_middle_along_minus_x() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = body_curve(&d, q, v(40.0, 30.0, 0.0), v(0.0, 30.0, 0.0));
    let f = frame_of(&mut d, ucs_of(edge_snap(c, CurveAt::Middle)));
    check(
        f,
        [20.0, 30.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
}

#[test]
fn u3_edge_middle_along_plus_y() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = body_curve(&d, q, v(40.0, 0.0, 0.0), v(40.0, 30.0, 0.0));
    let f = frame_of(&mut d, ucs_of(edge_snap(c, CurveAt::Middle)));
    check(
        f,
        [40.0, 15.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn edge_start_and_end() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = body_curve(&d, q, v(40.0, 0.0, 0.0), v(40.0, 30.0, 0.0));
    let start = frame_of(&mut d, ucs_of(edge_snap(c.clone(), CurveAt::Start)));
    near(start.origin, [40.0, 0.0, 0.0], "Anfang");
    let end = frame_of(&mut d, ucs_of(edge_snap(c, CurveAt::End)));
    near(end.origin, [40.0, 30.0, 0.0], "Ende");
    near(end.z, [0.0, 1.0, 0.0], "Z am Ende");
}

/// U4–U7: Skizzenlinie, Anfang. Der Anfang liegt nicht im Ursprung, damit er nicht mit dem
/// Nullpunkt verwechselt wird.
fn line_case(dir: DVec3, x: [f64; 3], y: [f64; 3], z: [f64; 3]) {
    let mut d = Document::new();
    let a = v(5.0, 6.0, 7.0);
    let l = line_sketch(&mut d, a, a + dir);
    let curve = AxisEdgeRef::Sketch {
        sketch: l.sketch,
        curve: l.line,
    };
    let f = frame_of(&mut d, ucs_of(edge_snap(curve, CurveAt::Start)));
    check(f, [5.0, 6.0, 7.0], x, y, z);
}

#[test]
fn u4_line_1_1_0() {
    line_case(
        v(1.0, 1.0, 0.0),
        [-0.7071, 0.7071, 0.0],
        [0.0, 0.0, 1.0],
        [0.7071, 0.7071, 0.0],
    );
}

#[test]
fn u5_line_1_2_3() {
    line_case(
        v(1.0, 2.0, 3.0),
        [-0.9636, 0.1482, 0.2224],
        [0.0, -0.8321, 0.5547],
        [0.2673, 0.5345, 0.8018],
    );
}

#[test]
fn u6_line_0_1_1() {
    line_case(
        v(0.0, 1.0, 1.0),
        [1.0, 0.0, 0.0],
        [0.0, 0.7071, -0.7071],
        [0.0, 0.7071, 0.7071],
    );
}

#[test]
fn u7_line_1_0_1() {
    line_case(
        v(1.0, 0.0, 1.0),
        [-0.7071, 0.0, 0.7071],
        [0.0, -1.0, 0.0],
        [0.7071, 0.0, 0.7071],
    );
}

#[test]
fn u8_face_plus_x_center() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let face = face_with_normal(solid(&d, q), DVec3::X);
    let f = frame_of(&mut d, ucs_of(face_snap(face, FaceAt::Center)));
    check(
        f,
        [40.0, 15.0, 10.0],
        [0.0, 0.0, 1.0],
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
    );
}

#[test]
fn u9_face_minus_z_center() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let face = face_with_normal(solid(&d, q), -DVec3::Z);
    let f = frame_of(&mut d, ucs_of(face_snap(face, FaceAt::Center)));
    check(
        f,
        [20.0, 15.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, -1.0],
    );
}

#[test]
fn u10_top_face_and_edge_middle() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let face = face_with_normal(solid(&d, q), DVec3::Z);
    let edge = edge_dir(solid(&d, q), v(40.0, 0.0, 20.0), v(40.0, 30.0, 20.0));
    let at = FaceAt::OnEdge {
        edge,
        at: CurveAt::Middle,
    };
    let f = frame_of(&mut d, ucs_of(face_snap(face, at)));
    check(
        f,
        [40.0, 15.0, 20.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
}

#[test]
fn u11_minus_x_face_and_edge_middle() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let face = face_with_normal(solid(&d, q), -DVec3::X);
    let edge = edge_dir(solid(&d, q), v(0.0, 30.0, 20.0), v(0.0, 0.0, 20.0));
    let at = FaceAt::OnEdge {
        edge,
        at: CurveAt::Middle,
    };
    let f = frame_of(&mut d, ucs_of(face_snap(face, at)));
    check(
        f,
        [0.0, 15.0, 20.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
    );
}

/// Kreiskante des Zylinders bei der Höhe `z`.
fn circle_edge_at_z(s: &Solid, z: f64) -> EdgeRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - z).abs() < 1e-9))
        .expect("Kreiskante fehlt");
    EdgeRef::from_edge(s, id, &tol).unwrap()
}

#[test]
fn u12_circle_edge_sketch_circle_and_profile_center() {
    let mut d = Document::new();
    let c = fusion_cylinder(&mut d);
    // Kreiskante, Mitte; die Kreisnormale des Kernels steht auf +Z (Fusion: 0, 0, 1).
    let edge = circle_edge_at_z(solid(&d, c), 30.0);
    let f = frame_of(
        &mut d,
        ucs_of(edge_snap(AxisEdgeRef::Body(edge), CurveAt::Center)),
    );
    check_world_at(f, [80.0, 0.0, 30.0]);

    // Skizzenkreis und Profil
    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let m = sk.add_point(80.0, 0.0).unwrap();
    let circle = sk.add_circle(m, 10.0).unwrap();
    let refs = sk.profiles().refs;
    let s = add_sketch(&mut d, sk);
    let curve = AxisEdgeRef::Sketch {
        sketch: s,
        curve: circle,
    };
    let f = frame_of(&mut d, ucs_of(edge_snap(curve, CurveAt::Center)));
    check_world_at(f, [80.0, 0.0, 0.0]);
    let snap = SnapRef::Profile {
        sketch: s,
        profile: ProfileSel::Refs(refs),
    };
    let f = frame_of(&mut d, ucs_of(snap));
    check_world_at(f, [80.0, 0.0, 0.0]);
}

/// Sketch mit einem geschlossenen Linienzug durch `pts` (Skizzenkoordinaten).
fn polygon(sk: &mut Sketch, pts: &[(f64, f64)]) {
    let ids: Vec<PointId> = pts
        .iter()
        .map(|p| sk.add_point(p.0, p.1).unwrap())
        .collect();
    for i in 0..ids.len() {
        sk.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
    }
}

/// Das L-Profil aus dem Abgleich (E3.2), um `deg` Grad um den Ursprung gedreht.
fn l_shape(deg: f64) -> Vec<(f64, f64)> {
    let (s, c) = deg.to_radians().sin_cos();
    [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 10.0),
        (10.0, 10.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ]
    .iter()
    .map(|(x, y)| (x * c - y * s, x * s + y * c))
    .collect()
}

/// Mitte des gewählten Profils (Nummer `idx` der Profile mit `want`) in Skizzenkoordinaten.
fn profile_center(sk: Sketch, pick: impl Fn(&planora_kernel::Profile) -> bool) -> Frame {
    let mut d = Document::new();
    let extracted = sk.profiles();
    let i = extracted
        .profiles
        .iter()
        .position(pick)
        .expect("Profil fehlt");
    let refs = vec![extracted.refs[i].clone()];
    let s = add_sketch(&mut d, sk);
    let snap = SnapRef::Profile {
        sketch: s,
        profile: ProfileSel::Refs(refs),
    };
    frame_of(&mut d, ucs_of(snap))
}

#[test]
fn profile_center_is_the_center_of_the_bounding_box_not_the_centroid() {
    // L-Profil: Mitte des Begrenzungsrechtecks (20, 15); der Schwerpunkt läge bei (15, 10).
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    polygon(&mut sk, &l_shape(0.0));
    let f = profile_center(sk, |_| true);
    near(f.origin, [20.0, 15.0, 0.0], "L");
    near(f.z, [0.0, 0.0, 1.0], "Z");
}

#[test]
fn profile_center_follows_the_sketch_axes() {
    // Dasselbe L in der Skizze um 30° gedreht: Rechteck in den Achsen der Skizze.
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    polygon(&mut sk, &l_shape(30.0));
    let f = profile_center(sk, |_| true);
    near(f.origin, [9.8205, 15.4904, 0.0], "L 30°");
}

#[test]
fn profile_center_ignores_holes_and_counts_arcs() {
    // Platte 40 × 30 mit Loch: Mitte (20, 15) ab ihrer Ecke.
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    polygon(
        &mut sk,
        &[(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)],
    );
    let m = sk.add_point(8.0, 10.0).unwrap();
    sk.add_circle(m, 3.0).unwrap();
    let f = profile_center(sk, |p| !p.holes.is_empty());
    near(f.origin, [20.0, 15.0, 0.0], "Platte mit Loch");

    // Äußere Kontur mit Bogen: Halbkreis über (0,0)–(20,0) mit Radius 10 ragt bis y = 10.
    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let a = sk.add_point(0.0, 0.0).unwrap();
    let b = sk.add_point(20.0, 0.0).unwrap();
    let c = sk.add_point(10.0, 0.0).unwrap();
    sk.add_line(a, b).unwrap();
    sk.add_arc(c, b, a).unwrap();
    let f = profile_center(sk, |_| true);
    let mid = f.origin;
    assert!(
        (mid.x - 10.0).abs() < 1e-3 && (mid.y - 5.0).abs() < 1e-3,
        "{mid}"
    );
}

#[test]
fn u16_end_face_of_a_doubly_tilted_extrusion() {
    // Skizzenebene durch die Welt-Gerade Richtung (2, 1, 0) durch den Ursprung, um 50° geneigt
    // (Normale (0,3426; −0,6852; 0,6428)); das L um 20° gedreht, 10 mm entlang der Normalen.
    let mut d = Document::new();
    let mut base = Sketch::new(Frame::WORLD, "Achse", Tolerance::default());
    let (p0, p1) = (
        base.add_point(0.0, 0.0).unwrap(),
        base.add_point(2.0, 1.0).unwrap(),
    );
    let line = base.add_line(p0, p1).unwrap();
    let axis_sketch = add_sketch(&mut d, base);
    let plane = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(planora_feature::planes::PlaneFeature::new(
                planora_feature::planes::PlaneDef::Angle {
                    axis: AxisRef::SketchLine {
                        sketch: axis_sketch,
                        curve: line,
                    },
                    angle: 50.0,
                },
            )),
        )
        .unwrap();
    let mut sk = Sketch::new(
        d.plane_frame(plane).expect("Ebene"),
        "Skizze 1",
        Tolerance::default(),
    );
    polygon(&mut sk, &l_shape(20.0));
    let refs = sk.profiles().refs;
    let s = d
        .add_feature(
            "Skizze 2",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnPlane(plane),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs.clone()),
                height: 10.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    // Profil: Mitte in den Achsen der Skizze.
    let f = frame_of(
        &mut d,
        ucs_of(SnapRef::Profile {
            sketch: s,
            profile: ProfileSel::Refs(refs),
        }),
    );
    // Die Messwerte stehen mit drei Nachkommastellen im Abgleich.
    assert!(
        f.origin.distance(v(7.678, 15.198, 12.108)) < 1e-3,
        "Profil: {}",
        f.origin
    );
    // Endfläche: Rechteck mit u = Welt-Y in die Fläche projiziert, v = n × u.
    let n = d.sketch_of(s).unwrap().frame().z;
    let face = face_with_normal(solid(&d, e), n);
    let f = frame_of(&mut d, ucs_of(face_snap(face, FaceAt::Center)));
    assert!(
        f.origin.distance(v(7.915, 7.422, 19.251)) < 1e-3,
        "Endfläche: {}",
        f.origin
    );
    near(f.x, [-0.9395, -0.2498, 0.2344], "X");
    near(f.y, [0.0, -0.6842, -0.7293], "Y");
    near(f.z, [0.3426, -0.6852, 0.6428], "Z");
}

#[test]
fn u13_sketch_arc_start_middle_end() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    let a = sk.add_point(10.0, 0.0).unwrap();
    let b = sk.add_point(0.0, 10.0).unwrap();
    let arc = sk.add_arc(c, a, b).unwrap();
    let s = add_sketch(&mut d, sk);
    let r = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
    for (at, o) in [
        (CurveAt::Start, [10.0, 0.0, 0.0]),
        (CurveAt::Middle, [r, r, 0.0]),
        (CurveAt::End, [0.0, 10.0, 0.0]),
    ] {
        let curve = AxisEdgeRef::Sketch {
            sketch: s,
            curve: arc,
        };
        let f = frame_of(&mut d, ucs_of(edge_snap(curve, at)));
        // Z ist die Bogennormale, nicht die Tangente.
        check_world_at(f, o);
    }
}

#[test]
fn u14_cylinder_axis_start_middle_end() {
    let mut d = Document::new();
    let c = fusion_cylinder(&mut d);
    let face = face_of(solid(&d, c), |s| matches!(s, Surface::Cylinder { .. }));
    for (at, o) in [
        (FaceAt::AxisStart, [80.0, 0.0, 0.0]),
        (FaceAt::AxisMiddle, [80.0, 0.0, 15.0]),
        (FaceAt::AxisEnd, [80.0, 0.0, 30.0]),
    ] {
        let f = frame_of(&mut d, ucs_of(face_snap(face.clone(), at)));
        check_world_at(f, o);
    }
}

#[test]
fn u15_sphere_and_torus_center() {
    let mut d = Document::new();
    let k = d
        .add_feature(
            "Kugel1",
            FeatureKind::Sphere {
                radius: 5.0,
                origin: v(10.0, 20.0, 30.0),
            },
        )
        .unwrap();
    let face = face_of(solid(&d, k), |s| matches!(s, Surface::Sphere { .. }));
    let f = frame_of(&mut d, ucs_of(face_snap(face, FaceAt::Center)));
    check_world_at(f, [10.0, 20.0, 30.0]);

    // Torus: obere Kreiskante des Testzylinders mit R 2 verrundet (Mittelkreis in z = 28).
    let c = fusion_cylinder(&mut d);
    let edge = circle_edge_at_z(solid(&d, c), 30.0);
    let t = d
        .add_feature(
            "Rundung",
            FeatureKind::Verrunden {
                body: BodyRef {
                    feature: c,
                    index: 0,
                },
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 2.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    let face = face_of(solid(&d, t), |s| matches!(s, Surface::Torus { .. }));
    let f = frame_of(&mut d, ucs_of(face_snap(face, FaceAt::Center)));
    check_world_at(f, [80.0, 0.0, 28.0]);
}

// --- U20–U28: Achsausrichtung -----------------------------------------------------------------

/// Kante +y, Kante −x, Kante +z des Quaders (Richtung, wie der Kernel sie hat).
fn plus_y(d: &Document, q: FeatureId) -> AxisRef {
    axis_edge(d, q, v(40.0, 0.0, 0.0), v(40.0, 30.0, 0.0))
}
fn minus_x(d: &Document, q: FeatureId) -> AxisRef {
    axis_edge(d, q, v(40.0, 30.0, 0.0), v(0.0, 30.0, 0.0))
}
fn plus_z(d: &Document, q: FeatureId) -> AxisRef {
    axis_edge(d, q, v(0.0, 0.0, 0.0), v(0.0, 0.0, 20.0))
}

fn with_dirs(snap: SnapRef, z: Option<AxisRef>, x: Option<AxisRef>) -> UcsFeature {
    UcsFeature {
        z_axis: z.map(DirRef::Axis),
        x_axis: x.map(DirRef::Axis),
        ..ucs_of(snap)
    }
}

fn sketch_line_axis(l: &Lines) -> AxisRef {
    AxisRef::SketchLine {
        sketch: l.sketch,
        curve: l.line,
    }
}

const CORNER: [f64; 3] = [40.0, 30.0, 20.0];

#[test]
fn u20_corner_z_edge_plus_y() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let uf = with_dirs(corner_top(&d, q), Some(plus_y(&d, q)), None);
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn u21_corner_z_line_1_2_3() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let l = line_sketch(&mut d, DVec3::ZERO, v(1.0, 2.0, 3.0));
    let uf = with_dirs(corner_top(&d, q), Some(sketch_line_axis(&l)), None);
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [-0.9636, 0.1482, 0.2224],
        [0.0, -0.8321, 0.5547],
        [0.2673, 0.5345, 0.8018],
    );
}

#[test]
fn u22_edge_snap_z_edge_plus_y() {
    // Das Grundsystem ist das des Fangpunkts (U2), nicht die Welt.
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let snap = edge_snap(
        body_curve(&d, q, v(40.0, 30.0, 0.0), v(0.0, 30.0, 0.0)),
        CurveAt::Middle,
    );
    let uf = with_dirs(snap, Some(plus_y(&d, q)), None);
    let f = frame_of(&mut d, uf);
    check(
        f,
        [20.0, 30.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn u23_corner_x_edge_minus_x() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let uf = with_dirs(corner_top(&d, q), None, Some(minus_x(&d, q)));
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
    );
}

#[test]
fn u24_corner_x_edge_plus_z() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let uf = with_dirs(corner_top(&d, q), None, Some(plus_z(&d, q)));
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [0.0, 0.0, 1.0],
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
    );
}

#[test]
fn u25_corner_x_line_1_2_3() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let l = line_sketch(&mut d, DVec3::ZERO, v(1.0, 2.0, 3.0));
    let uf = with_dirs(corner_top(&d, q), None, Some(sketch_line_axis(&l)));
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [0.2673, 0.5345, 0.8018],
        [0.8944, -0.4472, 0.0],
        [0.3586, 0.7171, -0.5976],
    );
}

#[test]
fn u26_z_edge_plus_y_x_edge_minus_x() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let uf = with_dirs(corner_top(&d, q), Some(plus_y(&d, q)), Some(minus_x(&d, q)));
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn u27_z_edge_plus_y_x_line_1_2_3() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let l = line_sketch(&mut d, DVec3::ZERO, v(1.0, 2.0, 3.0));
    let uf = with_dirs(
        corner_top(&d, q),
        Some(plus_y(&d, q)),
        Some(sketch_line_axis(&l)),
    );
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [-0.3162, 0.0, -0.9487],
        [-0.9487, 0.0, 0.3162],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn u28_x_parallel_to_z_is_ignored() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let uf = with_dirs(corner_top(&d, q), Some(plus_y(&d, q)), Some(plus_y(&d, q)));
    let f = frame_of(&mut d, uf);
    check(
        f,
        CORNER,
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
    );
}

#[test]
fn directions_from_faces_and_cylinders() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    // Ebene Fläche: ihre Außennormale.
    let mut uf = ucs_of(corner_top(&d, q));
    uf.z_axis = Some(DirRef::Plane(PlaneBase::Face(face_with_normal(
        solid(&d, q),
        DVec3::X,
    ))));
    let f = frame_of(&mut d, uf);
    near(f.z, [1.0, 0.0, 0.0], "Z aus Fläche +X");
    // Zylinderfläche: ihre Achse.
    let c = fusion_cylinder(&mut d);
    let mut uf = ucs_of(corner_top(&d, q));
    uf.x_axis = Some(DirRef::Revolved(face_of(solid(&d, c), |s| {
        matches!(s, Surface::Cylinder { .. })
    })));
    let f = frame_of(&mut d, uf);
    near(f.x, [0.0, 0.0, 1.0], "X aus Zylinderachse");
    assert!(f.is_orthonormal(1e-9));
    // Kegelfläche: ihre Achse.
    let k = d
        .add_feature(
            "Kegel1",
            FeatureKind::Cone {
                radius: 5.0,
                height: 10.0,
                origin: v(-40.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let mut uf = ucs_of(corner_top(&d, q));
    uf.x_axis = Some(DirRef::Revolved(face_of(solid(&d, k), |s| {
        matches!(s, Surface::Cone { .. })
    })));
    let f = frame_of(&mut d, uf);
    assert!(
        f.x.cross(DVec3::Z).length() < EPS,
        "X aus Kegelachse: {}",
        f.x
    );
}

#[test]
fn a_torus_gives_no_direction() {
    // Torus: obere Kreiskante des Testzylinders mit R 2 verrundet (wie U15).
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = fusion_cylinder(&mut d);
    let edge = circle_edge_at_z(solid(&d, c), 30.0);
    let t = d
        .add_feature(
            "Rundung",
            FeatureKind::Verrunden {
                body: BodyRef {
                    feature: c,
                    index: 0,
                },
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 2.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    let face = face_of(solid(&d, t), |s| matches!(s, Surface::Torus { .. }));
    let mut uf = ucs_of(corner_top(&d, q));
    uf.z_axis = Some(DirRef::Revolved(face));
    let msg = error_of(&mut d, uf);
    assert!(
        msg.contains(&planora_i18n::tr!("ucs-error-face-no-axis")),
        "{msg}"
    );
}

// --- U30–U34: Winkel und Versatz ------------------------------------------------------------

#[test]
fn u30_angles_x_y_z() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let mut uf = ucs_of(corner_40_30_0(&d, q));
    uf.angles = [30.0, 40.0, 50.0];
    let f = frame_of(&mut d, uf);
    check(
        f,
        [40.0, 30.0, 0.0],
        [0.4924, 0.87, 0.0252],
        [-0.5868, 0.3105, 0.7478],
        [0.6428, -0.383, 0.6634],
    );
}

#[test]
fn u31_angle_z_90_and_offset() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let mut uf = ucs_of(corner_40_30_0(&d, q));
    uf.angles = [0.0, 0.0, 90.0];
    uf.offsets = [1.0, 2.0, 3.0];
    let f = frame_of(&mut d, uf);
    // Der Versatz läuft entlang der Achsen vor den Winkeln.
    near(f.origin, [41.0, 32.0, 3.0], "O");
    near(f.x, [0.0, 1.0, 0.0], "X");
}

#[test]
fn u32_edge_middle_angle_z_90_and_offset() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let snap = edge_snap(
        body_curve(&d, q, v(40.0, 30.0, 0.0), v(0.0, 30.0, 0.0)),
        CurveAt::Middle,
    );
    let mut uf = ucs_of(snap);
    uf.angles = [0.0, 0.0, 90.0];
    uf.offsets = [1.0, 2.0, 3.0];
    let f = frame_of(&mut d, uf);
    check(
        f,
        [17.0, 32.0, 1.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, -1.0],
        [-1.0, 0.0, 0.0],
    );
}

#[test]
fn u33_z_edge_plus_y_angle_z_30_and_offset() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let mut uf = with_dirs(corner_40_30_0(&d, q), Some(plus_y(&d, q)), None);
    uf.angles = [0.0, 0.0, 30.0];
    uf.offsets = [1.0, 2.0, 3.0];
    let f = frame_of(&mut d, uf);
    near(f.origin, [41.0, 33.0, -2.0], "O");
    near(f.x, [0.866, 0.0, -0.5], "X");
}

#[test]
fn u34_angles_beyond_a_turn_are_accepted() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    for (big, small) in [(400.0, 40.0), (-200.0, 160.0)] {
        let mut a = ucs_of(corner_40_30_0(&d, q));
        a.angles = [big, 0.0, 0.0];
        let mut b = ucs_of(corner_40_30_0(&d, q));
        b.angles = [small, 0.0, 0.0];
        let (fa, fb) = (frame_of(&mut d, a), frame_of(&mut d, b));
        near(fa.y, fb.y.to_array(), "Y");
        near(fa.z, fb.z.to_array(), "Z");
    }
}

#[test]
fn stages_follow_rx_ry_rz_after_the_offset() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let mut uf = with_dirs(corner_40_30_0(&d, q), Some(plus_y(&d, q)), None);
    let tol = planora_math::Tolerance::default();
    let solids = [solid(&d, q)];
    let base = planora_feature::compute_ucs(&d, &uf, &solids, &tol).unwrap();
    uf.angles = [30.0, 40.0, 50.0];
    uf.offsets = [1.0, 2.0, 3.0];
    let st = planora_feature::ucs_stages(&d, &uf, &solids, &tol).unwrap();
    // Stufe 0: Grundsystem, entlang seiner eigenen Achsen verschoben.
    let o = base.origin + base.x + base.y * 2.0 + base.z * 3.0;
    assert!(st.iter().all(|f| f.origin.distance(o) < 1e-9));
    assert!(st[0].x.distance(base.x) < 1e-9 && st[0].z.distance(base.z) < 1e-9);
    // Jede Drehung lässt ihre eigene Achse stehen.
    assert!(st[1].x.distance(st[0].x) < 1e-9 && st[1].y.distance(st[0].y) > 0.1);
    assert!(st[2].y.distance(st[1].y) < 1e-9 && st[2].x.distance(st[1].x) > 0.1);
    assert!(st[3].z.distance(st[2].z) < 1e-9 && st[3].x.distance(st[2].x) > 0.1);
    let last = planora_feature::compute_ucs(&d, &uf, &solids, &tol).unwrap();
    assert_eq!(st[3], last);
}

// --- Regel h: Grenzfälle ----------------------------------------------------------------

#[test]
fn hint_dir_is_finite_unit_and_perpendicular_near_the_limits() {
    let tol = Tolerance::default();
    let z = DVec3::Z;
    // Winkel zwischen z und dem Hinweis: 0°, 1e-9°, 1e-3°, 90° ± 1e-9° und weitere.
    for deg in [
        0.0,
        1e-9,
        1e-3,
        90.0 - 1e-9,
        90.0,
        90.0 + 1e-9,
        180.0,
        135.0,
    ] {
        let t = f64::to_radians(deg);
        let x = v(t.sin(), 0.0, t.cos());
        let h = hint_dir(z, x, DVec3::Y, tol);
        assert!(h.is_finite(), "{deg}°: {h}");
        assert!(
            (h.length() - 1.0).abs() < 1e-12,
            "{deg}°: Länge {}",
            h.length()
        );
        assert!(
            h.dot(z).abs() < 1e-9,
            "{deg}°: nicht senkrecht, {}",
            h.dot(z)
        );
    }
}

#[test]
fn hint_dir_rule() {
    let tol = Tolerance::default();
    // parallel → Ausweichrichtung, senkrecht → Hinweis, sonst minus Projektion
    assert!(hint_dir(DVec3::X, DVec3::X, DVec3::Z, tol).distance(DVec3::Z) < 1e-12);
    assert!(hint_dir(DVec3::Y, DVec3::X, DVec3::Z, tol).distance(DVec3::X) < 1e-12);
    let h = hint_dir(v(1.0, 1.0, 0.0), DVec3::X, DVec3::Z, tol);
    assert!(h.distance(v(-0.7071067811865476, 0.7071067811865476, 0.0)) < 1e-12);
    // Ausweichrichtung selbst parallel: irgendeine senkrechte Richtung.
    let h = hint_dir(DVec3::X, DVec3::X, DVec3::X, tol);
    assert!(h.is_finite() && h.dot(DVec3::X).abs() < 1e-12);
}

// --- Fehler, Abhängigkeiten, Nachführen -------------------------------------------------------

#[test]
fn center_of_an_open_arc_is_an_error() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    let a = sk.add_point(10.0, 0.0).unwrap();
    let b = sk.add_point(0.0, 10.0).unwrap();
    let arc = sk.add_arc(c, a, b).unwrap();
    let s = add_sketch(&mut d, sk);
    let curve = AxisEdgeRef::Sketch {
        sketch: s,
        curve: arc,
    };
    let msg = error_of(&mut d, ucs_of(edge_snap(curve, CurveAt::Center)));
    assert!(
        msg.contains(&planora_i18n::tr!("ucs-error-no-center")),
        "{msg}"
    );
}

#[test]
fn center_of_a_straight_edge_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let curve = body_curve(&d, q, v(40.0, 0.0, 0.0), v(40.0, 30.0, 0.0));
    let msg = error_of(&mut d, ucs_of(edge_snap(curve, CurveAt::Center)));
    assert!(
        msg.contains(&planora_i18n::tr!("ucs-error-no-center")),
        "{msg}"
    );
}

#[test]
fn axis_station_on_a_plane_face_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let face = face_with_normal(solid(&d, q), DVec3::Z);
    let msg = error_of(&mut d, ucs_of(face_snap(face, FaceAt::AxisMiddle)));
    assert!(
        msg.contains(&planora_i18n::tr!("ucs-error-face-no-axis")),
        "{msg}"
    );
}

#[test]
fn axis_direction_from_a_curved_edge_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = fusion_cylinder(&mut d);
    let circle = circle_edge_at_z(solid(&d, c), 30.0);
    let mut uf = ucs_of(corner_top(&d, q));
    uf.z_axis = Some(DirRef::Axis(AxisRef::Edge(circle)));
    let msg = error_of(&mut d, uf);
    assert!(
        msg.contains(&planora_i18n::tr!("ucs-error-axis-not-line")),
        "{msg}"
    );
}

#[test]
fn the_origin_follows_the_box_edit() {
    // Kasten 20 → 35: Der Ursprung folgt.
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let snap = corner_top(&d, q);
    let id = d
        .add_feature("BKS 1", FeatureKind::Ucs(ucs_of(snap)))
        .unwrap();
    near(d.ucs_frame(id).unwrap().origin, CORNER, "vorher");
    d.update(q, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = 35.0;
        }
    })
    .unwrap();
    near(
        d.ucs_frame(id).unwrap().origin,
        [40.0, 30.0, 35.0],
        "nachher",
    );
}

#[test]
fn dependencies_of_snap_and_directions() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let l = line_sketch(&mut d, DVec3::ZERO, v(1.0, 2.0, 3.0));
    let mut uf = ucs_of(corner_top(&d, q));
    uf.z_axis = Some(DirRef::Axis(sketch_line_axis(&l)));
    let deps = FeatureKind::Ucs(uf).dependencies();
    assert!(deps.contains(&q) && deps.contains(&l.sketch), "{deps:?}");
    // Ein BKS am Ursprung verweist auf nichts.
    let origin = FeatureKind::Ucs(ucs_of(SnapRef::Point(PointRef::Origin)));
    assert!(origin.dependencies().is_empty());
}

#[test]
fn a_ucs_is_not_a_body_and_has_six_formula_fields() {
    let mut d = Document::new();
    let id = d
        .add_feature(
            "BKS 1",
            FeatureKind::Ucs(ucs_of(SnapRef::Point(PointRef::Origin))),
        )
        .unwrap();
    assert!(d.visible_bodies().is_empty());
    let mut kind = d.feature(id).unwrap().kind.clone();
    let keys = field_keys(&kind);
    assert_eq!(keys.len(), 6, "{keys:?}");
    assert!(set_field_value(&mut kind, FieldKey::WinkelZ, 30.0));
    assert!(set_field_value(&mut kind, FieldKey::VersatzY, 4.0));
    let FeatureKind::Ucs(uf) = &kind else {
        panic!()
    };
    assert_eq!(uf.angles, [0.0, 0.0, 30.0]);
    assert_eq!(uf.offsets, [0.0, 4.0, 0.0]);
    assert_eq!(UcsPart::ALL.len(), 7);
}

/// Augen der Kinder: ab Werk aus; Verweise auf fehlende Features oder solche, die kein BKS sind,
/// fallen weg, auch beim Löschen des BKS. Rückgängig bringt sie zurück.
#[test]
fn eyes_of_the_children_follow_the_ucs() {
    let mut d = Document::new();
    let snap = SnapRef::Point(PointRef::Origin);
    let u = d
        .add_feature("BKS 1", FeatureKind::Ucs(UcsFeature::new(snap)))
        .unwrap();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    assert!(d.visibility().ucs_parts.is_empty());
    let mut v = d.visibility().clone();
    v.ucs_parts = [u, cube, FeatureId(99)]
        .into_iter()
        .flat_map(|id| UcsPart::ALL.map(|p| (id, p)))
        .collect();
    d.set_visibility(v);
    let shown: Vec<_> = d.visibility().ucs_parts.iter().copied().collect();
    assert_eq!(shown, UcsPart::ALL.map(|p| (u, p)));
    let before = d.snapshot();
    d.delete(u).unwrap();
    assert!(d.visibility().is_default());
    d.restore(before).unwrap();
    assert_eq!(d.visibility().ucs_parts.len(), 7);
}
