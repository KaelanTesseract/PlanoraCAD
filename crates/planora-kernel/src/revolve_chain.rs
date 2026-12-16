//! Profil für das Drehen vorbereiten: offene Kette in der (r, z)-Halbebene und Achssystem.
//! Gemeinsam für die Skizze (`planora_sketch::revolve_chain`) und den Verbund-Bau.

use crate::error::KernelError;
use crate::profile::{Profile, ProfileLoop, Segment, segment_end};
use planora_math::{DVec2, DVec3, Frame};

/// Abtastung je Vollkreis für die Seitenprüfung der Bögen (wie `ProfileLoop::signed_area`).
pub(crate) const SIDE_CHECK_STEPS_PER_TURN: usize = 64;

/// Abbildung der Profilebene auf die (r, z)-Halbebene einer Drehachse `pa`–`pb`: `r` ist der
/// Abstand zur Achse (Vorzeichen `s` = Seite des Profils), `z` die Lage entlang der Achse.
/// Gemeinsam für [`revolve_chain`] und `revolve_sweep::axis_profile`.
pub(crate) struct AxisMap {
    pa: DVec2,
    /// Einheitsrichtung der Achse in der Profilebene.
    d: DVec2,
    /// Seite des Profils: +1 links der Achse, −1 rechts.
    pub(crate) s: f64,
}

impl AxisMap {
    /// Achse `pa`–`pb`, Seite noch offen (`s = +1`); Fehler `RevolveAxisZero`, wenn die Achse
    /// nicht endlich oder höchstens `tol` lang ist.
    pub(crate) fn new(pa: DVec2, pb: DVec2, tol: f64) -> Result<AxisMap, KernelError> {
        if !(pa.is_finite() && pb.is_finite()) || pa.distance(pb) <= tol {
            return Err(KernelError::RevolveAxisZero);
        }
        Ok(AxisMap {
            pa,
            d: (pb - pa).normalize(),
            s: 1.0,
        })
    }

    /// Vorzeichenbehafteter Abstand zur Achse (links positiv).
    pub(crate) fn perp_of(&self, p: DVec2) -> f64 {
        let (d, pa) = (self.d, self.pa);
        d.x * (p - pa).y - d.y * (p - pa).x
    }

    /// Lage entlang der Achse ab `pa`.
    pub(crate) fn along_of(&self, p: DVec2) -> f64 {
        (p - self.pa).dot(self.d)
    }

    /// Seite der Abtastpunkte festlegen; Fehler `RevolveBothSides`, wenn Punkte weiter als `tol`
    /// auf beiden Seiten liegen.
    pub(crate) fn choose_side(
        &mut self,
        samples: impl IntoIterator<Item = DVec2>,
        tol: f64,
    ) -> Result<(), KernelError> {
        let side: Vec<f64> = samples.into_iter().map(|p| self.perp_of(p)).collect();
        let any_left = side.iter().any(|&v| v > tol);
        let any_right = side.iter().any(|&v| v < -tol);
        if any_left && any_right {
            return Err(KernelError::RevolveBothSides);
        }
        self.s = if any_right { -1.0 } else { 1.0 };
        Ok(())
    }

    /// Punkt der Profilebene → (r, z).
    pub(crate) fn to_rz(&self, p: DVec2) -> DVec2 {
        DVec2::new(self.s * self.perp_of(p), self.along_of(p))
    }

    /// Segment mit Endpunkt `end` (in der Profilebene) → Segment in (r, z).
    pub(crate) fn map_segment(&self, seg: &Segment, end: DVec2) -> Result<Segment, KernelError> {
        Ok(match seg {
            Segment::Line { .. } => Segment::Line {
                to: self.to_rz(end),
            },
            // Die Abbildung (Ebene → (r, z)) kehrt für s = +1 den Drehsinn um.
            &Segment::Arc { center, sweep } => Segment::Arc {
                center: self.to_rz(center),
                sweep: -self.s * sweep,
            },
            // Freiformkurven mit derselben affinen Abbildung; die Durchlaufrichtung bleibt.
            Segment::Nurbs { curve } => Segment::Nurbs {
                curve: std::sync::Arc::new(
                    curve
                        .transformed(|p| {
                            let q = self.to_rz(DVec2::new(p.x, p.y));
                            DVec3::new(q.x, q.y, 0.0)
                        })
                        .map_err(|e| KernelError::InvalidCurve(e.to_string()))?,
                ),
            },
        })
    }

    /// Achssystem im Raum: z = Achsrichtung, x = Seite des Profils, y = z × x.
    pub(crate) fn frame(&self, frame: &Frame) -> Frame {
        let (d, s) = (self.d, self.s);
        let z3 = frame.x * d.x + frame.y * d.y;
        let x3 = (frame.x * (-d.y) + frame.y * d.x) * s;
        let y3 = z3.cross(x3);
        Frame {
            origin: frame.point_2d(self.pa),
            x: x3,
            y: y3,
            z: z3,
        }
    }
}

/// Kette in der (r, z)-Halbebene und Achssystem für das Drehen von `profile` um die Strecke
/// `pa`–`pb` der Ebene `frame`. Regeln wie im Programm: keine Löcher, Achse länger als `tol`,
/// genau ein Linienstück auf der Achse, Profil ganz auf einer Seite. Wie dort gelten diese
/// Fälle als eigene Fehlerarten (`Revolve…`), eine nicht umrechenbare Freiformkurve als
/// `InvalidCurve` mit dem Text der Freiform-Rechnung.
pub fn revolve_chain(
    profile: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    tol: f64,
) -> Result<(ProfileLoop, Frame), KernelError> {
    if !profile.holes.is_empty() {
        return Err(KernelError::RevolveHole);
    }
    let mut map = AxisMap::new(pa, pb, tol)?;

    // Punkte der Schleife und das Stück auf der Achse suchen
    let lp = &profile.outer;
    let pts = lp.chain_points();
    let m = lp.segments.len();
    let on_axis = |i: usize| {
        matches!(lp.segments[i], Segment::Line { .. })
            && map.perp_of(pts[i]).abs() <= tol
            && map.perp_of(pts[i + 1]).abs() <= tol
    };
    let Some(axis_seg) = (0..m).find(|&i| on_axis(i)) else {
        return Err(KernelError::RevolveNoAxisEdge);
    };
    map.choose_side(lp.sample(SIDE_CHECK_STEPS_PER_TURN), tol)?;

    // Kette: Segmente nach dem Achsstück, einmal herum bis vor das Achsstück.
    let start_point = pts[axis_seg + 1];
    let mut segments = Vec::with_capacity(m.saturating_sub(1));
    let mut at = start_point;
    for k in 1..m {
        let seg = &lp.segments[(axis_seg + k) % m];
        let end = segment_end(at, seg);
        segments.push(map.map_segment(seg, end)?);
        at = end;
    }
    let chain = ProfileLoop {
        start: map.to_rz(start_point),
        segments,
    };
    Ok((chain, map.frame(frame)))
}
