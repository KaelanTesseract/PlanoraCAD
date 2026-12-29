use super::compare::shortcuts;
use super::seg::{
    SOUND_BOX_SLACK, Seg, box_distance, box_gap, boxes_distance, curve_sample_count, golden_min,
    union_box,
};
use crate::geometry::{Curve, Surface, curve_is_freeform};
use crate::validate::edge_surface_tol;
use planora_math::{DVec3, TAU, Tolerance};
use std::cell::Cell;

/// Nullstellen, deren Parameter näher beieinander liegen, sind eine.
const SAME_ROOT: f64 = 1e-7;
/// Dasselbe für Berührungen: Ein Extremum ist nur auf die Wurzel der Rechengenauigkeit bestimmt.
const SAME_TOUCH: f64 = 1e-6;
/// Ein Extremum so nah am Rand seines Bereichs (Anteil) liegt auf dem Rand.
const ON_BORDER: f64 = 1e-9;
/// Treffer zweier Kurven, die näher beieinander liegen (Bruchteil der ersten Kurve), sind einer.
const SAME_HIT: f64 = 1e-6;
/// Dasselbe, bevor ein Berührpunkt neben vorhandenen Treffern zählt.
const NEAR_HIT: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    pub t: f64,
    /// Nur Berührung (kein Vorzeichenwechsel).
    pub touching: bool,
}

#[derive(Clone, Debug)]
pub enum CurveSurface {
    Roots(Vec<Root>),
    /// Die ganze Kurve liegt (innerhalb der Toleranz) auf der Fläche.
    Lies,
}

/// Höhe der Mulde über dem Extremwert, deren Mitte [`touch_centre`] nimmt, als Anteil der
/// Längentoleranz. Weit über dem Rundungsrauschen von `g` (etwa ε · Größe, bei Größe 1000 rund
/// 2e-13) und so klein, dass die Mulde schmal bleibt (bei Krümmung 1/r halbe Breite
/// `√(2 r · κ)`, ihre Unsymmetrie verschiebt die Mitte nur um O(Breite² / r)).
const TOUCH_ZONE_FACTOR: f64 = 1e-3;

/// Berührstelle einer doppelten Nullstelle, genauer als das Extremum `te` selbst: `h = ±g` ist dort
/// quadratisch, `golden_min` landet in der flachen Zone, in der `h` in Gleitkomma konstant ist
/// (Breite etwa `r · √ε`, wächst mit dem Maßstab; Handtest-Befund 4a). Die Menge `h ≤ he + κ`
/// liegt dagegen symmetrisch um die echte Berührung; ihre Ränder sind einfache Nullstellen und
/// werden genau gefunden. Reicht die Mulde bis an ein Fensterende, bleibt `te`.
fn touch_centre(lo: f64, hi: f64, te: f64, h: impl Fn(f64) -> f64, he: f64, lin: f64) -> f64 {
    let level = he + lin * TOUCH_ZONE_FACTOR;
    let above = |t: f64| h(t) - level;
    if !(above(lo) > 0.0 && above(hi) > 0.0 && above(te) <= 0.0) {
        return te;
    }
    0.5 * (bisect(lo, te, &above) + bisect(te, hi, &above))
}

/// Nullstelle von `g` zwischen `a` und `b` (Vorzeichenwechsel vorausgesetzt) durch Halbieren.
fn bisect(mut a: f64, mut b: f64, g: &impl Fn(f64) -> f64) -> f64 {
    let mut ga = g(a);
    for _ in 0..200 {
        let m = 0.5 * (a + b);
        let gm = g(m);
        if gm == 0.0 || (b - a).abs() < 1e-15 {
            return m;
        }
        if ga * gm < 0.0 {
            b = m;
        } else {
            a = m;
            ga = gm;
        }
    }
    0.5 * (a + b)
}

/// Abweichung der Parameterspanne von der Periode, bis zu der ein Stück als ganze geschlossene
/// Kurve gilt.
const FULL_PERIOD_TOL: f64 = 1e-9;

