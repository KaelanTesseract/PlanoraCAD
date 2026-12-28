//! Strecke der Konstruktionsachsen wie Fusion (TP 7 Achsen, Task 1): je Art der Achse die
//! fertige Strecke samt Überstand, so wie `display_segment` sie liefert. Die Werte stammen aus
//! der Messtabelle der Spec.

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature, AxisLine, display_segment};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::*;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn axis(def: AxisDef) -> FeatureKind {
    FeatureKind::Axis(AxisFeature { def })
}

fn add_box(d: &mut Document, lo: DVec3, hi: DVec3) -> FeatureId {
    d.add_feature(
        "Quader",
        FeatureKind::Box {
            size: hi - lo,
            origin: lo,
        },
    )
    .unwrap()
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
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

/// Gerade Kante zwischen `p` und `q` (in beliebiger Richtung).
fn edge_between(s: &Solid, p: DVec3, q: DVec3) -> EdgeRef {
    let tol = Tolerance::default();
    for (id, e) in s.edges.iter() {
        let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
        if (a.distance(p) < 1e-9 && b.distance(q) < 1e-9)
            || (a.distance(q) < 1e-9 && b.distance(p) < 1e-9)
        {
            return EdgeRef::from_edge(s, id, &tol).unwrap();
        }
    }
    panic!("Kante {p} – {q} fehlt");
}

/// Ecke `p` des Körpers als Punktbezug (über eine ihrer Kanten).
fn corner(s: &Solid, p: DVec3) -> PointRef {
    let tol = Tolerance::default();
    for (id, e) in s.edges.iter() {
        for (end, vtx) in [(false, e.start), (true, e.end)] {
            if s.vertices[vtx].point.distance(p) < 1e-9 {
                return PointRef::EdgeEnd {
                    edge: EdgeRef::from_edge(s, id, &tol).unwrap(),
                    end,
                };
            }
        }
    }
    panic!("Ecke {p} fehlt");
}

fn add_axis(d: &mut Document, def: AxisDef) -> AxisLine {
    let id = d.add_feature("Achse", axis(def)).unwrap();
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    d.axis_line(id).expect("keine Achse")
}

/// Endpunktpaar der Anzeigestrecke gegen `want` (Reihenfolge egal) mit Toleranz `tol`.
fn assert_segment_tol(line: &AxisLine, half: f64, want: (DVec3, DVec3), tol: f64) {
    let (a, b) = display_segment(line, half);
    let ok = |x: DVec3, y: DVec3| x.distance(y) < tol;
    assert!(
        (ok(a, want.0) && ok(b, want.1)) || (ok(a, want.1) && ok(b, want.0)),
        "Strecke ({a}) – ({b}) statt ({}) – ({})",
        want.0,
        want.1
    );
}

fn assert_segment(line: &AxisLine, want: (DVec3, DVec3)) {
    assert_segment_tol(line, 999.0, want, 1e-6);
}

const BOX_HI: (f64, f64, f64) = (40.0, 30.0, 20.0);

fn standard_box(d: &mut Document) -> FeatureId {
    add_box(d, DVec3::ZERO, v(BOX_HI.0, BOX_HI.1, BOX_HI.2))
}

fn sketch_with(d: &mut Document, build: impl FnOnce(&mut Sketch)) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    build(&mut sk);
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

#[test]
fn edge_axis_overhangs_ten_percent() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    let e = edge_between(solid(&d, b), v(40.0, 30.0, 20.0), v(0.0, 30.0, 20.0));
    let l = add_axis(&mut d, AxisDef::Edge(AxisEdgeRef::Body(e)));
    assert_segment(&l, (v(-4.0, 30.0, 20.0), v(44.0, 30.0, 20.0)));
}

#[test]
fn sketch_line_axis_overhangs_ten_percent() {
    let mut d = Document::new();
    let mut curve = None;
    let s = sketch_with(&mut d, |sk| {
        let a = sk.add_point(0.0, 100.0).unwrap();
        let b = sk.add_point(60.0, 100.0).unwrap();
        curve = Some(sk.add_line(a, b).unwrap());
    });
    let l = add_axis(
        &mut d,
        AxisDef::Edge(AxisEdgeRef::Sketch {
            sketch: s,
            curve: curve.unwrap(),
        }),
    );
    assert_segment(&l, (v(-6.0, 100.0, 0.0), v(66.0, 100.0, 0.0)));
}

