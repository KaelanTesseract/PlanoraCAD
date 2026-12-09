//! Isokurven einer Körperfläche für die Analyse „Isokurven“ (10h): `N` Linien je Richtung,
//! gleichmäßig über den Parameterbereich der Fläche verteilt und an der echten Berandung
//! (samt Löchern) beschnitten. Die Rechnung wertet die exakte Kernfläche aus; das Beschneiden
//! übernimmt [`IsoLine::spans`](crate::isoparametric) wie bei der isoparametrischen Kurve.

use crate::isoparametric::{FULL_TURN, IsoDirection, IsoLine, IsoRange, aligned_polys, range_of};
use crate::surface_project::ProjectError;
use planora_kernel::boolean::{FaceGeom, face_geom, face_polys};
use planora_kernel::topology::Face;
use planora_kernel::{Id, Solid, Surface, UvRect};
use planora_math::{DVec3, Tolerance};
use planora_sketch::comb::CombPiece;

/// Größte Abweichung der Polylinie von der Fläche (Pfeilhöhe) in mm.
const ISO_SAG_MM: f64 = 0.01;
/// Höchstzahl der Punkte eines Stücks.
const ISO_MAX_POINTS: usize = 4096;
/// Gleichmäßige Schritte je Abschnitt vor dem Verfeinern.
const ISO_BASE_STEPS: usize = 64;

/// Welche Richtungen gezeichnet werden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IsoUv {
    #[default]
    Both,
    U,
    V,
}

/// Einstellungen der Isokurven einer Fläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IsoParams {
    pub uv: IsoUv,
    /// Linien je Richtung.
    pub count: u8,
    /// Zähne je Stück für den Kamm; `None`: automatisch.
    pub density: Option<u32>,
}

/// Ein zusammenhängendes Stück einer Isokurve.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoPiece {
    pub dir: IsoDirection,
    pub points: Vec<DVec3>,
    /// Voller Umlauf ohne Schnitt; der erste Punkt wird nicht wiederholt.
    pub closed: bool,
    /// Kamm des Stücks (wird später gefüllt).
    pub comb: Option<CombPiece>,
}

/// Alle Isokurven einer Fläche.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceIso {
    pub pieces: Vec<IsoPiece>,
}

/// Fehler der Rechnung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IsoError {
    Cancelled,
    Failed(String),
}

/// Anteile am Parameterbereich: offen `i/(n+1)` für `i = 1…n`, geschlossen `i/n` für
/// `i = 0…n−1` (die Naht zählt einmal).
pub fn iso_fractions(n: u8, closed: bool) -> Vec<f64> {
    let n = n as usize;
    if closed {
        (0..n).map(|i| i as f64 / n as f64).collect()
    } else {
        (1..=n).map(|i| i as f64 / (n + 1) as f64).collect()
    }
}

/// Schneidet die Spanne `(lo, hi)` mit `(a, b)`; bleibt nichts übrig, gilt `(lo, hi)`.
fn clip(span: (f64, f64), patch: (f64, f64)) -> (f64, f64) {
    let (lo, hi) = (span.0.max(patch.0), span.1.min(patch.1));
    if hi > lo { (lo, hi) } else { span }
}

/// Linienbereich: Hülle der Randschleifen, geschnitten mit dem Flächenbereich `patch`. Eine
/// Richtung, deren Hülle die volle Periode deckt, bleibt unverändert (voller Umlauf ab der Naht).
fn line_range(geom: &FaceGeom, hull: IsoRange, patch: Option<UvRect>) -> IsoRange {
    let Some(p) = patch else { return hull };
    let one = |span: (f64, f64), period: Option<f64>, patch: (f64, f64)| match period {
        Some(t) if span.1 - span.0 >= t * FULL_TURN => span,
        _ => clip(span, patch),
    };
    IsoRange {
        u: one(hull.u, geom.surface.u_period(), (p.u0, p.u1)),
        v: one(hull.v, geom.surface.v_period(), (p.v0, p.v1)),
    }
}

