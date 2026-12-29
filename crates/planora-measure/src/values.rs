//! Einzelwerte eines Elements: Längen, Flächen, Randlängen, Radien, Kreise, Netzfläche.
//!
//! Alles wird auf der echten Geometrie gerechnet, nicht auf dem Netz (Spec §8.3):
//! - Länge: Formel für Gerade und Kreis, sonst Gauß-Legendre je Knotenabschnitt, bis sich der
//!   Wert um weniger als 1e-12 (relativ) ändert.
//! - Fläche einer ebenen Fläche: Greenscher Satz über die echten Randkurven.
//! - Fläche einer gekrümmten Fläche: `∬ |Sᵤ × Sᵥ| du dv` über das beschnittene Parametergebiet.
//!   Die Randpolygone im Parameterraum werden immer feiner abgetastet und mit dem
//!   Romberg-Verfahren (Sehnenfehler ∝ h²) zur Grenze extrapoliert, bis sich der Wert um weniger
//!   als 1e-11 (relativ) ändert.

use crate::elliptic::{around, cuts};
use crate::recognize::{nurbs_arc, nurbs_circle, nurbs_cylinder};
use crate::region::{SEAM_TOL, chain, triangulate_with};
use crate::rings::align_holes;
use planora_kernel::boolean::{FaceGeom, Seg, face_geom, points_to_uv, points_to_uv_indexed};
use planora_kernel::{
    Curve, Edge, Face, FaceTag, Id, NurbsSurfaceData, Solid, Surface, nurbs_divisions,
};
use planora_math::quadrature::{MAX_POINTS, QuadratureError, gauss_legendre};
use planora_math::{DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_mesh::Mesh;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Kreis (oder Kreisbogen) im Raum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: DVec3,
    pub axis: DVec3,
    pub radius: f64,
    /// Voller Kreis (sonst Bogen).
    pub full: bool,
}

// ---------------------------------------------------------------------------------------------
// Gauß-Legendre
// ---------------------------------------------------------------------------------------------

/// Gauß-Legendre-Regel auf [0, 1] (Gewichte summieren zu 1), abgeleitet aus der gemeinsamen Regel
/// von `planora_math::quadrature`; Knoten aufsteigend.
pub(crate) struct Rule {
    pub(crate) x: Vec<f64>,
    pub(crate) w: Vec<f64>,
}

/// Die Regel mit `n` Punkten (1 bis 64); eine andere Zahl ist ein Fehler, nie eine stille andere
/// Ordnung. Die Rufer haben feste Ordnungen und geben bei `Err` NaN („nicht messbar“) zurück.
pub(crate) fn rule(n: usize) -> Result<&'static Rule, QuadratureError> {
    static RULES: [OnceLock<Rule>; MAX_POINTS] = [const { OnceLock::new() }; MAX_POINTS];
    let base = gauss_legendre(n)?;
    Ok(RULES[n - 1].get_or_init(|| Rule {
        x: base.nodes().iter().map(|t| 0.5 * (1.0 + t)).collect(),
        w: base.weights().iter().map(|w| 0.5 * w).collect(),
    }))
}

/// Höchste Zahl der Abschnitte der adaptiven Integration.
pub(crate) const MAX_PANELS: usize = 1 << 14;

/// Gauß-Legendre (8 Punkte) über `panels` gleiche Abschnitte; liefert Wert und Integral von |f|.
fn gauss(f: &dyn Fn(f64) -> f64, a: f64, b: f64, panels: usize) -> (f64, f64) {
    let Ok(r) = rule(8) else {
        return (f64::NAN, f64::NAN);
    };
    let h = (b - a) / panels as f64;
    let (mut sum, mut abs) = (0.0, 0.0);
    for p in 0..panels {
        let lo = a + h * p as f64;
        for (x, w) in r.x.iter().zip(&r.w) {
            let y = f(lo + h * x) * w;
            sum += y;
            abs += y.abs();
        }
    }
    (sum * h, abs * h)
}

/// Integral über `[a, b]`, die Abschnitte verdoppeln sich, bis sich der Wert um weniger als
/// 1e-12 (relativ zu ∫|f|) ändert.
fn integrate(f: &dyn Fn(f64) -> f64, a: f64, b: f64, panels0: usize) -> f64 {
    if a == b {
        return 0.0;
    }
    let mut n = panels0.max(1);
    let (mut prev, _) = gauss(f, a, b, n);
    loop {
        n *= 2;
        let (cur, abs) = gauss(f, a, b, n);
        if (cur - prev).abs() <= 1e-12 * abs || n >= MAX_PANELS || !cur.is_finite() {
            return cur;
        }
        prev = cur;
    }
}

/// Teilintervalle von `[lo, hi]`, an deren Grenzen die Kurve nicht glatt sein muss (innere
/// Knoten einer Freiformkurve) samt Startzahl der Abschnitte.
pub(crate) fn pieces(curve: &Curve, lo: f64, hi: f64) -> Vec<(f64, f64, usize)> {
    match curve {
        Curve::Nurbs(c) => {
            let (d0, d1) = c.domain();
            let eps = 1e-12 * (d1 - d0).abs().max(1.0);
            if lo >= d0 - eps && hi <= d1 + eps {
                let mut cuts = vec![lo];
                cuts.extend(
                    c.knots()
                        .knots()
                        .iter()
                        .copied()
                        .filter(|k| *k > lo + eps && *k < hi - eps),
                );
                cuts.push(hi);
                cuts.dedup_by(|b, a| (*b - *a).abs() <= eps);
                return cuts.windows(2).map(|w| (w[0], w[1], 2)).collect();
            }
            vec![(lo, hi, nurbs_divisions(c, lo, hi, 0.2))]
        }
        Curve::Line { .. } => vec![(lo, hi, 2)],
        _ => vec![(lo, hi, 4)],
    }
}

