//! Exakte Schnittkurven zweier Quadriken (TP 6). Stufe 1: zwei Zylinder mit nicht parallelen
//! Achsen (Querbohrung, außermittige und schräge Bohrung, Streifschnitt, Berührung). Stufe 2
//! (Etappe 2): Zylinder–Kegel, Kegel–Kegel, Kugel gegen beide; eine Kegelspitze auf der
//! anderen Fläche als doppelte Nullstelle (Haltepunkt) und Monge-Fälle als zwei Kegelschnitte.
//!
//! Rechenweg: Die Mantellinien einer Regelfläche A (`ruled`; Zylinder, sonst Kegel, siehe
//! `parameter_side`) bei θ, `P(θ, h) = p(θ) + h d(θ)`, eingesetzt in die Quadrik B ergeben
//! `α(θ) h² + β(θ) h + γ(θ) = 0`; bei zwei Zylindern ist `α = 1 − (z_a·z_b)²` fest. Wird α null,
//! wandert eine Wurzel ins Unendliche (unbeschränkter Ast, Rückfall). Die Nullstellen von
//! `D(θ) = β² − 4αγ` teilen den Umfang in Bereiche; in einem Bereich mit `D > 0` gibt es zwei
//! Äste `h±(θ)`, die sich an einfachen Nullstellen treffen (Wende). Eine doppelte Nullstelle mit `D ≥ 0` beiderseits ist ein
//! Berührpunkt im Inneren der Kurve (Acht): dort wird geteilt, jede Schleife beginnt und endet im
//! Berührpunkt. Eine doppelte Nullstelle mit `D ≤ 0` beiderseits ist eine reine Berührung. Singulär
//! sind gleiche Radien mit sich schneidenden Achsen (T-Stück, Kreuzstück, TP 6 Task 4): dort ist
//! der Schnitt zwei Ellipsen in den Winkelhalbierenden-Ebenen der Achsen; sie werden vor der
//! Bereichsbildung erkannt und direkt ausgegeben.
//!
//! Kegel: Die Quadrik umfasst beide Äste (über die Spitze hinaus), `Surface::Cone` meint nur den
//! Ast `r + s·h ≥ 0`. Schleifen und Berührpunkte am Gegenast (von A oder B) fallen weg.
//!
//! Die Stützpunkte liegen exakt auf beiden Flächen, ihre Tangenten (`n_a × n_b`) sind exakt.
//! Die Kurve ist eine C1-Kette kubischer Hermite-Stücke (B-Spline Grad 3 mit doppelten
//! Innenknoten), adaptiv geteilt, bis jedes Stück an drei inneren Stellen auf beiden Flächen
//! liegt; danach Prüfung der ganzen Kurve zwischen den Stützpunkten. Reicht sie nicht, wird
//! dichter geteilt, bis `MAX_EXACT_POINTS` erreicht ist; dann Rückfall (`Unsupported`).
//! `NurbsCurve::fit` taugt hier nicht: er ist auf 512 Kontrollpunkte begrenzt und schwingt nahe
//! dieser Grenze zwischen den Stützpunkten weit aus.

mod crossings;
mod ruled;

pub(super) use crossings::{curve_crossings, pair_crossings};
use ruled::{Quadric, Ruled};

use super::section::plane_cone_conic;
use super::surfsurf::{SurfaceIntersection, intersect_surfaces};
use crate::geometry::{Curve, Surface};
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
///
/// Der Schnittweg ruft [`quadric_quadric`], das für zwei Zylinder zu
/// [`cylinder_cylinder_counted`] verzweigt; diese Funktion nutzen nur noch die Tests.
#[cfg(test)]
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
    let ((f1, r1), (f2, r2)) = if ra <= rb {
        ((fa, ra), (fb, rb))
    } else {
        ((fb, rb), (fa, ra))
    };
    let b = Quadric::from_surface(&Surface::Cylinder {
        frame: *f2,
        radius: r2,
    })
    .expect("a cylinder is a quadric");
    let pair = Pair::new(Ruled::cylinder(f1, r1), b);
    // Bei zwei Zylindern ist α = 1 − (z_a·z_b)² für alle θ gleich.
    if !(ra > 0.0 && rb > 0.0) || pair.coeffs(0.0).0.sqrt() <= tol.angular {
        return (SurfaceIntersection::Unsupported, 0);
    }
    // Singulärer Fall (T-Stück, Kreuzstück) vor der Bereichsbildung: dort entartet D(θ).
    if let Some(res) = equal_radii_ellipses(&pair, fa, ra, fb, rb, tol) {
        return (res, 0);
    }
    pair.trace(tol)
}

