//! Genaue Masseneigenschaften eines B-rep-Körpers (Spec §10): Volumen, Fläche, Schwerpunkt,
//! Trägheitstensor, Hauptachsen und Begrenzungsrahmen.
//!
//! Divergenzsatz über die echten Randflächen, relativ zum Bezugspunkt `o` = Mitte des
//! Begrenzungsrahmens (gegen Auslöschung weit vom Ursprung). Mit `r = p − o` und der äußeren
//! Normale `n`:
//! `V = ⅓ ∮ r·n dA`, `∫ rᵢ dV = ½ ∮ rᵢ² nᵢ dA`, `∫ rᵢ² dV = ⅓ ∮ rᵢ³ nᵢ dA`,
//! `∫ rᵢ rⱼ dV = ½ ∮ rᵢ² rⱼ nᵢ dA`, Fläche `∮ dA`. Jede Fläche wird über ihren Parameterbereich
//! integriert, `n dA = (Sᵤ × Sᵥ) du dv`; die Ränder laufen bei `same_sense` im Parameterraum gegen
//! den Uhrzeigersinn (sonst im Uhrzeigersinn), das vorzeichenbehaftete Gebietsintegral ist also
//! direkt der Fluss nach außen.
//!
//! - Ebene: Greenscher Satz über die echten Randkurven, `∬ f du dv = −∮ H du` mit
//!   `H(u, v) = ∫ f(u, s) ds` (Polynom vom Grad 3, fünf Gauß-Punkte genau); entlang der Kurven
//!   adaptiv bis 1e-12.
//! - Zylinder, Kegel, Kugel, Torus: Randpolygon im Parameterraum (wie bei der Fläche aus 10a),
//!   Stufe 0 über denselben Greenschen Satz mit fester Gauß-Ordnung entlang der Erzeugenden (dort
//!   ist der Integrand ein Polynom bzw. ein trigonometrisches Polynom), jede feinere Stufe
//!   ersetzt die Sehnen `a → b` durch `a → m → b` (Zuwachs: das schmale Dreieck `a, m, b`),
//!   darüber Romberg-Extrapolation.
//! - Freiformflächen: wie `face_area` aus 10a (Dreiecke an den Knotenlinien zerschnitten, adaptiv
//!   verfeinert, Sehnenzuwachs, Romberg), mit dem Integranden aus elf Komponenten.
//!
//! Abbruch: Jede Fläche wird verfeinert, bis ihr geschätzter Fehler in Volumen, Spur der zweiten
//! Momente und Fläche unter ihrem Anteil von `tol/10` (relativ zum ganzen Körper) liegt und der in
//! jedem ersten Moment unter ihrem Anteil von `tol/10 · V · Diagonale` (Schwerpunkt auf
//! `tol/10 · Diagonale` genau); schafft
//! eine Fläche das bis zur letzten Stufe nicht, oder stößt eine Dreiecksverfeinerung bzw. ein
//! Kurvenintegral ohne Ziel an ihre Grenze, ist `reached` falsch (Wert trotzdem gezeigt).

use crate::coarse::bounds;
use crate::element::Cancel;
use crate::region::triangulate_with;
use crate::rings::align_holes;
use crate::values::{
    KnotLines, MAX_PANELS, chord_increment_n, loop_samples, pieces, rule, sample_count, simplify,
    triangle_integral, triangle_rule,
};
use planora_kernel::boolean::{FaceGeom, Seg, face_geom, points_to_uv_indexed, winding};
use planora_kernel::{Curve, Edge, NurbsSurfaceData, Solid, Surface};
use planora_math::{DMat3, DVec2, DVec3, PI};
use rayon::prelude::*;
use std::cell::Cell;
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicBool, Ordering};

/// Komponenten des Integranden: Volumen, drei erste, drei quadratische und drei gemischte zweite
/// Momente, Fläche.
const N: usize = 11;
const VOL: usize = 0;
const MOM: usize = 1;
const SEC: usize = 4;
const MIX: usize = 7;
const AREA: usize = 10;
/// Dimension jeder Komponente in Längen (für Maßstäbe): V L³, Momente L⁴, zweite Momente L⁵,
/// Fläche L².
const DEGREE: [i32; N] = [3, 4, 4, 4, 5, 5, 5, 5, 5, 5, 2];

/// Höchste Verfeinerungsstufe der Randpolygone (Analytik wie 10a: 8, Freiform: 7).
const MAX_LEVEL_ANALYTIC: usize = 8;
const MAX_LEVEL_FREEFORM: usize = 7;
/// Erste Stufe, auf der Romberg einen Fehler schätzt (zwei extrapolierte Werte ab Stufe 2).
const MIN_LEVEL: usize = 3;
/// Relative Schranke der Dreiecksverfeinerung für die Schätzung von Volumen und Fläche vor dem
/// Durchlauf (nur der Maßstab dünner Körper hängt davon ab).
const ESTIMATE_REL: f64 = 1e-2;
/// Ab so vielen gekrümmten Flächen rechnen die Flächen parallel (rayon); darunter, etwa bei
/// Grundkörpern, im Thread des Aufrufers: Der Wechsel in den Pool kostet dort mehr als die
/// Rechnung (Zylinder rund 220 µs parallel gegen 48 µs nacheinander). Das Ergebnis ist in
/// beiden Fällen bitgleich, die Summen entstehen in fester Reihenfolge.
const PARALLEL_MIN_CURVED: usize = 8;

/// Masseneigenschaften eines Körpers bei Dichte 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyMass {
    pub volume: f64,
    pub area: f64,
    pub centroid: DVec3,
    /// Volumen-Trägheitstensor (Dichte 1) am Schwerpunkt, Ixy = −∫xy dV
    pub inertia_cm: DMat3,
    /// Achsparalleler Begrenzungsrahmen `(min, max)` aus Ecken, Kanten- und Flächenextremen.
    pub bbox: (DVec3, DVec3),
    /// Die Zielgenauigkeit wurde auf allen Flächen erreicht (sonst „nicht erreicht“).
    pub reached: bool,
}

/// Warum es keine Masseneigenschaften gibt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MassError {
    /// Abgebrochen (`cancel` lieferte `true`).
    Cancelled,
    /// Kein geschlossener Körper: offene Schale, keine Flächen oder kein positives Volumen.
    NotSolid,
    /// Eine Fläche ließ sich nicht integrieren (unbekannte Flächenart, Gebiet nicht zerlegbar,
    /// nicht endliche Zwischenwerte): „–“ mit Grund statt eines falschen Werts.
    NotMeasurable,
}

impl BodyMass {
    /// Trägheitstensor am Punkt `p` (Steiner: `I_cm + V (|d|² E − d dᵀ)`, `d = p − Schwerpunkt`).
    pub fn inertia_at(&self, p: DVec3) -> DMat3 {
        let d = p - self.centroid;
        self.inertia_cm + (DMat3::IDENTITY * d.length_squared() - outer(d)) * self.volume
    }

    /// Hauptmomente aufsteigend und ihre Einheitsvektoren (Eigenwerte und -vektoren des
    /// Schwerpunkt-Tensors). Vorzeichen: Die betragsgrößte Komponente ist positiv; bei gleichen
    /// Momenten eine beliebige orthogonale Basis.
    pub fn principal(&self) -> ([f64; 3], [DVec3; 3]) {
        eigen_symmetric(self.inertia_cm)
    }

