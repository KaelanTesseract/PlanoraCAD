//! Rundung und Fase an ovalen Kanten (Restpunkte vor dev.10, Aufgabe 5.1, T-C4): runde Zylinder,
//! Löcher und Kegelstümpfe, in einer Richtung gestreckt. Sollwerte sind die Messung in Fusion und
//! bei senkrechter Wand die exakte Formel: Zwickelfläche mal Weg ihres Schwerpunkts.

use planora_kernel::blend::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use std::f64::consts::PI;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
/// Abstand zu Fusion (mm³), wie in `blend_seams`.
const FUSION: f64 = 0.02;
/// Abstand zur Formel (mm³): Die Hautfläche liegt bis 5e-6 mm neben der genauen Rundung.
const EXACT: f64 = 2e-3;
/// Lagen der Naht (Grad), gedreht vor dem Strecken.
const SEAMS: [f64; 4] = [0.0, 37.0, 90.0, 200.0];

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn put(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Um `seam` gedreht und in x auf das 1,6-Fache gestreckt: aus r 10 wird 32 × 20.
fn oval(s: &Solid, seam: f64) -> Solid {
    put(s, DMat4::from_rotation_z(seam.to_radians()))
        .scaled(DVec3::ZERO, DVec3::new(1.6, 1.0, 1.0))
        .unwrap()
}

fn oval_cylinder(z: f64, h: f64, seam: f64) -> Solid {
    let c = oval(&k().make_cylinder(10.0, h).unwrap(), seam);
    put(&c, DMat4::from_translation(DVec3::new(0.0, 0.0, z)))
}

fn plate() -> Solid {
    let b = k().make_box(DVec3::new(60.0, 60.0, 10.0)).unwrap();
    put(&b, DMat4::from_translation(DVec3::new(-30.0, -30.0, 0.0)))
}

/// Ovale Kanten in Höhe `z`.
fn rim(s: &Solid, z: f64) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .filter(|(_, e)| {
            matches!(e.curve, Curve::Ellipse { .. })
                && (e.curve.point(e.t0).z - z).abs() < 1e-9
                && (e.curve.point(0.5 * (e.t0 + e.t1)).z - z).abs() < 1e-9
        })
        .map(|(id, _)| id)
        .collect()
}

fn blend(s: &Solid, e: &[Id<Edge>], kind: BlendKind) -> Result<Blended, BlendError> {
    assert!(!e.is_empty(), "keine ovale Kante gefunden");
    let edges = e
        .iter()
        .map(|&edge| BlendEdge {
            edge,
            first_face: None,
        })
        .collect();
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind,
            tangent_chain: true,
        },
    )
}

fn round(radius: f64) -> BlendKind {
    BlendKind::Fillet { radius }
}

fn bevel(distance: f64) -> BlendKind {
    BlendKind::ChamferEqual { distance }
}

/// Umfang der Ellipse 32 × 20 (Trapezregel, bei periodischen Funktionen genau).
fn perimeter() -> f64 {
    let n = 720;
    (0..n)
        .map(|i| {
            let (s, c) = (2.0 * PI * i as f64 / n as f64).sin_cos();
            (16.0 * s).hypot(10.0 * c)
        })
        .sum::<f64>()
        * 2.0
        * PI
        / n as f64
}

/// Volumen der Rundung bzw. Fase an einer senkrechten ovalen Wand; `inside`: Der Zwickel liegt
/// auf der Seite der Achse.
fn wedge(r: f64, fillet: bool, inside: bool) -> f64 {
    let (area, centroid) = if fillet {
        (
            (1.0 - PI / 4.0) * r * r,
            r * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI)),
        )
    } else {
        (0.5 * r * r, r / 3.0)
    };
    let shift = 2.0 * PI * centroid;
    area * (perimeter() + if inside { -shift } else { shift })
}

/// Rundet und prüft Gültigkeit, Flächenzahl, Volumen gegen Fusion und (falls bekannt) die Formel.
fn check(
    what: &str,
    s: &Solid,
    e: &[Id<Edge>],
    kind: BlendKind,
    (fusion, faces): (f64, usize),
    exact: Option<f64>,
) {
    let b = blend(s, e, kind).unwrap_or_else(|e| panic!("{what}: {e}"));
    validate(&b.solid).unwrap();
    let v = volume(&b.solid);
    eprintln!("{what}: {v:.4}, Fusion {fusion}");
    assert!((v - fusion).abs() < FUSION, "{what}: {v} statt {fusion}");
    if let Some(change) = exact {
        let want = volume(s) + change;
        assert!((v - want).abs() < EXACT, "{what}: {v} statt {want}");
    }
    assert_eq!(b.solid.faces.len(), faces, "{what}");
    assert!(
        planora_mesh::blend_volume_probe(s, &b, 0.01).unwrap(),
        "{what}"
    );
}

#[test]
fn an_oval_cylinder() {
    for seam in SEAMS {
        let s = oval_cylinder(0.0, 30.0, seam);
        assert!((volume(&s) - 15079.645).abs() < 1e-3);
        let top = rim(&s, 30.0);
        let both: Vec<_> = top.iter().copied().chain(rim(&s, 0.0)).collect();
        let cut = |r, fillet| -wedge(r, fillet, true);
        let name = |what: &str| format!("{what}, Naht {seam}");
        check(
            &name("Rundung 2"),
            &s,
            &top,
            round(2.0),
            (15011.0, 4),
            Some(cut(2.0, true)),
        );
        check(
            &name("Fase 2"),
            &s,
            &top,
            bevel(2.0),
            (14922.477, 4),
            Some(cut(2.0, false)),
        );
        let two = Some(2.0 * cut(2.0, true));
        check(
            &name("beidseits"),
            &s,
            &both,
            round(2.0),
            (14942.357, 5),
            two,
        );
        check(
            &name("Rundung 6"),
            &s,
            &top,
            round(6.0),
            (14505.229, 4),
            Some(cut(6.0, true)),
        );
    }
}

