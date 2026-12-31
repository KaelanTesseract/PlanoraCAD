//! 2D-Schnitte der Striche und Teilpunkte.
//!
//! Ein Strich wird in der Ansicht als ebene Kurve `p(t) = (P(t)·ex, P(t)·ey)` betrachtet.
//! [`stroke_cross`] findet die Kreuzungen zweier Striche: geschlossen für Gerade–Gerade und
//! Gerade–Kreis/Ellipse, sonst durch Zerlegen beider Parameterbereiche und Newton.
//! [`split_params`] sammelt daraus je Strich die inneren Teilparameter: echte (transversale)
//! Kreuzungen und die Stellen, an denen Endpunkte anderer Striche auf dem Strich liegen.
//!
//! Periodische Parameter (Kreis, Ellipse, geschlossene Freiformkurve): Wurzeln werden in den
//! Bereich des Strichs verschoben; zwei Wurzeln, deren Parameter sich um eine Periode
//! unterscheiden, sind derselbe Punkt und werden einmal gemeldet.
//!
//! Gerechnet wird relativ zu einem Bezugspunkt nahe der Geometrie (siehe `Ev`), damit die
//! Rundung von der Ausdehnung `E` abhängt und nicht vom Abstand zum Ursprung – so bleibt
//! `geom_tol(E)` auch für weit verschobene Körper erreichbar.

use crate::basis::Basis;
use crate::error::DrawError;
use crate::limits::{BISECT_TOL, MAX_PAIR_TESTS, MAX_STROKES, MAX_SUBDIVISION_DEPTH, geom_tol};
use crate::stroke::Stroke;
use planora_exchange::Progress;
use planora_i18n::tr;
use planora_kernel::Curve;
use planora_math::nurbs::BezierSegment;
use planora_math::{DVec2, DVec3};
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

mod covered;

/// Vielfaches von `geom_tol`, bis zu dem zwei Punkte als derselbe gelten (Duplikate, Endpunkt
/// auf Strich, Annahme einer Newton-Wurzel).
const NEAR_FACTOR: f64 = 16.0;
/// Zerlegung endet, wenn beide Abschnitte schmaler als dieser Anteil der Strichbreite sind.
const LEAF_REL: f64 = 1e-3;
/// Höchstzahl der Newton-Schritte je Startpaar.
const NEWTON_STEPS: usize = 40;
/// Halbierungen der Schrittweite, wenn ein Newton-Schritt den Abstand vergrößert.
const NEWTON_BACKTRACK: usize = 8;
/// Schwelle für `transversal`: `|da × db| > TRANSVERSAL_REL · |da| · |db|`.
const TRANSVERSAL_REL: f64 = 1e-6;
/// Unterhalb dieses Sinus gelten zwei Geraden als parallel (keine Wurzel).
const PARALLEL_REL: f64 = 1e-12;
/// Unterhalb dieses Sinus löst Newton über die gedämpften Normalgleichungen statt direkt.
const NEWTON_DIRECT_REL: f64 = 1e-8;
/// Newton bricht bei `|F| < geom_tol` nur ab, wenn `|da × db| > WELL_POSED_REL·|da|·|db|`. Nahe
/// einer Berührung erfüllt ein ganzes Stück der Breite `√(tol/κ)` schon `|F| < tol`, und der
/// Winkel dort (bis `√(2κ·tol)`, mit `tol ≥ 1e-9` also bis ~1e-5) läge über der Schwelle für
/// `transversal`; dort wird bis zur Rechengenauigkeit weiter iteriert (bis kein Schritt mehr
/// verbessert).
const WELL_POSED_REL: f64 = 1e-3;
/// Dämpfung der Normalgleichungen relativ zur Spur von `JᵀJ`.
const LM_DAMPING: f64 = 1e-12;
/// Freiform: Ein Abschnitt wird erst Blatt (ein Newton-Start), wenn die Kontrollpunkte seines
/// Teilstücks höchstens diesen Anteil der Sehnenlänge (oder den Gleichheitsabstand) neben der Sehne
/// liegen; so enthält kein Blatt eine scharfe Spitze mit zwei Kreuzungen.
const FLAT_REL: f64 = 1e-2;
/// Probestellen für die Hüllbox eines Abschnitts.
const CELL_SAMPLES: usize = 9;
/// Abschnitte für die Suche des Fußpunkts eines Endpunkts.
const FOOT_SAMPLES: usize = 128;
/// Größte Summe der Abweichungen, bei der zwei Bilder als dieselbe Kreislinie gelten
/// ([`same_arc`], mm): jede der beiden Kurven darf so ungenau sein wie eine Freiformkante des
/// Kernels.
const ARC_TOL: f64 = 2.0 * planora_kernel::NURBS_EDGE_TOL;
/// Schritte des Goldenen Schnitts bei der Fußpunktsuche.
const GOLDEN_STEPS: usize = 100;
/// Abbruchprüfung je so vielen Paartests.
const CHECK_EVERY: u64 = 1024;

/// Eine Kreuzung zweier Striche: Parameter auf a und b, Punkt, und `transversal` (false = Berührung).
#[derive(Clone, Copy, Debug)]
pub struct Cross {
    pub ta: f64,
    pub tb: f64,
    pub p: DVec2,
    pub transversal: bool,
}

/// Gemeinsamer Rechenzustand: Basis, Toleranz, Kostenzähler und (optional) Fortschritt.
struct Ctx<'a> {
    basis: &'a Basis,
    /// Projektion des Bezugspunkts (lokale 2D-Punkte + `shift` = Blattpunkte).
    shift: DVec2,
    tol: f64,
    pairs: &'a Cell<u64>,
    progress: Option<&'a Progress>,
    /// Wurzeln aufliegender Paare je Klassenpaar ([`Ev::class`]); `None`: liegt nicht auf.
    covered: RefCell<HashMap<(usize, usize), Option<Roots>>>,
}

/// Parameterpaare (auf a, auf b) der Wurzeln.
type Roots = Vec<(f64, f64)>;

impl Ctx<'_> {
    /// Abstand, bis zu dem zwei Punkte als derselbe gelten.
    fn near(&self) -> f64 {
        NEAR_FACTOR * self.tol
    }

    /// Zählt einen Paartest; Überlauf → `TooComplex`, gelegentlich Abbruchprüfung.
    fn count(&self) -> Result<(), DrawError> {
        let n = self.pairs.get() + 1;
        self.pairs.set(n);
        if n > MAX_PAIR_TESTS {
            return Err(DrawError::TooComplex(n));
        }
        if n.is_multiple_of(CHECK_EVERY)
            && let Some(p) = self.progress
        {
            p.check()?;
        }
        Ok(())
    }
}

/// Projizierter Strich, ausgewertet relativ zum Bezugspunkt `r` (3D): Gerade und
/// Kegelschnitt in geschlossener Form mit `origin − r`, Freiformkurven als um `−r` verschobene
/// Kopie. Ableitungen sind dieselben wie die des Strichs.
struct Ev<'a> {
    s: Cow<'a, Stroke>,
    kind: Kind,
    /// Proben der Fußpunktsuche (hängen nicht vom gesuchten Punkt ab).
    samples: OnceCell<(Vec<f64>, Vec<DVec2>)>,
    /// Kreis, auf dem das Bild liegt (siehe [`arc_of`]).
    arc: OnceCell<Option<(DVec2, f64, f64)>>,
    /// Strecke, auf der das Bild liegt (siehe [`straight_of`]).
    straight: OnceCell<Option<(DVec2, DVec2, f64)>>,
    /// Obere Schranke der Bildgeschwindigkeit |dp/dt|.
    speed: OnceCell<f64>,
    /// Klasse gleicher Bilder ([`covered::classes`]), wenn bestimmt.
    class: Option<usize>,
}

#[derive(Clone)]
enum Kind {
    Line {
        o: DVec2,
        d: DVec2,
    },
    Conic {
        c: DVec2,
        u: DVec2,
        v: DVec2,
    },
    Free {
        curve: Curve,
        ex: DVec3,
        ey: DVec3,
        /// Rationale Bézier-Stücke der (verschobenen) Kurve, nach Parameter geordnet: Grundlage
        /// der strikten Hüllboxen von Teilbereichen (`free_hull`).
        segs: Vec<BezierSegment>,
        /// Parameterbereich der Kurve und Periode (geschlossene Kurven).
        domain: (f64, f64),
        period: Option<f64>,
    },
}

fn proj(basis: &Basis, v: DVec3) -> DVec2 {
    DVec2::new(v.dot(basis.ex), v.dot(basis.ey))
}