/// `∫ g(t) dt` von `t0` nach `t1` (Vorzeichen wechselt mit der Richtung), knotenweise adaptiv.
fn line_integral(curve: &Curve, t0: f64, t1: f64, g: &dyn Fn(f64) -> f64) -> f64 {
    let (lo, hi, sign) = if t0 <= t1 {
        (t0, t1, 1.0)
    } else {
        (t1, t0, -1.0)
    };
    sign * pieces(curve, lo, hi)
        .into_iter()
        .map(|(a, b, n)| integrate(g, a, b, n))
        .sum::<f64>()
}

// ---------------------------------------------------------------------------------------------
// Längen
// ---------------------------------------------------------------------------------------------

/// Länge der Kurve von `t0` bis `t1` (die Richtung ist gleichgültig).
pub fn curve_length(curve: &Curve, t0: f64, t1: f64) -> f64 {
    match curve {
        Curve::Line { dir, .. } => (t1 - t0).abs() * dir.length(),
        Curve::Circle { radius, .. } => (t1 - t0).abs() * radius.abs(),
        _ => line_integral(curve, t0, t1, &|t| curve.tangent(t).length()).abs(),
    }
}

/// Länge der Kante; NaN, wenn sie nicht zum Körper gehört.
pub fn edge_length(solid: &Solid, edge: Id<Edge>) -> f64 {
    let Some(e) = solid.edges.get(edge) else {
        return f64::NAN;
    };
    curve_length(&e.curve, e.t0, e.t1)
}

/// Gesamte Randlänge einer Fläche (alle Ränder). Kanten, die in der Fläche zweimal vorkommen
/// (Nähte), sind keine Ränder und zählen nicht.
pub fn loop_length(solid: &Solid, face: Id<Face>) -> f64 {
    let Some(f) = solid.faces.get(face) else {
        return f64::NAN;
    };
    // Reihenfolge der Halbkanten: äußere Schleife, dann die inneren (feste Summationsreihenfolge,
    // damit das Ergebnis von Lauf zu Lauf bitgleich bleibt). Die Zählung dient nur zum
    // Entdoppeln nach `he.edge`, ihre Reihenfolge geht nie in die Summe ein.
    let edges: Vec<Id<Edge>> = std::iter::once(&f.outer)
        .chain(f.inner.iter())
        .flat_map(|l| l.half_edges.iter())
        .map(|he| he.edge)
        .collect();
    let mut count: HashMap<Id<Edge>, usize> = HashMap::new();
    for e in &edges {
        *count.entry(*e).or_default() += 1;
    }
    edges
        .iter()
        .filter(|e| count[*e] == 1)
        .map(|e| edge_length(solid, *e))
        .sum()
}

/// Fläche eines ebenen Skizzenprofils (Schleifen wie in [`crate::Element::Profile`]: zuerst der
/// äußere Rand, dann die Löcher) in der Ebene `frame`: Greenscher Satz je Schleife über die
/// echten Kurven, äußere minus Löcher, unabhängig vom Umlaufsinn der Schleifen.
///
/// Die Stücke einer Schleife werden aneinandergereiht (auch das erste darf rückwärts stehen,
/// siehe [`chain`]); Lücken bis [`SEAM_TOL`] zwischen aufeinanderfolgenden Stücken (etwa nach
/// einem weggefallenen winzigen Stück) schließt eine Strecke. Liegen die Randkurven nicht in der
/// Ebene (siehe [`profile_is_planar`]), gibt es keine Fläche: `NaN`.
pub fn profile_area(loops: &[Vec<(Curve, f64, f64)>], frame: &Frame) -> f64 {
    if !profile_is_planar(loops, frame) {
        return f64::NAN;
    }
    // Greens Integrand ½ (p − o) × p′ · z; auf einer Strecke a → b genau ½ (a − o) × (b − a) · z.
    let ring = |lp: &Vec<(Curve, f64, f64)>| {
        let pieces = chain(lp);
        let n = pieces.len();
        let mut sum = 0.0;
        for (i, (curve, t0, t1)) in pieces.iter().enumerate() {
            sum += line_integral(curve, *t0, *t1, &|t| {
                0.5 * (curve.point(t) - frame.origin)
                    .cross(curve.tangent(t))
                    .dot(frame.z)
            });
            let (next, s0, _) = pieces[(i + 1) % n];
            let end = curve.point(*t1);
            let gap = next.point(s0) - end;
            if gap.length() <= SEAM_TOL {
                sum += 0.5 * (end - frame.origin).cross(gap).dot(frame.z);
            }
        }
        sum.abs()
    };
    let mut rings = loops.iter().map(ring);
    let outer = rings.next().unwrap_or(0.0);
    outer - rings.sum::<f64>()
}

/// Abtastpunkte je Randkurve für die Ebenheitsprüfung (Enden eingeschlossen: einer mehr).
const PLANAR_SAMPLES: usize = 64;

/// Liegen alle Randkurven des Profils in der Ebene `frame`? Geprüft an [`PLANAR_SAMPLES`]
/// gleichmäßigen Abtastpunkten je Kurve, auf die Kerntoleranz (P1-28: Randkurven gelten nicht mehr
/// ungeprüft als eben).
pub fn profile_is_planar(loops: &[Vec<(Curve, f64, f64)>], frame: &Frame) -> bool {
    let tol = Tolerance::default().linear;
    let n = frame.z.normalize();
    loops.iter().flatten().all(|(c, t0, t1)| {
        (0..=PLANAR_SAMPLES).all(|k| {
            let t = t0 + (t1 - t0) * k as f64 / PLANAR_SAMPLES as f64;
            (c.point(t) - frame.origin).dot(n).abs() <= tol
        })
    })
}