#[test]
fn two_points_axis_overhangs_twenty_percent() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    let (p, q) = (
        corner(solid(&d, b), DVec3::ZERO),
        corner(solid(&d, b), v(40.0, 30.0, 20.0)),
    );
    let l = add_axis(&mut d, AxisDef::TwoPoints(p, q));
    assert_segment(&l, (v(-8.0, -6.0, -4.0), v(48.0, 36.0, 24.0)));
}

#[test]
fn revolved_axis_overhangs_half_the_face_height() {
    let mut d = Document::new();
    let mut cylinder = |radius: f64, height: f64, x: f64| {
        let c = d
            .add_feature(
                "Zylinder",
                FeatureKind::Cylinder {
                    radius,
                    height,
                    origin: v(x, 0.0, 0.0),
                },
            )
            .unwrap();
        let s = solid(&d, c);
        let tol = Tolerance::default();
        let (id, _) = s
            .faces
            .iter()
            .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
            .unwrap();
        FaceRef::from_face(s, id, &tol).unwrap()
    };
    let (f1, f2) = (cylinder(10.0, 30.0, 100.0), cylinder(30.0, 10.0, 300.0));
    let l1 = add_axis(&mut d, AxisDef::Revolved(f1));
    assert_segment(&l1, (v(100.0, 0.0, -15.0), v(100.0, 0.0, 45.0)));
    let l2 = add_axis(&mut d, AxisDef::Revolved(f2));
    assert_segment(&l2, (v(300.0, 0.0, -5.0), v(300.0, 0.0, 15.0)));
}

#[test]
fn perp_at_point_spans_the_body_plus_twenty_percent() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    let top = face_with_normal(solid(&d, b), DVec3::Z);
    let front = face_with_normal(solid(&d, b), -DVec3::Y);
    let l = add_axis(
        &mut d,
        AxisDef::PerpAtPoint {
            face: top,
            at: v(40.0, 30.0, 20.0),
        },
    );
    assert_segment(&l, (v(40.0, 30.0, -4.0), v(40.0, 30.0, 24.0)));
    let l = add_axis(
        &mut d,
        AxisDef::PerpAtPoint {
            face: front,
            at: v(40.0, 0.0, 20.0),
        },
    );
    assert_segment(&l, (v(40.0, -6.0, 20.0), v(40.0, 36.0, 20.0)));
}

#[test]
fn perp_to_face_spans_the_body_plus_half() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    let p = corner(solid(&d, b), v(40.0, 30.0, 20.0));
    let q = corner(solid(&d, b), v(40.0, 0.0, 20.0));
    let top = face_with_normal(solid(&d, b), DVec3::Z);
    let front = face_with_normal(solid(&d, b), -DVec3::Y);
    let l = add_axis(
        &mut d,
        AxisDef::PerpToFace {
            plane: PlaneBase::Face(top),
            point: p,
        },
    );
    assert_segment(&l, (v(40.0, 30.0, -10.0), v(40.0, 30.0, 30.0)));
    let l = add_axis(
        &mut d,
        AxisDef::PerpToFace {
            plane: PlaneBase::Face(front),
            point: q,
        },
    );
    assert_segment(&l, (v(40.0, -15.0, 20.0), v(40.0, 45.0, 20.0)));
}

#[test]
fn perp_to_face_reaches_a_point_off_the_body() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    // Zweiter Körper nur als Träger für den Punkt (40, 30, 60).
    let b2 = add_box(&mut d, v(40.0, 30.0, 60.0), v(50.0, 40.0, 70.0));
    let p = corner(solid(&d, b2), v(40.0, 30.0, 60.0));
    let top = face_with_normal(solid(&d, b), DVec3::Z);
    let l = add_axis(
        &mut d,
        AxisDef::PerpToFace {
            plane: PlaneBase::Face(top),
            point: p,
        },
    );
    // Intervall z 0…60 (Körper bis zum Punkt) um die Hälfte der Länge 60 je Ende erweitert.
    assert_segment(&l, (v(40.0, 30.0, -30.0), v(40.0, 30.0, 90.0)));
}

