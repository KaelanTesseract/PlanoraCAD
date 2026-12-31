//! Numerischer Schnittrechner für Flächenpaare, von denen mindestens eine eine Freiformfläche ist
//! (Spec §6, Entscheidungen N3, N4, N7; Festlegungen in Spec §13).
//!
//! Alle Rechnungen laufen über die vorzeichenbehafteten Abstandsfunktionen `F_a`, `F_b` der beiden
//! Flächen; der Gradient ist die Einheitsnormale am Fußpunkt (für analytische und Freiformflächen
//! gleich). Ablauf:
//!
//! 1. **Prüfen:** analytische Flächen müssen gültig sein; fallen die Flächen (teilweise) zusammen?
//! 2. **Startpunkte** ([`seeds`]): Zerlegung in Bézier-Flicken, gerichtete Unterteilung mit
//!    sicherem Ausschluss; ein Kandidat wird erst angenommen, wenn die Normalen beider Seiten über
//!    ihm nicht parallel sein können (dann enthält er keine geschlossene Schleife und keine zwei
//!    Kurvenäste um eine tangentiale Stelle). Newton im Raum auf beide Flächen.
//! 3. **Verfolgen** ([`march`]) in beide Richtungen, Ende bei Rückkehr zum Anfang, am Rand der
//!    Freiformfläche (Bisektion), beim Treffen auf eine verfolgte Kurve oder an einer tangentialen
//!    Stelle (gemeldet) oder an den Grenzen. Danach die **Vollständigkeitsprüfung**
//!    (`Ssi::check_complete`): Jeder gefundene Schnittpunkt der Suche muss auf einem Zweig liegen
//!    oder als Berührung erklärt sein; sonst einmal Neustart ab dort, dann Meldung.
//! 4. **Annähern und Berührung** ([`fit`]): Annäherung je Zweig (bei Bedarf in Stücken), geprüft
//!    an allen Punkten und dazwischen gegen beide Flächen; Einordnung reiner Berührpunkte.
//!
//! Nicht lösbare Lagen ergeben [`SsiOutcome::Unsupported`] mit deutscher Meldung, nie ein stilles
//! Teilergebnis. Alle Schleifen haben harte Grenzen; zusätzlich begrenzt `MAX_PROBES` die Zahl
//! der Flächenauswertungen insgesamt.

mod edges;
mod fit;
mod march;
mod seeds;

use planora_i18n::tr;
use std::cell::Cell;
use std::collections::HashMap;

use crate::geometry::{Curve, Surface};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_math::{DVec3, Frame, Tolerance};

use march::{Branch, Poly};

/// Fehlerschranke der Annäherung einer Schnittkurve (N4/Q5) in mm.
pub const NURBS_FIT_TOL: f64 = 1e-5;
/// Größte Unterteilungstiefe der Flicken bei der Startpunktsuche (je Parameterrichtung).
pub const MAX_SUBDIVISION_DEPTH: usize = 12;
/// Höchstzahl Startpunkte je Flächenpaar.
pub const MAX_SEEDS: usize = 512;
/// Höchstzahl Schritte je Verfolgung (beide Richtungen zusammen).
pub const MAX_MARCH_STEPS: usize = 20_000;
/// Größte Kurvenlänge = Faktor · Diagonale der Hüllquader beider Flächen.
pub const MAX_CURVE_LENGTH_FACTOR: f64 = 20.0;

