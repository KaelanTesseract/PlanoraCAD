//! Randschleifen einer Fläche im Parameterraum `(u, v)` und Punkt-in-Fläche-Test.
//!
//! Konvention: Eine äußere Schleife läuft um die nach außen zeigende Normale gegen den
//! Uhrzeigersinn. Da die natürliche Normale `∂u × ∂v` ist, läuft sie bei `same_sense` auch in
//! `(u, v)` gegen den Uhrzeigersinn (sonst im Uhrzeigersinn); Löcher laufen jeweils andersherum.

use super::classify::{SAG_SAFETY, chord_sag};
use super::error::BooleanError;
use super::index::{Aabb, BoxIndex};
use super::seg::{SOUND_BOX_SLACK, Seg, curve_sample_count};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::topology::{Face, FaceTag, Loop, Solid};
use crate::validate::{NURBS_EDGE_TOL, edge_surface_tol};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, TAU, Tolerance, orient2d};
use std::cell::Cell;
use std::sync::OnceLock;

/// Näher am Pol (Parameter `v`, bei großen Werten anteilig) liegt ein Punkt auf dem Pol.
const ON_POLE: f64 = 1e-7;

/// Geometrische Beschreibung einer (ggf. beschnittenen) Fläche, unabhängig vom `Solid`.
#[derive(Clone, Debug)]
pub struct FaceGeom {
    pub surface: Surface,
    pub same_sense: bool,
    pub domain: Option<UvRect>,
    /// `loops[0]` ist die äußere Schleife, danach folgen Löcher.
    pub loops: Vec<Vec<Seg>>,
    /// Marke der Quellfläche; wandert über die Flächenstücke in die Ergebnisflächen.
    pub tag: Option<FaceTag>,
}

pub fn face_geom(solid: &Solid, id: Id<Face>) -> FaceGeom {
    let f = &solid.faces[id];
    let to_loop = |l: &Loop| -> Vec<Seg> {
        l.half_edges
            .iter()
            .map(|he| {
                let e = &solid.edges[he.edge];
                let s = Seg::new(e.curve.clone(), e.t0, e.t1);
                if he.forward { s } else { s.reversed() }
            })
            .collect()
    };
    FaceGeom {
        surface: f.surface.clone(),
        same_sense: f.same_sense,
        domain: f.patch,
        // Eckenschleifen begrenzen nichts; das Nähen setzt sie neu ein (`sew`).
        loops: std::iter::once(&f.outer)
            .chain(f.inner.iter().filter(|l| !solid.is_vertex_loop(l)))
            .map(to_loop)
            .collect(),
        tag: f.tag.clone(),
    }
}

/// Abtastdichte der Bögen in den Randpolygonen: Abschnitte je Vollkreis (alle 5°).
pub(crate) const ARC_SAMPLES_PER_TURN: usize = 72;

/// Zahl der Abtastpunkte eines Stücks: Geraden nur ihr Anfangspunkt, Bögen alle 5°,
/// Freiformkurven nach Bézier-Stücken und Knickwinkel des Kontrollpolygons (ebenfalls 5°).
pub(crate) fn samples(s: &Seg) -> usize {
    match s.curve {
        Curve::Line { .. } => 1,
        _ => curve_sample_count(&s.curve, s.t0, s.t1, ARC_SAMPLES_PER_TURN, 2),
    }
}

/// Abtastpunkte einer Schleife (jedes Stück ohne seinen Endpunkt).
pub fn loop_points(lp: &[Seg]) -> Vec<DVec3> {
    loop_points_refined(lp, 1)
}

/// Wie [`loop_points`], Kreis- und Ellipsenbögen aber `refine`-mal so fein.
pub(crate) fn loop_points_refined(lp: &[Seg], refine: usize) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for s in lp {
        let n = match s.curve {
            Curve::Circle { .. } | Curve::Ellipse { .. } => samples(s) * refine,
            _ => samples(s),
        };
        for k in 0..n {
            pts.push(s.at(k as f64 / n as f64));
        }
    }
    pts
}

/// Feinste Abtastung (Vielfaches von [`samples`]), mit der Randpolygone flacher Bögen nachgerechnet
/// werden. Der Sehnenpfeil fällt mit dem Quadrat, hier also auf rund ein Viertausendstel.
pub(crate) const MAX_ARC_REFINE: usize = 64;

/// So weit kann das Randpolygon (Abtastung [`samples`]) auf `surface` höchstens neben dem Bogen
/// `s` liegen: der Sehnenpfeil mit Sicherheitsfaktor. Er wächst mit dem Radius (R 1000: bis rund
/// 1 mm), ein Punkt zwischen Sehne und Bogen läge nach dem Polygon auf der falschen Seite.
///
/// 0, wo das Polygon genau ist (Geraden; Kreise auf Zylinder und Kegel sind Linien `v = const`),
/// und bei Freiformkurven und -flächen, für die eigene Schranken gelten.
pub(super) fn arc_band(surface: &Surface, s: &Seg) -> f64 {
    let exact = match (&s.curve, surface) {
        (Curve::Line { .. } | Curve::Nurbs(_), _) | (_, Surface::Nurbs(_)) => true,
        (Curve::Circle { .. }, Surface::Cylinder { .. } | Surface::Cone { .. }) => true,
        (Curve::Circle { .. } | Curve::Ellipse { .. }, _) => false,
    };
    if exact {
        0.0
    } else {
        SAG_SAFETY * chord_sag(s)
    }
}

