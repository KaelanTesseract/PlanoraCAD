//! Abgerundete Wand außen (Restpunkte 5.6), Stück für Stück gebaut: über jeder Fläche ihr Versatz,
//! um jede scharfe Kante ein Rohr, um jede Ecke eine Kugel. Alle Ränder sind aus der alten Haut
//! bekannt, keine Fläche wird geschnitten. So gelingen auch Ecken, an denen Rohre um Freiformkanten
//! enden; die kann das Runden ([`crate::blend`]) nicht.
//!
//! `Ok(None)`: Der Körper hat eine einspringende Kante oder Ähnliches. Öffnungen kennt der Bau
//! nicht; sie schneidet [`super::shell`] danach hinein.

use super::carrier::smooth_between;
use super::error::FaceOpError;
use super::rebuild::Rebuild;
use super::shell::{ball_frame, offset_edge, opens, own_tag, patch_at, pipe};
use crate::blend::overlap::{Crossing, crossing};
use crate::blend::topo::outward_normal;
use crate::boolean::{Piece, Seg, budget, check_freeform_result, pipeline_tol, reverse_loop, sew};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, Vertex, edge_uses};
use crate::validate::validate_with;
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::collections::HashMap;

/// So genau (mm) treffen Rohr und Rand ihre gedachte Lage.
const FIT: f64 = 1e-6;
/// Mehr Stücke bekommt ein Rohr nicht.
const MAX_SPANS: usize = 1024;
/// So nah (mm) liegen zwei Enden, die zusammengehören.
const SAME: f64 = 1e-5;

/// Eine Kante der Haut mit ihren versetzten Rändern.
struct Rim {
    /// Fläche, die sie vorwärts benutzt, und die andere.
    faces: [Id<Face>; 2],
    /// Rand auf jeder der beiden, in Richtung der alten Kante.
    segs: [Seg; 2],
    /// Um die Kante liegt ein Rohr.
    open: bool,
}

