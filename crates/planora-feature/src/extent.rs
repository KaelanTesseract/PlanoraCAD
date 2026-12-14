//! Grenztypen „Auf Objekt“ und „Alle“ der Extrusion (TP 5a, Spec §4.4): Länge einer Seite bis
//! zur Ebene durch das Ziel bzw. durch alle sichtbaren Körper.
//!
//! Ebene Ziele parallel zur Profilebene und Eckpunkte (Ebene durch den Punkt, parallel zur
//! Profilebene) ergeben eine genaue Länge. Ein schräges ebenes Ziel ergibt eine Länge bis zum
//! weitesten Punkt des Profils auf der Ebene plus Zuschlag; das Werkzeug wird danach an der
//! Zielebene abgeschnitten (Schnittmenge mit einem großen Quader, `extrude_build`).
//! „Dehnen“ wirkt bei ebenen Zielen nicht (die Ebene ist unbegrenzt, Vermerk in offene-punkte.md).

use crate::compute::{BaseRef, resolve_base_frame};
use crate::error::FeatureError;
use crate::extrude_options::{Extent, ExtentTarget};
use crate::model::{BodyRef, Document};
use crate::planes::PlaneBase;
use planora_i18n::tr;
use planora_kernel::{Profile, Solid};
use planora_math::{DVec3, Frame};

/// Zuschlag in mm über das Ziel hinaus (schräge Ebene, „Alle“).
const MARGIN: f64 = 1.0;

/// Kleinster Sinus zwischen Zielebene und Richtung; darunter gilt das Ziel als parallel.
const PARALLEL_EPS: f64 = 1e-9;

/// Länge einer Seite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SideLength {
    /// Das Werkzeug endet genau nach `length` mm.
    Exact(f64),
    /// Das Werkzeug wird `length` mm lang gebaut und an `plane` abgeschnitten. Die Normale von
    /// `plane` zeigt vom Profil weg (das Werkzeug bleibt auf der Gegenseite).
    ClipToPlane { length: f64, plane: Frame },
}

/// Vorzeichen der Richtung einer Seite relativ zu `frame.z`: das Vorzeichen von `distance`
/// (null zählt als positiv), bei „Alle“ mit „Umkehren“ umgedreht.
pub(crate) fn travel_sign(extent: &Extent, distance: f64) -> f64 {
    let s = if distance < 0.0 { -1.0 } else { 1.0 };
    match extent {
        Extent::All { flip: true } => -s,
        _ => s,
    }
}

/// Länge einer Seite, die vom Profilrahmen `frame` in Richtung `travel_sign(extent, distance)
/// · frame.z` läuft. `profiles` sind die Profile in Koordinaten von `frame`; `taper` (Grad)
/// verlängert das Werkzeug bei schrägem Ziel so, dass auch der gewachsene Querschnitt die
/// Ebene erreicht. `visible` sind die Körper vor dem Feature (Ziel-Auflösung und „Alle“).
pub(crate) fn side_length(
    doc: &Document,
    frame: &Frame,
    extent: &Extent,
    distance: f64,
    visible: &[BodyRef],
    profiles: &[Profile],
    taper: f64,
) -> Result<SideLength, FeatureError> {
    let u = frame.z * travel_sign(extent, distance);
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = doc.kernel.tolerance;
    match extent {
        Extent::Distance => Ok(SideLength::Exact(distance.abs())),
        Extent::All { .. } => {
            if solids.is_empty() {
                return Err(FeatureError::InvalidInput(tr!("extrude-all-no-bodies")));
            }
            // Ferne Seite der gemeinsamen Hülle (Ecken der Hüllquader) entlang der Richtung.
            let far = solids
                .iter()
                .filter_map(|s| crate::plane_rect::solid_bounds(s))
                .flat_map(|(lo, hi)| {
                    (0..8).map(move |i| {
                        DVec3::new(
                            if i & 1 == 0 { lo.x } else { hi.x },
                            if i & 2 == 0 { lo.y } else { hi.y },
                            if i & 4 == 0 { lo.z } else { hi.z },
                        )
                    })
                })
                .map(|c| (c - frame.origin).dot(u))
                .fold(f64::NEG_INFINITY, f64::max);
            if far <= tol.linear {
                return Err(FeatureError::InvalidInput(tr!("extrude-all-no-bodies")));
            }
            Ok(SideLength::Exact(far + MARGIN))
        }
        Extent::ToObject { target, offset, .. } => {
            let (origin, normal) = match target {
                ExtentTarget::Base(b) => {
                    let base = match b {
                        PlaneBase::Standard(p) => BaseRef::Standard(*p),
                        PlaneBase::Face(r) => BaseRef::Face(r),
                        PlaneBase::Plane(id) => BaseRef::Plane(*id),
                    };
                    let (pf, _) = resolve_base_frame(doc, base, &solids, || {
                        tr!("extrude-target-unsupported")
                    })?;
                    (pf.origin, pf.z)
                }
                ExtentTarget::Vertex(v) => {
                    let found = crate::refs::resolve_edge(&solids, &v.edge, &tol)?;
                    let s = solids[found.body];
                    let e = &s.edges[found.edge];
                    let p = s.vertices[if v.end { e.end } else { e.start }].point;
                    (p, frame.z)
                }
            };
            to_plane(
                frame, u, origin, normal, *offset, profiles, taper, tol.linear,
            )
        }
    }
}