/// Randpolygon der Schleife `lp` für einen Punkt `p` der Fläche, der so nah an einem Bogen liegt,
/// dass das gewöhnliche Polygon ihn falsch einordnen kann ([`arc_band`]); sonst `None`.
///
/// Das Polygon enthält zusätzlich den `p` nächsten Punkt jedes solchen Bogens. Damit ist die Seite
/// richtig: `p` liegt auf der Normalen des Bogens in diesem Punkt, und die beiden Sehnen, die dort
/// zusammenstoßen, treffen die Normale nur dort.
pub(super) fn poly_near_arc(
    surface: &Surface,
    same_sense: bool,
    lp: &[Seg],
    p: DVec3,
) -> Option<Vec<DVec2>> {
    let mut refined = false;
    let mut pts = Vec::new();
    for s in lp {
        let n = samples(s);
        let band = arc_band(surface, s);
        let foot = (band > 0.0)
            .then(|| s.closest(p))
            .filter(|(_, d)| *d <= band)
            .map(|(f, _)| f);
        refined |= foot.is_some();
        for k in 0..n {
            let (f0, f1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            pts.push(s.at(f0));
            pts.extend(foot.filter(|f| *f > f0 && *f < f1).map(|f| s.at(f)));
        }
    }
    refined.then(|| points_to_uv(surface, same_sense, &pts))
}

/// Wert `x + k·period`, der `reference` am nächsten liegt.
fn unwrap_near(x: f64, reference: f64, period: f64) -> f64 {
    x + period * ((reference - x) / period).round()
}

/// Kleinster Sprung über einen Pol, bezogen auf die Periode (bei `TAU` genau 1e-9): darunter
/// gilt der Zielwert als schon erreicht, und es folgt ein voller Umlauf.
const POLE_JUMP_MIN_RATIO: f64 = 1e-9 / TAU;

/// Abstand im Raum, bis zu dem der Rest eines Sprungs über einen Pol als schon erreicht gilt
/// (C15): Freiformkanten (Schnittkurven in allgemeiner Lage) treffen die Naht nur auf
/// `NURBS_EDGE_TOL` genau; nahe einer Kegelspitze ist das ein Winkel von einigen 1e-6 der Periode.
/// Als kleiner Sprung schlösse die Schleife schräg durch die Fläche (Taschenkegel mit Spitze im
/// Körper, Zeichnungsreihe Startwert 160). Ein genauer schmaler Sektor ist breiter und behält
/// seinen kleinen Sprung.
const POLE_REACHED_DIST: f64 = 2.0 * NURBS_EDGE_TOL;

/// Sprung über einen Pol: von `u_at` in Richtung `dir` (±1) bis zum nächsten Wert, der
/// `u_target` modulo der Periode entspricht (mindestens ein Stück, höchstens ein voller Umlauf).
/// Ohne Periode in `u` (offene Freiformfläche mit Pol) direkt zum Zielwert. `reached`: Der Rest
/// liegt im Raum innerhalb [`POLE_REACHED_DIST`] (voller Umlauf).
fn pole_jump(u_at: f64, u_target: f64, dir: f64, period: Option<f64>, reached: bool) -> f64 {
    let Some(period) = period else {
        return u_target;
    };
    let mut delta = ((u_target - u_at) * dir).rem_euclid(period);
    if reached || delta < POLE_JUMP_MIN_RATIO * period {
        delta = period;
    }
    u_at + dir * delta
}

/// Parameter aller Punkte. Analytische Flächen: `project`. Freiformflächen: `project_near` mit
/// dem vorigen Ergebnis als Startwert (fortlaufende Punkte einer Schleife); liegt der so
/// gefundene Flächenpunkt weiter als [`NURBS_EDGE_TOL`] vom Eingabepunkt, entscheidet die
/// globale Suche (`project`). Ergebnisse im Parameterbereich (gefaltet).
fn project_all(surface: &Surface, pts: &[DVec3]) -> Vec<(f64, f64)> {
    if !matches!(surface, Surface::Nurbs(_)) {
        return pts.iter().map(|p| surface.project(*p)).collect();
    }
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for p in pts {
        let uv = match out.last() {
            Some(&hint) => {
                let (u, v) = surface.project_near(*p, hint);
                if surface.point(u, v).distance(*p) <= NURBS_EDGE_TOL {
                    (u, v)
                } else {
                    surface.project(*p)
                }
            }
            None => surface.project(*p),
        };
        out.push(uv);
    }
    out
}

/// Meldung, wenn eine Randkante einer Freiformfläche nicht auf ihr liegt.
pub(crate) fn edge_off_freeform() -> String {
    tr!("kernel-edge-off-freeform")
}

/// Liegen alle Randkanten (an ihren Abtastpunkten und Enden) auf der Freiformfläche, höchstens
/// [`edge_surface_tol`] entfernt? Sonst ließen sich ihre Parameter nicht sinnvoll zurückrechnen:
/// [`BooleanError::FreeformLimit`] mit [`edge_off_freeform`]. Analytische Flächen: immer `Ok`
/// (wie bisher keine geometrische Prüfung).
pub(crate) fn check_loops_on_surface(face: &FaceGeom, tol: &Tolerance) -> Result<(), BooleanError> {
    check_segs_on_surface(&face.surface, face.loops.iter().flatten(), tol)
}

/// Wie [`check_loops_on_surface`] für beliebige Stücke auf der Fläche `surface`.
pub(crate) fn check_segs_on_surface<'a>(
    surface: &Surface,
    segs: impl IntoIterator<Item = &'a Seg>,
    tol: &Tolerance,
) -> Result<(), BooleanError> {
    if !matches!(surface, Surface::Nurbs(_)) {
        return Ok(());
    }
    let hint = Cell::new(None);
    for s in segs {
        let limit = edge_surface_tol(&s.curve, surface, tol);
        let n = samples(s);
        let off = (0..=n).any(|k| {
            let d = surface.implicit_hinted(s.at(k as f64 / n as f64), &hint);
            // `implicit` ist nie NaN; nicht endliche Punkte ergeben einen riesigen Wert.
            d.abs() > limit
        });
        if off {
            return Err(BooleanError::FreeformLimit(edge_off_freeform()));
        }
    }
    Ok(())
}

