//! Verjüngte Extrusion: Wie `extrude`, aber jede Kontur wandert mit der Höhe seitlich weg.
//!
//! Vorzeichen wie in Fusion und Inventor: positiver Winkel = der Querschnitt wächst entlang
//! `frame.z` (Außenkontur nach außen, Löcher schrumpfen). Alle Schleifen sind orientiert
//! (außen gegen, Löcher mit dem Uhrzeigersinn); in beiden Fällen heißt „Material wächst“: die
//! Kurve rutscht um `d = h·tan(Winkel)` nach rechts der Laufrichtung.

use crate::error::KernelError;
use crate::extrude::{extrude, side_loop};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::profile::{
    Profile, ProfileLoop, SampledLoop, Segment, check_hole_layout, check_loop_input,
};
use crate::topology::{Edge, Face, FaceTag, HalfEdge, Loop, Solid};
use planora_math::{DVec2, Frame, TAU, Tolerance};

/// Größter zulässiger Betrag des Verjüngungswinkels in Grad.
const MAX_TAPER_DEG: f64 = 89.0;
/// Unterhalb dieses Sinus des Knickwinkels gilt eine Ecke als tangential (glatt).
const TANGENT_EPS: f64 = 1e-7;

/// Versetzte Trägerkurve eines Segments auf Höhe `height`.
enum Offset {
    Line { p: DVec2, dir: DVec2 },
    Circle { c: DVec2, r: f64 },
}

/// Eine Schleife mit Boden- und Deckelgeometrie.
struct Planned {
    /// Ecken am Deckel (Anfang jedes Segments).
    tops: Vec<DVec2>,
    /// Deckelkontur als Schleife (zur Prüfung).
    top: ProfileLoop,
    /// Je Bogen: (Radius am Deckel, Start- und Endwinkel am Deckel); sonst `None`.
    arcs: Vec<Option<(f64, f64, f64)>>,
}

