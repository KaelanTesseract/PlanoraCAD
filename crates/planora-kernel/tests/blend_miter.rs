//! Zwei Rundungen oder Fasen an einer Ecke, die sich nicht auf der winkelhalbierenden Ebene
//! treffen, und einspringende Ecken (Restpunkte vor dev.10, Aufgabe 4.5, M-F1). Sollwerte sind
//! Integrale über die abgetragene Höhe, unabhängig vom Kernel gerechnet.

use planora_kernel::blend::topo::face_name;
use planora_kernel::blend::{BlendEdge, BlendKind, BlendRequest, Blended};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn put(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

fn cuboid(at: DVec3, size: DVec3) -> Solid {
    put(&k().make_box(size).unwrap(), DMat4::from_translation(at))
}

fn prism(points: &[DVec2], h: f64) -> Solid {
    let profile = Profile {
        outer: ProfileLoop::polygon(points).unwrap(),
        holes: vec![],
    };
    k().extrude(&profile, &Frame::WORLD, h).unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Integral über [a, b] nach Gauß-Legendre (5 Punkte je Abschnitt).
fn integral(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    const X: [f64; 3] = [0.0, 0.538_469_310_105_683_1, 0.906_179_845_938_664];
    const W: [f64; 3] = [
        0.568_888_888_888_888_9,
        0.478_628_670_499_366_47,
        0.236_926_885_056_189_08,
    ];
    let n = 4000;
    // Quadratisch verdichtet zu beiden Enden: Dort stehen Wurzeln.
    let g = |t: f64| t * t * (3.0 - 2.0 * t);
    let dg = |t: f64| 6.0 * t * (1.0 - t);
    let h = 1.0 / n as f64;
    let at = |t: f64| f(a + (b - a) * g(t)) * dg(t) * (b - a);
    (0..n)
        .map(|i| {
            let m = (i as f64 + 0.5) * h;
            let d = 0.5 * h;
            let side: f64 = (1..3)
                .map(|j| W[j] * (at(m - d * X[j]) + at(m + d * X[j])))
                .sum();
            d * (W[0] * at(m) + side)
        })
        .sum()
}

fn edges(s: &Solid, pick: impl Fn(DVec3, DVec3, DVec3) -> bool) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .filter(|(_, e)| {
            let p = |t| e.curve.point(t);
            pick(p(e.t0), p(0.5 * (e.t0 + e.t1)), p(e.t1))
        })
        .map(|(id, _)| id)
        .collect()
}

fn blend(s: &Solid, e: &[(Id<Edge>, Option<Id<Face>>)], kind: BlendKind) -> Blended {
    let edges = e
        .iter()
        .map(|&(edge, first_face)| BlendEdge { edge, first_face })
        .collect();
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind,
            tangent_chain: false,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[track_caller]
fn check(what: &str, s: &Solid, b: &Blended, change: f64, faces: usize) {
    validate(&b.solid).unwrap();
    let got = volume(&b.solid) - volume(s);
    eprintln!("{what}: {got:.6}, gerechnet {change:.6}");
    assert!((got - change).abs() < 2e-5, "{what}: {got} statt {change}");
    assert_eq!(b.solid.faces.len(), faces, "{what}");
    assert!(
        planora_mesh::blend_volume_probe(s, b, 0.01).unwrap(),
        "{what}"
    );
}

fn plain(e: Vec<Id<Edge>>) -> Vec<(Id<Edge>, Option<Id<Face>>)> {
    e.into_iter().map(|e| (e, None)).collect()
}

/// Höhe, die eine Rundung r an einer rechtwinkligen Kante im Abstand `s` von der Wand abträgt.
fn arch(r: f64, s: f64) -> f64 {
    r - (r * r - (r - s) * (r - s)).max(0.0).sqrt()
}

/// Halbes Loch r 4 an der Plattenseite: halber Rand und beide senkrechten Kanten.
#[test]
fn half_a_hole_with_its_upright_edges() {
    let plate = cuboid(DVec3::new(-50.0, -20.0, 0.0), DVec3::new(50.0, 40.0, 10.0));
    for (seam, r) in [
        (0.0, 1.0),
        (90.0, 1.0),
        (180.0, 1.0),
        (217.0, 1.0),
        (30.0, 2.5),
    ] {
        let tool = put(
            &k().make_cylinder(4.0, 20.0).unwrap(),
            DMat4::from_translation(DVec3::new(0.0, 0.0, -5.0))
                * DMat4::from_rotation_z(f64::to_radians(seam)),
        );
        let s = k().boolean(&plate, &tool, BoolOp::Difference).unwrap();
        let e = edges(&s, |a, m, b| {
            let rim = |p: DVec3| (p.truncate().length() - 4.0).abs() < 1e-9;
            let top = |p: DVec3| (p.z - 10.0).abs() < 1e-9;
            rim(a) && rim(b) && rim(m) && (top(a) && top(b) || m.x.abs() < 1e-9 && m.z < 9.0)
        });
        // Loch um den Ursprung, Rundung der senkrechten Kante um C mit |C| = 4 + r, r vor der
        // Seite. Auf dem Kreis ρ trägt sie den Winkel `width` ab.
        let c = 4.0 + r;
        let width = |rho: f64| {
            let cos = (rho * rho + c * c - r * r) / (2.0 * rho * c);
            ((r / c).asin() - cos.clamp(-1.0, 1.0).acos()).max(0.0)
        };
        let far = (c * c - r * r).sqrt();
        let upright = integral(4.0, far, |x| width(x) * x) * 10.0;
        let rim = integral(4.0, c, |x| PI * x * arch(r, x - 4.0));
        let both = integral(4.0, far, |x| width(x) * x * arch(r, x - 4.0));
        let want = -(rim + 2.0 * upright - 2.0 * both);
        // Liegt die Naht im Loch, zerfällt die Wand nicht: Die Rundungen laufen darüber hinweg.
        let b = blend(&s, &plain(e), BlendKind::Fillet { radius: r });
        check(
            &format!("Naht {seam}, r {r}"),
            &s,
            &b,
            want,
            s.faces.len() + 3,
        );
    }
}

/// Dreiecksprisma: Deckelkante (90°) und senkrechte Kante (58°).
#[test]
fn a_top_edge_and_an_oblique_upright_edge() {
    let s = prism(
        &[DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(5.0, 8.0)],
        5.0,
    );
    // Dasselbe als Tasche: Der Boden (z 5) ist der Deckel des Prismas, alle Kanten sind konkav.
    let block = cuboid(DVec3::new(-5.0, -5.0, 0.0), DVec3::new(20.0, 20.0, 8.0));
    let pocket = k().boolean(&block, &s, BoolOp::Difference).unwrap();
    let e = |s: &Solid| {
        plain(edges(s, |a, m, b| {
            let top = (m.z - 5.0).abs() < 1e-9 && a.y.abs() + b.y.abs() < 1e-9;
            top || m.z < 4.9 && m.distance(DVec3::new(10.0, 0.0, 2.5)) < 1e-9
        }))
    };
    let alpha = (8.0f64).atan2(5.0);
    let slope = 1.0 / alpha.tan();
    // Abgetragen an der senkrechten Kante: Fläche im Grundriss und ihre Breite im Abstand y.
    let t = 1.0 / (0.5 * alpha).tan();
    let area = t - 0.5 * (PI - alpha);
    let width = |y: f64| t - y * slope - (1.0 - (1.0 - y) * (1.0 - y)).sqrt();
    let top = 10.0 * (1.0 - PI / 4.0);
    // Die Deckelkante endet an beiden Wänden schräg: Länge 10 − y·(cot α + cot α').
    let ends = |h: &dyn Fn(f64) -> f64| integral(0.0, 1.0, |y| h(y) * 2.0 * y * slope);
    let round = |y: f64| arch(1.0, y);
    let both = integral(0.0, 1.0, |y| round(y) * width(y));
    let want = -(top - ends(&round) + 5.0 * area - both);
    let kind = BlendKind::Fillet { radius: 1.0 };
    check("Prisma rund", &s, &blend(&s, &e(&s), kind.clone()), want, 7);
    let b = blend(&pocket, &e(&pocket), kind);
    check("Tasche rund", &pocket, &b, -want, 12);
    let flat = |y: f64| 1.0 - y;
    let (sin, cos) = alpha.sin_cos();
    let width = |y: f64| (1.0 - y * slope) - y * (1.0 - cos) / sin;
    let both = integral(0.0, sin, |y| flat(y) * width(y));
    let want = -(5.0 - ends(&flat) + 5.0 * 0.5 * sin - both);
    let kind = BlendKind::ChamferEqual { distance: 1.0 };
    check(
        "Prisma schräg",
        &s,
        &blend(&s, &e(&s), kind.clone()),
        want,
        7,
    );
    let b = blend(&pocket, &e(&pocket), kind);
    check("Tasche schräg", &pocket, &b, -want, 12);
}

fn face(s: &Solid, name: &str) -> Id<Face> {
    s.faces
        .iter()
        .map(|(id, _)| id)
        .find(|&f| face_name(s, f) == name)
        .unwrap()
}

/// Fase 1 × 2 verschieden herum: am Würfel (konvexe dritte Kante) und am L (konkave).
#[test]
fn chamfers_of_unlike_sizes() {
    let kind = BlendKind::ChamferTwo {
        distance1: 1.0,
        distance2: 2.0,
    };
    let cube = cuboid(DVec3::ZERO, DVec3::splat(10.0));
    let at = |s: &Solid, z: f64, y: f64, x: f64| {
        let e1 = edges(s, |a, m, b| {
            m.z > z - 1e-9 && (a.y - y).abs() + (b.y - y).abs() < 1e-9
        });
        let e2 = edges(s, |a, m, b| {
            m.z > z - 1e-9 && (a.x - x).abs() + (b.x - x).abs() < 1e-9
        });
        assert_eq!((e1.len(), e2.len()), (1, 1));
        (e1[0], e2[0])
    };
    let (e1, e2) = at(&cube, 10.0, 0.0, 10.0);
    let wall = |s: &Solid, e: Id<Edge>, top: Id<Face>| {
        let (a, b) = s
            .faces
            .iter()
            .filter(|(_, f)| f.outer.half_edges.iter().any(|h| h.edge == e))
            .map(|(id, _)| id)
            .fold((None, None), |(a, _), f| (a.or(Some(f)), Some(f)));
        if a == Some(top) { b } else { a }
    };
    let top = face(&cube, "Deckel");
    let pick = [(e1, Some(top)), (e2, wall(&cube, e2, top))];
    // Gemeinsam abgetragen: ∬ min(2(1 − s), 1 − t/2) = 5/6.
    let b = blend(&cube, &pick, kind.clone());
    check("Würfel 1 × 2", &cube, &b, -(20.0 - 5.0 / 6.0), 8);
    let l = ell();
    let (e1, e2) = at(&l, 5.0, 4.0, 4.0);
    let top = face(&l, "Deckel");
    let pick = [(e1, Some(top)), (e2, wall(&l, e2, top))];
    let b = blend(&l, &pick, kind);
    check("L 1 × 2", &l, &b, -(12.0 + 5.0 / 6.0), 10);
}

/// L-Profil, Schenkel 4 mm, 5 hoch; einspringende Ecke bei (4, 4).
fn ell() -> Solid {
    let p = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ];
    prism(&p.map(|(x, y)| DVec2::new(x, y)), 5.0)
}

/// Zwickelfläche und Schwerpunktabstand von der Wand, Maß 1.
fn wedge(fillet: bool) -> (f64, f64) {
    if fillet {
        (1.0 - PI / 4.0, (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI)))
    } else {
        (0.5, 1.0 / 3.0)
    }
}