/// Polygon im Parameterraum. Bei periodischen Flächen wird `u` (beim Torus und bei in `v`
/// geschlossenen Freiformflächen auch `v`) entlang der Schleife stetig aufgerollt, mit der
/// Periode der Fläche (`u_period`/`v_period`); Pole (Kugelpole, Kegelspitze, zusammengefallene
/// Kontrollpunktreihen) werden als Strecke entlang `v = const` eingefügt.
///
/// Richtung der Polstrecke: Die Fläche liegt links der Laufrichtung, wenn die Schleife in `(u, v)`
/// gegen den Uhrzeigersinn läuft (`same_sense`). Wer von unten (kleineres `v`) auf einen Pol zuläuft,
/// hat die Fläche also bei kleinerem `u` und läuft am Pol in Richtung abnehmender `u` weiter; von
/// oben kommend in Richtung zunehmender `u`. Bei `!same_sense` ist es jeweils umgekehrt.
///
/// `points_to_uv_indexed` liefert zu jedem Polygonpunkt den Index des zugehörigen Eingabepunkts
/// (`None` für die eingefügten Polpunkte); `points_to_uv` gibt nur die Polygonpunkte zurück.
pub fn points_to_uv_indexed(
    surface: &Surface,
    same_sense: bool,
    pts: &[DVec3],
) -> Vec<(DVec2, Option<usize>)> {
    let poles = surface.pole_vs();
    if !surface.is_periodic() && poles.is_empty() {
        return project_all(surface, pts)
            .into_iter()
            .enumerate()
            .map(|(i, (u, v))| (DVec2::new(u, v), Some(i)))
            .collect();
    }
    if pts.is_empty() {
        return Vec::new();
    }
    let s = if same_sense { 1.0 } else { -1.0 };
    let u_period = surface.u_period();
    let v_period = surface.v_period();
    // Pol zum Parameter `v`. Bei periodischem `v` (Horntorus: Pol bei π, auch als −π
    // projiziert) zählt der Abstand modulo der Periode.
    let pole_of = |v: f64| {
        poles.iter().copied().find(|pv| {
            let d = match v_period {
                Some(t) => {
                    let d = (v - pv).rem_euclid(t);
                    d.min(t - d)
                }
                None => (v - pv).abs(),
            };
            d < ON_POLE * (1.0 + pv.abs())
        })
    };
    // Liegt der Punkt (u, v), auf `u_at` gedreht, im Raum noch bei sich selbst?
    let reached = |u_at: f64, u: f64, v: f64| {
        surface.point(u_at, v).distance(surface.point(u, v)) <= POLE_REACHED_DIST
    };
    // Laufrichtung in `u` am Pol: von unten kommend −s, von oben kommend +s.
    let pole_dir = |v_before: f64, v_pole: f64| if v_before < v_pole { -s } else { s };

    // Schleife so drehen, dass sie nicht an einem Pol beginnt.
    let proj = project_all(surface, pts);
    let start = proj
        .iter()
        .position(|(_, v)| pole_of(*v).is_none())
        .unwrap_or(0);

    let mut out: Vec<(DVec2, Option<usize>)> = Vec::with_capacity(pts.len() + 4);
    let mut prev: Option<DVec2> = None;
    // Offener Polbesuch: (v des Pols, v vor dem Pol, u vor dem Pol)
    let mut pole: Option<(f64, f64, f64)> = None;
    for i in (0..pts.len()).map(|k| (start + k) % pts.len()) {
        let (u0, v0) = proj[i];
        if let Some(pv) = pole_of(v0) {
            if pole.is_none() {
                let before = prev.unwrap_or(DVec2::new(0.0, 0.0));
                // Bei periodischem `v` liegt der Pol auf der Seite, von der die Schleife kommt
                // (Horntorus: v = −π statt π); sonst stimmten Polstrecke und `pole_dir` nicht.
                let pv = match (v_period, prev) {
                    (Some(t), Some(p)) => unwrap_near(pv, p.y, t),
                    _ => pv,
                };
                pole = Some((pv, before.y, before.x));
            }
            continue;
        }
        let (mut u, v) = match prev {
            Some(p) => (
                u_period.map_or(u0, |t| unwrap_near(u0, p.x, t)),
                v_period.map_or(v0, |t| unwrap_near(v0, p.y, t)),
            ),
            None => (u0, v0),
        };
        if let Some((vp, v_before, u_at)) = pole.take() {
            let u_new = pole_jump(
                u_at,
                u0,
                pole_dir(v_before, vp),
                u_period,
                reached(u_at, u0, v0),
            );
            out.push((DVec2::new(u_at, vp), None));
            out.push((DVec2::new(u_new, vp), None));
            u = u_new;
        }
        out.push((DVec2::new(u, v), Some(i)));
        prev = Some(DVec2::new(u, v));
    }
    if let Some((vp, v_before, u_at)) = pole {
        // Schleife endet am Pol: über den Pol zum Anfangspunkt zurück.
        let first = out.first().map(|p| p.0).unwrap_or(DVec2::ZERO);
        out.push((DVec2::new(u_at, vp), None));
        out.push((
            DVec2::new(
                pole_jump(
                    u_at,
                    first.x,
                    pole_dir(v_before, vp),
                    u_period,
                    reached(u_at, first.x, first.y),
                ),
                vp,
            ),
            None,
        ));
    }
    out
}