    /// Mehrere Körper mit je einer Dichte: Ergebnis und Gesamtmasse. Volumen und Fläche addiert,
    /// Rahmen vereinigt, Schwerpunkt massengewichtet, Trägheit per Steiner auf den gemeinsamen
    /// Schwerpunkt. Der Tensor des Ergebnisses ist auf die mittlere Dichte `Masse / Volumen`
    /// bezogen (wie bei einem Körper Dichte 1): Der Massentensor ist `Tensor · Masse / Volumen`,
    /// auch für [`BodyMass::inertia_at`] des Ergebnisses.
    pub fn combine(parts: &[(BodyMass, f64)]) -> (BodyMass, f64) {
        let mass: f64 = parts.iter().map(|(b, rho)| b.volume * rho).sum();
        let volume: f64 = parts.iter().map(|(b, _)| b.volume).sum();
        let area: f64 = parts.iter().map(|(b, _)| b.area).sum();
        let centroid = if mass != 0.0 {
            parts
                .iter()
                .map(|(b, rho)| b.centroid * (b.volume * rho))
                .sum::<DVec3>()
                / mass
        } else if volume != 0.0 {
            parts
                .iter()
                .map(|(b, _)| b.centroid * b.volume)
                .sum::<DVec3>()
                / volume
        } else {
            DVec3::ZERO
        };
        let tensor: DMat3 = parts
            .iter()
            .map(|(b, rho)| b.inertia_at(centroid) * *rho)
            .fold(DMat3::ZERO, |a, m| a + m);
        let inertia_cm = if mass != 0.0 && volume != 0.0 {
            tensor * (volume / mass)
        } else {
            DMat3::ZERO
        };
        let bbox = parts
            .iter()
            .map(|(b, _)| b.bbox)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or((DVec3::ZERO, DVec3::ZERO));
        let combined = BodyMass {
            volume,
            area,
            centroid,
            inertia_cm,
            bbox,
            reached: parts.iter().all(|(b, _)| b.reached),
        };
        (combined, mass)
    }
}

/// `v vᵀ`.
fn outer(v: DVec3) -> DMat3 {
    DMat3::from_cols(v * v.x, v * v.y, v * v.z)
}

// ---------------------------------------------------------------------------------------------
// Ablauf
// ---------------------------------------------------------------------------------------------

/// Genaue Masseneigenschaften (Dichte 1) mit relativer Zielgenauigkeit `tol`
/// (`Accuracy::tolerance`). `cancel` wird je Fläche und Stufe gefragt.
pub fn mass_properties(solid: &Solid, tol: f64, cancel: Cancel) -> Result<BodyMass, MassError> {
    if cancel() {
        return Err(MassError::Cancelled);
    }
    if solid.faces.is_empty() || !closed(solid) {
        return Err(MassError::NotSolid);
    }
    let tol = if tol.is_finite() && tol > 0.0 {
        tol
    } else {
        1e-8
    };
    let geoms: Vec<FaceGeom> = solid
        .faces
        .iter()
        .map(|(id, _)| face_geom(solid, id))
        .collect();
    let curved = geoms
        .iter()
        .filter(|g| !matches!(g.surface, Surface::Plane { .. }))
        .count();
    let parallel = curved >= PARALLEL_MIN_CURVED;
    let bbox = bounding_box(solid, &geoms, parallel, cancel)?;
    if !(bbox.0.is_finite() && bbox.1.is_finite()) {
        return Err(MassError::NotMeasurable);
    }
    let o = 0.5 * (bbox.0 + bbox.1);
    let len = (0.5 * (bbox.1 - bbox.0).length()).max(1e-300);
    let mut ctx = Ctx {
        o,
        diag: 2.0 * len,
        floor: DEGREE.map(|d| 1e-15 * len.powi(d)),
        weight: DEGREE.map(|d| len.powi(d - 2)),
        rel: (0.1 * tol).clamp(1e-12, 1e-6),
        limit: Flag::default(),
        parallel,
    };
    // Ebene Flächen sind genau und hängen nicht vom Maßstab `weight` ab: nur einmal rechnen.
    let mut planes = Vec::with_capacity(geoms.len());
    for g in &geoms {
        if cancel() {
            return Err(MassError::Cancelled);
        }
        planes.push(match &g.surface {
            Surface::Plane { frame } => Some(plane_face(g, frame, &ctx)),
            _ => None,
        });
    }
    let planar_limit = ctx.limit.get();
    // Absolute Schranke der Dreiecksverfeinerung (nur Freiformflächen): Summiert höchstens
    // `rel · Fläche · Maßstab`. Bei dünnen Körpern (Volumen ≪ Fläche · L) wäre das mehr als das
    // Budget; dann gilt der Maßstab `V / Fläche · L^(Grad − 3)` (summiert höchstens
    // `rel · V · L^(Grad − 3)`). V und Fläche schätzt Stufe 0 vorab grob, so reicht ein Durchlauf.
    let freeform = geoms.iter().any(|g| matches!(g.surface, Surface::Nurbs(_)));
    let mut rescaled = false;
    if freeform && let Some((v, a)) = estimate(&geoms, &planes, &ctx, cancel)? {
        if ctx.rel * a * ctx.weight[VOL] > 0.1 * tol * v {
            ctx.weight = DEGREE.map(|d| v / a * len.powi(d - 3));
        }
        rescaled = true;
    }
    let mut run = integrate_body(&geoms, &planes, &ctx, tol, cancel)?;
    // Ohne brauchbare Schätzung (Stufe 0 ohne positives Volumen) wie früher: nach dem ersten
    // Durchlauf prüfen und, falls nötig, mit dem Maßstab des Ergebnisses noch einmal.
    if freeform && !rescaled && ctx.rel * run.area * ctx.weight[VOL] > 0.1 * tol * run.total[VOL] {
        let thick = run.total[VOL] / run.area;
        ctx.weight = DEGREE.map(|d| thick * len.powi(d - 3));
        // Grenzen der ebenen Flächen bleiben gültig; nur die gekrümmten Flächen zählen neu.
        ctx.limit.set(planar_limit);
        run = integrate_body(&geoms, &planes, &ctx, tol, cancel)?;
    }
    let reached = run.reached && !ctx.limit.get();
    let (total, area) = (run.total, run.area);
    let volume = total[VOL];
    let c = DVec3::new(total[MOM], total[MOM + 1], total[MOM + 2]) / volume;
    let (sxx, syy, szz) = (total[SEC], total[SEC + 1], total[SEC + 2]);
    let (sxy, syz, szx) = (total[MIX], total[MIX + 1], total[MIX + 2]);
    let second = DMat3::from_cols(
        DVec3::new(sxx, sxy, szx),
        DVec3::new(sxy, syy, syz),
        DVec3::new(szx, syz, szz),
    );
    let central = second - outer(c) * volume;
    let tr = central.x_axis.x + central.y_axis.y + central.z_axis.z;
    let inertia_cm = DMat3::IDENTITY * tr - central;
    let result = BodyMass {
        volume,
        area,
        centroid: o + c,
        inertia_cm,
        bbox,
        reached,
    };
    let finite = [
        volume,
        area,
        result.centroid.x,
        result.centroid.y,
        result.centroid.z,
    ]
    .iter()
    .chain(inertia_cm.to_cols_array().iter())
    .all(|x| x.is_finite());
    if finite {
        Ok(result)
    } else {
        Err(MassError::NotMeasurable)
    }
}

