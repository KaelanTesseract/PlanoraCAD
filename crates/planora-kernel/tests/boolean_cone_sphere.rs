//! Kegel und Kugel im Booleschen Weg (TP 6 Raumkurven, Etappe 2, Task 5): Senkung, Kugel auf
//! der Welle, Kegel durch Kegel, Kugel im Kegel, Monge-Kegel und Kegelspitze auf dem Mantel mit
//! dem exakten Schnitt. Aufbau und Sollwerte aus der Fusion-Messung (Spec
//! 2026-12-17-tp6-raumkurven-design.md, Abschnitt 6, „Messwerte Etappe 2“): Welle r = 10, Achse
//! z, z −20 … 20 (Fälle 8, 9, 12, 13); Kegelstumpf A, Achse z, r 10 bei z −20, r 5 bei z 20
//! (Fälle 10, 11).
//!
//! **Zählung** wie in `boolean_cross_hole`: Nahtkanten fallen weg, an einer Ecke glatt
//! ineinander übergehende Kanten zählen als eine, eine geschlossene Kante ohne echte Ecke hat
//! eine Ecke. **Volumen:** wie in Etappe 1 gegen den exakten Wert auf 1e-6 (hier ein
//! zweidimensionales Integral über die Senkrechten, [`column_integral`]) und gegen Fusion auf
//! [`FUSION_VOLUME_REL`]; die Kugelfälle 9 und 11 weichen in Fusion weiter ab
//! ([`FUSION_SPHERE_VOLUME_REL`]).

use planora_i18n::tr;
use planora_kernel::boolean::BooleanError;
use planora_kernel::*;
use planora_math::*;
use std::collections::HashMap;

/// Abweichung der Fusion-Volumen vom exakten Wert (Etappe 1: höchstens 1,2e-4 relativ).
const FUSION_VOLUME_REL: f64 = 2e-4;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn tol() -> Tolerance {
    Tolerance::default()
}

/// Welle r = 10, Achse z, z −20 … 20.
fn shaft() -> Solid {
    k().transform(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        &DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    )
    .unwrap()
}

/// Kegelstumpf um die z-Achse von (`r0` bei z = `z0`) bis (`r1` bei z = `z1`).
fn frustum(r0: f64, z0: f64, r1: f64, z1: f64) -> Solid {
    let chain = ProfileLoop {
        start: DVec2::new(0.0, z0),
        segments: vec![
            Segment::Line {
                to: DVec2::new(r0, z0),
            },
            Segment::Line {
                to: DVec2::new(r1, z1),
            },
            Segment::Line {
                to: DVec2::new(0.0, z1),
            },
        ],
    };
    revolve(&chain, &Frame::WORLD, &tol()).unwrap()
}

/// Kegelstumpf A der Fälle 10 und 11: Achse z, r 10 bei z −20, r 5 bei z 20.
fn frustum_a() -> Solid {
    frustum(10.0, -20.0, 5.0, 20.0)
}

/// Kegel mit der Spitze in `apex`, Öffnung in Richtung `dir` (Drehung um Y aus −Z, also `dir`
/// in der XZ-Ebene), Höhe `h`, Grundkreis `r`.
fn cone_from_apex(apex: DVec3, angle_y: f64, r: f64, h: f64) -> Solid {
    // `make_cone`: Grundkreis bei z 0, Spitze bei z h. Erst die Spitze in den Ursprung (Öffnung
    // nach −Z), dann drehen und verschieben.
    k().transform(
        &k().make_cone(r, h).unwrap(),
        &(DMat4::from_translation(apex)
            * DMat4::from_rotation_y(angle_y)
            * DMat4::from_translation(DVec3::new(0.0, 0.0, -h))),
    )
    .unwrap()
}