impl<'a> Ev<'a> {
    fn new(s: &'a Stroke, basis: &Basis, r: DVec3) -> Result<Ev<'a>, DrawError> {
        Ev::build(Cow::Borrowed(s), basis, r, true)
    }

    fn build(s: Cow<'a, Stroke>, basis: &Basis, r: DVec3, segs: bool) -> Result<Ev<'a>, DrawError> {
        let kind = match &s.curve {
            Curve::Line { origin, dir } => Kind::Line {
                o: proj(basis, *origin - r),
                d: proj(basis, *dir),
            },
            Curve::Circle { frame, radius } => Kind::Conic {
                c: proj(basis, frame.origin - r),
                u: proj(basis, frame.x * *radius),
                v: proj(basis, frame.y * *radius),
            },
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => Kind::Conic {
                c: proj(basis, frame.origin - r),
                u: proj(basis, frame.x * *major),
                v: proj(basis, frame.y * *minor),
            },
            Curve::Nurbs(c) => {
                let shifted = c
                    .transformed(|p| p - r)
                    .map_err(|e| DrawError::InvalidBody(e.to_string()))?;
                let segs = if segs {
                    shifted.bezier_segments()
                } else {
                    Vec::new()
                };
                let domain = shifted.domain();
                let curve = Curve::nurbs(shifted);
                Kind::Free {
                    period: curve.period(),
                    curve,
                    ex: basis.ex,
                    ey: basis.ey,
                    segs,
                    domain,
                }
            }
        };
        Ok(Ev {
            s,
            kind,
            samples: OnceCell::new(),
            arc: OnceCell::new(),
            straight: OnceCell::new(),
            speed: OnceCell::new(),
            class: None,
        })
    }

    /// Lokaler 2D-Punkt bei `t`.
    fn p(&self, t: f64) -> DVec2 {
        match &self.kind {
            Kind::Line { o, d } => *o + *d * t,
            Kind::Conic { c, u, v } => *c + *u * t.cos() + *v * t.sin(),
            Kind::Free { curve, ex, ey, .. } => {
                let q = curve.point(t);
                DVec2::new(q.dot(*ex), q.dot(*ey))
            }
        }
    }

    /// Das Stück dieses Strichs über `(t0, t1)`.
    fn part(&self, (t0, t1): (f64, f64)) -> Ev<'static> {
        let s = Stroke {
            t0,
            t1,
            ..self.s.clone().into_owned()
        };
        Ev {
            s: Cow::Owned(s),
            kind: self.kind.clone(),
            samples: OnceCell::new(),
            arc: OnceCell::new(),
            straight: OnceCell::new(),
            speed: OnceCell::new(),
            class: None,
        }
    }

    /// `FOOT_SAMPLES + 1` gleichmäßig verteilte Parameter des Strichs und ihre Bildpunkte.
    fn samples(&self) -> &(Vec<f64>, Vec<DVec2>) {
        self.samples.get_or_init(|| {
            let (lo, hi) = range(&self.s);
            let ts: Vec<f64> = (0..=FOOT_SAMPLES)
                .map(|i| lo + (hi - lo) * i as f64 / FOOT_SAMPLES as f64)
                .collect();
            let pts = ts.iter().map(|&t| self.p(t)).collect();
            (ts, pts)
        })
    }

    /// Obere Schranke der Bildgeschwindigkeit `|dp/dt|` im ganzen Kurvenbereich: Zwei Bildpunkte
    /// liegen höchstens `max_speed · |Δt|` auseinander (auch über Knicke hinweg).
    ///
    /// Kegelschnitt: `|−u·sin t + v·cos t| ≤ |u| + |v|`. Freiform je Bézier-Stück vom Grad `n`
    /// (`x ∈ [0, 1]`, `W = Σ w_i·B_i`, `D` = längste Seite des Kontrollpolygons): Aus der
    /// Quotientenregel und `B_i' = B_i·(i − n·x)/(x(1 − x))` folgt
    /// `C' = 1/W² · Σ_{i<j} w_i·w_j·B_i·B_j·(j − i)/(x(1 − x)) · (P_j − P_i)`. Mit
    /// `|P_j − P_i| ≤ (j − i)·D` und `Σ_{i<j} B_i·B_j·(j − i)² = n·x(1 − x)` (Varianz der
    /// Binomialverteilung) ist `|C'| ≤ n·(wmax/wmin)²·D`; geteilt durch die Breite des Stücks gilt
    /// das für `t` (vgl. Floater, Derivatives of rational Bézier curves, 1992).
    fn max_speed(&self) -> f64 {
        *self.speed.get_or_init(|| match &self.kind {
            Kind::Line { d, .. } => d.length(),
            Kind::Conic { u, v, .. } => u.length() + v.length(),
            Kind::Free { curve, ex, ey, .. } => {
                let Curve::Nurbs(c) = curve else {
                    return f64::INFINITY;
                };
                c.bezier_segments()
                    .iter()
                    .map(|g| {
                        let w =
                            |f: fn(f64, f64) -> f64, x: f64| g.weights.iter().copied().fold(x, f);
                        let q = w(f64::max, 0.0) / w(f64::min, f64::INFINITY);
                        let step = g
                            .control
                            .windows(2)
                            .map(|p| {
                                let d = p[1] - p[0];
                                DVec2::new(d.dot(*ex), d.dot(*ey)).length()
                            })
                            .fold(0.0, f64::max);
                        (g.control.len() - 1) as f64 * q * q * step / (g.u.1 - g.u.0)
                    })
                    .fold(0.0, f64::max)
            }
        })
    }

    /// Ableitung des 2D-Punkts nach `t`.
    fn d(&self, t: f64) -> DVec2 {
        match &self.kind {
            Kind::Line { d, .. } => *d,
            Kind::Conic { u, v, .. } => *v * t.cos() - *u * t.sin(),
            Kind::Free { curve, ex, ey, .. } => {
                let q = curve.tangent(t);
                DVec2::new(q.dot(*ex), q.dot(*ey))
            }
        }
    }
}

/// `x > limit`; `false`, wenn eine Seite keine Zahl ist (NaN gilt nie als groß genug).
fn exceeds(x: f64, limit: f64) -> bool {
    x > limit
}

/// Parameterbereich aufsteigend.
fn range(s: &Stroke) -> (f64, f64) {
    (s.t0.min(s.t1), s.t0.max(s.t1))
}

/// Zulässige Überschreitung des Bereichs (`BISECT_TOL` relativ zur Breite).
fn slack(s: &Stroke) -> f64 {
    BISECT_TOL * s.param_len()
}

/// Abstand zweier Parameter; bei periodischen Kurven modulo Periode.
fn param_dist(s: &Stroke, a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    match s.curve.period() {
        Some(p) if p > 0.0 && p.is_finite() => {
            let r = d.rem_euclid(p);
            r.min(p - r)
        }
        _ => d,
    }
}

/// Läuft der Strich über eine ganze Periode (Vollkreis, Vollellipse, ganze geschlossene
/// Freiformkurve)? Dann ist sein Bereichsrand nur die Naht, kein Endpunkt.
fn is_closed(s: &Stroke) -> bool {
    s.curve
        .period()
        .is_some_and(|p| (s.param_len() - p).abs() <= BISECT_TOL * p)
}

/// Endpunkt-Parameter eines Strichs für die Endpunkt-Teilung (keine bei geschlossenen).
fn ends(s: &Stroke) -> Vec<f64> {
    if is_closed(s) {
        vec![]
    } else {
        vec![s.t0, s.t1]
    }
}

fn finite(s: &Stroke) -> bool {
    s.t0.is_finite() && s.t1.is_finite()
}

/// Striche ohne Parameterbereich (`t0 = t1`) sind kein Kurvenstück; `compute_view` verwirft sie
/// vorher als entartet, hier werden sie mit einer Meldung abgewiesen.
fn check_width(s: &Stroke) -> Result<(), DrawError> {
    if s.param_len() > 0.0 {
        Ok(())
    } else {
        Err(DrawError::InvalidBody(zero_width()))
    }
}

/// Meldung für Striche ohne Parameterbereich.
/// Grund für [`DrawError::InvalidBody`] bei einer Linie ohne Länge (aktuelle Sprache).
pub fn zero_width() -> String {
    tr!("drawing-err-zero-width")
}

/// Kreuzungen zweier Striche in der Ansicht. Wurzeln gelten im Bereich ± `BISECT_TOL`·Breite und
/// werden auf den Bereich begrenzt; jede Kreuzung wird genau einmal gemeldet (auch an der Naht
/// periodischer Parameter). Kollineare oder deckungsgleiche Stücke haben keine transversalen
/// Wurzeln; ihre Überdeckung regeln die Endpunkte (siehe [`split_params`]).
pub fn stroke_cross(
    a: &Stroke,
    b: &Stroke,
    basis: &Basis,
    extent: f64,
) -> Result<Vec<Cross>, DrawError> {
    if !(finite(a) && finite(b)) {
        return Err(DrawError::NonFinite);
    }
    check_width(a)?;
    check_width(b)?;
    let r = a.point(a.t0);
    let pairs = Cell::new(0);
    let ctx = Ctx {
        basis,
        shift: basis.project(r),
        tol: geom_tol(extent),
        pairs: &pairs,
        progress: None,
        covered: RefCell::default(),
    };
    cross_in(&ctx, &Ev::new(a, basis, r)?, &Ev::new(b, basis, r)?)
}

fn cross_in(ctx: &Ctx, a: &Ev, b: &Ev) -> Result<Vec<Cross>, DrawError> {
    let roots = match (&a.kind, &b.kind) {
        // Dieselbe projizierte Ellipse (deckungsgleiche Kreise, etwa Ober- und Unterkante einer
        // Bohrung von oben): keine Kreuzungen, ohne Zerlegung.
        (Kind::Conic { .. }, Kind::Conic { .. }) if same_conic(ctx, a, b) => Vec::new(),
        // Dieselbe Kreislinie mit Freiformkurven (Schraubenkanten längs der Achse gesehen).
        (Kind::Free { .. }, _) | (_, Kind::Free { .. }) if same_arc(a, b) => Vec::new(),
        // Ein Kreis im anderen (Kanten an Spitze und Grund): Die Bilder begegnen sich nie.
        (Kind::Free { .. }, _) | (_, Kind::Free { .. }) if nested_arcs(ctx, a, b) => Vec::new(),
        (Kind::Line { .. }, Kind::Line { .. }) => line_line(a, b),
        // Dieselbe Gerade (ebene Ränder genau von der Seite, etwa die Lochränder einer Platte).
        _ if same_straight(ctx, a, b) => Vec::new(),
        // Zwei gleiche Freiformkurven hintereinander (etwa ein Muster gleicher Löcher).
        (Kind::Free { .. }, Kind::Free { .. }) if same_net(ctx, a, b) => Vec::new(),
        (Kind::Line { .. }, Kind::Conic { .. }) => line_conic(ctx, a, b),
        (Kind::Conic { .. }, Kind::Line { .. }) => line_conic(ctx, b, a)
            .into_iter()
            .map(|(t, s)| (s, t))
            .collect(),
        _ => generic(ctx, a, b)?,
    };
    Ok(finish(ctx, a, b, roots))
}

/// Liegen beide Bilder auf derselben Kreislinie (Freiformkurven, etwa die Schraubenkanten eines
/// Gewindes längs seiner Achse gesehen)? Mitten- und Radiusabstand samt der Abweichungen beider
/// Bilder vom Kreis bleiben zusammen unter [`ARC_TOL`]: Dann liegen sie, wo sie sich überdecken,
/// überall höchstens so weit auseinander, und Kreuzungen dazwischen sind Rauschen der
/// angenäherten Kurven.
///
/// Ihre Enden teilen den anderen Strich über die Fußpunkte nur bis zum Gleichheitsabstand
/// ([`Ctx::near`], meist etwa 1,6e-8 mm); `ARC_TOL` reicht bis 2e-5 mm. Liegen die Bilder dazwischen,
/// entsteht keine Teilstelle. Einen Wechsel der Sichtbarkeit dort sucht die Sichtprüfung selbst; bliebe
/// er unentdeckt, läge der Fehler höchstens `ARC_TOL` neben der anderen Linie.
fn same_arc(a: &Ev, b: &Ev) -> bool {
    let (Some((ca, ra, da)), Some((cb, rb, db))) = (arc(a), arc(b)) else {
        return false;
    };
    ca.distance(cb) + (ra - rb).abs() + da + db <= ARC_TOL
}

fn arc(e: &Ev) -> Option<(DVec2, f64, f64)> {
    *e.arc.get_or_init(|| arc_of(e, ARC_TOL))
}

/// Liegt der Kreis des einen Bilds ganz im Kreis des anderen, samt den Abweichungen beider und
/// deutlich weiter weg als der Gleichheitsabstand?
fn nested_arcs(ctx: &Ctx, a: &Ev, b: &Ev) -> bool {
    let (Some((ca, ra, da)), Some((cb, rb, db))) = (arc(a), arc(b)) else {
        return false;
    };
    (ra - rb).abs() > ca.distance(cb) + da + db + 2.0 * ctx.near()
}

/// Kreis, von dem das ganze Bild höchstens `near` abweicht: Mitte, Radius und eine Schranke der
/// Abweichung.
fn arc_of(e: &Ev, near: f64) -> Option<(DVec2, f64, f64)> {
    match &e.kind {
        Kind::Line { .. } => None,
        Kind::Conic { c, u, v } => {
            let (a, b) = (u.length(), v.length());
            ((a - b).abs() <= near && u.dot(*v).abs() <= near * a).then_some((
                *c,
                a,
                (a - b).abs() + u.dot(*v).abs() / a,
            ))
        }
        Kind::Free {
            segs,
            domain: (t0, t1),
            ex,
            ey,
            ..
        } if !segs.is_empty() => {
            let at = |w: f64| e.p(t0 + w * (t1 - t0));
            let (p, q, r) = (at(0.0), at(0.35), at(0.7));
            let (b, c) = (q - p, r - p);
            let det = 2.0 * b.perp_dot(c);
            if !exceeds(det.abs(), 1e-6 * b.length() * c.length()) {
                return None;
            }
            let (bb, cc) = (b.length_squared(), c.length_squared());
            let m = DVec2::new(c.y * bb - b.y * cc, b.x * cc - c.x * bb) / det;
            let (center, radius) = (p + m, m.length());
            // Mit C = P/W (P um die Mitte verschoben) ist |P|² − r²·W² ein Bézier-Polynom vom
            // doppelten Grad; seine Koeffizienten begrenzen es auf dem ganzen Stück. Geteilt
            // durch W² ≥ wmin² begrenzt das | |C|² − r² | ≥ r·| |C| − r |.
            let mut worst: f64 = 0.0;
            for g in segs {
                let n = g.control.len() - 1;
                let h: Vec<(DVec2, f64)> = g
                    .control
                    .iter()
                    .zip(&g.weights)
                    .map(|(q, w)| ((DVec2::new(q.dot(*ex), q.dot(*ey)) - center) * *w, *w))
                    .collect();
                let wmin = g.weights.iter().copied().fold(f64::INFINITY, f64::min);
                let binom = |n: usize, k: usize| {
                    (0..k).fold(1.0, |x, i| x * (n - i) as f64 / (i + 1) as f64)
                };
                for k in 0..=2 * n {
                    let mut sum = 0.0;
                    for i in k.saturating_sub(n)..=k.min(n) {
                        let j = k - i;
                        sum += binom(n, i)
                            * binom(n, j)
                            * (h[i].0.dot(h[j].0) - radius * radius * h[i].1 * h[j].1);
                    }
                    let bound = (sum / binom(2 * n, k)).abs() / (wmin * wmin);
                    worst = worst.max(bound / radius);
                    if !exceeds(near * radius, bound) {
                        return None;
                    }
                }
            }
            Some((center, radius, worst))
        }
        // Ohne Bézier-Stücke gibt es keine Schranke.
        Kind::Free { .. } => None,
    }
}

/// Liegen beide Bilder auf derselben Geraden, zusammen höchstens [`Ctx::near`] daneben? Wo sie sich
/// überdecken, gibt es dann keine querende Kreuzung; ihre Enden teilen über die Fußpunkte.
/// Die Zerlegung liefe sonst überall bis zu den kleinsten Stücken hinab: 484 Lochränder einer
/// Platte genau von der Seite brauchten so mehr als [`MAX_PAIR_TESTS`] Schritte.
fn same_straight(ctx: &Ctx, a: &Ev, b: &Ev) -> bool {
    let near = ctx.near();
    let line = |e: &Ev| *e.straight.get_or_init(|| straight_of(e, near));
    let (Some((pa, qa, da)), Some((pb, qb, db))) = (line(a), line(b)) else {
        return false;
    };
    // An der längeren Strecke messen: Deren Richtung ist genauer.
    let (p, q, x, y) = if pa.distance(qa) >= pb.distance(qb) {
        (pa, qa, pb, qb)
    } else {
        (pb, qb, pa, qa)
    };
    let n = (q - p).normalize().perp();
    n.dot(x - p).abs().max(n.dot(y - p).abs()) + da + db <= near
}

/// Strecke, von der das ganze Bild höchstens `near` abweicht: ihre Enden und eine Schranke der
/// Abweichung. Freiform: Die Kurve liegt in der Hülle ihrer Kontrollpunkte (Gewichte positiv).
fn straight_of(e: &Ev, near: f64) -> Option<(DVec2, DVec2, f64)> {
    let pts: Vec<DVec2> = match &e.kind {
        Kind::Line { .. } => {
            let (a, b) = range(&e.s);
            vec![e.p(a), e.p(b)]
        }
        Kind::Conic { c, u, v } => {
            let (long, short) = if u.length() >= v.length() {
                (*u, *v)
            } else {
                (*v, *u)
            };
            // Das Bild liegt im Parallelogramm c ± u ± v.
            vec![
                *c - long - short,
                *c - long + short,
                *c + long - short,
                *c + long + short,
            ]
        }
        Kind::Free { segs, ex, ey, .. } => segs
            .iter()
            .flat_map(|g| &g.control)
            .map(|q| DVec2::new(q.dot(*ex), q.dot(*ey)))
            .collect(),
    };
    let first = *pts.first()?;
    let far = |from: DVec2| {
        pts.iter()
            .copied()
            .max_by(|x, y| x.distance(from).total_cmp(&y.distance(from)))
    };
    let p = far(first)?;
    let q = far(p)?;
    // Zu kurz für eine Richtung.
    if !exceeds(p.distance(q), 1e3 * near) {
        return None;
    }
    let n = (q - p).normalize().perp();
    let dev = pts.iter().map(|x| n.dot(*x - p).abs()).fold(0.0, f64::max);
    (dev <= near).then_some((p, q, dev))
}

/// Haben beide Freiformkurven dasselbe Bild, Stück für Stück (gleiche Gewichte, Kontrollpunkte im
/// Bild höchstens [`Ctx::near`] auseinander), vorwärts oder rückwärts durchlaufen? Bei gleichen
/// Gewichten liegen die Kurven dann überall höchstens so weit auseinander.
fn same_net(ctx: &Ctx, a: &Ev, b: &Ev) -> bool {
    let (Kind::Free { segs: sa, .. }, Kind::Free { segs: sb, .. }) = (&a.kind, &b.kind) else {
        return false;
    };
    if sa.is_empty() || sa.len() != sb.len() {
        return false;
    }
    let m = sa.len();
    same_net_forward(ctx, sa, sb) || (0..m).all(|i| same_segment(ctx, &sa[i], &sb[m - 1 - i], true))
}

fn same_net_forward(ctx: &Ctx, a: &[BezierSegment], b: &[BezierSegment]) -> bool {
    a.iter().zip(b).all(|(x, y)| same_segment(ctx, x, y, false))
}

fn same_segment(ctx: &Ctx, x: &BezierSegment, y: &BezierSegment, back: bool) -> bool {
    let n = x.control.len();
    n == y.control.len()
        && (0..n).all(|i| {
            let j = if back { n - 1 - i } else { i };
            (x.weights[i] - y.weights[j]).abs() <= 1e-12 * x.weights[i]
                && proj(ctx.basis, x.control[i] - y.control[j]).length() <= ctx.near()
        })
}

/// Liegen zwei projizierte Kegelschnitte auf derselben Kurve? Die Bildkurve
/// `c + u cos θ + v sin θ` ist als Punktmenge durch die Mitte `c` und die Formmatrix
/// `M = u uᵀ + v vᵀ` bestimmt (unabhängig von Anfangswinkel und Umlaufsinn; bei von der Seite
/// gesehenen Kreisen die Strecke `c ± √λ·w`). Gleich heißt: Mitten höchstens `16·geom_tol`
/// auseinander, `M` bis auf `2·16·geom_tol·(a₁ + a₂)` (`a`: große Halbachse; so weit ändert eine
/// Verschiebung der Kurve um `16·geom_tol` die Matrix). Zwei verschiedene Ellipsen derselben
/// Mitte mit so ähnlicher Form liegen überall höchstens etwa `16·geom_tol` auseinander –
/// Kreuzungen dazwischen wären ohnehin keine transversalen.
fn same_conic(ctx: &Ctx, a: &Ev, b: &Ev) -> bool {
    let (
        Kind::Conic {
            c: ca,
            u: ua,
            v: va,
        },
        Kind::Conic {
            c: cb,
            u: ub,
            v: vb,
        },
    ) = (&a.kind, &b.kind)
    else {
        return false;
    };
    let near = ctx.near();
    if exceeds(ca.distance(*cb), near) || ca.distance(*cb).is_nan() {
        return false;
    }
    let m = |u: DVec2, v: DVec2| {
        (
            u.x * u.x + v.x * v.x,
            u.x * u.y + v.x * v.y,
            u.y * u.y + v.y * v.y,
        )
    };
    let (ma, mb) = (m(*ua, *va), m(*ub, *vb));
    let size = |m: (f64, f64, f64)| (m.0 + m.2).sqrt();
    let lim = 2.0 * near * (size(ma) + size(mb));
    (ma.0 - mb.0).abs() <= lim && (ma.1 - mb.1).abs() <= lim && (ma.2 - mb.2).abs() <= lim
}

/// Gerade–Gerade geschlossen. Parallel (auch kollinear) und entartet: keine Wurzel.
fn line_line(a: &Ev, b: &Ev) -> Vec<(f64, f64)> {
    let (oa, da) = (a.p(0.0), a.d(0.0));
    let (ob, db) = (b.p(0.0), b.d(0.0));
    let cr = da.perp_dot(db);
    if !exceeds(cr.abs(), PARALLEL_REL * da.length() * db.length()) {
        return vec![];
    }
    let w = ob - oa;
    let s = w.perp_dot(db) / cr;
    let t = w.perp_dot(da) / cr;
    match (in_range(&a.s, s), in_range(&b.s, t)) {
        (Some(s), Some(t)) => vec![(s, t)],
        _ => vec![],
    }
}

/// `t` im Bereich ± Spielraum? Dann auf den Bereich begrenzt.
fn in_range(s: &Stroke, t: f64) -> Option<f64> {
    let (lo, hi) = range(s);
    let e = slack(s);
    (t >= lo - e && t <= hi + e).then(|| t.clamp(lo, hi))
}

/// Höchstzahl der Umläufe, die [`periodic_in_range`] meldet (Kanten des Kernels laufen höchstens
/// einmal herum; ein absurder Parameterbereich darf die Schleife nicht ins Unendliche treiben).
const MAX_LAPS: usize = 8;

/// Alle Darstellungen `θ + k·2π` im Bereich des Strichs (± Spielraum), auf ihn begrenzt;
/// höchstens `MAX_LAPS` (die ersten).
fn periodic_in_range(s: &Stroke, theta: f64) -> Vec<f64> {
    let (lo, hi) = range(s);
    let e = slack(s);
    let p = std::f64::consts::TAU;
    let k0 = ((lo - e - theta) / p).ceil();
    let k1 = ((hi + e - theta) / p).floor();
    if !(k0.is_finite() && k1.is_finite()) || k1 < k0 {
        return Vec::new();
    }
    let laps = (k1 - k0 + 1.0).min(MAX_LAPS as f64) as usize;
    (0..laps)
        .map(|i| (theta + (k0 + i as f64) * p).clamp(lo, hi))
        .collect()
}

/// Gerade `l` gegen Kreis/Ellipse `c`: `n·(c + u cos θ + v sin θ − o) = 0` mit der
/// Einheitsnormale `n` der Geraden, also `A cos θ + B sin θ + K = 0`, gelöst über
/// `θ = atan2(B, A) ± acos(−K / R)`, `R = hypot(A, B)`. Liegt `|K|` höchstens `geom_tol` über `R`,
/// ist es eine Berührung (doppelte Wurzel). `R ≈ 0`: der Kegelschnitt ist von der Seite gesehen
/// eine zur Geraden parallele Strecke – keine Wurzel.
fn line_conic(ctx: &Ctx, l: &Ev, c: &Ev) -> Vec<(f64, f64)> {
    let Kind::Conic { c: cc, u, v } = c.kind else {
        return vec![];
    };
    let (o, d) = (l.p(0.0), l.d(0.0));
    let dl = d.length();
    if !exceeds(dl * l.s.param_len(), ctx.tol) {
        return vec![];
    }
    let n = d.perp() / dl;
    let (ka, kb, kk) = (n.dot(u), n.dot(v), n.dot(cc - o));
    let r = ka.hypot(kb);
    if !exceeds(r, ctx.tol) || kk.abs() > r + ctx.tol {
        return vec![];
    }
    let phi = kb.atan2(ka);
    let delta = (-kk / r).clamp(-1.0, 1.0).acos();
    let mut out = Vec::new();
    for theta in [phi + delta, phi - delta] {
        for t in periodic_in_range(&c.s, theta) {
            let q = c.p(t);
            if let Some(s) = in_range(&l.s, (q - o).dot(d) / (dl * dl)) {
                out.push((s, t));
            }
        }
    }
    out
}

/// Abschnitt eines Strichs mit seiner (gepolsterten) 2D-Hüllbox.
#[derive(Clone, Copy)]
struct Piece {
    lo: f64,
    hi: f64,
    min: DVec2,
    max: DVec2,
    /// Freiform: Die Kontrollpunkte des Teilstücks liegen in einem schmalen Band um seine Sehne
    /// (siehe [`piece`]); erst dann darf es ein Blatt werden. Sonst immer wahr.
    flat: bool,
}

impl Piece {
    fn overlaps(&self, o: &Piece) -> bool {
        self.min.x <= o.max.x
            && o.min.x <= self.max.x
            && self.min.y <= o.max.y
            && o.min.y <= self.max.y
    }
}

/// Hüllbox des Abschnitts `lo…hi`. Freiformkurven: strikt aus der konvexen Hülle (Gewichte
/// positiv) der Kontrollpunkte des Teilstücks selbst – je überdecktem Bézier-Stück per de
/// Casteljau auf genau den Teilbereich beschnitten ([`free_hull`]), so dass die Box mit dem
/// Teilbereich schrumpft und keine Kreuzung zwischen Probestellen verloren geht. Gerade und
/// Kegelschnitt: aus `CELL_SAMPLES` Probestellen, gepolstert um die größte zweite Differenz der
/// Probe (≈ achtfache Ausbauchung zwischen zwei Probestellen). Immer zusätzlich um den
/// Gleichheitsabstand gepolstert.
fn piece(ctx: &Ctx, s: &Ev, lo: f64, hi: f64) -> Piece {
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    let mut bulge = 0.0;
    let mut flat = true;
    if let Kind::Free { .. } = &s.kind {
        let (a, b) = (s.p(lo), s.p(hi));
        let chord = b - a;
        let len = chord.length();
        let normal = if len > 0.0 {
            chord.perp() / len
        } else {
            DVec2::ZERO
        };
        let mut band: f64 = 0.0;
        free_hull(s, lo, hi, &mut |p| {
            min = min.min(p);
            max = max.max(p);
            band = band.max(if len > 0.0 {
                (p - a).dot(normal).abs()
            } else {
                p.distance(a)
            });
        });
        flat = band <= (FLAT_REL * len).max(ctx.near());
    } else {
        let n = CELL_SAMPLES - 1;
        let pts: Vec<DVec2> = (0..=n)
            .map(|i| s.p(lo + (hi - lo) * i as f64 / n as f64))
            .collect();
        for p in &pts {
            min = min.min(*p);
            max = max.max(*p);
        }
        bulge = pts
            .windows(3)
            .map(|w| (w[0] - 2.0 * w[1] + w[2]).length())
            .fold(0.0, f64::max);
    }
    let pad = DVec2::splat(bulge + ctx.near());
    Piece {
        lo,
        hi,
        min: min - pad,
        max: max + pad,
        flat,
    }
}

/// Meldet die projizierten Kontrollpunkte, deren konvexe Hülle das Stück `lo…hi` (Strichparameter)
/// der Freiformkurve enthält: Geschlossene Kurven falten den Bereich in den Parameterbereich
/// (eine ganze Periode oder mehr: alle Stücke), offene begrenzen ihn darauf (die Auswertung
/// begrenzt ebenso). Je Bézier-Stück, das der Bereich überdeckt, die Kontrollpunkte des auf den
/// Bereich beschnittenen Stücks (homogenes de Casteljau; Gewichte positiv, also liegt das
/// rationale Stück in der Hülle seiner kartesischen Kontrollpunkte).
fn free_hull(s: &Ev, lo: f64, hi: f64, add: &mut dyn FnMut(DVec2)) {
    let Kind::Free {
        segs,
        domain: (a, b),
        period,
        ex,
        ey,
        ..
    } = &s.kind
    else {
        return;
    };
    let (a, b) = (*a, *b);
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let mut ranges: Vec<(f64, f64)> = Vec::with_capacity(2);
    match period {
        Some(p) if *p > 0.0 && (hi - lo >= *p || !(lo.is_finite() && hi.is_finite())) => {
            ranges.push((a, b));
        }
        Some(p) => {
            let x = if lo < a || lo > b {
                a + (lo - a).rem_euclid(*p)
            } else {
                lo
            };
            let y = x + (hi - lo);
            if y <= b {
                ranges.push((x, y));
            } else {
                ranges.push((x, b));
                ranges.push((a, (y - p).min(b)));
            }
        }
        None => ranges.push((lo.clamp(a, b), hi.clamp(a, b))),
    }
    let proj = |q: DVec3| DVec2::new(q.dot(*ex), q.dot(*ey));
    for (x, y) in ranges {
        let first = segs.partition_point(|g| g.u.1 < x);
        for g in segs[first..].iter().take_while(|g| g.u.0 <= y) {
            let (u0, u1) = g.u;
            let w = u1 - u0;
            if w.is_nan() || w <= 0.0 {
                continue;
            }
            let t0 = ((x.max(u0) - u0) / w).clamp(0.0, 1.0);
            let t1 = ((y.min(u1) - u0) / w).clamp(0.0, 1.0);
            for q in bezier_part(g, t0, t1) {
                add(proj(q));
            }
        }
    }
}

/// Kartesische Kontrollpunkte des Teilstücks `[t0, t1] ⊂ [0, 1]` eines rationalen
/// Bézier-Stücks (homogenes de Casteljau: erst bei `t1` teilen, dann den linken Teil bei
/// `t0 / t1`).
pub(crate) fn bezier_part(g: &BezierSegment, t0: f64, t1: f64) -> Vec<DVec3> {
    let mut h: Vec<(DVec3, f64)> = g
        .control
        .iter()
        .zip(&g.weights)
        .map(|(p, w)| (*p * *w, *w))
        .collect();
    let lerp =
        |a: (DVec3, f64), b: (DVec3, f64), t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    // Linker Teil bei t1: erste Punkte jeder Stufe.
    if t1 < 1.0 {
        let n = h.len();
        let mut left = Vec::with_capacity(n);
        let mut row = h.clone();
        left.push(row[0]);
        for k in 1..n {
            for i in 0..n - k {
                row[i] = lerp(row[i], row[i + 1], t1);
            }
            left.push(row[0]);
        }
        h = left;
    }
    // Rechter Teil bei t0 / t1: letzte Punkte jeder Stufe.
    let s = if t1 > 0.0 { t0 / t1 } else { 0.0 };
    if s > 0.0 {
        let n = h.len();
        let mut right = vec![h[n - 1]; n];
        let mut row = h.clone();
        for k in 1..n {
            for i in 0..n - k {
                row[i] = lerp(row[i], row[i + 1], s);
            }
            right[n - 1 - k] = row[n - 1 - k];
        }
        h = right;
    }
    h.into_iter().map(|(p, w)| p / w).collect()
}

fn halves(ctx: &Ctx, s: &Ev, p: &Piece) -> [Piece; 2] {
    let m = 0.5 * (p.lo + p.hi);
    [piece(ctx, s, p.lo, m), piece(ctx, s, m, p.hi)]
}

/// Alle übrigen Paare. Liegt eine Freiformkurve ganz auf der anderen Kurve oder die andere auf ihr
/// ([`covered::cover`]), dann gibt es dort nur Rauschen statt Kreuzungen, und zerlegt wird nur, was
/// von der längeren übrig bleibt; sonst beide Bereiche ganz.
fn generic(ctx: &Ctx, a: &Ev, b: &Ev) -> Result<Roots, DrawError> {
    let (ra, rb) = (range(&a.s), range(&b.s));
    if matches!(
        (&a.kind, &b.kind),
        (Kind::Free { .. }, _) | (_, Kind::Free { .. })
    ) {
        if covered::is_dot(a) || covered::is_dot(b) {
            return Ok(Vec::new());
        }
        let key = a.class.zip(b.class);
        let known = key.and_then(|k| ctx.covered.borrow().get(&k).cloned());
        let roots = match known {
            Some(roots) => roots,
            None => {
                let roots = covered_roots(ctx, a, b)?;
                if let Some(k) = key {
                    ctx.covered.borrow_mut().insert(k, roots.clone());
                }
                roots
            }
        };
        if let Some(roots) = roots {
            // Gemerkte Wurzeln stammen von einem Strich derselben Klasse, dessen Enden um Rundungen
            // anders liegen.
            let own = |(s, t): (f64, f64)| (s.clamp(ra.0, ra.1), t.clamp(rb.0, rb.1));
            return Ok(roots.into_iter().map(own).collect());
        }
    }
    roots_in(ctx, a, ra, b, rb)
}

/// Wurzeln eines Paars, bei dem ein Bild ganz auf dem anderen liegt; sonst `None`.
fn covered_roots(ctx: &Ctx, a: &Ev, b: &Ev) -> Result<Option<Roots>, DrawError> {
    let mut roots = Vec::new();
    if let Some(on_a) = covered::cover(ctx, b, a)? {
        for part in covered::beside(ctx, b, a, on_a)? {
            roots.extend(roots_in(ctx, a, part, b, range(&b.s))?);
        }
    } else if let Some(on_b) = covered::cover(ctx, a, b)? {
        for part in covered::beside(ctx, a, b, on_b)? {
            roots.extend(roots_in(ctx, a, range(&a.s), b, part)?);
        }
    } else {
        return Ok(None);
    }
    Ok(Some(roots))
}

/// Zerlegung der Bereiche `ra` und `rb`, Newton je überlebendem Abschnittspaar.
fn roots_in(ctx: &Ctx, a: &Ev, ra: (f64, f64), b: &Ev, rb: (f64, f64)) -> Result<Roots, DrawError> {
    // Ganzer Strich: die konservative Hüllbox des Strichs (exakte Kegelschnitt-Extrema,
    // Kontrollpunkte bei Freiformkurven) zusammen mit der Probe.
    let top = |s: &Ev, (lo, hi): (f64, f64)| {
        let p = piece(ctx, s, lo, hi);
        if (lo, hi) != range(&s.s) {
            return p;
        }
        let (bmin, bmax) = s.s.bbox2(ctx.basis, ctx.near());
        Piece {
            lo,
            hi,
            min: p.min.min(bmin - ctx.shift),
            max: p.max.max(bmax - ctx.shift),
            flat: p.flat,
        }
    };
    let pa = top(a, ra);
    let pb = top(b, rb);
    let leaf = (LEAF_REL * a.s.param_len(), LEAF_REL * b.s.param_len());
    let mut leaves = Vec::new();
    subdivide(ctx, a, pa, b, pb, leaf, 0, &mut leaves)?;
    let mut roots = Vec::new();
    for start in leaves {
        if let Some(r) = newton(ctx, (a, ra), (b, rb), start) {
            roots.push(r);
        }
    }
    Ok(roots)
}

#[allow(clippy::too_many_arguments)]
fn subdivide(
    ctx: &Ctx,
    a: &Ev,
    pa: Piece,
    b: &Ev,
    pb: Piece,
    leaf: (f64, f64),
    depth: u32,
    out: &mut Vec<(f64, f64)>,
) -> Result<(), DrawError> {
    ctx.count()?;
    if !pa.overlaps(&pb) {
        return Ok(());
    }
    // `<=`: Ein Abschnitt der Breite 0 ist sofort ein Blatt (mit `<` würde er bis zur
    // Tiefengrenze immer wieder in zwei gleiche Hälften geteilt).
    let a_small = pa.hi - pa.lo <= leaf.0 && pa.flat;
    let b_small = pb.hi - pb.lo <= leaf.1 && pb.flat;
    if (a_small && b_small) || depth >= MAX_SUBDIVISION_DEPTH {
        out.push((0.5 * (pa.lo + pa.hi), 0.5 * (pb.lo + pb.hi)));
        return Ok(());
    }
    let sa: Vec<Piece> = if a_small {
        vec![pa]
    } else {
        halves(ctx, a, &pa).to_vec()
    };
    let sb: Vec<Piece> = if b_small {
        vec![pb]
    } else {
        halves(ctx, b, &pb).to_vec()
    };
    for x in &sa {
        for y in &sb {
            subdivide(ctx, a, *x, b, *y, leaf, depth + 1, out)?;
        }
    }
    Ok(())
}

/// Newton auf `F(s, t) = pa(s) − pb(t)` mit `J = [pa'(s), −pb'(t)]`; bei fast parallelen
/// Ableitungen (Berührung) über gedämpfte Normalgleichungen. Iterierte bleiben im Bereich;
/// höchstens `NEWTON_STEPS` Schritte, Abbruch bei `|F| < geom_tol` (gut gestellt) bzw. wenn kein
/// Schritt `|F|` mehr verkleinert (nahe Berührung). Angenommen, wenn `|F| ≤ 16·geom_tol`.
fn newton(
    ctx: &Ctx,
    (a, (alo, ahi)): (&Ev, (f64, f64)),
    (b, (blo, bhi)): (&Ev, (f64, f64)),
    (s0, t0): (f64, f64),
) -> Option<(f64, f64)> {
    let f_at = |s: f64, t: f64| a.p(s) - b.p(t);
    let (mut s, mut t) = (s0, t0);
    let mut f = f_at(s, t);
    for _ in 0..NEWTON_STEPS {
        let fl = f.length();
        let da = a.d(s);
        let db = b.d(t);
        let cr = da.perp_dot(db);
        let well_posed = cr.abs() > WELL_POSED_REL * da.length() * db.length();
        if !fl.is_finite() || fl == 0.0 || (fl < ctx.tol && well_posed) {
            break;
        }
        let (ds, dt) = if cr.abs() > NEWTON_DIRECT_REL * da.length() * db.length() {
            // ds·da − dt·db = −F
            (-f.perp_dot(db) / cr, da.perp_dot(f) / cr)
        } else {
            let (j11, j12, j22) = (da.dot(da), -da.dot(db), db.dot(db));
            let (g1, g2) = (da.dot(f), -db.dot(f));
            let lam = LM_DAMPING * (j11 + j22);
            let det = (j11 + lam) * (j22 + lam) - j12 * j12;
            if !exceeds(det, 0.0) {
                break;
            }
            (
                -((j22 + lam) * g1 - j12 * g2) / det,
                -((j11 + lam) * g2 - j12 * g1) / det,
            )
        };
        if !(ds.is_finite() && dt.is_finite()) {
            break;
        }
        let mut step = 1.0;
        let mut best = None;
        for _ in 0..=NEWTON_BACKTRACK {
            let ns = (s + step * ds).clamp(alo, ahi);
            let nt = (t + step * dt).clamp(blo, bhi);
            let nf = f_at(ns, nt);
            if nf.length() < fl {
                best = Some((ns, nt, nf));
                break;
            }
            step *= 0.5;
        }
        match best {
            Some((ns, nt, nf)) => {
                s = ns;
                t = nt;
                f = nf;
            }
            None => break,
        }
    }
    (f.length() <= ctx.near()).then_some((s, t))
}

/// Wurzeln zu Kreuzungen: Punkt, `transversal`, Vereinigung der Duplikate. Duplikate sind
/// Wurzeln mit 2D-Abstand `< 16·geom_tol`, deren Parameter auf beiden Strichen (modulo Periode)
/// innerhalb der Zerlegungsauflösung liegen – so bleiben zwei Kreuzungen in einem
/// Selbstschnittpunkt der Projektion getrennt. Berührungswurzeln (nicht transversal) derselben
/// Stelle werden auch ohne 2D-Nähe vereinigt (Newton trifft sie nur auf `√tol` genau).
fn finish(ctx: &Ctx, a: &Ev, b: &Ev, roots: Vec<(f64, f64)>) -> Vec<Cross> {
    let (wa, wb) = (a.s.param_len(), b.s.param_len());
    let mut out: Vec<(Cross, f64)> = Vec::new();
    // Fächer der Breite `LEAF_REL · wa` über `ta`: Duplikate liegen im selben oder im Nachbarfach.
    let slot_of = |t: f64| ((t - range(&a.s).0) / (LEAF_REL * wa)).floor() as i64;
    let mut slots: HashMap<i64, Vec<usize>> = HashMap::new();
    let laps = a.s.curve.period().map(|p| p / (LEAF_REL * wa));
    for (s, t) in roots {
        let (qa, qb) = (a.p(s), b.p(t));
        let err = qa.distance(qb);
        let (da, db) = (a.d(s), b.d(t));
        let transversal = da.perp_dot(db).abs() > TRANSVERSAL_REL * da.length() * db.length();
        let c = Cross {
            ta: s,
            tb: t,
            p: 0.5 * (qa + qb),
            transversal,
        };
        let same = |e: &Cross| {
            let params = param_dist(&a.s, e.ta, s) <= LEAF_REL * wa
                && param_dist(&b.s, e.tb, t) <= LEAF_REL * wb;
            params && (e.p.distance(c.p) < ctx.near() || !(e.transversal || transversal))
        };
        let k = slot_of(s);
        let mut near: Vec<usize> = Vec::new();
        for base in [Some(0.0), laps, laps.map(|l| -l)].into_iter().flatten() {
            let b = base.round() as i64;
            for d in -2..=2 {
                if let Some(v) = slots.get(&(k + b + d)) {
                    near.extend(v);
                }
            }
        }
        near.sort_unstable();
        match near.into_iter().find(|&i| same(&out[i].0)) {
            Some(i) => {
                if err < out[i].1 {
                    out[i] = (c, err);
                    slots.entry(k).or_default().push(i);
                }
            }
            None => {
                slots.entry(k).or_default().push(out.len());
                out.push((c, err));
            }
        }
    }
    let mut v: Vec<Cross> = out
        .into_iter()
        .map(|(c, _)| Cross {
            p: c.p + ctx.shift,
            ..c
        })
        .collect();
    v.sort_by(|x, y| x.ta.total_cmp(&y.ta).then(x.tb.total_cmp(&y.tb)));
    v
}

/// Endpunkte, die sich in diesem Bruchteil der Toleranz gleichen, sind derselbe (Rundung).
const FOOT_CELL: f64 = 1e-3;

/// Parameter auf `s`, an denen der Punkt `q` (2D) höchstens `near` vom Strich entfernt liegt
/// (Fußpunkte). Gerade geschlossen; sonst Probe und Goldener Schnitt um jedes örtliche Minimum.
fn foot_params(ctx: &Ctx, ev: &Ev, q: DVec2) -> Vec<f64> {
    feet_search(ctx, ev, q, false)
}

/// Wie [`foot_params`]; mit `any` genügt der erste Nachweis eines Punkts im Gleichheitsabstand
/// (das Ergebnis sagt dann nur „leer“ oder „nicht leer“).
///
/// Abschnitte, in denen nach der Schranke [`Ev::max_speed`] kein Punkt im Gleichheitsabstand
/// liegen kann, werden nicht weiter durchsucht; ihr Minimum fiele am Ende ohnehin weg.
fn feet_search(ctx: &Ctx, ev: &Ev, q: DVec2, any: bool) -> Vec<f64> {
    let near = ctx.near();
    let s = &*ev.s;
    let (lo, hi) = range(s);
    if let Kind::Line { o, d } = ev.kind {
        let dd = d.dot(d);
        if !exceeds(dd.sqrt() * s.param_len(), ctx.tol) {
            return vec![];
        }
        return in_range(s, (q - o).dot(d) / dd)
            .filter(|&t| ev.p(t).distance(q) <= near)
            .into_iter()
            .collect();
    }
    let n = FOOT_SAMPLES;
    let (ts, pts) = ev.samples();
    let dist: Vec<f64> = pts.iter().map(|p| p.distance(q)).collect();
    let mut out: Vec<f64> = Vec::new();
    let speed = ev.max_speed();
    // Kleiner Zuschlag gegen Rundung in den Schranken.
    let far = near * (1.0 + 1e-6) + 1e-12;
    let half = 0.5 * (hi - lo).abs() / n as f64;
    if any && dist.iter().any(|d| *d <= near) {
        return vec![lo];
    }
    for i in 0..=n {
        let left = if i > 0 { dist[i - 1] } else { f64::INFINITY };
        let right = if i < n { dist[i + 1] } else { f64::INFINITY };
        if exceeds(dist[i], left.min(right)) || dist[i].is_nan() {
            continue;
        }
        // Zwischen zwei Probestellen weicht die Kurve höchstens um etwa die Sehnenlänge ab.
        let reach = [i.wrapping_sub(1), i]
            .iter()
            .filter(|&&k| k < n)
            .map(|&k| pts[k].distance(pts[k + 1]))
            .fold(0.0, f64::max);
        if dist[i] > 2.0 * reach + near {
            continue;
        }
        // Jeder Punkt der beiden Teilstücke liegt höchstens `half` (Parameter) neben einer der
        // drei Proben, und keine davon ist näher an `q` als `dist[i]`.
        if dist[i] - speed * half > far {
            continue;
        }
        let (mut x0, mut x1) = (ts[i.saturating_sub(1)], ts[(i + 1).min(n)]);
        let g = |t: f64| ev.p(t).distance_squared(q);
        let r = 0.5 * (5f64.sqrt() - 1.0);
        let (mut c, mut d) = (x1 - r * (x1 - x0), x0 + r * (x1 - x0));
        let (mut gc, mut gd) = (g(c), g(d));
        let mut none = false;
        for _ in 0..GOLDEN_STEPS {
            // Nur klar im Gleichheitsabstand: An seiner Grenze entscheidet wie sonst der Endwert.
            if any && gc.min(gd).sqrt() <= near * (1.0 - 1e-6) {
                return vec![c];
            }
            // Im ganzen Restintervall kein Punkt im Gleichheitsabstand: auch der Endwert nicht.
            if dist[i] > far && gc.sqrt() - speed * (c - x0).abs().max((x1 - c).abs()) > far {
                none = true;
                break;
            }
            if gc <= gd {
                x1 = d;
                d = c;
                gd = gc;
                c = x1 - r * (x1 - x0);
                gc = g(c);
            } else {
                x0 = c;
                c = d;
                gc = gd;
                d = x0 + r * (x1 - x0);
                gd = g(d);
            }
        }
        if none {
            continue;
        }
        let t = 0.5 * (x0 + x1);
        // Ränder des Bereichs mitprüfen (Minimum genau am Ende).
        let t = [t, ts[i]]
            .into_iter()
            .min_by(|&x, &y| g(x).total_cmp(&g(y)))
            .unwrap_or(t);
        if g(t).sqrt() <= near && !out.iter().any(|&u| (u - t).abs() <= slack(s)) {
            out.push(t);
        }
    }
    out
}

/// Für jeden Strich die sortierten, eindeutigen inneren Teilparameter (t0 < t < t1, Abstand ≥ BISECT_TOL·Breite voneinander und vom Rand).
///
/// Gesammelt werden (1) alle transversalen Kreuzungen mit anderen Strichen (Vorauswahl über die
/// nach `min.x` sortierten Hüllboxen) und (2) die Parameter, an denen Endpunkte anderer Striche
/// höchstens `16·geom_tol` vom Strich entfernt liegen (Überdeckung, T-Anschlüsse). Der
/// Bereichsrand ist nie ein Teilpunkt; bei geschlossenen Strichen (ganze Periode) ist er nur die
/// Naht und zählt auch nicht als Endpunkt für andere Striche. Berührungen teilen nicht. Mehr als `MAX_STROKES` Striche oder `MAX_PAIR_TESTS` Paartests → `TooComplex`.
pub fn split_params(
    strokes: &[Stroke],
    basis: &Basis,
    extent: f64,
    progress: &Progress,
) -> Result<Vec<Vec<f64>>, DrawError> {
    split_params_counted(strokes, basis, extent, &Cell::new(0), progress)
}

/// Wie [`split_params`], mit einem gemeinsamen Paarzähler `pairs` (Strichpaare und
/// Zerlegungsschritte; `compute_view` zählt darin auch die Durchstoßpaare mit, siehe
/// `raycast::Scene::pierce_params`). Über `MAX_PAIR_TESTS` → `TooComplex`.
pub fn split_params_counted(
    strokes: &[Stroke],
    basis: &Basis,
    extent: f64,
    pairs: &Cell<u64>,
    progress: &Progress,
) -> Result<Vec<Vec<f64>>, DrawError> {
    let n = strokes.len();
    if n as u64 > MAX_STROKES {
        return Err(DrawError::TooComplex(n as u64));
    }
    progress.check()?;
    if strokes.iter().any(|s| !finite(s)) {
        return Err(DrawError::NonFinite);
    }
    for s in strokes {
        check_width(s)?;
    }
    // Bezugspunkt: Anfang des ersten Strichs (alle Striche liegen innerhalb der Ausdehnung).
    let r = strokes.first().map_or(DVec3::ZERO, |s| s.point(s.t0));
    let ctx = Ctx {
        basis,
        shift: basis.project(r),
        tol: geom_tol(extent),
        pairs,
        progress: Some(progress),
        covered: RefCell::default(),
    };
    let mut evs = Vec::with_capacity(n);
    for s in strokes {
        progress.check()?;
        evs.push(Ev::new(s, basis, r)?);
    }
    for (class, e) in covered::classes(&ctx, &evs).into_iter().zip(&mut evs) {
        e.class = Some(class);
    }
    let mut boxes = Vec::with_capacity(n);
    for s in strokes {
        progress.check()?;
        let (lo, hi) = s.bbox2(basis, ctx.near());
        if !(lo.is_finite() && hi.is_finite()) {
            return Err(DrawError::NonFinite);
        }
        boxes.push((lo, hi));
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| boxes[i].0.x.total_cmp(&boxes[j].0.x));
    let mut cand: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut seen: Vec<HashSet<(i64, i64)>> = vec![HashSet::new(); n];
    for (k, &i) in order.iter().enumerate() {
        progress.check()?;
        for &j in &order[k + 1..] {
            if boxes[j].0.x > boxes[i].1.x {
                break;
            }
            ctx.count()?;
            if boxes[j].0.y > boxes[i].1.y || boxes[i].0.y > boxes[j].1.y {
                continue;
            }
            let (a, b) = (&evs[i], &evs[j]);
            for c in cross_in(&ctx, a, b)? {
                if c.transversal {
                    cand[i].push(c.ta);
                    cand[j].push(c.tb);
                }
            }
            // Außerhalb der (gepolsterten) Hüllbox gibt es keinen Fußpunkt.
            let inside = |q: DVec2, k: usize| {
                let q = q + ctx.shift;
                let pad = DVec2::splat(ctx.near());
                q.cmpge(boxes[k].0 - pad).all() && q.cmple(boxes[k].1 + pad).all()
            };
            // Bei einem Gewinde längs der Achse enden die Kanten aller Gänge an denselben Stellen: Jede
            // braucht je Strich nur eine Suche, ihre Fußpunkte stehen danach schon in `cand`.
            let mut searched = |k: usize, q: DVec2| {
                let cell = (q / (ctx.tol * FOOT_CELL)).round();
                !seen[k].insert((cell.x as i64, cell.y as i64))
            };
            for q in ends(&b.s).into_iter().map(|t| b.p(t)) {
                if inside(q, i) && !searched(i, q) {
                    cand[i].extend(foot_params(&ctx, a, q));
                }
            }
            for q in ends(&a.s).into_iter().map(|t| a.p(t)) {
                if inside(q, j) && !searched(j, q) {
                    cand[j].extend(foot_params(&ctx, b, q));
                }
            }
        }
    }
    Ok(strokes
        .iter()
        .zip(cand)
        .map(|(s, ts)| tidy_splits(s, basis, extent, ts))
        .collect())
}

/// Bildkurven der Striche relativ zu einem gemeinsamen Bezugspunkt `r` (wie in
/// [`split_params`]): Bildpunkte und Fußpunkte für das Zusammenfassen deckungsgleicher Stücke
/// (`visibility::merge_pieces`). Gleichheitsabstand frei wählbar (Vielfaches von `geom_tol(E)`).
pub(crate) struct Images<'a> {
    basis: &'a Basis,
    r: DVec3,
    tol: f64,
}

