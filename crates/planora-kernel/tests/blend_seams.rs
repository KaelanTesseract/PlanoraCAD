//! Rundungen und Fasen an Kanten, die eine Naht teilt oder deren Naht schräg zum Querschnitt
//! läuft (Restpunkte vor dev.10, Entwurf 2026-12-28 Abschnitt 1, Aufgabe 4.2: K1 Kantenzug und
//! K2 Naht). Sollwerte: Fusion-Messung vom 2026-12-28 (O-A2 Fälle 8 bis 11, T-C7, T-C15).
//!
//! Verglichen wird das Volumen **mit** Rundung ([`FUSION_VOLUME`]), nicht die Differenz zum Körper
//! ohne: Ohne Rundung liegen die Fusion-Volumen dieser Körper bis 0,12 mm³ neben dem exakten
//! Integral (Fall 11: 7137,891 statt 7138,0128; exakte Werte in `boolean_cone_sphere` und
//! `boolean_cross_hole`), mit Rundung stimmen sie auf wenige Tausendstel. Die Differenz trüge
//! nur den Fehler des Ausgangskörpers.
//!
//! Dazu je Fall die Flächenzahl, `validate`, die Volumenprobe der Anwendung und eine Probe der
//! neuen Fläche unabhängig vom Kernel: bei Rundungen die Kugelprobe ([`rolling_ball_gap`]), bei
//! Fasen der Abstand ihrer Ränder von der alten Kante ([`chamfer_gap`]).

use planora_kernel::blend::topo::edge_uses;
use planora_kernel::boolean::Seg;
use planora_kernel::*;
use planora_math::*;

mod fusion_count;
use fusion_count::fusion_counts;

/// Erlaubter Abstand des Volumens zu Fusion (mm³).
const FUSION_VOLUME: f64 = 0.02;
/// Relative Schranke für die Fasen am Querloch (T-C7): Dort streuen die Fusion-Volumen wie bei
/// den Körpern ohne Rundung (dieselbe Schranke wie `FUSION_VOLUME_REL` in `boolean_cross_hole`).
/// Gegen eine andere Fasendefinition spricht, dass die Abweichung mit dem Maß nicht wächst (r 3:
/// 0,14 bei 0,3 mm, 0,015 bei 1 mm). Genau prüft hier [`chamfer_gap`].
const FUSION_CHAMFER_REL: f64 = 2e-4;
/// Erlaubte Abweichung der Kugelprobe und der Fasenprobe (mm): Hautfläche 5e-6 neben den exakten Querschnitten,
/// Spielraum für die Normale.
const BALL_TOL: f64 = 2e-5;
/// Nahtlagen (Grad), unter denen jeder Fall dasselbe Ergebnis haben muss.
const SEAMS: [f64; 3] = [0.0, 37.0, 90.0];

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn turned(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Alle Kanten zwischen zwei verschiedenen gekrümmten Flächen.
fn cut_edges(s: &Solid) -> Vec<Id<Edge>> {
    edges_where(s, |s, a, b| {
        let round = |f: Id<Face>| !matches!(s.faces[f].surface, Surface::Plane { .. });
        round(a) && round(b)
    })
}

fn edges_where(s: &Solid, want: impl Fn(&Solid, Id<Face>, Id<Face>) -> bool) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| {
            let u = edge_uses(s, id);
            u.len() == 2 && u[0].face != u[1].face && want(s, u[0].face, u[1].face)
        })
        .collect()
}

fn round_all(s: &Solid, edges: &[Id<Edge>], kind: BlendKind) -> Result<Blended, BlendError> {
    k().blend(
        s,
        &BlendRequest {
            edges: edges
                .iter()
                .map(|&edge| BlendEdge {
                    edge,
                    first_face: None,
                })
                .collect(),
            kind,
            tangent_chain: true,
        },
    )
}