pub(super) fn round_out(
    solid: &Solid,
    t: f64,
    prefix: &str,
    tol: &Tolerance,
) -> Result<Option<Solid>, FaceOpError> {
    let uses = edge_uses(solid);
    let mut rims: HashMap<Id<Edge>, Rim> = HashMap::new();
    let mut pieces: Vec<Piece> = Vec::new();
    for (id, e) in solid.edges.iter() {
        budget::check()?;
        let [(f, i, j), (g, ..)] = uses[id.index()][..] else {
            return Ok(None);
        };
        if f == g || e.is_point() {
            return Ok(None);
        }
        let face = &solid.faces[f];
        let first = std::iter::once(&face.outer)
            .chain(&face.inner)
            .nth(i)
            .is_some_and(|l| l.half_edges[j].forward);
        let faces = if first { [f, g] } else { [g, f] };
        let [a, b] = faces;
        let normal = |f: Id<Face>, p: DVec3| outward_normal(&solid.faces[f], p);
        let smooth = smooth_between(solid, id, a, b, tol);
        // Welche Fläche den Rand bestimmt, und ob ein Rohr entsteht.
        let (by, open) = if smooth {
            ([a, a], false)
        } else if opens(solid, id, a, b, 1.0) {
            ([a, b], true)
        } else {
            return Ok(None);
        };
        let ends = |f| [0.0, 0.5, 1.0].map(|s| normal(f, e.curve.point(e.t0 + (e.t1 - e.t0) * s)));
        let exact = |f| offset_edge(e, ends(f), t, tol).flatten();
        let lines = match (exact(by[0]), exact(by[1])) {
            (Some(x), Some(y)) if !open || pipe(e, t).is_some() => Some([x, y]),
            _ => None,
        };
        let (lines, surface) = match lines {
            Some(l) => (l, None),
            None => {
                let Some(c) = canal(e, t, open, &|p| by.map(|f| normal(f, p)))? else {
                    return Ok(None);
                };
                c
            }
        };
        let segs = lines.map(|c| Seg::new(c, e.t0, e.t1));
        if open {
            let (p, q) = (e.curve.point(e.t0), e.curve.point(e.t1));
            let (sa, sb) = (&segs[0], &segs[1]);
            let (Some(from), Some(to)) =
                (arc(p, sa.start(), sb.start()), arc(q, sb.end(), sa.end()))
            else {
                return Ok(None);
            };
            let mut outer = vec![from, sb.clone(), to];
            outer.extend(reverse_loop(std::slice::from_ref(sa)));
            let tube = surface.or_else(|| {
                let tube = pipe(e, t)?;
                let patch = patch_at(&tube, e, t);
                Some((tube, patch))
            });
            let Some((surface, domain)) = tube else {
                return Ok(None);
            };
            // Mitte des Rohrs: Zeigt die Flächennormale dort nach außen?
            let m = e.curve.point(0.5 * (e.t0 + e.t1));
            let away = (normal(a, m) + normal(b, m)).normalize();
            let (u, v) = surface.project(m + away * t);
            pieces.push(Piece {
                same_sense: surface.normal(u, v).dot(away) > 0.0,
                surface,
                domain: Some(domain),
                outer,
                holes: vec![],
                tag: Some(own_tag("kante", &[&solid.faces[a], &solid.faces[b]])),
                source: None,
            });
        }
        rims.insert(id, Rim { faces, segs, open });
    }
    // Die Flächen selbst.
    let shift = |_: Id<Face>| t;
    let tag = |_: Id<Face>| None;
    let build = Rebuild::new(solid, &shift, &tag, tol);
    for (id, f) in solid.faces.iter() {
        let mut loops = Vec::new();
        for l in std::iter::once(&f.outer).chain(&f.inner) {
            let mut run: Vec<Seg> = Vec::new();
            for h in &l.half_edges {
                let rim = &rims[&h.edge];
                let seg = rim.segs[usize::from(rim.faces[0] != id)].clone();
                if h.forward {
                    run.push(seg);
                } else {
                    run.extend(reverse_loop(&[seg]));
                }
            }
            for i in 0..run.len() {
                if run[i].end().distance(run[(i + 1) % run.len()].start()) > SAME {
                    return Ok(None);
                }
            }
            loops.push(run);
        }
        let points: Vec<DVec3> = loops
            .iter()
            .flatten()
            .flat_map(|s| (0..8).map(|i| s.at(f64::from(i) / 8.0)))
            .collect();
        let (surface, domain) = build.carrier(id, &points)?;
        let mut loops = loops.into_iter();
        pieces.push(Piece {
            surface,
            same_sense: f.same_sense,
            domain,
            outer: loops.next().unwrap_or_default(),
            holes: loops.collect(),
            tag: Some(own_tag(prefix, &[f])),
            source: None,
        });
    }
    for (id, v) in solid.vertices.iter() {
        match ball(solid, id, v, t, &rims) {
            Ball::None => {}
            Ball::Piece(p) => pieces.push(*p),
            Ball::Unknown => return Ok(None),
        }
    }
    apart(&pieces, tol)?;
    let out = sew(pieces, tol).map_err(|_| FaceOpError::RoundEdge)?;
    validate_with(&out, tol).map_err(|_| FaceOpError::RoundEdge)?;
    if out
        .faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
    {
        check_freeform_result(&out, tol)?;
    }
    Ok(Some(out))
}

enum Ball {
    None,
    Piece(Box<Piece>),
    Unknown,
}

/// Das Kugelstück um die Ecke `v`, berandet von den Enden der Rohre.
fn ball(solid: &Solid, id: Id<Vertex>, v: &Vertex, t: f64, rims: &HashMap<Id<Edge>, Rim>) -> Ball {
    let mut arcs: Vec<Seg> = Vec::new();
    let mut faces: Vec<Id<Face>> = Vec::new();
    for (eid, e) in solid.edges.iter() {
        let Some(rim) = rims.get(&eid) else { continue };
        for (at, start) in [(e.start, true), (e.end, false)] {
            if at != id {
                continue;
            }
            faces.extend(rim.faces);
            if !rim.open {
                continue;
            }
            let [a, b] = &rim.segs;
            // Gegenläufig zum Rohr.
            let bow = if start {
                arc(v.point, b.start(), a.start())
            } else {
                arc(v.point, a.end(), b.end())
            };
            let Some(bow) = bow else { return Ball::Unknown };
            arcs.push(bow);
        }
    }
    if arcs.is_empty() {
        return Ball::None;
    }
    let mut outer = vec![arcs.swap_remove(0)];
    while !arcs.is_empty() {
        let end = outer[outer.len() - 1].end();
        let Some(i) = arcs.iter().position(|s| s.start().distance(end) <= SAME) else {
            return Ball::Unknown;
        };
        outer.push(arcs.swap_remove(i));
    }
    if outer[outer.len() - 1].end().distance(outer[0].start()) > SAME {
        return Ball::Unknown;
    }
    // Zwei Rohre, die glatt ineinander übergehen, teilen ihren Bogen.
    if let [a, b] = &outer[..] {
        return match a.at(0.5).distance(b.at(0.5)) <= SAME {
            true => Ball::None,
            false => Ball::Unknown,
        };
    }
    faces.sort_by_key(|f| f.index());
    faces.dedup();
    let faces: Vec<&Face> = faces.iter().map(|f| &solid.faces[*f]).collect();
    let toward: DVec3 = outer.iter().map(|s| s.at(0.5) - v.point).sum();
    Ball::Piece(Box::new(Piece {
        surface: Surface::Sphere {
            frame: ball_frame(v.point, toward),
            radius: t,
        },
        same_sense: true,
        domain: Some(UvRect {
            u0: 0.0,
            u1: TAU,
            v0: -0.25 * TAU,
            v1: 0.25 * TAU,
        }),
        outer,
        holes: vec![],
        tag: Some(own_tag("ecke", &faces)),
        source: None,
    }))
}