#[test]
fn perp_to_face_on_a_construction_plane_keeps_the_half_rule() {
    let mut d = Document::new();
    let b = standard_box(&mut d);
    let p = corner(solid(&d, b), v(40.0, 30.0, 20.0));
    let l = add_axis(
        &mut d,
        AxisDef::PerpToFace {
            plane: PlaneBase::Standard(StandardPlane::XY),
            point: p,
        },
    );
    // Spec-Festlegung 4: Fußpunkt ± halbe Kante des gezeichneten Ebenenrechtecks, schon in der
    // fertigen Strecke (die Anzeige braucht keine eigene Hälfte mehr).
    let h = include_plane_half(&[solid(&d, b)]);
    assert!(h > 25.0, "{h}");
    let (lo, hi) = l.span.expect("Strecke");
    assert!(
        (lo + h).abs() < 1e-9 && (hi - h).abs() < 1e-9,
        "{lo} … {hi}"
    );
    // Der Punkt der Achse ist der Fußpunkt auf der Ebene (z = 0), nicht der Bezugspunkt.
    assert_segment_tol(&l, 999.0, (v(40.0, 30.0, -h), v(40.0, 30.0, h)), 1e-6);
}

#[test]
fn perp_to_face_on_an_origin_plane_without_bodies_spans_the_minimum_half() {
    let mut d = Document::new();
    let l = add_axis(
        &mut d,
        AxisDef::PerpToFace {
            plane: PlaneBase::Standard(StandardPlane::XY),
            point: PointRef::Origin,
        },
    );
    assert_eq!(l.span, Some((-25.0, 25.0)));
    assert_segment_tol(&l, 999.0, (v(0.0, 0.0, -25.0), v(0.0, 0.0, 25.0)), 1e-9);
}

#[test]
fn circle_edge_axis_spans_the_radius() {
    let mut d = Document::new();
    let mut curve = None;
    let s = sketch_with(&mut d, |sk| {
        let c = sk.add_point(100.0, 100.0).unwrap();
        curve = Some(sk.add_circle(c, 20.0).unwrap());
    });
    let l = add_axis(
        &mut d,
        AxisDef::Edge(AxisEdgeRef::Sketch {
            sketch: s,
            curve: curve.unwrap(),
        }),
    );
    assert_segment(&l, (v(100.0, 100.0, -20.0), v(100.0, 100.0, 20.0)));
}

fn two_faces(d: &mut Document, a: (FeatureId, DVec3), b: (FeatureId, DVec3)) -> AxisLine {
    let fa = face_with_normal(solid(d, a.0), a.1);
    let fb = face_with_normal(solid(d, b.0), b.1);
    add_axis(
        d,
        AxisDef::TwoPlanes(PlaneBase::Face(fa), PlaneBase::Face(fb)),
    )
}

#[test]
fn two_faces_axis_uses_the_common_edge() {
    let mut d = Document::new();
    let b = add_box(&mut d, v(2000.0, 0.0, 0.0), v(2030.0, 40.0, 20.0));
    let (top, front, right) = (DVec3::Z, -DVec3::Y, DVec3::X);
    let l = two_faces(&mut d, (b, top), (b, front));
    assert_segment(&l, (v(1994.0, 0.0, 20.0), v(2036.0, 0.0, 20.0)));
    let l = two_faces(&mut d, (b, top), (b, right));
    assert_segment(&l, (v(2030.0, -8.0, 20.0), v(2030.0, 48.0, 20.0)));
    let l = two_faces(&mut d, (b, front), (b, right));
    assert_segment(&l, (v(2030.0, 0.0, -4.0), v(2030.0, 0.0, 24.0)));
}