pub fn points_to_uv(surface: &Surface, same_sense: bool, pts: &[DVec3]) -> Vec<DVec2> {
    points_to_uv_indexed(surface, same_sense, pts)
        .into_iter()
        .map(|(p, _)| p)
        .collect()
}

/// Vorzeichenbehaftete Fläche des Polygons, positiv für Außenkonturen
/// (gegen den Uhrzeigersinn bei `same_sense`, sonst im Uhrzeigersinn).
pub fn oriented_area(poly: &[DVec2], same_sense: bool) -> f64 {
    let n = poly.len();
    let a: f64 = (0..n)
        .map(|i| poly[i].perp_dot(poly[(i + 1) % n]))
        .sum::<f64>()
        / 2.0;
    if same_sense { a } else { -a }
}

/// Windungszahl des Polygons um `q` (exakte Orientierungstests).
pub fn winding(poly: &[DVec2], q: DVec2) -> i32 {
    let n = poly.len();
    let mut w = 0;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if a.y <= q.y {
            if b.y > q.y && orient2d(a, b, q) > 0.0 {
                w += 1;
            }
        } else if b.y <= q.y && orient2d(a, b, q) < 0.0 {
            w -= 1;
        }
    }
    w
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Containment {
    Inside,
    Boundary,
    Outside,
}

/// Liegt `p` (auf der Fläche) innerhalb der beschnittenen Fläche, auf ihrem Rand oder außerhalb?
pub fn point_in_face(f: &FaceGeom, p: DVec3, tol: &Tolerance) -> Containment {
    if on_face_boundary(f, p, tol) {
        return Containment::Boundary;
    }
    let uv = f.surface.project(p);
    winding_at(f, &face_polys(f), p, uv)
}

/// Liegt `p` höchstens `tol.linear` von einer Randkante der Fläche entfernt?
pub(crate) fn on_face_boundary(f: &FaceGeom, p: DVec3, tol: &Tolerance) -> bool {
    f.loops
        .iter()
        .flatten()
        .any(|s| s.closest(p).1 <= tol.linear)
}

/// Randschleifen der Fläche als Polygone im Parameterraum (wie in [`point_in_face`]).
pub fn face_polys(f: &FaceGeom) -> Vec<Vec<DVec2>> {
    f.loops
        .iter()
        .map(|lp| points_to_uv(&f.surface, f.same_sense, &loop_points(lp)))
        .collect()
}

/// Wie [`point_in_face`] für einen Punkt `p` mit bekannten Parametern `uv` (etwa einem
/// Strahltreffer) und vorab berechneten Polygonen [`face_polys`].
pub fn point_in_face_at(
    f: &FaceGeom,
    polys: &[Vec<DVec2>],
    p: DVec3,
    uv: (f64, f64),
    tol: &Tolerance,
) -> Containment {
    if on_face_boundary(f, p, tol) {
        return Containment::Boundary;
    }
    winding_at(f, polys, p, uv)
}

/// Wie [`winding_containment`] für den Flächenpunkt `p` mit den Parametern `uv`; Schleifen, denen
/// `p` an einem Bogen zu nahe liegt, mit dem genaueren Polygon aus [`poly_near_arc`].
fn winding_at(f: &FaceGeom, polys: &[Vec<DVec2>], p: DVec3, uv: (f64, f64)) -> Containment {
    let near: Vec<Option<Vec<DVec2>>> = f
        .loops
        .iter()
        .map(|lp| poly_near_arc(&f.surface, f.same_sense, lp, p))
        .collect();
    if near.iter().all(Option::is_none) {
        return winding_containment(f, polys, uv);
    }
    let polys: Vec<Vec<DVec2>> = near
        .into_iter()
        .zip(polys)
        .map(|(n, poly)| n.unwrap_or_else(|| poly.clone()))
        .collect();
    winding_containment(f, &polys, uv)
}