thread_local! {
    /// Durchläufe von `integrate_body` und Stufen (`CurvedFace::advance`), die in diesem Thread
    /// angestoßen wurden (die Stufen rechnen parallel in anderen Threads, gezählt wird beim
    /// Aufrufer: `estimate` und `integrate_body` am Ende).
    static COUNTERS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// Flächen je parallelem Bündel; zwischen den Bündeln wird der Abbruch gefragt (wie
/// `coarse::warm_faces`).
fn batch() -> usize {
    4 * rayon::current_num_threads().max(1)
}

/// `f` für alle `items`, Ergebnisse in derselben Reihenfolge: parallel oder (bei wenigen
/// gekrümmten Flächen, [`PARALLEL_MIN_CURVED`]) im Thread des Aufrufers.
fn map_items<T: Sync, R: Send>(
    items: &[T],
    parallel: bool,
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    if parallel {
        items.par_iter().map(f).collect()
    } else {
        items.iter().map(f).collect()
    }
}

/// Stand der Zähler dieses Threads: (Durchläufe, Stufen).
pub(crate) fn counters() -> (u64, u64) {
    COUNTERS.with(Cell::get)
}

fn count(passes: u64, levels: u64) {
    COUNTERS.with(|c| {
        let (p, l) = c.get();
        c.set((p + passes, l + levels));
    });
}

/// Ergebnis eines Durchlaufs über alle Flächen.
struct Run {
    total: [f64; N],
    area: f64,
    /// Alle Flächen haben ihr Romberg-Ziel vor der letzten Stufe erreicht.
    reached: bool,
}

/// Grobe Schätzung von Volumen und Fläche aus Stufe 0 (ebene Flächen genau aus `planes`,
/// gekrümmte mit grober Dreiecksverfeinerung, eigene Grenzmarke). `None`, wenn Volumen oder
/// Fläche nicht positiv und endlich sind.
fn estimate(
    geoms: &[FaceGeom],
    planes: &[Option<[f64; N]>],
    ctx: &Ctx,
    cancel: Cancel,
) -> Result<Option<(f64, f64)>, MassError> {
    let coarse = Ctx {
        o: ctx.o,
        diag: ctx.diag,
        floor: ctx.floor,
        weight: ctx.weight,
        rel: ESTIMATE_REL,
        limit: Flag::default(),
        parallel: ctx.parallel,
    };
    // Flächen parallel in Bündeln, Summe danach in fester Reihenfolge.
    let items: Vec<(&FaceGeom, &Option<[f64; N]>)> = geoms.iter().zip(planes).collect();
    let mut parts: Vec<[f64; N]> = Vec::with_capacity(items.len());
    for chunk in items.chunks(batch()) {
        if cancel() {
            return Err(MassError::Cancelled);
        }
        parts.extend(map_items(chunk, ctx.parallel, |(g, plane)| match plane {
            Some(x) => *x,
            None => CurvedFace::new(g, &coarse).romberg.best,
        }));
    }
    count(0, planes.iter().filter(|p| p.is_none()).count() as u64);
    let (mut v, mut a) = (0.0, 0.0);
    for x in &parts {
        v += x[VOL];
        a += x[AREA].abs();
    }
    let ok = v.is_finite() && a.is_finite() && v > 0.0 && a > 0.0;
    Ok(ok.then_some((v, a)))
}

/// Rechnung aller Flächen bis zum Ziel oder zur letzten Stufe; ebene Flächen fertig aus
/// `planes`.
fn integrate_body(
    geoms: &[FaceGeom],
    planes: &[Option<[f64; N]>],
    ctx: &Ctx,
    tol: f64,
    cancel: Cancel,
) -> Result<Run, MassError> {
    count(1, 0);
    // Flächen parallel in Bündeln (zwischen den Bündeln wird der Abbruch gefragt); jede Fläche
    // rechnet für sich, Summen und Budget entstehen in fester Reihenfolge, das Ergebnis ist also
    // dasselbe wie nacheinander.
    let items: Vec<(&FaceGeom, &Option<[f64; N]>)> = geoms.iter().zip(planes).collect();
    let mut works: Vec<Work> = Vec::with_capacity(geoms.len());
    for chunk in items.chunks(batch()) {
        if cancel() {
            return Err(MassError::Cancelled);
        }
        works.extend(map_items(chunk, ctx.parallel, |(g, plane)| match plane {
            Some(x) => Work::Exact(*x),
            None => {
                let mut c = CurvedFace::new(g, ctx);
                while c.level < MIN_LEVEL {
                    c.advance(ctx);
                }
                Work::Curved(Box::new(c))
            }
        }));
    }

    let curved = works
        .iter()
        .filter(|w| matches!(w, Work::Curved(_)))
        .count()
        .max(1) as f64;
    let mut reached = true;
    loop {
        let total = sum(works.iter().map(Work::best));
        if !total.iter().all(|x| x.is_finite()) {
            return Err(MassError::NotMeasurable);
        }
        if total[VOL] <= 0.0 {
            return Err(MassError::NotSolid);
        }
        // Anteil jeder Fläche am Fehlerbudget tol/10 (relativ zum ganzen Körper)
        let share = 0.1 * tol / curved;
        let budget = Budget {
            vol: share * total[VOL],
            // Erste Momente: Schwerpunktfehler höchstens tol/10 · Diagonale.
            mom: share * total[VOL] * ctx.diag,
            sec: share * (total[SEC] + total[SEC + 1] + total[SEC + 2]).abs(),
            area: share * works.iter().map(|w| w.best()[AREA].abs()).sum::<f64>(),
        };
        // Erst entscheiden (das Budget gilt für die ganze Runde), dann die offenen Flächen
        // parallel eine Stufe weiter.
        let mut open: Vec<&mut Box<CurvedFace>> = Vec::new();
        for w in &mut works {
            let Work::Curved(c) = w else { continue };
            if c.done {
                continue;
            }
            if c.converged(&budget) {
                c.done = true;
                continue;
            }
            if c.level > c.max_level {
                c.done = true;
                reached = false;
                continue;
            }
            open.push(c);
        }
        if open.is_empty() {
            break;
        }
        for chunk in open.chunks_mut(batch()) {
            if cancel() {
                return Err(MassError::Cancelled);
            }
            if ctx.parallel {
                chunk.par_iter_mut().for_each(|c| c.advance(ctx));
            } else {
                chunk.iter_mut().for_each(|c| c.advance(ctx));
            }
        }
    }
    // Stufen im Thread des Aufrufers zählen (die Flächen rechnen in anderen Threads).
    let levels = works
        .iter()
        .map(|w| match w {
            Work::Curved(c) => c.level as u64,
            Work::Exact(_) => 0,
        })
        .sum();
    count(0, levels);

    Ok(Run {
        total: sum(works.iter().map(Work::best)),
        area: works.iter().map(|w| w.best()[AREA].abs()).sum(),
        reached,
    })
}

/// Jede benutzte Kante wird gleich oft vorwärts wie rückwärts durchlaufen (Nähte zweimal von
/// derselben Fläche; nicht-mannigfaltige Kanten und Schlitze, TP 5a, paarweise).
fn closed(solid: &Solid) -> bool {
    let mut uses = vec![(0usize, 0usize); solid.edges.len()];
    for (_, f) in solid.faces.iter() {
        // Eckenschleifen (Kante der Länge 0) schließen nichts ab.
        for lp in
            std::iter::once(&f.outer).chain(f.inner.iter().filter(|l| !solid.is_vertex_loop(l)))
        {
            for he in &lp.half_edges {
                match uses.get_mut(he.edge.index()) {
                    Some((fw, _)) if he.forward => *fw += 1,
                    Some((_, bw)) => *bw += 1,
                    None => return false,
                }
            }
        }
    }
    uses.iter().all(|(fw, bw)| fw == bw) && uses.iter().any(|(fw, _)| *fw > 0)
}

fn sum(it: impl Iterator<Item = [f64; N]>) -> [f64; N] {
    let mut s = [0.0; N];
    for v in it {
        add(&mut s, &v);
    }
    s
}

fn add(acc: &mut [f64; N], v: &[f64; N]) {
    for i in 0..N {
        acc[i] += v[i];
    }
}

/// Gemeinsame Größen der Rechnung.
struct Ctx {
    /// Bezugspunkt (Rahmenmitte).
    o: DVec3,
    /// Diagonale des Rahmens (Maßstab der Schwerpunktschranke).
    diag: f64,
    /// Absolute Untergrenze des Fehlers je Komponente (1e-15 · L^Grad) für die Kurvenintegrale.
    floor: [f64; N],
    /// Maßstab je Komponente bezogen auf die Fläche (L^(Grad − 2), bei dünnen Körpern
    /// `V / Fläche · L^(Grad − 3)`) für die Dreiecksverfeinerung.
    weight: [f64; N],
    /// Relative Schranke der Dreiecksverfeinerung (8 gegen 5 Punkte).
    rel: f64,
    /// Eine Grenze wurde ohne Ziel erreicht (Tiefe der Dreiecksverfeinerung, `MAX_PANELS` eines
    /// Kurvenintegrals): Das Ergebnis heißt dann „nicht erreicht“.
    limit: Flag,
    /// Flächen parallel rechnen ([`PARALLEL_MIN_CURVED`]).
    parallel: bool,
}

/// Merker, den mehrere Threads setzen dürfen (die Flächen rechnen parallel); nur „gesetzt oder
/// nicht“ zählt, die Reihenfolge also nicht.
#[derive(Default)]
struct Flag(AtomicBool);

impl Flag {
    fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, v: bool) {
        self.0.store(v, Ordering::Relaxed);
    }
}