/// Schnitt zweier Quadriken ohne Freiform (Zylinder, Kegel, Kugel gegen eine der beiden):
/// `Curves` (geschlossene, als exakt gekennzeichnete Kurven), `Touch`, `None` oder
/// `Unsupported` (Rückfall auf den numerischen Weg). Zwei Zylinder rechnet unverändert
/// [`cylinder_cylinder`]. Gedacht für Paare, die `intersect_surfaces` ablehnt; koaxiale Paare
/// (auch Kugelmittelpunkt auf der Achse) rechnet dort `revolve_pair` schon exakt. Die Kugel ist
/// immer die Quadrik B; dort ist `α = |d|² > 0`, es gibt keinen unbeschränkten Ast.
///
/// `Unsupported` zudem: zwei Kugeln (Kreis, rechnet `intersect_surfaces`), keine sichere
/// Geradenschar ([`parameter_side`]: Kugel gegen Kegel mit der Spitze auf der Kugel, zwei Kegel mit
/// der Spitze je auf der anderen Fläche), und bei einem unbeschränkten Ast (`α(θ)` wird null: eine
/// Mantellinie läuft parallel zu einer Mantellinie des Kegels B).
///
/// Liegt die Spitze des Kegels B auf der Fläche A (Fall 13), hat `D` dort eine doppelte
/// Nullstelle wie die Acht: Die Schleifen beginnen und enden in der Spitze (Haltepunkt über
/// [`pair_crossings`]). Monge-Fälle (gemeinsame eingeschriebene Kugel) ergeben zwei
/// Kegelschnitte ([`monge_conics`]).
pub(super) fn quadric_quadric(a: &Surface, b: &Surface, tol: &Tolerance) -> SurfaceIntersection {
    quadric_quadric_counted(a, b, tol).0
}

/// Wie [`quadric_quadric`], dazu die größte Zahl Stützpunkte einer Schleife.
pub(super) fn quadric_quadric_counted(
    a: &Surface,
    b: &Surface,
    tol: &Tolerance,
) -> (SurfaceIntersection, usize) {
    if let (
        Surface::Cylinder {
            frame: fa,
            radius: ra,
        },
        Surface::Cylinder {
            frame: fb,
            radius: rb,
        },
    ) = (a, b)
    {
        return cylinder_cylinder_counted(fa, *ra, fb, *rb, tol);
    }
    let (Some(qa), Some(qb)) = (Quadric::from_surface(a), Quadric::from_surface(b)) else {
        return (SurfaceIntersection::Unsupported, 0);
    };
    if qa.is_sphere() && qb.is_sphere() {
        // Zwei Kugeln haben keine Geradenschar; ihr Kreis kommt aus `intersect_surfaces`.
        return (SurfaceIntersection::Unsupported, 0);
    }
    // Eine Kegelspitze auf der anderen Fläche ist nur zulässig, wenn sie nicht auf der
    // Geradenschar liegt (sonst liefert `parameter_side` nichts): Dann ist sie eine doppelte
    // Nullstelle von D wie die Acht.
    let Some((ruled, quadric, side)) = parameter_side(a, b, tol) else {
        return (SurfaceIntersection::Unsupported, 0);
    };
    let pair = Pair::new(ruled, quadric);
    if pair.unbounded(tol) {
        return (SurfaceIntersection::Unsupported, 0);
    }
    // Die Nullstellen von D braucht der Monge-Weg wie die Verfolgung: einmal rechnen.
    let Some(roots) = pair.events(tol) else {
        return (SurfaceIntersection::Unsupported, 0);
    };
    if let Some(sphere) = monge(&qa, &qb, tol)
        && let Some(res) = monge_conics(&pair, &roots, side, sphere, tol)
    {
        return (res, 0);
    }
    pair.trace_roots(roots, tol)
}

