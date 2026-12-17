//! Exakte Schnittkurven zweier Quadriken (TP 6). Stufe 1: zwei Zylinder mit nicht parallelen
//! Achsen (Querbohrung, außermittige und schräge Bohrung, Streifschnitt, Berührung).
//!
//! Rechenweg: Mantellinie von A bei θ, `P(θ, h) = o_a + r_a (cos θ x_a + sin θ y_a) + h z_a`.
//! Abstand² zur Achse von B gleich `r_b²` ergibt `α h² + β(θ) h + γ(θ) = 0` mit
//! `α = 1 − (z_a·z_b)²`. Die Nullstellen von `D(θ) = β² − 4αγ` teilen den Umfang in Bereiche;
//! in einem Bereich mit `D > 0` gibt es zwei Äste `h±(θ)`, die sich an einfachen Nullstellen
//! treffen (Wende). Eine doppelte Nullstelle mit `D ≥ 0` beiderseits ist ein Berührpunkt im
//! Inneren der Kurve (Acht): dort wird geteilt, jede Schleife beginnt und endet im Berührpunkt.
//! Eine doppelte Nullstelle mit `D ≤ 0` beiderseits ist eine reine Berührung.
//! Singulär sind gleiche Radien mit sich schneidenden Achsen (T-Stück, Kreuzstück, TP 6 Task 4):
//! dort ist der Schnitt zwei Ellipsen in den Winkelhalbierenden-Ebenen der Achsen; sie werden vor
//! der Bereichsbildung erkannt und direkt ausgegeben.
//!
//! Die Stützpunkte liegen exakt auf beiden Flächen, ihre Tangenten (`n_a × n_b`) sind exakt.
//! Die Kurve ist eine C1-Kette kubischer Hermite-Stücke (B-Spline Grad 3 mit doppelten
//! Innenknoten), adaptiv geteilt, bis jedes Stück an drei inneren Stellen auf beiden Zylindern
//! liegt; danach Prüfung der ganzen Kurve zwischen den Stützpunkten. Reicht sie nicht, wird
//! dichter geteilt, bis `MAX_EXACT_POINTS` erreicht ist; dann Rückfall (`Unsupported`).
//! `NurbsCurve::fit` taugt hier nicht: er ist auf 512 Kontrollpunkte begrenzt und schwingt nahe
//! dieser Grenze zwischen den Stützpunkten weit aus.

use super::surfsurf::SurfaceIntersection;
use crate::geometry::Curve;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, Frame, TAU, Tolerance};

/// Höchstzahl Stützpunkte je Schleife. Die Kurve hat doppelt so viele Kontrollpunkte (C1-Kette
/// kubischer Stücke); 1024 Stützpunkte ergeben höchstens 2048 Kontrollpunkte, die Hälfte der
/// Grenze `MAX_CONTROL_POINTS` von `planora-math`, und halten die Auswertung der Kanten günstig.
/// Belegt im Test `quadric_cylinders`: die Prüffälle brauchen weit weniger (siehe Bericht zu
/// TP 6 Task 3); darüber Rückfall auf den numerischen Weg.
pub const MAX_EXACT_POINTS: usize = 1024;
/// Gleiche Stücke auf dem Umfang für die Suche nach Nullstellen von `D(θ)`.
const ROOT_SAMPLES: usize = 4096;
/// Anfangszahl der Abschnitte je Aststück.
const START_SEGMENTS: usize = 16;
/// Größte Tiefe der Halbierung eines Abschnitts.
const MAX_DEPTH: u32 = 40;
/// Größter Winkel zwischen den Tangenten an beiden Enden eines kubischen Stücks (Radiant);
/// hält die Stücke kurz genug, dass die Prüfung an drei Stellen den Fehler sicher erfasst.
const MAX_TURN: f64 = std::f64::consts::FRAC_PI_4;
/// Schranke für die Prüfung eines Stücks an drei inneren Stellen (Anteil von `tol.linear`);
/// wird geviertelt, wenn die Prüfung der ganzen Kurve scheitert.
const PIECE_FACTOR: f64 = 0.25;
/// Teiler der Stückschranke je Verfeinerung.
const PIECE_REFINE: f64 = 4.0;
/// Geforderte Genauigkeit zwischen den Stützpunkten (Anteil von `tol.linear`).
const ACCURACY_FACTOR: f64 = 0.5;
/// Ein Extremwert von `D` gilt als doppelte Nullstelle (Berührung), wenn die Mantellinie dort
/// höchstens so weit (Anteil von `tol.linear`) neben B liegt bzw. in B eindringt.
const TOUCH_FACTOR: f64 = 0.25;
/// Mindestzahl Prüfstellen je Kurve (zwischen den Stützpunkten).
const VERIFY_SAMPLES: usize = 1000;
/// Prüfstellen je kubischem Stück (für lange Kurven mit vielen Stücken).
const VERIFY_PER_PIECE: usize = 8;
/// Schritt im Abtastparameter `u ∈ [0, 1]` für die Laufrichtung der Tangente (nur das
/// Vorzeichen wird verwendet).
const DIRECTION_STEP: f64 = 1e-6;
/// Höchstzahl Schritte der Bisektion bzw. des Goldenen Schnitts.
const MAX_ITER: usize = 200;
/// Höchstzahl Newton-Schritte beim Nachschärfen eines Extremwerts.
const NEWTON_STEPS: usize = 8;