/// Integrand am Punkt `r` (relativ zu `o`) mit `n = Sᵤ × Sᵥ` (nicht normiert).
fn integrand(r: DVec3, n: DVec3) -> [f64; N] {
    let (x, y, z) = (r.x, r.y, r.z);
    [
        r.dot(n) / 3.0,
        0.5 * x * x * n.x,
        0.5 * y * y * n.y,
        0.5 * z * z * n.z,
        x * x * x * n.x / 3.0,
        y * y * y * n.y / 3.0,
        z * z * z * n.z / 3.0,
        0.5 * x * x * y * n.x,
        0.5 * y * y * z * n.y,
        0.5 * z * z * x * n.z,
        n.length(),
    ]
}

/// Punkt und `Sᵤ × Sᵥ` der Fläche bei `(u, v)` (Analytik in geschlossener Form).
fn point_normal(surface: &Surface, u: f64, v: f64) -> (DVec3, DVec3) {
    let radial = |f: &planora_math::Frame, u: f64| {
        let (s, c) = u.sin_cos();
        (f.x * c + f.y * s, f.y * c - f.x * s)
    };
    // Große Halbachse `rho` an der Höhe `v`, ihre Steigung, Verhältnis der Halbachsen.
    let elliptic = |f: &planora_math::Frame, rho: f64, slope: f64, ratio: f64| {
        let (s, c) = u.sin_cos();
        let (rad, drad) = (f.x * c + f.y * (ratio * s), f.y * (ratio * c) - f.x * s);
        (
            f.origin + rad * rho + f.z * v,
            (drad * rho).cross(rad * slope + f.z),
        )
    };
    match surface {
        Surface::Plane { frame } => (
            frame.origin + frame.x * u + frame.y * v,
            frame.x.cross(frame.y),
        ),
        Surface::Cylinder { frame, radius } => {
            let (rad, drad) = radial(frame, u);
            (
                frame.origin + rad * *radius + frame.z * v,
                (drad * *radius).cross(frame.z),
            )
        }
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let (rad, drad) = radial(frame, u);
            let rho = radius + slope * v;
            (
                frame.origin + rad * rho + frame.z * v,
                (drad * rho).cross(rad * *slope + frame.z),
            )
        }
        Surface::Sphere { frame, radius } => {
            let (rad, drad) = radial(frame, u);
            let (sv, cv) = v.sin_cos();
            (
                frame.origin + (rad * cv + frame.z * sv) * *radius,
                (drad * (radius * cv)).cross((frame.z * cv - rad * sv) * *radius),
            )
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let (rad, drad) = radial(frame, u);
            let (sv, cv) = v.sin_cos();
            let rho = major + minor * cv;
            (
                frame.origin + rad * rho + frame.z * (minor * sv),
                (drad * rho).cross((frame.z * cv - rad * sv) * *minor),
            )
        }
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        } => elliptic(frame, *major, 0.0, minor / major),
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ratio,
        } => elliptic(frame, radius + slope * v, *slope, *ratio),
        Surface::Nurbs(d) => {
            let (u, v) = d.wrap(u, v);
            let s = d.surface().derivs(u, v, 1);
            (s[0][0], s[1][0].cross(s[0][1]))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Flächen
// ---------------------------------------------------------------------------------------------

enum Work<'a> {
    /// Ebene: genau (Greenscher Satz über die echten Kurven).
    Exact([f64; N]),
    Curved(Box<CurvedFace<'a>>),
}

impl Work<'_> {
    fn best(&self) -> [f64; N] {
        match self {
            Work::Exact(v) => *v,
            Work::Curved(c) => c.romberg.best,
        }
    }
}

/// Ebene Fläche: `∬ f du dv = −∮ H du`, `H(u, v) = ∫₀ᵛ f(u, s) ds` in einem Koordinatensystem
/// am ersten Randpunkt (kleine Zahlen auch weit vom Ursprung). `f` ist in `s` ein Polynom vom
/// Grad 3, fünf Gauß-Punkte sind genau.
fn plane_face(g: &FaceGeom, frame: &planora_math::Frame, ctx: &Ctx) -> [f64; N] {
    let c = g
        .loops
        .first()
        .and_then(|l| l.first())
        .map(Seg::start)
        .unwrap_or(frame.origin);
    let (ex, ey) = (frame.x, frame.y);
    let n = ex.cross(ey);
    let base = c - ctx.o;
    // Fehlt die feste Regel, bleibt NaN: `NotMeasurable` statt eines falschen Werts.
    let Ok(r5) = rule(5) else {
        return [f64::NAN; N];
    };
    let h = |u: f64, v: f64| -> [f64; N] {
        let mut acc = [0.0; N];
        for (x, w) in r5.x.iter().zip(&r5.w) {
            let f = integrand(base + ex * u + ey * (v * x), n);
            for i in 0..N {
                acc[i] += w * f[i];
            }
        }
        acc.map(|a| a * v)
    };
    let mut total = [0.0; N];
    for seg in g.loops.iter().flatten() {
        let Seg { curve, t0, t1 } = seg;
        let part = line_integral_n(curve, *t0, *t1, &ctx.floor, &ctx.limit, &|t| {
            let q = curve.point(t) - c;
            let du = curve.tangent(t).dot(ex);
            h(q.dot(ex), q.dot(ey)).map(|x| -x * du)
        });
        add(&mut total, &part);
    }
    total
}