/// Eine ganze geschlossene Kurve (Vollkreis, Vollellipse, geschlossene Freiformkurve über ihre
/// ganze Periode): Anfang und Ende des Parameterbereichs sind derselbe Punkt.
fn is_closed(curve: &Curve, t0: f64, t1: f64) -> bool {
    curve
        .period()
        .is_some_and(|p| ((t1 - t0).abs() - p).abs() < FULL_PERIOD_TOL)
}

/// Schnittpunkte der Kurve auf `[t0, t1]` mit einer Fläche (Nullstellen von `F(c(t))`).
///
/// Jede Nullstelle wird genau einmal gemeldet. `touching` heißt: `g` wechselt dort das
/// Vorzeichen nicht (Berührung). Randstellen innerhalb der Toleranz zählen als ein Schnitt.
/// Bei einer geschlossenen Kurve (Vollkreis) ist die Naht keine Randstelle: sie wird nur
/// einmal gemeldet und nach dem Vorzeichen davor und dahinter eingestuft.
///
/// Freiformflächen und -kurven: `F` ist der vorzeichenbehaftete Abstand zum beschränkten
/// Flächenstück und springt an dessen Rand das Vorzeichen, ohne null zu werden. Eine durch
/// Halbieren gefundene Stelle zählt deshalb nur, wenn dort `|F|` innerhalb der Toleranz liegt;
/// für analytische Flächen bleibt alles wie bisher.
pub fn curve_surface_roots(
    curve: &Curve,
    t0: f64,
    t1: f64,
    surface: &Surface,
    tol: &Tolerance,
) -> CurveSurface {
    if !t0.is_finite() || !t1.is_finite() {
        return CurveSurface::Roots(Vec::new());
    }
    // Freiformkurven nach ihrer Gestalt (ihr Parameterbereich ist oft nur [0, 1]), sonst wie bisher
    // nach der Breite des Parameterbereichs.
    let n = curve_sample_count(curve, t0, t1, 64, 64);
    // Freiformflächen: Fußpunkt des vorigen Auswertepunkts als Startwert (geprüft, siehe
    // `Surface::implicit_hinted`); analytische Flächen: unverändert `implicit`.
    let hint = Cell::new(None);
    let g = |t: f64| surface.implicit_hinted(curve.point(t), &hint);
    let ts: Vec<f64> = (0..=n)
        .map(|i| t0 + (t1 - t0) * i as f64 / n as f64)
        .collect();
    let gs: Vec<f64> = ts.iter().map(|&t| g(t)).collect();
    // „Liegt auf der Fläche“: mit Freiformbeteiligten gilt die größere Toleranz.
    let lin = edge_surface_tol(curve, surface, tol);
    if gs.iter().all(|v| v.abs() <= lin) {
        return CurveSurface::Lies;
    }
    let closed = is_closed(curve, t0, t1);
    // Periode für das Zurückfalten an der Naht (nur bei geschlossenen Kurven gebraucht).
    let period = curve.period().unwrap_or(TAU);
    let dir = if t1 >= t0 { 1.0 } else { -1.0 };
    // Bei Freiformbeteiligten ist `g` am Rand eines beschränkten Flächenstücks unstetig (der
    // Fußpunkt springt auf den Rand, das Vorzeichen wechselt ohne Nullstelle). Eine halbierte
    // Stelle zählt dort nur als Schnitt, wenn sie wirklich auf der Fläche liegt.
    let numeric = curve_is_freeform(curve) || matches!(surface, Surface::Nurbs(_));
    let genuine = |t: f64| !numeric || g(t).abs() <= lin;

    let mut roots: Vec<Root> = Vec::new();
    let add = |roots: &mut Vec<Root>, t: f64, touching: bool| {
        let eps = if touching { SAME_TOUCH } else { SAME_ROOT };
        if !roots.iter().any(|r| (r.t - t).abs() < eps) {
            roots.push(Root { t, touching });
        }
    };
    // Extremum von g auf [lo, hi] mit Vorzeichen `sgn` (+1: Minimum, -1: Maximum) -> (t, g(t))
    let extremum = |lo: f64, hi: f64, sgn: f64| {
        let (t, v) = golden_min(lo, hi, |t| sgn * g(t));
        (t, sgn * v)
    };
    // Behandelt einen lokalen Extremwert von g in [lo, hi], dessen Nachbarwerte `ga`, `gb`
    // dasselbe Vorzeichen haben: Berührung (|g| <= tol) oder zwei Schnitte (Vorzeichen gedreht).
    // Liefert true, wenn der Bereich als Berührung behandelt wurde.
    let handle_extremum =
        |roots: &mut Vec<Root>, lo: f64, hi: f64, ga: f64, gb: f64, seam: bool, edge: bool| {
            let sgn = if ga + gb >= 0.0 { 1.0 } else { -1.0 };
            let (te, ge) = extremum(lo, hi, sgn);
            // Randintervall: liegt das Extremum am Rand (g monoton), gibt es hier nichts zu tun;
            // Randstellen innerhalb der Toleranz behandelt die Randstellenregel unten.
            if edge
                && ((te - lo).abs() < ON_BORDER * (hi - lo).abs()
                    || (hi - te).abs() < ON_BORDER * (hi - lo).abs())
            {
                return false;
            }
            if ge.abs() <= lin {
                let mut te = touch_centre(lo, hi, te, |t| sgn * g(t), sgn * ge, lin);
                if seam {
                    // in den Parameterbereich zurückfalten
                    if (te - t0) * dir < 0.0 {
                        te += dir * period;
                    }
                    if (te - t1).abs() < SAME_TOUCH {
                        te = t0;
                    }
                }
                add(roots, te, true);
                true
            } else {
                // `ge` hat dasselbe Vorzeichen wie die Nachbarn: kein Schnitt
                if ge * ga > 0.0 || ge * gb > 0.0 {
                    return false;
                }
                // Liegt ein Fenster-Ende exakt auf der Fläche (g == 0), ist es selbst die
                // Nullstelle; eine Halbierung bis zum Extremum fände dort keinen Vorzeichenwechsel.
                let left = if ga == 0.0 { lo } else { bisect(lo, te, &g) };
                let right = if gb == 0.0 { hi } else { bisect(te, hi, &g) };
                for t in [left, right] {
                    if !genuine(t) {
                        continue;
                    }
                    let t = if seam && (t - t0) * dir < 0.0 {
                        t + dir * period
                    } else {
                        t
                    };
                    add(roots, t, false);
                }
                false
            }
        };

    // Intervalle, die zu einer Berührung gehören, liefern keine eigenen Vorzeichenwechsel.
    let mut skip = vec![false; n];
    // Lokale Extremwerte von g ohne Vorzeichenwechsel an den Stützstellen (Berührung oder
    // zwei dicht benachbarte Schnitte innerhalb eines Abtastintervalls)
    for i in 1..n {
        let (p, c, q) = (gs[i - 1], gs[i], gs[i + 1]);
        let is_ext = (c <= p && c <= q) || (c >= p && c >= q);
        if is_ext
            && p * q >= 0.0
            && handle_extremum(&mut roots, ts[i - 1], ts[i + 1], p, q, false, false)
        {
            skip[i - 1] = true;
            skip[i] = true;
        }
    }
    // Erstes und letztes Abtastintervall einer offenen Kurve: auch dort kann ein Extremum von g
    // liegen (Berührung oder zwei Schnitte), ohne dass eine Stützstelle es verrät.
    if !closed {
        for (a, b) in [(0usize, 1usize), (n - 1, n)] {
            let (p, q) = (gs[a], gs[b]);
            if p * q >= 0.0 && handle_extremum(&mut roots, ts[a], ts[b], p, q, false, true) {
                skip[a] = true;
            }
        }
    }
    // Naht einer geschlossenen Kurve: g ist periodisch, die Naht ist keine Randstelle.
    let mut seam_crossing = false;
    if closed && n >= 2 {
        let (p, q) = (gs[n - 1], gs[1]);
        if p * q >= 0.0 {
            let step = (t1 - t0).abs() / n as f64;
            let lo = t0 - dir * step;
            let hi = t0 + dir * step;
            let (lo, hi) = if lo < hi { (lo, hi) } else { (hi, lo) };
            if handle_extremum(&mut roots, lo, hi, p, q, true, false) {
                skip[0] = true;
                skip[n - 1] = true;
            }
        } else if gs[0].abs() <= lin {
            seam_crossing = true;
        }
    }

    // Vorzeichenwechsel zwischen Stützstellen
    for i in 0..n {
        if skip[i] {
            continue;
        }
        // Randstelle innerhalb der Toleranz: gilt selbst als der Schnitt (siehe unten)
        if (i == 0 && gs[0].abs() <= lin) || (i == n - 1 && gs[n].abs() <= lin) {
            continue;
        }
        if gs[i] * gs[i + 1] < 0.0 {
            let t = bisect(ts[i], ts[i + 1], &g);
            if genuine(t) {
                add(&mut roots, t, false);
            }
        } else if gs[i] == 0.0 && i > 0 && gs[i - 1] * gs[i + 1] < 0.0 {
            add(&mut roots, ts[i], false);
        }
    }
    // Randstellen, die innerhalb der Toleranz auf der Fläche liegen (ein einziger Schnitt, auch
    // wenn die Kurve gleich dahinter das Vorzeichen wechselt). Bei geschlossenen Kurven nur,
    // wenn die Naht wirklich durchquert wird; eine Berührung an der Naht steht schon oben.
    if closed {
        if seam_crossing {
            add(&mut roots, ts[0], false);
        }
    } else {
        for &i in &[0usize, n] {
            if gs[i].abs() <= lin {
                add(&mut roots, ts[i], false);
            }
        }
    }
    roots.sort_by(|a, b| a.t.total_cmp(&b.t));
    CurveSurface::Roots(roots)
}

