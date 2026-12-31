//! Heilen grober Dateien: Viele Programme schreiben Schnittkanten nur bis zur Genauigkeit der
//! Datei genau (Fusion und Rhino nennen 0,01 mm, die Kanten liegen bis etwa 0,001 mm neben ihren
//! Flächen). Der Kern verlangt [`NURBS_EDGE_TOL`]. Statt die Prüfung zu lockern, werden Ecken und
//! Kanten aus den Flächen neu bestimmt:
//!
//! 1. Gerade Freiformkurven werden Geraden, Schnitte einfacher Flächen (Ebene, Zylinder, …)
//!    Geraden, Kreise und Ellipsen.
//! 2. Jede Ecke geht auf den gemeinsamen Punkt ihrer Flächen.
//! 3. Jede übrige Kante wird Punkt für Punkt auf den Schnitt ihrer zwei Flächen gezogen und als
//!    kubische Kurve durch diese Punkte und Schnittrichtungen neu gelegt.
//!
//! Kein Punkt wandert weiter als die Genauigkeit der Datei. Nennt sie eine feinere als 0,001 mm
//! (OpenCASCADE und FreeCAD schreiben meist 1.E-07, ohne sie überall einzuhalten), sind es bis
//! 0,001 mm, dann aber höchstens ein Zehntel der Ausdehnung der Kante ([`SHARE`]). Was so nicht genau wird, bleibt, wie
//! es war; darüber entscheidet danach die strenge Prüfung. Körper, die der Kern ohnehin annimmt,
//! bleiben unberührt.

use crate::read::topo::{RawBody, RawEdge, edge_params};
use crate::read::weld::{apply_moves, short_len};
use planora_i18n::tr;
use planora_kernel::boolean::{SurfaceIntersection, intersect_surfaces};
use planora_kernel::{Curve, NURBS_EDGE_TOL, Surface, curve_is_freeform};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat3, DVec3, Tolerance};

/// Prüfstellen je Kante (Abschnitte), so dicht wie die Prüfung des Kerns.
const SECTIONS: usize = 8;
/// Prüfstellen je geschlossener Freiformkante: Hat das Lesen ihre klaffenden Enden geschlossen,
/// liegt nur ein kurzes Stück neben den Flächen.
const CLOSED_SECTIONS: usize = 64;
/// Prüfstellen je Kante beim Vergleich mit einer einfachen Schnittkurve.
const MATCH_SECTIONS: usize = 16;
/// Dämpfung (Anteil der Spur) beim Ziehen auf die Flächen: Quer zueinander stehende Flächen
/// spürt das nicht; berühren sich zwei Flächen (Winkel unter etwa 0,1°), bleibt der Punkt in der
/// unbestimmten Richtung fast stehen, statt weit zu wandern.
const DAMPING: f64 = 1e-6;
/// Höchstzahl der Schritte je Punkt.
const STEPS: usize = 12;
/// Schrittlänge (relativ `1 + |p|`), unter der ein Punkt fertig ist.
const STEP_DONE: f64 = 1e-14;
/// Sinus des Winkels zwischen den Flächen, ab dem ihr Kreuzprodukt die Kantenrichtung bestimmt.
const CROSSING: f64 = 1e-2;
/// Ziel für den Abstand der neuen Kurve von ihren Flächen, als Anteil der Schranke des Kerns.
const TARGET: f64 = 0.4;
/// Anteil der Ausdehnung einer Kante, um den Punkte über die genannte Genauigkeit hinaus wandern
/// dürfen.
const SHARE: f64 = 0.1;
/// Höchstzahl der Stücke einer neuen Kurve.
const MAX_PIECES: usize = 500;

/// Was geheilt wurde.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Healed {
    /// Zahl der neu bestimmten Kanten.
    pub edges: usize,
    /// Größter Abstand (mm) einer alten Kante von ihren Flächen.
    pub off_mm: f64,
}

/// Hinweis für die Liste beim Import.
pub fn healed_warning(h: &Healed) -> String {
    tr!(
        "step-r-healed",
        count = h.edges,
        mm = short_len(h.off_mm),
        unit = planora_i18n::unit_symbol()
    )
}