/// Der kurze Bogen um `center` von `p` nach `q`.
fn arc(center: DVec3, p: DVec3, q: DVec3) -> Option<Seg> {
    let (x, y) = (p - center, q - center);
    let z = x.cross(y).try_normalize()?;
    let frame = Frame {
        origin: center,
        x: x.normalize(),
        y: z.cross(x.normalize()),
        z,
    };
    let radius = x.length();
    Some(Seg::new(
        Curve::Circle { frame, radius },
        0.0,
        x.angle_between(y),
    ))
}

/// Beide Ränder und das Rohr mit seinem Bereich.
type Tube = ([Curve; 2], Option<(Surface, UvRect)>);
/// Die drei Steuerreihen des Rohrquerschnitts, homogen: Rand, Mitte samt Gewicht, Rand.
type Row = [(DVec3, f64); 3];

/// Rohr um eine beliebige Kante zwischen den Normalen `normals` ihrer Flächen: längs kubisch, quer
/// genaue Kreisbögen. An einer glatten Kante (`open` falsch) nur die Ränder.
fn canal(
    e: &Edge,
    t: f64,
    open: bool,
    normals: &dyn Fn(DVec3) -> [DVec3; 2],
) -> Result<Option<Tube>, FaceOpError> {
    let (lo, hi) = (e.t0.min(e.t1), e.t0.max(e.t1));
    let row = |s: f64| -> Row {
        let c = e.curve.point(s);
        let [a, b] = normals(c);
        let width = 1.0 + a.dot(b);
        let w = (0.5 * width).max(0.0).sqrt();
        let mid = c + (a + b) * (t / width);
        [(c + a * t, 1.0), (mid * w, w), (c + b * t, 1.0)]
    };
    let h = (hi - lo) * 1e-5;
    // Ableitung zweiter Ordnung; am Ende einseitig.
    let slope = |s: f64| -> Row {
        let mix = |parts: [(f64, f64); 3]| {
            let rows = parts.map(|(at, by)| (row(at), by));
            std::array::from_fn(|k| {
                let sum = |g: &dyn Fn(&(DVec3, f64)) -> DVec3| {
                    rows.iter().map(|(r, by)| g(&r[k]) * *by).sum::<DVec3>()
                };
                let w = rows.iter().map(|(r, by)| r[k].1 * by).sum::<f64>();
                (sum(&|x| x.0) / (2.0 * h), w / (2.0 * h))
            })
        };
        if s - h < lo {
            mix([(s, -3.0), (s + h, 4.0), (s + 2.0 * h, -1.0)])
        } else if s + h > hi {
            mix([(s, 3.0), (s - h, -4.0), (s - 2.0 * h, 1.0)])
        } else {
            mix([(s + h, 1.0), (s - h, -1.0), (s, 0.0)])
        }
    };
    let mut nodes: Vec<f64> = (0..=8)
        .map(|i| lo + (hi - lo) * f64::from(i) / 8.0)
        .collect();
    nodes[8] = hi;
    if let Curve::Nurbs(c) = &e.curve {
        let small = 1e-6 * (hi - lo);
        for k in c.knots().knots() {
            if *k > lo && *k < hi && nodes.iter().all(|n| (n - k).abs() > small) {
                nodes.push(*k);
            }
        }
        nodes.sort_by(f64::total_cmp);
    }
    let node = |s: f64| (s, row(s), slope(s));
    let mut done = vec![node(lo)];
    let mut todo: Vec<_> = nodes[1..].iter().rev().map(|s| node(*s)).collect();
    while let Some(next) = todo.last() {
        budget::check()?;
        let last = &done[done.len() - 1];
        let good = [0.25, 0.5, 0.75].iter().all(|x| {
            let step = next.0 - last.0;
            let want = row(last.0 + step * x);
            let near = [
                (1.0 + 2.0 * x) * (1.0 - x) * (1.0 - x),
                step * x * (1.0 - x) * (1.0 - x),
                x * x * (3.0 - 2.0 * x),
                step * x * x * (x - 1.0),
            ];
            (0..3).all(|k| {
                let parts = [last.1[k], last.2[k], next.1[k], next.2[k]];
                let p: DVec3 = parts.iter().zip(near).map(|(q, f)| q.0 * f).sum();
                let w: f64 = parts.iter().zip(near).map(|(q, f)| q.1 * f).sum();
                (p / w).distance(want[k].0 / want[k].1) <= FIT
            })
        });
        if good {
            done.extend(todo.pop());
        } else {
            let middle = node(0.5 * (last.0 + next.0));
            todo.push(middle);
        }
        if done.len() + todo.len() > MAX_SPANS {
            return Ok(None);
        }
    }
    let end = done.len() - 1;
    let mut knots = vec![lo; 4];
    let mut rows: Vec<Row> = Vec::new();
    for (i, (s, r, d)) in done.iter().enumerate() {
        let shifted = |by: f64| -> Row {
            std::array::from_fn(|k| (r[k].0 + d[k].0 * by, r[k].1 + d[k].1 * by))
        };
        rows.push(if i > 0 {
            shifted((done[i - 1].0 - s) / 3.0)
        } else {
            *r
        });
        rows.push(if i < end {
            shifted((done[i + 1].0 - s) / 3.0)
        } else {
            *r
        });
        if i > 0 && i < end {
            knots.extend([*s, *s]);
        }
    }
    knots.extend([hi; 4]);
    let bad = |_| FaceOpError::RoundEdge;
    let border = |k: usize| {
        let control = rows.iter().map(|r| r[k].0).collect::<Vec<_>>();
        let weights = vec![1.0; control.len()];
        NurbsCurve::new(3, knots.clone(), control, weights).map(Curve::nurbs)
    };
    let borders = [border(0).map_err(bad)?, border(2).map_err(bad)?];
    if !open {
        return Ok(Some((borders, None)));
    }
    let surface = NurbsSurface::new(
        3,
        2,
        knots.clone(),
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        rows.len(),
        3,
        rows.iter().flatten().map(|(p, w)| *p / *w).collect(),
        rows.iter().flatten().map(|(_, w)| *w).collect(),
    )
    .map_err(bad)?;
    let surface = Surface::nurbs(surface, false, false).map_err(|_| FaceOpError::RoundEdge)?;
    let patch = UvRect {
        u0: lo,
        u1: hi,
        v0: 0.0,
        v1: 1.0,
    };
    Ok(Some((borders, Some((surface, patch)))))
}