#[test]
fn two_faces_axis_has_a_minimum_length() {
    let mut d = Document::new();
    let b = add_box(&mut d, v(1000.0, 0.0, 0.0), v(1100.0, 10.0, 10.0));
    // Kante 10 mm lang: mittig auf 0,423 · 100 mm gebracht (Messung: 42,3 mm).
    let l = two_faces(&mut d, (b, DVec3::Z), (b, DVec3::X));
    assert_segment_tol(
        &l,
        999.0,
        (v(1100.0, -16.15, 10.0), v(1100.0, 26.15, 10.0)),
        0.05,
    );
    let l = two_faces(&mut d, (b, DVec3::Z), (b, -DVec3::Y));
    assert_segment_tol(&l, 999.0, (v(980.0, 0.0, 10.0), v(1120.0, 0.0, 10.0)), 0.05);
}

#[test]
fn two_faces_without_overlap_use_the_mean_ends() {
    let mut d = Document::new();
    let b1 = add_box(&mut d, DVec3::ZERO, v(10.0, 10.0, 10.0));
    let b2 = add_box(&mut d, v(20.0, 0.0, 0.0), v(30.0, 10.0, 10.0));
    // Mittel der Anfänge 0 und 20, Mittel der Enden 10 und 30 (Regel aus M-B4).
    let l = two_faces(&mut d, (b1, DVec3::Z), (b2, -DVec3::Y));
    assert_segment(&l, (v(8.0, 0.0, 10.0), v(22.0, 0.0, 10.0)));
}

#[test]
fn two_origin_planes_axis_is_fixed() {
    let mut d = Document::new();
    let mut origin = |a, b| {
        add_axis(
            &mut d,
            AxisDef::TwoPlanes(PlaneBase::Standard(a), PlaneBase::Standard(b)),
        )
    };
    let l = origin(StandardPlane::XY, StandardPlane::XZ);
    assert_segment(&l, (v(-1.0, 0.0, 0.0), v(23.5, 0.0, 0.0)));
    let l = origin(StandardPlane::XY, StandardPlane::YZ);
    assert_segment(&l, (v(0.0, -1.0, 0.0), v(0.0, 23.5, 0.0)));
    let l = origin(StandardPlane::YZ, StandardPlane::XZ);
    assert_segment(&l, (v(0.0, 0.0, -1.0), v(0.0, 0.0, 23.5)));
}

#[test]
fn two_construction_planes_axis_uses_drawn_rectangles() {
    let mut d = Document::new();
    let mut offset = |base, distance| {
        d.add_feature(
            "Ebene",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(base),
                distance,
                to: None,
            })),
        )
        .unwrap()
    };
    // Die Normale von XZ ist −Y: −50 legt die Ebene auf y = +50.
    let (p1, p2) = (
        offset(StandardPlane::XY, 50.0),
        offset(StandardPlane::XZ, -50.0),
    );
    // Messung M-B4: beide Rechtecke 0,75…21,75, dazu 20 % je Ende.
    let l = add_axis(
        &mut d,
        AxisDef::TwoPlanes(PlaneBase::Plane(p1), PlaneBase::Plane(p2)),
    );
    assert_segment(&l, (v(-3.45, 50.0, 50.0), v(25.95, 50.0, 50.0)));
}

#[test]
fn a_span_without_finite_values_falls_back_to_the_half() {
    let line = AxisLine {
        point: v(1.0, 2.0, 3.0),
        dir: DVec3::X,
        span: Some((f64::NAN, 1.0)),
    };
    let (a, b) = display_segment(&line, 50.0);
    assert!(a.is_finite() && b.is_finite());
    assert!(a.distance(v(-49.0, 2.0, 3.0)) < 1e-9 && b.distance(v(51.0, 2.0, 3.0)) < 1e-9);
}

#[test]
fn circle_edge_of_a_body_spans_the_radius() {
    // Kreiskante eines Zylinders: ebenfalls (−r, r) um den Mittelpunkt.
    let mut d = Document::new();
    let c = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let s = solid(&d, c);
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - 20.0).abs() < 1e-9))
        .unwrap();
    let e = EdgeRef::from_edge(s, id, &tol).unwrap();
    let l = add_axis(&mut d, AxisDef::Edge(AxisEdgeRef::Body(e)));
    assert_segment(&l, (v(0.0, 0.0, 15.0), v(0.0, 0.0, 25.0)));
}