/// Punkt der Kante an der Stelle `s` in [0, 1] (Anfang → Ende).
fn at(e: &RawEdge, s: f64) -> DVec3 {
    e.curve.point(e.t0 + (e.t1 - e.t0) * s)
}

/// Größter Abstand der Kante von ihren Flächen.
fn off(e: &RawEdge, faces: &[&Surface]) -> f64 {
    let mut worst = 0.0f64;
    let sections = if e.start == e.end && matches!(e.curve, Curve::Nurbs(_)) {
        CLOSED_SECTIONS
    } else {
        SECTIONS
    };
    for i in 0..=sections {
        let p = at(e, i as f64 / sections as f64);
        for s in faces {
            let d = s.implicit(p).abs();
            // NaN gilt als beliebig weit daneben.
            worst = if d.is_nan() {
                f64::INFINITY
            } else {
                worst.max(d)
            };
        }
    }
    worst
}

/// So weit darf eine Kante neben ihren Flächen liegen, damit der Körper angenommen wird.
fn allowed(e: &RawEdge, faces: &[&Surface], weld_tol: f64) -> f64 {
    if curve_is_freeform(&e.curve) || faces.iter().any(|s| matches!(s, Surface::Nurbs(_))) {
        NURBS_EDGE_TOL
    } else {
        weld_tol.max(Tolerance::default().linear)
    }
}

/// Abstand (über die Tangentialebene am Fußpunkt) und Normale einer Fläche bei `p`.
fn foot(s: &Surface, p: DVec3) -> (f64, DVec3) {
    let (u, v) = s.project(p);
    let n = s.normal(u, v);
    ((p - s.point(u, v)).dot(n), n)
}

/// Lot von `p` auf eine Gerade, einen Kreis oder eine Ellipse, als drei Bedingungen.
fn rows(faces: &[&Surface], curves: &[&Curve], p: DVec3) -> Vec<(f64, DVec3)> {
    let mut out: Vec<(f64, DVec3)> = faces.iter().map(|s| foot(s, p)).collect();
    for c in curves {
        let t = c.project(p);
        let r = p - c.point(t);
        let dir = c.tangent(t).normalize_or_zero();
        for a in [DVec3::X, DVec3::Y, DVec3::Z] {
            out.push((r.dot(a), a - dir * dir.dot(a)));
        }
    }
    out
}

/// Zieht `p0` auf den gemeinsamen Punkt der Flächen und Kurven (gedämpfte kleinste Quadrate,
/// kleinste Verschiebung). `None`, wenn der Punkt weiter als `limit` wandert.
fn settle(faces: &[&Surface], curves: &[&Curve], p0: DVec3, limit: f64) -> Option<DVec3> {
    let mut p = p0;
    for _ in 0..STEPS {
        let mut m = DMat3::ZERO;
        let mut g = DVec3::ZERO;
        for (r, n) in rows(faces, curves, p) {
            m += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
            g += n * r;
        }
        let trace = m.x_axis.x + m.y_axis.y + m.z_axis.z;
        let step = -((m + DMat3::from_diagonal(DVec3::splat(DAMPING * trace))).inverse() * g);
        p += step;
        // Auch NaN lehnt der Vergleich ab.
        if !matches!(
            p.distance(p0).partial_cmp(&limit),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ) {
            return None;
        }
        if step.length() <= STEP_DONE * (1.0 + p.length()) {
            break;
        }
    }
    Some(p)
}

/// So weit liegen die Enden der Kurve neben den Ecken der Kante.
fn end_gap(raw: &RawBody, e: &RawEdge) -> f64 {
    at(e, 0.0)
        .distance(raw.vertices[e.start])
        .max(at(e, 1.0).distance(raw.vertices[e.end]))
}

/// Ausdehnung der Kante: größter Abstand ihrer Prüfpunkte vom Anfang (beim vollen Kreis der
/// Durchmesser).
fn extent(e: &RawEdge) -> f64 {
    let start = at(e, 0.0);
    (1..=SECTIONS)
        .map(|i| at(e, i as f64 / SECTIONS as f64).distance(start))
        .fold(0.0, f64::max)
}

/// Größter wirklicher Abstand von `p` zu den Flächen.
fn worst(faces: &[&Surface], p: DVec3) -> f64 {
    faces
        .iter()
        .map(|s| s.implicit(p).abs())
        .fold(0.0, f64::max)
}