/// Gauß-Legendre (8 Punkte) über `panels` gleiche Abschnitte: Wert und Integral von |f|.
fn gauss_n(f: &dyn Fn(f64) -> [f64; N], a: f64, b: f64, panels: usize) -> ([f64; N], [f64; N]) {
    let Ok(r) = rule(8) else {
        return ([f64::NAN; N], [f64::NAN; N]);
    };
    let h = (b - a) / panels as f64;
    let (mut sum, mut abs) = ([0.0; N], [0.0; N]);
    for p in 0..panels {
        let lo = a + h * p as f64;
        for (x, w) in r.x.iter().zip(&r.w) {
            let y = f(lo + h * x);
            for i in 0..N {
                sum[i] += y[i] * w;
                abs[i] += (y[i] * w).abs();
            }
        }
    }
    (sum.map(|s| s * h), abs.map(|s| s * h.abs()))
}

/// Integral über `[a, b]`; die Abschnitte verdoppeln sich, bis sich jede Komponente um weniger
/// als 1e-12 von ∫|f| (mindestens `floor`) ändert.
fn integrate_n(
    f: &dyn Fn(f64) -> [f64; N],
    a: f64,
    b: f64,
    panels0: usize,
    floor: &[f64; N],
    limit: &Flag,
) -> [f64; N] {
    if a == b {
        return [0.0; N];
    }
    let mut n = panels0.max(1);
    let (mut prev, _) = gauss_n(f, a, b, n);
    loop {
        n *= 2;
        let (cur, abs) = gauss_n(f, a, b, n);
        let still = (0..N).any(|i| (cur[i] - prev[i]).abs() > 1e-12 * abs[i] + floor[i]);
        if !still || n >= MAX_PANELS || !cur.iter().all(|x| x.is_finite()) {
            if still {
                limit.set(true);
            }
            return cur;
        }
        prev = cur;
    }
}

/// `∫ g(t) dt` von `t0` nach `t1` (Vorzeichen wechselt mit der Richtung), knotenweise adaptiv.
fn line_integral_n(
    curve: &Curve,
    t0: f64,
    t1: f64,
    floor: &[f64; N],
    limit: &Flag,
    g: &dyn Fn(f64) -> [f64; N],
) -> [f64; N] {
    let (lo, hi, sign) = if t0 <= t1 {
        (t0, t1, 1.0)
    } else {
        (t1, t0, -1.0)
    };
    let mut total = [0.0; N];
    for (a, b, n) in pieces(curve, lo, hi) {
        add(&mut total, &integrate_n(g, a, b, n, floor, limit));
    }
    total.map(|x| sign * x)
}

/// Gekrümmte Fläche: Folge der Randpolygone, Romberg darüber.
struct CurvedFace<'a> {
    geom: &'a FaceGeom,
    /// Freiformfläche samt Knotenlinien.
    nurbs: Option<(&'a NurbsSurfaceData, KnotLines)>,
    /// Integral über das Gebiet der aktuellen Stufe (vorzeichenbehaftet, gegen den Uhrzeigersinn
    /// positiv).
    signed: [f64; N],
    /// Nächste zu rechnende Stufe.
    level: usize,
    max_level: usize,
    romberg: Romberg,
    done: bool,
}

impl<'a> CurvedFace<'a> {
    fn new(geom: &'a FaceGeom, ctx: &Ctx) -> Self {
        let nurbs = match &geom.surface {
            Surface::Nurbs(d) => Some((&**d, KnotLines::new(d))),
            _ => None,
        };
        let max_level = if nurbs.is_some() {
            MAX_LEVEL_FREEFORM
        } else {
            MAX_LEVEL_ANALYTIC
        };
        let mut face = CurvedFace {
            geom,
            nurbs,
            signed: [0.0; N],
            level: 0,
            max_level,
            romberg: Romberg::default(),
            done: false,
        };
        face.advance(ctx);
        face
    }

    fn freeform(&self) -> bool {
        self.nurbs.is_some()
    }

    fn density(&self, ctx: &Ctx, p: DVec2) -> [f64; N] {
        let (q, n) = point_normal(&self.geom.surface, p.x, p.y);
        integrand(q - ctx.o, n)
    }

    /// Randpolygone der Stufe im Parameterraum (mit Index des Abtastpunkts, Polpunkte `None`).
    fn uv_loops(&self, level: usize) -> Vec<Vec<(DVec2, Option<usize>)>> {
        let freeform = self.freeform();
        self.geom
            .loops
            .iter()
            .map(|lp| {
                let pts = loop_samples(lp, level, freeform);
                points_to_uv_indexed(&self.geom.surface, self.geom.same_sense, &pts)
            })
            .collect()
    }

    /// Rechnet die nächste Stufe und gibt sie an Romberg.
    fn advance(&mut self, ctx: &Ctx) {
        let level = self.level;
        if level == 0 {
            self.signed = match &self.nurbs {
                None => self.green_base(ctx),
                Some(_) => self.freeform_base(ctx),
            };
        } else {
            let inc = self.increment(ctx, level);
            add(&mut self.signed, &inc);
        }
        self.romberg.push(self.signed);
        self.level += 1;
    }