/// Länge bis zur Ebene (`origin`, `normal`), um `offset` vom Profil weg verschoben.
#[allow(clippy::too_many_arguments)]
fn to_plane(
    frame: &Frame,
    u: DVec3,
    origin: DVec3,
    normal: DVec3,
    offset: f64,
    profiles: &[Profile],
    taper: f64,
    linear: f64,
) -> Result<SideLength, FeatureError> {
    let normal = normal.normalize();
    let c = normal.dot(u);
    if c.abs() < PARALLEL_EPS {
        return Err(FeatureError::InvalidInput(tr!("extrude-target-parallel")));
    }
    // Normale vom Profil weg (in Laufrichtung), Ebene um den Versatz verschoben.
    let away = normal * c.signum();
    let cz = c.abs();
    let o = origin + away * offset;
    if normal.cross(frame.z).length() < PARALLEL_EPS {
        let h = (o - frame.origin).dot(u);
        if h <= linear {
            return Err(FeatureError::InvalidInput(tr!("extrude-target-behind")));
        }
        return Ok(SideLength::Exact(h));
    }
    // Schräg: Abstand jedes Profilpunkts entlang der Richtung bis zur Ebene.
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in profiles {
        for q in p.outer.sample(64) {
            let h = (o - frame.point_2d(q)).dot(away) / cz;
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    if lo.is_nan() || lo <= linear || !hi.is_finite() {
        return Err(FeatureError::InvalidInput(tr!("extrude-target-behind")));
    }
    // Mit Konus wächst der Querschnitt um L·tan(Winkel) und erreicht die Ebene seitlich um
    // höchstens L·tan(Winkel)·tan(Neigung) später: L = (hi + Zuschlag) / (1 − k).
    let tan_tilt = (1.0 - cz * cz).max(0.0).sqrt() / cz;
    let k = taper.to_radians().tan().abs() * tan_tilt;
    if k >= 0.5 {
        return Err(FeatureError::InvalidInput(tr!(
            "extrude-target-unsupported"
        )));
    }
    Ok(SideLength::ClipToPlane {
        length: (hi + MARGIN) / (1.0 - k),
        plane: Frame::from_origin_normal(o, away),
    })
}

/// Spiegelt eine Schnittebene an der Profilebene `frame` (Symmetrisch: Seite 2).
pub(crate) fn mirror_plane(plane: &Frame, frame: &Frame) -> Frame {
    let z = frame.z;
    let origin = plane.origin - z * (2.0 * (plane.origin - frame.origin).dot(z));
    let normal = plane.z - z * (2.0 * plane.z.dot(z));
    Frame::from_origin_normal(origin, normal)
}
