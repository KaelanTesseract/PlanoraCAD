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
use planora_math::quadrature::gauss_legendre;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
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
/// Gauß-Legendre-Punkte je Polyliniensegment für die Bogenlänge.
const ISO_ARC_POINTS: usize = 5;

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

/// Schneidet die Spanne `(lo, hi)` mit `(a, b)`; `None`, wenn nichts übrig bleibt.
fn clip(span: (f64, f64), patch: (f64, f64)) -> Option<(f64, f64)> {
    let (lo, hi) = (span.0.max(patch.0), span.1.min(patch.1));
    (hi > lo).then_some((lo, hi))
}

/// Linienbereich: Hülle der Randschleifen, geschnitten mit dem Flächenbereich `patch`. Eine
/// Richtung, deren Hülle die volle Periode deckt, bleibt unverändert (voller Umlauf ab der Naht).
/// `None`, wenn der Schnitt in einer Richtung leer ist: Dann gibt es keine Linie.
fn line_range(geom: &FaceGeom, hull: IsoRange, patch: Option<UvRect>) -> Option<IsoRange> {
    let Some(p) = patch else { return Some(hull) };
    let one = |span: (f64, f64), period: Option<f64>, patch: (f64, f64)| match period {
        Some(t) if span.1 - span.0 >= t * FULL_TURN => Some(span),
        _ => clip(span, patch),
    };
    Some(IsoRange {
        u: one(hull.u, geom.surface.u_period(), (p.u0, p.u1))?,
        v: one(hull.v, geom.surface.v_period(), (p.v0, p.v1))?,
    })
}

/// Fensterumrisse einer Fläche: ihre Geometrie samt den Randschleifen als Polygone im
/// Parameterraum ([`face_polys`], an der Naht ausgerichtet), dazu Linienbereich und Pfeilhöhe.
/// Teuer bei vielen Kanten, daher einmal je Fläche und Stand der Körper gebaut und für alle
/// Einstellungen ([`IsoParams`]) wiederverwendet.
#[derive(Clone, Debug)]
pub struct FaceOutline {
    pub geom: FaceGeom,
    pub polys: Vec<Vec<DVec2>>,
    /// Linienbereich; `None`: leerer Schnitt mit dem Flächenbereich.
    range: Option<IsoRange>,
    /// Zulässige Pfeilhöhe ([`sag_of`]).
    sag: f64,
}

/// Die Fensterumrisse der Fläche `face` von `solid`.
pub fn face_outline(solid: &Solid, face: Id<Face>) -> Result<FaceOutline, IsoError> {
    let f = solid
        .faces
        .get(face)
        .ok_or_else(|| IsoError::Failed("face not found".into()))?;
    let geom = face_geom(solid, face);
    let polys = aligned_polys(&geom, face_polys(&geom));
    let range = line_range(&geom, range_of(&geom, &polys), f.patch);
    let sag = range.map_or(ISO_SAG_MM, |r| sag_of(&geom.surface, r));
    Ok(FaceOutline {
        geom,
        polys,
        range,
        sag,
    })
}

impl FaceOutline {
    /// Linienbereich der Fläche; `None`, wenn der Flächenbereich die Hülle nicht schneidet.
    pub fn range(&self) -> Option<IsoRange> {
        self.range
    }

