//! Halbschnitt einer Bohrung als reine Rechnung (ohne Kernel), so wie ihn Fusion misst.
//!
//! Die Punkte sind (Radius, Tiefe ab der Platzierungsebene) und laufen von der Achse oben bis
//! zur Achse unten. Die Bohrtiefe zählt bis zur Schulter und schließt die Senkung ein; die Spitze
//! kommt darunter dazu. Jede Strecke hat eine Länge, damit aus jeder genau eine Fläche entsteht.

use planora_i18n::tr;
use planora_math::{DVec2, Tolerance};

use crate::thread_library::TaperDims;
use crate::{FeatureError, HoleFault};

/// Form der Bohrung am Eintritt. Maße in mm, Winkel in Grad (voller Öffnungswinkel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoleShape {
    Simple,
    Counterbore { diameter: f64, depth: f64 },
    Countersink { diameter: f64, angle: f64 },
}

/// Teil der Bohrung, zu dem eine Strecke des Profils gehört.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoleZone {
    Wall,
    Counterbore,
    CounterboreFloor,
    Countersink,
    Taper,
    Tip,
}

/// Eingaben für [`hole_profile`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileInput {
    pub shape: HoleShape,
    /// Gilt nicht, wenn `taper` gesetzt ist (dann zählt `TaperDims::drill`).
    pub diameter: f64,
    pub depth: f64,
    /// `None` = flach.
    pub tip_angle: Option<f64>,
    pub taper: Option<TaperDims>,
}

/// Punkte (Radius, Tiefe ab der Ebene) von der Achse oben bis zur Achse unten; je Strecke die Zone,
/// `None` für Deckel und flachen Boden.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleProfile {
    pub points: Vec<DVec2>,
    pub zones: Vec<Option<HoleZone>>,
    /// Beginn der Wand unter der Ebene (Boden der Senkung; bei kegeligem Gewinde Beginn des
    /// Gewindekegels). Ohne Wand der Punkt, an dem die Senkung endet, also ihr Boden.
    pub wall_start: f64,
    /// Nummer des Punkts, an dem die Senkung in das Bohrloch übergeht; `None` ohne Senkung.
    pub sink_end: Option<usize>,
}

impl HoleProfile {
    /// Radius des Bohrlochs (ohne Senkung) in der Tiefe `t`; davor und danach gilt der erste bzw.
    /// letzte Radius.
    pub(crate) fn radius_at(&self, t: f64) -> f64 {
        let wall = &self.points[self.sink_end.unwrap_or(1)..self.points.len() - 1];
        for w in wall.windows(2) {
            if t <= w[1].y {
                let k = ((t - w[0].y) / (w[1].y - w[0].y)).max(0.0);
                return w[0].x + (w[1].x - w[0].x) * k;
            }
        }
        wall[wall.len() - 1].x
    }
}