/// Höchstzahl Auswertungen beider Abstandsfunktionen (Punktproben) je Flächenpaar: begrenzt die
/// Rechenzeit insgesamt, auch über Wiederholungen hinweg.
const MAX_PROBES: usize = 120_000;
/// Konvergenz: `|F_a|, |F_b| ≤ CONVERGE_REL · max(Diagonale, 1 mm)`, mindestens
/// `COORD_ULPS · ε · größter Koordinatenbetrag` (Auflösung von f64 fern vom Ursprung).
const CONVERGE_REL: f64 = 1e-9;
const COORD_ULPS: f64 = 64.0;
/// Zwei Punkte (Startpunkte, Kurvenenden, Prüfung „dieselbe Kurve“) gelten als gleich, wenn sie
/// höchstens `max(tol.linear, SAME_FACTOR · Konvergenzschranke)` auseinander liegen (bei großen
/// Teilen wächst die Schranke mit der Konvergenzschranke).
const SAME_FACTOR: f64 = 100.0;
/// `|g_a × g_b|` darunter: Normalen parallel (tangentiale Berührung).
const PARALLEL_NORMALS: f64 = 1e-4;
/// Größte Schrittweite = Diagonale / `STEP_DIVISOR`.
const STEP_DIVISOR: f64 = 200.0;
/// Kleinste Schrittweite (mm), bei kleinen Teilen `H_MIN_REL · Diagonale` (mindestens das
/// Hundertfache der Koordinatenauflösung).
const H_MIN: f64 = 1e-4;
const H_MIN_REL: f64 = 1e-5;
/// Die Konvergenzschranke bleibt höchstens dieser Anteil von `NURBS_FIT_TOL` (sonst könnten bei
/// großen Teilen die verfolgten Punkte selbst die Prüfung der Annäherung nicht bestehen).
const EPS_FIT_FRACTION: f64 = 0.01;
/// Sehnenfehler der Polylinie je Schritt (mm), mindestens; mit der Größe wachsend
/// (`MARCH_SAGITTA_REL · Diagonale`). Die Kurve selbst hält `NURBS_FIT_TOL` über die geprüfte
/// Annäherung ein (die kubische Annäherung ist zwischen den Punkten weit genauer als die Sehne);
/// die Polylinie muss nur dicht genug für Verfolgung und Annäherung sein.
const MARCH_SAGITTA: f64 = 1e-3;
const MARCH_SAGITTA_REL: f64 = 1e-6;
/// Kleinster erlaubter Radius analytischer Flächen (mm).
const MIN_RADIUS: f64 = 1e-4;
/// Toleranz der Orthonormalität eines Rahmens.
const FRAME_EPS: f64 = 1e-9;
/// So nah am Rand (Anteil des Parameterbereichs) endet die Fußpunktsuche, wenn der nächste Punkt auf
/// dem Rand liegt. An Gewindeflanken gemessen: 1e-15 bis 4e-13.
const EDGE_ROUNDING: f64 = 1e-10;

fn msg_numeric() -> String {
    tr!("kernel-ssi-numeric")
}
fn msg_tangential() -> String {
    tr!("kernel-ssi-tangential")
}
fn msg_near_tangent() -> String {
    tr!("kernel-ssi-near-tangent")
}
fn msg_touch_and_cut() -> String {
    tr!("kernel-ssi-touch-and-cut")
}
fn msg_touch_crossing() -> String {
    tr!("kernel-ssi-touch-crossing")
}
fn msg_branch() -> String {
    tr!("kernel-ssi-branch")
}
fn msg_singular() -> String {
    tr!("kernel-ssi-singular")
}
fn msg_lost() -> String {
    tr!("kernel-ssi-lost")
}
fn msg_fit() -> String {
    tr!("kernel-ssi-fit")
}
fn msg_incomplete() -> String {
    tr!("kernel-ssi-incomplete")
}
fn msg_partial() -> String {
    tr!("kernel-ssi-partial")
}
fn msg_nearly_coincident() -> String {
    tr!("kernel-ssi-nearly-coincident")
}
/// Fast zusammenfallend: alle Stichproben näher als `NEAR_REL · Diagonale` an der anderen
/// Fläche (aber nicht innerhalb `tol.linear`).
const NEAR_REL: f64 = 1e-4;

fn msg_too_many_seeds() -> String {
    tr!("kernel-ssi-too-many-seeds", max = MAX_SEEDS)
}

fn msg_budget() -> String {
    tr!("kernel-ssi-budget", max = MAX_PROBES)
}

fn msg_too_many_steps() -> String {
    tr!("kernel-ssi-too-many-steps", max = MAX_MARCH_STEPS)
}

fn msg_too_long() -> String {
    tr!(
        "kernel-ssi-too-long",
        factor = MAX_CURVE_LENGTH_FACTOR.to_string()
    )
}