/// Spitze des Kegels `cone` höchstens `tol.linear` neben der Quadrik `other` (beide Äste)?
fn apex_on(cone: &Quadric, other: &Quadric, tol: &Tolerance) -> bool {
    cone.apex()
        .is_some_and(|p| other.distance_any_sheet(p).abs() <= tol.linear)
}

/// Läuft der Schnitt der Flächen `a` und `b` durch eine Kegelspitze (Spitze eines der beiden
/// Kegel höchstens `tol.linear` neben der anderen Fläche, beim Kegel auf dessen eigenem Ast)?
/// Für die Meldung, wenn kein Weg den Schnitt sicher rechnet.
pub(in crate::boolean) fn through_cone_apex(a: &Surface, b: &Surface, tol: &Tolerance) -> bool {
    let (Some(qa), Some(qb)) = (Quadric::from_surface(a), Quadric::from_surface(b)) else {
        return false;
    };
    let on = |cone: &Quadric, other: &Quadric| {
        cone.apex()
            .is_some_and(|p| other.distance(p).abs() <= tol.linear && other.on_sheet(p, tol))
    };
    on(&qa, &qb) || on(&qb, &qa)
}

/// Welche Fläche liefert die Geradenschar: zuerst ein Zylinder, dann ein Kegel, dessen Spitze
/// mehr als `tol.linear` von der anderen Fläche (beide Äste) entfernt ist, nie die Kugel. Die
/// andere Fläche wird zur Quadrik; dazu die Fläche der Geradenschar selbst. `None`: kein sicherer
/// Parameter (Spitze der einzigen Regelfläche auf der anderen Fläche) oder keine Quadrik.
fn parameter_side<'s>(
    a: &'s Surface,
    b: &'s Surface,
    tol: &Tolerance,
) -> Option<(Ruled, Quadric, &'s Surface)> {
    let ruled = |s: &Surface| match *s {
        Surface::Cylinder { frame, radius } if radius > 0.0 => {
            Some(Ruled::cylinder(&frame, radius))
        }
        Surface::Cone {
            frame,
            radius,
            slope,
        } => Some(Ruled::cone(&frame, radius, slope)),
        _ => None,
    };
    let is_cylinder = |s: &Surface| matches!(s, Surface::Cylinder { .. });
    let (qa, qb) = (Quadric::from_surface(a)?, Quadric::from_surface(b)?);
    if is_cylinder(a) {
        return Some((ruled(a)?, qb, a));
    }
    if is_cylinder(b) {
        return Some((ruled(b)?, qa, b));
    }
    for (s, q, other) in [(a, &qa, qb), (b, &qb, qa)] {
        if matches!(s, Surface::Cone { .. }) && !apex_on(q, &other, tol) {
            return Some((ruled(s)?, other, s));
        }
    }
    None
}

/// Monge-Fall: Die Achsen schneiden sich (Abstand ≤ `tol.linear`, nicht parallel) in `c`, und
/// `c` hat zu beiden Flächen denselben Abstand `ρ > tol.linear` (Unterschied ≤ `tol.linear`;
/// gemeinsame eingeschriebene Kugel). Die Schwelle ist dieselbe wie bei „fast singulär“ in
/// [`equal_radii_ellipses`]; knapp daneben rechnet der allgemeine Weg (oder fällt zurück).
/// Liefert Mittelpunkt und Radius der Kugel.
fn monge(qa: &Quadric, qb: &Quadric, tol: &Tolerance) -> Option<(DVec3, f64)> {
    let ((oa, za), (ob, zb)) = (qa.axis()?, qb.axis()?);
    let denom = za.cross(zb).length_squared();
    if denom.sqrt() <= tol.angular {
        return None;
    }
    let w = oa - ob;
    let (c, d, e) = (za.dot(zb), za.dot(w), zb.dot(w));
    let pa = oa + za * ((c * e - d) / denom);
    let pb = ob + zb * ((e - c * d) / denom);
    let apart = pa.distance(pb);
    if apart.is_nan() || apart > tol.linear {
        return None;
    }
    let center = (pa + pb) * 0.5;
    // Auf der Achse ist der Abstand zur Quadrik (beim Kegel zum Ast dieser Höhe) genau `ρ`.
    let (rho_a, rho_b) = (
        qa.distance_any_sheet(center).abs(),
        qb.distance_any_sheet(center).abs(),
    );
    (rho_a > tol.linear && (rho_a - rho_b).abs() <= tol.linear)
        .then_some((center, 0.5 * (rho_a + rho_b)))
}