#[test]
fn an_oval_hole_and_an_oval_boss() {
    for seam in SEAMS {
        let hole = oval_cylinder(-5.0, 20.0, seam);
        let s = k().boolean(&plate(), &hole, BoolOp::Difference).unwrap();
        let e = rim(&s, 10.0);
        let name = |what: &str| format!("{what}, Naht {seam}");
        let cut = |fillet| Some(-wedge(2.0, fillet, false));
        check(
            &name("Loch rund"),
            &s,
            &e,
            round(2.0),
            (30899.991, 8),
            cut(true),
        );
        check(
            &name("Loch schräg"),
            &s,
            &e,
            bevel(2.0),
            (30799.529, 8),
            cut(false),
        );
        let boss = oval_cylinder(10.0, 20.0, seam);
        let s = k().boolean(&plate(), &boss, BoolOp::Union).unwrap();
        let add = Some(wedge(2.0, true, false));
        check(
            &name("Zapfen"),
            &s,
            &rim(&s, 10.0),
            round(2.0),
            (46126.560, 9),
            add,
        );
    }
}

/// Kegelstumpf r 10 → 5, 30 hoch, ebenso gestreckt. Oben ist die engste Krümmung 5²/8 = 3,125;
/// Rundung 6 scheitert dort auch in Fusion.
#[test]
fn an_oval_cone() {
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::new(0.0, 0.0),
        segments: vec![line(10.0, 0.0), line(5.0, 30.0), line(0.0, 30.0)],
    };
    let cone = revolve(&chain, &Frame::WORLD, &TOL).unwrap();
    for seam in SEAMS {
        let s = oval(&cone, seam);
        let top = rim(&s, 30.0);
        let both: Vec<_> = top.iter().copied().chain(rim(&s, 0.0)).collect();
        let name = |what: &str| format!("Kegel {what}, Naht {seam}");
        check(
            &name("Rundung 2"),
            &s,
            &top,
            round(2.0),
            (8775.328, 4),
            None,
        );
        check(&name("Fase 2"), &s, &top, bevel(2.0), (8721.777, 4), None);
        check(
            &name("beidseits"),
            &s,
            &both,
            round(2.0),
            (8669.439, 5),
            None,
        );
        assert!(blend(&s, &top, round(6.0)).is_err());
    }
}

/// Über dem kleinsten Krümmungsradius (10²/16 = 6,25) liegt die Kugel nicht mehr in der Spitze.
/// Fusion baut dort noch eine Fläche aus mehreren Stücken (14309,721 bei r 7); hier kommt eine
/// Meldung mit dem größten Radius.
#[test]
fn a_radius_above_the_tightest_curve_names_the_limit() {
    let s = oval_cylinder(0.0, 30.0, 37.0);
    let e = rim(&s, 30.0);
    for r in [6.3, 7.0, 12.0] {
        let err = blend(&s, &e, round(r)).map(|_| ()).unwrap_err();
        assert!(err.to_string().contains("6.25"), "{r}: {err}");
    }
    assert!(blend(&s, &e, round(6.2)).is_ok());
    // Außen herum (Loch in der Platte) gibt es diese Grenze nicht.
    let hole = oval_cylinder(-5.0, 20.0, 37.0);
    let s = k().boolean(&plate(), &hole, BoolOp::Difference).unwrap();
    let b = blend(&s, &rim(&s, 10.0), round(8.0)).unwrap();
    validate(&b.solid).unwrap();
    let want = volume(&s) - wedge(8.0, true, false);
    assert!((volume(&b.solid) - want).abs() < 2.0 * EXACT);
}

/// Halbes Oval: Die Rundung endet an der Schnittebene, und die geraden Kanten zwischen Ebene und
/// ovaler Wand lassen sich auch runden.
#[test]
fn half_an_oval() {
    let half = k().make_box(DVec3::new(40.0, 20.0, 40.0)).unwrap();
    let half = put(&half, DMat4::from_translation(DVec3::new(-20.0, 0.0, -5.0)));
    let whole = oval_cylinder(0.0, 30.0, 37.0);
    let s = k().boolean(&whole, &half, BoolOp::Intersection).unwrap();
    for (what, kind, fillet) in [("rund", round(2.0), true), ("schräg", bevel(2.0), false)] {
        let top = rim(&s, 30.0);
        let e = &[top[0]];
        let b = k()
            .blend(
                &s,
                &BlendRequest {
                    edges: e
                        .iter()
                        .map(|&edge| BlendEdge {
                            edge,
                            first_face: None,
                        })
                        .collect(),
                    kind,
                    tangent_chain: false,
                },
            )
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        validate(&b.solid).unwrap();
        let want = volume(&s) - 0.5 * wedge(2.0, fillet, true);
        let v = volume(&b.solid);
        assert!((v - want).abs() < EXACT, "{what}: {v} statt {want}");
    }
    let upright: Vec<_> = s
        .edges
        .iter()
        .filter(|(_, e)| {
            let (p, q) = (e.curve.point(e.t0), e.curve.point(e.t1));
            (p.z - q.z).abs() > 29.0 && p.x > 15.0 && p.y.abs() < 1e-9
        })
        .map(|(id, _)| id)
        .collect();
    assert_eq!(upright.len(), 1);
    for kind in [round(1.0), bevel(1.0)] {
        let b = blend(&s, &upright, kind).unwrap();
        validate(&b.solid).unwrap();
        assert!(b.volume_change < 0.0);
        assert!(planora_mesh::blend_volume_probe(&s, &b, 0.01).unwrap());
    }
}