struct LoopEdges {
    bottom: Vec<Id<Edge>>,
    top: Vec<Id<Edge>>,
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Rechte Normale einer Laufrichtung.
fn right(t: DVec2) -> DVec2 {
    DVec2::new(t.y, -t.x)
}

/// Winkel in (−π, π].
fn wrap(a: f64) -> f64 {
    let mut a = a % TAU;
    if a > std::f64::consts::PI {
        a -= TAU;
    } else if a <= -std::f64::consts::PI {
        a += TAU;
    }
    a
}

/// Tangente eines Bogens am Winkel `a` (Laufrichtung nach Vorzeichen des Schwenks).
fn arc_tangent(a: f64, sweep: f64) -> DVec2 {
    DVec2::new(-a.sin(), a.cos()) * sweep.signum()
}

fn nearest(cands: &[DVec2], hint: DVec2) -> Option<DVec2> {
    cands
        .iter()
        .copied()
        .min_by(|a, b| a.distance(hint).total_cmp(&b.distance(hint)))
}

/// Schnitt zweier versetzter Kurven; von mehreren Schnittpunkten gilt der nächste zu `hint`.
fn intersect(a: &Offset, b: &Offset, hint: DVec2) -> Option<DVec2> {
    match (a, b) {
        (Offset::Line { p: pa, dir: da }, Offset::Line { p: pb, dir: db }) => {
            let den = cross(*da, *db);
            if den.abs() < 1e-12 {
                return None;
            }
            Some(*pa + *da * (cross(*pb - *pa, *db) / den))
        }
        (Offset::Line { p, dir }, Offset::Circle { c, r })
        | (Offset::Circle { c, r }, Offset::Line { p, dir }) => {
            let w = *p - *c;
            let bq = w.dot(*dir);
            let disc = bq * bq - (w.dot(w) - r * r);
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            nearest(&[*p + *dir * (-bq + s), *p + *dir * (-bq - s)], hint)
        }
        (Offset::Circle { c: c1, r: r1 }, Offset::Circle { c: c2, r: r2 }) => {
            let dist = c1.distance(*c2);
            if dist < 1e-12 {
                return None;
            }
            let along = (r1 * r1 - r2 * r2 + dist * dist) / (2.0 * dist);
            let h2 = r1 * r1 - along * along;
            if h2 < 0.0 {
                return None;
            }
            let e = (*c2 - *c1) / dist;
            let m = *c1 + e * along;
            let n = DVec2::new(-e.y, e.x) * h2.sqrt();
            nearest(&[m + n, m - n], hint)
        }
    }
}

/// Berechnet die Deckelkontur einer orientierten Schleife (Versatz `d` nach rechts).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn plan_loop(lp: &ProfileLoop, d: f64, tol: &Tolerance) -> Result<Planned, KernelError> {
    if !lp.is_closed(tol) {
        return Err(KernelError::ProfileNotClosed);
    }
    let pts = lp.chain_points();
    let m = lp.segments.len();
    let mut offsets = Vec::with_capacity(m);
    // Anfangs- und Endtangente je Segment.
    let mut tangents = Vec::with_capacity(m);
    for i in 0..m {
        match &lp.segments[i] {
            Segment::Line { .. } => {
                let (a, b) = (pts[i], pts[(i + 1) % m]);
                let len = a.distance(b);
                if !(len > tol.linear) {
                    return Err(KernelError::DegenerateSegment);
                }
                let dir = (b - a) / len;
                offsets.push(Offset::Line {
                    p: a + right(dir) * d,
                    dir,
                });
                tangents.push((dir, dir));
            }
            &Segment::Arc { center, sweep } => {
                let radius = pts[i].distance(center);
                if !(radius > tol.linear) || !(sweep.abs() > tol.angular) {
                    return Err(KernelError::DegenerateSegment);
                }
                // Rechts der Laufrichtung liegt bei Linksbögen außen, bei Rechtsbögen innen.
                let rt = if sweep > 0.0 { radius + d } else { radius - d };
                if !(rt > tol.linear) {
                    return Err(KernelError::TaperTooLarge);
                }
                let rel = pts[i] - center;
                let a0 = rel.y.atan2(rel.x);
                offsets.push(Offset::Circle { c: center, r: rt });
                tangents.push((arc_tangent(a0, sweep), arc_tangent(a0 + sweep, sweep)));
            }
            Segment::Nurbs { .. } => {
                return Err(KernelError::UnsupportedSegment("NURBS".into()));
            }
        }
    }

    // Ecken: glatt = Normalenversatz, sonst Gehrung der versetzten Nachbarn.
    let mut tops = Vec::with_capacity(m);
    for i in 0..m {
        let prev = (i + m - 1) % m;
        let t_prev = tangents[prev].1;
        let t_next = tangents[i].0;
        let naive = pts[i] + right(t_prev) * d;
        if cross(t_prev, t_next).abs() < TANGENT_EPS && t_prev.dot(t_next) > 0.0 {
            tops.push(pts[i] + right(t_next) * d);
        } else {
            // Ebene/Kegel schneiden sich nicht in einer Geraden: keine Näherungskante bauen.
            if matches!(lp.segments[prev], Segment::Arc { .. })
                || matches!(lp.segments[i], Segment::Arc { .. })
            {
                return Err(KernelError::TaperCornerUnsupported);
            }
            let p =
                intersect(&offsets[prev], &offsets[i], naive).ok_or(KernelError::TaperTooLarge)?;
            if !(p.x.is_finite() && p.y.is_finite()) {
                return Err(KernelError::TaperTooLarge);
            }
            tops.push(p);
        }
    }