/// Ergebnis des numerischen Schnitts.
#[derive(Clone, Debug)]
pub enum SsiOutcome {
    /// Schnittkurven als angenäherte Freiformkurven. Geschlossene Kurven haben Anfang = Ende
    /// exakt, aber an dieser Naht nur Stetigkeit C0 (die Annäherung ist eine offene Kurve).
    /// Sehr lange Zweige können in mehrere Kurven geteilt sein, deren Enden aufeinanderfallen.
    Curves(Vec<Curve>),
    /// Kein gemeinsamer Punkt.
    None,
    /// Nur Berührung ohne Durchdringung.
    Touch,
    /// Die Flächen fallen zusammen.
    Coincident,
    /// Nicht lösbare Lage; deutsche Meldung.
    Unsupported(String),
}

/// Testhaken der Vollständigkeitsprüfung (nur für Tests): erzwingt eine Lücke in einer Kugel um
/// `center`. Startpunkte darin gelten als schon verfolgt (ein ganzer Ast kann so fehlen); mit
/// `cut` endet außerdem jede Verfolgung beim Eintritt in die Kugel wie an einem Flächenrand
/// (ein Teil eines Astes fehlt, offene Enden). Mit `on_retry` unterdrückt der Haken auch den
/// zweiten Versuch an Stellen in der Kugel.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct SsiSabotage {
    pub center: DVec3,
    pub radius: f64,
    pub cut: bool,
    pub on_retry: bool,
}

thread_local! {
    static SABOTAGE: Cell<Option<SsiSabotage>> = const { Cell::new(None) };
    /// Zahl der Schnitte, in denen die Vollständigkeitsprüfung einen zweiten Versuch auslöste.
    static RESTARTS: Cell<usize> = const { Cell::new(0) };
}

/// Setzt den Testhaken für die folgenden Schnitte in diesem Thread (`None`: aus).
#[doc(hidden)]
pub fn set_ssi_sabotage_for_tests(s: Option<SsiSabotage>) {
    SABOTAGE.with(|c| c.set(s));
}

/// Zähler der zweiten Versuche der Vollständigkeitsprüfung in diesem Thread (nur für Tests).
#[doc(hidden)]
pub fn ssi_restarts_for_tests() -> usize {
    RESTARTS.with(|c| c.get())
}

/// Schnitt zweier Flächen, von denen mindestens eine `Surface::Nurbs` ist.
pub fn intersect_nurbs(a: &Surface, b: &Surface, tol: &Tolerance) -> SsiOutcome {
    intersect_nurbs_within(a, b, tol, NURBS_FIT_TOL)
}

/// Wie [`intersect_nurbs`], mit eigener Fehlerschranke `fit_tol` der Annäherung (höchstens
/// [`NURBS_FIT_TOL`], darauf sind die übrigen Schranken abgestimmt).
pub(super) fn intersect_nurbs_within(
    a: &Surface,
    b: &Surface,
    tol: &Tolerance,
    fit_tol: f64,
) -> SsiOutcome {
    if !matches!(a, Surface::Nurbs(_)) && !matches!(b, Surface::Nurbs(_)) {
        return SsiOutcome::Unsupported(tr!("kernel-ssi-needs-freeform"));
    }
    if let Err(msg) = check_surface(a).and_then(|_| check_surface(b)) {
        return SsiOutcome::Unsupported(msg);
    }
    let mut ssi = Ssi::new(a, b, *tol);
    ssi.fit_tol = fit_tol.min(NURBS_FIT_TOL);
    ssi.run().unwrap_or_else(SsiOutcome::Unsupported)
}

/// Gültigkeit einer analytischen Fläche: endlicher, orthonormaler Rahmen, endliche Maße, Radien
/// mindestens `MIN_RADIUS` (Freiformflächen prüft ihr Konstruktor).
fn check_surface(s: &Surface) -> Result<(), String> {
    let bad = |what: &str| Err(tr!("kernel-ssi-invalid-surface", what = what));
    let frame_ok = |f: &Frame| f.is_orthonormal(FRAME_EPS);
    let radius_ok = |r: f64| r.is_finite() && r >= MIN_RADIUS;
    match s {
        Surface::Nurbs(_) => Ok(()),
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
            Err(crate::elliptic::unsupported(s))
        }
        _ if !frame_ok(s.frame()) => bad(&tr!("kernel-ssi-bad-frame")),
        Surface::Plane { .. } => Ok(()),
        Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => {
            if radius_ok(*radius) {
                Ok(())
            } else {
                bad(&tr!(
                    "kernel-ssi-bad-radius",
                    radius = planora_i18n::len_arg(*radius, radius.to_string()),
                    min = planora_i18n::len_arg(MIN_RADIUS, MIN_RADIUS.to_string()),
                    unit = planora_i18n::unit_symbol()
                ))
            }
        }
        Surface::Cone { radius, slope, .. } => {
            if radius.is_finite() && *radius >= 0.0 && slope.is_finite() {
                Ok(())
            } else {
                bad(&tr!("kernel-ssi-bad-cone"))
            }
        }
        Surface::Torus { major, minor, .. } => {
            if radius_ok(*minor) && major.is_finite() && *major > *minor {
                Ok(())
            } else {
                bad(&tr!("kernel-ssi-bad-torus"))
            }
        }
    }
}