/// Randlänge eines Skizzenprofils: Summe der genauen Längen aller Schleifen.
pub fn profile_length(loops: &[Vec<(Curve, f64, f64)>]) -> f64 {
    loops
        .iter()
        .flatten()
        .map(|(curve, t0, t1)| curve_length(curve, *t0, *t1))
        .sum()
}

// ---------------------------------------------------------------------------------------------
// Kreise und Radien
// ---------------------------------------------------------------------------------------------

/// Kreiskante (voll oder Bogen); andere Kurven sind keine Kreise.
/// Eine NURBS-Kurve zählt, wenn sie innerhalb der Kerntoleranz ein Kreis ist (P1-5).
pub fn edge_circle(solid: &Solid, edge: Id<Edge>) -> Option<Circle> {
    let e = solid.edges.get(edge)?;
    match &e.curve {
        Curve::Nurbs(n) => nurbs_circle(n, e.t0, e.t1, Tolerance::default().linear),
        c => curve_arc(c, e.t0, e.t1).map(|(c, _)| c),
    }
}

/// Kreis(bogen) einer Kurve auf `[t0, t1]` samt überstrichenem Winkel (rad, ohne Vorzeichen):
/// Kreis direkt, NURBS über die Erkennung auf Kerntoleranz; andere Kurven sind keine Kreise.
fn curve_arc(curve: &Curve, t0: f64, t1: f64) -> Option<(Circle, f64)> {
    match curve {
        Curve::Circle { frame, radius } => Some((
            Circle {
                center: frame.origin,
                axis: frame.z,
                radius: *radius,
                full: (t1 - t0).abs() >= TAU - 1e-9,
            },
            (t1 - t0).abs(),
        )),
        Curve::Nurbs(n) => nurbs_arc(n, t0, t1, Tolerance::default().linear),
        _ => None,
    }
}

/// Ebene Kreisfläche: eine Ebene, deren einziger Rand aus Stücken eines Kreises besteht, die
/// zusammen den ganzen Kreis ergeben (Stücke auch als NURBS-Kreise, siehe [`edge_circle`]).
pub fn face_circle(solid: &Solid, face: Id<Face>) -> Option<Circle> {
    let f = solid.faces.get(face)?;
    if !matches!(f.surface, Surface::Plane { .. }) || !f.inner.is_empty() {
        return None;
    }
    let mut first: Option<Circle> = None;
    let mut sweep = 0.0;
    for he in &f.outer.half_edges {
        let e = &solid.edges[he.edge];
        let (c, w) = curve_arc(&e.curve, e.t0, e.t1)?;
        match &first {
            None => first = Some(c),
            Some(c0) => {
                let eps = 1e-9 * c0.radius.abs().max(1.0);
                if (c.radius - c0.radius).abs() > eps
                    || c.center.distance(c0.center) > eps
                    || c.axis.cross(c0.axis).length() > 1e-9
                {
                    return None;
                }
            }
        }
        sweep += w;
    }
    let c = first?;
    if (sweep - TAU).abs() > 1e-9 {
        return None;
    }
    Some(Circle { full: true, ..c })
}

/// Rundungsfläche? (Rollen „Rundung n“ aus dem Kernel; der Bezeichner bleibt deutsch.)
fn is_fillet(tag: &Option<FaceTag>) -> bool {
    tag.as_ref().is_some_and(|t| t.role.starts_with("Rundung"))
}

