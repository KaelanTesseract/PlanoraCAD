//! Werkzeugkörper der Bohrung (TP 11): Lage und Richtung je Punkt, Länge und der Drehkörper des
//! Profils aus `hole_profile`. Abgezogen wird über `combine`, wie beim Drehen.

use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, ProfileLoop, Segment, Solid, revolve};
use planora_math::{DVec2, DVec3, Frame};

use crate::combine::body_bounds;
use crate::compute::{checked, input_sketch};
use crate::error::FeatureError;
use crate::extrude_options::Participants;
use crate::hole::{HoleExtent, HoleFeature, HoleKey, HolePlacement, HoleTap};
use crate::hole_profile::{HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile};
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::sketch_turn_normal;

/// So weit ragt eine Bohrung „Alle“ über die ferne Hülle der Körper hinaus (mm).
const ALL_OVERSHOOT: f64 = 1.0;

/// Lage einer Bohrung.
struct Placed {
    key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    frame: Frame,
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

/// Lage und Richtung jeder Bohrung, in der Reihenfolge der Auswahl. Gebohrt wird gegen die Normale
/// der Skizze, wie Fusion sie sieht ([`sketch_turn_normal`]), mit `flip` umgekehrt.
fn placed(
    doc: &Document,
    kernel: &AnalyticKernel,
    h: &HoleFeature,
    solids: &[&Solid],
) -> Result<Vec<Placed>, FeatureError> {
    let HolePlacement::FromSketch(points) = &h.placement else {
        return Err(invalid(tr!("hole-error-not-yet")));
    };
    if points.is_empty() {
        return Err(invalid(tr!("hole-error-no-point")));
    }
    let mut out = Vec::with_capacity(points.len());
    for (i, (sketch, point)) in points.iter().enumerate() {
        // Derselbe Punkt zweimal gewählt gibt eine Bohrung.
        if points[..i].contains(&(*sketch, *point)) {
            continue;
        }
        let sk = input_sketch(doc, *sketch)?;
        let p = sk
            .point_xyz(*point)
            .map_err(|_| invalid(tr!("feature-plane-point-missing")))?;
        let f = sk.frame();
        let normal = sketch_turn_normal(doc, *sketch, f, solids, &kernel.tolerance);
        let z = if h.flip { normal } else { -normal };
        out.push(Placed {
            key: HoleKey::Sketch {
                sketch: *sketch,
                point: *point,
            },
            frame: Frame {
                origin: f.point(p.x, p.y, p.z),
                x: f.x,
                y: z.cross(f.x),
                z,
            },
        });
    }
    Ok(out)
}

/// Größte Tiefe der Hüllen `bounds` ab der Ebene von `frame` in Bohrrichtung.
fn far_depth(bounds: &[(DVec3, DVec3)], frame: &Frame) -> f64 {
    bounds
        .iter()
        .map(|(lo, hi)| {
            // Fernste Ecke der Hülle in Richtung z.
            let corner = DVec3::select(frame.z.cmpge(DVec3::ZERO), *hi, *lo);
            (corner - frame.origin).dot(frame.z)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Name der Fläche zur Strecke `i` des Profils. Gespeicherter Bezeichner, bleibt deutsch.
fn zone_role(profile: &HoleProfile, i: usize) -> &'static str {
    match profile.zones[i] {
        Some(HoleZone::Wall) => "Wand",
        Some(HoleZone::Counterbore | HoleZone::Countersink) => "Senkung",
        Some(HoleZone::CounterboreFloor) => "Senkboden",
        Some(HoleZone::Taper) => "Verjüngung",
        Some(HoleZone::Tip) => "Spitze",
        None if i == 0 => "Deckel",
        None => "Boden",
    }
}

/// Strecke des Profils zur Fläche mit der Marke `role`; `revolve` nennt die Fläche der Strecke i
/// „Fläche {i + 1}“.
fn segment_of(role: &str, profile: &HoleProfile) -> Option<usize> {
    let n: usize = role.strip_prefix("Fläche ")?.parse().ok()?;
    n.checked_sub(1).filter(|i| *i < profile.zones.len())
}

/// Dreht das Profil um die Bohrachse und benennt die Flächen `Bohrung {key} {Zone}`. Lässt sich eine
/// Fläche keiner Strecke zuordnen, ist das ein Fehler: Ohne ihren Namen hielte kein Bezug.
fn tool(
    kernel: &AnalyticKernel,
    profile: &HoleProfile,
    placed: &Placed,
) -> Result<Solid, FeatureError> {
    let chain = ProfileLoop {
        start: profile.points[0],
        segments: profile.points[1..]
            .iter()
            .map(|p: &DVec2| Segment::Line { to: *p })
            .collect(),
    };
    let mut solid = revolve(&chain, &placed.frame, &kernel.tolerance)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    let faces: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    for f in faces {
        let tag = solid.faces[f].tag.as_mut();
        let role = tag.and_then(|t| segment_of(&t.role, profile).map(|i| (t, i)));
        let Some((tag, i)) = role else {
            return Err(FeatureError::Kernel(tr!("hole-error-face-name")));
        };
        tag.role = format!("Bohrung {} {}", placed.key, zone_role(profile, i));
    }
    Ok(solid)
}

/// Die Werkzeugkörper der Bohrung `h`, einer je Punkt; `visible` sind die Körper vor dem Feature.
/// Bei „Alle“ entfällt ein Punkt, vor dem in Bohrrichtung kein Körper liegt.
pub(crate) fn tools(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    h.check()?;
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let all = placed(doc, kernel, h, &solids)?;
    let bounds: Vec<(DVec3, DVec3)> = match (&h.extent, &h.participants) {
        (HoleExtent::All, Participants::Auto) => {
            solids.iter().filter_map(|s| body_bounds(doc, s)).collect()
        }
        (HoleExtent::All, Participants::Fixed(list)) => list
            .iter()
            .filter_map(|r| doc.body(*r))
            .filter_map(|s| body_bounds(doc, s))
            .collect(),
        _ => Vec::new(),
    };
    let taper = match &h.tap {
        HoleTap::Tapered { dims, .. } => Some(*dims),
        _ => None,
    };
    let mut out = Vec::with_capacity(all.len());
    for p in &all {
        let (depth, tip_angle) = match &h.extent {
            HoleExtent::Distance(d) => (*d, h.tip_angle),
            HoleExtent::To { .. } => return Err(invalid(tr!("hole-error-not-yet"))),
            HoleExtent::All => {
                let far = far_depth(&bounds, &p.frame);
                if far <= kernel.tolerance.linear {
                    continue;
                }
                // In einer Platte, die dünner als die zylindrische Senkung ist, geht schon die
                // Senkung durch; die Bohrung muss trotzdem unter ihr enden.
                let sink = match h.shape {
                    HoleShape::Counterbore { depth, .. } => depth,
                    _ => 0.0,
                };
                (far.max(sink) + ALL_OVERSHOOT, None)
            }
        };
        let profile = hole_profile(&ProfileInput {
            shape: h.shape,
            diameter: h.drill_diameter(),
            depth,
            tip_angle,
            taper,
        })?;
        out.push(checked(doc, tool(kernel, &profile, p)?, id.0)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbered_faces_of_the_profile_have_a_segment() {
        let profile = hole_profile(&ProfileInput {
            shape: HoleShape::Simple,
            diameter: 10.0,
            depth: 25.0,
            tip_angle: None,
            taper: None,
        })
        .unwrap();
        assert_eq!(profile.zones.len(), 3);
        assert_eq!(segment_of("Fläche 1", &profile), Some(0));
        assert_eq!(segment_of("Fläche 3", &profile), Some(2));
        for role in ["Fläche 0", "Fläche 4", "Fläche x", "Wand 1", ""] {
            assert_eq!(segment_of(role, &profile), None, "{role}");
        }
    }
}