/// Isokurven der Fläche `face` von `solid`. `cancel` wird zu Beginn und während des
/// Beschneidens geprüft.
pub fn face_isocurves(
    solid: &Solid,
    face: Id<Face>,
    params: IsoParams,
    tol: &Tolerance,
    cancel: &dyn Fn() -> bool,
) -> Result<FaceIso, IsoError> {
    if cancel() {
        return Err(IsoError::Cancelled);
    }
    let f = solid
        .faces
        .get(face)
        .ok_or_else(|| IsoError::Failed("face not found".into()))?;
    let geom = face_geom(solid, face);
    let polys = aligned_polys(&geom, face_polys(&geom));
    let range = line_range(&geom, range_of(&geom, &polys), f.patch);
    let dirs: &[IsoDirection] = match params.uv {
        IsoUv::Both => &[IsoDirection::U, IsoDirection::V],
        IsoUv::U => &[IsoDirection::U],
        IsoUv::V => &[IsoDirection::V],
    };
    let mut pieces = Vec::new();
    for &dir in dirs {
        let (fixed, fixed_period) = match dir {
            IsoDirection::U => (range.u, geom.surface.u_period()),
            IsoDirection::V => (range.v, geom.surface.v_period()),
        };
        let closed = fixed_period.is_some_and(|t| fixed.1 - fixed.0 >= t * FULL_TURN);
        for value in iso_fractions(params.count, closed) {
            let line = IsoLine::new(&geom, dir, range, value);
            let spans = line.spans(&polys, tol, cancel).map_err(|e| match e {
                ProjectError::TooSlow => IsoError::Cancelled,
                other => IsoError::Failed(format!("{other:?}")),
            })?;
            for (t0, t1) in spans {
                pieces.push(sample_span(&geom.surface, &line, dir, (t0, t1))?);
            }
        }
    }
    Ok(FaceIso { pieces })
}

/// Polylinie einer Spanne: gleichmäßig, dann wird jedes Segment halbiert, solange die
/// Flächenmitte mehr als [`ISO_SAG_MM`] von der Sehnenmitte abweicht.
fn sample_span(
    surface: &Surface,
    line: &IsoLine<'_>,
    dir: IsoDirection,
    (t0, t1): (f64, f64),
) -> Result<IsoPiece, IsoError> {
    let at = |t: f64| {
        let (u, v) = line.uv(t);
        surface.point(u, v)
    };
    // (Parameter, Punkt, Segment ab hier fertig)
    let mut pts: Vec<(f64, DVec3, bool)> = (0..=ISO_BASE_STEPS)
        .map(|i| {
            let t = t0 + (t1 - t0) * i as f64 / ISO_BASE_STEPS as f64;
            (t, at(t), false)
        })
        .collect();
    if pts.iter().any(|p| !p.1.is_finite()) {
        return Err(IsoError::Failed("non-finite isocurve point".into()));
    }
    loop {
        let mut next = Vec::with_capacity(pts.len() * 2);
        let mut room = ISO_MAX_POINTS.saturating_sub(pts.len());
        let mut changed = false;
        for (i, &(t, p, done)) in pts.iter().enumerate() {
            next.push((t, p, done));
            let Some(&(tb, pb, _)) = pts.get(i + 1) else {
                break;
            };
            if done {
                continue;
            }
            let tm = 0.5 * (t + tb);
            let pm = at(tm);
            if !pm.is_finite() {
                return Err(IsoError::Failed("non-finite isocurve point".into()));
            }
            if pm.distance(0.5 * (p + pb)) > ISO_SAG_MM && room > 0 {
                room -= 1;
                changed = true;
                // Die erste Hälfte wird im nächsten Durchgang erneut geprüft.
                let last = next.len() - 1;
                next[last].2 = false;
                next.push((tm, pm, false));
            } else {
                let last = next.len() - 1;
                next[last].2 = true;
            }
        }
        pts = next;
        if !changed {
            break;
        }
    }
    let closed = line.run_period.is_some_and(|t| t1 - t0 >= t * FULL_TURN);
    let mut points: Vec<DVec3> = pts.into_iter().map(|p| p.1).collect();
    if closed {
        points.pop();
    }
    Ok(IsoPiece {
        dir,
        points,
        closed,
        comb: None,
    })
}