/// Zwei Kegelschnitte im Monge-Fall: `D` hat genau zwei doppelte Nullstellen (die
/// Kreuzungspunkte) und ist sonst positiv. Die Kreuzungspunkte `X1`, `X2` selbst kommen genau aus
/// der Kugel `sphere` (Mittelpunkt, Radius): Sie sind die Schnittpunkte ihrer beiden Berührkreise
/// (das Minimum von `D` liegt in θ nur auf etwa `√ε` genau). Jede Ebene geht durch `X1`, `X2` und
/// einen dritten Punkt ihrer Schleife (oberer bzw. unterer Ast in der Mitte eines Bereichs; jeder
/// Kegelschnitt hat in jedem Bereich genau ein Stück). Die Kurve liefert der Ebenenschnitt mit
/// der Fläche der Geradenschar `side`.
///
/// `None` (allgemeiner Weg): andere Nullstellen, Berührkreise ohne zwei Schnittpunkte, Ebene
/// nicht bestimmt, kein geschlossener Kegelschnitt, oder eine der `VERIFY_SAMPLES` Prüfstellen
/// liegt mehr als `ACCURACY_FACTOR · tol.linear` neben einer der Flächen oder am Gegenast.
fn monge_conics(
    pair: &Pair,
    roots: &Roots,
    side: &Surface,
    (center, rho): (DVec3, f64),
    tol: &Tolerance,
) -> Option<SurfaceIntersection> {
    let [(t1, Kind::Vertex), (t2, Kind::Vertex)] = roots.events[..] else {
        return None;
    };
    if !roots.touches.is_empty() {
        return None;
    }
    // Punkte u = x − c mit u·z_a = δ_a, u·z_b = δ_b, |u| = ρ.
    let (za, da) = pair.qa.contact_plane(center, rho)?;
    let (zb, db) = pair.b.contact_plane(center, rho)?;
    let cab = za.dot(zb);
    let normal = za.cross(zb);
    let n2 = normal.length_squared();
    let (ka, kb) = ((da - cab * db) / n2, (db - cab * da) / n2);
    let base = za * ka + zb * kb;
    let rest = rho * rho - base.length_squared();
    // Auch NaN (Achsen fast parallel) lehnt ab.
    if rest.is_nan() || rest <= 0.0 {
        return None;
    }
    let off = normal * (rest / n2).sqrt();
    let (x1, x2) = (center + base + off, center + base - off);
    let mid = 0.5 * (t1 + t2);
    if pair.disc(mid) <= 0.0 {
        return None;
    }
    let chord = x2 - x1;
    let mut curves = Vec::with_capacity(2);
    for upper in [true, false] {
        let third = pair.point(mid, pair.height(mid, upper, false));
        let normal = chord.cross(third - x1);
        // Drei Punkte fast auf einer Geraden: Abstand von `third` zur Sehne höchstens tol.linear.
        let (span, width) = (normal.length(), tol.linear * chord.length());
        if span.is_nan() || span <= width {
            return None;
        }
        let x = chord.normalize();
        let z = normal.normalize();
        let plane = Frame {
            origin: x1,
            x,
            y: z.cross(x),
            z,
        };
        let conic = match *side {
            Surface::Cone {
                frame,
                radius,
                slope,
            } => {
                // Der Hüllquader zählt nur bei sehr großen oder schlanken Ellipsen; er umfasst
                // die drei Punkte großzügig.
                let reach = chord.length().max((third - x1).length());
                let lo = x1.min(x2).min(third) - DVec3::splat(reach);
                let hi = x1.max(x2).max(third) + DVec3::splat(reach);
                plane_cone_conic(&plane, &frame, radius, slope, (lo, hi), tol)
            }
            _ => intersect_surfaces(&Surface::Plane { frame: plane }, side, tol),
        };
        let SurfaceIntersection::Curves(cs) = conic else {
            return None;
        };
        let [c @ (Curve::Ellipse { .. } | Curve::Circle { .. })] = &cs[..] else {
            return None;
        };
        let bad = (0..VERIFY_SAMPLES).any(|k| {
            let p = c.point(TAU * (k as f64 + 0.5) / VERIFY_SAMPLES as f64);
            let off = pair.off(p);
            off.is_nan() || off > ACCURACY_FACTOR * tol.linear || !pair.on_sheets(p, tol)
        });
        if bad {
            return None;
        }
        curves.push(c.clone());
    }
    Some(SurfaceIntersection::Curves(curves))
}

