//! Rundung und Fase, die an einer Ecke mit mehr als drei Flächen enden (Restpunkte vor dev.10,
//! Aufgabe 4.4, Ursache U3): ein Zapfen, der über die Plattenkante ragt (M-E1), und eine Kante,
//! an deren Ende zwei Flächen zusammenstoßen.
//!
//! Fusion ist nur für den Zapfen genau auf der Kante gemessen (Q2 der Messung zu TP 12). Die
//! übrigen Sollwerte sind unabhängig vom Kernel gerechnet: Integral über den Querschnitt
//! (Zwickel oder Dreieck) mal Bogenlänge bis zur Fläche am Ende.

use planora_kernel::blend::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn put(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn line(x: f64, y: f64) -> Segment {
    Segment::Line {
        to: DVec2::new(x, y),
    }
}

/// Platte bis x = `c` (an der Oberseite z 0; die Seite ist um `lean` je mm Höhe geneigt), 40 breit
/// um y 0, 10 dick, mit einem Zapfen r 4, 5 hoch, um die z-Achse.
fn overhang(c: f64, lean: f64, seam: f64) -> Solid {
    let outer = ProfileLoop {
        start: DVec2::new(-40.0, -10.0),
        segments: vec![
            line(c - 10.0 * lean, -10.0),
            line(c, 0.0),
            line(-40.0, 0.0),
            line(-40.0, -10.0),
        ],
    };
    let xz = Frame {
        origin: DVec3::new(0.0, 20.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
        z: -DVec3::Y,
    };
    let p = Profile {
        outer,
        holes: Vec::new(),
    };
    let plate = k().extrude(&p, &xz, 40.0).unwrap();
    let boss = put(
        &k().make_cylinder(4.0, 5.0).unwrap(),
        DMat4::from_rotation_z(seam.to_radians()),
    );
    k().boolean(&plate, &boss, BoolOp::Union).unwrap()
}

/// Kanten am Fuß des Zapfens über der Platte.
fn foot_edges(s: &Solid, c: f64) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .filter(|(_, e)| {
            [0.25, 0.5, 0.75].iter().all(|f| {
                let p = e.curve.point(e.t0 + f * (e.t1 - e.t0));
                p.z.abs() < 1e-9 && (p.x.hypot(p.y) - 4.0).abs() < 1e-9 && p.x < c
            })
        })
        .map(|(id, _)| id)
        .collect()
}

fn blend(s: &Solid, e: &[Id<Edge>], kind: BlendKind) -> Result<Blended, BlendError> {
    assert!(!e.is_empty(), "keine Kante gefunden");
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
            tangent_chain: false,
        },
    )
}

/// Integral über den Querschnitt der neuen Fläche: `u` von der Wand, `h` über dem Boden, bis zur
/// Rundung (`round`) bzw. Fase vom Maß `r`. Gauß mit 5 Punkten auf 40 × 40 Feldern; `u` läuft in
/// der Wurzel, damit die senkrechte Tangente der Rundung nicht stört.
fn over_section(r: f64, round: bool, f: impl Fn(f64, f64) -> f64) -> f64 {
    let g = [
        (0.0, 128.0 / 225.0),
        (0.538_469_310_105_683, 0.478_628_670_499_366),
        (-0.538_469_310_105_683, 0.478_628_670_499_366),
        (0.906_179_845_938_664, 0.236_926_885_056_189),
        (-0.906_179_845_938_664, 0.236_926_885_056_189),
    ];
    let gauss = |a: f64, b: f64, f: &dyn Fn(f64) -> f64| -> f64 {
        let n = 40;
        let w = (b - a) / n as f64;
        (0..n)
            .flat_map(|i| g.map(|(x, wx)| wx * f(a + w * (i as f64 + 0.5 + 0.5 * x)) * w / 2.0))
            .sum()
    };
    gauss(0.0, r.sqrt(), &|q| {
        let u = q * q;
        let top = if round {
            r - (r * r - (r - u) * (r - u)).max(0.0).sqrt()
        } else {
            r - u
        };
        2.0 * q * gauss(0.0, top, &|h| f(u, h))
    })
}

fn check(what: &str, s: &Solid, e: &[Id<Edge>], kind: BlendKind, add: f64) -> Solid {
    let b = blend(s, e, kind).unwrap_or_else(|e| panic!("{what}: {e}"));
    validate(&b.solid).unwrap();
    let got = volume(&b.solid) - volume(s);
    assert!((got - add).abs() < 1e-5, "{what}: {got} statt {add}");
    assert_eq!(b.solid.faces.len(), s.faces.len() + 1, "{what}");
    assert!(
        planora_mesh::blend_volume_probe(s, &b, 0.01).unwrap(),
        "{what}"
    );
    b.solid
}

/// Zuwachs am Fuß: Die Rundung läuft um den Zapfen, soweit sie unter `x = c + lean · z` liegt.
fn foot(c: f64, lean: f64, r: f64, round: bool) -> f64 {
    over_section(r, round, |u, h| {
        let rho = 4.0 + u;
        let x = ((c + lean * h) / rho).clamp(-1.0, 1.0);
        rho * (2.0 * PI - 2.0 * x.acos())
    })
}

