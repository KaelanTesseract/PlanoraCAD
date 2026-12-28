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
use crate::pattern::home::Home;
use crate::planes::PlaneBase;
use planora_i18n::tr;
use planora_kernel::{Profile, ProfileLoop, Segment, Solid, segment_end};
use planora_math::{DVec2, DVec3, Frame};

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
/// · frame.z` läuft, und ein Faktor ±1 für diese Richtung: Liegt das Ziel von „Auf Objekt“ ganz
/// hinter dem Start, dreht die Seite wie in Fusion selbst um (−1, Handtest D1). `profiles` sind die Profile in Koordinaten von `frame`; `taper` (Grad)
/// verlängert das Werkzeug bei schrägem Ziel so, dass auch der gewachsene Querschnitt die
/// Ebene erreicht. `visible` sind die Körper vor dem Feature (Ziel-Auflösung und „Alle“).
/// `home` rechnet für die Kopie einer Anordnung das Ziel an den Ort des Originals zurück.
#[allow(clippy::too_many_arguments)]
pub(crate) fn side_length(
    doc: &Document,
    frame: &Frame,
    extent: &Extent,
    distance: f64,
    visible: &[BodyRef],
    profiles: &[Profile],
    taper: f64,
    home: &Home,
) -> Result<(f64, SideLength), FeatureError> {
    let u = frame.z * travel_sign(extent, distance);
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = doc.kernel.tolerance;
    match extent {
        Extent::Distance => Ok((1.0, SideLength::Exact(distance.abs()))),
        Extent::All { .. } => {
            if solids.is_empty() {
                return Err(FeatureError::InvalidInput(tr!("extrude-all-no-bodies")));
            }
            // Ferne Seite der gemeinsamen Hülle (Ecken der Hüllquader) entlang der Richtung.
            // Genaue Hülle wie beim Kombinieren; ein Netz nur bei Freiformflächen.
            let far = solids
                .iter()
                .filter_map(|s| Some((home.body(s), crate::combine::body_bounds(doc, s)?)))
                .flat_map(|(at, (lo, hi))| {
                    let corner = move |i: usize| {
                        DVec3::new(
                            if i & 1 == 0 { lo.x } else { hi.x },
                            if i & 2 == 0 { lo.y } else { hi.y },
                            if i & 4 == 0 { lo.z } else { hi.z },
                        )
                    };
                    let put = move |m: planora_math::DMat4| {
                        (0..8).map(move |i| m.transform_point3(corner(i)))
                    };
                    at.into_iter().flat_map(put)
                })
                .map(|c| (c - frame.origin).dot(u))
                .fold(f64::NEG_INFINITY, f64::max);
            if far <= tol.linear {
                return Err(FeatureError::InvalidInput(tr!("extrude-all-no-bodies")));
            }
            Ok((1.0, SideLength::Exact(far + MARGIN)))
        }
        Extent::ToObject { target, offset, .. } => {
            let back = home.target(target);
            let (origin, normal) = match target {
                ExtentTarget::Base(b) => {
                    let base = match b {
                        PlaneBase::Standard(p) => BaseRef::Standard(*p),
                        PlaneBase::Face(r) => BaseRef::Face(r),
                        PlaneBase::Plane(id) => BaseRef::Plane(*id),
                        PlaneBase::Ucs(id, p) => BaseRef::Ucs(*id, *p),
                    };
                    let (pf, _) = resolve_base_frame(doc, base, &solids, || {
                        tr!("extrude-target-unsupported")
                    })?;
                    (
                        back.transform_point3(pf.origin),
                        back.transform_vector3(pf.z),
                    )
                }
                ExtentTarget::Vertex(v) => {
                    let found = crate::refs::resolve_edge(&solids, &v.edge, &tol)?;
                    let s = solids[found.body];
                    let e = &s.edges[found.edge];
                    let p = s.vertices[if v.end { e.end } else { e.start }].point;
                    (back.transform_point3(p), frame.z)
                }
            };
            let reach = |u| {
                to_plane(
                    frame, u, origin, normal, *offset, profiles, taper, tol.linear,
                )
            };
            match reach(u)? {
                Some(l) => Ok((1.0, l)),
                // Ziel ganz hinter dem Start: Fusion dreht die Richtung selbst um.
                None => match reach(-u)? {
                    Some(l) => Ok((-1.0, l)),
                    None => Err(FeatureError::InvalidInput(tr!("extrude-target-behind"))),
                },
            }
        }
    }
}