thread_local! {
    /// Zahl der Nullstellenpaare, die nur das Nachschärfen eines Extremwerts fand (alle Proben
    /// gleichsinnig); zeigt den Tests, dass dieser Zweig lief.
    static HIDDEN_PAIRS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Zähler der Nullstellenpaare zwischen gleichsinnigen Proben in diesem Thread (nur für Tests).
pub fn hidden_root_pairs() -> usize {
    HIDDEN_PAIRS.with(|n| n.get())
}

/// Schnitt zweier Zylinder mit nicht parallelen Achsen: `Curves` (geschlossene, als exakt
/// gekennzeichnete NURBS-Kurven; bei gleichen Radien und sich schneidenden Achsen zwei
/// vollständige `Curve::Ellipse`, die sich kreuzen), `Touch`, `None` oder `Unsupported`
/// (Rückfall auf den numerischen Weg: Achsen fast parallel, Berühren und Schneiden zugleich,
/// mehrere Berührpunkte auf einer Kurve, Genauigkeit nicht erreicht).
///
/// Jede Schleife ist geschlossen: erster und letzter Kontrollpunkt sind bitgleich (bei der Acht
/// ist es der Berührpunkt `P(θ_V, −β/2α)`). `point()` an den Enden des Parameterbereichs trifft
/// diesen Punkt nur bis auf ein ulp (Auswertung der Basisfunktionen).
pub(super) fn cylinder_cylinder(
    fa: &Frame,
    ra: f64,
    fb: &Frame,
    rb: f64,
    tol: &Tolerance,
) -> SurfaceIntersection {
    cylinder_cylinder_counted(fa, ra, fb, rb, tol).0
}

/// Wie [`cylinder_cylinder`], dazu die größte Zahl Stützpunkte einer Schleife.
pub(super) fn cylinder_cylinder_counted(
    fa: &Frame,
    ra: f64,
    fb: &Frame,
    rb: f64,
    tol: &Tolerance,
) -> (SurfaceIntersection, usize) {
    // Abgetastet wird der dünnere Zylinder: bei ihm läuft der Schnitt über einen großen Teil
    // des Umfangs (eine dünne Bohrung belegt auf der Welle nur einen schmalen Winkel).
    let pair = if ra <= rb {
        Pair::new(fa, ra, fb, rb)
    } else {
        Pair::new(fb, rb, fa, ra)
    };
    if !(ra > 0.0 && rb > 0.0) || pair.alpha.sqrt() <= tol.angular {
        return (SurfaceIntersection::Unsupported, 0);
    }
    // Singulärer Fall (T-Stück, Kreuzstück) vor der Bereichsbildung: dort entartet D(θ).
    if let Some(res) = equal_radii_ellipses(&pair, fa, ra, fb, rb, tol) {
        return (res, 0);
    }
    let Some(roots) = pair.events(tol) else {
        return (SurfaceIntersection::Unsupported, 0);
    };
    let Some(loops) = pair.loops(&roots) else {
        return (SurfaceIntersection::Unsupported, 0);
    };
    if loops.is_empty() {
        return if roots.touches.is_empty() {
            (SurfaceIntersection::None, 0)
        } else {
            (SurfaceIntersection::Touch, 0)
        };
    }
    if !roots.touches.is_empty() {
        // Schneiden und Berühren zugleich.
        return (SurfaceIntersection::Unsupported, 0);
    }
    let mut curves = Vec::with_capacity(loops.len());
    let mut most = 0;
    for l in &loops {
        match pair.build(l, tol) {
            Some((c, n)) => {
                most = most.max(n);
                curves.push(Curve::nurbs(c.with_exact_quadric()));
            }
            None => return (SurfaceIntersection::Unsupported, most),
        }
    }
    (SurfaceIntersection::Curves(curves), most)
}

/// Art einer Nullstelle von `D` auf dem Umfang.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Einfache Nullstelle: die Äste `h+` und `h−` treffen sich (Wende).
    Simple,
    /// Doppelte Nullstelle mit `D ≥ 0` beiderseits: Berührpunkt im Inneren (Acht).
    Vertex,
}