/// Radius einer Fläche mit konstantem Radius samt Punkt und Richtung der Achse: Zylinder,
/// NURBS-Fläche, die innerhalb der Kerntoleranz ein Zylinder ist (P1-5), und Torus einer Rundung
/// (dort der kleine Radius, die Achse ist die Torusachse).
pub fn face_radius(solid: &Solid, face: Id<Face>) -> Option<(f64, DVec3, DVec3)> {
    let f = solid.faces.get(face)?;
    match &f.surface {
        Surface::Cylinder { frame, radius } => Some((*radius, frame.origin, frame.z)),
        Surface::Nurbs(_) => nurbs_cylinder(&face_geom(solid, face), Tolerance::default().linear),
        Surface::Torus { frame, minor, .. } if is_fillet(&f.tag) => {
            Some((*minor, frame.origin, frame.z))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Flächen
// ---------------------------------------------------------------------------------------------

/// Fläche der (beschnittenen) Fläche. NaN, wenn sie sich nicht messen lässt (das Gebiet einer
/// Freiformfläche ließ sich nicht zerlegen, oder ein Zwischenwert war nicht endlich); das Fenster
/// zeigt dann „nicht messbar“ statt eines falschen Werts.
pub fn face_area(solid: &Solid, face: Id<Face>) -> f64 {
    if !solid.faces.contains(face) {
        return f64::NAN;
    }
    let geom = face_geom(solid, face);
    match &geom.surface {
        Surface::Plane { frame } => plane_area(&geom, frame),
        _ => curved_area(&geom),
    }
}

/// Ebene Fläche: `½ ∮ (p − o) × dp · z` über alle Ränder (Löcher laufen entgegengesetzt).
fn plane_area(geom: &FaceGeom, frame: &Frame) -> f64 {
    let mut total = 0.0;
    for seg in geom.loops.iter().flatten() {
        let Seg { curve, t0, t1 } = seg;
        total += line_integral(curve, *t0, *t1, &|t| {
            0.5 * (curve.point(t) - frame.origin)
                .cross(curve.tangent(t))
                .dot(frame.z)
        });
    }
    total.abs()
}

/// `∫₀ᵛ |r + s·t| dt`, auch über die Nullstelle `v* = −r/s` hinweg (Kegel: beide Hälften der
/// Spitze zählen positiv). Ohne Vorzeichenwechsel zwischen 0 und `v` die glatte Formel.
fn abs_linear_integral(r: f64, s: f64, v: f64) -> f64 {
    let same_side = r * (r + s * v) > 0.0;
    if same_side {
        let p = r * v + 0.5 * s * v * v;
        return if r > 0.0 { p } else { -p };
    }
    if s == 0.0 {
        // r = 0 und s = 0: der Integrand ist überall 0.
        return 0.0;
    }
    // |r + s·t| = |s|·|t − v*|
    let v_star = -r / s;
    0.5 * s.abs() * ((v - v_star) * (v - v_star).abs() + v_star * v_star.abs())
}

/// `∫₀ᵛ |a + b·cos t| dt` für `b > 0` (die Stammfunktion des Torus-Integranden bis auf den Faktor
/// `b`). Ist `|a| ≥ b` (Ring- und Hörnertorus), wechselt `a + b·cos t` nie das Vorzeichen; beim
/// Spindeltorus `|a| < b` wird an den Nullstellen `cos t = −a/b` geteilt. Über `v` hinaus
/// periodisch fortgesetzt, damit auch abgewickelte Parameter stimmen.
fn abs_torus_integral(a: f64, b: f64, v: f64) -> f64 {
    let signed = |t: f64| a * t + b * t.sin();
    if !(b > 0.0 && a.abs() < b) {
        return if a < 0.0 { -signed(v) } else { signed(v) };
    }
    let v0 = (-a / b).acos();
    let full = 4.0 * signed(v0) - 2.0 * signed(PI);
    let turns = (v / TAU).floor();
    let t = v - turns * TAU;
    let local = if t <= v0 {
        signed(t)
    } else if t <= TAU - v0 {
        2.0 * signed(v0) - signed(t)
    } else {
        2.0 * signed(v0) - 2.0 * signed(TAU - v0) + signed(t)
    };
    turns * full + local
}

/// Stammfunktion `G(v)` von `|Sᵤ × Sᵥ|` (bei runden Flächen nur von `v` abhängig, bei elliptischen
/// bis auf den Faktor [`around`]).
fn antiderivative(surface: &Surface) -> Option<Box<dyn Fn(f64) -> f64 + '_>> {
    match surface {
        Surface::Cylinder { radius, .. } => {
            let r = *radius;
            Some(Box::new(move |v| r * v))
        }
        Surface::Cone { radius, slope, .. } => {
            let (r, s) = (*radius, *slope);
            let k = (1.0 + s * s).sqrt();
            // Integrand k·|r + s·v|; er wechselt an der Spitze `v* = −r/s` das Vorzeichen.
            Some(Box::new(move |v| k * abs_linear_integral(r, s, v)))
        }
        Surface::Sphere { radius, .. } => {
            let r2 = radius * radius;
            Some(Box::new(move |v| r2 * v.sin()))
        }
        Surface::Torus { major, minor, .. } => {
            let (a, b) = (*major, *minor);
            Some(Box::new(move |v| b * abs_torus_integral(a, b, v)))
        }
        // Der Anteil, der von `u` abhängt, kommt in `green_area` dazu.
        Surface::EllipticCylinder { major, .. } => {
            let a = *major;
            Some(Box::new(move |v| a * v))
        }
        Surface::EllipticCone { radius, slope, .. } => {
            let (r, s) = (*radius, *slope);
            Some(Box::new(move |v| abs_linear_integral(r, s, v)))
        }
        Surface::Plane { .. } | Surface::Nurbs(_) => None,
    }
}

/// Zahl der Abtastpunkte eines Stücks auf Stufe `level`. Analytikflächen: Bögen alle 5°, Geraden
/// ein Punkt (auf Zylinder und Kegel im Parameterraum gerade). Freiformflächen: gröber (alle
/// 15°, die Verfeinerung holt es nach) und auch Geraden, die dort im Parameterraum im
/// Allgemeinen gekrümmt sind.
pub(crate) fn sample_count(s: &Seg, level: usize, freeform: bool) -> usize {
    let span = (s.t1 - s.t0).abs();
    let per_turn = if freeform { 24.0 } else { 72.0 };
    let base = match &s.curve {
        Curve::Line { .. } if !freeform => return 1,
        Curve::Line { .. } => 4,
        Curve::Nurbs(c) => nurbs_divisions(c, s.t0, s.t1, TAU / per_turn).max(2),
        _ => ((span / TAU * per_turn).ceil() as usize).max(2),
    };
    base << level
}

/// Abtastpunkte einer Schleife; `level` verdoppelt die Zahl der Punkte je Stück (die Punkte der
/// Stufe `k` sind jeweils jeder zweite der Stufe `k + 1`).
pub(crate) fn loop_samples(lp: &[Seg], level: usize, freeform: bool) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for s in lp {
        let n = sample_count(s, level, freeform);
        pts.extend((0..n).map(|j| s.at(j as f64 / n as f64)));
    }
    pts
}

fn curved_area(geom: &FaceGeom) -> f64 {
    if let Surface::Nurbs(d) = &geom.surface {
        return freeform_area(geom, d);
    }
    let Some(g) = antiderivative(&geom.surface) else {
        return f64::NAN; // unbekannte Flächenart: „nicht messbar“ statt 0
    };
    let level_area = |level: usize| -> f64 {
        let polys: Vec<Vec<DVec2>> = geom
            .loops
            .iter()
            .map(|lp| {
                let pts = loop_samples(lp, level, false);
                points_to_uv(&geom.surface, geom.same_sense, &pts)
            })
            .collect();
        green_area(&geom.surface, &polys, &*g)
    };
    romberg(8, 1e-11, level_area)
}

/// Freiformfläche: Das Gebiet der Stufe 0 wird einmal in Dreiecken integriert (an den
/// Knotenlinien zerschnitten, Gauß-Punkte, adaptiv). Jede weitere Stufe ersetzt jede Sehne
/// `a → b` durch `a → m → b`; ihr Zuwachs ist nur das schmale Dreieck `a, m, b` (mit Vorzeichen,
/// auf dem `|Sᵤ × Sᵥ|` fast konstant ist) und kostet daher fast nichts. Darüber das
/// Romberg-Verfahren wie bei den Analytikflächen.
fn freeform_area(geom: &FaceGeom, d: &NurbsSurfaceData) -> f64 {
    let uv_loops = |level: usize| -> Vec<Vec<(DVec2, Option<usize>)>> {
        geom.loops
            .iter()
            .map(|lp| {
                let pts = loop_samples(lp, level, true);
                points_to_uv_indexed(&geom.surface, geom.same_sense, &pts)
            })
            .collect()
    };
    let density = |p: DVec2| -> [f64; 1] {
        let (u, v) = d.wrap(p.x, p.y);
        let s = d.surface().first_derivs(u, v);
        [s[1].cross(s[2]).length()]
    };
    let shoelace = |ring: &[DVec2]| -> f64 {
        let n = ring.len();
        (0..n)
            .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
            .sum::<f64>()
            * 0.5
    };

    let u_period = geom.surface.u_period();
    let level0 = uv_loops(0);
    // Parameterpunkte der letzten Stufe je Schleife (für die Polpunkte der Nachbarstufe).
    let prev_uv: std::cell::RefCell<Vec<LoopUv>> = std::cell::RefCell::new(
        geom.loops
            .iter()
            .zip(&level0)
            .map(|(lp, l)| LoopUv::new(l, lp.iter().map(|s| sample_count(s, 0, true)).sum()))
            .collect(),
    );
    let mut base: Vec<Vec<DVec2>> = level0
        .into_iter()
        .map(|l| l.into_iter().map(|(p, _)| p).collect())
        .collect();
    if !align_holes(&geom.surface, &mut base) {
        return f64::NAN;
    }
    // Vorzeichen des Umlaufs aller Ränder zusammen (Löcher laufen entgegengesetzt)
    let orientation = base.iter().map(|r| shoelace(r)).sum::<f64>().signum();
    let rings: Vec<Vec<DVec2>> = base.iter().map(|p| simplify(p)).collect();
    let lines = KnotLines::new(d);
    let a0 = nurbs_area(d, &rings, &lines);
    if !a0.is_finite() {
        return f64::NAN;
    }
    let signed = std::cell::Cell::new(orientation * a0);
    let level_area = |level: usize| -> f64 {
        if level > 0 {
            let mut add = 0.0;
            let mut prev = prev_uv.borrow_mut();
            let mut now = Vec::with_capacity(prev.len());
            for ((lp, uv), before) in geom.loops.iter().zip(uv_loops(level)).zip(prev.iter()) {
                let n_pts: usize = lp.iter().map(|s| sample_count(s, level, true)).sum();
                let pts = LoopUv::new(&uv, n_pts);
                let integral =
                    |t: &[DVec2; 3]| triangle_integral(&density, &lines, t, false, &area_done)[0];
                let mut off = 0;
                for s in lp {
                    let n = sample_count(s, level, true);
                    for j in 0..n / 2 {
                        let i1 = off + 2 * j + 1;
                        let (i0, i2) = (i1 - 1, (i1 + 1) % n_pts);
                        add += pts.increment(before, i0, i1, i2, u_period, &integral);
                    }
                    off += n;
                }
                now.push(pts);
            }
            *prev = now;
            signed.set(signed.get() + add);
        }
        orientation * signed.get()
    };
    romberg(7, 1e-10, level_area)
}

/// Parameterpunkte der Abtastpunkte einer Schleife nach Eingabeindex. Ein Abtastpunkt auf einem Pol
/// hat keinen eigenen Parameterpunkt; die Schleife läuft dort als Strecke entlang des Pols von
/// einem Eintritts- zu einem Austrittspunkt (beide auf `v = v_Pol`). Für sie merkt sich die Struktur
/// beide, damit auch Sehnen an den Polen ihren Zuwachs bekommen und nicht übersprungen werden.
struct LoopUv {
    at: Vec<Option<DVec2>>,
    enter: Vec<Option<DVec2>>,
    leave: Vec<Option<DVec2>>,
}

impl LoopUv {
    /// Aus der Liste von `points_to_uv_indexed`: die eingefügten Polpunkte (Index `None`) stehen
    /// als Paar (Eintritt, Austritt) hinter dem letzten echten Punkt vor ihnen; sie gehören zu
    /// den Abtastpunkten, die zwischen diesem und dem nächsten echten Punkt (zyklisch) liegen.
    fn new(list: &[(DVec2, Option<usize>)], n_pts: usize) -> Self {
        let mut this = LoopUv {
            at: vec![None; n_pts],
            enter: vec![None; n_pts],
            leave: vec![None; n_pts],
        };
        let mut last: Option<usize> = None;
        let mut pending: Vec<DVec2> = Vec::new();
        let run = |this: &mut LoopUv, from: Option<usize>, to: usize, pending: &mut Vec<DVec2>| {
            if let (Some(from), Some(first), Some(last_pt)) =
                (from, pending.first().copied(), pending.last().copied())
                && n_pts > 0
            {
                let mut i = (from + 1) % n_pts;
                while i != to {
                    this.enter[i] = Some(first);
                    this.leave[i] = Some(last_pt);
                    i = (i + 1) % n_pts;
                }
            }
            pending.clear();
        };
        for (p, i) in list {
            match i {
                Some(i) if *i < n_pts => {
                    this.at[*i] = Some(*p);
                    run(&mut this, last, *i, &mut pending);
                    last = Some(*i);
                }
                Some(_) => {}
                None => pending.push(*p),
            }
        }
        // Endet die Liste an einem Pol, läuft die Strecke bis zum ersten echten Punkt.
        if let Some(first) = list.iter().find_map(|(_, i)| *i) {
            run(&mut this, last, first, &mut pending);
        }
        this
    }

    /// Zuwachs, wenn die Sehne `i0 → i2` durch `i0 → i1 → i2` ersetzt wird (`integral` rechnet ein
    /// Dreieck). Fehlt ein Endpunkt, weil er auf einem Pol liegt, steht dort der Polpunkt der
    /// Nachbarstufe `prev` (die Abtastpunkte der gröberen Stufe sind jeder zweite dieser Stufe):
    /// die Schleife läuft dort auf der Poltstrecke der gröberen Stufe weiter, und der Zuwachs ist
    /// das Dreieck zwischen alter und neuer Sehne. Er wird nicht übersprungen.
    fn increment(
        &self,
        prev: &LoopUv,
        i0: usize,
        i1: usize,
        i2: usize,
        u_period: Option<f64>,
        integral: &dyn Fn(&[DVec2; 3]) -> f64,
    ) -> f64 {
        // Die Stufen verdoppeln die Abtastzahl exakt (`sample_count`: `base << level`).
        debug_assert_eq!(
            self.at.len(),
            2 * prev.at.len(),
            "sample count must double per level"
        );
        let a = self.at[i0].or(prev.leave[i0 / 2]);
        let b = self.at[i2].or(prev.enter[i2 / 2]);
        let (Some(a), Some(m), Some(b)) = (a, self.at[i1], b) else {
            return 0.0;
        };
        // Der Polpunkt der gröberen Stufe kann um volle Perioden in `u` versetzt liegen (das
        // Aufrollen am Pol hängt von der Stufe ab): auf den Zweig des Mittelpunkts holen.
        let near = |p: DVec2| match u_period {
            Some(t) => DVec2::new(p.x + t * ((m.x - p.x) / t).round(), p.y),
            None => p,
        };
        let (a, b) = (
            if self.at[i0].is_some() { a } else { near(a) },
            if self.at[i2].is_some() { b } else { near(b) },
        );
        chord_increment(a, m, b, integral)
    }
}

/// Zuwachs der Fläche, wenn die Sehne `a → b` durch `a → m → b` ersetzt wird: das schmale
/// Dreieck `a, m, b` mit Vorzeichen (`integral` rechnet es). Liegt `m` auf der Sehne (gerader Rand
/// im Parameterraum), ist nichts zu tun. Ein nicht endlicher Punkt gibt NaN (nicht still 0).
fn chord_increment(a: DVec2, m: DVec2, b: DVec2, integral: impl FnOnce(&[DVec2; 3]) -> f64) -> f64 {
    chord_increment_n(a, m, b, |t| [integral(t)])[0]
}

/// [`chord_increment`] für einen Integranden mit `N` Komponenten.
pub(crate) fn chord_increment_n<const N: usize>(
    a: DVec2,
    m: DVec2,
    b: DVec2,
    integral: impl FnOnce(&[DVec2; 3]) -> [f64; N],
) -> [f64; N] {
    let twice = (m - a).perp_dot(b - a);
    if !twice.is_finite() {
        [f64::NAN; N]
    } else if twice.abs() > 1e-13 * (b - a).length_squared() {
        let sign = twice.signum();
        integral(&[a, m, b]).map(|x| sign * x)
    } else {
        [0.0; N]
    }
}

/// Romberg-Extrapolation über die Verfeinerungsstufen (Fehler des Sehnenpolygons ∝ h², h²·…).
/// Ende, sobald sich der extrapolierte Wert um weniger als 1e-11 (relativ) ändert.
fn romberg(max_level: usize, tol: f64, level: impl Fn(usize) -> f64) -> f64 {
    let mut prev_row: Vec<f64> = Vec::new();
    let mut last: Option<f64> = None;
    let mut newest = f64::NAN;
    for k in 0..=max_level {
        let mut row = vec![level(k)];
        for j in 1..=k {
            let p = 4f64.powi(j as i32);
            row.push((p * row[j - 1] - prev_row[j - 1]) / (p - 1.0));
        }
        let best = row[k];
        if !best.is_finite() {
            return f64::NAN;
        }
        newest = best;
        if k >= 2 {
            if let Some(l) = last
                && (best - l).abs() <= tol * best.abs()
            {
                return best;
            }
            last = Some(best);
        }
        prev_row = row;
    }
    // Ohne Konvergenz der genaueste Wert (nie still 0).
    newest
}

/// `∮ G(v)·w(u) du` ([`around`]) über die Polygone (Greenscher Satz: Gebiet = |∮|, Löcher laufen entgegengesetzt).
fn green_area(surface: &Surface, polys: &[Vec<DVec2>], g: &dyn Fn(f64) -> f64) -> f64 {
    let Ok(r) = rule(16) else {
        return f64::NAN;
    };
    let mut total = 0.0;
    for poly in polys {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let du = b.x - a.x;
            if du == 0.0 {
                continue;
            }
            let mean: f64 = if surface.is_elliptic() {
                cuts(surface, a.x, b.x)
                    .windows(2)
                    .map(|c| {
                        let part = r.x.iter().zip(&r.w).map(|(x, w)| {
                            let q = a + (b - a) * (c[0] + (c[1] - c[0]) * x);
                            w * g(q.y) * around(surface, q.x)
                        });
                        (c[1] - c[0]) * part.sum::<f64>()
                    })
                    .sum()
            } else {
                r.x.iter()
                    .zip(&r.w)
                    .map(|(x, w)| w * g(a.y + x * (b.y - a.y)))
                    .sum()
            };
            total += du * mean;
        }
    }
    total.abs()
}