    /// Die Linie `dir` beim Anteil `value` (`None` ohne Linienbereich).
    fn line(&self, dir: IsoDirection, value: f64) -> Option<IsoLine<'_>> {
        Some(IsoLine::new(&self.geom, dir, self.range?, value))
    }

    /// `(u, v)` der Linie `dir` beim Anteil `value` und Laufparameter `t`; ohne Linienbereich
    /// `(NaN, NaN)`.
    pub fn line_uv(&self, dir: IsoDirection, value: f64, t: f64) -> (f64, f64) {
        self.line(dir, value)
            .map_or((f64::NAN, f64::NAN), |l| l.uv(t))
    }

    /// Abschnitte `(t0, t1)` der Linie `dir` beim Anteil `value` innerhalb der Fläche, in
    /// Laufrichtung; leer ohne Linienbereich.
    pub fn line_spans(
        &self,
        dir: IsoDirection,
        value: f64,
        tol: &Tolerance,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<(f64, f64)>, IsoError> {
        let Some(line) = self.line(dir, value) else {
            return Ok(Vec::new());
        };
        line.spans(&self.polys, tol, cancel).map_err(|e| match e {
            ProjectError::TooSlow => IsoError::Cancelled,
            other => IsoError::Failed(format!("{other:?}")),
        })
    }

    /// Polylinie (samt Kamm bei `density`) des Abschnitts `span` der Linie `dir` beim Anteil
    /// `value`; `cancel` wird je Verfeinerungsschritt geprüft.
    pub fn sample_line(
        &self,
        dir: IsoDirection,
        value: f64,
        span: (f64, f64),
        density: Option<u32>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<IsoPiece, IsoError> {
        let line = self
            .line(dir, value)
            .ok_or_else(|| IsoError::Failed("empty isocurve range".into()))?;
        sample_span(
            &self.geom.surface,
            &line,
            dir,
            span,
            density,
            self.sag,
            cancel,
        )
    }

    /// Alle Isokurven der Fläche für `params`. `cancel` wird während des Beschneidens und je
    /// Verfeinerungsschritt der Polylinien geprüft.
    pub fn isocurves(
        &self,
        params: IsoParams,
        tol: &Tolerance,
        cancel: &dyn Fn() -> bool,
    ) -> Result<FaceIso, IsoError> {
        if cancel() {
            return Err(IsoError::Cancelled);
        }
        let Some(range) = self.range else {
            return Ok(FaceIso::default());
        };
        let dirs: &[IsoDirection] = match params.uv {
            IsoUv::Both => &[IsoDirection::U, IsoDirection::V],
            IsoUv::U => &[IsoDirection::U],
            IsoUv::V => &[IsoDirection::V],
        };
        let surface = &self.geom.surface;
        let mut pieces = Vec::new();
        for &dir in dirs {
            let (fixed, fixed_period) = match dir {
                IsoDirection::U => (range.u, surface.u_period()),
                IsoDirection::V => (range.v, surface.v_period()),
            };
            let closed = fixed_period.is_some_and(|t| fixed.1 - fixed.0 >= t * FULL_TURN);
            for value in iso_fractions(params.count, closed) {
                for span in self.line_spans(dir, value, tol, cancel)? {
                    pieces.push(self.sample_line(dir, value, span, params.density, cancel)?);
                }
            }
        }
        Ok(FaceIso { pieces })
    }
}

/// Isokurven der Fläche `face` von `solid` (baut die Fensterumrisse dafür neu; mit gemerkten
/// Umrissen [`FaceOutline::isocurves`]). `cancel` wird zu Beginn, während des Beschneidens und
/// beim Abtasten geprüft.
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
    face_outline(solid, face)?.isocurves(params, tol, cancel)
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

/// Abweichung der Sehne `(t, p)–(tb, pb)` von der Fläche: größter Abstand der Linienpunkte bei
/// 1/4, 1/2 und 3/4 der Sehne von den Sehnenpunkten. Die Mitte allein übersähe eine S-förmige
/// Welle, die dort die Sehne kreuzt. `None` bei nicht endlichen Punkten.
fn chord_sag(
    at: &dyn Fn(f64) -> DVec3,
    (t, p): (f64, DVec3),
    (tb, pb): (f64, DVec3),
) -> Option<f64> {
    let mut worst: f64 = 0.0;
    for q in [0.25, 0.5, 0.75] {
        let on = at(t + (tb - t) * q);
        if !on.is_finite() {
            return None;
        }
        worst = worst.max(on.distance(p.lerp(pb, q)));
    }
    Some(worst)
}

/// Polylinie einer Spanne: gleichmäßig, dann wird jedes Segment halbiert, solange die Fläche
/// mehr als `sag` von der Sehne abweicht ([`chord_sag`]). Mit `density` kommt der Kamm dazu:
/// Bogenlänge per Gauß-Legendre über `|C'|` je Segment, Ableitungen analytisch ([`iso_jet`]).
/// `cancel` wird vor jedem Verfeinerungsschritt geprüft.
fn sample_span(
    surface: &Surface,
    line: &IsoLine<'_>,
    dir: IsoDirection,
    (t0, t1): (f64, f64),
    density: Option<u32>,
    sag: f64,
    cancel: &dyn Fn() -> bool,
) -> Result<IsoPiece, IsoError> {
    let at = |t: f64| {
        let (u, v) = line.uv(t);
        surface.point(u, v)
    };
    let non_finite = || IsoError::Failed("non-finite isocurve point".into());
    // (Parameter, Punkt, Segment ab hier fertig)
    let mut pts: Vec<(f64, DVec3, bool)> = (0..=ISO_BASE_STEPS)
        .map(|i| {
            let t = t0 + (t1 - t0) * i as f64 / ISO_BASE_STEPS as f64;
            (t, at(t), false)
        })
        .collect();
    if pts.iter().any(|p| !p.1.is_finite()) {
        return Err(non_finite());
    }
    loop {
        if cancel() {
            return Err(IsoError::Cancelled);
        }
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
            let off = chord_sag(&at, (t, p), (tb, pb)).ok_or_else(non_finite)?;
            if off > sag && room > 0 {
                room -= 1;
                changed = true;
                // Die erste Hälfte wird im nächsten Durchgang erneut geprüft.
                let last = next.len() - 1;
                next[last].2 = false;
                let tm = 0.5 * (t + tb);
                next.push((tm, at(tm), false));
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
    let comb = match density {
        Some(n) => {
            // Bogenlängentabelle über alle Punkte (beim vollen Umlauf schließt der letzte die
            // Runde): je Segment Gauß-Legendre mit 5 Punkten über `|C'|`, wie bei den Kanten
            // (`curve_comb_piece`). Wo `C'` nicht endlich ist (Pol), gilt die Sehne.
            let rule =
                gauss_legendre(ISO_ARC_POINTS).map_err(|e| IsoError::Failed(format!("{e:?}")))?;
            let speed = |t: f64| iso_jet(surface, dir, line.uv(t)).1.length();
            let mut s = 0.0;
            let mut table = Vec::with_capacity(pts.len());
            for (i, &(t, p, _)) in pts.iter().enumerate() {
                if i > 0 {
                    let (ta, pa, _) = pts[i - 1];
                    let arc = rule.integrate(ta, t, speed).abs();
                    s += if arc.is_finite() { arc } else { p.distance(pa) };
                }
                table.push((t, s));
            }
            comb_piece(&table, closed, n, |t| iso_jet(surface, dir, line.uv(t)))
        }
        None => None,
    };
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
    // Große Halbachse `rho` an der Höhe `v`, ihre Steigung, Verhältnis der Halbachsen.
    let elliptic = |f: &Frame, rho: f64, slope: f64, ratio: f64| {
        let (sin, cos) = u.sin_cos();
        let out = f.x * cos + f.y * (ratio * sin);
        let along = f.y * (ratio * cos) - f.x * sin;
        (
            surface.point(u, v),
            along * rho,
            out * slope + f.z,
            -out * rho,
            DVec3::ZERO,
        )
    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::Curve;

    /// Elliptische Flächen: Ableitungen der Isolinien gegen Differenzen, und die Kernkurve aus
    /// `IsoLine::curve` läuft über dieselben Punkte.
    #[test]
    fn elliptic_iso_lines_follow_the_surface() {
        let frame =
            Frame::from_origin_normal(DVec3::new(1.0, -2.0, 3.0), DVec3::new(0.2, 0.5, 0.8));
        let cylinder = Surface::EllipticCylinder {
            frame,
            major: 5.0,
            minor: 3.0,
        };
        let cone = Surface::EllipticCone {
            frame,
            radius: 6.0,
            slope: -0.5,
            ratio: 0.8,
        };
        let range = IsoRange {
            u: (0.2, 1.7),
            v: (-1.0, 4.0),
        };
        for surface in [cylinder, cone] {
            for dir in [IsoDirection::U, IsoDirection::V] {
                let geom = FaceGeom {
                    surface: surface.clone(),
                    same_sense: true,
                    loops: vec![],
                    domain: None,
                    tag: None,
                };
                let line = IsoLine::new(&geom, dir, range, 0.3);
                let (curve, scale, _) = line.curve(0.0, 1.0).unwrap();
                assert_eq!(
                    matches!(curve, Curve::Ellipse { .. }),
                    dir == IsoDirection::V
                );
                let at = |t: f64| {
                    let (u, v) = line.uv(t);
                    surface.point(u, v)
                };
                for t in [0.3, 0.9, 1.5] {
                    assert!(curve.point(t * scale).distance(at(t)) < 1e-12);
                    let h = 1e-4;
                    let (p, d1, d2) = iso_jet(&surface, dir, line.uv(t));
                    assert!(p.distance(at(t)) < 1e-12);
                    assert!(d1.distance((at(t + h) - at(t - h)) / (2.0 * h)) < 1e-6);
                    let second = (at(t + h) + at(t - h) - at(t) * 2.0) / (h * h);
                    assert!(d2.distance(second) < 1e-5);
                }
            }
        }
    }
}
