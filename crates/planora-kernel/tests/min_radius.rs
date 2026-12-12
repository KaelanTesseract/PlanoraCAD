//! Kleinster Krümmungsradius je Flächenart und scharfe Kanten (Krümmung, Task 2).

use planora_kernel::blend::chain::CHAIN_ANGLE;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::boolean::{Containment, face_geom, face_polys, point_in_face_at};
use planora_kernel::curvature::{
    Cancelled, MinRadius, MinRadiusHit, face_min_radius, min_radius, sharp_edges, spindle_torus,
};
use planora_kernel::curvature_bound::{BOUND_REL, nurbs_max_curvature_bounded};
use planora_kernel::primitives::make_torus;
use planora_kernel::topology::{HalfEdge, Loop};
use planora_kernel::*;
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use std::cell::Cell;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn never() -> bool {
    false
}

fn radius_of(s: &Solid) -> MinRadius {
    min_radius(s, &[], &never)
        .expect("not cancelled")
        .expect("curved body")
}

/// Radius des Ergebnisses; eine Spitze (`Sharp`) ist hier ein Fehler.
fn mm(r: &MinRadius) -> f64 {
    r.radius()
        .unwrap_or_else(|| panic!("radius expected, got {:?}", r.hit))
}

fn assert_radius(s: &Solid, want: f64, tol: f64) {
    let r = radius_of(s);
    let radius = mm(&r);
    assert!((radius - want).abs() <= tol, "radius {radius} != {want}");
    // Die Stelle liegt auf der gemeldeten Fläche.
    let f = &s.faces[r.face];
    let (u, v) = f.surface.project(r.point);
    assert!(
        (f.surface.point(u, v) - r.point).length() < 1e-6,
        "point {} not on face",
        r.point
    );
}

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap_or_else(|| panic!("no edge between {a} and {b}"))
}

/// Quader 20 mit einer Rundung r 2 an der Kante Deckel/Wand 1.
fn filleted_box() -> Solid {
    let s = k().make_box(DVec3::splat(20.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge: e,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 2.0 },
        tangent_chain: false,
    };
    k().blend(&s, &req).unwrap().solid
}

fn revolved(start: DVec2, segments: Vec<Segment>) -> Solid {
    let s = k()
        .revolve(&ProfileLoop { start, segments }, &Frame::WORLD)
        .unwrap();
    validate(&s).unwrap();
    s
}

/// Ring um die Achse: Kreis r 5 im Abstand `major`, über 7/4 des Kreises (π liegt innen).
fn ring(major: f64) -> Solid {
    let end = 1.25 * PI;
    let y = 5.0 * end.sin();
    revolved(
        DVec2::new(0.0, -5.0),
        vec![
            Segment::Line {
                to: DVec2::new(major, -5.0),
            },
            Segment::Arc {
                center: DVec2::new(major, 0.0),
                sweep: 1.75 * PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, y),
            },
        ],
    )
}

#[test]
fn filleted_box_reports_fillet_radius() {
    assert_radius(&filleted_box(), 2.0, 1e-9);
}

#[test]
fn torus_reports_minor_radius() {
    assert_radius(&ring(20.0), 5.0, 1e-9);
}

#[test]
fn torus_inner_equator_can_win() {
    // Zweite Hauptkrümmung am Innenäquator: 1/(R − r) = 1/3.
    assert_radius(&ring(8.0), 3.0, 1e-9);
}

#[test]
fn torus_face_without_inner_equator() {
    // D-Profil: äußere Halbkreishälfte um x = 8; der v-Bereich enthält π nicht.
    let s = revolved(
        DVec2::new(0.0, -5.0),
        vec![
            Segment::Line {
                to: DVec2::new(8.0, -5.0),
            },
            Segment::Arc {
                center: DVec2::new(8.0, 0.0),
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 5.0),
            },
        ],
    );
    assert_radius(&s, 5.0, 1e-9);
}