/// Kann der Schnitt aus Geraden, Kreisen oder Ellipsen bestehen? Ebenen, parallele Zylinder und
/// Drehflächen mit gemeinsamer Achse; bei allen anderen wäre die Rechnung teuer und umsonst.
fn meets_simply(a: &Surface, b: &Surface, limit: f64) -> bool {
    use Surface::{Cylinder, Nurbs, Plane, Sphere};
    match (a, b) {
        (Nurbs(_), _) | (_, Nurbs(_)) => false,
        (Plane { .. }, _) | (_, Plane { .. }) | (Sphere { .. }, Sphere { .. }) => true,
        _ => {
            // Achse von der Fläche, die eine hat (die Kugel hat keine).
            let (a, b) = if matches!(a, Sphere { .. }) {
                (b, a)
            } else {
                (a, b)
            };
            let (fa, fb) = (a.frame(), b.frame());
            let parallel = matches!(b, Sphere { .. }) || fa.z.cross(fb.z).length() <= 1e-6;
            let d = fb.origin - fa.origin;
            let coaxial = (d - fa.z * d.dot(fa.z)).length() <= limit;
            parallel && (coaxial || matches!((a, b), (Cylinder { .. }, Cylinder { .. })))
        }
    }
}

/// Die Kante als Gerade, Kreis oder Ellipse, wenn sie bis `limit` eine ist.
fn simple(e: &RawEdge, ends: (DVec3, DVec3), faces: &[&Surface], limit: f64) -> Option<RawEdge> {
    let samples: Vec<DVec3> = (0..=MATCH_SECTIONS)
        .map(|i| at(e, i as f64 / MATCH_SECTIONS as f64))
        .collect();
    let (a, b) = (samples[0], samples[MATCH_SECTIONS]);
    let linear = Tolerance::default().linear;
    let mut found = None;
    if let Curve::Nurbs(_) = e.curve
        && let Some(dir) = (b - a).try_normalize()
        && a.distance(b) > 10.0 * linear
        && samples
            .iter()
            .all(|p| (*p - a - dir * (*p - a).dot(dir)).length() <= linear)
    {
        found = Some(Curve::Line { origin: a, dir });
    }
    if found.is_none()
        && let &[sa, sb] = faces
        && meets_simply(sa, sb, limit)
        && let SurfaceIntersection::Curves(curves) =
            intersect_surfaces(sa, sb, &Tolerance::default())
    {
        found = curves
            .into_iter()
            .filter(|c| !matches!(c, Curve::Nurbs(_)))
            .map(|c| {
                let d = samples
                    .iter()
                    .map(|p| p.distance(c.point(c.project(*p))))
                    .fold(0.0, f64::max);
                (d, c)
            })
            .filter(|(d, _)| *d <= limit)
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, c)| c);
    }
    let curve = found?;
    let along = at(e, 0.5 + 0.5 / MATCH_SECTIONS as f64) - at(e, 0.5);
    let forward = curve.tangent(curve.project(at(e, 0.5))).dot(along) > 0.0;
    let (t0, t1) = edge_params(&curve, ends.0, ends.1, forward).ok()?;
    Some(RawEdge {
        curve,
        t0,
        t1,
        ..e.clone()
    })
}

/// Eine Gerade als gerade Freiformkurve, wenn sie damit auf ihren Flächen liegt.
fn straight(e: &RawEdge, ends: (DVec3, DVec3), faces: &[&Surface]) -> Option<RawEdge> {
    let Curve::Line { .. } = e.curve else {
        return None;
    };
    let len = ends.0.distance(ends.1);
    let knots = vec![0.0, 0.0, len, len];
    let curve = NurbsCurve::new(1, knots, vec![ends.0, ends.1], vec![1.0; 2]).ok()?;
    let new = RawEdge {
        curve: Curve::nurbs(curve),
        t0: 0.0,
        t1: len,
        ..e.clone()
    };
    (off(&new, faces) <= 0.9 * NURBS_EDGE_TOL).then_some(new)
}

/// Punkt und Richtung der Schnittkante.
#[derive(Clone, Copy)]
struct Knot {
    s: f64,
    p: DVec3,
    dir: DVec3,
}