/// Stücke, die nicht aneinander grenzen, treffen sich nicht.
fn apart(pieces: &[Piece], tol: &Tolerance) -> Result<(), FaceOpError> {
    let free = pieces
        .iter()
        .any(|p| matches!(p.surface, Surface::Nurbs(_)));
    let wide = pipeline_tol(tol, free);
    let ends: Vec<Vec<DVec3>> = pieces
        .iter()
        .map(|p| {
            let all = p.outer.iter().chain(p.holes.iter().flatten());
            all.map(Seg::start).collect()
        })
        .collect();
    let beside = |i: usize, j: usize| {
        let near = |p: &DVec3| ends[j].iter().any(|q| p.distance(*q) <= SAME);
        i != j && ends[i].iter().any(near)
    };
    for i in 0..pieces.len() {
        for j in 0..i {
            if beside(i, j) {
                continue;
            }
            budget::check()?;
            let clear = match crossing(&pieces[i], &pieces[j], tol, &wide) {
                Crossing::Clear => true,
                Crossing::Hit => false,
                // Zwischen beiden liegt nur ein schmales Stück, an das sie glatt anschließen. Die
                // Schale misst den Abstand danach noch nach.
                Crossing::Unknown => (0..pieces.len()).any(|k| beside(i, k) && beside(j, k)),
            };
            if !clear {
                return Err(FaceOpError::Topology);
            }
        }
    }
    Ok(())
}
