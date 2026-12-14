//! Ebene Fläche eines Körpers als Profil (für Extrudieren von Flächen).

use crate::error::KernelError;
use crate::geometry::{Curve, Surface, nurbs_divisions};
use crate::ids::Id;
use crate::profile::{Profile, ProfileLoop, Segment};
use crate::topology::{Face, Loop, Solid};
use planora_math::nurbs::{NurbsCurve, NurbsError};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::sync::Arc;

/// Stützstellen je Vollkreis bei der Näherung eines Teilstücks einer Freiformkante.
const PIECE_STEPS_PER_TURN: f64 = 64.0;
/// Höchstzahl Stützstellen dafür (der Spline darf nicht mehr Punkte bekommen, als er verträgt).
const MAX_PIECE_POINTS: usize = 1024;

/// Profil einer ebenen Fläche samt Rahmen.
///
/// Der Rahmen hat seinen Ursprung auf der Ebene, `z` ist die äußere Flächennormale (aus dem
/// Körper heraus), `x` die Ebenenachse und `y = z × x`. Die Randschleifen stehen in den
/// Koordinaten dieses Rahmens: Gerade werden `Line`, Kreise und Kreisbögen `Arc`, Ellipsen und
/// Freiformkanten `Nurbs`. Die Schleife mit dem größten Flächeninhalt ist die äußere, die
/// übrigen sind Löcher; das Ergebnis ist ausgerichtet (außen gegen, Löcher im Uhrzeigersinn).
///
/// Fehler: `FaceNotPlanar`, wenn die Fläche keine Ebene ist, sonst die Fehler beim Aufbau der
/// Schleifen.
pub fn planar_face_profile(
    s: &Solid,
    face: Id<Face>,
    _tol: &Tolerance,
) -> Result<(Profile, Frame), KernelError> {
    let f = s.faces.get(face).ok_or(KernelError::DegenerateSegment)?;
    let Surface::Plane { frame: plane } = &f.surface else {
        return Err(KernelError::FaceNotPlanar);
    };
    let z = if f.same_sense { plane.z } else { -plane.z };
    let frame = Frame {
        origin: plane.origin,
        x: plane.x,
        y: z.cross(plane.x),
        z,
    };
    let mut loops = Vec::new();
    for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
        loops.push(loop_to_profile(s, lp, &frame)?);
    }
    let big = loops
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.signed_area().abs().total_cmp(&b.1.signed_area().abs()))
        .map(|(i, _)| i)
        .ok_or(KernelError::DegenerateSegment)?;
    let outer = loops.remove(big);
    let profile = Profile {
        outer,
        holes: loops,
    }
    .try_oriented()?;
    Ok((profile, frame))
}

fn local2(frame: &Frame, p: DVec3) -> DVec2 {
    let l = frame.to_local(p);
    DVec2::new(l.x, l.y)
}

fn nurbs_err(e: NurbsError) -> KernelError {
    KernelError::InvalidCurve(e.to_string())
}

/// Schleife der Fläche in Koordinaten des Rahmens.
fn loop_to_profile(s: &Solid, lp: &Loop, frame: &Frame) -> Result<ProfileLoop, KernelError> {
    let first = lp
        .half_edges
        .first()
        .ok_or(KernelError::DegenerateSegment)?;
    let start = local2(frame, s.vertices[s.half_edge_start(*first)].point);
    let mut segments = Vec::with_capacity(lp.half_edges.len());
    for he in &lp.half_edges {
        let e = &s.edges[he.edge];
        let to = s.vertices[s.half_edge_end(*he)].point;
        let sign = if he.forward { 1.0 } else { -1.0 };
        let seg = match &e.curve {
            Curve::Line { .. } => Segment::Line {
                to: local2(frame, to),
            },
            Curve::Circle { frame: cf, .. } => {
                // Der Kreis läuft gegen den Uhrzeigersinn um `cf.z`; im Rahmen kehrt sich das um,
                // wenn die Achsen gegeneinander zeigen.
                let side = if cf.z.dot(frame.z) >= 0.0 { 1.0 } else { -1.0 };
                Segment::Arc {
                    center: local2(frame, cf.origin),
                    sweep: (e.t1 - e.t0) * sign * side,
                }
            }
            Curve::Ellipse {
                frame: cf,
                major,
                minor,
            } => {
                let map = |v: DVec3| DVec3::new(v.dot(frame.x), v.dot(frame.y), 0.0);
                let (start_t, sweep) = if he.forward {
                    (e.t0, e.t1 - e.t0)
                } else {
                    (e.t1, e.t0 - e.t1)
                };
                let c = NurbsCurve::elliptic_arc(
                    map(cf.origin - frame.origin),
                    map(cf.x * *major),
                    map(cf.y * *minor),
                    start_t,
                    sweep,
                )
                .map_err(nurbs_err)?;
                Segment::Nurbs { curve: Arc::new(c) }
            }
            Curve::Nurbs(c) => Segment::Nurbs {
                curve: Arc::new(nurbs_piece(c, e.t0, e.t1, he.forward, frame)?),
            },
        };
        segments.push(seg);
    }
    Ok(ProfileLoop { start, segments })
}

/// Freiformkante `t0 … t1` als ebene Kurve im Rahmen (`z = 0`), in Durchlaufrichtung. Die ganze
/// Kurve wird genau umgerechnet (Kontrollpunkte); ein Teilstück wird durch einen natürlichen
/// kubischen Spline durch Kurvenpunkte angenähert.
fn nurbs_piece(
    c: &NurbsCurve,
    t0: f64,
    t1: f64,
    forward: bool,
    frame: &Frame,
) -> Result<NurbsCurve, KernelError> {
    let flat = |p: DVec3| {
        let l = frame.to_local(p);
        DVec3::new(l.x, l.y, 0.0)
    };
    let (d0, d1) = c.domain();
    let eps = 1e-9 * (d1 - d0);
    let whole = (t0 - d0).abs() <= eps && (t1 - d1).abs() <= eps;
    let curve = if whole {
        let flat_curve = c.transformed(flat).map_err(nurbs_err)?;
        if forward {
            flat_curve
        } else {
            flat_curve.reversed().map_err(nurbs_err)?
        }
    } else {
        let n = nurbs_divisions(c, t0, t1, TAU / PIECE_STEPS_PER_TURN).clamp(2, MAX_PIECE_POINTS);
        let at = |i: usize| {
            let k = if forward { i } else { n - i };
            t0 + (t1 - t0) * k as f64 / n as f64
        };
        let points: Vec<DVec3> = (0..=n).map(|i| flat(c.point(at(i)))).collect();
        let params: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
        NurbsCurve::natural_cubic(&points, &params).map_err(nurbs_err)?
    };
    Ok(curve)
}