/// Neue Kurve der Kante auf dem Schnitt ihrer Flächen, von `ends.0` nach `ends.1`. `None`, wenn
/// ein Punkt weiter als `limit` wandern müsste oder `target` nicht erreicht wird.
fn refit(
    e: &RawEdge,
    ends: (DVec3, DVec3),
    faces: &[&Surface],
    limit: f64,
    target: f64,
) -> Option<RawEdge> {
    let closed = e.start == e.end;
    // Die Enden folgen ihren Ecken, die Mitte nur anteilig.
    let (d0, d1) = (ends.0 - at(e, 0.0), ends.1 - at(e, 1.0));
    let knot = |s: f64| -> Option<Knot> {
        let old = at(e, s);
        let near = old + d0 * (1.0 - s) + d1 * s;
        let mut p = settle(faces, &[], near, limit)?;
        // Die Kante endet in ihrer Ecke. Treffen sich dort mehr Flächen nicht ganz genau, liegt
        // der eigene Schnitt etwas daneben; zu weit, und die nächste Schranke ist dran.
        if s == 0.0 || s == 1.0 {
            if worst(faces, near) <= target {
                p = near;
            } else if p.distance(near) > TARGET * NURBS_EDGE_TOL {
                return None;
            }
        }
        if p.distance(old) > limit || worst(faces, p) > target {
            return None;
        }
        let along = e.curve.tangent(e.t0 + (e.t1 - e.t0) * s) * (e.t1 - e.t0).signum();
        let n: Vec<DVec3> = faces.iter().map(|f| foot(f, p).1).collect();
        let cross = match n.as_slice() {
            [a, b] => a.cross(*b),
            _ => DVec3::ZERO,
        };
        let dir = if cross.length() >= CROSSING {
            cross * cross.dot(along).signum()
        } else {
            let n = n.first()?;
            along - *n * n.dot(along)
        };
        Some(Knot {
            s,
            p,
            dir: dir.try_normalize()?,
        })
    };
    let first = if closed { SECTIONS } else { SECTIONS / 2 };
    let mut knots = (0..=first)
        .map(|i| knot(i as f64 / first as f64))
        .collect::<Option<Vec<_>>>()?;
    if closed {
        let k = knots[0];
        let last = knots.len() - 1;
        knots[last] = Knot { s: 1.0, ..k };
    }
    // Stücke halbieren, bis jedes überall nah genug an beiden Flächen liegt.
    let mut done = vec![knots[0]];
    let mut open: Vec<Knot> = knots[1..].iter().rev().copied().collect();
    while let Some(&b) = open.last() {
        let a = done[done.len() - 1];
        let h = a.p.distance(b.p);
        if h <= 0.0 {
            return None;
        }
        let good = [0.25, 0.5, 0.75]
            .iter()
            .all(|&x| worst(faces, hermite(&a, &b, h, x)) <= target);
        if good {
            done.push(b);
            open.pop();
        } else {
            if done.len() + open.len() > MAX_PIECES {
                return None;
            }
            open.push(knot(0.5 * (a.s + b.s))?);
        }
    }
    let curve = through(&done)?;
    let (t0, t1) = curve.domain();
    Some(RawEdge {
        curve: Curve::nurbs(curve),
        t0,
        t1,
        ..e.clone()
    })
}

/// Kubisches Stück von `a` nach `b` mit Sehne `h` an der Stelle `x` in [0, 1].
fn hermite(a: &Knot, b: &Knot, h: f64, x: f64) -> DVec3 {
    let y = 1.0 - x;
    let (q, r) = (a.p + a.dir * (h / 3.0), b.p - b.dir * (h / 3.0));
    a.p * (y * y * y) + q * (3.0 * y * y * x) + r * (3.0 * y * x * x) + b.p * (x * x * x)
}

/// Die Stücke als eine kubische Kurve (Parameter: Länge der Sehnen, stetige Richtung).
fn through(k: &[Knot]) -> Option<NurbsCurve> {
    let mut t = 0.0;
    let mut knots = vec![0.0; 4];
    let mut control = vec![k[0].p];
    for (i, w) in k.windows(2).enumerate() {
        let h = w[0].p.distance(w[1].p);
        control.push(w[0].p + w[0].dir * (h / 3.0));
        control.push(w[1].p - w[1].dir * (h / 3.0));
        t += h;
        let times = if i + 2 == k.len() { 4 } else { 2 };
        knots.extend(std::iter::repeat_n(t, times));
    }
    control.push(k[k.len() - 1].p);
    let weights = vec![1.0; control.len()];
    NurbsCurve::new(3, knots, control, weights).ok()
}