type Uv = (f64, f64);

/// Auswertung einer Abstandsfunktion: Wert, Gradient (Einheitsnormale am Fußpunkt), Fußpunkt
/// (nur Freiformflächen) und ob der Fußpunkt auf einem offenen Rand liegt.
#[derive(Clone, Copy, Debug)]
struct Eval {
    f: f64,
    g: DVec3,
    foot: Option<Uv>,
    edge: bool,
}

/// Startwerte der Fußpunktsuche auf beiden Seiten.
#[derive(Clone, Copy, Debug, Default)]
struct Hints {
    a: Option<Uv>,
    b: Option<Uv>,
}

/// Punkt mit beiden Auswertungen.
#[derive(Clone, Copy, Debug)]
struct Probe {
    q: DVec3,
    ea: Eval,
    eb: Eval,
}

impl Probe {
    fn hints(&self) -> Hints {
        Hints {
            a: self.ea.foot,
            b: self.eb.foot,
        }
    }

    fn cross(&self) -> DVec3 {
        self.ea.g.cross(self.eb.g)
    }

    fn residual(&self) -> f64 {
        self.ea.f.abs().max(self.eb.f.abs())
    }

    fn on_edge(&self) -> bool {
        self.ea.edge || self.eb.edge
    }
}

/// Auswertung gescheitert.
enum Fail {
    /// Die Fußpunktsuche fand nichts (oder die Normale fehlt): weicher Fehlschlag.
    NoFoot,
    /// NaN oder unendlich: harter Fehler.
    Numeric,
}

/// Eine Seite des Schnitts.
struct Side<'a> {
    surf: &'a Surface,
    nurbs: Option<&'a NurbsSurfaceData>,
}

impl<'a> Side<'a> {
    fn new(surf: &'a Surface) -> Self {
        let nurbs = match surf {
            Surface::Nurbs(d) => Some(&**d),
            _ => None,
        };
        Side { surf, nurbs }
    }

    fn eval(&self, q: DVec3, hint: Option<Uv>) -> Result<Eval, Fail> {
        if !q.is_finite() {
            return Err(Fail::Numeric);
        }
        let Some(d) = self.nurbs else {
            let f = self.surf.implicit(q);
            let (u, v) = self.surf.project(q);
            let g = self.surf.normal(u, v);
            if !f.is_finite() || !g.is_finite() {
                return Err(Fail::Numeric);
            }
            return Ok(Eval {
                f,
                g,
                foot: None,
                edge: false,
            });
        };
        let (u, v, dist) = d
            .closest(q, hint)
            .or_else(|| d.closest(q, None))
            .ok_or(Fail::NoFoot)?;
        let s = d.point(u, v);
        let n = d.normal(u, v);
        if !s.is_finite() || !n.is_finite() || !dist.is_finite() {
            return Err(Fail::Numeric);
        }
        if n == DVec3::ZERO {
            return Err(Fail::NoFoot);
        }
        // Voller Abstand mit Vorzeichen: jenseits des Rands bleibt er positiv (nie falsche Null).
        let f = if (q - s).dot(n) < 0.0 { -dist } else { dist };
        Ok(Eval {
            f,
            g: n,
            foot: Some((u, v)),
            edge: on_open_edge(d, u, v),
        })
    }

    /// Liegt der Fußpunkt bis auf [`EDGE_ROUNDING`] auf dem Rand einer offenen Richtung?
    fn close_to_open_edge(&self, foot: Option<Uv>) -> bool {
        let (Some(d), Some((u, v))) = (self.nurbs, foot) else {
            return false;
        };
        let ((u0, u1), (v0, v1)) = d.surface().domain();
        let near = |x: f64, lo: f64, hi: f64| (x - lo).min(hi - x) <= EDGE_ROUNDING * (hi - lo);
        (!d.is_periodic_u() && near(u, u0, u1)) || (!d.is_periodic_v() && near(v, v0, v1))
    }