/// Nullstellen von `D` und reine Berührpunkte.
struct Roots {
    /// Nach θ in `[0, 2π)` geordnet.
    events: Vec<(f64, Kind)>,
    /// Doppelte Nullstellen mit `D ≤ 0` beiderseits.
    touches: Vec<f64>,
    /// `D > 0` überall (nur aussagekräftig ohne Ereignisse).
    positive: bool,
}

/// Ende eines Bereichs, für die Wahl der Abbildung `u → θ`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    Simple,
    Vertex,
    /// Ast ohne Nullstelle (ganzer Umfang, periodisch).
    Free,
}

/// Ein Stück eines Astes: θ von `t0` nach `t1` (`t1 > t0`, ggf. über 2π hinaus), oberer oder
/// unterer Ast; `reverse` läuft von `t1` nach `t0`.
#[derive(Clone, Copy, Debug)]
struct Piece {
    t0: f64,
    t1: f64,
    e0: End,
    e1: End,
    upper: bool,
    reverse: bool,
}

/// Eine geschlossene Schleife aus einem oder zwei Aststücken.
type Loop = Vec<Piece>;

struct Pair {
    oa: DVec3,
    xa: DVec3,
    ya: DVec3,
    za: DVec3,
    ra: f64,
    ob: DVec3,
    zb: DVec3,
    rb: f64,
    /// `1 − (z_a·z_b)²`.
    alpha: f64,
    /// Anteil von `z_a` senkrecht zu `z_b`.
    pz: DVec3,
}

impl Pair {
    fn new(fa: &Frame, ra: f64, fb: &Frame, rb: f64) -> Pair {
        let zb = fb.z.normalize();
        let za = fa.z.normalize();
        let pz = za - zb * za.dot(zb);
        Pair {
            oa: fa.origin,
            xa: fa.x.normalize(),
            ya: fa.y.normalize(),
            za,
            ra,
            ob: fb.origin,
            zb,
            rb,
            alpha: pz.length_squared(),
            pz,
        }
    }

    fn perp(&self, v: DVec3) -> DVec3 {
        v - self.zb * v.dot(self.zb)
    }

    /// `β(θ)` und `γ(θ)`.
    fn coeffs(&self, t: f64) -> (f64, f64) {
        let (s, c) = t.sin_cos();
        let pd = self.perp(self.oa - self.ob + (self.xa * c + self.ya * s) * self.ra);
        (
            2.0 * pd.dot(self.pz),
            pd.length_squared() - self.rb * self.rb,
        )
    }

    fn disc(&self, t: f64) -> f64 {
        let (b, g) = self.coeffs(t);
        b * b - 4.0 * self.alpha * g
    }

    /// `D'(θ)` und `D''(θ)`.
    fn disc_derivs(&self, t: f64) -> (f64, f64) {
        let (s, c) = t.sin_cos();
        let rad = (self.xa * c + self.ya * s) * self.ra;
        let pd = self.perp(self.oa - self.ob + rad);
        let pd1 = self.perp((self.ya * c - self.xa * s) * self.ra);
        let pd2 = self.perp(-rad);
        let b = 2.0 * pd.dot(self.pz);
        let b1 = 2.0 * pd1.dot(self.pz);
        let b2 = 2.0 * pd2.dot(self.pz);
        let g1 = 2.0 * pd.dot(pd1);
        let g2 = 2.0 * (pd1.length_squared() + pd.dot(pd2));
        (
            2.0 * b * b1 - 4.0 * self.alpha * g1,
            2.0 * (b1 * b1 + b * b2) - 4.0 * self.alpha * g2,
        )
    }

    /// Abstand der Mantellinie bei θ zum Mantel von B (negativ: sie dringt ein), aus `D`.
    fn gap(&self, d: f64) -> f64 {
        (self.rb * self.rb - d / (4.0 * self.alpha)).max(0.0).sqrt() - self.rb
    }

    /// Höhe auf dem oberen bzw. unteren Ast; `meet` erzwingt den Treffpunkt `−β / 2α`.
    fn height(&self, t: f64, upper: bool, meet: bool) -> f64 {
        let (b, g) = self.coeffs(t);
        let d = (b * b - 4.0 * self.alpha * g).max(0.0);
        if meet || d == 0.0 {
            return -b / (2.0 * self.alpha);
        }
        // Stabile Form der Lösungsformel (keine Auslöschung).
        let q = -0.5 * (b + b.signum() * d.sqrt());
        let (h1, h2) = (q / self.alpha, g / q);
        if upper { h1.max(h2) } else { h1.min(h2) }
    }