/// Windungszahl um `(u, v)` über alle Polygone (mit Periodenverschiebungen).
pub(crate) fn winding_containment(
    f: &FaceGeom,
    polys: &[Vec<DVec2>],
    (u, v): (f64, f64),
) -> Containment {
    let shifts = |period: Option<f64>| match period {
        Some(t) => vec![-t, 0.0, t],
        None => vec![0.0],
    };
    let u_shifts = shifts(f.surface.u_period());
    let v_shifts = shifts(f.surface.v_period());
    let mut total = 0;
    for poly in polys {
        for du in &u_shifts {
            for dv in &v_shifts {
                total += winding(poly, DVec2::new(u + du, v + dv));
            }
        }
    }
    let s = if f.same_sense { 1 } else { -1 };
    if total * s >= 1 {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

/// Einmal je Fläche und Operation berechnete Hilfen für wiederholte Punkt-in-Fläche-Tests: die
/// Polygone im Parameterraum ([`face_polys`]) samt ihren Parameterquadern und ein Index über die
/// sicheren Hüllquader ([`Seg::sound_box`]) der Randstücke. Die Varianten `…_with` liefern genau
/// dasselbe wie die freien Funktionen.
///
/// Beide Teile entstehen erst beim ersten Gebrauch (Gesamtreview I1): Der alte Weg
/// (`legacy_paths_for_tests`) baut sie nie, und die Polygone (bei Freiformkanten oder -flächen
/// gezählte NURBS-Auswertungen) nur, wo der alte Weg [`face_polys`] ebenfalls rechnen würde, also
/// hinter der Randprüfung – höchstens einmal statt bei jedem Aufruf. `OnceLock`, damit die
/// parallele Lagebestimmung dieselben Hilfen teilen kann. Die Hilfen gehören zu genau einer
/// Fläche: Jeder Aufruf muss dieselbe [`FaceGeom`] übergeben.
#[derive(Default)]
pub struct FaceAccel {
    polys: OnceLock<AccelPolys>,
    edges: OnceLock<AccelEdges>,
    rim_size: OnceLock<f64>,
}

/// Diagonale des Hüllquaders der abgetasteten Randpunkte (0 ohne Rand).
pub(crate) fn rim_size(f: &FaceGeom) -> f64 {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for q in f.loops.iter().flat_map(|l| loop_points(l)) {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    if lo.x <= hi.x {
        (hi - lo).length()
    } else {
        0.0
    }
}

/// Polygone im Parameterraum samt Quadern (siehe [`FaceAccel`]).
struct AccelPolys {
    polys: Vec<Vec<DVec2>>,
    /// Parameterquader je Polygon; nicht endlich, wenn das Polygon nicht endliche Punkte hat.
    boxes: Vec<(DVec2, DVec2)>,
}

/// Index über die Randstücke (siehe [`FaceAccel`]).
struct AccelEdges {
    /// Index über die Randstücke (alle Schleifen flach hintereinander, in ihrer Reihenfolge).
    index: BoxIndex,
    /// Erste flache Nummer je Schleife (zum Zurückfinden des Randstücks).
    loop_starts: Vec<usize>,
    /// Größtes [`arc_band`] der Randstücke.
    band: f64,
}

impl FaceAccel {
    /// Leere Hilfen; die Teile entstehen beim ersten Gebrauch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Polygone und Parameterquader der Fläche `f` (beim ersten Aufruf berechnet; die Auswertungen
    /// zählen nicht, sonst hinge der Aufwand einer Aufgabe davon ab, welche zuerst fragt).
    fn polys(&self, f: &FaceGeom) -> &AccelPolys {
        self.polys.get_or_init(|| {
            let polys = planora_math::nurbs::uncounted(|| face_polys(f));
            let boxes = polys.iter().map(|poly| poly_box(poly)).collect();
            AccelPolys { polys, boxes }
        })
    }

    /// [`rim_size`] der Fläche `f` (beim ersten Aufruf berechnet, die Auswertungen zählen nicht).
    pub(crate) fn rim_size(&self, f: &FaceGeom) -> f64 {
        *self
            .rim_size
            .get_or_init(|| planora_math::nurbs::uncounted(|| rim_size(f)))
    }

    /// Index über die Randstücke der Fläche `f` (beim ersten Aufruf berechnet; ohne
    /// Auswertungen, die Quader kommen aus Kontrollpunkten bzw. Mittelpunkt und Radius).
    fn edge_index(&self, f: &FaceGeom) -> &AccelEdges {
        self.edges.get_or_init(|| {
            let boxes: Vec<Aabb> = f.loops.iter().flatten().map(Seg::sound_box).collect();
            let mut loop_starts = Vec::with_capacity(f.loops.len());
            let mut n = 0;
            for lp in &f.loops {
                loop_starts.push(n);
                n += lp.len();
            }
            AccelEdges {
                index: BoxIndex::new(&boxes),
                loop_starts,
                band: f
                    .loops
                    .iter()
                    .flatten()
                    .map(|s| arc_band(&f.surface, s))
                    .fold(0.0, f64::max),
            }
        })
    }

    /// Index über die Randstücke von `f` (flache Nummern, siehe [`Self::seg`]).
    pub(crate) fn edges(&self, f: &FaceGeom) -> &BoxIndex {
        &self.edge_index(f).index
    }

    /// Randstück mit der flachen Nummer `k` (wie im Index).
    pub(crate) fn seg<'a>(&self, f: &'a FaceGeom, k: usize) -> &'a Seg {
        let starts = &self.edge_index(f).loop_starts;
        let l = starts.partition_point(|&s| s <= k) - 1;
        &f.loops[l][k - starts[l]]
    }
}

/// Wie [`on_face_boundary`], aber nur über die Randstücke, deren sicherer Hüllquader (um
/// `tol.linear` plus [`SOUND_BOX_SLACK`] je Achse vergrößert) `p` enthält. Ein Stück mit
/// `closest(p).1 <= tol.linear` hat höchstens diesen euklidischen Quaderabstand (siehe
/// [`Seg::surely_beyond`]), also je Achse höchstens so viel: es ist immer dabei.
pub(crate) fn on_face_boundary_with(
    f: &FaceGeom,
    a: &FaceAccel,
    p: DVec3,
    tol: &Tolerance,
) -> bool {
    let mut near = Vec::new();
    a.edges(f)
        .near_point(p, tol.linear + SOUND_BOX_SLACK, &mut near);
    near.iter().any(|&k| a.seg(f, k).closest(p).1 <= tol.linear)
}

/// Wie [`point_in_face`], mit den vorab berechneten Hilfen `a`.
pub(crate) fn point_in_face_with(
    f: &FaceGeom,
    a: &FaceAccel,
    p: DVec3,
    tol: &Tolerance,
) -> Containment {
    if on_face_boundary_with(f, a, p, tol) {
        return Containment::Boundary;
    }
    let uv = f.surface.project(p);
    winding_at_with(f, a, p, uv)
}

/// Wie [`point_in_face_at`], mit den vorab berechneten Hilfen `a`.
pub(crate) fn point_in_face_at_with(
    f: &FaceGeom,
    a: &FaceAccel,
    p: DVec3,
    uv: (f64, f64),
    tol: &Tolerance,
) -> Containment {
    if on_face_boundary_with(f, a, p, tol) {
        return Containment::Boundary;
    }
    winding_at_with(f, a, p, uv)
}

/// Lage von `p` (Parameter `uv`) zur Fläche `f` ohne Rand, wie `winding_at`, mit den Hilfen `a`
/// dieser Fläche: Der genaue Weg nur, wenn `p` im `arc_band` eines Bogens liegt.
pub fn winding_at_with(f: &FaceGeom, a: &FaceAccel, p: DVec3, uv: (f64, f64)) -> Containment {
    let edges = a.edge_index(f);
    if edges.band > 0.0 {
        let mut near = Vec::new();
        edges
            .index
            .near_point(p, edges.band + SOUND_BOX_SLACK, &mut near);
        let in_band = near.iter().any(|&k| {
            let s = a.seg(f, k);
            let band = arc_band(&f.surface, s);
            band > 0.0 && s.closest(p).1 <= band
        });
        if in_band {
            return winding_at(f, &a.polys(f).polys, p, uv);
        }
    }
    winding_containment_with(f, a, uv)
}

/// Parameterquader des Polygons; nicht endlich (und damit nie ausschließend, siehe
/// [`outside_poly_box`]), wenn das Polygon nicht endliche Punkte hat.
pub(crate) fn poly_box(poly: &[DVec2]) -> (DVec2, DVec2) {
    let (lo, hi) = poly.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), q| (lo.min(*q), hi.max(*q)),
    );
    let finite = lo.is_finite() && hi.is_finite() && poly.iter().all(|q| q.is_finite());
    if finite {
        (lo, hi)
    } else {
        // nie überspringen
        (DVec2::splat(f64::NEG_INFINITY), DVec2::splat(f64::INFINITY))
    }
}