/// Minimum von `f` in `[a, b]` per Goldenem Schnitt (bis zur Maschinengenauigkeit in θ).
pub(super) fn golden_min(f: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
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
    0.5 * (a + b)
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

/// Mantellinien von A gegen die Quadrik B: `α(θ) h² + β(θ) h + γ(θ) = 0`.
struct Pair {
    a: Ruled,
    /// A als Quadrik (Abstand und Normale).
    qa: Quadric,
    b: Quadric,
}

impl Pair {
    fn new(a: Ruled, b: Quadric) -> Pair {
        Pair {
            a,
            qa: a.quadric(),
            b,
        }
    }

    /// `α(θ)`, `β(θ)` und `γ(θ)`.
    fn coeffs(&self, t: f64) -> (f64, f64, f64) {
        let (p, d) = self.a.line(t);
        self.b.line_coeffs(p, d)
    }

    fn disc(&self, t: f64) -> f64 {
        let (a, b, g) = self.coeffs(t);
        b * b - 4.0 * a * g
    }

    /// Erste und zweite Ableitung von `(α, β, γ)` nach θ.
    fn coeff_derivs(&self, t: f64) -> [(f64, f64, f64); 2] {
        self.b
            .line_coeff_derivs(self.a.line(t), self.a.line_derivs(t))
    }

    /// `D'(θ)` und `D''(θ)` (Produktregel aus α', β', γ').
    fn disc_derivs(&self, t: f64) -> (f64, f64) {
        let (a, b, g) = self.coeffs(t);
        let [(a1, b1, g1), (a2, b2, g2)] = self.coeff_derivs(t);
        (
            2.0 * b * b1 - 4.0 * (a1 * g + a * g1),
            2.0 * (b1 * b1 + b * b2) - 4.0 * (a2 * g + 2.0 * a1 * g1 + a * g2),
        )
    }

    /// Wie weit die Mantellinie bei θ an einer Berührung von B vorbeigeht: Abstand des Punktes
    /// `h = −β / 2α` zur ganzen Quadrik B (beim Kegel beide Äste). Dort treffen sich die beiden
    /// Wurzeln, wenn `D = 0`; es ist der Scheitel von `Q` auf der Mantellinie (Minimum bei
    /// `α > 0`, Maximum bei `α < 0`), und `Q(h) = −D / 4α`. Gemessen wird zu beiden Ästen,
    /// weil eine doppelte Nullstelle auch am Gegenast liegen kann; ob ein Berührpunkt zur
    /// Fläche gehört, entscheidet danach `on_sheet`.
    ///
    /// Voraussetzung `α(θ) ≠ 0` (beide Aufrufer prüfen das vorher); sonst ist das Ergebnis nicht
    /// endlich, und [`Pair::events`] lehnt das Paar ab.
    fn gap(&self, t: f64) -> f64 {
        let (a, b, _) = self.coeffs(t);
        self.b.distance_any_sheet(self.point(t, -b / (2.0 * a)))
    }

    /// Hat `α(θ)` eine Nullstelle (Betrag höchstens `tol.angular · |d|²` an einer der
    /// `ROOT_SAMPLES` Stellen oder im nachgeschärften Minimum von |α| dazwischen, oder ein
    /// Vorzeichenwechsel)? Dann wandert eine Wurzel ins Unendliche, das Paar hat einen
    /// unbeschränkten Ast. Schwelle linear in `tol.angular`: beim Kegel B wächst α linear mit dem
    /// Winkel zwischen Mantellinie und Kegelmantellinie (`dα/dφ = 2s` bei Einheitsrichtung),
    /// anders als bei zwei Zylindern (`α = sin² φ`).
    ///
    /// Das Nachschärfen findet doppelte Nullstellen ohne Vorzeichenwechsel (Richtungskegel, die
    /// sich längs einer Geraden berühren): Zwischen zwei Proben ist α dort nur quadratisch klein
    /// (etwa `(TAU / ROOT_SAMPLES)²`), also weit über der Schwelle. Bei der Kugel B ist
    /// `α = |d|² > 0` überall, es gibt nie einen unbeschränkten Ast.
    fn unbounded(&self, tol: &Tolerance) -> bool {
        let n = ROOT_SAMPLES;
        let step = TAU / n as f64;
        // |α| gegen die Schwelle, ≤ 0 heißt Nullstelle.
        let excess = |t: f64| {
            let (_, d) = self.a.line(t);
            let (a, _, _) = self.coeffs(t);
            a.abs() - tol.angular * d.length_squared()
        };
        let alphas: Vec<f64> = (0..n).map(|i| self.coeffs(i as f64 * step).0).collect();
        if alphas.iter().any(|a| !a.is_finite()) {
            return true;
        }
        if alphas.iter().any(|a| *a > 0.0) && alphas.iter().any(|a| *a <= 0.0) {
            return true;
        }
        // An den Proben mit dem schon berechneten α (nur die Richtung neu).
        if alphas.iter().enumerate().any(|(i, a)| {
            let (_, d) = self.a.line(i as f64 * step);
            a.abs() - tol.angular * d.length_squared() <= 0.0
        }) {
            return true;
        }
        // Lokale Minima von |α| (links streng, damit ein konstantes α wie bei Zylinder gegen
        // Kugel nicht jede Probe nachschärft).
        (0..n).any(|i| {
            let (p, c, x) = (
                alphas[(i + n - 1) % n].abs(),
                alphas[i].abs(),
                alphas[(i + 1) % n].abs(),
            );
            if !(c < p && c <= x) {
                return false;
            }
            let t = i as f64 * step;
            excess(golden_min(excess, t - step, t + step)) <= 0.0
        })
    }

    /// Liegt ein Punkt auf dem Ast beider Flächen, den `Surface` meint?
    fn on_sheets(&self, p: DVec3, tol: &Tolerance) -> bool {
        self.qa.on_sheet(p, tol) && self.b.on_sheet(p, tol)
    }

    /// Schleifen und Berührpunkte bis zu den Kurven (gemeinsam für alle Paare). Eine Schleife
    /// liegt ganz auf einem Ast jeder Fläche: Ein Wechsel ginge nur über eine Kegelspitze. Die
    /// Spitze von A liegt nach der Wahl der Geradenschar nicht auf B; liegt die Spitze von B auf
    /// A, ist sie eine doppelte Nullstelle (`Kind::Vertex`), und die Schleifen beginnen und enden
    /// dort. Geprüft wird darum ein Punkt je Schleife, Schleifen und Berührpunkte am Gegenast
    /// fallen weg.
    fn trace(&self, tol: &Tolerance) -> (SurfaceIntersection, usize) {
        let Some(roots) = self.events(tol) else {
            return (SurfaceIntersection::Unsupported, 0);
        };
        self.trace_roots(roots, tol)
    }

    /// Wie [`Pair::trace`] mit schon gerechneten Nullstellen ([`Pair::events`]).
    fn trace_roots(&self, mut roots: Roots, tol: &Tolerance) -> (SurfaceIntersection, usize) {
        let Some(mut loops) = self.loops(&roots) else {
            return (SurfaceIntersection::Unsupported, 0);
        };
        loops.retain(|l| self.on_sheets(self.piece_point(&l[0], 0.5), tol));
        roots.touches.retain(|&t| {
            let (a, b, _) = self.coeffs(t);
            self.on_sheets(self.point(t, -b / (2.0 * a)), tol)
        });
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
            match self.build(l, tol) {
                Some((c, n)) => {
                    most = most.max(n);
                    curves.push(Curve::nurbs(c.with_exact_quadric()));
                }
                None => return (SurfaceIntersection::Unsupported, most),
            }
        }
        (SurfaceIntersection::Curves(curves), most)
    }

    /// Höhe auf dem oberen bzw. unteren Ast; `meet` erzwingt den Treffpunkt `−β / 2α`.
    fn height(&self, t: f64, upper: bool, meet: bool) -> f64 {
        let (a, b, g) = self.coeffs(t);
        let d = (b * b - 4.0 * a * g).max(0.0);
        if meet || d == 0.0 {
            return -b / (2.0 * a);
        }
        // Stabile Form der Lösungsformel (keine Auslöschung).
        let q = -0.5 * (b + b.signum() * d.sqrt());
        let (h1, h2) = (q / a, g / q);
        if upper { h1.max(h2) } else { h1.min(h2) }
    }

    fn point(&self, t: f64, h: f64) -> DVec3 {
        let (p, d) = self.a.line(t);
        p + d * h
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
            let gap = self.gap(t);
            if !gap.is_finite() {
                // α(θ) = 0: nicht entscheidbar, Rückfall statt stillem „keine Berührung“.
                return None;
            }
            if gap.abs() <= touch {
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
    fn extremum(&self, lo: f64, hi: f64, min: bool) -> f64 {
        let f = |t: f64| {
            let d = self.disc(t);
            if min { d } else { -d }
        };
        let mut t = golden_min(f, lo, hi);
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

    /// Abstand eines Punktes zu beiden Flächen (der größere).
    fn off(&self, p: DVec3) -> f64 {
        self.qa.distance(p).abs().max(self.b.distance(p).abs())
    }

    /// Stützpunkt bei `u` mit Einheitstangente in Laufrichtung.
    fn node(&self, p: &Piece, u: f64) -> Option<Node> {
        let at = self.piece_point(p, u);
        // Laufrichtung (nur das Vorzeichen zählt).
        let ahead = self.piece_point(p, (u + DIRECTION_STEP).min(1.0))
            - self.piece_point(p, (u - DIRECTION_STEP).max(0.0));
        // Liegt der Punkt am Berührpunkt, sind die Normalen parallel: einseitige Tangente aus
        // der Darstellung des Astes, `√D ≈ √(D''/2) · |θ − θ_V|`. Mit `h = (−β ± √D) / 2α` und
        // `D = 0` ist `h' = (−β' ± √(D''/2)) / 2α − h α' / α`. Der obere Ast (größeres `h`) hat
        // das Vorzeichen `+` nur bei `α > 0`; bei einem Kegel als Quadrik B kann `α < 0` sein
        // (Fall 13: Mantellinien der Welle gegen den Kegel), dann ist es `−`.
        let w = if p.reverse { 1.0 - u } else { u };
        let vertex = (w == 0.0 && p.e0 == End::Vertex) || (w == 1.0 && p.e1 == End::Vertex);
        let dir = if vertex {
            let t = if w == 0.0 { p.t0 } else { p.t1 };
            let side = if w == 0.0 { 1.0 } else { -1.0 };
            let (_, d2) = self.disc_derivs(t);
            let (a, b, _) = self.coeffs(t);
            let sign = if p.upper { a.signum() } else { -a.signum() };
            let [(a1, b1, _), _] = self.coeff_derivs(t);
            let h = -b / (2.0 * a);
            let dh = (-b1 + sign * side * (0.5 * d2.max(0.0)).sqrt()) / (2.0 * a) - h * a1 / a;
            let (_, d) = self.a.line(t);
            let [(p1, d1), _] = self.a.line_derivs(t);
            p1 + d1 * h + d * dh
        } else {
            self.qa.normal(at).cross(self.b.normal(at))
        };
        let dir = dir.try_normalize()?;
        let tangent = if dir.dot(ahead) < 0.0 { -dir } else { dir };
        Some(Node { u, at, tangent })
    }

    /// Stützpunkte eines Stücks, adaptiv halbiert, bis jedes kubische Stück an drei inneren
    /// Stellen höchstens `limit` neben beiden Flächen liegt und um höchstens `MAX_TURN`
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

    /// Größter Abstand der Kurve zu beiden Flächen an Stellen zwischen den Stützpunkten.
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

#[cfg(test)]
mod tests;