    /// Stufe 0 einer Analytikfläche: `−∮ H du` über die (vereinfachten) Polygone,
    /// `H(u, v) = ∫ f(u, s) ds` ab dem `v` des ersten Punkts.
    fn green_base(&self, ctx: &Ctx) -> [f64; N] {
        let polys: Vec<Vec<DVec2>> = self
            .uv_loops(0)
            .into_iter()
            .map(|l| simplify(&l.into_iter().map(|(p, _)| p).collect::<Vec<_>>()))
            .collect();
        let Some(v_ref) = polys.iter().flatten().next().map(|p| p.y) else {
            return [0.0; N];
        };
        // In v trigonometrisch (Kugel, Torus) oder polynomial (Zylinder, Kegel: Grad ≤ 4)
        let trig_v = matches!(
            self.geom.surface,
            Surface::Sphere { .. } | Surface::Torus { .. }
        );
        let elliptic = self.geom.surface.is_elliptic();
        let (Ok(r16), Ok(r8)) = (rule(16), rule(8)) else {
            return [f64::NAN; N];
        };
        let h = |u: f64, v: f64| -> [f64; N] {
            let len = v - v_ref;
            let mut acc = [0.0; N];
            if len == 0.0 {
                return acc;
            }
            let (r, panels) = if trig_v {
                (r16, (len.abs() / FRAC_PI_2).ceil().max(1.0) as usize)
            } else {
                (r8, 1)
            };
            let step = len / panels as f64;
            for p in 0..panels {
                let lo = v_ref + step * p as f64;
                for (x, w) in r.x.iter().zip(&r.w) {
                    let f = self.density(ctx, DVec2::new(u, lo + step * x));
                    for i in 0..N {
                        acc[i] += w * f[i];
                    }
                }
            }
            acc.map(|a| a * step)
        };
        let mut total = [0.0; N];
        for poly in &polys {
            let n = poly.len();
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let du = b.x - a.x;
                if du == 0.0 {
                    continue;
                }
                // u ist bei allen Analytikflächen ein Winkel: Abschnitte höchstens π/2
                let span = if trig_v {
                    du.abs().max((b.y - a.y).abs())
                } else {
                    du.abs()
                };
                let cuts = if elliptic {
                    crate::elliptic::cuts(&self.geom.surface, a.x, b.x)
                } else {
                    let n = (span / FRAC_PI_2).ceil().max(1.0) as usize;
                    (0..=n).map(|i| i as f64 / n as f64).collect()
                };
                let mut edge = [0.0; N];
                for c in cuts.windows(2) {
                    let len = c[1] - c[0];
                    for (x, w) in r16.x.iter().zip(&r16.w) {
                        let t = c[0] + len * x;
                        let y = h(a.x + du * t, a.y + (b.y - a.y) * t);
                        for k in 0..N {
                            edge[k] += w * len * y[k];
                        }
                    }
                }
                for k in 0..N {
                    total[k] -= edge[k] * du;
                }
            }
        }
        total
    }

    /// Stufe 0 einer Freiformfläche: Dreiecke des Gebiets (wie `nurbs_area`), mit Vorzeichen des
    /// Umlaufs.
    fn freeform_base(&self, ctx: &Ctx) -> [f64; N] {
        let Some((_, lines)) = &self.nurbs else {
            return [f64::NAN; N];
        };
        let mut base: Vec<Vec<DVec2>> = self
            .uv_loops(0)
            .into_iter()
            .map(|l| l.into_iter().map(|(p, _)| p).collect())
            .collect();
        if !align_holes(&self.geom.surface, &mut base) {
            return [f64::NAN; N];
        }
        let shoelace = |ring: &[DVec2]| -> f64 {
            let n = ring.len();
            (0..n)
                .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
                .sum::<f64>()
                * 0.5
        };
        let orientation = base.iter().map(|r| shoelace(r)).sum::<f64>().signum();
        let rings: Vec<Vec<DVec2>> = base.iter().map(|p| simplify(p)).collect();
        let Some(tris) = triangulate_with(&rings, true) else {
            return [f64::NAN; N];
        };
        let f = |p: DVec2| self.density(ctx, p);
        let done =
            |fine: &[f64; N], coarse: &[f64; N], last: bool| tri_done(ctx, fine, coarse, last);
        let mut sum = [0.0; N];
        for t in tris {
            add(&mut sum, &triangle_integral(&f, lines, &t, true, &done));
        }
        sum.map(|x| orientation * x)
    }

    /// Zuwachs der Stufe `level ≥ 1`: jede Sehne der vorigen Stufe wird durch zwei ersetzt.
    fn increment(&self, ctx: &Ctx, level: usize) -> [f64; N] {
        let freeform = self.freeform();
        let f = |p: DVec2| self.density(ctx, p);
        let done =
            |fine: &[f64; N], coarse: &[f64; N], last: bool| tri_done(ctx, fine, coarse, last);
        let tri = |t: &[DVec2; 3]| -> [f64; N] {
            match &self.nurbs {
                Some((_, lines)) => triangle_integral(&f, lines, t, false, &done),
                None => {
                    let twice = (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
                    triangle_rule(&f, *t, twice, 5)
                }
            }
        };
        let mut add_total = [0.0; N];
        for (lp, uv) in self.geom.loops.iter().zip(self.uv_loops(level)) {
            let n_pts: usize = lp.iter().map(|s| sample_count(s, level, freeform)).sum();
            let mut at: Vec<Option<DVec2>> = vec![None; n_pts];
            for (p, i) in &uv {
                if let Some(i) = i {
                    at[*i] = Some(*p);
                }
            }
            let mut off = 0;
            for s in lp {
                let n = sample_count(s, level, freeform);
                for j in 0..n / 2 {
                    let i1 = off + 2 * j + 1;
                    let (i0, i2) = (i1 - 1, (i1 + 1) % n_pts);
                    let (Some(a), Some(m), Some(b)) = (at[i0], at[i1], at[i2]) else {
                        continue;
                    };
                    add(&mut add_total, &chord_increment_n(a, m, b, tri));
                }
                off += n;
            }
        }
        add_total
    }

    /// Geschätzter Fehler (Romberg) unter dem Budget?
    fn converged(&self, budget: &Budget) -> bool {
        self.romberg.delta.is_some_and(|d| budget.covers(&d))
    }
}

/// Fehlerbudget einer Fläche je Stufe (absolut).
struct Budget {
    /// Volumen.
    vol: f64,
    /// Jedes der drei ersten Momente (`share · V · Diagonale`).
    mom: f64,
    /// Spur der zweiten Momente.
    sec: f64,
    /// Fläche.
    area: f64,
}

impl Budget {
    /// Liegt der geschätzte Fehler `d` in Volumen, ersten Momenten, Spur der zweiten Momente und
    /// Fläche unter dem Budget?
    fn covers(&self, d: &[f64; N]) -> bool {
        d[VOL].abs() <= self.vol
            && d[MOM..MOM + 3].iter().all(|m| m.abs() <= self.mom)
            && (d[SEC] + d[SEC + 1] + d[SEC + 2]).abs() <= self.sec
            && d[AREA].abs() <= self.area
    }
}

/// Abbruch der Dreiecksverfeinerung: jede Komponente auf `rel` genau, bezogen auf ihren Betrag
/// oder (bei Auslöschung im Dreieck) auf Dreiecksfläche · Maßstab (`Ctx::weight`). Verfehlt das
/// letzte erlaubte Dreieck die Schranke, wird das in `Ctx::limit` vermerkt.
fn tri_done(ctx: &Ctx, fine: &[f64; N], coarse: &[f64; N], last: bool) -> bool {
    let a = fine[AREA].abs();
    let ok = (0..N)
        .all(|i| (fine[i] - coarse[i]).abs() <= ctx.rel * (fine[i].abs() + a * ctx.weight[i]));
    if last && !ok {
        ctx.limit.set(true);
    }
    ok
}

/// Romberg-Extrapolation über die Stufen (Fehler des Sehnenpolygons ∝ h², h⁴, …), je Komponente;
/// wie `romberg` aus 10a, aber schrittweise.
#[derive(Default)]
struct Romberg {
    prev_row: Vec<[f64; N]>,
    last: Option<[f64; N]>,
    best: [f64; N],
    /// Abstand der letzten beiden extrapolierten Werte (ab Stufe 3).
    delta: Option<[f64; N]>,
}

impl Romberg {
    fn push(&mut self, value: [f64; N]) {
        let k = self.prev_row.len();
        let mut row = vec![value];
        for j in 1..=k {
            let p = 4f64.powi(j as i32);
            let mut e = [0.0; N];
            for i in 0..N {
                e[i] = (p * row[j - 1][i] - self.prev_row[j - 1][i]) / (p - 1.0);
            }
            row.push(e);
        }
        self.best = row[k];
        if k >= 2 {
            if let Some(l) = self.last {
                let mut d = [0.0; N];
                for i in 0..N {
                    d[i] = self.best[i] - l[i];
                }
                self.delta = Some(d);
            }
            self.last = Some(self.best);
        }
        self.prev_row = row;
    }
}

// ---------------------------------------------------------------------------------------------
// Begrenzungsrahmen
// ---------------------------------------------------------------------------------------------

