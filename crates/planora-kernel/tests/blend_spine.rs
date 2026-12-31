//! Rundungen auf der Bahn der Kugelmitte (Restpunkte vor dev.10, Aufgabe 4.6): zwei Kanten, die
//! sich an einer Kegelspitze mit Knick treffen (O-A2 Fall 13, gegen Fusion), und krumme Kanten,
//! die schräg an einer Ebene enden (gegen die Rundung am ungeteilten Körper).

use planora_kernel::blend::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
/// Abstand zu Fusion (mm³), wie in `blend_seams`.
const FUSION: f64 = 0.02;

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

fn edges(s: &Solid, pick: impl Fn(&Edge) -> bool) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .filter(|(_, e)| pick(e))
        .map(|(id, _)| id)
        .collect()
}

fn blend(s: &Solid, e: &[Id<Edge>], kind: BlendKind) -> Result<Blended, BlendError> {
    // Das erste Maß gilt an der Ebene (falls die Kante eine hat).
    let plane = |edge: Id<Edge>| {
        let on = |f: &Face| {
            matches!(f.surface, Surface::Plane { .. })
                && f.outer.half_edges.iter().any(|h| h.edge == edge)
        };
        s.faces.iter().find(|(_, f)| on(f)).map(|(id, _)| id)
    };
    let edges = e
        .iter()
        .map(|&edge| BlendEdge {
            edge,
            first_face: plane(edge),
        })
        .collect();
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind,
            tangent_chain: false,
        },
    )
}

fn round(radius: f64) -> BlendKind {
    BlendKind::Fillet { radius }
}

/// Welle r 10, z −20…20, minus Kegel mit der Spitze (10, 0, −10) auf dem Mantel, Grundkreis r 8
/// bei z 10; beide Nähte gedreht.
fn apex_notch(shaft: f64, tool: f64) -> Solid {
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::new(0.0, 0.0),
        segments: vec![line(8.0, 20.0), line(0.0, 20.0)],
    };
    let cone = revolve(&chain, &Frame::WORLD, &TOL).unwrap();
    let cone = put(
        &cone,
        DMat4::from_translation(DVec3::new(10.0, 0.0, -10.0))
            * DMat4::from_rotation_z(tool.to_radians()),
    );
    let shaft = put(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0))
            * DMat4::from_rotation_z(shaft.to_radians()),
    );
    k().boolean(&shaft, &cone, BoolOp::Difference).unwrap()
}

/// Schnittkanten von Kegel und Welle.
fn notch_edges(s: &Solid) -> Vec<Id<Edge>> {
    let on = |p: DVec3| {
        let cone = (p.x - 10.0).hypot(p.y) - 0.4 * (p.z + 10.0);
        cone.abs() < 1e-3 && (p.x.hypot(p.y) - 10.0).abs() < 1e-3
    };
    edges(s, |e| {
        [0.0, 0.3, 0.7, 1.0]
            .iter()
            .all(|f| on(e.curve.point(e.t0 + f * (e.t1 - e.t0))))
    })
}

#[test]
fn a_cone_apex_on_the_shaft() {
    for (shaft, tool) in [
        (0.0, 0.0),
        (0.0, 90.0),
        (0.0, 180.0),
        (90.0, 37.0),
        (180.0, 180.0),
        (-31.0, 90.0),
    ] {
        let s = apex_notch(shaft, tool);
        let e = notch_edges(&s);
        for (r, fusion) in [(1.0, 11970.952), (0.5, 11979.337)] {
            // Nachgerechnet (Strahlen vom Kugelmittelpunkt bis Welle, Kegel und Decke, je Punkt
            // der Bahn): 11970,9530 und 11979,3174. Fusion weicht bei r 0,5 um 0,020 ab.
            let exact = if r == 1.0 { 11970.9530 } else { 11979.3174 };
            let what = format!("Welle {shaft}, Kegel {tool}, r {r}");
            let b = blend(&s, &e, round(r)).unwrap_or_else(|e| panic!("{what}: {e}"));
            validate(&b.solid).unwrap();
            let v = volume(&b.solid);
            eprintln!("{what}: {v:.4} gerechnet, Fusion {fusion}");
            assert!((v - fusion).abs() < FUSION, "{what}: {v} statt {fusion}");
            assert!((v - exact).abs() < 1e-3, "{what}: {v} statt {exact}");
            assert_eq!(b.solid.faces.len(), 6, "{what}");
            assert!(
                planora_mesh::blend_volume_probe(&s, &b, 0.01).unwrap(),
                "{what}"
            );
        }
        // Fasen am Knick und eine Kante allein sind in Fusion nicht gemessen: weiter Meldungen.
        assert!(blend(&s, &e, BlendKind::ChamferEqual { distance: 0.5 }).is_err());
        assert!(blend(&s, &e[..1], round(1.0)).is_err());
    }
}