/// Messung (Gesamtreview, Important 2): `compute_axis` kostet höchstens ein Netz je Körper.
/// „Lotrecht an Punkt“ und „Lotrecht zur Fläche“ (Ursprungsebene, halbe Ebenenkante) an einer
/// großen Kugel kosten je Aufruf höchstens so viel wie ein Netz des Körpers (Median aus 21
/// Läufen, Release; Grenze 1,5 × Netz + 1 ms); „Zwei Ebenen“ (Zylinderdeckfläche und XZ) ein
/// Netz plus drei Suchen der Fläche.
#[test]
#[ignore = "Messung, im Release-Build mit --run-ignored only"]
fn compute_axis_triangulates_a_large_body_once() {
    fn median_ms(mut f: impl FnMut()) -> f64 {
        let mut v: Vec<f64> = (0..21)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    }
    let mut d = Document::new();
    let ball = d
        .add_feature(
            "Kugel",
            FeatureKind::Sphere {
                radius: 2000.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let s = solid(&d, ball);
    let tol = Tolerance::default();
    let (face, _) = s.faces.iter().next().unwrap();
    let face = FaceRef::from_face(s, face, &tol).unwrap();
    let solids = [s];
    let netz = median_ms(|| {
        let _ = planora_mesh::tessellate(s, &planora_mesh::TessellationOptions::default());
    });
    let defs = [
        (
            "Lotrecht an Punkt",
            AxisDef::PerpAtPoint {
                face,
                at: v(2000.0, 0.0, 0.0),
            },
        ),
        (
            "Lotrecht zur Fläche",
            AxisDef::PerpToFace {
                plane: PlaneBase::Standard(StandardPlane::XY),
                point: PointRef::Origin,
            },
        ),
    ];
    for (name, def) in defs {
        let af = AxisFeature { def };
        let line = compute_axis(&d, &af, &solids, &tol).unwrap();
        assert!(line.span.is_some(), "{name}");
        let ms = median_ms(|| {
            let _ = compute_axis(&d, &af, &solids, &tol);
        });
        println!("compute_axis {name}: {ms:.2} ms; ein Netz: {netz:.2} ms");
        assert!(
            ms < 1.5 * netz + 1.0,
            "{name}: {ms} ms gegen Netz {netz} ms"
        );
    }
    // „Zwei Ebenen“: Deckfläche eines großen Zylinders und XZ. Die Fläche liefert ihre
    // Netzpunkte, XZ die halbe Ebenenkante – beides aus demselben Netz.
    let mut d = Document::new();
    let roll = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 2000.0,
                height: 50.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let s = solid(&d, roll);
    let top = face_with_normal(s, DVec3::Z);
    let solids = [s];
    let netz = median_ms(|| {
        let _ = planora_mesh::tessellate(s, &planora_mesh::TessellationOptions::default());
    });
    let af = AxisFeature {
        def: AxisDef::TwoPlanes(
            PlaneBase::Face(top.clone()),
            PlaneBase::Standard(StandardPlane::XZ),
        ),
    };
    let line = compute_axis(&d, &af, &solids, &tol).unwrap();
    assert!(line.span.is_some());
    let ms = median_ms(|| {
        let _ = compute_axis(&d, &af, &solids, &tol);
    });
    let finden = median_ms(|| {
        let _ = resolve_face(&solids, &top, &tol);
    });
    // Drei Suchen der Fläche (Ebene, Fusion-Normale, Intervall) plus ein Netz.
    println!(
        "compute_axis Zwei Ebenen: {ms:.2} ms; ein Netz: {netz:.2} ms; Fläche finden: {finden:.2} ms"
    );
    assert!(
        ms < 1.5 * netz + 3.5 * finden + 1.0,
        "Zwei Ebenen: {ms} ms gegen Netz {netz} ms und Suche {finden} ms"
    );
}