#[test]
fn cone_frustum_uses_the_small_end() {
    let s = revolved(
        DVec2::new(0.0, 0.0),
        vec![
            Segment::Line {
                to: DVec2::new(10.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(4.0, 12.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 12.0),
            },
        ],
    );
    assert_radius(&s, 4.0 * 1.25f64.sqrt(), 1e-6);
    // Die Stelle liegt am kleinen Ende.
    assert!((radius_of(&s).point.z - 12.0).abs() < 1e-6);
}

#[test]
fn pointed_cone_reports_sharp() {
    // Die Spitze hat keinen Krümmungsradius: Sie wird wie eine scharfe Kante gemeldet, nicht als 0.
    let s = k().make_cone(3.0, 6.0).unwrap();
    let r = radius_of(&s);
    assert_eq!(r.hit, MinRadiusHit::Sharp, "{r:?}");
    assert_eq!(r.radius(), None);
    assert!(
        (r.point - DVec3::new(0.0, 0.0, 6.0)).length() < 1e-6,
        "{}",
        r.point
    );
}

#[test]
fn sharp_apex_does_not_win_against_a_real_radius() {
    // Kegel mit Spitze und gerundetem Fuß: Der kleinste echte Radius gewinnt, die Spitze nicht.
    let s = revolved(
        DVec2::new(0.0, 0.0),
        vec![
            Segment::Line {
                to: DVec2::new(8.0, 0.0),
            },
            Segment::Arc {
                center: DVec2::new(8.0, 1.0),
                sweep: 0.5 * PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    );
    // Rundung am Fuß: Torus mit Rohrradius 1.
    assert_radius(&s, 1.0, 1e-9);
    // Einzeln gefragt meldet die Kegelfläche ihre Spitze.
    let cone = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .map(|(id, _)| id)
        .expect("cone face");
    let apex = face_min_radius(&s, cone, &[], &never).unwrap().unwrap();
    assert_eq!(apex.hit, MinRadiusHit::Sharp);
}

/// Torusband um die z-Achse: Profilbogen um `(major, 0)` mit Radius `minor` über
/// `v ∈ [v0, v1]`, oben und unten waagerecht zur Achse geschlossen.
fn torus_band(major: f64, minor: f64, v0: f64, v1: f64) -> Solid {
    let at = |v: f64| DVec2::new(major + minor * v.cos(), minor * v.sin());
    let (a, b) = (at(v0), at(v1));
    revolved(
        DVec2::new(0.0, a.y),
        vec![
            Segment::Line { to: a },
            Segment::Arc {
                center: DVec2::new(major, 0.0),
                sweep: v1 - v0,
            },
            Segment::Line {
                to: DVec2::new(0.0, b.y),
            },
        ],
    )
}

#[test]
fn spindle_torus_does_not_divide_by_zero() {
    assert!(spindle_torus(2.0, 3.0));
    assert!(spindle_torus(3.0, 3.0));
    assert!(!spindle_torus(10.0, 2.0));
    // Spindeltorus (major 2 < minor 3), nur das äußere Band v ∈ [−1, 1]: Dort ist
    // `major + minor·cos v ≥ 2 + 3·cos 1 > 0`, die Rohrkrümmung 1/3 gewinnt.
    let s = torus_band(2.0, 3.0, -1.0, 1.0);
    let torus = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
        .map(|(id, _)| id)
        .expect("torus face");
    let r = face_min_radius(&s, torus, &[], &never)
        .unwrap()
        .expect("curved face");
    let radius = mm(&r);
    assert!(radius.is_finite(), "{radius}");
    assert!((radius - 3.0).abs() <= 1e-9, "{radius}");
}

/// Volltorus um die z-Achse ([`make_torus`]), davon der Teil `x > cut`:
/// abgezogen wird ein Quader, der alles mit `x < cut` umfasst. Liefert den Körper und seine
/// Torusfläche; die Begrenzung steckt nur in den Kanten, `patch` bleibt der ganze Torus.
fn torus_cut_at_x(major: f64, minor: f64, cut: f64) -> (Solid, Id<Face>) {
    let torus = make_torus(major, minor);
    let big = 4.0 * (major + minor);
    let b = k().make_box(DVec3::new(big, 2.0 * big, 2.0 * big)).unwrap();
    let b = k()
        .transform(
            &b,
            &DMat4::from_translation(DVec3::new(cut - big, -big, -big)),
        )
        .unwrap();
    let s = k().boolean(&torus, &b, BoolOp::Difference).unwrap();
    validate(&s).unwrap();
    let tori: Vec<Id<Face>> = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(tori.len(), 1, "one torus face expected");
    (s, tori[0])
}

/// Die gemeldete Stelle liegt auf der beschnittenen Fläche (innen oder auf dem Rand).
fn assert_on_trimmed_face(s: &Solid, face: Id<Face>, r: &MinRadius) {
    assert_eq!(r.face, face);
    let g = face_geom(s, face);
    let polys = face_polys(&g);
    let uv = g.surface.project(r.point);
    let p = g.surface.point(uv.0, uv.1);
    assert!(
        (p - r.point).length() < 1e-6,
        "point {} off the surface",
        r.point
    );
    let c = point_in_face_at(&g, &polys, r.point, uv, &Tolerance::default());
    assert_ne!(
        c,
        Containment::Outside,
        "point {} outside the face",
        r.point
    );
}

#[test]
fn trimmed_torus_band_ignores_the_inner_equator() {
    // Torus R 10, r 2; Fläche ist der Teil x > 5. Kleinster Radius des verbliebenen Teils:
    // Rohrradius r = 2 (Hauptkrümmung 1/r). Die zweite Hauptkrümmung |cos v/(R + r·cos v)| ist
    // überall höchstens 1/(R − r) = 1/8, also gewinnt r = 2; ein Radius aus dem Innenäquator
    // (8) darf nicht gemeldet werden.
    let (s, face) = torus_cut_at_x(10.0, 2.0, 5.0);
    let r = face_min_radius(&s, face, &[], &never).unwrap().unwrap();
    assert!((mm(&r) - 2.0).abs() <= 1e-9, "{r:?}");
    assert_on_trimmed_face(&s, face, &r);
}

#[test]
fn trimmed_torus_without_inner_equator_uses_the_edges() {
    // Torus R 3, r 2 (Innenäquator: Radius R − r = 1 < r). Der Teil x > 2 enthält den
    // Innenäquator nicht (dort ist der Achsabstand 1 < 2): Auf ihm gilt cos v > −1/2, also
    // |cos v/(R + r·cos v)| < 1/4, und der Rohrradius 2 gewinnt. Aus `patch` (ganzer Torus)
    // käme fälschlich 1.
    let (s, face) = torus_cut_at_x(3.0, 2.0, 2.0);
    let r = face_min_radius(&s, face, &[], &never).unwrap().unwrap();
    assert!((mm(&r) - 2.0).abs() <= 1e-9, "{r:?}");
    assert_on_trimmed_face(&s, face, &r);
}

#[test]
fn cylinder_hole_counts_like_convex() {
    let b = k().make_box(DVec3::splat(20.0)).unwrap();
    let c = k().make_cylinder(3.0, 40.0).unwrap();
    let c = k()
        .transform(&c, &DMat4::from_translation(DVec3::new(10.0, 10.0, -10.0)))
        .unwrap();
    let s = k().boolean(&b, &c, BoolOp::Difference).unwrap();
    assert_radius(&s, 3.0, 1e-9);
}

#[test]
fn planes_only_is_none() {
    let s = k().make_box(DVec3::splat(20.0)).unwrap();
    assert_eq!(min_radius(&s, &[], &never), Ok(None));
}

/// Gleichmäßige geklemmte Knoten für Grad 3 und `n` Kontrollpunkte.
fn clamped_knots(n: usize) -> Vec<f64> {
    let inner = n - 4;
    let mut k = vec![0.0; 4];
    k.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
    k.extend([1.0; 4]);
    k
}

/// Greville-Stellen der Knoten (Grad 3): Kontrollpunkte dort machen `x(u)` linear.
fn greville(knots: &[f64], n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0)
        .collect()
}

/// Bikubische Fläche 10 × 10 über `[0, 1]²` mit flacher Beule um `u ≈ 0,22` (Träger
/// `u ∈ [0,0625, 0,375]`) und steiler Beule um `u = 0,75` (Träger `u ∈ [0,625, 0,875]`), beide
/// in der Mitte von v. Die flache Beule besteht aus je zwei benachbarten Kontrollpunkten in u und
/// v: Ihr Krümmungsmaximum liegt mitten in einem Knotenintervall und ist dort glatt (an einem
/// Knoten hätte die Krümmung eine Spitze, die ein Raster nur auf etwa 1 % trifft).
fn bump_surface() -> Surface {
    let (nu, nv) = (19, 8);
    let (ku, kv) = (clamped_knots(nu), clamped_knots(nv));
    let (gu, gv) = (greville(&ku, nu), greville(&kv, nv));
    let mut control = Vec::new();
    for (i, x) in gu.iter().enumerate() {
        for (j, y) in gv.iter().enumerate() {
            let z = match (i, j) {
                (4 | 5, 3 | 4) => 1.0,
                (13, 3 | 4) => 6.0,
                _ => 0.0,
            };
            control.push(DVec3::new(10.0 * x, 10.0 * y, z));
        }
    }
    let ns = NurbsSurface::new(3, 3, ku, kv, nu, nv, control, vec![1.0; nu * nv]).unwrap();
    Surface::nurbs(ns, false, false).unwrap()
}

/// Einzelne NURBS-Fläche, beschnitten auf `u ∈ [0, 0,5]` (x ∈ [0, 5]), `v ∈ [0, 1]`; der Rand
/// besteht aus vier Strecken in der Ebene z = 0.
fn trimmed_bump() -> (Solid, Id<Face>) {
    rect_face(bump_surface(), 5.0, 10.0)
}

/// Einzelne Fläche `surface` mit dem Rechteck `[0, x1] × [0, y1]` in der Ebene z = 0 als Rand
/// (die Fläche muss dort in z = 0 liegen).
fn rect_face(surface: Surface, x1: f64, y1: f64) -> (Solid, Id<Face>) {
    let mut s = Solid::new();
    let corners = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(x1, 0.0, 0.0),
        DVec3::new(x1, y1, 0.0),
        DVec3::new(0.0, y1, 0.0),
    ];
    let vs: Vec<_> = corners.iter().map(|&p| s.add_vertex(p)).collect();
    let half_edges = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let edge = s.add_edge(
                Curve::Line {
                    origin: a,
                    dir: (b - a).normalize(),
                },
                0.0,
                (b - a).length(),
                vs[i],
                vs[(i + 1) % 4],
            );
            HalfEdge {
                edge,
                forward: true,
            }
        })
        .collect();
    let f = s.add_face(Face {
        surface,
        same_sense: true,
        outer: Loop { half_edges },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s.seal();
    (s, f)
}

/// Größtes `max|k|` über `n × n` Rasterpunkte (Zellmitten) in `[u0, u1] × [v0, v1]`.
fn fine_max_k(surface: &Surface, (u0, u1, v0, v1): (f64, f64, f64, f64), n: usize) -> f64 {
    let mut best = 0.0f64;
    for i in 0..n {
        for j in 0..n {
            let u = u0 + (u1 - u0) * (i as f64 + 0.5) / n as f64;
            let v = v0 + (v1 - v0) * (j as f64 + 0.5) / n as f64;
            let c = surface.curvature(u, v);
            if c.is_finite() {
                best = best.max(c.max_abs());
            }
        }
    }
    best
}

#[test]
fn trimmed_nurbs_ignores_curvature_outside_the_face() {
    let (s, f) = trimmed_bump();
    let surface = &s.faces[f].surface;
    // Die Rasterpunkte liegen innerhalb der Schleife.
    let g = face_geom(&s, f);
    let polys = face_polys(&g);
    for (u, v) in [(0.01, 0.01), (0.49, 0.99), (0.25, 0.5)] {
        let p = surface.point(u, v);
        let c = point_in_face_at(&g, &polys, p, (u, v), &Tolerance::default());
        assert_ne!(c, Containment::Outside, "({u}, {v})");
    }
    let inside = 1.0 / fine_max_k(surface, (0.0, 0.5, 0.0, 1.0), 400);
    let whole = 1.0 / fine_max_k(surface, (0.0, 1.0, 0.0, 1.0), 400);
    let r = face_min_radius(&s, f, &[], &never)
        .unwrap()
        .expect("curved face");
    assert!(
        mm(&r) <= inside * (1.0 + 1e-9) && mm(&r) >= 0.999 * inside,
        "radius {} vs fine {inside} at {} uv {:?}",
        mm(&r),
        r.point,
        surface.project(r.point)
    );
    assert!(mm(&r) > 2.0 * whole, "radius {} vs whole {whole}", mm(&r));
    // Das Maximum liegt im Inneren (flache Beule), nicht am Rand.
    assert!(r.point.x > 0.5 && r.point.x < 4.5, "{}", r.point);
}

#[test]
fn cancel_returns_cancelled() {
    let (s, f) = trimmed_bump();
    assert_eq!(min_radius(&s, &[], &|| true), Err(Cancelled));
    assert_eq!(face_min_radius(&s, f, &[], &|| true), Err(Cancelled));
}

#[test]
fn cancel_inside_the_bound_search_stops_at_once() {
    // Die Rastersuche fragt höchstens 64 + 96 Mal; die Schrankensuche der schmalen Spitze braucht
    // Tausende Teilrechtecke und fragt je Teilrechteck. Der Abbruch beim 300. Mal fällt also in
    // die Schrankensuche und wirkt sofort.
    let (s, f) = rect_face(narrow_peak_surface(), 10.0, 10.0);
    let asked = Cell::new(0);
    let cancel = || {
        asked.set(asked.get() + 1);
        asked.get() >= 300
    };
    assert_eq!(face_min_radius(&s, f, &[], &cancel), Err(Cancelled));
    assert_eq!(asked.get(), 300);
}

#[test]
fn seeds_are_used_for_nurbs() {
    // Ein Netz-Startwert an der Spitze der flachen Beule: das Ergebnis wird nicht schlechter.
    let (s, f) = trimmed_bump();
    let plain = face_min_radius(&s, f, &[], &never).unwrap().unwrap();
    let seeded = face_min_radius(&s, f, &[DVec2::new(0.25, 0.5)], &never)
        .unwrap()
        .unwrap();
    assert!(mm(&seeded) <= mm(&plain) * (1.0 + 1e-9));
    let by_face = min_radius(&s, &[(f, vec![DVec2::new(0.25, 0.5)])], &never)
        .unwrap()
        .unwrap();
    assert_eq!(by_face, seeded);
}

/// Innenknoten in u der schmalen Spitze: dicht gehäuft zwischen den Rasterstellen 31/63 ≈ 0,49206
/// und 32/63 ≈ 0,50794 des 64er-Rasters, außerdem neben den Prüfstellen der Mustersuche, die von
/// diesen Rasterstellen aus mit halbierten Schritten tastet (0,49603 und 0,5).
const PEAK_KNOTS: [f64; 4] = [0.4970, 0.4975, 0.4980, 0.4985];

/// Bikubische Fläche 8 × 8 über `[0, 10]²` mit schmaler Spitze der Krümmung: In u ist der
/// Querschnitt ein Dach aus zwei Geraden (Kontrollpunkte 0–3 und 4–7 je auf einer Geraden, die
/// äußeren Knotenintervalle also gerade), das nur zwischen den gehäuften Knoten [`PEAK_KNOTS`]
/// rund wird; die Firsthöhe wächst in v zur Mitte hin. Die ganze Krümmung des Firsts liegt damit
/// in einem Streifen von 0,0015 in u, schmaler als ein Rasterfeld (1/63), und zwischen zwei
/// Rasterpunkten. Am Rand liegt die Fläche in z = 0.
fn narrow_peak_surface() -> Surface {
    let n = 8;
    let mut ku = vec![0.0; 4];
    ku.extend(PEAK_KNOTS);
    ku.extend([1.0; 4]);
    let kv = clamped_knots(n);
    let (gu, gv) = (greville(&ku, n), greville(&kv, n));
    let h = 3.0;
    let amp = [0.0, 0.4, 0.9, 1.0, 1.0, 0.9, 0.4, 0.0];
    let mut control = Vec::new();
    for (i, x) in gu.iter().enumerate() {
        let tent = if i <= 3 {
            h * x / gu[3]
        } else {
            h * (1.0 - x) / (1.0 - gu[4])
        };
        for (j, y) in gv.iter().enumerate() {
            control.push(DVec3::new(10.0 * x, 10.0 * y, tent * amp[j]));
        }
    }
    let ns = NurbsSurface::new(3, 3, ku, kv, n, n, control, vec![1.0; n * n]).unwrap();
    Surface::nurbs(ns, false, false).unwrap()
}

/// Größtes `max|k|` über `[u0, u1] × [v0, v1]` mit `n × n` Abtastpunkten (Ränder eingeschlossen);
/// liefert den Wert und die Stelle.
fn sample_max_k(
    surface: &Surface,
    (u0, u1, v0, v1): (f64, f64, f64, f64),
    n: usize,
) -> (f64, f64, f64) {
    let mut best = (0.0f64, u0, v0);
    for i in 0..n {
        for j in 0..n {
            let u = u0 + (u1 - u0) * i as f64 / (n - 1) as f64;
            let v = v0 + (v1 - v0) * j as f64 / (n - 1) as f64;
            let c = surface.curvature(u, v);
            if c.is_finite() && c.max_abs() > best.0 {
                best = (c.max_abs(), u, v);
            }
        }
    }
    best
}

/// Sollwert der größten Krümmung der Fläche [`narrow_peak_surface`]. Eine volle Abtastung
/// 4096 × 4096 (16,7 Mio. Auswertungen) braucht im Debug-Test Minuten; darum: grobes Raster
/// 256 × 256 über die ganze Fläche (belegt, dass die Spitze im Firststreifen liegt), dann im
/// Streifen `u ∈ [0,4965, 0,4990]` (enthält alle gehäuften Knoten) 400 × 400 Punkte, in u also
/// etwa 40-mal dichter als die 4096er Teilung, danach dreimal ein Fenster von ± 2
/// Abtastschritten um den besten Punkt mit 60 × 60 Punkten.
fn narrow_peak_truth(surface: &Surface) -> f64 {
    let coarse = sample_max_k(surface, (0.0, 1.0, 0.0, 1.0), 256);
    let mut best = sample_max_k(surface, (0.4965, 0.4990, 0.0, 1.0), 400);
    assert!(best.0 >= coarse.0, "peak {} vs coarse {}", best.0, coarse.0);
    let (mut du, mut dv) = (0.0025 / 399.0, 1.0 / 399.0);
    for _ in 0..3 {
        let w = (
            (best.1 - 2.0 * du).max(0.0),
            (best.1 + 2.0 * du).min(1.0),
            (best.2 - 2.0 * dv).max(0.0),
            (best.2 + 2.0 * dv).min(1.0),
        );
        let next = sample_max_k(surface, w, 60);
        if next.0 > best.0 {
            best = next;
        }
        (du, dv) = ((w.1 - w.0) / 59.0, (w.3 - w.2) / 59.0);
    }
    best.0
}

#[test]
fn narrow_curvature_peak_between_grid_points_is_found_within_one_percent() {
    let (s, f) = rect_face(narrow_peak_surface(), 10.0, 10.0);
    let truth = 1.0 / narrow_peak_truth(&s.faces[f].surface);
    let r = face_min_radius(&s, f, &[], &never)
        .unwrap()
        .expect("curved face");
    let reported = mm(&r);
    assert!(
        (reported - truth) / truth <= 0.01 && reported >= truth * 0.99,
        "radius {reported} vs truth {truth}"
    );
}

#[test]
fn bound_brackets_the_true_radius() {
    let (s, f) = rect_face(narrow_peak_surface(), 10.0, 10.0);
    let truth_k = narrow_peak_truth(&s.faces[f].surface);
    let b = nurbs_max_curvature_bounded(&face_geom(&s, f), BOUND_REL, &never)
        .unwrap()
        .expect("curved face");
    // `value` ist ein echter Flächenwert; der Sollwert ist eine (sehr feine) Abtastung und kann
    // nur um ihren eigenen Abtastfehler darunter liegen (1e-6 relativ).
    assert!(
        b.value <= truth_k * (1.0 + 1e-6) && truth_k <= b.upper,
        "{b:?} vs truth {truth_k}"
    );
    assert!(b.upper <= b.value * 1.01, "{b:?}");
    // Die Stelle liegt im Firststreifen.
    assert!(b.at.0 > PEAK_KNOTS[0] && b.at.0 < PEAK_KNOTS[3], "{b:?}");
}

/// Kugel r um den Ursprung, deren Fläche eine rationale NURBS-Drehfläche ist (Pole auf der
/// z-Achse, wie `planora-app/tests/zebra_view.rs`).
fn nurbs_sphere_solid(r: f64) -> (Solid, Id<Face>) {
    let mut solid = k().make_sphere(r).unwrap();
    let half = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, -r),
        DVec3::new(r, 0.0, 0.0),
        0.0,
        PI,
    )
    .unwrap();
    let ns = NurbsSurface::revolve(&half, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    let ((u0, u1), (v0, v1)) = ns.domain();
    let surface = Surface::nurbs(ns, true, false).unwrap();
    let (id, f) = solid.faces.iter().next().unwrap();
    let p = DVec3::new(r * 0.6, r * 0.8, 0.0);
    let (ou, ov) = f.surface.project(p);
    let outward = f.surface.normal(ou, ov) * if f.same_sense { 1.0 } else { -1.0 };
    let (nu, nv) = surface.project(p);
    let same_sense = surface.normal(nu, nv).dot(outward) > 0.0;
    let f = &mut solid.faces[id];
    f.surface = surface;
    f.same_sense = same_sense;
    f.patch = Some(UvRect { u0, u1, v0, v1 });
    (solid, id)
}