/// Ist die Windungszahl des Polygons mit Parameterquader `b` ([`poly_box`]) um `q` sicher 0?
/// [`winding`] zählt nur Kanten mit `a.y <= q.y < b.y` (oder umgekehrt) und davon nur solche, an
/// denen `q` links (aufwärts) bzw. rechts (abwärts) liegt: Bei `q.y` unterhalb des Quaders, ab
/// seiner Oberkante oder `q.x` rechts davon gibt es keine solche Kante (exakter
/// Orientierungstest), die Windungszahl ist 0. Liegt `q.x` echt links vom Quader, liegt `q` echt
/// westlich jeder Kante, die die Höhe `q.y` kreuzt (ihr Kreuzungspunkt hat `x >= lo.x > q.x`):
/// Der exakte Test zählt dann jede aufwärts kreuzende Kante mit +1 und jede abwärts kreuzende
/// mit −1. Ein geschlossenes Polygon kreuzt die Linie `y = q.y` nach der halboffenen Regel gleich
/// oft auf- wie abwärts, die Windungszahl ist also ebenfalls 0. Nur echt links: Bei
/// `q.x == lo.x` kann `q` auf einer Kante liegen (Test 0, nicht gezählt), dann gilt der Ausgleich
/// nicht. Ein nicht endliches `q` schließt nie aus.
pub(crate) fn outside_poly_box(b: &(DVec2, DVec2), q: DVec2) -> bool {
    let (lo, hi) = b;
    q.is_finite() && (q.y < lo.y || q.y >= hi.y || q.x > hi.x || q.x < lo.x)
}

/// Wie [`winding`], aber 0 ohne Rechnung, wenn der Parameterquader `b` des Polygons das sicher
/// ergibt ([`outside_poly_box`]).
pub(crate) fn winding_in_box(poly: &[DVec2], b: &(DVec2, DVec2), q: DVec2) -> i32 {
    if outside_poly_box(b, q) {
        0
    } else {
        winding(poly, q)
    }
}