    /// Fußpunkt (Punkt auf der Fläche) einer Auswertung an `q`.
    fn foot_point(&self, q: DVec3, e: &Eval) -> DVec3 {
        match (self.nurbs, e.foot) {
            (Some(d), Some((u, v))) => d.point(u, v),
            _ => q - e.g * e.f,
        }
    }
}

/// Liegt `(u, v)` auf dem Rand einer offenen Richtung?
fn on_open_edge(d: &NurbsSurfaceData, u: f64, v: f64) -> bool {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    (!d.is_periodic_u() && (u <= u0 || u >= u1)) || (!d.is_periodic_v() && (v <= v0 || v >= v1))
}

type CellKey = (i64, i64, i64);
/// Schlüssel eines Flickens bzw. einer Randkurve: Seite, Kennzeichen und vier Parameterwerte
/// (als Bitmuster).
type PieceKey = (bool, u64, u64, u64, u64);

struct Ssi<'a> {
    a: Side<'a>,
    b: Side<'a>,
    tol: Tolerance,
    /// Fehlerschranke der Annäherung (siehe [`NURBS_FIT_TOL`]).
    fit_tol: f64,
    diag: f64,
    eps: f64,
    /// Auflösung der Koordinaten (siehe `COORD_ULPS`).
    res: f64,
    /// Gleichheit zweier Punkte (siehe `SAME_REL`).
    same: f64,
    /// Sehnenfehler je Schritt (siehe `MARCH_SAGITTA`).
    sagitta: f64,
    h_max: f64,
    /// Kleinste Schrittweite (siehe `H_MIN`).
    h_min: f64,
    polys: Vec<Poly>,
    grid: HashMap<CellKey, Vec<(usize, usize)>>,
    cell: f64,
    visits: usize,
    edge_visits: usize,
    candidates: usize,
    probes: Cell<usize>,
    /// Ergebnis von `piece_far` je Flicken (Seite, Parameterbereich).
    far_cache: std::cell::RefCell<HashMap<PieceKey, bool>>,
    /// Bézier-Flicken beider Seiten (nur bei zwei Freiformflächen, für `far_certified`).
    patches_a: Option<std::sync::Arc<Vec<planora_math::nurbs::BezierPatch>>>,
    patches_b: Option<std::sync::Arc<Vec<planora_math::nurbs::BezierPatch>>>,
    /// Schon nach Nullstellen abgesuchte Randkurven (Seite, Richtung, fester Wert, Bereich).
    done_edges: std::collections::HashSet<PieceKey>,
    /// Größte Diagonale eines Kandidaten-Flickens.
    max_patch: f64,
    /// Gezählte Startpunkte, Berührpunkte, Zweige.
    starts: Vec<DVec3>,
    touches: Vec<Probe>,
    branches: Vec<Branch>,
    /// Vollständigkeitsprüfung: jeder transversale Schnittpunkt, den die Suche fand (Randtreffer
    /// und Startpunkte), auch die übersprungenen; muss am Ende erklärt sein.
    claims: Vec<Probe>,
    /// Verfolgte Zweige, die als Berührung eingeordnet wurden (erklären Punkte darauf).
    touch_branches: Vec<Branch>,
    /// Nur im zweiten Versuch: offene Enden der bisherigen Zweige, an die eine neue Verfolgung
    /// anschließen darf (statt „trifft eine andere Schnittkurve“).
    mend_ends: Vec<DVec3>,
    /// Testhaken (siehe [`SsiSabotage`]).
    sabotage: Option<SsiSabotage>,
}