    fn point(&self, t: f64, h: f64) -> DVec3 {
        let (s, c) = t.sin_cos();
        self.oa + (self.xa * c + self.ya * s) * self.ra + self.za * h
    }

    /// Nullstellen von `D` auf `[0, 2π)`: Vorzeichenwechsel auf `ROOT_SAMPLES` gleichen Stücken
    /// (Bisektion), Extremwerte nachgeschärft (Goldener Schnitt, dann Newton auf `D'`). Ein
    /// Extremwert, an dem die Mantellinie höchstens `TOUCH_FACTOR · tol.linear` neben B liegt
    /// oder eindringt, ist eine doppelte Nullstelle; nahe Vorzeichenwechsel gehören zu ihr.
    /// Ein Extremwert jenseits null zwischen gleichsinnigen Proben ergibt zwei Nullstellen.
    fn events(&self, tol: &Tolerance) -> Option<Roots> {
        let n = ROOT_SAMPLES;
        let step = TAU / n as f64;
        let at = |i: usize| i as f64 * step;
        let ds: Vec<f64> = (0..n).map(|i| self.disc(at(i))).collect();
        if ds.iter().any(|d| !d.is_finite()) {
            return None;
        }
        let pos = |d: f64| d > 0.0;
        let mut simple = Vec::new();
        for i in 0..n {
            if pos(ds[i]) != pos(ds[(i + 1) % n]) {
                simple.push(self.bisect(at(i), at(i + 1)));
            }
        }
        let touch = TOUCH_FACTOR * tol.linear;
        let mut vertices = Vec::new();
        let mut touches = Vec::new();
        for i in 0..n {
            let (p, c, x) = (ds[(i + n - 1) % n], ds[i], ds[(i + 1) % n]);
            let is_min = p > c && c <= x;
            let is_max = p < c && c >= x;
            if !is_min && !is_max {
                continue;
            }
            let lo = at(i) - step;
            let hi = at(i) + step;
            let t = self.extremum(lo, hi, is_min);
            let d = self.disc(t);
            if self.gap(d).abs() <= touch {
                if is_min {
                    vertices.push(t.rem_euclid(TAU));
                } else {
                    touches.push(t.rem_euclid(TAU));
                }
                continue;
            }
            // Zwei Nullstellen zwischen gleichsinnigen Proben.
            if (is_min && pos(c) && !pos(d)) || (is_max && !pos(c) && pos(d)) {
                HIDDEN_PAIRS.with(|n| n.set(n.get() + 1));
                simple.push(self.bisect(lo, t).rem_euclid(TAU));
                simple.push(self.bisect(t, hi).rem_euclid(TAU));
            }
        }
        // Vorzeichenwechsel nahe einer doppelten Nullstelle gehören zu ihr.
        let near = |a: f64, b: f64| {
            let d = (a - b).rem_euclid(TAU);
            d.min(TAU - d) <= 2.0 * step
        };
        simple.retain(|s| {
            !vertices.iter().any(|v| near(*s, *v)) && !touches.iter().any(|v| near(*s, *v))
        });
        let mut events: Vec<(f64, Kind)> = simple
            .into_iter()
            .map(|s| (s.rem_euclid(TAU), Kind::Simple))
            .chain(vertices.into_iter().map(|v| (v, Kind::Vertex)))
            .collect();
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(Roots {
            events,
            touches,
            positive: ds.iter().all(|d| pos(*d)),
        })
    }

    /// Nullstelle von `D` zwischen `a` und `b` (verschiedene Vorzeichen) per Bisektion.
    fn bisect(&self, mut a: f64, mut b: f64) -> f64 {
        let pa = self.disc(a) > 0.0;
        for _ in 0..MAX_ITER {
            let m = 0.5 * (a + b);
            if m <= a || m >= b {
                break;
            }
            if (self.disc(m) > 0.0) == pa {
                a = m;
            } else {
                b = m;
            }
        }
        0.5 * (a + b)
    }