    // Segmente am Deckel; umgedrehte oder verschwundene Segmente sind zu viel Verjüngung.
    let mut segments = Vec::with_capacity(m);
    let mut arcs = Vec::with_capacity(m);
    for i in 0..m {
        let next = (i + 1) % m;
        match (&lp.segments[i], &offsets[i]) {
            (Segment::Line { .. }, _) => {
                let along = (tops[next] - tops[i]).dot(tangents[i].0);
                if !(along > tol.linear) {
                    return Err(KernelError::TaperTooLarge);
                }
                segments.push(Segment::Line { to: tops[next] });
                arcs.push(None);
            }
            (&Segment::Arc { center, sweep }, &Offset::Circle { r: rt, .. }) => {
                let rel = pts[i] - center;
                let a0 = rel.y.atan2(rel.x);
                let a1 = a0 + sweep;
                let ang = |p: DVec2| (p - center).y.atan2((p - center).x);
                let a0t = a0 + wrap(ang(tops[i]) - a0);
                let a1t = if sweep.abs() >= TAU - 1e-9 {
                    a0t + sweep
                } else {
                    a1 + wrap(ang(tops[next]) - a1)
                };
                let sweep_t = a1t - a0t;
                if !(sweep_t * sweep.signum() > tol.angular) || sweep_t.abs() > TAU + 1e-9 {
                    return Err(KernelError::TaperTooLarge);
                }
                segments.push(Segment::Arc {
                    center,
                    sweep: sweep_t,
                });
                arcs.push(Some((rt, a0t, a1t)));
            }
            _ => return Err(KernelError::TaperTooLarge),
        }
    }
    let top = ProfileLoop {
        start: tops[0],
        segments,
    };
    check_loop_input(&top, tol).map_err(|_| KernelError::TaperTooLarge)?;
    if !top.is_closed(tol) {
        return Err(KernelError::TaperTooLarge);
    }
    Ok(Planned { tops, top, arcs })
}