/// M-E1 (Q2): Zapfen genau halb über der Kante. In Fusion bringt die ganze Fußrundung 5,695 mm³
/// und die halbe die Hälfte (40511,20 für den ganzen Körper).
#[test]
fn a_boss_half_over_the_edge() {
    let half = foot(0.0, 0.0, 1.0, true);
    assert!((40502.654 + 5.695 + half - 40511.20).abs() < 0.01, "{half}");
    // Naht frei, im Boden, unter dem Überhang und genau in der Ecke.
    for seam in [0.0, 37.0, 90.0, 143.0, 180.0, 270.0] {
        let s = overhang(0.0, 0.0, seam);
        let e = foot_edges(&s, 0.0);
        let round = BlendKind::Fillet { radius: 1.0 };
        check(&format!("Rundung, Naht {seam}"), &s, &e, round, half);
        let bevel = BlendKind::ChamferEqual { distance: 1.0 };
        let add = foot(0.0, 0.0, 1.0, false);
        check(&format!("Fase, Naht {seam}"), &s, &e, bevel, add);
    }
}

/// Zapfen mehr oder weniger als halb über der Kante: Die Seite schneidet die Rundung neben ihrer
/// Achse.
#[test]
fn a_boss_partly_over_the_edge() {
    for c in [-1.5, 1.5, 2.5] {
        let s = overhang(c, 0.0, 37.0);
        let e = foot_edges(&s, c);
        let round = BlendKind::Fillet { radius: 1.0 };
        check(
            &format!("Rundung, Kante {c}"),
            &s,
            &e,
            round,
            foot(c, 0.0, 1.0, true),
        );
        let bevel = BlendKind::ChamferEqual { distance: 1.0 };
        check(
            &format!("Fase, Kante {c}"),
            &s,
            &e,
            bevel,
            foot(c, 0.0, 1.0, false),
        );
    }
}

/// Schräge Plattenseite: Die Rundung endet an ihrer Verlängerung nach oben.
#[test]
fn a_boss_over_a_leaning_side() {
    for lean in [-0.4, 0.3] {
        for c in [0.0, 1.0] {
            let s = overhang(c, lean, 37.0);
            let e = foot_edges(&s, c);
            let label = format!("Neigung {lean}, Kante {c}");
            let round = BlendKind::Fillet { radius: 1.0 };
            check(
                &format!("Rundung, {label}"),
                &s,
                &e,
                round,
                foot(c, lean, 1.0, true),
            );
            let bevel = BlendKind::ChamferEqual { distance: 1.0 };
            check(
                &format!("Fase, {label}"),
                &s,
                &e,
                bevel,
                foot(c, lean, 1.0, false),
            );
        }
    }
}

/// Zapfen auf der Plattenecke: Beide Enden liegen an verschiedenen Seiten, es bleibt ein Viertel.
#[test]
fn a_boss_over_the_corner() {
    let plate = put(
        &k().make_box(DVec3::new(40.0, 40.0, 10.0)).unwrap(),
        at(-40.0, -40.0, -10.0),
    );
    let boss = put(
        &k().make_cylinder(4.0, 5.0).unwrap(),
        DMat4::from_rotation_z(0.5),
    );
    let s = k().boolean(&plate, &boss, BoolOp::Union).unwrap();
    let e: Vec<_> = foot_edges(&s, 0.0)
        .into_iter()
        .filter(|&e| {
            let e = &s.edges[e];
            e.curve.point(0.5 * (e.t0 + e.t1)).y < 0.0
        })
        .collect();
    let quarter = 0.5 * foot(0.0, 0.0, 1.0, true);
    check("Ecke", &s, &e, BlendKind::Fillet { radius: 1.0 }, quarter);
}

/// Konvexe Kante, an deren Ende zwei Flächen einen Grat bilden: Der Abschluss läuft über beide.
#[test]
fn a_convex_edge_ending_at_a_ridge() {
    // Oben z 0, vorn y 0; das Ende x = 20 wird durch zwei Schnitte zu x ≤ 20 + 0,5 y und
    // x ≤ 20 + 0,8 z.
    let block = put(
        &k().make_box(DVec3::new(40.0, 20.0, 10.0)).unwrap(),
        at(-20.0, -20.0, -10.0),
    );
    let half_space = |n: DVec3| {
        let b = k().make_box(DVec3::new(100.0, 200.0, 200.0)).unwrap();
        let b = put(&b, at(0.0, -100.0, -100.0));
        let q = planora_math::DQuat::from_rotation_arc(DVec3::X, n.normalize());
        put(&b, at(20.0, 0.0, 0.0) * DMat4::from_quat(q))
    };
    let mut s = block;
    for n in [DVec3::new(1.0, -0.5, 0.0), DVec3::new(1.0, 0.0, -0.8)] {
        s = k().boolean(&s, &half_space(n), BoolOp::Difference).unwrap();
    }
    let e: Vec<_> = s
        .edges
        .iter()
        .filter(|(_, e)| {
            [0.2, 0.8].iter().all(|f| {
                let p = e.curve.point(e.t0 + f * (e.t1 - e.t0));
                p.y.abs() < 1e-9 && p.z.abs() < 1e-9
            })
        })
        .map(|(id, _)| id)
        .collect();
    let long = |u: f64, h: f64| 40.0 - f64::max(0.5 * u, 0.8 * h);
    for r in [1.0, 2.5] {
        let add = -over_section(r, true, long);
        let got = blend(&s, &e, BlendKind::Fillet { radius: r }).unwrap();
        validate(&got.solid).unwrap();
        let v = volume(&got.solid) - volume(&s);
        // Das Integral hat am Grat einen Knick und ist dort nur auf etwa 1e-3 genau.
        assert!((v - add).abs() < 2e-3, "Rundung {r}: {v} statt {add}");
        assert_eq!(got.solid.faces.len(), s.faces.len() + 1);
        let add = -over_section(r, false, long);
        let got = blend(&s, &e, BlendKind::ChamferEqual { distance: r }).unwrap();
        validate(&got.solid).unwrap();
        let v = volume(&got.solid) - volume(&s);
        assert!((v - add).abs() < 2e-3, "Fase {r}: {v} statt {add}");
    }
}