#[test]
fn weighted_nurbs_sphere_bound_is_tight() {
    let (s, f) = nurbs_sphere_solid(5.0);
    let r = face_min_radius(&s, f, &[], &never)
        .unwrap()
        .expect("curved face");
    assert!((mm(&r) - 5.0).abs() <= 0.05, "radius {}", mm(&r));
    let b = nurbs_max_curvature_bounded(&face_geom(&s, f), BOUND_REL, &never)
        .unwrap()
        .expect("curved face");
    // Nahe den Polen ist die ausgewertete Krümmung um Rundung (~1e-7 relativ) zu groß.
    assert!(b.value <= 0.2 * (1.0 + 1e-6) && 0.2 <= b.upper, "{b:?}");
    assert!(b.upper <= b.value * 1.01, "{b:?}");
}

#[test]
fn sharp_edges_of_box_and_filleted_box() {
    let b = k().make_box(DVec3::splat(20.0)).unwrap();
    let all: Vec<Id<Edge>> = b.edges.iter().map(|(id, _)| id).collect();
    assert_eq!(all.len(), 12);
    assert_eq!(sharp_edges(&b, &|| false).unwrap(), all);
    // Abbruch: sofort und nach der dritten Kante.
    assert_eq!(sharp_edges(&b, &|| true), Err(Cancelled));
    let asked = std::cell::Cell::new(0);
    let after_three = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    assert_eq!(sharp_edges(&b, &after_three), Err(Cancelled));
    assert_eq!(asked.get(), 4, "cancel is asked once per edge");

    let s = filleted_box();
    let tangent: Vec<Id<Edge>> = s
        .edges
        .iter()
        .filter(|(id, e)| {
            matches!(e.curve, Curve::Line { .. })
                && edge_uses(&s, *id)
                    .iter()
                    .any(|u| matches!(s.faces[u.face].surface, Surface::Cylinder { .. }))
        })
        .map(|(id, _)| id)
        .collect();
    assert_eq!(tangent.len(), 2);
    let want: Vec<Id<Edge>> = s
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !tangent.contains(id))
        .collect();
    let got = sharp_edges(&s, &|| false).unwrap();
    assert_eq!(got, want);
    assert!(got.windows(2).all(|w| w[0] < w[1]), "ascending");
}