/// Extrudiert wie `extrude`, aber mit Verjüngungswinkel `taper_deg` (Grad, |Winkel| < 89°).
/// Positiv: der Querschnitt wächst entlang `frame.z`, Löcher schrumpfen. Linien werden zu
/// schrägen Ebenen, Bögen zu Kegeln. Wird eine Kontur dabei zu klein, kehrt sie sich um oder
/// schneidet sich, kommt `TaperTooLarge`. Winkel 0 ist genau `extrude`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn extrude_tapered(
    profile: &Profile,
    frame: &Frame,
    height: f64,
    taper_deg: f64,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    if !(taper_deg.is_finite() && taper_deg.abs() < MAX_TAPER_DEG) {
        return Err(KernelError::InvalidDimension(taper_deg));
    }
    if taper_deg == 0.0 {
        return extrude(profile, frame, height, tol);
    }
    if !frame.is_orthonormal(tol.linear) {
        return Err(KernelError::InvalidFrame);
    }
    if !(height.is_finite() && height > tol.linear) {
        return Err(KernelError::InvalidDimension(height));
    }
    for lp in std::iter::once(&profile.outer).chain(profile.holes.iter()) {
        check_loop_input(lp, tol)?;
    }
    crate::profile::check_self_intersection(profile, tol)?;
    check_hole_layout(profile, tol)?;
    let outer_reversed = profile.outer.signed_area() < 0.0;
    let holes_reversed: Vec<bool> = profile
        .holes
        .iter()
        .map(|h| h.signed_area() > 0.0)
        .collect();
    let profile = profile.try_oriented()?;
    for lp in std::iter::once(&profile.outer).chain(profile.holes.iter()) {
        let area = lp.signed_area();
        if !(area.is_finite() && area.abs() > 1e-12) {
            return Err(KernelError::ZeroAreaProfile);
        }
    }

    let tan = taper_deg.to_radians().tan();
    let d = height * tan;
    let planned_outer = plan_loop(&profile.outer, d, tol)?;
    let planned_holes = profile
        .holes
        .iter()
        .map(|h| plan_loop(h, d, tol))
        .collect::<Result<Vec<_>, _>>()?;

    // Deckelprofil prüfen: Orientierung, Selbstberührung, Lage der Löcher.
    let top_profile = Profile {
        outer: planned_outer.top.clone(),
        holes: planned_holes.iter().map(|p| p.top.clone()).collect(),
    };
    let area_ok = |lp: &ProfileLoop, want_positive: bool| {
        let a = lp.signed_area();
        a.is_finite() && a.abs() > 1e-12 && (a > 0.0) == want_positive
    };
    if !area_ok(&top_profile.outer, true) || !top_profile.holes.iter().all(|h| area_ok(h, false)) {
        return Err(KernelError::TaperTooLarge);
    }
    for lp in std::iter::once(&top_profile.outer).chain(top_profile.holes.iter()) {
        if SampledLoop::new(lp, 64, tol).touches_itself(tol.linear) {
            return Err(KernelError::TaperTooLarge);
        }
    }
    check_hole_layout(&top_profile, tol).map_err(|_| KernelError::TaperTooLarge)?;

    let mut solid = Solid::new();
    let outer = build_loop(
        &mut solid,
        frame,
        height,
        tan,
        &profile.outer,
        &planned_outer,
        tol,
        "",
        outer_reversed,
    )?;
    let holes = profile
        .holes
        .iter()
        .zip(&planned_holes)
        .zip(&holes_reversed)
        .enumerate()
        .map(|(j, ((h, plan), &reversed))| {
            let prefix = format!("Loch {}, ", j + 1);
            build_loop(
                &mut solid, frame, height, tan, h, plan, tol, &prefix, reversed,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    let forward = |edges: &[Id<Edge>]| Loop {
        half_edges: edges
            .iter()
            .map(|&edge| HalfEdge {
                edge,
                forward: true,
            })
            .collect(),
    };
    let backward_reversed = |edges: &[Id<Edge>]| Loop {
        half_edges: edges
            .iter()
            .rev()
            .map(|&edge| HalfEdge {
                edge,
                forward: false,
            })
            .collect(),
    };
    let top_frame = Frame {
        origin: frame.origin + frame.z * height,
        ..*frame
    };
    solid.add_face(Face {
        surface: Surface::Plane { frame: top_frame },
        same_sense: true,
        outer: forward(&outer.top),
        inner: holes.iter().map(|h| forward(&h.top)).collect(),
        patch: None,
        tag: Some(FaceTag {
            origin: 0,
            role: "Deckel".into(),
        }),
    });
    solid.add_face(Face {
        surface: Surface::Plane { frame: *frame },
        same_sense: false,
        outer: backward_reversed(&outer.bottom),
        inner: holes.iter().map(|h| backward_reversed(&h.bottom)).collect(),
        patch: None,
        tag: Some(FaceTag {
            origin: 0,
            role: "Boden".into(),
        }),
    });
    solid.seal();
    Ok(solid)
}

/// Kanten und Wandflächen einer Schleife mit schrägen Wänden (Rollen wie in `extrude`).
#[allow(clippy::too_many_arguments, clippy::neg_cmp_op_on_partial_ord)]
fn build_loop(
    solid: &mut Solid,
    frame: &Frame,
    height: f64,
    tan: f64,
    lp: &ProfileLoop,
    plan: &Planned,
    tol: &Tolerance,
    prefix: &str,
    reversed: bool,
) -> Result<LoopEdges, KernelError> {
    let pts = lp.chain_points();
    let m = lp.segments.len();
    let up = frame.z * height;
    let bottom3: Vec<_> = pts.iter().map(|&p| frame.point_2d(p)).collect();
    let top3: Vec<_> = plan.tops.iter().map(|&p| frame.point_2d(p) + up).collect();
    let bottom_v: Vec<_> = bottom3.iter().map(|&p| solid.add_vertex(p)).collect();
    let top_v: Vec<_> = top3.iter().map(|&p| solid.add_vertex(p)).collect();
    let vertical: Vec<_> = (0..m)
        .map(|i| {
            let v = top3[i] - bottom3[i];
            let len = v.length();
            solid.add_edge(
                Curve::Line {
                    origin: bottom3[i],
                    dir: v / len,
                },
                0.0,
                len,
                bottom_v[i],
                top_v[i],
            )
        })
        .collect();

    let mut edges = LoopEdges {
        bottom: Vec::with_capacity(m),
        top: Vec::with_capacity(m),
    };
    for i in 0..m {
        let next = (i + 1) % m;
        let wall = if reversed { m - i } else { i + 1 };
        let tag = Some(FaceTag {
            origin: 0,
            role: format!("{prefix}Wand {wall}"),
        });
        match &lp.segments[i] {
            Segment::Line { .. } => {
                let (a, b) = (bottom3[i], bottom3[next]);
                let len = a.distance(b);
                let dir = (b - a) / len;
                let len_top = top3[i].distance(top3[next]);
                if !(len_top > tol.linear) {
                    return Err(KernelError::TaperTooLarge);
                }
                let be = solid.add_edge(
                    Curve::Line { origin: a, dir },
                    0.0,
                    len,
                    bottom_v[i],
                    bottom_v[next],
                );
                let te = solid.add_edge(
                    Curve::Line {
                        origin: top3[i],
                        dir,
                    },
                    0.0,
                    len_top,
                    top_v[i],
                    top_v[next],
                );
                // Wand: Richtung dir, „aufwärts“ geneigt um die rechte Normale (nach außen).
                let normal2 = {
                    let t = (pts[next] - pts[i]) / pts[i].distance(pts[next]);
                    right(t)
                };
                let normal3 = frame.x * normal2.x + frame.y * normal2.y;
                let y = (frame.z + normal3 * tan).normalize();
                let side_frame = Frame {
                    origin: a,
                    x: dir,
                    y,
                    z: dir.cross(y),
                };
                solid.add_face(Face {
                    surface: Surface::Plane { frame: side_frame },
                    same_sense: true,
                    outer: side_loop(be, te, vertical[i], vertical[next]),
                    inner: vec![],
                    patch: None,
                    tag,
                });
                edges.bottom.push(be);
                edges.top.push(te);
            }
            &Segment::Arc { center, sweep } => {
                let (rt, a0t, a1t) = plan.arcs[i].ok_or(KernelError::TaperTooLarge)?;
                let radius = pts[i].distance(center);
                let rel = pts[i] - center;
                let a0 = rel.y.atan2(rel.x);
                let a1 = a0 + sweep;
                let circle_frame = Frame {
                    origin: frame.point_2d(center),
                    x: frame.x,
                    y: frame.y,
                    z: frame.z,
                };
                let be = solid.add_edge(
                    Curve::Circle {
                        frame: circle_frame,
                        radius,
                    },
                    a0,
                    a1,
                    bottom_v[i],
                    bottom_v[next],
                );
                let top_circle = Frame {
                    origin: circle_frame.origin + up,
                    ..circle_frame
                };
                let te = solid.add_edge(
                    Curve::Circle {
                        frame: top_circle,
                        radius: rt,
                    },
                    a0t,
                    a1t,
                    top_v[i],
                    top_v[next],
                );
                let all = [a0, a1, a0t, a1t];
                solid.add_face(Face {
                    surface: Surface::Cone {
                        frame: circle_frame,
                        radius,
                        slope: (rt - radius) / height,
                    },
                    same_sense: sweep > 0.0,
                    outer: side_loop(be, te, vertical[i], vertical[next]),
                    inner: vec![],
                    patch: Some(UvRect {
                        u0: all.iter().copied().fold(f64::INFINITY, f64::min),
                        u1: all.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        v0: 0.0,
                        v1: height,
                    }),
                    tag,
                });
                edges.bottom.push(be);
                edges.top.push(te);
            }
            Segment::Nurbs { .. } => {
                return Err(KernelError::UnsupportedSegment("NURBS".into()));
            }
        }
    }
    Ok(edges)
}