/// Abstand eines Punkts zur Fläche, aus der Gleichung der Fläche (unabhängig vom Kernel).
fn distance(s: &Surface, p: DVec3) -> f64 {
    let polar = |f: &Frame| {
        let d = p - f.origin;
        let h = d.dot(f.z);
        (h, (d - f.z * h).length())
    };
    match s {
        Surface::Plane { frame } => (p - frame.origin).dot(frame.z),
        Surface::Cylinder { frame, radius } => polar(frame).1 - radius,
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let (h, rho) = polar(frame);
            (rho - radius - slope * h) / (1.0 + slope * slope).sqrt()
        }
        Surface::Sphere { frame, radius } => p.distance(frame.origin) - radius,
        _ => panic!("nicht vorgesehen"),
    }
}

/// Größte Abweichung der Kugelprobe über alle Rundungsflächen von `after`; `sides` sind die
/// beiden Trägerflächen der Kante im Ausgangskörper.
fn rolling_ball_gap(after: &Solid, sides: [&Surface; 2], r: f64, convex: bool) -> f64 {
    const N: usize = 24;
    let mut worst: f64 = 0.0;
    let mut seen = 0;
    for (_, f) in after.faces.iter() {
        if !f
            .tag
            .as_ref()
            .is_some_and(|t| t.role.starts_with("Rundung"))
        {
            continue;
        }
        seen += 1;
        let d = f.patch.expect("Parameterbereich");
        for i in 0..=2 * N {
            for j in 0..=N {
                let u = d.u0 + (d.u1 - d.u0) * i as f64 / (2 * N) as f64;
                let v = d.v0 + (d.v1 - d.v0) * j as f64 / N as f64;
                let n = f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 };
                let c = f.surface.point(u, v) - n * if convex { r } else { -r };
                for s in sides {
                    worst = worst.max((distance(s, c).abs() - r).abs());
                }
            }
        }
    }
    assert!(seen > 0, "keine Rundungsfläche");
    worst
}

/// Größte Abweichung der Fasenränder: Jeder Punkt des Rands liegt auf seiner Nachbarfläche, im
/// Abstand `d` von der alten Kante `old`, und die Fase dazwischen ist gerade.
fn chamfer_gap(
    after: &Solid,
    before: &Solid,
    old: &[Id<Edge>],
    sides: [&Surface; 2],
    d: f64,
) -> f64 {
    const N: usize = 60;
    let edge: Vec<Seg> = old
        .iter()
        .map(|&e| {
            let e = &before.edges[e];
            Seg::new(e.curve.clone(), e.t0, e.t1)
        })
        .collect();
    let mut worst: f64 = 0.0;
    let mut seen = 0;
    for (_, f) in after.faces.iter() {
        if !f.tag.as_ref().is_some_and(|t| t.role.starts_with("Fase")) {
            continue;
        }
        seen += 1;
        let r = f.patch.expect("Parameterbereich");
        for i in 0..=N {
            let u = r.u0 + (r.u1 - r.u0) * i as f64 / N as f64;
            let (a, b) = (f.surface.point(u, r.v0), f.surface.point(u, r.v1));
            let on =
                |a: DVec3, b: DVec3| distance(sides[0], a).abs().max(distance(sides[1], b).abs());
            worst = worst.max(on(a, b).min(on(b, a)));
            for p in [a, b] {
                let gap = edge
                    .iter()
                    .map(|s| s.closest(p).1)
                    .fold(f64::INFINITY, f64::min);
                worst = worst.max((gap - d).abs());
            }
            let m = f.surface.point(u, 0.5 * (r.v0 + r.v1));
            worst = worst.max((m - a).cross((b - a).normalize()).length());
        }
    }
    assert!(seen > 0, "keine Fase");
    worst
}