/// Freiformfläche: Dreiecke des Parametergebiets (vorab vereinfachte Ringe), an den Knotenlinien
/// zerschnitten (dort ist `|Sᵤ × Sᵥ|` nur stetig, innerhalb glatt), je Teil Gauß-Punkte, adaptiv
/// verfeinert.
fn nurbs_area(d: &NurbsSurfaceData, rings: &[Vec<DVec2>], lines: &KnotLines) -> f64 {
    let density = |p: DVec2| -> [f64; 1] {
        let (u, v) = d.wrap(p.x, p.y);
        let s = d.surface().first_derivs(u, v);
        [s[1].cross(s[2]).length()]
    };
    let Some(tris) = triangulate_with(rings, true) else {
        return f64::NAN; // Triangulierung misslungen: kein Wert statt eines falschen
    };
    let mut sum = 0.0;
    for t in tris {
        sum += triangle_integral(&density, lines, &t, true, &area_done)[0];
    }
    sum
}

/// Abbruch der Verfeinerung für den Flächeninhalt: 8 × 8 und 5 × 5 Punkte stimmen auf 1e-9
/// (relativ) überein. Die Tiefengrenze bleibt hier still (wie in 10a).
fn area_done(fine: &[f64; 1], coarse: &[f64; 1], _last: bool) -> bool {
    (fine[0] - coarse[0]).abs() <= 1e-9 * fine[0].abs()
}