/// Schnittpunkte zweier Kurvenstücke als Bruchteile `(f_a, f_b)`. Überlappen die Stücke
/// auf einer Strecke, werden die Enden der Überlappung geliefert.
///
/// Es wird in beide Richtungen abgetastet (a gegen b und b gegen a), damit auch ein kleines
/// Stück gegen ein sehr langes nicht zwischen den Stützstellen hindurchrutscht.
pub fn seg_intersections(a: &Seg, b: &Seg, tol: &Tolerance) -> Vec<(f64, f64)> {
    if ![a.t0, a.t1, b.t0, b.t1].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    // Jeder Treffer verlangt einen gefundenen Abstand ≤ `tol.linear`, und der gefundene Abstand
    // ist nie kleiner als der Abstand der sicheren Hüllquader: Liegen diese weiter auseinander,
    // gibt es keinen Treffer (spart die teure Abtastung; das Ergebnis bleibt gleich).
    // Erst die billigen Hüllen (ganze Kurve), dann die engeren der Bézier-Stücke (je Stück einmal).
    // Bewusst `Curve::Nurbs` statt `curve_is_freeform`: Es geht um die Darstellung, nicht um die
    // Toleranz. Die Hülle einer NURBS-Kurve kommt aus ihren Kontrollpunkten und braucht keinen
    // Rundungszuschlag, das gilt auch für exakt gekennzeichnete Schnittkanten. Die strengere
    // Regel ist hier nur ein Vorfilter, ein Treffer verlangt danach immer `tol.linear`.
    let freeform = matches!(a.curve, Curve::Nurbs(_)) || matches!(b.curve, Curve::Nurbs(_));
    let gap = box_gap(a.sound_box(), b.sound_box());
    // Analytisch mit Rundungszuschlag (die Freiform-Prüfung bleibt wie bisher).
    if (freeform && gap > tol.linear) || gap > tol.linear + SOUND_BOX_SLACK {
        return Vec::new();
    }
    let (boxes_a, boxes_b) = (a.piece_boxes(), b.piece_boxes());
    let piece_box = |s: &Seg, bx: &Option<Vec<(DVec3, DVec3)>>| match bx {
        Some(bx) => union_box(bx),
        None => Some(s.sound_box()),
    };
    if freeform
        && let (Some(ba), Some(bb)) = (piece_box(a, &boxes_a), piece_box(b, &boxes_b))
        && box_gap(ba, bb) > tol.linear
    {
        return Vec::new();
    }
    let mut out = one_way(a, b, tol, boxes_b.as_deref());
    for (fb, fa) in one_way(b, a, tol, boxes_a.as_deref()) {
        let p = a.at(fa);
        if !out
            .iter()
            .any(|&(x, _)| a.at(x).distance(p) < 10.0 * tol.linear)
        {
            out.push((fa, fb));
        }
    }
    // Naht eines Vollkreises nicht doppelt melden (Anfang und Ende sind derselbe Punkt).
    if is_closed(&a.curve, a.t0, a.t1) {
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        if let (Some(first), Some(last)) = (out.first(), out.last())
            && out.len() > 1
            && a.at(first.0).distance(a.at(last.0)) < 10.0 * tol.linear
        {
            out.pop();
        }
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

/// Abtastung von `a` gegen `b`.
/// `b_boxes`: [`Seg::piece_boxes`] von `b` (nur bei Freiformkurven), für den sicheren Ausschluss
/// ferner Stützstellen.
fn one_way(
    a: &Seg,
    b: &Seg,
    tol: &Tolerance,
    b_boxes: Option<&[(DVec3, DVec3)]>,
) -> Vec<(f64, f64)> {
    let near = tol.linear;
    // Punktförmiges Stück: nur prüfen, ob es auf `b` liegt.
    if a.t0 == a.t1 {
        let (fb, d) = b.closest(a.start());
        return if d <= near {
            vec![(0.0, fb)]
        } else {
            Vec::new()
        };
    }
    let n = curve_sample_count(&a.curve, a.t0, a.t1, 64, 64);
    let dist = |f: f64| b.closest(a.at(f)).1;
    let reach = (a.length() / n as f64) * 2.0 + near;
    // Bei einer Freiformkurve `b` ersetzt eine sichere untere Schranke (Abstand zu den Hüllen
    // ihrer Bézier-Stücke) den gesuchten Abstand, wenn sie über `reach` liegt: Solche Stützstellen
    // entscheiden nichts (weder Lauf ≤ tol noch Minimum < reach), und jeder Vergleich mit einem
    // Nachbarn unter `reach` fällt gleich aus.
    // Geprüft: `ds` wird nur in den Läufen (`ds[..] <= near`, und `near <= reach`) und bei den
    // lokalen Minima (`ds[i] <= prev/next && ds[i] < reach`) gelesen. Ist `ds[i]` ersetzt, scheitert
    // `ds[i] < reach` mit Schranke wie mit Abstand; ist ein Nachbar ersetzt, liegen Schranke und
    // Abstand beide über `reach > ds[i]`. Verfeinerung (`bisect_dist`, `golden_min`) und `push`
    // rechnen mit `dist` bzw. `b.closest`, nie mit `ds`.
    // Mit den Abkürzungen gilt dasselbe ohne Bézier-Stücke für den sicheren Quader von `b`
    // (analytische Kurven): Er enthält die Kurvenpunkte nur bis auf Rundung, darum erst über
    // `reach + SOUND_BOX_SLACK` (wie [`Seg::surely_beyond`]); der Abstand liegt dann sicher über
    // `reach`.
    let b_box = (b_boxes.is_none() && shortcuts()).then(|| b.sound_box());
    // `a.at(f)` nur einmal je Stützstelle (Gesamtreview I2): Schranke und Abstand rechnen mit
    // demselben Punkt; `b.closest(p).1` ist genau `dist(f)`.
    let sample = |f: f64| {
        let p = a.at(f);
        if let Some(bx) = b_boxes {
            let lb = boxes_distance(bx, p);
            if lb > reach {
                return lb;
            }
        } else if let Some((lo, hi)) = b_box {
            let lb = box_distance(lo, hi, p);
            if lb > reach + SOUND_BOX_SLACK {
                return lb;
            }
        }
        b.closest(p).1
    };
    let ds: Vec<f64> = (0..=n).map(|i| sample(i as f64 / n as f64)).collect();
    let mut out: Vec<(f64, f64)> = Vec::new();
    let push = |out: &mut Vec<(f64, f64)>, fa: f64| {
        let fb = b.closest(a.at(fa)).0;
        if !out.iter().any(|(x, _)| (x - fa).abs() < SAME_HIT) {
            out.push((fa, fb));
        }
    };

    // Überlappungsstrecken: Läufe von Stützstellen, die der anderen Kurve näher als tol liegen
    let mut covered = vec![false; n + 1];
    let mut i = 0;
    while i <= n {
        if ds[i] <= near {
            let mut j = i;
            while j < n && ds[j + 1] <= near {
                j += 1;
            }
            if j - i >= 2 {
                // Ende des Laufs verfeinern (Übergang zu > tol suchen)
                let lo = if i > 0 {
                    bisect_dist(&dist, (i - 1) as f64 / n as f64, i as f64 / n as f64, near)
                } else {
                    0.0
                };
                let hi = if j < n {
                    bisect_dist(&dist, (j + 1) as f64 / n as f64, j as f64 / n as f64, near)
                } else {
                    1.0
                };
                push(&mut out, lo);
                push(&mut out, hi);
                covered[i..=j].fill(true);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    // einzelne Schnittpunkte: lokale Minima des Abstands (Überlappungen sind schon erfasst)
    for i in 0..=n {
        if covered[i] {
            continue;
        }
        let prev = if i > 0 { ds[i - 1] } else { f64::MAX };
        let next = if i < n { ds[i + 1] } else { f64::MAX };
        if ds[i] <= prev && ds[i] <= next && ds[i] < reach {
            let lo = if i > 0 {
                (i - 1) as f64 / n as f64
            } else {
                0.0
            };
            let hi = if i < n {
                (i + 1) as f64 / n as f64
            } else {
                1.0
            };
            let (fa, m) = golden_min(lo, hi, dist);
            if m <= near && !out.iter().any(|(x, _)| (x - fa).abs() < NEAR_HIT) {
                push(&mut out, fa);
            }
        }
    }
    out
}

/// Findet den Übergang des Abstands durch `level` zwischen `inside` (≤ level) und `outside` (> level).
fn bisect_dist(dist: &impl Fn(f64) -> f64, outside: f64, inside: f64, level: f64) -> f64 {
    let (mut a, mut b) = (outside, inside);
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        if dist(m) <= level {
            b = m;
        } else {
            a = m;
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::super::compare::legacy_paths_for_tests;
    use super::super::seg::testgen::{Lcg, random_segs};
    use super::*;

    /// Abtastung mit Quaderschranke gleich dem alten Weg: Zufallspaare aus Geraden, Kreis- und
    /// Ellipsenbögen, dazu überlappende Stücke derselben Kurve, an einem Ende berührende und sich
    /// kreuzende. `seg_intersections` liefert mit und ohne Abkürzungen bitgleich dasselbe.
    #[test]
    fn abtastung_schranke_gleich() {
        let tol = Tolerance::default();
        let mut rng = Lcg(0xab7a5);
        let segs: Vec<Seg> = random_segs(&mut rng, 160)
            .into_iter()
            .filter(|s| !matches!(s.curve, Curve::Nurbs(_)))
            .collect();
        let dir = |rng: &mut Lcg| {
            DVec3::new(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5).normalize_or(DVec3::X)
        };
        let gerade = |a: DVec3, b: DVec3| {
            Seg::new(
                Curve::Line {
                    origin: a,
                    dir: (b - a).normalize_or(DVec3::X),
                },
                0.0,
                a.distance(b),
            )
        };
        let mut paare: Vec<(Seg, Seg)> = Vec::new();
        for (k, s) in segs.iter().enumerate() {
            // beliebiger Partner
            paare.push((s.clone(), segs[(k * 7 + 3) % segs.len()].clone()));
            // überlappend auf derselben Kurve, auch gegenläufig
            paare.push((s.sub(0.0, 0.6), s.sub(0.4, 1.0)));
            paare.push((s.sub(0.1, 0.9), s.sub(0.7, 0.2)));
            // an einem Ende berührend: dieselbe Kurve und eine Gerade aus dem Endpunkt
            paare.push((s.sub(0.0, 0.5), s.sub(0.5, 1.0)));
            let e = s.end();
            paare.push((s.clone(), gerade(e, e + dir(&mut rng) * 3.0)));
            // kreuzend: Gerade durch einen Punkt des Stücks
            let p = s.at(0.2 + 0.6 * rng.next());
            let d = dir(&mut rng) * (0.5 + 3.0 * rng.next());
            paare.push((s.clone(), gerade(p - d, p + d)));
            // kurzes Stück gegen ein anderes nahe daran
            let q = segs[(k * 5 + 1) % segs.len()].at(rng.next());
            paare.push((gerade(q, q + dir(&mut rng) * 0.05), s.clone()));
        }
        let (mut leer, mut treffer) = (0, 0);
        for (a, b) in &paare {
            let mit = seg_intersections(a, b, &tol);
            let ohne = {
                let _alt = legacy_paths_for_tests();
                seg_intersections(a, b, &tol)
            };
            let bits = |v: &[(f64, f64)]| -> Vec<(u64, u64)> {
                v.iter().map(|(x, y)| (x.to_bits(), y.to_bits())).collect()
            };
            assert_eq!(bits(&mit), bits(&ohne), "{a:?} gegen {b:?}");
            if mit.is_empty() {
                leer += 1;
            } else {
                treffer += 1;
            }
        }
        // Voraussetzung: Treffer und Fehlanzeigen kommen beide reichlich vor.
        assert!(leer > 50 && treffer > 200, "leer {leer}, Treffer {treffer}");
    }

    /// Freiformkurve gegen Kreis (Gesamtreview I2): Die Quaderschranke des Kreises wertet die
    /// Freiformkurve je Stützstelle nur einmal aus. Mit den Abkürzungen zählt `seg_intersections`
    /// in beiden Richtungen höchstens so viele NURBS-Auswertungen wie der alte Weg, bei
    /// bitgleichem Ergebnis.
    #[test]
    fn freiform_gegen_kreis_nicht_teurer() {
        use planora_math::Frame;
        use planora_math::nurbs::{NurbsCurve, evaluations};
        use std::sync::Arc;
        let tol = Tolerance::default();
        let welle = NurbsCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                DVec3::new(-10.0, 0.0, 0.0),
                DVec3::new(-3.0, 6.0, 0.0),
                DVec3::new(3.0, -6.0, 0.0),
                DVec3::new(10.0, 0.0, 0.0),
            ],
            vec![1.0; 4],
        )
        .unwrap();
        let a = Seg::new(Curve::Nurbs(Arc::new(welle)), 0.0, 1.0);
        let b = Seg::new(
            Curve::Circle {
                frame: Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
                radius: 2.0,
            },
            0.0,
            TAU,
        );
        let bits = |v: &[(f64, f64)]| -> Vec<(u64, u64)> {
            v.iter().map(|(x, y)| (x.to_bits(), y.to_bits())).collect()
        };
        for (x, y) in [(&a, &b), (&b, &a)] {
            let n0 = evaluations();
            let ohne = {
                let _alt = legacy_paths_for_tests();
                seg_intersections(x, y, &tol)
            };
            let n_ohne = evaluations() - n0;
            let n0 = evaluations();
            let mit = seg_intersections(x, y, &tol);
            let n_mit = evaluations() - n0;
            assert_eq!(bits(&mit), bits(&ohne));
            // Voraussetzung: die Welle kreuzt den Kreis zweimal.
            assert_eq!(mit.len(), 2, "{mit:?}");
            assert!(n_mit <= n_ohne, "shortcuts {n_mit}, legacy {n_ohne}");
        }
    }
}