/// Rundet bzw. fast `edges` und prüft alles, was für jeden Fall gilt.
fn check(name: &str, s: &Solid, edges: &[Id<Edge>], kind: BlendKind, want: (f64, usize)) -> Solid {
    let u = edge_uses(s, edges[0]);
    let sides = [&s.faces[u[0].face].surface, &s.faces[u[1].face].surface];
    let b = round_all(s, edges, kind.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
    validate(&b.solid).unwrap_or_else(|e| panic!("{name}: {e}"));
    let v = volume(&b.solid);
    let diff = v - volume(s);
    let faces = fusion_counts(&b.solid).0;
    eprintln!(
        "{name}: {v:.4}, Fusion {:.3}, Differenz {diff:.4}, Schätzung {:.4}, {faces} F",
        want.0, b.volume_change
    );
    let limit = match kind {
        BlendKind::ChamferEqual { .. } if want.1 == 6 => FUSION_CHAMFER_REL * want.0,
        _ => FUSION_VOLUME,
    };
    assert!(
        (v - want.0).abs() < limit,
        "{name}: Volumen {v}, Fusion {}",
        want.0
    );
    assert_eq!(faces, want.1, "{name}: Flächen");
    assert!(
        planora_mesh::blend_volume_probe(s, &b, 0.01).unwrap(),
        "{name}: Volumenprobe (Schätzung {} statt {diff})",
        b.volume_change
    );
    let new = b.solid.faces.iter().filter(|(_, f)| {
        f.tag.as_ref().is_some_and(|t| {
            t.origin == 0 && (t.role.starts_with("Rundung") || t.role.starts_with("Fase"))
        })
    });
    for (_, f) in new {
        assert!(
            matches!(f.surface, Surface::Nurbs(_)),
            "{name}: Fusion hat hier eine Freiformfläche"
        );
    }
    let gap = match kind {
        BlendKind::Fillet { radius } => rolling_ball_gap(&b.solid, sides, radius, diff < 0.0),
        BlendKind::ChamferEqual { distance } => chamfer_gap(&b.solid, s, edges, sides, distance),
        _ => 0.0,
    };
    assert!(gap < BALL_TOL, "{name}: Probe der neuen Fläche {gap}");
    b.solid
}

fn fillet(radius: f64) -> BlendKind {
    BlendKind::Fillet { radius }
}

fn chamfer(distance: f64) -> BlendKind {
    BlendKind::ChamferEqual { distance }
}

/// Zylinder um die z-Achse von `z0` bis `z1`, Naht um `seam` Grad gedreht.
fn bar(r: f64, z0: f64, z1: f64, seam: f64) -> Solid {
    turned(
        &k().make_cylinder(r, z1 - z0).unwrap(),
        DMat4::from_translation(DVec3::new(0.0, 0.0, z0))
            * DMat4::from_rotation_z(seam.to_radians()),
    )
}

/// Kegelstumpf um die z-Achse (`r0` bei `z0`, `r1` bei `z1`), Naht um `seam` Grad gedreht.
fn frustum(r0: f64, z0: f64, r1: f64, z1: f64, seam: f64) -> Solid {
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::new(0.0, z0),
        segments: vec![line(r0, z0), line(r1, z1), line(0.0, z1)],
    };
    turned(
        &revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap(),
        DMat4::from_rotation_z(seam.to_radians()),
    )
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

/// Fall 8: Welle minus Kegel (Spitze im Ursprung, Achse 60° zur z-Achse, Höhe 30, r 16).
fn case_8(seam: f64, tool_seam: f64) -> Solid {
    let cone = turned(
        &k().make_cone(16.0, 30.0).unwrap(),
        DMat4::from_rotation_y(240f64.to_radians())
            * at(0.0, 0.0, -30.0)
            * DMat4::from_rotation_z(tool_seam.to_radians()),
    );
    k().boolean(&bar(10.0, -20.0, 20.0, seam), &cone, BoolOp::Difference)
        .unwrap()
}

/// Fall 9: Welle und Kugel r 6 um (8, 3, 5).
fn case_9(seam: f64, tool_seam: f64) -> Solid {
    let ball = turned(
        &k().make_sphere(6.0).unwrap(),
        at(8.0, 3.0, 5.0) * DMat4::from_rotation_z(tool_seam.to_radians()),
    );
    k().boolean(&bar(10.0, -20.0, 20.0, seam), &ball, BoolOp::Union)
        .unwrap()
}

/// Fall 10: Kegelstumpf A minus Kegelstumpf B (Achse x, r 2 bei x −30, r 6 bei x 30).
fn case_10(seam: f64, tool_seam: f64) -> Solid {
    let b = turned(
        &frustum(2.0, -30.0, 6.0, 30.0, tool_seam),
        DMat4::from_rotation_y(PI / 2.0),
    );
    k().boolean(
        &frustum(10.0, -20.0, 5.0, 20.0, seam),
        &b,
        BoolOp::Difference,
    )
    .unwrap()
}

/// Fall 11: Kegelstumpf A minus Kugel r 5 um (8, 0, 0).
fn case_11(seam: f64, tool_seam: f64) -> Solid {
    let ball = turned(
        &k().make_sphere(5.0).unwrap(),
        at(8.0, 0.0, 0.0) * DMat4::from_rotation_z(tool_seam.to_radians()),
    );
    k().boolean(
        &frustum(10.0, -20.0, 5.0, 20.0, seam),
        &ball,
        BoolOp::Difference,
    )
    .unwrap()
}

/// T-C7: Bolzen r 5, h 30, Querloch r `q` längs x bei z 15.
fn cross_bolt(q: f64, seam: f64, tool_seam: f64) -> Solid {
    let hole = turned(
        &bar(q, -20.0, 20.0, tool_seam),
        at(0.0, 0.0, 15.0) * DMat4::from_rotation_y(PI / 2.0),
    );
    k().boolean(&bar(5.0, 0.0, 30.0, seam), &hole, BoolOp::Difference)
        .unwrap()
}

/// T-C15: Platte 60 × 60 × 20, Bohrung r 5 durch (0, 0, 10), Achse in der XZ-Ebene um `alpha`
/// Grad gekippt.
fn tilted_hole(alpha: f64, seam: f64) -> Solid {
    let plate = turned(
        &k().make_box(DVec3::new(60.0, 60.0, 20.0)).unwrap(),
        at(-30.0, -30.0, 0.0),
    );
    let hole = turned(
        &bar(5.0, -50.0, 50.0, seam),
        at(0.0, 0.0, 10.0) * DMat4::from_rotation_y(alpha.to_radians()),
    );
    k().boolean(&plate, &hole, BoolOp::Difference).unwrap()
}

/// Kanten der Bohrung in der oberen Plattenfläche.
fn top_edges(s: &Solid) -> Vec<Id<Edge>> {
    edges_where(s, |_, _, _| true)
        .into_iter()
        .filter(|&e| {
            let e = &s.edges[e];
            !matches!(e.curve, Curve::Line { .. })
                && (e.curve.point(e.t0).z - 20.0).abs() < 1e-6
                && (e.curve.point(0.5 * (e.t0 + e.t1)).z - 20.0).abs() < 1e-6
        })
        .collect()
}

type Case = fn(f64, f64) -> Solid;

/// Fälle der Reihe O-A2: Aufbau, Volumen mit r 1, mit r 0,5, Flächen.
fn table_case(name: &str, make: Case, r1: f64, r05: f64, faces: usize) {
    for seam in SEAMS {
        for tool_seam in SEAMS {
            let s = make(seam, tool_seam);
            let e = cut_edges(&s);
            for (r, v) in [(1.0, r1), (0.5, r05)] {
                let label = format!("{name}, r {r}, Nähte {seam}/{tool_seam}");
                check(&label, &s, &e, fillet(r), (v, faces));
            }
        }
    }
}

#[test]
fn oblique_countersink_in_a_shaft() {
    table_case("Fall 8", case_8, 12092.954, 12098.840, 5);
}

#[test]
fn ball_on_a_shaft() {
    table_case("Fall 9", case_9, 12910.981, 12909.145, 5);
}

#[test]
fn cone_through_a_cone() {
    table_case("Fall 10", case_10, 6570.458, 6595.948, 6);
}

#[test]
fn ball_in_a_cone() {
    table_case("Fall 11", case_11, 7130.890, 7136.143, 5);
}

/// T-C7, beide Mündungen, Querloch r 1,5.
#[test]
fn cross_hole_with_both_mouths() {
    for seam in SEAMS {
        for tool_seam in SEAMS {
            let s = cross_bolt(1.5, seam, tool_seam);
            let e = cut_edges(&s);
            // Die ganze Maßreihe nur bei gleicher Nahtlage (Laufzeit), sonst das mittlere Maß.
            for (d, round, bevel) in [
                (0.3, 2285.712, 2285.406),
                (0.5, 2284.484, 2283.729),
                (1.0, 2276.856, 2274.872),
            ]
            .into_iter()
            .filter(|(d, _, _)| *d == 0.5 || seam == tool_seam)
            {
                let label = format!("q 1,5, {d}, Nähte {seam}/{tool_seam}");
                check(&format!("Rundung {label}"), &s, &e, fillet(d), (round, 6));
                check(&format!("Fase {label}"), &s, &e, chamfer(d), (bevel, 6));
            }
        }
    }
}

/// T-C7 mit Querloch r 3. Rundung 1 scheitert auch in Fusion: Die Bahn liegt auf zwei gleich
/// dicken gekreuzten Zylindern (5 − 1 = 3 + 1).
#[test]
fn wide_cross_hole_with_both_mouths() {
    for (seam, tool_seam) in [(0.0, 0.0), (37.0, 0.0), (90.0, 37.0)] {
        let s = cross_bolt(3.0, seam, tool_seam);
        let e = cut_edges(&s);
        for (d, v) in [(0.3, 2084.846), (0.5, 2080.617)] {
            let label = format!("Rundung q 3, {d}, Nähte {seam}/{tool_seam}");
            check(&label, &s, &e, fillet(d), (v, 6));
        }
        for (d, v) in [(0.3, 2085.018), (0.5, 2081.943), (1.0, 2067.175)] {
            let label = format!("Fase q 3, {d}, Nähte {seam}/{tool_seam}");
            check(&label, &s, &e, chamfer(d), (v, 6));
        }
        assert!(round_all(&s, &e, fillet(1.0)).is_err());
    }
}

/// Querbohrung aus Etappe 1 (Welle Ø 20 × 40, Bohrung Ø 8), im Handtest abgelehnt.
#[test]
fn cross_hole_of_the_hand_test() {
    let hole = turned(
        &bar(4.0, -20.0, 20.0, 0.0),
        at(0.0, 0.0, 20.0) * DMat4::from_rotation_y(PI / 2.0),
    );
    let s = k()
        .boolean(&bar(10.0, 0.0, 40.0, 0.0), &hole, BoolOp::Difference)
        .unwrap();
    let label = "Querbohrung Ø 8";
    check(label, &s, &cut_edges(&s), fillet(1.0), (11559.015, 6));
}

/// T-C7, nur die Mündung bei +x.
#[test]
fn cross_hole_with_one_mouth() {
    for seam in SEAMS {
        let s = cross_bolt(1.5, seam, 37.0);
        let e: Vec<_> = cut_edges(&s)
            .into_iter()
            .filter(|&e| {
                let e = &s.edges[e];
                e.curve.point(0.5 * (e.t0 + e.t1)).x > 0.0
            })
            .collect();
        let label = format!("eine Mündung, Naht {seam}");
        check(&label, &s, &e, fillet(0.5), (2285.396, 5));
        // Ein Stück der geteilten Kante genügt: Fusion kennt die Teilung nicht.
        check(&label, &s, &e[..1], fillet(0.5), (2285.396, 5));
    }
}

/// T-C15: Rundung und Fase um die gekippte Bohrung bei jeder Lage der Naht.
#[test]
fn rim_of_a_tilted_hole() {
    for (alpha, round, bevel) in [
        (5.0, 70393.514, 70352.032),
        (15.0, 70341.543, 70302.893),
        (30.0, 70144.375, 70115.782),
    ] {
        for seam in SEAMS {
            let s = tilted_hole(alpha, seam);
            let e = top_edges(&s);
            let label = format!("{alpha}°, Naht {seam}");
            check(&format!("Rundung {label}"), &s, &e, fillet(2.0), (round, 8));
            check(&format!("Fase {label}"), &s, &e, chamfer(2.0), (bevel, 8));
        }
    }
}

#[test]
fn large_fillet_around_a_steep_hole() {
    for seam in SEAMS {
        let s = tilted_hole(45.0, seam);
        let e = top_edges(&s);
        let label = format!("Rundung 4, 45°, Naht {seam}");
        check(&label, &s, &e, fillet(4.0), (69513.420, 8));
    }
}

/// Derselbe Fall an anderer Stelle und gedreht im Raum.
#[test]
fn moved_bodies_round_the_same() {
    let m = at(137.0, -81.5, 42.25) * DMat4::from_rotation_x(0.7) * DMat4::from_rotation_z(1.1);
    let bolt = turned(&cross_bolt(1.5, 0.0, 37.0), m);
    let e = cut_edges(&bolt);
    check("Bolzen verschoben", &bolt, &e, fillet(0.5), (2284.484, 6));
    let cone = turned(&case_8(37.0, 90.0), m);
    let e = cut_edges(&cone);
    check("Fall 8 verschoben", &cone, &e, fillet(1.0), (12092.954, 5));
}

/// Die Naht des Bolzens wandert in kleinen Schritten durch alle Lagen: durch die Mündung, streifend
/// an ihrem Rand (17,4576°), nur noch durch die Berührkurve, streifend an ihr (26,3878°: die Kugel
/// liegt dort 2,0 neben der Mitte und 4,5 von der Achse) und frei daneben. Jede Lage gibt
/// denselben Körper. Einzige Ausnahme: Läuft die Naht 1e-4° neben der Berührkurve (8e-6 mm, enger
/// als die Freiformtoleranz 2e-5), darf statt dessen die Meldung zur Aussparung kommen.
#[test]
fn the_seam_may_run_anywhere() {
    let mut angles = vec![5.0, 12.0, 22.0, 30.0];
    for graze in [(1.5f64 / 5.0).asin(), (2.0f64 / 4.5).asin()] {
        for d in [1e-4, 1e-2] {
            angles.extend([graze.to_degrees() - d, graze.to_degrees() + d]);
        }
    }
    for seam in angles {
        let s = cross_bolt(1.5, seam, 0.0);
        let e = cut_edges(&s);
        let grazes_contact = (seam - (2.0f64 / 4.5).asin().to_degrees()).abs() < 2e-4;
        let b = match round_all(&s, &e, fillet(0.5)) {
            Ok(b) => b,
            Err(e) if grazes_contact && e.to_string().contains("Aussparung") => continue,
            Err(e) => panic!("Naht {seam}: {e}"),
        };
        validate(&b.solid).unwrap();
        let v = volume(&b.solid);
        assert!((v - 2284.4838).abs() < 1e-3, "Naht {seam}: {v}");
        assert_eq!(fusion_counts(&b.solid).0, 6, "Naht {seam}");
        assert!(planora_mesh::blend_volume_probe(&s, &b, 0.01).unwrap());
    }
}

/// Kreiskante zwischen zwei Drehflächen, deren Nähte verschieden liegen: Beide teilen sie. Die
/// Rundung bleibt eine analytische Fläche und der Körper derselbe wie mit gleichen Nähten.
#[test]
fn a_circle_split_by_two_seams_stays_analytic() {
    // Zylinder auf Kegel, gemeinsamer Kreis r 5 bei z 10.
    let pair = |seam: f64| {
        k().boolean(
            &bar(5.0, 0.0, 10.0, 0.0),
            &frustum(5.0, 10.0, 2.0, 14.0, seam),
            BoolOp::Union,
        )
        .unwrap()
    };
    for kind in [fillet(0.8), chamfer(0.8)] {
        let mut volumes = Vec::new();
        for seam in [0.0, 37.0, 180.0] {
            let s = pair(seam);
            let e = cut_edges(&s);
            eprintln!("Naht {seam}: {} Kantenstücke", e.len());
            let b = round_all(&s, &e, kind.clone()).unwrap();
            validate(&b.solid).unwrap();
            assert!(
                b.solid
                    .faces
                    .iter()
                    .all(|(_, f)| !matches!(f.surface, Surface::Nurbs(_)))
            );
            assert_eq!(fusion_counts(&b.solid).0, 5);
            assert_eq!(b.edges.len(), e.len());
            volumes.push(volume(&b.solid));
        }
        assert!(
            volumes.iter().all(|v| (v - volumes[0]).abs() < 1e-6),
            "{volumes:?}"
        );
    }
}

/// Radiengesetz und ungleiche Fase laufen über die Teilung hinweg, und jedes Stück der Kante
/// steht für die ganze.
#[test]
fn laws_and_sides_run_across_the_split() {
    let s = cross_bolt(1.5, 0.0, 37.0);
    let e: Vec<_> = cut_edges(&s)
        .into_iter()
        .filter(|&e| {
            let e = &s.edges[e];
            e.curve.point(0.5 * (e.t0 + e.t1)).x > 0.0
        })
        .collect();
    assert!(e.len() > 1, "die Naht des Bolzens teilt die Mündung");
    let hole = edge_uses(&s, e[0])
        .iter()
        .map(|u| u.face)
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder { radius, .. } if radius < 2.0))
        .unwrap();
    let mut volumes = Vec::new();
    for &edge in &e {
        for tangent_chain in [false, true] {
            let of = |kind: BlendKind| {
                let b = k()
                    .blend(
                        &s,
                        &BlendRequest {
                            edges: vec![BlendEdge {
                                edge,
                                first_face: Some(hole),
                            }],
                            kind,
                            tangent_chain,
                        },
                    )
                    .unwrap();
                validate(&b.solid).unwrap();
                assert_eq!(fusion_counts(&b.solid).0, 5);
                assert_eq!(b.edges.len(), e.len());
                volume(&b.solid)
            };
            let steady = of(BlendKind::VariableFillet {
                points: vec![(0.0, 0.5), (0.4, 0.5), (1.0, 0.5)],
            });
            assert!((steady - 2285.3984).abs() < 1e-3, "{steady}");
            let growing = of(BlendKind::VariableFillet {
                points: vec![(0.0, 0.4), (0.5, 0.6), (1.0, 0.4)],
            });
            assert!((growing - steady).abs() < 0.5, "{growing}");
            volumes.push(of(BlendKind::ChamferTwo {
                distance1: 0.3,
                distance2: 0.8,
            }));
        }
    }
    assert!(
        volumes.iter().all(|v| (v - volumes[0]).abs() < 1e-3),
        "{volumes:?}"
    );
}

/// Fall 12 (Kegel und Welle mit gemeinsamer Kugel): Fusion lehnt ab, wir mit eigener Meldung.
#[test]
fn crossing_ellipses_are_refused() {
    let cone = turned(
        &k().make_cone(50.0 / 3f64.sqrt(), 50.0).unwrap(),
        at(30.0, 0.0, 0.0) * DMat4::from_rotation_y(-PI / 2.0),
    );
    let s = k()
        .boolean(&bar(10.0, -20.0, 20.0, 0.0), &cone, BoolOp::Difference)
        .unwrap();
    let e = cut_edges(&s);
    for r in [1.0, 0.5] {
        let got = round_all(&s, &e, fillet(r)).map(|_| ());
        eprintln!("Fall 12, r {r}: {got:?}");
        assert!(got.is_err());
    }
}