/// Knotenlinien `u = const` und `v = const` einer Freiformfläche (bei periodischer Richtung
/// samt Verschiebungen um die Periode, auch die Naht).
pub(crate) struct KnotLines {
    u: Vec<f64>,
    v: Vec<f64>,
    period_u: Option<f64>,
    period_v: Option<f64>,
    start: (f64, f64),
}

impl KnotLines {
    pub(crate) fn new(d: &NurbsSurfaceData) -> Self {
        let s = d.surface();
        let ((u0, u1), (v0, v1)) = s.domain();
        let distinct = |k: &[f64]| {
            let mut out: Vec<f64> = Vec::new();
            for x in k {
                if out.last().is_none_or(|l| (x - l).abs() > 1e-12) {
                    out.push(*x);
                }
            }
            out
        };
        KnotLines {
            u: distinct(s.knots_u().knots()),
            v: distinct(s.knots_v().knots()),
            period_u: d.is_periodic_u().then_some(u1 - u0),
            period_v: d.is_periodic_v().then_some(v1 - v0),
            start: (u0, v0),
        }
    }

    /// Linien der Richtung echt zwischen `lo` und `hi`.
    fn inside(knots: &[f64], period: Option<f64>, origin: f64, lo: f64, hi: f64) -> Vec<f64> {
        let mut out = Vec::new();
        match period {
            Some(p) if p > 0.0 => {
                let m0 = ((lo - origin) / p).floor() as i64;
                let m1 = ((hi - origin) / p).floor() as i64;
                for m in m0..=m1 {
                    // die obere Bereichsgrenze ist die untere der nächsten Periode
                    for k in &knots[..knots.len().saturating_sub(1)] {
                        out.push(k + m as f64 * p);
                    }
                }
            }
            _ => out.extend_from_slice(knots),
        }
        out.retain(|x| *x > lo && *x < hi);
        out
    }