impl<'a> Ssi<'a> {
    fn new(a: &'a Surface, b: &'a Surface, tol: Tolerance) -> Self {
        let (sa, sb) = (Side::new(a), Side::new(b));
        let (lo, hi) = [sa.nurbs, sb.nurbs].iter().flatten().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), d| {
                let (l, h) = d.control_bounds();
                (lo.min(l), hi.max(h))
            },
        );
        let diag = (hi - lo).length();
        let res = COORD_ULPS * f64::EPSILON * lo.abs().max(hi.abs()).max_element();
        let h_min = (H_MIN_REL * diag).min(H_MIN).max(100.0 * res);
        let h_max = (diag / STEP_DIVISOR).max(h_min);
        // Bei großen Koordinaten begrenzt die Auflösung von f64 die erreichbare Genauigkeit.
        let eps = (CONVERGE_REL * diag.max(1.0))
            .min(EPS_FIT_FRACTION * NURBS_FIT_TOL)
            .max(res);
        Ssi {
            a: sa,
            b: sb,
            tol,
            fit_tol: NURBS_FIT_TOL,
            diag,
            eps,
            res,
            same: tol.linear.max(SAME_FACTOR * eps),
            h_min,
            sagitta: MARCH_SAGITTA.max(MARCH_SAGITTA_REL * diag),
            h_max,
            polys: Vec::new(),
            grid: HashMap::new(),
            cell: march::CELL_FACTOR * h_max,
            visits: 0,
            edge_visits: 0,
            candidates: 0,
            probes: Cell::new(0),
            far_cache: std::cell::RefCell::new(HashMap::new()),
            patches_a: None,
            patches_b: None,
            done_edges: std::collections::HashSet::new(),
            max_patch: seeds::max_patch(a, b, diag),
            starts: Vec::new(),
            touches: Vec::new(),
            branches: Vec::new(),
            claims: Vec::new(),
            touch_branches: Vec::new(),
            mend_ends: Vec::new(),
            sabotage: SABOTAGE.with(|c| c.get()),
        }
    }

    fn run(&mut self) -> Result<SsiOutcome, String> {
        let lin = self.tol.linear;
        if !self.diag.is_finite() || !self.eps.is_finite() || !(lin.is_finite() && lin > 0.0) {
            return Err(msg_numeric());
        }
        let shares: Vec<f64> = [
            self.share_on(&self.a, &self.b),
            self.share_on(&self.b, &self.a),
        ]
        .into_iter()
        .flatten()
        .collect();
        if shares.iter().all(|s| *s >= seeds::COINCIDENT_SHARE) {
            return Ok(SsiOutcome::Coincident);
        }
        if shares.iter().any(|s| *s >= seeds::PARTIAL_SHARE) {
            return Err(msg_partial());
        }
        // Fast zusammenfallend (überall dichter als `NEAR_REL · Diagonale`): Der Schnitt wäre
        // schlecht bestimmt und die Unterteilung fände kein Ende.
        let near = NEAR_REL * self.diag;
        let near_shares: Vec<f64> = [
            self.share_within(&self.a, &self.b, near),
            self.share_within(&self.b, &self.a, near),
        ]
        .into_iter()
        .flatten()
        .collect();
        if near_shares.iter().all(|s| *s >= seeds::COINCIDENT_SHARE) {
            return Err(msg_nearly_coincident());
        }
        // Startpunkte und Verfolgung verschränkt (siehe `seeds::Ssi::search`).
        self.search()?;
        let branches = march::join(std::mem::take(&mut self.branches), self.same);
        let branches = self.check_complete(branches)?;
        if !branches.is_empty() {
            if !self.touches.is_empty() {
                return Err(msg_touch_and_cut());
            }
            let mut curves = Vec::new();
            for b in &branches {
                curves.extend(self.fit_branch(b)?);
            }
            return Ok(SsiOutcome::Curves(curves));
        }
        if !self.touches.is_empty() {
            return Ok(SsiOutcome::Touch);
        }
        Ok(SsiOutcome::None)
    }

    /// Vollständigkeitsprüfung (Spec §4 (i), (ii)), unabhängig von den Entscheidungen der Suche:
    /// Jeder transversale Schnittpunkt, den die Suche fand (Randtreffer des Kantenlaufs und
    /// Startpunkte, auch übersprungene), muss auf einem der fertigen Zweige liegen (Abstand zur
    /// Kurve höchstens `same`) oder als Berührung erklärt sein. Sonst einmal ein zweiter Versuch:
    /// Verfolgung ab jedem unerklärten Punkt (Anschluss an offene Enden der bisherigen Zweige
    /// erlaubt), dann erneut verbinden und prüfen. Bleibt ein Punkt unerklärt, wäre das Ergebnis
    /// lückenhaft: `kernel-ssi-incomplete`.
    ///
    /// (iii) aus Spec §4 (Schleifen gegen Stellen mit parallelen Normalen) entfällt: Solche Stellen
    /// kennt die Suche als Grenz-Kandidaten (`ConeCheck::Limit`), entscheidet sie aber sofort
    /// (Berührung oder Meldung); ein Zweig entsteht aus ihnen nie (siehe `seeds::candidate`).
    fn check_complete(&mut self, branches: Vec<Branch>) -> Result<Vec<Branch>, String> {
        let missing = self.unexplained(&branches)?;
        if missing.is_empty() {
            return Ok(branches);
        }
        RESTARTS.with(|c| c.set(c.get() + 1));
        // Testhaken im zweiten Versuch nur, wenn verlangt
        self.sabotage = self.sabotage.filter(|s| s.on_retry);
        self.mend_ends = branches
            .iter()
            .filter(|b| !b.closed && !b.pts.is_empty())
            .flat_map(|b| [b.pts[0], b.pts[b.pts.len() - 1]])
            .collect();
        self.branches = branches;
        for s in missing {
            // schon vom Neustart an einem früheren Punkt erfasst?
            if self.sabotaged(s.q) || self.explained(&self.branches, s.q)? {
                continue;
            }
            self.trace_seed(s)?;
        }
        self.mend_ends.clear();
        let branches = march::join(std::mem::take(&mut self.branches), self.same);
        if !self.unexplained(&branches)?.is_empty() {
            return Err(msg_incomplete());
        }
        Ok(branches)
    }

    /// Die Schnittpunkte der Suche, die weder auf einem Zweig liegen noch als Berührung erklärt
    /// sind.
    fn unexplained(&self, branches: &[Branch]) -> Result<Vec<Probe>, String> {
        let mut out = Vec::new();
        for s in &self.claims {
            if !self.explained(branches, s.q)? {
                out.push(*s);
            }
        }
        Ok(out)
    }

    /// Liegt `x` auf einem der Zweige oder einem als Berührung eingeordneten Zweig, oder an einem
    /// Berührpunkt?
    fn explained(&self, branches: &[Branch], x: DVec3) -> Result<bool, String> {
        if self.touches.iter().any(|t| t.q.distance(x) <= self.same) {
            return Ok(true);
        }
        for br in branches.iter().chain(&self.touch_branches) {
            if self.on_branch(br, x)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Testhaken: liegt `x` in der Kugel des Hakens?
    fn sabotaged(&self, x: DVec3) -> bool {
        self.sabotage
            .is_some_and(|s| x.distance(s.center) <= s.radius)
    }

    /// Beide Abstandsfunktionen an `q`. `Ok(None)`: Fußpunktsuche gescheitert (weich);
    /// `Err`: Zahlenfehler oder Rechenbudget erschöpft.
    fn probe(&self, q: DVec3, h: Hints) -> Result<Option<Probe>, String> {
        self.spend()?;
        let lift = |r: Result<Eval, Fail>| match r {
            Ok(e) => Ok(Some(e)),
            Err(Fail::NoFoot) => Ok(None),
            Err(Fail::Numeric) => Err(msg_numeric()),
        };
        let Some(ea) = lift(self.a.eval(q, h.a))? else {
            return Ok(None);
        };
        let Some(eb) = lift(self.b.eval(q, h.b))? else {
            return Ok(None);
        };
        Ok(Some(Probe { q, ea, eb }))
    }

    /// Eine Seite allein an `q` (zählt wie eine Probe).
    fn eval_side(&self, side: &Side, q: DVec3, hint: Option<Uv>) -> Result<Option<Eval>, String> {
        self.spend()?;
        match side.eval(q, hint) {
            Ok(e) => Ok(Some(e)),
            Err(Fail::NoFoot) => Ok(None),
            Err(Fail::Numeric) => Err(msg_numeric()),
        }
    }

    fn spend(&self) -> Result<(), String> {
        let n = self.probes.get() + 1;
        self.probes.set(n);
        if n > MAX_PROBES {
            return Err(msg_budget());
        }
        Ok(())
    }

    fn tangent(&self, p: &Probe) -> Option<DVec3> {
        let c = p.cross();
        let l = c.length();
        (l >= PARALLEL_NORMALS && l.is_finite()).then(|| c / l)
    }
}