impl<'a> Images<'a> {
    /// Gleichheitsabstand `factor · geom_tol(extent)`.
    pub(crate) fn new(basis: &'a Basis, r: DVec3, extent: f64, factor: f64) -> Images<'a> {
        Images {
            basis,
            r,
            tol: factor / NEAR_FACTOR * geom_tol(extent),
        }
    }

    /// Gleichheitsabstand im Bild.
    pub(crate) fn near(&self) -> f64 {
        NEAR_FACTOR * self.tol
    }

    /// Bereitet einen Strich für viele Fragen vor (Bezugspunkt und Ansicht dieser Bilder).
    pub(crate) fn prepare(&self, s: Stroke) -> Result<Prepared, DrawError> {
        Ok(Prepared(Ev::build(
            Cow::Owned(s),
            self.basis,
            self.r,
            false,
        )?))
    }

    /// Liegt das Bild irgendwo höchstens den Gleichheitsabstand neben `q`? Wie
    /// [`Images::feet`], ohne die Stellen zu bestimmen.
    pub(crate) fn touches(&self, s: &Prepared, q: DVec2) -> bool {
        let pairs = Cell::new(0);
        let ctx = Ctx {
            basis: self.basis,
            shift: self.basis.project(self.r),
            tol: self.tol,
            pairs: &pairs,
            progress: None,
            covered: RefCell::default(),
        };
        !feet_search(&ctx, &s.0, q, true).is_empty()
    }

    /// Parameter im Bereich von `s` (ein Stück: `t0 … t1`), an denen das Bild höchstens den
    /// Gleichheitsabstand neben `q` (relativ wie [`Prepared::point`]) liegt.
    pub(crate) fn feet(&self, s: &Prepared, q: DVec2) -> Vec<f64> {
        let pairs = Cell::new(0);
        let ctx = Ctx {
            basis: self.basis,
            shift: self.basis.project(self.r),
            tol: self.tol,
            pairs: &pairs,
            progress: None,
            covered: RefCell::default(),
        };
        foot_params(&ctx, &s.0, q)
    }
}

/// Vorbereitete Bildkurve eines Strichs für [`Images`].
pub(crate) struct Prepared(Ev<'static>);

impl Prepared {
    pub(crate) fn stroke(&self) -> &Stroke {
        &self.0.s
    }

    /// Bildpunkt bei `t`, relativ zur Projektion des Bezugspunkts.
    pub(crate) fn point(&self, t: f64) -> DVec2 {
        self.0.p(t)
    }
}

/// Spitzen eines in der Ansicht dünnen Kegelschnitts (Kreis oder Ellipse fast von der Seite
/// gesehen, kleine Halbachse der Projektion höchstens `near`): Parameter `θ*` der Spitze (die
/// zweite liegt bei `θ* + π`) und die Breite der Zone um sie, in der die Kurve höchstens etwa
/// `4·near` neben der Spitze liegt. Sonst `None`.
///
/// An der Umkehrstelle eines solchen Kegelschnitts ist der Abstand zu einem Punkt dort in `θ`
/// von vierter Ordnung flach (`≈ a²·δ⁴/4`); Fußpunktsuche und Schnittformeln treffen die
/// Spitze daher nur auf etwa `ε^{1/4}` genau, und zwei Quellen derselben Teilstelle (etwa die
/// Enden zweier Umrisslinien) lieferten zwei Teilparameter mit einem zum Punkt entarteten
/// Stück dazwischen. Teilparameter in der Zone werden deshalb genau auf die Spitze gelegt.
fn conic_tip(s: &Stroke, basis: &Basis, near: f64) -> Option<(f64, f64)> {
    let (u, v) = match &s.curve {
        Curve::Circle { frame, radius } => (frame.x * *radius, frame.y * *radius),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => (frame.x * *major, frame.y * *minor),
        _ => return None,
    };
    let (u, v) = (proj(basis, u), proj(basis, v));
    let (uu, vv, uv) = (u.dot(u), v.dot(v), u.dot(v));
    // Halbachsen² der Projektion: Eigenwerte von [[uu, uv], [uv, vv]].
    let a2 = 0.5 * (uu + vv) + (0.25 * (uu - vv) * (uu - vv) + uv * uv).sqrt();
    if !(a2 > 0.0 && a2.is_finite()) {
        return None;
    }
    let b2 = ((uu * vv - uv * uv) / a2).max(0.0);
    if b2.sqrt() > near {
        return None;
    }
    let tip = 0.5 * (2.0 * uv).atan2(uu - vv);
    Some((tip, 2.0 * (2.0 * near / a2.sqrt()).sqrt()))
}

/// Spitzen (Umkehrstellen) eines in der Ansicht dünnen Kegelschnitts (kleine Halbachse höchstens
/// `thin`) echt innerhalb `(a, b)` (siehe [`conic_tip`]); andere Striche: keine.
pub(crate) fn tip_params(s: &Stroke, basis: &Basis, thin: f64, a: f64, b: f64) -> Vec<f64> {
    let Some((th, _)) = conic_tip(s, basis, thin) else {
        return Vec::new();
    };
    let pi = std::f64::consts::PI;
    let k0 = ((a - th) / pi).floor();
    let mut out = Vec::new();
    for i in 0..(MAX_LAPS as i64 * 2 + 2) {
        let t = th + (k0 + i as f64) * pi;
        if t >= b {
            break;
        }
        if t > a {
            out.push(t);
        }
    }
    out
}

/// Legt Teilparameter in der Spitzenzone eines dünnen Kegelschnitts genau auf die Spitze
/// (siehe [`conic_tip`]); andere Striche und Parameter bleiben.
fn snap_to_tip(tip: Option<(f64, f64)>, t: f64) -> f64 {
    let Some((th, zone)) = tip else {
        return t;
    };
    let k = ((t - th) / std::f64::consts::PI).round();
    let at = th + k * std::f64::consts::PI;
    if (t - at).abs() <= zone { at } else { t }
}

/// Teilparameter eines Strichs aufbereiten: an Spitzen dünner Kegelschnitte einrasten
/// ([`conic_tip`]), dann innere, sortierte, eindeutige Parameter ([`interior_unique`]).
pub(crate) fn tidy_splits(s: &Stroke, basis: &Basis, extent: f64, ts: Vec<f64>) -> Vec<f64> {
    let tip = conic_tip(s, basis, NEAR_FACTOR * geom_tol(extent));
    interior_unique(s, ts.into_iter().map(|t| snap_to_tip(tip, t)).collect())
}

/// Innere, sortierte, eindeutige Parameter: Abstand ≥ `BISECT_TOL`·Breite vom Rand und
/// voneinander.
pub(crate) fn interior_unique(s: &Stroke, mut ts: Vec<f64>) -> Vec<f64> {
    let (lo, hi) = range(s);
    let e = slack(s);
    ts.retain(|&t| t >= lo + e && t <= hi - e);
    ts.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::with_capacity(ts.len());
    for t in ts {
        if out.last().is_none_or(|&l| t - l >= e) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ViewKind;
    use planora_math::DVec3;

    fn line(o: DVec3, d: DVec3, i: usize) -> Stroke {
        Stroke {
            curve: Curve::Line {
                origin: o,
                dir: d.normalize(),
            },
            t0: 0.0,
            t1: 20.0,
            origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge: i },
        }
    }

    #[test]
    fn pair_counter_overflow_reports_too_complex() {
        let basis = Basis::of(ViewKind::Front);
        let pairs = Cell::new(MAX_PAIR_TESTS);
        let ctx = Ctx {
            basis: &basis,
            shift: DVec2::ZERO,
            tol: geom_tol(20.0),
            pairs: &pairs,
            progress: None,
            covered: RefCell::default(),
        };
        let a = line(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0), 0);
        let circ = Stroke {
            curve: Curve::Circle {
                frame: planora_math::Frame {
                    origin: DVec3::ZERO,
                    x: DVec3::X,
                    y: DVec3::Z,
                    z: -DVec3::Y,
                },
                radius: 5.0,
            },
            t0: 0.0,
            t1: std::f64::consts::TAU,
            origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge: 1 },
        };
        // Ein zweiter, versetzter Kreis (zwei Kreuzungen): Zerlegung.
        let other = Stroke {
            curve: Curve::Circle {
                frame: planora_math::Frame {
                    origin: DVec3::new(3.0, 0.0, 1.0),
                    x: DVec3::X,
                    y: DVec3::Z,
                    z: -DVec3::Y,
                },
                radius: 4.0,
            },
            ..circ.clone()
        };
        let ev = |s| Ev::new(s, &basis, DVec3::ZERO).unwrap();
        let err = cross_in(&ctx, &ev(&circ), &ev(&other)).unwrap_err();
        assert!(matches!(err, DrawError::TooComplex(n) if n == MAX_PAIR_TESTS + 1));
        // Schnellfälle zählen keine Zerlegung: Gerade–Kreis und deckungsgleiche Kreise.
        pairs.set(MAX_PAIR_TESTS);
        assert!(cross_in(&ctx, &ev(&a), &ev(&circ)).is_ok());
        assert!(cross_in(&ctx, &ev(&circ), &ev(&circ)).unwrap().is_empty());
        assert_eq!(pairs.get(), MAX_PAIR_TESTS);
    }