/// Wie [`winding_containment`] über die Polygone von `a`; Polygone, deren Parameterquader den Punkt sicher
/// nicht umschließt, tragen nichts bei und werden übersprungen ([`winding_in_box`]).
fn winding_containment_with(f: &FaceGeom, a: &FaceAccel, (u, v): (f64, f64)) -> Containment {
    let shifts = |period: Option<f64>| match period {
        Some(t) => vec![-t, 0.0, t],
        None => vec![0.0],
    };
    let u_shifts = shifts(f.surface.u_period());
    let v_shifts = shifts(f.surface.v_period());
    let mut total = 0;
    let ap = a.polys(f);
    for (poly, b) in ap.polys.iter().zip(&ap.boxes) {
        for du in &u_shifts {
            for dv in &v_shifts {
                total += winding_in_box(poly, b, DVec2::new(u + du, v + dv));
            }
        }
    }
    let s = if f.same_sense { 1 } else { -1 };
    if total * s >= 1 {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

#[cfg(test)]
pub(crate) mod begleiter_tests {
    use super::*;
    use crate::extrude::extrude;
    use crate::primitives::make_cylinder;
    use crate::profile::{Profile, ProfileLoop, Segment};
    use planora_math::Frame;
    use planora_math::nurbs::NurbsCurve;
    use std::sync::Arc;

    /// Kleiner fester Zufallsgenerator (wiederholbar).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Gerundetes Rechteck gegen den Uhrzeigersinn.
    fn rundrechteck(min: DVec2, max: DVec2, r: f64) -> ProfileLoop {
        let h = std::f64::consts::FRAC_PI_2;
        ProfileLoop {
            start: DVec2::new(min.x + r, min.y),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(max.x - r, min.y),
                },
                Segment::Arc {
                    center: DVec2::new(max.x - r, min.y + r),
                    sweep: h,
                },
                Segment::Line {
                    to: DVec2::new(max.x, max.y - r),
                },
                Segment::Arc {
                    center: DVec2::new(max.x - r, max.y - r),
                    sweep: h,
                },
                Segment::Line {
                    to: DVec2::new(min.x + r, max.y),
                },
                Segment::Arc {
                    center: DVec2::new(min.x + r, max.y - r),
                    sweep: h,
                },
                Segment::Line {
                    to: DVec2::new(min.x, min.y + r),
                },
                Segment::Arc {
                    center: DVec2::new(min.x + r, min.y + r),
                    sweep: h,
                },
            ],
        }
    }

    /// Deckfläche einer Platte mit 6 × 6 Taschen (gerundete Rechtecke als Löcher).
    pub(crate) fn deckflaeche() -> FaceGeom {
        let tol = Tolerance::default();
        let holes = (0..36)
            .map(|k| {
                let (i, j) = ((k % 6) as f64, (k / 6) as f64);
                let min = DVec2::new(5.0 + 21.0 * i, 5.0 + 21.0 * j);
                rundrechteck(min, min + DVec2::splat(16.0), 2.0)
            })
            .collect();
        let profile = Profile {
            outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::splat(131.0)),
            holes,
        };
        let solid = extrude(&profile, &Frame::WORLD, 5.0, &tol).unwrap();
        let g = solid
            .faces
            .iter()
            .map(|(id, _)| face_geom(&solid, id))
            .max_by_key(|g| g.loops.len())
            .unwrap();
        assert_eq!(g.loops.len(), 37);
        g
    }

    pub(crate) fn zylindermantel() -> FaceGeom {
        let solid = make_cylinder(10.0, 20.0, &Tolerance::default()).unwrap();
        solid
            .faces
            .iter()
            .map(|(id, _)| face_geom(&solid, id))
            .find(|g| matches!(g.surface, Surface::Cylinder { .. }))
            .unwrap()
    }

    fn freiformflaeche() -> FaceGeom {
        let kurve = NurbsCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                DVec3::new(20.0, 0.0, 0.0),
                DVec3::new(30.0, 5.0, 0.0),
                DVec3::new(15.0, 15.0, 0.0),
                DVec3::new(20.0, 20.0, 0.0),
            ],
            vec![1.0; 4],
        )
        .unwrap();
        let profile = Profile {
            outer: ProfileLoop {
                start: DVec2::ZERO,
                segments: vec![
                    Segment::Line {
                        to: DVec2::new(20.0, 0.0),
                    },
                    Segment::Nurbs {
                        curve: Arc::new(kurve),
                    },
                    Segment::Line {
                        to: DVec2::new(0.0, 20.0),
                    },
                    Segment::Line { to: DVec2::ZERO },
                ],
            },
            holes: vec![],
        };
        let solid = extrude(&profile, &Frame::WORLD, 10.0, &Tolerance::default()).unwrap();
        solid
            .faces
            .iter()
            .map(|(id, _)| face_geom(&solid, id))
            .find(|g| matches!(g.surface, Surface::Nurbs(_)))
            .unwrap()
    }

    /// Je 1000 Punkte auf dem Rand, nahe am Rand (um `tol.linear` herum), innen und außen:
    /// Der Begleiter liefert genau dasselbe wie der direkte Weg.
    #[test]
    fn begleiter_gleich_wie_direkt() {
        let tol = Tolerance::default();
        for (name, f) in [
            ("Deckfläche", deckflaeche()),
            ("Zylindermantel", zylindermantel()),
            ("Freiformfläche", freiformflaeche()),
        ] {
            let a = FaceAccel::new();
            let segs: Vec<&Seg> = f.loops.iter().flatten().collect();
            let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            for q in f.loops.iter().flat_map(|l| loop_points(l)) {
                lo = lo.min(q);
                hi = hi.max(q);
            }
            let (lo, hi) = (lo - DVec3::splat(2.0), hi + DVec3::splat(2.0));
            let mut rng = Lcg(0x5eed);
            let (mut rand_count, mut innen_count) = (0, 0);
            for k in 0..1000 {
                let p = match k % 4 {
                    // auf dem Rand
                    0 => {
                        let s = segs[(rng.next() * segs.len() as f64) as usize];
                        s.at(rng.next())
                    }
                    // nahe am Rand, Abstand um `tol.linear` herum
                    1 => {
                        let s = segs[(rng.next() * segs.len() as f64) as usize];
                        let dir = DVec3::new(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5)
                            .normalize_or(DVec3::X);
                        let d = tol.linear * [0.5, 0.999, 1.0, 1.001, 2.0][k / 4 % 5];
                        s.at(rng.next()) + dir * d
                    }
                    // innen oder außen: zufällig im erweiterten Quader, auf die Fläche gelegt
                    _ => {
                        let q = lo + (hi - lo) * DVec3::new(rng.next(), rng.next(), rng.next());
                        let (u, v) = f.surface.project(q);
                        f.surface.point(u, v)
                    }
                };
                let direkt = point_in_face(&f, p, &tol);
                assert_eq!(point_in_face_with(&f, &a, p, &tol), direkt, "{name}: {p:?}");
                let rand = on_face_boundary(&f, p, &tol);
                assert_eq!(
                    on_face_boundary_with(&f, &a, p, &tol),
                    rand,
                    "{name}: {p:?}"
                );
                rand_count += rand as usize;
                innen_count += (direkt == Containment::Inside) as usize;
            }
            assert!(
                rand_count > 250,
                "{name}: zu wenige Randpunkte ({rand_count})"
            );
            assert!(
                innen_count > 50,
                "{name}: zu wenige Innenpunkte ({innen_count})"
            );
        }
    }
}

