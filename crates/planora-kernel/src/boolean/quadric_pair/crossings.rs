//! Kreuzungspunkte exakter Schnittkurven untereinander (Haltepunkte für den Schnittweg).

use crate::geometry::Curve;
use planora_math::{DVec3, Frame, TAU, Tolerance};

/// Abtaststellen je Kurve bei der Suche nach Kreuzungen über Abstände.
const CROSS_SAMPLES: usize = 1024;
/// Höchstzahl Gauß-Newton-Schritte je Kreuzungskandidat.
const CROSS_NEWTON_STEPS: usize = 50;

/// Kreuzungspunkte der Kurven untereinander (nicht die einer Kurve mit sich selbst), jeder
/// Punkt einmal (Abstand > `tol.linear`). Zwei Kegelschnitte (Kreis, Ellipse) in verschiedenen
/// Ebenen exakt über die Schnittgerade der Ebenen; sonst über Abstände: Abtasten der einen Kurve,
/// Projektion auf die andere, an örtlichen Minima Gauß-Newton auf `A(t) − B(s) = 0`, angenommen
/// bei Abstand ≤ `tol.linear`.
pub(in crate::boolean) fn curve_crossings(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for (i, a) in cs.iter().enumerate() {
        for b in &cs[i + 1..] {
            // Leeres Ergebnis des Kegelschnitt-Wegs (etwa Rundung bei fast gleichen Ebenen):
            // zur Sicherheit noch über Abstände suchen.
            let found = match conic_crossings(a, b, tol) {
                Some(found) if !found.is_empty() => found,
                _ => numeric_crossings(a, b, tol),
            };
            for p in found {
                if !out.iter().any(|q| q.distance(p) <= tol.linear) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Haltepunkte der Kurven eines Ergebnisses von [`super::quadric_quadric`] bzw.
/// [`super::cylinder_cylinder`] (alle Quadrikpaare): bei Kegelschnitten (zwei Ellipsen bei
/// gleichen Radien, Monge-Fall) ihre Kreuzungen über [`curve_crossings`]; bei der Acht der
/// gemeinsame Anfangspunkt zweier Schleifen (erster Kontrollpunkt, dort bitgleich; verglichen mit
/// `tol.linear`); dazu der Anfangspunkt einer Schleife, die dort einen Knick hat (Kegelspitze auf
/// der anderen Fläche, von deren Schleifen nur eine am eigenen Ast bleibt). Getrennte, glatte
/// Schleifen liefern nichts. Nur für die Kurven eines Paars, nicht quer über verschiedene
/// Flächenpaare.
pub(in crate::boolean) fn pair_crossings(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
    if cs.len() >= 2 && cs.iter().all(|c| conic(c).is_some()) {
        return curve_crossings(cs, tol);
    }
    let mut out: Vec<DVec3> = Vec::new();
    let add = |p: DVec3, out: &mut Vec<DVec3>| {
        if !out.iter().any(|o| o.distance(p) <= tol.linear) {
            out.push(p);
        }
    };
    let starts: Vec<DVec3> = cs
        .iter()
        .filter_map(|c| match c {
            Curve::Nurbs(n) => n.control_points().first().copied(),
            _ => None,
        })
        .collect();
    for (i, p) in starts.iter().enumerate() {
        for q in &starts[i + 1..] {
            if p.distance(*q) <= tol.linear {
                add(*p, &mut out);
            }
        }
    }
    for c in cs {
        if let Curve::Nurbs(n) = c
            && let Some(p) = corner_start(n.control_points(), tol)
        {
            add(p, &mut out);
        }
    }
    out
}

/// Anfangspunkt einer geschlossenen Kette (erster und letzter Kontrollpunkt höchstens
/// `tol.linear` auseinander), wenn die Tangenten dort um mehr als `√tol.angular` auseinanderlaufen
/// (Knick; die Schwelle wie bei fast parallelen Ebenen in `conic_crossings`). Eine glatt
/// geschlossene Schleife hat an beiden Enden dieselbe Tangente (C1-Kette aus demselben
/// Stützpunkt).
fn corner_start(cp: &[DVec3], tol: &Tolerance) -> Option<DVec3> {
    let [first, second, .., before, last] = cp else {
        return None;
    };
    if first.distance(*last) > tol.linear {
        return None;
    }
    let (out_dir, in_dir) = (
        (*second - *first).try_normalize()?,
        (*last - *before).try_normalize()?,
    );
    (out_dir.distance(in_dir) > tol.angular.sqrt()).then_some(*first)
}

/// Rahmen und Halbachsen eines Kegelschnitts (Kreis als Ellipse mit gleichen Halbachsen).
fn conic(c: &Curve) -> Option<(&Frame, f64, f64)> {
    match c {
        Curve::Circle { frame, radius } => Some((frame, *radius, *radius)),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => Some((frame, *major, *minor)),
        _ => None,
    }
}

/// Abstand eines Punktes zur Kurve über ihre Projektion.
fn curve_off(c: &Curve, p: DVec3) -> f64 {
    c.point(c.project(p)).distance(p)
}

/// Kreuzungen zweier Kegelschnitte in verschiedenen Ebenen: Schnittgerade der Ebenen mit dem
/// ersten Kegelschnitt (quadratische Gleichung), behalten, was auch auf dem zweiten liegt.
/// `None`, wenn eine Kurve kein Kegelschnitt ist oder die Ebenen fast parallel sind
/// (`|n₁ × n₂| ≤ √tol.angular`).
fn conic_crossings(a: &Curve, b: &Curve, tol: &Tolerance) -> Option<Vec<DVec3>> {
    let (fa, ma, na) = conic(a)?;
    let (fb, _, _) = conic(b)?;
    let n1 = fa.x.cross(fa.y).normalize();
    let n2 = fb.x.cross(fb.y).normalize();
    let u = n1.cross(n2);
    // Fast gleiche Ebenen: Die Schnittgerade ist dort schlecht bestimmt (ihr Fehler wächst mit
    // 1/|u|²); unterhalb √tol.angular sucht der Weg über Abstände.
    if u.length().is_nan() || u.length() <= tol.angular.sqrt() {
        return None;
    }
    // Punkt auf der Schnittgeraden: (d1 (n2 × u) + d2 (u × n1)) / |u|².
    let (d1, d2) = (n1.dot(fa.origin), n2.dot(fb.origin));
    let p0 = (n2.cross(u) * d1 + u.cross(n1) * d2) / u.length_squared();
    let u = u.normalize();
    // Gerade p0 + λ u in den Koordinaten des ersten Kegelschnitts, auf den Einheitskreis skaliert.
    let (xa, ya) = (fa.x.normalize(), fa.y.normalize());
    let q = p0 - fa.origin;
    let (x0, y0) = (q.dot(xa) / ma, q.dot(ya) / na);
    let (ex, ey) = (u.dot(xa) / ma, u.dot(ya) / na);
    let qa = ex * ex + ey * ey;
    let qb = x0 * ex + y0 * ey;
    let qc = x0 * x0 + y0 * y0 - 1.0;
    let disc = qb * qb - qa * qc;
    let lambdas = if disc > 0.0 {
        let s = disc.sqrt();
        vec![(-qb - s) / qa, (-qb + s) / qa]
    } else {
        // Keine oder doppelte Nullstelle: der nächste Punkt der Geraden, falls er berührt.
        vec![-qb / qa]
    };
    Some(
        lambdas
            .into_iter()
            .map(|l| p0 + u * l)
            .filter(|p| curve_off(a, *p) <= tol.linear && curve_off(b, *p) <= tol.linear)
            .collect(),
    )
}

/// Parameterbereich zum Abtasten: Kreis und Ellipse eine Periode, NURBS ihr Bereich, Gerade
/// keiner.
fn sample_range(c: &Curve) -> Option<(f64, f64)> {
    match c {
        Curve::Line { .. } => None,
        Curve::Circle { .. } | Curve::Ellipse { .. } => Some((0.0, TAU)),
        Curve::Nurbs(n) => Some(n.domain()),
    }
}

/// Kreuzungen zweier beliebiger Kurven über Abstände (siehe [`curve_crossings`]).
fn numeric_crossings(a: &Curve, b: &Curve, tol: &Tolerance) -> Vec<DVec3> {
    let (a, b, (t0, t1)) = match (sample_range(a), sample_range(b)) {
        (Some(r), _) => (a, b, r),
        (None, Some(r)) => (b, a, r),
        (None, None) => return line_line_crossing(a, b, tol).into_iter().collect(),
    };
    let closed = a.period().is_some();
    let n = CROSS_SAMPLES;
    let ts: Vec<f64> = (0..=n)
        .map(|k| t0 + (t1 - t0) * k as f64 / n as f64)
        .collect();
    let dist: Vec<f64> = ts
        .iter()
        .map(|&t| {
            let p = a.point(t);
            b.point(b.project(p)).distance(p)
        })
        .collect();
    let mut out: Vec<DVec3> = Vec::new();
    for k in 0..=n {
        // Örtliches Minimum (bei geschlossenen Kurven über die Naht; die letzte Stelle ist dort
        // die erste).
        if closed && k == n {
            continue;
        }
        let prev = match k {
            0 if closed => dist[n - 1],
            0 => f64::INFINITY,
            _ => dist[k - 1],
        };
        let next = if k == n { f64::INFINITY } else { dist[k + 1] };
        if !(dist[k] <= prev && dist[k] <= next) {
            continue;
        }
        if let Some(p) = refine_crossing(a, b, ts[k], (t0, t1), closed, tol)
            && !out.iter().any(|q| q.distance(p) <= tol.linear)
        {
            out.push(p);
        }
    }
    out
}

/// Gauß-Newton auf `A(t) − B(s) = 0` ab `A(t)` und dessen Projektion auf B. Liefert die Mitte
/// beider Punkte, wenn ihr Abstand ≤ `tol.linear` wird (bei offenem A nur innerhalb des
/// Bereichs).
fn refine_crossing(
    a: &Curve,
    b: &Curve,
    t_start: f64,
    (t0, t1): (f64, f64),
    closed: bool,
    tol: &Tolerance,
) -> Option<DVec3> {
    let mut t = t_start;
    let mut s = b.project(a.point(t));
    let mut best: Option<(f64, DVec3)> = None;
    for _ in 0..CROSS_NEWTON_STEPS {
        if !closed {
            t = t.clamp(t0, t1);
        }
        let (pa, pb) = (a.point(t), b.point(s));
        let f = pa - pb;
        let gap = f.length();
        if gap <= tol.linear && best.is_none_or(|(g, _)| gap < g) {
            best = Some((gap, (pa + pb) * 0.5));
        }
        let (da, db) = (a.tangent(t), b.tangent(s));
        let (a11, a12, a22) = (da.dot(da), -da.dot(db), db.dot(db));
        let (r1, r2) = (-da.dot(f), db.dot(f));
        let det = a11 * a22 - a12 * a12;
        if det.is_nan() || det.abs() <= f64::EPSILON * a11 * a22 {
            break;
        }
        let dt = (r1 * a22 - a12 * r2) / det;
        let ds = (a11 * r2 - a12 * r1) / det;
        t += dt;
        s += ds;
        if !(t.is_finite() && s.is_finite()) {
            break;
        }
        if dt.abs() <= f64::EPSILON * (1.0 + t.abs()) && ds.abs() <= f64::EPSILON * (1.0 + s.abs())
        {
            break;
        }
    }
    best.map(|(_, p)| p)
}

/// Kreuzung zweier Geraden: Mitte der nächsten Punkte, wenn diese höchstens `tol.linear`
/// auseinander liegen (parallele Geraden: keine).
fn line_line_crossing(a: &Curve, b: &Curve, tol: &Tolerance) -> Option<DVec3> {
    let (
        Curve::Line {
            origin: oa,
            dir: da,
        },
        Curve::Line {
            origin: ob,
            dir: db,
        },
    ) = (a, b)
    else {
        return None;
    };
    let c = da.dot(*db);
    // |d_a × d_b|² statt 1 − c² (ohne Auslöschung bei fast parallelen Geraden).
    let denom = da.cross(*db).length_squared();
    if denom.is_nan() || denom <= tol.angular * tol.angular {
        return None;
    }
    let w = *oa - *ob;
    let (d, e) = (da.dot(w), db.dot(w));
    let pa = *oa + *da * ((c * e - d) / denom);
    let pb = *ob + *db * ((e - c * d) / denom);
    (pa.distance(pb) <= tol.linear).then(|| (pa + pb) * 0.5)
}