    fn ctx<'a>(basis: &'a Basis, pairs: &'a Cell<u64>) -> Ctx<'a> {
        Ctx {
            basis,
            shift: DVec2::ZERO,
            tol: geom_tol(20.0),
            pairs,
            progress: None,
            covered: RefCell::default(),
        }
    }

    fn stroke(curve: Curve, t0: f64, t1: f64) -> Stroke {
        Stroke {
            curve,
            t0,
            t1,
            origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge: 0 },
        }
    }

    /// Rationale Kurve durch `points` (Grad 3, Knoten ganzzahlig).
    fn spline(points: &[DVec3], weights: &[f64]) -> Curve {
        let n = points.len();
        let knots = (0..n + 4)
            .map(|i| i.saturating_sub(3).min(n - 3) as f64)
            .collect();
        let c = planora_math::nurbs::NurbsCurve::new(3, knots, points.to_vec(), weights.to_vec());
        Curve::nurbs(c.unwrap())
    }

    /// Bogen um die z-Achse als Freiformkurve; die Höhe steigt um `rise`, `bump` beult ihn aus.
    fn helix(r: f64, from: f64, to: f64, rise: f64, bump: f64) -> Stroke {
        let arc = planora_math::nurbs::NurbsCurve::elliptic_arc(
            DVec3::ZERO,
            DVec3::X * r,
            DVec3::Y * r,
            from,
            to,
        )
        .unwrap();
        let (d0, d1) = arc.domain();
        let control: Vec<DVec3> = arc
            .control_points()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let h = rise * i as f64 / (arc.control_points().len() - 1) as f64;
                let out = if i == 1 {
                    p.normalize() * bump
                } else {
                    DVec3::ZERO
                };
                *p + out + DVec3::Z * h
            })
            .collect();
        let c = planora_math::nurbs::NurbsCurve::new(
            arc.degree(),
            arc.knots().knots().to_vec(),
            control,
            arc.weights().to_vec(),
        )
        .unwrap();
        stroke(Curve::nurbs(c), d0, d1)
    }

    /// Striche verschiedener Art für die Fußpunktsuche.
    fn mixed() -> Vec<Stroke> {
        let points = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 4.0, 1.0),
            DVec3::new(3.0, -3.0, 2.0),
            DVec3::new(5.0, 5.0, 1.0),
            DVec3::new(6.0, 0.0, 0.0),
            DVec3::new(9.0, 1.0, -1.0),
        ];
        let frame = planora_math::Frame::from_origin_normal(
            DVec3::new(1.0, 2.0, 0.0),
            DVec3::new(0.3, 0.5, 0.8),
        );
        vec![
            stroke(spline(&points, &[1.0; 6]), 0.0, 3.0),
            stroke(spline(&points, &[1.0, 5.0, 0.3, 2.0, 0.5, 1.0]), 0.2, 2.7),
            stroke(Curve::Circle { frame, radius: 4.0 }, 0.5, 5.0),
            helix(4.0, 0.3, 4.0, 2.0, 0.0),
        ]
    }

    /// [`Ev::max_speed`] begrenzt die Sehnen dichter Proben und liegt nicht beliebig hoch.
    #[test]
    fn max_speed_bounds_dense_samples() {
        for view in [ViewKind::Top, ViewKind::Front, ViewKind::Isometric] {
            let basis = Basis::of(view);
            for (k, s) in mixed().iter().enumerate() {
                let ev = Ev::new(s, &basis, DVec3::ZERO).unwrap();
                let (lo, hi) = range(s);
                let n = 20_000;
                let step = (hi - lo) / n as f64;
                let fastest = (0..n)
                    .map(|i| {
                        let t = lo + step * i as f64;
                        ev.p(t).distance(ev.p(t + step)) / step
                    })
                    .fold(0.0, f64::max);
                let bound = ev.max_speed();
                assert!(fastest <= bound * (1.0 + 1e-9), "{k}: {fastest} > {bound}");
                // Mit gleichen Gewichten ist die Schranke brauchbar scharf.
                if k != 1 {
                    assert!(bound < 5.0 * fastest, "{k}: {bound} gegen {fastest}");
                }
            }
        }
    }

    /// Fußpunktsuche mit Schranken gegen `Seg::closest` des Kernels: Wo dieser einen Punkt im
    /// Gleichheitsabstand findet, findet sie ihn auch, und wo sie einen meldet, liegt er dort.
    #[test]
    fn feet_agree_with_the_closest_point_of_the_kernel() {
        let basis = Basis::of(ViewKind::Top);
        let pairs = Cell::new(0);
        let ctx = ctx(&basis, &pairs);
        let near = ctx.near();
        let (mut found, mut missed) = (0, 0);
        for (k, s) in mixed().iter().enumerate() {
            let ev = Ev::new(s, &basis, DVec3::ZERO).unwrap();
            // Dasselbe Bild als flache Kurve für den Kernel.
            let flat = match &s.curve {
                Curve::Nurbs(c) => {
                    let control = c.control_points().iter().map(|p| p.with_z(0.0)).collect();
                    Curve::nurbs(
                        planora_math::nurbs::NurbsCurve::new(
                            c.degree(),
                            c.knots().knots().to_vec(),
                            control,
                            c.weights().to_vec(),
                        )
                        .unwrap(),
                    )
                }
                _ => continue,
            };
            let seg = planora_kernel::boolean::Seg::new(flat, s.t0, s.t1);
            for i in 0..400 {
                let t = s.t0 + (s.t1 - s.t0) * ((i * 37) % 401) as f64 / 401.0;
                let side = ev.d(t).perp().normalize();
                let off = [0.0, 0.5, 0.99, 1.01, 1.5, 30.0, 1e4][i % 7] * near;
                let q = ev.p(t) + side * off;
                let feet = foot_params(&ctx, &ev, q);
                let touches = !feet_search(&ctx, &ev, q, true).is_empty();
                let dist = seg.closest(q.extend(0.0)).1;
                if dist <= near * (1.0 - 1e-3) {
                    assert!(!feet.is_empty() && touches, "{k} {t}: {dist}");
                    found += 1;
                } else if dist > near * (1.0 + 1e-3) {
                    assert!(feet.is_empty() && !touches, "{k} {t}: {dist}");
                    missed += 1;
                }
                for f in feet {
                    assert!(ev.p(f).distance(q) <= near * (1.0 + 1e-9));
                }
            }
        }
        assert!(found > 400 && missed > 400, "{found} {missed}");
    }

    /// Schraubenkanten desselben Durchmessers längs der Achse gesehen: dieselbe Kreislinie, ohne
    /// Zerlegung. Ein anderer Radius, eine andere Mitte, eine Beule oder ein anderer Blick nicht.
    #[test]
    fn helices_seen_along_the_axis_share_one_circle() {
        let top = Basis::of(ViewKind::Top);
        let same = |a: &Stroke, b: &Stroke, basis: &Basis| {
            same_arc(
                &Ev::new(a, basis, DVec3::ZERO).unwrap(),
                &Ev::new(b, basis, DVec3::ZERO).unwrap(),
            )
        };
        let a = helix(4.925, 0.0, 3.0, 1.0, 0.0);
        let b = helix(4.925, 1.0, 4.5, -2.0, 0.0);
        assert!(same(&a, &b, &top));
        let circle = |r: f64, x: f64| {
            let frame = planora_math::Frame {
                origin: DVec3::new(x, 0.0, 7.0),
                ..planora_math::Frame::WORLD
            };
            stroke(Curve::Circle { frame, radius: r }, 0.0, 6.0)
        };
        assert!(same(&a, &circle(4.925, 0.0), &top));
        assert!(same(&circle(4.925, 0.0), &a, &top));
        assert!(!same(&a, &circle(4.925 + 1.01 * ARC_TOL, 0.0), &top));
        assert!(!same(&a, &circle(4.925, 1.01 * ARC_TOL), &top));
        assert!(!same(&a, &helix(4.925, 0.0, 3.0, 1.0, 1e-4), &top));
        assert!(!same(&a, &b, &Basis::of(ViewKind::Front)));
        // Eine Strecke ist kein Kreis.
        assert!(!same(&a, &line(DVec3::ZERO, DVec3::X, 0), &top));
        let pairs = Cell::new(MAX_PAIR_TESTS);
        let ctx = ctx(&top, &pairs);
        let ev = |s| Ev::new(s, &top, DVec3::ZERO).unwrap();
        assert!(cross_in(&ctx, &ev(&a), &ev(&b)).unwrap().is_empty());
        assert_eq!(pairs.get(), MAX_PAIR_TESTS, "keine Zerlegung");
    }

    /// Ebene Ränder genau von der Seite liegen auf einer Geraden, gleiche Freiformkurven
    /// hintereinander auf demselben Bild: keine Zerlegung. Knapp daneben gilt beides nicht.
    #[test]
    fn copies_and_flat_rims_seen_from_the_side_need_no_subdivision() {
        let front = Basis::of(ViewKind::Front);
        let rim = |x: f64, y: f64, z: f64, lift: f64| {
            let p: Vec<DVec3> = [(0.0, 0.0), (1.0, 2.0), (3.0, 2.5), (4.0, -1.0), (6.0, 0.5)]
                .iter()
                .enumerate()
                .map(|(i, q)| DVec3::new(x + q.0, y + q.1, z + lift * (i % 3) as f64))
                .collect();
            stroke(spline(&p, &[1.0; 5]), 0.0, 1.0)
        };
        let circle = |x: f64, z: f64| {
            let frame = planora_math::Frame {
                origin: DVec3::new(x, 0.0, z),
                ..planora_math::Frame::WORLD
            };
            stroke(Curve::Circle { frame, radius: 2.0 }, 0.0, 6.0)
        };
        let steps = |a: &Stroke, b: &Stroke| {
            let pairs = Cell::new(0);
            let c = ctx(&front, &pairs);
            let ev = |s| Ev::new(s, &front, DVec3::ZERO).unwrap();
            let roots = cross_in(&c, &ev(a), &ev(b)).unwrap();
            (roots.iter().filter(|c| c.transversal).count(), pairs.get())
        };
        let a = rim(0.0, 0.0, 5.0, 0.0);
        assert_eq!(steps(&a, &rim(1.3, 7.0, 5.0, 0.0)), (0, 0), "versetzt");
        assert_eq!(steps(&a, &circle(1.0, 5.0)), (0, 0), "Kreis");
        assert_eq!(steps(&circle(0.0, 5.0), &circle(1.0, 5.0)), (0, 0));
        let edge = line(DVec3::new(-5.0, 1.0, 5.0), DVec3::X, 0);
        assert_eq!(steps(&edge, &a), (0, 0), "Kante");
        // Gleiche räumliche Ränder hintereinander.
        let wavy = rim(0.0, 0.0, 5.0, 0.7);
        assert_eq!(steps(&wavy, &rim(0.0, 9.0, 5.0, 0.7)), (0, 0), "Muster");
        // Etwas tiefer ist es weder dasselbe Bild noch dieselbe Gerade.
        assert!(steps(&a, &rim(1.3, 7.0, 5.0 - 1e-3, 0.0)).1 > 0);
        assert!(steps(&wavy, &rim(1e-3, 9.0, 5.0, 0.7)).1 > 0);
        // Eine querende Kante bleibt eine Kreuzung.
        let across = line(DVec3::new(2.0, 0.0, 0.0), DVec3::Z, 0);
        assert_eq!(steps(&across, &a).0, 1);
    }

    /// Dieselbe Kurve mit anderen Kontrollpunkten und anderen Enden: das Stück `from…to` von
    /// `spline(points, [1; n])`, in Bézier-Stücke bei `cuts` geteilt, um `off` verschoben und in den
    /// Kontrollpunkten um bis zu `noise` verbeult.
    fn recut(c: &Curve, at: &[f64], off: DVec3, noise: f64) -> Stroke {
        let Curve::Nurbs(c) = c else { unreachable!() };
        let segs = c.bezier_segments();
        let mut cuts: Vec<f64> = at.to_vec();
        let (from, to) = (at[0], at[at.len() - 1]);
        cuts.extend(segs.iter().map(|g| g.u.0).filter(|u| *u > from && *u < to));
        cuts.sort_by(f64::total_cmp);
        let (mut points, mut knots) = (Vec::new(), vec![0.0; 4]);
        for (k, w) in cuts.windows(2).enumerate() {
            let m = 0.5 * (w[0] + w[1]);
            let g = segs.iter().find(|g| g.u.0 <= m && m <= g.u.1).unwrap();
            let wide = g.u.1 - g.u.0;
            let part = bezier_part(g, (w[0] - g.u.0) / wide, (w[1] - g.u.0) / wide);
            points.extend(&part[usize::from(k > 0)..]);
            knots.extend([k as f64 + 1.0; 3]);
        }
        knots.push(knots[knots.len() - 1]);
        let end = cuts.len() as f64 - 1.0;
        for (i, p) in points.iter_mut().enumerate() {
            *p += off + DVec3::Y * noise * [1.0, -1.0, 0.3][i % 3];
        }
        let n = points.len();
        let c = planora_math::nurbs::NurbsCurve::new(3, knots, points, vec![1.0; n]);
        stroke(Curve::nurbs(c.unwrap()), 0.0, end)
    }

    fn crossings(basis: &Basis, a: &Stroke, b: &Stroke) -> (Vec<Cross>, u64) {
        let pairs = Cell::new(0);
        let c = ctx(basis, &pairs);
        let ev = |s| Ev::new(s, basis, DVec3::ZERO).unwrap();
        let mut roots = cross_in(&c, &ev(a), &ev(b)).unwrap();
        roots.retain(|c| c.transversal);
        (roots, pairs.get())
    }

    fn wave() -> Curve {
        let p = [
            (0.0, 0.0),
            (1.0, 2.0),
            (3.0, 2.5),
            (4.0, -1.0),
            (6.0, 0.5),
            (8.0, 3.0),
            (9.0, 1.0),
        ];
        spline(&p.map(|(x, y)| DVec3::new(x, y, 0.0)), &[1.0; 7])
    }

    /// Obere und untere Kanten senkrechter Wände von oben: Das eine Bild liegt ganz auf dem anderen,
    /// hat aber andere Kontrollpunkte und andere Enden. Das kostet wenige Schritte und ergibt keine
    /// Teilstellen, auch wenn die Kurven um die Genauigkeit des Kernels voneinander abweichen.
    #[test]
    fn a_curve_lying_on_a_longer_one_is_not_ground_down() {
        let top = Basis::of(ViewKind::Top);
        let long = stroke(wave(), 0.0, 4.0);
        let up = DVec3::Z * 3.0;
        for (at, noise) in [
            (&[0.7, 1.4, 2.2, 3.1][..], 0.0),
            (&[0.7, 1.4, 2.2, 3.1], 1e-6),
            (&[0.0, 0.3, 4.0], 1e-6),
            (&[0.0, 2.5], 3e-8),
        ] {
            let short = recut(&wave(), at, up, noise);
            for (a, b) in [(&long, &short), (&short, &long)] {
                let (roots, steps) = crossings(&top, a, b);
                assert!(roots.is_empty(), "{at:?} {noise:e}: {roots:?}");
                assert!(steps < 1500, "{at:?} {noise:e}: {steps} Schritte");
            }
        }
        // Rückwärts durchlaufen.
        let mut back = recut(&wave(), &[0.7, 1.9, 3.1], up, 1e-6);
        std::mem::swap(&mut back.t0, &mut back.t1);
        assert!(crossings(&top, &long, &back).0.is_empty());
    }

    /// Beginnt das Bild mit einem winzigen Haken (die Kante steigt dort fast senkrecht), gilt dasselbe:
    /// Die kurze Kurve beginnt mit ihm oder erst dahinter, wo die lange den Anfang zum zweiten Mal
    /// trifft.
    #[test]
    fn a_hook_at_the_common_end_does_not_matter() {
        let top = Basis::of(ViewKind::Top);
        let p = [
            (0.0, 0.0),
            (-0.002, 0.0),
            (-0.002, 0.0),
            (0.0, 0.0),
            (1.0, 2.0),
            (3.0, 2.5),
            (4.0, -1.0),
        ]
        .map(|(x, y)| DVec3::new(x, y, 0.0));
        // Der Haken nimmt nur ein Hundertstel des Bereichs ein.
        let k = [0.0, 0.0, 0.0, 0.0, 0.01, 0.01, 0.01, 1.0, 1.0, 1.0, 1.0];
        let c = planora_math::nurbs::NurbsCurve::new(3, k.to_vec(), p.to_vec(), vec![1.0; 7]);
        let c = Curve::nurbs(c.unwrap());
        let long = stroke(c.clone(), 0.0, 1.0);
        for at in [[0.0, 0.004, 0.4], [0.01, 0.2, 0.4]] {
            let short = recut(&c, &at, DVec3::Z, 1e-7);
            for (a, b) in [(&long, &short), (&short, &long)] {
                let (roots, steps) = crossings(&top, a, b);
                assert!(
                    roots.len() <= 1 && steps < 1500,
                    "{at:?} {steps}: {roots:?}"
                );
            }
        }
    }

    /// Die Kante eines schrägen Schnitts läuft im Bild hin und auf derselben Linie zurück; eine andere
    /// Kante liegt auf beiden Wegen.
    #[test]
    fn a_curve_that_runs_back_over_itself_is_covered_both_ways() {
        let top = Basis::of(ViewKind::Top);
        let c = wave();
        let Curve::Nurbs(there) = recut(&c, &[0.3, 1.7, 3.6], DVec3::Z, 1e-7).curve else {
            unreachable!()
        };
        let there = there.bezier_segments();
        let back = there.iter().rev().map(|g| {
            let up = g.control.iter().rev().map(|p| *p + DVec3::Z);
            up.collect::<Vec<_>>()
        });
        let mut points = vec![there[0].control[0]];
        let mut knots = vec![0.0; 4];
        let all = there.iter().map(|g| g.control.clone()).chain(back);
        for (k, g) in all.enumerate() {
            points.extend(&g[1..]);
            knots.extend([k as f64 + 1.0; 3]);
        }
        let end = knots[knots.len() - 1];
        knots.push(end);
        let n = points.len();
        let long = planora_math::nurbs::NurbsCurve::new(3, knots, points, vec![1.0; n]);
        let long = stroke(Curve::nurbs(long.unwrap()), 0.0, end);
        // Gleich lang wie ein Weg, und ein Stück aus der Mitte.
        for at in [[0.3, 2.2, 3.6], [0.9, 2.2, 3.1]] {
            let short = recut(&c, &at, DVec3::ZERO, 1e-7);
            for (a, b) in [(&long, &short), (&short, &long)] {
                let (roots, steps) = crossings(&top, a, b);
                assert!(
                    roots.len() <= 4 && steps < 3000,
                    "{at:?} {steps}: {} {roots:?}",
                    roots.len()
                );
            }
        }
    }

    /// Eine senkrechte Kante von oben, um 2e-8 mm schief: Sie wird nicht verworfen (kein Punkt), kreuzt
    /// die Freiformkante an ihrem Ende aber auch nicht an vielen Stellen.
    #[test]
    fn an_edge_seen_as_a_dot_does_not_cross_a_curve() {
        let top = Basis::of(ViewKind::Top);
        let curve = stroke(wave(), 0.0, 4.0);
        let at = curve.point(1.3);
        let d = curve.curve.tangent(1.3).normalize();
        let edge = line(at - d * 1e-8, DVec3::Z + d * 1e-9, 0);
        for (a, b) in [(&curve, &edge), (&edge, &curve)] {
            let (roots, steps) = crossings(&top, a, b);
            assert!(roots.is_empty() && steps < 10, "{steps}: {roots:?}");
        }
        // Das Ende der Kante teilt die Kurve weiterhin.
        let splits = split_params(&[curve, edge], &top, 20.0, &Progress::new()).unwrap();
        assert!(
            splits[0].iter().any(|t| (t - 1.3).abs() < 1e-6),
            "{splits:?}"
        );
    }

    /// Was neben dem aufliegenden Teil liegt, wird weiter gefunden: Die lange Kurve schneidet die
    /// kurze später noch einmal. Und eine Kurve, die nur fast aufliegt, gilt nicht als aufliegend.
    #[test]
    fn crossings_beside_the_common_part_survive() {
        let top = Basis::of(ViewKind::Top);
        // Eine Schleife, die ihren eigenen Anfang kreuzt.
        let p = [
            (0.0, 0.0),
            (3.0, 0.0),
            (6.0, 0.5),
            (8.0, 4.0),
            (4.0, 6.0),
            (2.0, 3.0),
            (2.0, -4.0),
        ];
        let c = spline(&p.map(|(x, y)| DVec3::new(x, y, 0.0)), &[1.0; 7]);
        let long = stroke(c.clone(), 0.0, 4.0);
        let short = recut(&c, &[0.0, 0.4, 1.0], DVec3::Z, 1e-7);
        for (a, b, flip) in [(&long, &short, false), (&short, &long, true)] {
            let (roots, _) = crossings(&top, a, b);
            assert_eq!(roots.len(), 1, "{roots:?}");
            let on_long = if flip { roots[0].tb } else { roots[0].ta };
            assert!(on_long > 3.0, "{on_long}");
        }
        // Um 1e-3 mm gekippt: eine echte Kreuzung.
        let long = stroke(wave(), 0.0, 4.0);
        let mut tilted = recut(&wave(), &[0.7, 2.0, 3.1], DVec3::Z, 0.0);
        if let Curve::Nurbs(c) = &tilted.curve {
            let m = c
                .transformed(|p| p + DVec3::Y * 1e-3 * (p.x - 4.0))
                .unwrap();
            tilted.curve = Curve::nurbs(m);
        }
        assert_eq!(crossings(&top, &long, &tilted).0.len(), 1);
    }

    /// Eine geschlossene Kurve: Das aufliegende Stück darf über ihre Naht laufen.
    #[test]
    fn a_piece_across_the_seam_lies_on_the_closed_curve() {
        let top = Basis::of(ViewKind::Top);
        // Glatt geschlossen: gleichmäßige Knoten, die ersten drei Punkte wiederholt, dann eingespannt.
        let ring: Vec<DVec3> = (0..10)
            .map(|i| {
                let w = std::f64::consts::TAU * (i % 7) as f64 / 7.0;
                DVec3::new((5.0 + (i % 7 % 2) as f64) * w.cos(), 4.0 * w.sin(), 0.0)
            })
            .collect();
        let at = |u: f64| {
            // Gleichmäßiger kubischer B-Spline, Stück `floor(u)`.
            let k = (u.floor() as usize).min(6);
            let x = u - k as f64;
            let b = [
                (1.0 - x).powi(3),
                3.0 * x.powi(3) - 6.0 * x * x + 4.0,
                -3.0 * x.powi(3) + 3.0 * x * x + 3.0 * x + 1.0,
                x.powi(3),
            ];
            (0..4).map(|j| ring[k + j] * (b[j] / 6.0)).sum::<DVec3>()
        };
        let bezier = |from: f64, pieces: usize, wide: f64| {
            let (mut points, mut knots) = (vec![at(from)], vec![0.0; 4]);
            let slope = |u: f64, side: f64| {
                let h = 1e-4;
                // Genau genug: Das Rauschen bleibt weit unter 1e-6.
                let f = |d: f64| at((u + side * d).rem_euclid(7.0));
                (f(h) * 4.0 - f(2.0 * h) - f(0.0) * 3.0) * (side / (2.0 * h))
            };
            for k in 0..pieces {
                let (u0, u1) = (from + k as f64 * wide, from + (k + 1) as f64 * wide);
                let (p0, p1) = (at(u0.rem_euclid(7.0)), at(u1.rem_euclid(7.0)));
                points.extend([
                    p0 + slope(u0, 1.0) * (wide / 3.0),
                    p1 - slope(u1, -1.0) * (wide / 3.0),
                    p1,
                ]);
                knots.extend([k as f64 + 1.0; 3]);
            }
            knots.push(pieces as f64);
            let n = points.len();
            let c = planora_math::nurbs::NurbsCurve::new(3, knots, points, vec![1.0; n]).unwrap();
            stroke(Curve::nurbs(c), 0.0, pieces as f64)
        };
        let whole = bezier(0.0, 7, 1.0);
        assert!(is_closed(&whole));
        for other in [
            bezier(5.5, 6, 0.5),
            bezier(5.0, 4, 1.0),
            bezier(3.0, 7, 1.0),
        ] {
            for (a, b) in [(&whole, &other), (&other, &whole)] {
                let (roots, steps) = crossings(&top, a, b);
                assert!(roots.is_empty(), "{roots:?}");
                assert!(steps < 2500, "{steps} Schritte");
            }
        }
    }

    /// Das Zusammenfassen über Fächer liefert dasselbe wie der Vergleich mit allen bisherigen
    /// Wurzeln, auch über die Naht einer geschlossenen Kurve.
    #[test]
    fn merging_roots_by_slots_matches_the_full_search() {
        let basis = Basis::of(ViewKind::Top);
        let pairs = Cell::new(0);
        let ctx = ctx(&basis, &pairs);
        let full = std::f64::consts::TAU;
        let frame = planora_math::Frame::WORLD;
        for s in [
            stroke(Curve::Circle { frame, radius: 5.0 }, 0.0, full),
            stroke(Curve::Circle { frame, radius: 5.0 }, 1.0, 1.0 + full),
            helix(5.0, 0.0, 3.0, 0.0, 0.0),
        ] {
            let ev = Ev::new(&s, &basis, DVec3::ZERO).unwrap();
            let (lo, hi) = range(&s);
            let w = hi - lo;
            // Haufen dicht beieinander, zwei davon beidseits der Naht.
            let roots: Vec<(f64, f64)> = (0..600)
                .map(|i| {
                    let base = [0.0, 0.2, 0.2 + 1.5 * LEAF_REL, 0.7, 1.0][i % 5];
                    let jitter = (((i * 71) % 113) as f64 / 113.0 - 0.5) * 2.5 * LEAF_REL;
                    let s = lo + w * (base + jitter).clamp(0.0, 1.0);
                    (s, s)
                })
                .collect();
            // Zwei gleiche Kurven: keine Wurzel ist transversal, der Fehler ist immer null.
            let mut want: Vec<(f64, f64)> = Vec::new();
            for &(a, b) in &roots {
                let same = |e: &&(f64, f64)| {
                    param_dist(&s, e.0, a) <= LEAF_REL * w && param_dist(&s, e.1, b) <= LEAF_REL * w
                };
                if want.iter().find(same).is_none() {
                    want.push((a, b));
                }
            }
            want.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut got: Vec<(f64, f64)> = finish(&ctx, &ev, &ev, roots)
                .iter()
                .map(|c| (c.ta, c.tb))
                .collect();
            got.sort_by(|x, y| x.0.total_cmp(&y.0));
            assert_eq!(got, want);
            assert!(want.len() >= 4 && want.len() < 40, "{}", want.len());
        }
    }

    #[test]
    fn coincident_conics_are_recognised_by_their_image() {
        // Dieselbe Bildellipse mit anderem Anfangswinkel, anderem Umlaufsinn und in anderer
        // Tiefe: deckungsgleich. Eine um 1e-6 größere oder verschobene nicht.
        let basis = Basis::of(ViewKind::Top);
        let pairs = Cell::new(0);
        let ctx = Ctx {
            basis: &basis,
            shift: DVec2::ZERO,
            tol: geom_tol(20.0),
            pairs: &pairs,
            progress: None,
            covered: RefCell::default(),
        };
        let circ = |z: f64, a: f64, flip: bool, r: f64, dx: f64| {
            let x = DVec3::new(a.cos(), a.sin(), 0.0);
            let y = DVec3::new(-a.sin(), a.cos(), 0.0) * if flip { -1.0 } else { 1.0 };
            Stroke {
                curve: Curve::Circle {
                    frame: planora_math::Frame {
                        origin: DVec3::new(dx, 0.0, z),
                        x,
                        y,
                        z: x.cross(y),
                    },
                    radius: r,
                },
                t0: 0.0,
                t1: std::f64::consts::TAU,
                origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge: 0 },
            }
        };
        let same = |a: &Stroke, b: &Stroke| {
            same_conic(
                &ctx,
                &Ev::new(a, &basis, DVec3::ZERO).unwrap(),
                &Ev::new(b, &basis, DVec3::ZERO).unwrap(),
            )
        };
        let base = circ(0.0, 0.0, false, 5.0, 0.0);
        assert!(same(&base, &circ(7.0, 1.3, true, 5.0, 0.0)));
        assert!(!same(&base, &circ(7.0, 1.3, true, 5.000001, 0.0)));
        assert!(!same(&base, &circ(0.0, 0.0, false, 5.0, 1e-6)));
        assert_eq!(pairs.get(), 0);
    }

    #[test]
    fn absurd_conic_parameter_ranges_are_capped() {
        // Ein Kreis über 1e15 rad: Die Wurzeldarstellungen θ + k·2π dürfen die Schleife nicht
        // über ~1e14 Umläufe treiben; gemeldet werden höchstens MAX_LAPS je Wurzel.
        let basis = Basis::of(ViewKind::Top);
        let s = Stroke {
            curve: Curve::Circle {
                frame: planora_math::Frame::WORLD,
                radius: 5.0,
            },
            t0: 0.0,
            t1: 1e15,
            origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge: 0 },
        };
        assert_eq!(periodic_in_range(&s, 0.5).len(), MAX_LAPS);
        let l = line(DVec3::new(-10.0, 0.0, 0.0), DVec3::X, 1);
        let c = stroke_cross(&l, &s, &basis, 20.0).unwrap();
        assert!(c.len() <= 2 * MAX_LAPS, "{}", c.len());
        let nan = Stroke {
            t1: f64::INFINITY,
            ..s.clone()
        };
        assert!(periodic_in_range(&nan, 0.5).is_empty());
    }

    #[test]
    fn a_zero_width_piece_is_a_leaf_at_once() {
        // Ein Abschnitt der Breite 0 (Punkt auf einem Kreis) gegen den Kreis selbst: Er muss
        // sofort als Blatt gelten. Mit `width < leaf` (leaf = 0) würde er bis zur Tiefengrenze
        // halbiert, die Paarzahl wüchse mit jeder Stufe und erreichte die Grenze.
        let basis = Basis::of(ViewKind::Top);
        let start = MAX_PAIR_TESTS - 100_000;
        let pairs = Cell::new(start);
        let ctx = Ctx {
            basis: &basis,
            shift: DVec2::ZERO,
            tol: geom_tol(20.0),
            pairs: &pairs,
            progress: None,
            covered: RefCell::default(),
        };
        let circ = |t0: f64, t1: f64, edge: usize| Stroke {
            curve: Curve::Circle {
                frame: planora_math::Frame::WORLD,
                radius: 5.0,
            },
            t0,
            t1,
            origin: crate::stroke::StrokeOrigin::Edge { body: 0, edge },
        };
        let (dot, full) = (circ(1.0, 1.0, 0), circ(0.0, std::f64::consts::TAU, 1));
        let ev = |s| Ev::new(s, &basis, DVec3::ZERO).unwrap();
        assert!(cross_in(&ctx, &ev(&dot), &ev(&full)).is_ok());
        assert!(pairs.get() - start < 10_000, "{}", pairs.get() - start);
    }
}
