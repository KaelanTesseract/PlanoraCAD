//! Tiefe von „Alle“ an einer „identischen“ Kopie: Ein Schnitt durch alles endet dort wie in Fusion
//! so tief wie am Original, auch wenn der Körper weitergeht.

use planora_kernel::{
    AnalyticKernel, BoolOp, Face, FaceTag, Kernel, Profile, ProfileLoop, Solid, Surface,
};
use planora_math::{DVec2, DVec3, Frame};

use super::features::Move;
use crate::cosmetic_thread::depth_range;
use crate::error::FeatureError;
use crate::extent::travel_sign;
use crate::extrude_build::face_profiles;
use crate::extrude_options::{Extent, ExtrudeDirection2};
use crate::hole::HoleExtent;
use crate::hole_build::drills;
use crate::model::{BodyRef, Document, FeatureKind, ProfileSel};

/// Zuschlag an einem Austritt, der nicht eben ist (mm): Seine Tiefe ist nur genähert.
const SLACK: f64 = 1e-3;

/// Austritt eines Werkzeugs am Original.
#[derive(Clone, Copy)]
pub(super) struct Exit {
    /// Schnittrichtung.
    dir: DVec3,
    /// Tiefster Punkt des Schnitts, gemessen entlang `dir` vom Ursprung.
    depth: f64,
}

/// Richtungen, in die das Werkzeug `n` von `kind` durch alles geht.
fn directions(
    doc: &Document,
    kernel: &AnalyticKernel,
    kind: &FeatureKind,
    visible: &[BodyRef],
) -> Result<Vec<Vec<DVec3>>, FeatureError> {
    match kind {
        FeatureKind::Hole(h) if h.extent == HoleExtent::All => {
            let all = drills(doc, kernel, h, visible)?.all;
            Ok(all.iter().map(|d| vec![d.frame.z]).collect())
        }
        FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            options: Some(o),
            ..
        } => {
            let mut signs = Vec::new();
            if matches!(o.extent, Extent::All { .. }) {
                signs.push(travel_sign(&o.extent, *height));
            }
            if let ExtrudeDirection2::TwoSides(s) = &o.direction
                && matches!(s.extent, Extent::All { .. })
            {
                signs.push(travel_sign(&s.extent, -1.0));
            }
            if signs.is_empty() {
                return Ok(Vec::new());
            }
            let z = match profiles {
                ProfileSel::Faces(faces) => face_profiles(doc, faces, visible)?.0.z,
                _ => crate::compute::input_sketch(doc, *sketch)?.frame().z,
            };
            Ok(vec![signs.into_iter().map(|s| z * s).collect()])
        }
        _ => Ok(Vec::new()),
    }
}

/// Austritte je Werkzeug aus `tools`; `bodies` sind die Körper nach dem Schritt.
pub(super) fn exits(
    doc: &Document,
    kernel: &AnalyticKernel,
    kind: &FeatureKind,
    visible: &[BodyRef],
    tools: &[Solid],
    bodies: &[Solid],
) -> Result<Vec<Vec<Exit>>, FeatureError> {
    let dirs = directions(doc, kernel, kind, visible)?;
    let of = |(n, tool): (usize, &Solid)| {
        let dirs = dirs.get(n).or(dirs.first().filter(|_| dirs.len() == 1));
        let dirs = dirs.map_or(&[][..], Vec::as_slice);
        dirs.iter()
            .filter_map(|dir| exit(tool, bodies, *dir, kernel.tolerance.linear))
            .collect()
    };
    Ok(tools.iter().enumerate().map(of).collect())
}

fn exit(tool: &Solid, bodies: &[Solid], dir: DVec3, eps: f64) -> Option<Exit> {
    let tags: Vec<&FaceTag> = tool
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .collect();
    let own = |f: &&Face| f.tag.as_ref().is_some_and(|t| tags.contains(&t));
    let deepest = |s: &Solid| {
        let faces = s.faces.iter().map(|(_, f)| f).filter(own);
        Some(depth_range(s, faces, DVec3::ZERO, dir)?.1)
    };
    let depth = bodies.iter().filter_map(deepest).max_by(f64::total_cmp)?;
    // Eben, wenn eine ganze Kante auf dieser Tiefe liegt.
    let flat = bodies.iter().any(|s| {
        s.faces.iter().map(|(_, f)| f).filter(own).any(|f| {
            let loops = std::iter::once(&f.outer).chain(&f.inner);
            loops.flat_map(|l| &l.half_edges).any(|h| {
                let e = &s.edges[h.edge];
                (0..=8).all(|i| {
                    let t = e.t0 + (e.t1 - e.t0) * f64::from(i) / 8.0;
                    (e.curve.point(t).dot(dir) - depth).abs() <= eps
                })
            })
        })
    });
    Some(Exit {
        dir,
        depth: if flat { depth } else { depth + SLACK },
    })
}

/// Kürzt das bewegte Werkzeug `tool` auf die Tiefe des Originals, wo ein Körper aus `bounds`
/// (Hüllen) tiefer reicht.
pub(super) fn shortened(
    kernel: &AnalyticKernel,
    mut tool: Solid,
    exits: &[Exit],
    moves: &[Move],
    bounds: &[(DVec3, DVec3)],
) -> Result<Solid, FeatureError> {
    for e in exits {
        let end = moves
            .iter()
            .fold(e.dir * e.depth, |p, m| m.matrix.transform_point3(p));
        let dir = moves
            .iter()
            .fold(e.dir, |v, m| m.matrix.transform_vector3(v))
            .normalize_or_zero();
        let depth = end.dot(dir);
        let deepest =
            |(lo, hi): &(DVec3, DVec3)| DVec3::select(dir.cmpge(DVec3::ZERO), *hi, *lo).dot(dir);
        if !bounds.iter().any(|b| deepest(b) > depth + 2.0 * SLACK) {
            continue;
        }
        let Some((lo, hi)) = crate::plane_rect::exact_box(&tool, &kernel.tolerance) else {
            continue;
        };
        if deepest(&(lo, hi)) <= depth + kernel.tolerance.linear {
            continue;
        }
        let middle = (lo + hi) / 2.0;
        let foot = middle + dir * (depth - middle.dot(dir));
        let size = (hi - lo).length() + 10.0;
        let rect = Profile {
            outer: ProfileLoop::rectangle(DVec2::splat(-size), DVec2::splat(size)),
            holes: vec![],
        };
        let kernel_error = |e: String| FeatureError::Kernel(e);
        let base = Frame::from_origin_normal(foot, dir);
        let mut rest = kernel
            .extrude(&rect, &base, 2.0 * size)
            .map_err(|e| kernel_error(e.to_string()))?;
        // Der neue Boden heißt wie der alte.
        let cap = cap_tag(&tool, dir);
        let faces: Vec<_> = rest.faces.iter().map(|(f, _)| f).collect();
        for f in faces {
            rest.faces[f].tag.clone_from(&cap);
        }
        tool = kernel
            .boolean(&tool, &rest, BoolOp::Difference)
            .map_err(|e| kernel_error(e.to_string()))?;
    }
    Ok(tool)
}

/// Marke der ebenen Fläche, die das Werkzeug in Richtung `dir` abschließt.
fn cap_tag(tool: &Solid, dir: DVec3) -> Option<FaceTag> {
    let planes = tool.faces.iter().filter_map(|(_, f)| match &f.surface {
        Surface::Plane { frame } if frame.z.cross(dir).length() < 1e-6 => {
            Some((frame.origin.dot(dir), f.tag.clone()))
        }
        _ => None,
    });
    planes.max_by(|a, b| a.0.total_cmp(&b.0))?.1
}