    /// Zerlegt das Dreieck an allen Knotenlinien in konvexe Teile.
    pub(crate) fn cut(&self, t: &[DVec2; 3]) -> Vec<Vec<DVec2>> {
        let (lo, hi) = t.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(l, h), p| (l.min(*p), h.max(*p)),
        );
        let mut pieces = vec![t.to_vec()];
        let axes = [
            (0, &self.u, self.period_u, self.start.0),
            (1, &self.v, self.period_v, self.start.1),
        ];
        for (axis, knots, period, origin) in axes {
            for c in Self::inside(knots, period, origin, lo[axis], hi[axis]) {
                pieces = pieces
                    .into_iter()
                    .flat_map(|p| {
                        let (a, b) = split_polygon(&p, axis, c);
                        [a, b]
                    })
                    .filter(|p| p.len() >= 3)
                    .collect();
            }
        }
        pieces
    }
}

/// Teilt ein konvexes Polygon an der Linie `p[axis] = c` (Sutherland–Hodgman, beide Seiten).
fn split_polygon(poly: &[DVec2], axis: usize, c: f64) -> (Vec<DVec2>, Vec<DVec2>) {
    let (mut low, mut high) = (Vec::new(), Vec::new());
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (da, db) = (a[axis] - c, b[axis] - c);
        if da <= 0.0 {
            low.push(a);
        }
        if da >= 0.0 {
            high.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let p = a + (b - a) * (da / (da - db));
            low.push(p);
            high.push(p);
        }
    }
    (low, high)
}

/// Entfernt Punkte, die (bis auf 1e-12 der Länge) auf der Strecke ihrer Nachbarn liegen: Gerade
/// Ränder im Parameterraum (Isolinien) brauchen keine Zwischenpunkte, und sie erzeugten sonst
/// Hunderte schmale Dreiecke.
pub(crate) fn simplify(ring: &[DVec2]) -> Vec<DVec2> {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let mut out: Vec<DVec2> = Vec::with_capacity(n);
    for i in 0..n {
        let p = ring[i];
        let next = ring[(i + 1) % n];
        match out.last() {
            Some(&prev) => {
                let chord = next - prev;
                let len = chord.length();
                let on_chord = len > 0.0
                    && chord.perp_dot(p - prev).abs() <= 1e-12 * len * len
                    && (p - prev).dot(chord) > 0.0
                    && (p - prev).dot(chord) < len * len;
                if !on_chord {
                    out.push(p);
                }
            }
            None => out.push(p),
        }
    }
    if out.len() < 3 { ring.to_vec() } else { out }
}