/// Quader 80 mit der Ecke `at`.
fn big(at: DVec3) -> Solid {
    put(
        &k().make_box(DVec3::splat(80.0)).unwrap(),
        DMat4::from_translation(at),
    )
}

/// Rundet die Kanten auf `rim` am ganzen Körper und an seinen beiden Hälften zu jeder Seite der
/// Ebene durch den Ursprung mit der Normale `cut · Y`: Beide Hälften zusammen ergeben den ganzen
/// Körper.
fn halves_add_up(
    whole: &Solid,
    rim: impl Fn(DVec3) -> bool,
    cuts: &[DMat4],
    kinds: &[BlendKind],
    per_half: usize,
) {
    let picked = |s: &Solid| {
        edges(s, |e| {
            [0.0, 0.3, 0.7]
                .iter()
                .all(|f| rim(e.curve.point(e.t0 + f * (e.t1 - e.t0))))
        })
    };
    for kind in kinds {
        let all = blend(whole, &picked(whole), kind.clone()).unwrap();
        let want = volume(&all.solid);
        for (i, cut) in cuts.iter().enumerate() {
            let mut sum = 0.0;
            for half in [0.0, 180.0] {
                let turn = *cut * DMat4::from_rotation_z(f64::to_radians(half));
                let tool = put(&big(DVec3::new(-40.0, 0.0, -40.0)), turn);
                let s = k().boolean(whole, &tool, BoolOp::Intersection).unwrap();
                let what = format!("{kind:?}, Schnitt {i}, {half}°");
                let b =
                    blend(&s, &picked(&s), kind.clone()).unwrap_or_else(|e| panic!("{what}: {e}"));
                validate(&b.solid).unwrap();
                assert_eq!(b.solid.faces.len(), s.faces.len() + per_half, "{what}");
                assert!(
                    planora_mesh::blend_volume_probe(&s, &b, 0.01).unwrap(),
                    "{what}"
                );
                sum += volume(&b.solid);
            }
            eprintln!("{kind:?}, Schnitt {i}: {sum:.5} gerechnet {want:.5}");
            assert!((sum - want).abs() < 1e-3, "{i}: {sum} statt {want}");
        }
    }
}

fn turns(degrees: &[f64]) -> Vec<DMat4> {
    degrees
        .iter()
        .map(|d| DMat4::from_rotation_z(d.to_radians()))
        .collect()
}

/// Zylinder r 10 mit schrägem Deckel (20°) und derselbe Zylinder als Zapfen auf schrägem Boden,
/// längs durch die Achse geteilt.
#[test]
fn half_an_oblique_rim() {
    let tilt = DMat4::from_translation(DVec3::new(0.0, 0.0, 10.0))
        * DMat4::from_rotation_y(20f64.to_radians());
    let post = put(
        &k().make_cylinder(10.0, 50.0).unwrap(),
        DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    );
    let above = put(&big(DVec3::new(-40.0, -40.0, 0.0)), tilt);
    let below = put(
        &k().make_box(DVec3::new(50.0, 50.0, 10.0)).unwrap(),
        tilt * DMat4::from_translation(DVec3::new(-25.0, -25.0, -10.0)),
    );
    let on = |p: DVec3| {
        let q = tilt.inverse().transform_point3(p);
        q.z.abs() < 1e-6 && (p.truncate().length() - 10.0).abs() < 1e-6
    };
    let unlike = BlendKind::ChamferTwo {
        distance1: 1.0,
        distance2: 2.0,
    };
    let bevel = BlendKind::ChamferEqual { distance: 1.0 };
    let cut = k().boolean(&post, &above, BoolOp::Difference).unwrap();
    halves_add_up(
        &cut,
        on,
        &turns(&[30.0, 130.0]),
        &[round(1.0), round(2.5), bevel.clone(), unlike],
        1,
    );
    let foot = k().boolean(&post, &below, BoolOp::Union).unwrap();
    halves_add_up(&foot, on, &turns(&[55.0]), &[round(1.5), bevel], 1);
}

/// Welle r 10 mit Querloch r 4 längs X; die Schnittebene durch die Lochachse ist geneigt.
#[test]
fn half_a_cross_hole() {
    let shaft = put(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    );
    let hole = put(
        &k().make_cylinder(4.0, 40.0).unwrap(),
        DMat4::from_rotation_y(90f64.to_radians())
            * DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    );
    let s = k().boolean(&shaft, &hole, BoolOp::Difference).unwrap();
    let on = |p: DVec3| {
        (p.truncate().length() - 10.0).abs() < 1e-3 && (p.y.hypot(p.z) - 4.0).abs() < 1e-3
    };
    let cuts = [25.0, -50.0].map(|d| DMat4::from_rotation_x(f64::to_radians(d)));
    let kinds = [round(1.0), BlendKind::ChamferEqual { distance: 0.5 }];
    halves_add_up(&s, on, &cuts, &kinds, 2);
}