/// Profil mit Knick `deg` Grad bei (10, 0), extrudiert; dazu die Knickkante.
fn kinked(deg: f64) -> (Solid, Id<Edge>) {
    let a = deg.to_radians();
    let pts = [
        DVec2::new(0.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(10.0 + 10.0 * a.cos(), 10.0 * a.sin()),
        DVec2::new(20.0, 10.0),
        DVec2::new(0.0, 10.0),
    ];
    let profile = Profile {
        outer: ProfileLoop::polygon(&pts).unwrap(),
        holes: vec![],
    };
    let s = k().extrude(&profile, &Frame::WORLD, 5.0).unwrap();
    let kink = s
        .edges
        .iter()
        .find(|(_, e)| {
            let p = e.curve.point(0.5 * (e.t0 + e.t1));
            (p - DVec3::new(10.0, 0.0, 2.5)).length() < 1e-9
        })
        .map(|(id, _)| id)
        .expect("kink edge");
    (s, kink)
}

#[test]
fn sharp_edge_threshold_is_chain_angle() {
    assert!(0.4f64.to_radians() < CHAIN_ANGLE && 0.6f64.to_radians() > CHAIN_ANGLE);
    let (s, e) = kinked(0.4);
    assert!(
        !sharp_edges(&s, &|| false).unwrap().contains(&e),
        "0.4° kink is not sharp"
    );
    let (s, e) = kinked(0.6);
    assert!(
        sharp_edges(&s, &|| false).unwrap().contains(&e),
        "0.6° kink is sharp"
    );

    // Naht des Zylindermantels: nie scharf; die beiden Kreiskanten schon.
    let c = k().make_cylinder(5.0, 10.0).unwrap();
    let seams: Vec<Id<Edge>> = c
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| {
            let u = edge_uses(&c, id);
            u.len() == 2 && u[0].face == u[1].face
        })
        .collect();
    assert!(!seams.is_empty());
    let sharp = sharp_edges(&c, &|| false).unwrap();
    assert!(seams.iter().all(|e| !sharp.contains(e)));
    assert_eq!(sharp.len(), c.edges.len() - seams.len());
}