    /// Extremwert von `D` in `[a, b]` (Minimum oder Maximum): Goldener Schnitt, dann Newton auf
    /// `D' = 0`, solange er im Bereich bleibt und `D` nicht verschlechtert.
    fn extremum(&self, mut a: f64, mut b: f64, min: bool) -> f64 {
        let f = |t: f64| {
            let d = self.disc(t);
            if min { d } else { -d }
        };
        let (lo, hi) = (a, b);
        let g = 0.5 * (5f64.sqrt() - 1.0);
        let mut c = b - g * (b - a);
        let mut d = a + g * (b - a);
        let (mut fc, mut fd) = (f(c), f(d));
        for _ in 0..MAX_ITER {
            if b - a <= f64::EPSILON * b.abs().max(1.0) {
                break;
            }
            if fc < fd {
                b = d;
                d = c;
                fd = fc;
                c = b - g * (b - a);
                fc = f(c);
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + g * (b - a);
                fd = f(d);
            }
        }
        let mut t = 0.5 * (a + b);
        let mut ft = f(t);
        for _ in 0..NEWTON_STEPS {
            let (d1, d2) = self.disc_derivs(t);
            if d2 == 0.0 || !d2.is_finite() {
                break;
            }
            let next = t - d1 / d2;
            if !(lo..=hi).contains(&next) {
                break;
            }
            let fnext = f(next);
            if fnext > ft {
                break;
            }
            let done = next == t;
            t = next;
            ft = fnext;
            if done {
                break;
            }
        }
        t
    }

    /// Schleifen aus den Nullstellen; `None`, wenn die Vorzeichenfolge nicht stimmig ist oder
    /// ein Ast zwischen zwei verschiedenen Berührpunkten läuft (singulärer Fall).
    fn loops(&self, roots: &Roots) -> Option<Vec<Loop>> {
        let ev = &roots.events;
        if ev.is_empty() {
            if !roots.positive {
                return Some(Vec::new());
            }
            let free = |upper| Piece {
                t0: 0.0,
                t1: TAU,
                e0: End::Free,
                e1: End::Free,
                upper,
                reverse: false,
            };
            return Some(vec![vec![free(true)], vec![free(false)]]);
        }
        let end = |k: Kind| match k {
            Kind::Simple => End::Simple,
            Kind::Vertex => End::Vertex,
        };
        let m = ev.len();
        // Bereich k reicht von Ereignis k bis k + 1 (über die Naht fortgesetzt).
        let span = |k: usize| {
            let t0 = ev[k].0;
            let mut t1 = ev[(k + 1) % m].0;
            if t1 <= t0 {
                t1 += TAU;
            }
            (t0, t1)
        };
        let positive: Vec<bool> = (0..m)
            .map(|k| {
                let (t0, t1) = span(k);
                self.disc(0.5 * (t0 + t1)) > 0.0
            })
            .collect();
        // Stimmigkeit: an einer einfachen Nullstelle wechselt das Vorzeichen, an einer
        // doppelten ist es beiderseits positiv.
        for k in 0..m {
            let (before, after) = (positive[(k + m - 1) % m], positive[k]);
            let ok = match ev[k].1 {
                Kind::Simple => before != after,
                Kind::Vertex => before && after,
            };
            if !ok {
                return None;
            }
        }
        let mut out = Vec::new();
        for k in 0..m {
            if !positive[k] {
                continue;
            }
            let (t0, t1) = span(k);
            let (k0, k1) = (ev[k].1, ev[(k + 1) % m].1);
            let piece = |upper, reverse| Piece {
                t0,
                t1,
                e0: end(k0),
                e1: end(k1),
                upper,
                reverse,
            };
            match (k0, k1) {
                (Kind::Simple, Kind::Simple) | (Kind::Vertex, Kind::Simple) => {
                    // Oben hin, unten zurück; beginnt bei t0 (am Berührpunkt, falls dort einer).
                    out.push(vec![piece(true, false), piece(false, true)]);
                }
                (Kind::Simple, Kind::Vertex) => {
                    // Beginnt am Berührpunkt t1: unten zurück, oben hin.
                    out.push(vec![piece(false, true), piece(true, false)]);
                }
                (Kind::Vertex, Kind::Vertex) => {
                    // Jeder Ast ist eine eigene Schleife, aber nur, wenn er am selben
                    // Berührpunkt beginnt und endet (eine doppelte Nullstelle).
                    if m != 1 {
                        return None;
                    }
                    out.push(vec![piece(true, false)]);
                    out.push(vec![piece(false, false)]);
                }
            }
        }
        Some(out)
    }

    /// θ zum Abtastparameter `u ∈ [0, 1]`. An einer einfachen Nullstelle wächst θ quadratisch
    /// mit `u` (dort ist `√D` wie `√(θ − θ₀)`, in `u` also glatt).
    fn theta(p: &Piece, u: f64) -> f64 {
        let s = match (p.e0 == End::Simple, p.e1 == End::Simple) {
            (true, true) => u * u * (3.0 - 2.0 * u),
            (true, false) => u * u,
            (false, true) => 1.0 - (1.0 - u) * (1.0 - u),
            (false, false) => u,
        };
        p.t0 + (p.t1 - p.t0) * s
    }