/// Genauer Rahmen: Ecken, Extremstellen der Kanten je Achse und innere Extremstellen der Flächen.
fn bounding_box(
    solid: &Solid,
    geoms: &[FaceGeom],
    parallel: bool,
    cancel: Cancel,
) -> Result<(DVec3, DVec3), MassError> {
    let mut pts: Vec<DVec3> = solid.vertices.iter().map(|(_, v)| v.point).collect();
    // Kanten und Flächen ggf. parallel (Minimum und Maximum hängen nicht an der Reihenfolge).
    let edges: Vec<&Edge> = solid.edges.iter().map(|(_, e)| e).collect();
    let edge_points: Vec<Vec<DVec3>> = map_items(&edges, parallel, |e| {
        let mut pts = vec![e.curve.point(e.t0), e.curve.point(e.t1)];
        for axis in 0..3 {
            for t in curve_extrema(&e.curve, e.t0.min(e.t1), e.t0.max(e.t1), axis) {
                pts.push(e.curve.point(t));
            }
        }
        pts
    });
    pts.extend(edge_points.into_iter().flatten());
    for chunk in geoms.chunks(batch()) {
        if cancel() {
            return Err(MassError::Cancelled);
        }
        let points: Vec<Vec<DVec3>> = map_items(chunk, parallel, face_extrema);
        pts.extend(points.into_iter().flatten());
    }
    let (lo, hi) = bounds(pts.into_iter());
    if lo.x > hi.x {
        return Err(MassError::NotSolid);
    }
    Ok((lo, hi))
}

/// Parameter in `[lo, hi]`, an denen die Koordinate `axis` der Kurve extrem ist.
fn curve_extrema(curve: &Curve, lo: f64, hi: f64, axis: usize) -> Vec<f64> {
    // t* + kπ im Bereich
    let periodic = |t0: f64| -> Vec<f64> {
        let k0 = ((lo - t0) / PI).ceil() as i64;
        let k1 = ((hi - t0) / PI).floor() as i64;
        (k0..=k1.min(k0 + 64)).map(|k| t0 + PI * k as f64).collect()
    };
    match curve {
        Curve::Line { .. } => Vec::new(),
        Curve::Circle { frame, .. } => {
            let (a, b) = (frame.x[axis], frame.y[axis]);
            if a == 0.0 && b == 0.0 {
                Vec::new()
            } else {
                periodic(b.atan2(a))
            }
        }
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => {
            let (a, b) = (major * frame.x[axis], minor * frame.y[axis]);
            if a == 0.0 && b == 0.0 {
                Vec::new()
            } else {
                periodic(b.atan2(a))
            }
        }
        Curve::Nurbs(c) => {
            // Nullstellen der Ableitung: dicht je Knotenabschnitt abtasten, Vorzeichenwechsel
            // per Intervallhalbierung schärfen.
            let mut cuts = vec![lo];
            cuts.extend(
                c.knots()
                    .knots()
                    .iter()
                    .copied()
                    .filter(|k| *k > lo && *k < hi),
            );
            cuts.push(hi);
            cuts.dedup();
            let g = |t: f64| curve.tangent(t)[axis];
            let mut out = Vec::new();
            for w in cuts.windows(2) {
                let m = 16;
                let mut prev_t = w[0];
                let mut prev = g(prev_t);
                for k in 1..=m {
                    let t = w[0] + (w[1] - w[0]) * k as f64 / m as f64;
                    let y = g(t);
                    if prev == 0.0 {
                        out.push(prev_t);
                    } else if prev * y < 0.0 {
                        out.push(bisect(&g, prev_t, t, prev));
                    }
                    prev_t = t;
                    prev = y;
                }
            }
            out
        }
    }
}