/// Kugel r `r` um `centre`.
fn ball(centre: DVec3, r: f64) -> Solid {
    k().transform(
        &k().make_sphere(r).unwrap(),
        &DMat4::from_translation(centre),
    )
    .unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Hat der Körper eine Freiformfläche oder -kante (wie `boolean::has_freeform`)?
fn has_freeform(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        || s.edges.iter().any(|(_, e)| curve_is_freeform(&e.curve))
}

/// Flächen, Kanten, Ecken gezählt wie Fusion (wie in `boolean_cross_hole`).
fn fusion_counts(s: &Solid) -> (usize, usize, usize) {
    // Flächen je Kante; eine Nahtkante gehört zweimal derselben Fläche.
    let mut users: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                users.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let real: Vec<Id<Edge>> = s
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| users.get(id).is_some_and(|u| u.len() == 2 && u[0] != u[1]))
        .collect();
    // Kantenenden je Ecke: (Kante, Richtung der Kurve dort, von der Ecke weg).
    let mut ends: HashMap<Id<Vertex>, Vec<(usize, DVec3)>> = HashMap::new();
    for (n, &id) in real.iter().enumerate() {
        let e = &s.edges[id];
        let d = (e.t1 - e.t0).signum();
        let t_start = e.curve.tangent(e.t0).normalize() * d;
        let t_end = -e.curve.tangent(e.t1).normalize() * d;
        ends.entry(e.start).or_default().push((n, t_start));
        ends.entry(e.end).or_default().push((n, t_end));
    }
    // Union-Find über Kanten, die an einer glatten Ecke (genau zwei Enden, entgegengesetzt
    // gerichtet) ineinander übergehen.
    let mut parent: Vec<usize> = (0..real.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut kept = 0;
    let mut has_corner = vec![false; real.len()];
    for list in ends.values() {
        let smooth = list.len() == 2 && list[0].1.dot(list[1].1) < -(1.0 - 1e-9);
        if smooth {
            let (a, b) = (root(&mut parent, list[0].0), root(&mut parent, list[1].0));
            parent[a] = b;
        } else {
            kept += 1;
            for &(n, _) in list {
                has_corner[n] = true;
            }
        }
    }
    let mut chains: HashMap<usize, bool> = HashMap::new();
    for (n, corner) in has_corner.iter().enumerate() {
        let r = root(&mut parent, n);
        *chains.entry(r).or_default() |= corner;
    }
    // Geschlossene Kette ohne echte Ecke: eine Ecke wie bei Fusion.
    let closed = chains.values().filter(|c| !**c).count();
    (s.faces.len(), chains.len(), kept + closed)
}

/// Volumen eines Körpers, der über dem Rechteck `[x0, x1] × [y0, y1]` je Punkt `(x, y)` die
/// Länge `len(x, y)` in z-Richtung belegt (Mittelpunktregel auf `N × N` Zellen). Liefert den
/// exakten Vergleichswert der Fälle 8–11 und 13; bei `N = 4000` gegen `N = 8000` auf besser als
/// 3e-7 relativ gemessen.
fn column_integral(
    (x0, x1): (f64, f64),
    (y0, y1): (f64, f64),
    len: impl Fn(f64, f64) -> f64,
) -> f64 {
    const N: usize = 4000;
    let (hx, hy) = ((x1 - x0) / N as f64, (y1 - y0) / N as f64);
    let mut sum = 0.0;
    for i in 0..N {
        let x = x0 + (i as f64 + 0.5) * hx;
        for j in 0..N {
            sum += len(x, y0 + (j as f64 + 0.5) * hy).max(0.0);
        }
    }
    sum * hx * hy
}

const SHAFT: f64 = PI * 100.0 * 40.0;
/// Kegelstumpf A: r 10 bei z −20, r 5 bei z 20.
const FRUSTUM_A: f64 = PI * 40.0 / 3.0 * (100.0 + 50.0 + 25.0);

/// Abweichung der Fusion-Volumen der Kugelfälle 9 und 11 vom exakten Wert: gemessen 1,24e-3
/// (Fall 9) und 2,5e-4 (Fall 11), weit über den übrigen Fällen (höchstens 1,4e-4, Fall 8). Unser
/// Volumen trifft das unabhängig gerechnete Integral auf 1e-6; die Abweichung liegt also bei
/// den Fusion-Werten (vermutlich genäherte Masseneigenschaften an der Kugel). Offener Punkt:
/// in Fusion mit hoher Genauigkeit nachmessen, dann diese Schranke streichen.
const FUSION_SPHERE_VOLUME_REL: f64 = 1.5e-3;

/// Gültig, ohne Freiform, Zählung wie Fusion, Volumen exakt auf 1e-6 und wie Fusion auf `rel`.
fn check(
    what: &str,
    s: &Solid,
    fusion: (usize, usize, usize),
    exact: f64,
    (fusion_vol, rel): (f64, f64),
) {
    let raw = (s.faces.len(), s.edges.len(), s.vertices.len());
    validate(s).unwrap_or_else(|e| panic!("{what}: invalid: {e:?}"));
    assert!(!has_freeform(s), "{what}: exact edges only (raw {raw:?})");
    let v = volume(s);
    eprintln!("{what}: volume {v}, exact {exact}, Fusion {fusion_vol}, raw counts {raw:?}");
    assert!(
        (v - exact).abs() <= 1e-6 * exact,
        "{what}: volume {v} != exact {exact}"
    );
    assert!(
        (v - fusion_vol).abs() <= rel * fusion_vol,
        "{what}: volume {v} far from Fusion {fusion_vol}"
    );
    assert_eq!(
        fusion_counts(s),
        fusion,
        "{what}: faces, edges, vertices like Fusion (raw {raw:?})"
    );
}

/// Ecken des Körpers höchstens `tol.linear` neben `p`.
fn vertices_at(s: &Solid, p: DVec3) -> usize {
    s.vertices
        .iter()
        .filter(|(_, v)| v.point.distance(p) <= tol().linear)
        .count()
}

/// Fall 8: Senkung, Spitze im Ursprung, Achse in der XZ-Ebene 60° zur Z-Achse, Höhe 30,
/// Grundkreis r 16. Drehung um Y um 240°: −Z wird zu (sin 60°, 0, cos 60°).
fn countersink() -> Solid {
    cone_from_apex(DVec3::ZERO, 240f64.to_radians(), 16.0, 30.0)
}

fn countersunk_shaft() -> Solid {
    k().boolean(&shaft(), &countersink(), BoolOp::Difference)
        .unwrap()
}

/// Volumen von Fall 8: Welle minus der Teil des Kegels in ihr. Je Senkrechte `(x, y)` liegt der
/// Kegel (`|p|² ≤ (1 + k²) s²`, `s = p · d`, `0 ≤ s ≤ 30`) auf einem Stück zwischen den Wurzeln
/// einer quadratischen Gleichung in z.
fn countersunk_volume() -> f64 {
    let a60 = 60f64.to_radians();
    let (dx, dz) = (a60.sin(), a60.cos());
    let kk = 1.0 + (16.0f64 / 30.0).powi(2);
    let qa = 1.0 - kk * dz * dz;
    SHAFT
        - column_integral((-10.0, 10.0), (-10.0, 10.0), |x, y| {
            let qb = -2.0 * kk * x * dx * dz;
            let qc = x * x + y * y - kk * (x * dx).powi(2);
            let disc = qb * qb - 4.0 * qa * qc;
            if disc <= 0.0 || x * x + y * y >= 100.0 {
                return 0.0;
            }
            let lo = ((-qb - disc.sqrt()) / (2.0 * qa))
                .max(-x * dx / dz)
                .max(-20.0);
            let hi = ((-qb + disc.sqrt()) / (2.0 * qa))
                .min((30.0 - x * dx) / dz)
                .min(20.0);
            hi - lo
        })
}

/// Fall 8. Fusion zählt 4 Flächen, 4 Kanten, 4 Ecken; darin eine Kante der Länge 0 mit eigener
/// Ecke an der Kegelspitze im Inneren der Bohrung. Unser Kegelmantel endet in der Spitze ohne
/// Kante (die Spitze liegt nur auf der Nahtkante, die die Zählung wie Fusion weglässt): Wir zählen
/// darum eine Kante und eine Ecke weniger (4, 3, 3). Die Abweichung steht in `offene-punkte.md`.
#[test]
fn countersink_oblique() {
    let s = countersunk_shaft();
    check(
        "case 8",
        &s,
        (4, 3, 3),
        countersunk_volume(),
        (12102.338447, FUSION_VOLUME_REL),
    );
}

/// Fall 9: Welle vereinigt mit der Kugel r 6 um (8, 3, 5).
#[test]
fn sphere_on_shaft() {
    let (c, r) = (DVec3::new(8.0, 3.0, 5.0), 6.0);
    let s = k().boolean(&shaft(), &ball(c, r), BoolOp::Union).unwrap();
    // Welle plus Kugel minus ihr gemeinsamer Teil (die Kugel liegt in z ganz in der Welle).
    let common = column_integral((c.x - r, c.x + r), (c.y - r, c.y + r), |x, y| {
        let q = r * r - (x - c.x).powi(2) - (y - c.y).powi(2);
        if q > 0.0 && x * x + y * y < 100.0 {
            2.0 * q.sqrt()
        } else {
            0.0
        }
    });
    let exact = SHAFT + 4.0 / 3.0 * PI * r.powi(3) - common;
    check(
        "case 9",
        &s,
        (4, 3, 3),
        exact,
        (12892.497053, FUSION_SPHERE_VOLUME_REL),
    );
}

/// Fall 10: Kegelstumpf A minus Kegelstumpf B (Achse X, r 2 bei x −30, r 6 bei x 30; Drehung um
/// Y um 90°: +Z wird zu +X).
#[test]
fn cone_through_cone() {
    let b = k()
        .transform(
            &frustum(2.0, -30.0, 6.0, 30.0),
            &DMat4::from_rotation_y(PI / 2.0),
        )
        .unwrap();
    let s = k().boolean(&frustum_a(), &b, BoolOp::Difference).unwrap();
    // A: ρ ≤ 10 − (z + 20) / 8, also z ≤ 60 − 8ρ; B: y² + z² ≤ r_B(x)².
    let exact = FRUSTUM_A
        - column_integral((-10.0, 10.0), (-6.0, 6.0), |x, y| {
            let rb = 2.0 + (x + 30.0) / 15.0;
            let q = rb * rb - y * y;
            let rho = x.hypot(y);
            if q <= 0.0 || rho >= 10.0 {
                return 0.0;
            }
            q.sqrt().min(60.0 - 8.0 * rho).min(20.0) - (-q.sqrt()).max(-20.0)
        });
    check(
        "case 10",
        &s,
        (4, 4, 4),
        exact,
        (6602.316237, FUSION_VOLUME_REL),
    );
}

/// Fall 11: Kegelstumpf A minus Kugel r 5 um (8, 0, 0).
#[test]
fn sphere_in_cone() {
    let (cx, r) = (8.0, 5.0);
    let s = k()
        .boolean(
            &frustum_a(),
            &ball(DVec3::new(cx, 0.0, 0.0), r),
            BoolOp::Difference,
        )
        .unwrap();
    let exact = FRUSTUM_A
        - column_integral((cx - r, cx + r), (-r, r), |x, y| {
            let q = r * r - (x - cx).powi(2) - y * y;
            if q <= 0.0 {
                return 0.0;
            }
            q.sqrt().min(60.0 - 8.0 * x.hypot(y)) + q.sqrt()
        });
    check(
        "case 11",
        &s,
        (4, 3, 3),
        exact,
        (7136.214443, FUSION_SPHERE_VOLUME_REL),
    );
}

/// Fall 12 (Monge): Welle minus Kegel mit der Spitze (−20, 0, 0), Achse X, halber
/// Öffnungswinkel 30°, bis x 30 (Höhe 50). Drehung um Y um −90°: −Z wird zu +X. Zwei
/// Ellipsen, die sich in (−5, ±√75, 0) kreuzen; dort liegen Ecken, die Bögen dazwischen sind
/// Ellipsenbögen.
#[test]
fn monge_cone_hole() {
    let h = 50.0;
    let slope = 30f64.to_radians().tan();
    let tool = cone_from_apex(DVec3::new(-20.0, 0.0, 0.0), -PI / 2.0, h * slope, h);
    let s = k().boolean(&shaft(), &tool, BoolOp::Difference).unwrap();
    // Im Kegel: y² + z² ≤ c², c = slope · (x + 20) ≤ 17,4 < 20 (die Welle reicht bis x 10, z
    // bleibt also in der Welle). Je x ist der Schnitt mit der Welle (|y| ≤ Y = min(c, √(100 −
    // x²))) geschlossen integrierbar: ∫ 2√(c² − y²) dy = 2 (Y √(c² − Y²) + c² asin(Y / c));
    // außen bleibt die Mittelpunktregel in x (das Integral über die Senkrechten wäre an den
    // Wurzelrändern hier nur auf 2e-6 genau).
    const N: usize = 400_000;
    let step = 20.0 / N as f64;
    let inside: f64 = (0..N)
        .map(|i| {
            let x = -10.0 + (i as f64 + 0.5) * step;
            let c = slope * (x + 20.0);
            let y = c.min((100.0 - x * x).sqrt());
            2.0 * (y * (c * c - y * y).max(0.0).sqrt() + c * c * (y / c).asin()) * step
        })
        .sum();
    let exact = SHAFT - inside;
    check(
        "case 12",
        &s,
        (6, 6, 4),
        exact,
        (6147.971463, FUSION_VOLUME_REL),
    );
    let ellipses = s
        .edges
        .iter()
        .filter(|(_, e)| matches!(e.curve, Curve::Ellipse { .. }))
        .count();
    assert!(ellipses >= 4, "case 12: elliptic arcs, got {ellipses}");
    for y in [75f64.sqrt(), -75f64.sqrt()] {
        let p = DVec3::new(-5.0, y, 0.0);
        assert_eq!(vertices_at(&s, p), 1, "case 12: crossing vertex at {p:?}");
    }
}

/// Fall 13: Kegel mit der Spitze (10, 0, −10) auf dem Mantel, Achse +Z, Höhe 20, Grundkreis r 8
/// (Drehung um Y um 180°: −Z wird zu +Z), um seine Achse um `turn` gedreht.
fn apex_cone(turn: f64) -> Solid {
    let apex = DVec3::new(10.0, 0.0, -10.0);
    k().transform(
        &cone_from_apex(DVec3::ZERO, PI, 8.0, 20.0),
        &(DMat4::from_translation(apex) * DMat4::from_rotation_z(turn)),
    )
    .unwrap()
}

/// Volumen von Fall 13: Im Kegel ist z ≥ −10 + ρ' / 0,4 (ρ' Abstand zur Achse x = 10, y = 0),
/// bis zum Grundkreis bei z 10.
fn apex_volume() -> f64 {
    SHAFT
        - column_integral((2.0, 10.0), (-8.0, 8.0), |x, y| {
            let rho = (x - 10.0).hypot(y);
            if rho >= 8.0 || x * x + y * y >= 100.0 {
                return 0.0;
            }
            10.0 - (-10.0 + rho / 0.4)
        })
}

/// Fall 13: Welle minus Kegel mit der Spitze auf dem Mantel. Die Spitze ist eine Ecke, an der
/// zwei Kanten enden.
#[test]
fn apex_on_shaft() {
    let apex = DVec3::new(10.0, 0.0, -10.0);
    let s = k()
        .boolean(&shaft(), &apex_cone(0.0), BoolOp::Difference)
        .unwrap();
    check(
        "case 13",
        &s,
        (5, 6, 5),
        apex_volume(),
        (11982.445234, FUSION_VOLUME_REL),
    );
    assert_eq!(vertices_at(&s, apex), 1, "case 13: apex is a vertex");
}

/// Fall 13 mit gedrehten Nähten von Welle und Kegel (die Kegelnaht einmal auf der Seite in der
/// Welle, einmal genau auf einer der Schnittkurven an der Spitze, einmal außen).
#[test]
fn apex_on_shaft_does_not_depend_on_the_seams() {
    let exact = apex_volume();
    for shaft_turn in [0.0, 90.0, 180.0] {
        for tool_turn in [0.0, 90.0, 180.0] {
            let what = format!("case 13, shaft {shaft_turn}°, tool {tool_turn}°");
            let sh = k()
                .transform(
                    &shaft(),
                    &DMat4::from_rotation_z(f64::to_radians(shaft_turn)),
                )
                .unwrap();
            let s = k()
                .boolean(
                    &sh,
                    &apex_cone(f64::to_radians(tool_turn)),
                    BoolOp::Difference,
                )
                .unwrap_or_else(|e| panic!("{what}: {e:?}"));
            check(
                &what,
                &s,
                (5, 6, 5),
                exact,
                (11982.445234, FUSION_VOLUME_REL),
            );
        }
    }
}

/// Review Focus 5: Fall 8, danach eine Querbohrung Ø6 (Achse Y, bei z −8 unter der Senkung).
/// Der Zwischenkörper hat keine Freiform, die zweite Operation bleibt gültig und exakt; ihr
/// Volumen ist das von Fall 8 minus das der Bohrung.
#[test]
fn second_cut_on_countersunk_shaft_stays_simple() {
    let first = countersunk_shaft();
    assert!(
        !has_freeform(&first),
        "countersunk shaft has exact edges only"
    );
    let hole = k()
        .transform(
            &k().make_cylinder(3.0, 60.0).unwrap(),
            &(DMat4::from_translation(DVec3::new(0.0, 30.0, -8.0))
                * DMat4::from_rotation_x(PI / 2.0)),
        )
        .unwrap();
    let s = k().boolean(&first, &hole, BoolOp::Difference).unwrap();
    validate(&s).unwrap_or_else(|e| panic!("second cut invalid: {e:?}"));
    assert!(!has_freeform(&s), "second cut has exact edges only");
    // Bohrung r 3 quer durch die Welle r 10, je Senkrechte (x, z) die Sehne in y.
    let hole_vol = column_integral((-3.0, 3.0), (-3.0, 3.0), |x, z| {
        if x * x + z * z < 9.0 {
            2.0 * (100.0 - x * x).sqrt()
        } else {
            0.0
        }
    });
    let (before, after) = (volume(&first), volume(&s));
    assert!(
        (before - hole_vol - after).abs() <= 1e-6 * after,
        "volume {after} != {before} - {hole_vol}"
    );
}

/// Ruling 9: Zwei Kegel, deren Spitzen je auf dem Grundkreis des anderen liegen (A: Spitze im
/// Ursprung, Achse +Z; B: Spitze (5, 0, 5), Achse −X; je Steigung 1, r 5, Höhe 5). Kein Weg
/// rechnet den Schnitt sicher; die Meldung nennt die Kegelspitze, nicht den Grund des
/// numerischen Wegs.
#[test]
fn apexes_on_each_other_name_the_apex() {
    let a = cone_from_apex(DVec3::ZERO, PI, 5.0, 5.0);
    // Drehung um Y um 90°: −Z wird zu −X.
    let b = cone_from_apex(DVec3::new(5.0, 0.0, 5.0), PI / 2.0, 5.0, 5.0);
    let cone = tr!("kernel-surface-cone");
    let apex = tr!(
        "kernel-boolean-cone-apex",
        a = cone.clone(),
        b = cone.clone()
    );
    for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
        match k().boolean(&a, &b, op) {
            Err(BooleanError::Unsupported(msg)) => {
                assert_eq!(msg, apex, "{op:?}: message must name the apex")
            }
            other => panic!("{op:?}: expected the apex message, got {other:?}"),
        }
    }
}