#[cfg(test)]
mod pole_tests {
    use super::*;
    use planora_math::PI;

    /// C15: Kommt die Schleife an der Naht zum Pol und beginnt sie (genähert) knapp daneben,
    /// geht der Sprung über den Pol einen vollen Umlauf, nicht nur den winzigen Rest.
    #[test]
    fn a_nearly_reached_seam_takes_a_full_turn_over_the_pole() {
        let jump = pole_jump(-TAU, 6e-6, 1.0, Some(TAU), true);
        assert!(jump.abs() < 1e-3, "zurück an der Naht: {jump}");
        assert!(jump - (-TAU) > 0.5 * TAU, "voller Umlauf erwartet: {jump}");
        // Ein echter Sprung über einen großen Winkel bleibt, wie er ist.
        let jump = pole_jump(0.0, 1.0, 1.0, Some(TAU), false);
        assert!((jump - 1.0).abs() < 1e-12, "{jump}");
    }

    /// Prüferfund C15: Ein genauer, schmaler Kegelsektor (Winkel 6e-5, am Grundkreis 3e-4 mm
    /// breit) behält seinen kleinen Sprung über die Spitze; nur ein Rest innerhalb der
    /// Kantentoleranz gilt als schon erreicht.
    #[test]
    fn a_narrow_exact_sector_keeps_its_small_jump_over_the_apex() {
        let cone = Surface::Cone {
            frame: planora_math::Frame::WORLD,
            radius: 5.0,
            slope: -1.0,
        };
        let d = 6e-5;
        let pts = [
            cone.point(0.0, 0.0),
            cone.point(d, 0.0),
            cone.point(0.0, 5.0),
        ];
        let span = |same: bool| {
            let uv = points_to_uv(&cone, same, &pts);
            let (lo, hi) = uv
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                    (a.min(p.x), b.max(p.x))
                });
            hi - lo
        };
        let best = span(true).min(span(false));
        assert!(best < 1e-3, "kleinster Umfang in u: {best}");
    }

    /// Horntorus (Pol bei v = π): Ein Sektor auf der unteren Hälfte (v in [−π, −π/2]) erreicht
    /// den Pol von oben, über v = −π. Der Pol ist derselbe wie bei v = π; die Polstrecke muss
    /// bei v = −π liegen und in Richtung zunehmender u laufen (Fläche links).
    #[test]
    fn a_horn_pole_reached_over_minus_pi_lies_on_that_side() {
        let horn = Surface::Torus {
            frame: planora_math::Frame::WORLD,
            major: 10.0,
            minor: 10.0,
        };
        let n = 8;
        let mut pts = Vec::new();
        // Meridian u = 0 von v = −π/2 zum Pol, Meridian u = 1 zurück, Breitenkreis zurück zu u = 0.
        for i in 0..=n {
            let v = -PI / 2.0 - PI / 2.0 * f64::from(i) / f64::from(n);
            pts.push(horn.point(0.0, v));
        }
        for i in 1..=n {
            let v = -PI + PI / 2.0 * f64::from(i) / f64::from(n);
            pts.push(horn.point(1.0, v));
        }
        for i in 1..n {
            pts.push(horn.point(1.0 - f64::from(i) / f64::from(n), -PI / 2.0));
        }
        let uv = points_to_uv_indexed(&horn, true, &pts);
        let pole: Vec<DVec2> = uv
            .iter()
            .filter(|(_, i)| i.is_none())
            .map(|(p, _)| *p)
            .collect();
        assert_eq!(pole.len(), 2, "{uv:?}");
        assert!(pole.iter().all(|p| (p.y + PI).abs() < 1e-9), "{pole:?}");
        let poly: Vec<DVec2> = uv.iter().map(|(p, _)| *p).collect();
        let area = oriented_area(&poly, true);
        assert!((area - PI / 2.0).abs() < 1e-6, "Fläche {area}");
    }
}