/// Einspringende Ecke: zwei konvexe Kanten mit konkaver dritter (L) und zwei konkave mit konvexer
/// dritter (Fuß eines Quaders). Beide Bahnen reichen über die Ecke hinaus bis zur Gehrung.
#[test]
fn reentrant_corners() {
    let l = ell();
    let foot = k()
        .boolean(
            &cuboid(DVec3::new(-10.0, -10.0, 0.0), DVec3::new(20.0, 20.0, 5.0)),
            &cuboid(DVec3::new(-3.0, -3.0, 4.0), DVec3::new(6.0, 6.0, 6.0)),
            BoolOp::Union,
        )
        .unwrap();
    for fillet in [true, false] {
        let kind = if fillet {
            BlendKind::Fillet { radius: 1.0 }
        } else {
            BlendKind::ChamferEqual { distance: 1.0 }
        };
        let (area, centroid) = wedge(fillet);
        let e = edges(&l, |a, m, b| {
            let on = |p: DVec3| p.x > 3.9 && p.y > 3.9;
            m.z > 4.9 && on(a) && on(b) && (a.x + b.x < 8.1 || a.y + b.y < 8.1)
        });
        let e: Vec<_> = e
            .into_iter()
            .filter(|&e| {
                let f = &l.edges[e];
                (f.t1 - f.t0).abs() > 5.0
            })
            .collect();
        assert_eq!(e.len(), 2);
        let want = -2.0 * area * (6.0 + centroid);
        check("L", &l, &blend(&l, &plain(e), kind.clone()), want, 10);
        let ring = edges(&foot, |a, m, b| {
            let near = |p: DVec3| p.x.abs().max(p.y.abs()) < 3.1 && (p.z - 5.0).abs() < 1e-9;
            near(a) && near(m) && near(b)
        });
        assert_eq!(ring.len(), 4);
        let all = 4.0 * area * (6.0 + 2.0 * centroid);
        let b = blend(&foot, &plain(ring), kind.clone());
        check("Fuß ringsum", &foot, &b, all, foot.faces.len() + 4);
    }
}