/// Nullstelle von `g` in `[a, b]` bei Vorzeichenwechsel (`ga = g(a)`).
fn bisect(g: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64, mut ga: f64) -> f64 {
    for _ in 0..200 {
        let m = 0.5 * (a + b);
        if m <= a || m >= b {
            break;
        }
        let gm = g(m);
        if gm == 0.0 {
            return m;
        }
        if (gm < 0.0) == (ga < 0.0) {
            a = m;
            ga = gm;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

/// Innere Extremstellen der Fläche (Normale parallel zu einer Achse) und Polpunkte, soweit sie
/// im beschnittenen Gebiet liegen. Zylinder und Kegel haben keine eigenen: Ihre Extreme liegen auf
/// Mantellinien und damit am Rand.
fn face_extrema(g: &FaceGeom) -> Vec<DVec3> {
    let freeform = matches!(g.surface, Surface::Nurbs(_));
    let polys: Vec<Vec<(DVec2, Option<usize>)>> = g
        .loops
        .iter()
        .map(|lp| {
            let pts = loop_samples(lp, 0, freeform);
            points_to_uv_indexed(&g.surface, g.same_sense, &pts)
        })
        .collect();
    let mut out: Vec<DVec3> = polys
        .iter()
        .flatten()
        .filter(|(_, i)| i.is_none())
        .map(|(p, _)| g.surface.point(p.x, p.y))
        .collect();
    let mut rings: Vec<Vec<DVec2>> = polys
        .iter()
        .map(|l| l.iter().map(|(p, _)| *p).collect())
        .collect();
    // Ohne Platz für ein Loch ist der Rand widersprüchlich; die Punkte bleiben dann nur Näherung.
    align_holes(&g.surface, &mut rings);
    let inside = |u: f64, v: f64| inside_domain(&g.surface, &rings, DVec2::new(u, v));
    match &g.surface {
        Surface::Sphere { frame, .. } | Surface::Torus { frame, .. } => {
            // Normale radial(u)·cos v + z·sin v = ±eᵢ
            for axis in 0..3 {
                let e = DVec3::AXES[axis];
                let (ex, ey, ez) = (e.dot(frame.x), e.dot(frame.y), e.dot(frame.z));
                let us = ey.atan2(ex);
                let vs = ez.atan2(ex.hypot(ey));
                let mut cands = vec![(us, vs), (us + PI, -vs)];
                if matches!(g.surface, Surface::Torus { .. }) {
                    cands.push((us, vs + PI));
                    cands.push((us + PI, PI - vs));
                }
                for (u, v) in cands {
                    if inside(u, v) {
                        out.push(g.surface.point(u, v));
                    }
                }
            }
        }
        Surface::Nurbs(d) => out.extend(freeform_extrema(d, &rings, &inside)),
        _ => {}
    }
    out
}

/// Liegt `q` (bis auf Perioden) im Gebiet der Randpolygone?
fn inside_domain(surface: &Surface, rings: &[Vec<DVec2>], q: DVec2) -> bool {
    let pu = surface.u_period();
    let pv = surface.v_period();
    let shifts = |p: Option<f64>| -> Vec<f64> {
        match p {
            Some(p) => (-3..=3).map(|k| k as f64 * p).collect(),
            None => vec![0.0],
        }
    };
    for su in shifts(pu) {
        for sv in shifts(pv) {
            let p = q + DVec2::new(su, sv);
            let w: i32 = rings
                .iter()
                .filter(|r| r.len() >= 3)
                .map(|r| winding(r, p))
                .sum();
            if w != 0 {
                return true;
            }
        }
    }
    false
}

/// Extremstellen einer Freiformfläche: Raster über das Gebiet, von den besten Rasterpunkten je
/// Achse und Richtung Newton auf `∇(±pᵢ) = 0`.
fn freeform_extrema(
    d: &NurbsSurfaceData,
    rings: &[Vec<DVec2>],
    inside: &dyn Fn(f64, f64) -> bool,
) -> Vec<DVec3> {
    let (lo, hi) = rings.iter().flatten().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(l, h), p| (l.min(*p), h.max(*p)),
    );
    if lo.x >= hi.x || lo.y >= hi.y || !(lo.is_finite() && hi.is_finite()) {
        return Vec::new();
    }
    let grid = 24;
    let mut pts: Vec<(DVec2, DVec3)> = Vec::new();
    for i in 0..=grid {
        for j in 0..=grid {
            let q = lo + (hi - lo) * DVec2::new(i as f64, j as f64) / grid as f64;
            if inside(q.x, q.y) {
                pts.push((q, d.point(q.x, q.y)));
            }
        }
    }
    let mut out: Vec<DVec3> = Vec::new();
    for axis in 0..3 {
        for sign in [1.0, -1.0] {
            let Some(&(start, p0)) = pts
                .iter()
                .max_by(|a, b| (sign * a.1[axis]).total_cmp(&(sign * b.1[axis])))
            else {
                continue;
            };
            out.push(p0);
            let mut q = start;
            for _ in 0..30 {
                let (u, v) = d.wrap(q.x, q.y);
                let s = d.surface().derivs(u, v, 2);
                let gu = sign * s[1][0][axis];
                let gv = sign * s[0][1][axis];
                let (huu, huv, hvv) = (
                    sign * s[2][0][axis],
                    sign * s[1][1][axis],
                    sign * s[0][2][axis],
                );
                let det = huu * hvv - huv * huv;
                // Nur bei einem echten Maximum (negativ definit) weiter
                if det <= 0.0 || huu >= 0.0 || !det.is_finite() {
                    break;
                }
                let step = DVec2::new(-(hvv * gu - huv * gv) / det, -(huu * gv - huv * gu) / det);
                q += step;
                if !step.is_finite() || step.length() <= 1e-15 * (1.0 + q.length()) {
                    break;
                }
            }
            if q.is_finite() && inside(q.x, q.y) {
                out.push(d.point(q.x, q.y));
            }
        }
    }
    out
}

/// Eigenwerte (aufsteigend) und Eigenvektoren einer symmetrischen 3 × 3-Matrix (Jacobi).
fn eigen_symmetric(m: DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut a = [[0.0f64; 3]; 3];
    for (r, row) in a.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() {
            *x = 0.5 * (m.col(c)[r] + m.col(r)[c]);
        }
    }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..64 {
        let off = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        let diag = a[0][0] * a[0][0] + a[1][1] * a[1][1] + a[2][2] * a[2][2];
        if off <= 1e-36 * diag || off == 0.0 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (kp, kq) = (row[p], row[q]);
                row[p] = c * kp - s * kq;
                row[q] = s * kp + c * kq;
            }
            let (rp, rq) = (a[p], a[q]);
            for k in 0..3 {
                a[p][k] = c * rp[k] - s * rq[k];
                a[q][k] = s * rp[k] + c * rq[k];
            }
            for row in v.iter_mut() {
                let (kp, kq) = (row[p], row[q]);
                row[p] = c * kp - s * kq;
                row[q] = s * kp + c * kq;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j]));
    let values = idx.map(|i| a[i][i]);
    let vectors = idx.map(|i| {
        let e = DVec3::new(v[0][i], v[1][i], v[2][i]).normalize_or_zero();
        let big = (0..3)
            .max_by(|x, y| e[*x].abs().total_cmp(&e[*y].abs()))
            .unwrap_or(0);
        if e[big] < 0.0 { -e } else { e }
    });
    (values, vectors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::boolean::BoolOp;
    use planora_kernel::primitives::{make_box, make_cylinder};
    use planora_kernel::{AnalyticKernel, Kernel};
    use planora_math::{DMat4, Tolerance};

    fn never() -> bool {
        false
    }

    /// Zylinder r 10, oben schräg (30°) abgeschnitten: Der Rand des Mantels ist im
    /// Parameterraum gekrümmt, die Stufen sind nicht von Anfang an genau.
    fn slanted_cylinder() -> Solid {
        let tol = Tolerance::default();
        let k = AnalyticKernel::default();
        let c = make_cylinder(10.0, 60.0, &tol).unwrap();
        let b = make_box(DVec3::splat(400.0), &tol).unwrap();
        let place = DMat4::from_translation(DVec3::new(0.0, 0.0, 15.0))
            * DMat4::from_rotation_y(30f64.to_radians())
            * DMat4::from_translation(DVec3::new(-200.0, -200.0, 0.0));
        let b = k.transform(&b, &place).unwrap();
        k.boolean(&c, &b, BoolOp::Difference).unwrap()
    }

    /// Ein Durchlauf wie in `mass_properties`, Momentenbudget mit der Diagonale `diag`.
    fn pass_with_diag(solid: &Solid, tol: f64, diag: Option<f64>) -> (Run, u64) {
        let geoms: Vec<FaceGeom> = solid
            .faces
            .iter()
            .map(|(id, _)| face_geom(solid, id))
            .collect();
        let bbox = bounding_box(solid, &geoms, true, &never).unwrap();
        let len = 0.5 * (bbox.1 - bbox.0).length();
        let ctx = Ctx {
            o: 0.5 * (bbox.0 + bbox.1),
            diag: diag.unwrap_or(2.0 * len),
            floor: DEGREE.map(|d| 1e-15 * len.powi(d)),
            weight: DEGREE.map(|d| len.powi(d - 2)),
            rel: (0.1 * tol).clamp(1e-12, 1e-6),
            limit: Flag::default(),
            parallel: true,
        };
        let planes: Vec<Option<[f64; N]>> = geoms
            .iter()
            .map(|g| match &g.surface {
                Surface::Plane { frame } => Some(plane_face(g, frame, &ctx)),
                _ => None,
            })
            .collect();
        let before = counters().1;
        let run = integrate_body(&geoms, &planes, &ctx, tol, &never).unwrap();
        (run, counters().1 - before)
    }

    /// P1-35: `integrate_body` hält die ersten Momente am Budget `share · V · Diagonale`. Mit der
    /// echten Diagonale endet der Mantel auf der ersten Prüfstufe; ist das Momentenbudget (fast)
    /// null, verfeinert er bis zur letzten Stufe und meldet „nicht erreicht“, obwohl Volumen,
    /// zweite Momente und Fläche längst unter ihrem Budget liegen.
    #[test]
    fn first_moments_drive_the_refinement() {
        let s = slanted_cylinder();
        let tol = 1e-3;
        let (run, levels) = pass_with_diag(&s, tol, None);
        assert!(run.reached);
        let (tight, more) = pass_with_diag(&s, tol, Some(1e-300));
        assert!(
            !tight.reached && more > levels,
            "moment budget must drive refinement: {levels} vs {more} levels, reached {}",
            tight.reached
        );
        // Volumen bleibt gleich genau (der Unterschied liegt nur an den weiteren Stufen).
        let v = PI * 100.0 * 15.0;
        assert!((run.total[VOL] - v).abs() <= 1e-9 * v);
        assert!((tight.total[VOL] - v).abs() <= 1e-9 * v);
    }

    /// P1-35: Ein Fehler nur in einem ersten Moment (Volumen, zweite Momente und Fläche genau)
    /// reicht, um weiter zu verfeinern.
    #[test]
    fn budget_checks_first_moments() {
        let budget = Budget {
            vol: 1e-6,
            mom: 1e-5,
            sec: 1e-4,
            area: 1e-6,
        };
        let mut d = [0.0; N];
        assert!(budget.covers(&d));
        for i in 0..3 {
            d[MOM + i] = 2e-5;
            assert!(
                !budget.covers(&d),
                "moment {i} over budget must not converge"
            );
            d[MOM + i] = -0.5e-5;
            assert!(budget.covers(&d), "moment {i} within budget");
        }
    }
}