/// Heilt die Rohform, wenn mindestens eine Kante zu weit neben ihren Flächen oder eine Ecke zu
/// weit neben ihrer Kante liegt. Bis `stated` (Genauigkeit der Datei) darf jeder Punkt wandern,
/// darüber hinaus bis `most`, soweit die Größe der Kante es zulässt. `None`: nichts zu tun.
pub fn heal(raw: &mut RawBody, weld_tol: f64, stated: f64, most: f64) -> Option<Healed> {
    let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); raw.edges.len()];
    let mut faces_at: Vec<Vec<usize>> = vec![Vec::new(); raw.vertices.len()];
    for (i, f) in raw.faces.iter().enumerate() {
        for he in f.loops.iter().flatten() {
            let e = &raw.edges[he.edge];
            if !faces_of[he.edge].contains(&i) {
                faces_of[he.edge].push(i);
            }
            for v in [e.start, e.end] {
                if !faces_at[v].contains(&i) {
                    faces_at[v].push(i);
                }
            }
        }
    }
    let surfaces: Vec<Surface> = raw.faces.iter().map(|f| f.surface.clone()).collect();
    let of = |k: usize| -> Vec<&Surface> { faces_of[k].iter().map(|&f| &surfaces[f]).collect() };
    let mut healed = Healed::default();
    let mut bad = false;
    let linear = Tolerance::default().linear;
    let offs: Vec<f64> = (0..raw.edges.len())
        .map(|k| {
            let (e, faces) = (&raw.edges[k], of(k));
            let d = off(e, &faces);
            bad |= d > allowed(e, &faces, weld_tol);
            d
        })
        .collect();
    // Ecken so weit neben ihrer Kante, dass die Prüfung am Ende (`check_edges`) sie ablehnt; 0,
    // wenn sie passen.
    let gaps: Vec<f64> = (0..raw.edges.len())
        .map(|k| {
            let e = &raw.edges[k];
            let bound = match e.curve {
                Curve::Nurbs(_) => NURBS_EDGE_TOL,
                _ => linear,
            };
            let gap = end_gap(raw, e);
            if !faces_of[k].is_empty() && gap > weld_tol.max(bound) {
                gap
            } else {
                0.0
            }
        })
        .collect();
    bad |= gaps.iter().any(|g| *g > 0.0);
    if !bad {
        return None;
    }
    // Über die genannte Genauigkeit hinaus wandert nichts weiter als ein Bruchteil der Kante:
    // Kurze Kanten und kleine Teile fallen so nicht zusammen.
    let room: Vec<f64> = raw
        .edges
        .iter()
        .map(|e| (SHARE * extent(e)).max(stated).min(most))
        .collect();
    let mut room_at = vec![most; raw.vertices.len()];
    let mut loose_at = vec![false; raw.vertices.len()];
    for (k, e) in raw.edges.iter().enumerate() {
        for v in [e.start, e.end] {
            room_at[v] = room_at[v].min(room[k]);
            loose_at[v] |= gaps[k] > 0.0;
        }
    }
    let mut touched = vec![false; raw.edges.len()];
    // Einfache Kurven zuerst: Sie halten danach die Ecken.
    for k in 0..raw.edges.len() {
        let e = &raw.edges[k];
        let freeform = matches!(e.curve, Curve::Nurbs(_));
        if !(freeform || offs[k] > linear) {
            continue;
        }
        let ends = (raw.vertices[e.start], raw.vertices[e.end]);
        if let Some(new) = simple(e, ends, &of(k), room[k]) {
            raw.edges[k] = new;
            touched[k] = true;
        }
    }
    // Ecken auf ihre Flächen; einfache Kurven halten sie in unbestimmter Richtung.
    let mut lines_at: Vec<Vec<usize>> = vec![Vec::new(); raw.vertices.len()];
    for (k, e) in raw.edges.iter().enumerate() {
        if !faces_of[k].is_empty() && !matches!(e.curve, Curve::Nurbs(_)) {
            for v in [e.start, e.end] {
                lines_at[v].push(k);
            }
        }
    }
    let mut moved: Vec<Option<DVec3>> = vec![None; raw.vertices.len()];
    for v in 0..raw.vertices.len() {
        let faces: Vec<&Surface> = faces_at[v].iter().map(|&f| &surfaces[f]).collect();
        let p0 = raw.vertices[v];
        if faces.is_empty() {
            continue;
        }
        let limit = room_at[v];
        // Ein Pol ist fest. Bis `weld_tol` hat ihn schon `seam::snap_poles` gesetzt.
        let pole = faces
            .iter()
            .flat_map(|s| s.pole_vs().into_iter().map(|pv| s.point(0.0, pv)))
            .map(|q| (q.distance(p0), q))
            .filter(|(d, _)| *d <= limit)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, q)) = pole {
            if loose_at[v] {
                moved[v] = Some(q);
            }
            continue;
        }
        let curves: Vec<&Curve> = lines_at[v].iter().map(|&k| &raw.edges[k].curve).collect();
        // Eine Ecke neben ihrer Kante muss auch auf die Kante, nicht nur auf die Flächen.
        let miss = |p: DVec3| {
            let d = worst(&faces, p);
            if !loose_at[v] {
                return d;
            }
            curves
                .iter()
                .map(|c| c.point(c.project(p)).distance(p))
                .fold(d, f64::max)
        };
        let before = miss(p0);
        if before <= 0.01 * linear {
            continue;
        }
        moved[v] = [curves.as_slice(), &[]]
            .into_iter()
            .filter_map(|c| settle(&faces, c, p0, limit))
            .map(|p| (miss(p), p))
            .filter(|(d, _)| *d < before)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p);
    }
    let shifted: Vec<bool> = moved
        .iter()
        .zip(&raw.vertices)
        .map(|(m, p)| m.is_some_and(|m| m.distance(*p) > linear))
        .collect();
    // Freie Kanten vor dem Verschieben merken: Ihr Verlauf zählt, nicht ihre neuen Enden.
    let before: Vec<RawEdge> = raw.edges.clone();
    apply_moves(raw, moved, most);
    for (k, old) in before.iter().enumerate() {
        let faces = of(k);
        if faces.is_empty() {
            continue;
        }
        let e = &raw.edges[k];
        // Eine einfache Kurve zwischen einfachen Flächen gilt beim Rechnen als genau (Schnitt mit
        // Freiformflächen); liegt sie weiter daneben, etwa weil Ebene und Zylinder sich nicht
        // genau berühren, wird sie eine Freiformkurve mit deren Schranke.
        let bound = allowed(e, &faces, linear);
        let exact_pair = faces.iter().all(|s| {
            matches!(
                s,
                Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. }
            )
        });
        let gap = end_gap(raw, e);
        let need = off(e, &faces) > bound
            || gap > linear
            || matches!(e.curve, Curve::Nurbs(_))
                && (shifted[e.start] || shifted[e.end] || exact_pair && offs[k] > linear);
        if !need {
            continue;
        }
        let ends = (raw.vertices[e.start], raw.vertices[e.end]);
        // Schnitte zweier Zylinder, Kegel oder Kugeln gelten danach als genau (`mark_exact_edges`).
        let targets = [
            TARGET * linear,
            TARGET * NURBS_EDGE_TOL,
            0.9 * NURBS_EDGE_TOL,
        ];
        let new = straight(e, ends, &faces).or_else(|| {
            targets[usize::from(!exact_pair)..]
                .iter()
                .find_map(|&t| refit(old, ends, &faces, room[k], t))
        });
        if let Some(new) = new {
            raw.edges[k] = new;
            touched[k] = true;
        }
    }
    for (k, t) in touched.iter().enumerate() {
        // Eine Kante zählt auch, wenn nur ihre Ecke auf sie gezogen wurde.
        let corner = gaps[k] > 0.0 && end_gap(raw, &raw.edges[k]) <= NURBS_EDGE_TOL;
        if *t && offs[k] > linear || corner {
            healed.edges += 1;
            healed.off_mm = healed.off_mm.max(offs[k]).max(gaps[k]);
        }
    }
    Some(healed)
}