    /// Punkt des Stücks bei `u` (in Laufrichtung).
    fn piece_point(&self, p: &Piece, u: f64) -> DVec3 {
        let u = if p.reverse { 1.0 - u } else { u };
        let t = Self::theta(p, u);
        // An den Nullstellen treffen sich die Äste genau.
        let meet = (u == 0.0 && p.e0 != End::Free) || (u == 1.0 && p.e1 != End::Free);
        self.point(t, self.height(t, p.upper, meet))
    }

    /// Abstand eines Punktes zu beiden Zylindern (der größere).
    fn off(&self, p: DVec3) -> f64 {
        let off = |o: DVec3, z: DVec3, r: f64| {
            let w = p - o;
            ((w - z * w.dot(z)).length() - r).abs()
        };
        off(self.oa, self.za, self.ra).max(off(self.ob, self.zb, self.rb))
    }

    /// `β'(θ)`.
    fn beta_prime(&self, t: f64) -> f64 {
        let (s, c) = t.sin_cos();
        2.0 * self
            .perp((self.ya * c - self.xa * s) * self.ra)
            .dot(self.pz)
    }

    /// Stützpunkt bei `u` mit Einheitstangente in Laufrichtung.
    fn node(&self, p: &Piece, u: f64) -> Option<Node> {
        let at = self.piece_point(p, u);
        // Laufrichtung (nur das Vorzeichen zählt).
        let ahead = self.piece_point(p, (u + DIRECTION_STEP).min(1.0))
            - self.piece_point(p, (u - DIRECTION_STEP).max(0.0));
        // Liegt der Punkt am Berührpunkt, sind die Normalen parallel: einseitige Tangente aus
        // der Darstellung des Astes, `√D ≈ √(D''/2) · |θ − θ_V|`.
        let w = if p.reverse { 1.0 - u } else { u };
        let vertex = (w == 0.0 && p.e0 == End::Vertex) || (w == 1.0 && p.e1 == End::Vertex);
        let dir = if vertex {
            let t = if w == 0.0 { p.t0 } else { p.t1 };
            let side = if w == 0.0 { 1.0 } else { -1.0 };
            let sign = if p.upper { 1.0 } else { -1.0 };
            let (_, d2) = self.disc_derivs(t);
            let (s, c) = t.sin_cos();
            let dh = (-self.beta_prime(t) + sign * side * (0.5 * d2.max(0.0)).sqrt())
                / (2.0 * self.alpha);
            (self.ya * c - self.xa * s) * self.ra + self.za * dh
        } else {
            let na = self.perp_a(at - self.oa);
            let nb = self.perp(at - self.ob);
            na.cross(nb)
        };
        let dir = dir.try_normalize()?;
        let tangent = if dir.dot(ahead) < 0.0 { -dir } else { dir };
        Some(Node { u, at, tangent })
    }

    fn perp_a(&self, v: DVec3) -> DVec3 {
        v - self.za * v.dot(self.za)
    }

    /// Stützpunkte eines Stücks, adaptiv halbiert, bis jedes kubische Stück an drei inneren
    /// Stellen höchstens `limit` neben beiden Zylindern liegt und um höchstens `MAX_TURN`
    /// dreht. Der erste Punkt wird nur angehängt, wenn `out` leer ist (sonst ist er der letzte
    /// des vorigen Stücks). `None` bei mehr als `MAX_EXACT_POINTS` Punkten.
    fn sample(&self, p: &Piece, limit: f64, out: &mut Vec<Node>) -> Option<()> {
        let start: Vec<Node> = (0..=START_SEGMENTS)
            .map(|i| self.node(p, i as f64 / START_SEGMENTS as f64))
            .collect::<Option<_>>()?;
        if out.is_empty() {
            out.push(start[0]);
        }
        // Abschnitte von hinten auf den Stapel, damit sie in Laufrichtung abgearbeitet werden.
        let mut stack: Vec<(Node, Node, u32)> =
            start.windows(2).rev().map(|w| (w[0], w[1], 0)).collect();
        while let Some((a, b, depth)) = stack.pop() {
            let ok = a.tangent.angle_between(b.tangent) <= MAX_TURN && {
                let bez = hermite(&a, &b);
                [0.25, 0.5, 0.75]
                    .iter()
                    .all(|t| self.off(bezier(&bez, *t)) <= limit)
            };
            if !ok && depth < MAX_DEPTH {
                let m = self.node(p, 0.5 * (a.u + b.u))?;
                stack.push((m, b, depth + 1));
                stack.push((a, m, depth + 1));
            } else if !ok {
                return None;
            } else {
                out.push(b);
                if out.len() > MAX_EXACT_POINTS {
                    return None;
                }
            }
        }
        Some(())
    }

