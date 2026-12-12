//! Isokurven einer Körperfläche für die Analyse „Isokurven“ (10h): `N` Linien je Richtung,
//! gleichmäßig über den Parameterbereich der Fläche verteilt und an der echten Berandung
//! (samt Löchern) beschnitten. Die Rechnung wertet die exakte Kernfläche aus; das Beschneiden
//! übernimmt [`IsoLine::spans`](crate::isoparametric) wie bei der isoparametrischen Kurve.

use crate::edge_comb::{Jet, comb_piece};
use crate::isoparametric::{FULL_TURN, IsoDirection, IsoLine, IsoRange, aligned_polys, range_of};
use crate::surface_project::ProjectError;
use planora_kernel::boolean::{FaceGeom, face_geom, face_polys};
use planora_kernel::curvature::torus_on_axis;
use planora_kernel::topology::Face;
use planora_kernel::{Id, Solid, Surface, UvRect};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::comb::CombPiece;

/// Kleinste Pfeilhöhe der Polylinie (Abweichung von der Fläche) in mm.
const ISO_SAG_MM: f64 = 0.01;
/// Pfeilhöhe als Anteil der Flächendiagonale: Bei großen Flächen gilt sie statt [`ISO_SAG_MM`],
/// damit nicht Millionen Punkte entstehen.
const ISO_SAG_REL: f64 = 1e-4;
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
    /// Kammstellen je Stück; `None`: kein Kamm.
    pub density: Option<u32>,
}

/// Ein zusammenhängendes Stück einer Isokurve.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoPiece {
    pub dir: IsoDirection,
    pub points: Vec<DVec3>,
    /// Voller Umlauf ohne Schnitt; der erste Punkt wird nicht wiederholt.
    pub closed: bool,
    /// Kamm des Stücks, wenn [`IsoParams::density`] gesetzt ist.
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
    let sag = sag_of(&geom.surface, range);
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
                pieces.push(sample_span(
                    &geom.surface,
                    &line,
                    dir,
                    (t0, t1),
                    params.density,
                    sag,
                )?);
            }
        }
    }
    Ok(FaceIso { pieces })
}

/// Zulässige Pfeilhöhe einer Fläche: `max(ISO_SAG_MM, ISO_SAG_REL · Diagonale)`, die Diagonale
/// aus einem Raster von Flächenpunkten über den Linienbereich `range`.
fn sag_of(surface: &Surface, range: IsoRange) -> f64 {
    const GRID: usize = 4;
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for i in 0..=GRID {
        for j in 0..=GRID {
            let u = range.u.0 + (range.u.1 - range.u.0) * i as f64 / GRID as f64;
            let v = range.v.0 + (range.v.1 - range.v.0) * j as f64 / GRID as f64;
            let p = surface.point(u, v);
            if p.is_finite() {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    let diagonal = (hi - lo).length();
    // Eine unbrauchbare Diagonale (NaN, unendlich) lässt die feste Pfeilhöhe gelten.
    if diagonal.is_finite() {
        ISO_SAG_MM.max(ISO_SAG_REL * diagonal)
    } else {
        ISO_SAG_MM
    }
}

/// Polylinie einer Spanne: gleichmäßig, dann wird jedes Segment halbiert, solange die
/// Flächenmitte mehr als `sag` von der Sehnenmitte abweicht. Mit `density` kommt der
/// Kamm dazu: Bogenlänge aus der Polylinie, Ableitungen analytisch ([`iso_jet`]).
fn sample_span(
    surface: &Surface,
    line: &IsoLine<'_>,
    dir: IsoDirection,
    (t0, t1): (f64, f64),
    density: Option<u32>,
    sag: f64,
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
            if pm.distance(0.5 * (p + pb)) > sag && room > 0 {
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
    let comb = density.and_then(|n| {
        // Bogenlängentabelle über alle Punkte; beim vollen Umlauf schließt der letzte die Runde.
        let mut s = 0.0;
        let table: Vec<(f64, f64)> = pts
            .iter()
            .enumerate()
            .map(|(i, &(t, p, _))| {
                if i > 0 {
                    s += p.distance(pts[i - 1].1);
                }
                (t, s)
            })
            .collect();
        comb_piece(&table, closed, n, |t| iso_jet(surface, dir, line.uv(t)))
    });
    let mut points: Vec<DVec3> = pts.into_iter().map(|p| p.1).collect();
    if closed {
        points.pop();
    }
    Ok(IsoPiece {
        dir,
        points,
        closed,
        comb,
    })
}

/// Einheitsvektor `cos u · x + sin u · y`.
fn radial(frame: &Frame, u: f64) -> DVec3 {
    frame.x * u.cos() + frame.y * u.sin()
}

/// Ableitung von [`radial`] nach `u`: `−sin u · x + cos u · y`.
fn around(frame: &Frame, u: f64) -> DVec3 {
    frame.y * u.cos() - frame.x * u.sin()
}

/// Ort, erste und zweite Ableitung der Isokurve durch `(u, v)` nach ihrem Laufparameter
/// (U-Isokurve: nach `v`, V-Isokurve: nach `u`), analytisch statt mit Differenzen: so bleiben
/// gerade Linien (Ebene, Mantellinie) auch gedreht und weit vom Ursprung exakt gerade
/// (Regel F2).
fn iso_jet(surface: &Surface, dir: IsoDirection, (u, v): (f64, f64)) -> Jet {
    // (P, S_u, S_v, S_uu, S_vv)
    let (p, su, sv, suu, svv) = match surface {
        Surface::Plane { frame } => (
            surface.point(u, v),
            frame.x,
            frame.y,
            DVec3::ZERO,
            DVec3::ZERO,
        ),
        Surface::Cylinder { frame, radius } => (
            surface.point(u, v),
            around(frame, u) * *radius,
            frame.z,
            -radial(frame, u) * *radius,
            DVec3::ZERO,
        ),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let rho = radius + slope * v;
            (
                surface.point(u, v),
                around(frame, u) * rho,
                radial(frame, u) * *slope + frame.z,
                -radial(frame, u) * rho,
                DVec3::ZERO,
            )
        }
        Surface::Sphere { frame, radius } => {
            let (r, (sin, cos)) = (radial(frame, u), v.sin_cos());
            (
                surface.point(u, v),
                around(frame, u) * (radius * cos),
                (frame.z * cos - r * sin) * *radius,
                -r * (radius * cos),
                -(r * cos + frame.z * sin) * *radius,
            )
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let (r, (sin, cos)) = (radial(frame, u), v.sin_cos());
            let w = major + minor * cos;
            // Spindeltorus auf der Achse: entartet, die Kammstelle entfällt (nicht endliche
            // Tangente, siehe `comb_piece`).
            let su = if torus_on_axis(*major, *minor, v) {
                DVec3::NAN
            } else {
                around(frame, u) * w
            };
            (
                surface.point(u, v),
                su,
                (frame.z * cos - r * sin) * *minor,
                -r * w,
                -(r * cos + frame.z * sin) * *minor,
            )
        }
        Surface::Nurbs(d) => {
            let (u, v) = d.wrap(u, v);
            let s = d.surface().derivs(u, v, 2);
            (s[0][0], s[1][0], s[0][1], s[2][0], s[0][2])
        }
    };
    match dir {
        IsoDirection::U => (p, sv, svv),
        IsoDirection::V => (p, su, suu),
    }
}