/// Integrand mit `N` Komponenten auf dem Parametergebiet (Fläche: `N = 1`; Masse: Volumen,
/// Momente und Fläche zusammen).
pub(crate) type Density<'a, const N: usize> = &'a dyn Fn(DVec2) -> [f64; N];

/// Abbruch der Verfeinerung eines Dreiecks: `done(fein, grob, letzte)`; `letzte`: Die
/// Tiefengrenze ist erreicht, es wird nicht weiter geteilt (der Aufrufer kann ein verfehltes Ziel
/// vermerken).
pub(crate) type Done<'a, const N: usize> = &'a dyn Fn(&[f64; N], &[f64; N], bool) -> bool;

/// `n × n` Gauß-Punkte auf dem Dreieck (Duffy-Abbildung des Quadrats).
/// `twice_area` wird übergeben (statt aus den Ecken gerechnet), damit die vier Teildreiecke beim
/// Verfeinern genau ein Viertel haben und schmale Dreiecke keinen Rundungsfehler einschleppen.
pub(crate) fn triangle_rule<const N: usize>(
    f: Density<N>,
    t: [DVec2; 3],
    twice_area: f64,
    n: usize,
) -> [f64; N] {
    let Ok(r) = rule(n) else {
        return [f64::NAN; N];
    };
    let mut sum = [0.0; N];
    for (a, wa) in r.x.iter().zip(&r.w) {
        for (b, wb) in r.x.iter().zip(&r.w) {
            let p = t[0] + (t[1] - t[0]) * *a + (t[2] - t[1]) * (a * b);
            let k = wa * wb * a;
            let y = f(p);
            for i in 0..N {
                sum[i] += k * y[i];
            }
        }
    }
    sum.map(|s| s * twice_area)
}

/// 8 × 8 Punkte; deren Abstand zur 5 × 5-Regel (die viel gröber ist) dient als Fehlermaß
/// (`done`; für die Fläche: unter 1e-9 relativ ist die feine Regel auf glatten Teilen längst auf
/// 1e-12 genau), sonst wird das Dreieck in vier geteilt.
pub(crate) fn refine_triangle<const N: usize>(
    f: Density<N>,
    t: [DVec2; 3],
    twice_area: f64,
    depth: usize,
    done: Done<N>,
) -> [f64; N] {
    let fine = triangle_rule(f, t, twice_area, 8);
    let coarse = triangle_rule(f, t, twice_area, 5);
    let last = depth >= 6;
    if done(&fine, &coarse, last) || last {
        return fine;
    }
    let quarter = twice_area * 0.25;
    let m = [
        (t[0] + t[1]) * 0.5,
        (t[1] + t[2]) * 0.5,
        (t[2] + t[0]) * 0.5,
    ];
    let parts = [
        [t[0], m[0], m[2]],
        [m[0], t[1], m[1]],
        [m[2], m[1], t[2]],
        [m[0], m[1], m[2]],
    ]
    .map(|k| refine_triangle(f, k, quarter, depth + 1, done));
    // Summe in derselben Reihenfolge wie `Iterator::sum` (−0 + a = a)
    let mut sum = parts[0];
    for p in &parts[1..] {
        for i in 0..N {
            sum[i] += p[i];
        }
    }
    sum
}

/// Fläche eines Netzes: Summe aller Dreiecke.
pub fn mesh_area(mesh: &Mesh) -> f64 {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let p = |i: u32| mesh.positions[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            0.5 * (b - a).cross(c - a).length()
        })
        .sum()
}

/// Integral über ein Dreieck, an den Knotenlinien zerschnitten. `refine`: jedes Teil adaptiv
/// verfeinern; sonst reicht ein einzelnes unzerschnittenes (kleines) Dreieck eine Gauß-Regel.
pub(crate) fn triangle_integral<const N: usize>(
    density: Density<N>,
    lines: &KnotLines,
    t: &[DVec2; 3],
    refine: bool,
    done: Done<N>,
) -> [f64; N] {
    let pieces = lines.cut(t);
    let single = pieces.len() == 1 && pieces[0].len() == 3;
    let mut sum = [0.0; N];
    for piece in pieces {
        for k in 1..piece.len() - 1 {
            let tri = [piece[0], piece[k], piece[k + 1]];
            let twice_area = (tri[1] - tri[0]).perp_dot(tri[2] - tri[0]).abs();
            if twice_area > 0.0 {
                let part = if refine || !single {
                    refine_triangle(density, tri, twice_area, 0, done)
                } else {
                    triangle_rule(density, tri, twice_area, 8)
                };
                for i in 0..N {
                    sum[i] += part[i];
                }
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::{chord_increment, romberg};
    use planora_math::DVec2;

    /// Nicht endliche Zwischenwerte werden nie still zu 0: Der Wert ist dann „nicht messbar“.
    #[test]
    fn non_finite_steps_give_nan_not_zero() {
        let (a, b) = (DVec2::ZERO, DVec2::new(1.0, 0.0));
        let nan = DVec2::new(f64::NAN, 0.5);
        assert!(chord_increment(a, nan, b, |_| 1.0).is_nan());
        assert!(chord_increment(a, DVec2::new(0.5, 0.5), b, |_| f64::NAN).is_nan());
        assert_eq!(chord_increment(a, DVec2::new(0.5, 0.0), b, |_| 1.0), 0.0);
        assert_eq!(chord_increment(a, DVec2::new(0.5, -0.5), b, |_| 1.0), 1.0);
        assert!(romberg(7, 1e-10, |k| if k == 3 { f64::NAN } else { 2.0 }).is_nan());
        assert!(romberg(7, 1e-10, |_| f64::INFINITY).is_nan());
        // Zu wenige Stufen für einen Vergleich: der letzte Wert, nicht 0.
        assert_eq!(romberg(1, 1e-10, |_| 2.0), 2.0);
    }
}