    /// Größter Abstand der Kurve zu beiden Zylindern an Stellen zwischen den Stützpunkten.
    fn worst(&self, c: &NurbsCurve, pieces: usize) -> f64 {
        let (a, b) = c.domain();
        let k = VERIFY_SAMPLES.max(VERIFY_PER_PIECE * pieces);
        (0..k)
            .map(|i| self.off(c.point(a + (b - a) * (i as f64 + 0.5) / k as f64)))
            .fold(
                0.0,
                |m, e| if e.is_nan() { f64::INFINITY } else { m.max(e) },
            )
    }

    /// Kurve einer Schleife: abtasten, C1-Kette bauen, zwischen den Stützpunkten prüfen; bei
    /// Misserfolg dichter teilen. Liefert die Kurve und die Zahl der Stützpunkte.
    fn build(&self, l: &Loop, tol: &Tolerance) -> Option<(NurbsCurve, usize)> {
        let mut limit = PIECE_FACTOR * tol.linear;
        loop {
            let mut nodes = Vec::new();
            for p in l {
                self.sample(p, limit, &mut nodes)?;
            }
            // Geschlossen: der letzte Punkt ist genau der erste.
            let first = nodes.first()?.at;
            nodes.last_mut()?.at = first;
            let curve = chain(&nodes)?;
            if self.worst(&curve, nodes.len() - 1) <= ACCURACY_FACTOR * tol.linear {
                return Some((curve, nodes.len()));
            }
            limit /= PIECE_REFINE;
        }
    }
}

/// Stützpunkt mit Abtastparameter, Ort und Einheitstangente in Laufrichtung.
#[derive(Clone, Copy, Debug)]
struct Node {
    u: f64,
    at: DVec3,
    tangent: DVec3,
}

/// Länge der Parameterspanne eines Stücks zwischen zwei Stützpunkten: Bogenlänge des Kreises
/// durch beide Punkte mit dem Tangentenwinkel `φ` (`Sehne / cos²(φ/4)` entspricht der
/// Hebellänge `Sehne / (3 cos²(φ/4))` des Bézier-Kreisbogens, also Spanne = 3 · Hebel).
fn span(a: &Node, b: &Node) -> f64 {
    let phi = a.tangent.angle_between(b.tangent);
    let c = (0.25 * phi).cos();
    a.at.distance(b.at) / (c * c)
}

/// Bézier-Punkte des kubischen Hermite-Stücks von `a` nach `b`.
fn hermite(a: &Node, b: &Node) -> [DVec3; 4] {
    let lever = span(a, b) / 3.0;
    [
        a.at,
        a.at + a.tangent * lever,
        b.at - b.tangent * lever,
        b.at,
    ]
}

fn bezier(p: &[DVec3; 4], t: f64) -> DVec3 {
    let s = 1.0 - t;
    p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
}

/// C1-Kette der Hermite-Stücke als B-Spline Grad 3 mit doppelten Innenknoten: Kontrollpunkte
/// sind die inneren Bézier-Punkte, die Stützpunkte liegen auf den Verbindungen (Verhältnis der
/// Spannen, da beide Hebel ein Drittel der jeweiligen Spanne sind).
fn chain(nodes: &[Node]) -> Option<NurbsCurve> {
    let n = nodes.len().checked_sub(1).filter(|n| *n >= 1)?;
    let mut knots = vec![0.0; 4];
    let mut control = vec![nodes[0].at];
    let mut t = 0.0;
    for (k, w) in nodes.windows(2).enumerate() {
        let bez = hermite(&w[0], &w[1]);
        control.push(bez[1]);
        control.push(bez[2]);
        t += span(&w[0], &w[1]);
        if k + 1 < n {
            knots.push(t);
            knots.push(t);
        }
    }
    control.push(nodes[n].at);
    knots.extend([t; 4]);
    let weights = vec![1.0; control.len()];
    NurbsCurve::new(3, knots, control, weights).ok()
}