/// Berechnet den Halbschnitt.
///
/// Fehler `InvalidInput`: Maß nicht positiv oder nicht endlich, Winkel außerhalb des Bereichs,
/// Bohrtiefe nicht größer als die Tiefe der zylindrischen Senkung, Senkung nicht größer als die
/// Bohrung an ihrem Eintritt.
pub fn hole_profile(i: &ProfileInput) -> Result<HoleProfile, FeatureError> {
    let eps = Tolerance::default().linear;
    check_size(i.depth)?;
    // `radius` ist der Zylinder; beim kegeligen Gewinde kommen Länge und Steigung dazu.
    let (radius, length, slope) = match i.taper {
        Some(t) => {
            check_size(t.drill)?;
            check_size(t.useful_length)?;
            check_angle(t.half_angle, 90.0)?;
            (
                t.drill / 2.0,
                t.useful_length,
                t.half_angle.to_radians().tan(),
            )
        }
        None => {
            check_size(i.diameter)?;
            (i.diameter / 2.0, 0.0, 0.0)
        }
    };
    let tip_tan = match i.tip_angle {
        Some(a) => {
            check_angle(a, 180.0)?;
            Some((a / 2.0).to_radians().tan())
        }
        None => None,
    };

    // Beginn des Gewindekegels: an der Ebene, bei zylindrischer Senkung an deren Boden.
    let start = match i.shape {
        HoleShape::Counterbore { depth, .. } => depth,
        _ => 0.0,
    };
    let end = start + length;
    // Radius der Bohrung in der Tiefe `t` (ab `start`).
    let bore = |t: f64| radius + (end - t).max(0.0) * slope;

    let mut points = vec![DVec2::ZERO];
    let mut zones = Vec::new();
    let mut push = |points: &mut Vec<DVec2>, r: f64, t: f64, zone: Option<HoleZone>| {
        points.push(DVec2::new(r, t));
        zones.push(zone);
    };

    // Eintritt bis zum Beginn der Bohrung in der Tiefe `top`.
    let (top, shoulder) = match i.shape {
        HoleShape::Simple => {
            push(&mut points, bore(0.0), 0.0, None);
            (0.0, i.depth)
        }
        HoleShape::Counterbore { diameter, depth } => {
            check_size(diameter)?;
            check_size(depth)?;
            if i.depth <= depth + eps {
                return Err(fault(
                    HoleFault::CounterboreDepth,
                    tr!("hole-error-counterbore-depth"),
                ));
            }
            let outer = diameter / 2.0;
            check_sink(outer, bore(depth))?;
            push(&mut points, outer, 0.0, None);
            push(&mut points, outer, depth, Some(HoleZone::Counterbore));
            push(
                &mut points,
                bore(depth),
                depth,
                Some(HoleZone::CounterboreFloor),
            );
            (depth, i.depth)
        }
        HoleShape::Countersink { diameter, angle } => {
            check_size(diameter)?;
            check_angle(angle, 180.0)?;
            let outer = diameter / 2.0;
            check_sink(outer, bore(0.0))?;
            let k = (angle / 2.0).to_radians().tan();
            // Der Senkkegel trifft die Bohrung im Gewindekegel oder erst im Zylinder darunter.
            let meet = if outer - end * k <= radius {
                (outer - bore(0.0)) / (k - slope)
            } else {
                (outer - radius) / k
            };
            push(&mut points, outer, 0.0, None);
            push(&mut points, bore(meet), meet, Some(HoleZone::Countersink));
            // Reicht die Bohrtiefe nicht so weit, beginnt die Spitze direkt unter der Senkung.
            (meet, i.depth.max(meet))
        }
    };

    let taper_end = end.min(shoulder);
    if i.taper.is_some() && taper_end > top + eps {
        push(
            &mut points,
            bore(taper_end),
            taper_end,
            Some(HoleZone::Taper),
        );
    }
    let last = points[points.len() - 1];
    if shoulder > last.y + eps {
        push(&mut points, last.x, shoulder, Some(HoleZone::Wall));
    }
    let last = points[points.len() - 1];
    match tip_tan {
        Some(k) => push(&mut points, 0.0, last.y + last.x / k, Some(HoleZone::Tip)),
        None => push(&mut points, 0.0, last.y, None),
    }

    Ok(HoleProfile {
        points,
        zones,
        wall_start: top,
        sink_end: match i.shape {
            HoleShape::Simple => None,
            HoleShape::Counterbore { .. } => Some(3),
            HoleShape::Countersink { .. } => Some(2),
        },
    })
}

/// Rauminhalt des gedrehten Profils: je Strecke ein Kegelstumpf.
pub fn profile_volume(p: &HoleProfile) -> f64 {
    p.points
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            std::f64::consts::PI / 3.0 * (b.y - a.y) * (a.x * a.x + a.x * b.x + b.x * b.x)
        })
        .sum()
}

fn fault(kind: HoleFault, text: String) -> FeatureError {
    FeatureError::Hole(kind, text)
}

/// Maß: endlich und positiv.
fn check_size(v: f64) -> Result<(), FeatureError> {
    if v.is_finite() && v > Tolerance::default().linear {
        Ok(())
    } else {
        Err(fault(HoleFault::Size, tr!("hole-error-size")))
    }
}

/// Winkel in Grad: echt zwischen 0 und `max`.
fn check_angle(v: f64, max: f64) -> Result<(), FeatureError> {
    if v > 0.0 && v < max {
        Ok(())
    } else {
        Err(fault(HoleFault::Angle, tr!("hole-error-angle")))
    }
}

/// Die Senkung muss weiter sein als die Bohrung an dieser Stelle.
fn check_sink(outer: f64, bore: f64) -> Result<(), FeatureError> {
    if outer > bore + Tolerance::default().linear {
        Ok(())
    } else {
        Err(fault(
            HoleFault::SinkDiameter,
            tr!("hole-error-sink-diameter"),
        ))
    }
}