/// Länge bis zur Ebene (`origin`, `normal`), um `offset` vom Profil weg verschoben. `None`, wenn
/// die Ebene ganz hinter dem Profil liegt (dann geht es in Gegenrichtung); ein Ziel, das das
/// Profil schneidet oder berührt, ist ein Fehler (`extrude-target-behind`).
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
) -> Result<Option<SideLength>, FeatureError> {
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
        if h < -linear {
            return Ok(None);
        }
        if h <= linear {
            return Err(FeatureError::InvalidInput(tr!("extrude-target-behind")));
        }
        return Ok(Some(SideLength::Exact(h)));
    }
    // Schräg: Abstand jedes Profilpunkts entlang der Richtung bis zur Ebene. `lo` aus Punkten
    // auf dem Umriss (Prüfung „dahinter“); `hi` als sichere obere Schranke je Segment
    // ([`far_points`]), sonst endete das Werkzeug bei großen Bögen oder NURBS und steilem Ziel
    // vor der Ebene (der Überstand wird ohnehin abgeschnitten).
    let h = |q: DVec2| (o - frame.point_2d(q)).dot(away) / cz;
    // Richtung, in der `h` in Profilkoordinaten wächst.
    let grad = -DVec2::new(frame.x.dot(away), frame.y.dot(away));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in profiles {
        for q in p.outer.sample(64) {
            lo = lo.min(h(q));
        }
        for q in far_points(&p.outer, grad) {
            hi = hi.max(h(q));
        }
    }
    if hi.is_finite() && hi < -linear {
        return Ok(None);
    }
    if lo.is_nan() || lo <= linear || !hi.is_finite() {
        return Err(FeatureError::InvalidInput(tr!("extrude-target-behind")));
    }
    // Mit Konus wächst der Querschnitt um L·tan(Winkel) und erreicht die Ebene seitlich um
    // höchstens L·tan(Winkel)·tan(Neigung) später: L = (hi + Zuschlag) / (1 − k).
    let tan_tilt = (1.0 - cz * cz).max(0.0).sqrt() / cz;
    let k = taper.to_radians().tan().abs() * tan_tilt;
    if k >= 0.5 {
        return Err(FeatureError::InvalidInput(tr!("extrude-target-too-steep")));
    }
    Ok(Some(SideLength::ClipToPlane {
        length: (hi + MARGIN) / (1.0 - k),
        plane: Frame::from_origin_normal(o, away),
    }))
}

/// Punkte, über die eine in Richtung `grad` wachsende lineare Funktion auf der Schleife `l` ihr
/// Maximum sicher nicht überschreitet: Linien an den Endpunkten; Bögen zusätzlich am Extrempunkt
/// `Mittelpunkt + R·grad/|grad|`, wenn er im Bogenwinkel liegt; NURBS an den Kontrollpunkten
/// (positive Gewichte: die Kurve liegt in deren konvexer Hülle).
fn far_points(l: &ProfileLoop, grad: DVec2) -> Vec<DVec2> {
    let dir = grad.try_normalize();
    let mut out = vec![l.start];
    let mut from = l.start;
    for seg in &l.segments {
        let to = segment_end(from, seg);
        match seg {
            Segment::Line { .. } => {}
            Segment::Arc { center, sweep } => {
                if let Some(d) = dir {
                    let r = (from - *center).length();
                    if sweep.abs() >= std::f64::consts::TAU {
                        out.push(*center + d * r);
                    } else {
                        let a0 = (from - *center).to_angle();
                        let a = d.to_angle();
                        let inside = if *sweep >= 0.0 {
                            (a - a0).rem_euclid(std::f64::consts::TAU) <= *sweep
                        } else {
                            (a0 - a).rem_euclid(std::f64::consts::TAU) <= -*sweep
                        };
                        if inside {
                            out.push(*center + d * r);
                        }
                    }
                }
            }
            Segment::Nurbs { curve } => {
                out.extend(curve.control_points().iter().map(|c| DVec2::new(c.x, c.y)));
            }
        }
        out.push(to);
        from = to;
    }
    out
}