/// Singulärer Fall: Achsen schneiden sich (Abstand ≤ `tol.linear`), Radien gleich (Unterschied
/// ≤ `tol.linear`). Aus `(p·z_a)² = (p·z_b)²` (Ursprung im Achsschnittpunkt) folgen die beiden
/// Winkelhalbierenden-Ebenen mit den Normalen `z_a ∓ z_b`; jede schneidet den Zylinder in einer
/// vollständigen Ellipse. Kleine Halbachse `r` entlang `z_a × z_b`, große Halbachse
/// `r / |d × z_a|` entlang `d = z_a ± z_b` (also `r / sin(φ/2)` bzw. `r / cos(φ/2)`).
///
/// `None`: nicht singulär oder die Ellipsen verfehlen an einer der `VERIFY_SAMPLES` Prüfstellen
/// die Genauigkeit (Lage am Rand der Toleranz); dann rechnet der allgemeine Weg. Sonst die zwei
/// Ellipsen.
fn equal_radii_ellipses(
    pair: &Pair,
    fa: &Frame,
    ra: f64,
    fb: &Frame,
    rb: f64,
    tol: &Tolerance,
) -> Option<SurfaceIntersection> {
    if (ra - rb).abs() > tol.linear {
        return None;
    }
    let (za, zb) = (fa.z.normalize(), fb.z.normalize());
    // Nächste Punkte der beiden Achsen.
    let w = fa.origin - fb.origin;
    let (c, d, e) = (za.dot(zb), za.dot(w), zb.dot(w));
    // |z_a × z_b|² statt 1 − c²: ohne Auslöschung bei fast parallelen Achsen.
    let denom = za.cross(zb).length_squared();
    let pa = fa.origin + za * ((c * e - d) / denom);
    let pb = fb.origin + zb * ((e - c * d) / denom);
    let apart = pa.distance(pb);
    if apart.is_nan() || apart > tol.linear {
        return None;
    }
    let center = (pa + pb) * 0.5;
    let r = 0.5 * (ra + rb);
    let minor_dir = za.cross(zb).normalize();
    let mut curves = Vec::with_capacity(2);
    for dir in [za + zb, za - zb] {
        let x = dir.normalize();
        let major = r / x.cross(za).length();
        let ellipse = Curve::Ellipse {
            frame: Frame {
                origin: center,
                x,
                y: minor_dir,
                z: x.cross(minor_dir),
            },
            major,
            minor: r,
        };
        let worst = (0..VERIFY_SAMPLES)
            .map(|k| pair.off(ellipse.point(TAU * (k as f64 + 0.5) / VERIFY_SAMPLES as f64)))
            // NaN bleibt erhalten (f64::max würde ihn verschlucken).
            .fold(0.0_f64, |w, d| if d > w || d.is_nan() { d } else { w });
        if worst.is_nan() || worst > ACCURACY_FACTOR * tol.linear {
            // Lage am Rand der Toleranz: der allgemeine Weg entscheidet.
            return None;
        }
        curves.push(ellipse);
    }
    Some(SurfaceIntersection::Curves(curves))
}

/// Abtaststellen je Kurve bei der Suche nach Kreuzungen über Abstände.
const CROSS_SAMPLES: usize = 1024;
/// Höchstzahl Gauß-Newton-Schritte je Kreuzungskandidat.
const CROSS_NEWTON_STEPS: usize = 50;

/// Kreuzungspunkte der Kurven untereinander (nicht die einer Kurve mit sich selbst), jeder
/// Punkt einmal (Abstand > `tol.linear`). Zwei Kegelschnitte (Kreis, Ellipse) in verschiedenen
/// Ebenen exakt über die Schnittgerade der Ebenen; sonst über Abstände: Abtasten der einen Kurve,
/// Projektion auf die andere, an örtlichen Minima Gauß-Newton auf `A(t) − B(s) = 0`, angenommen
/// bei Abstand ≤ `tol.linear`.
pub(super) fn curve_crossings(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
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

/// Haltepunkte, an denen sich die Kurven eines Ergebnisses von [`cylinder_cylinder`] treffen:
/// bei den zwei Ellipsen (gleiche Radien, Achsen schneiden sich) ihre Kreuzungen über
/// [`curve_crossings`]; bei der Acht der gemeinsame Anfangspunkt beider Schleifen (erster
/// Kontrollpunkt, dort bitgleich; verglichen mit `tol.linear`). Getrennte Schleifen liefern
/// nichts. Nur für Kurven eines Zylinderpaars, nicht quer über verschiedene Flächenpaare.
pub(super) fn cylinder_crossings(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
    if cs.len() < 2 {
        return Vec::new();
    }
    if cs.iter().all(|c| conic(c).is_some()) {
        return curve_crossings(cs, tol);
    }
    let starts: Vec<DVec3> = cs
        .iter()
        .filter_map(|c| match c {
            Curve::Nurbs(n) => n.control_points().first().copied(),
            _ => None,
        })
        .collect();
    let mut out: Vec<DVec3> = Vec::new();
    for (i, p) in starts.iter().enumerate() {
        for q in &starts[i + 1..] {
            if p.distance(*q) <= tol.linear && !out.iter().any(|o| o.distance(*p) <= tol.linear) {
                out.push(*p);
            }
        }
    }
    out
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
