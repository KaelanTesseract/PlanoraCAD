//! Umriss einer Freiformfläche in Ansichtsrichtung (Restpunkte 5.9): die Linien, an denen ihre
//! Normale quer zur Richtung steht.
//!
//! Ein Raster über den Parameterbereich findet die Vorzeichenwechsel; ihre Lage wird genau gerechnet
//! und zu Kurven verbunden. Reicht das Raster nicht, wird es feiner. Linien, die sich kreuzen oder
//! eine Fläche füllen, sind ein Fehler.

use super::error::FaceOpError;
use crate::geometry::{Curve, Surface};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_i18n::tr;
use planora_math::DVec3;
use planora_math::nurbs::NurbsCurve;
use std::collections::HashMap;

/// So viele Zellen hat das Raster je Richtung mindestens und höchstens.
const CELLS: usize = 32;
const MAX_CELLS: usize = 512;
/// Knickt ein Umriss zwischen zwei Zellen stärker (Kosinus), ist das Raster zu grob, oder zwei
/// Umrisse kreuzen sich dort.
const KINK: f64 = 0.8;
/// Darunter gilt der Sinus zur Ansichtsrichtung als null.
const ZERO: f64 = 1e-10;
/// So genau (mm) folgt die Kurve dem Umriss.
const FIT: f64 = 1e-6;
/// So weit (mm) darf sie zwischen ihren Stützpunkten danebenliegen.
const OFF: f64 = 5e-6;
/// Stützpunkte je Kurve; längere Umrisse werden geteilt.
const PER_CURVE: usize = 200;

type Uv = (f64, f64);

fn unclear() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-silhouette-surface"))
}

/// Laufen alle Linien einer Richtung gerade und gleich? Dann ihre Richtung (Länge 1).
pub(super) fn straight(d: &NurbsSurfaceData, along_v: bool) -> Option<DVec3> {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let at = |a: f64, b: f64, i: usize, n: usize| a + (b - a) * i as f64 / n as f64;
    let p = |i: usize, j: usize| match along_v {
        true => d.point(at(u0, u1, i, 64), at(v0, v1, j, 4)),
        false => d.point(at(u0, u1, j, 4), at(v0, v1, i, 64)),
    };
    let dir = (p(0, 4) - p(0, 0)).try_normalize()?;
    let runs = |i: usize| {
        let a = p(i, 0);
        let size = (p(i, 4) - a).length();
        let on = |j: usize| (p(i, j) - a).cross(dir).length() < 1e-9 * size;
        size > 0.0 && (p(i, 4) - a).dot(dir) > 0.0 && (1..=4).all(on)
    };
    (0..=64).all(runs).then_some(dir)
}

/// Steht die gezogene Fläche ganz längs `view`? Dann ist es die Richtung v (`true`) oder u.
pub(super) fn ruling(d: &NurbsSurfaceData, view: DVec3) -> Option<bool> {
    let along = |v: &bool| straight(d, *v).is_some_and(|r| r.cross(view).length() < 1e-9);
    [true, false].into_iter().find(along)
}

struct Field<'a> {
    d: &'a NurbsSurfaceData,
    view: DVec3,
    range: (Uv, Uv),
    wrap: (bool, bool),
}

impl Field<'_> {
    fn raw(&self, (u, v): Uv) -> f64 {
        let (u, v) = self.d.wrap(u, v);
        self.d.normal(u, v).dot(self.view)
    }

    fn at(&self, p: Uv) -> f64 {
        let g = self.raw(p);
        if g.abs() < ZERO { 0.0 } else { g }
    }

    fn point(&self, (u, v): Uv) -> DVec3 {
        let (u, v) = self.d.wrap(u, v);
        self.d.point(u, v)
    }

    /// Liegt die Stelle an einem Pol?
    fn polar(&self, p: &Uv) -> bool {
        let (_, (v0, v1)) = self.range;
        let near = |q: &f64| (p.1 - q).abs() < 1e-7 * (v1 - v0);
        self.d.poles_v().iter().any(near)
    }

    /// Nullstelle zwischen zwei Stellen mit verschiedener Seite.
    fn root(&self, mut a: Uv, mut b: Uv) -> Uv {
        let side = self.at(a) >= 0.0;
        for _ in 0..70 {
            let m = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
            if (self.at(m) >= 0.0) == side {
                a = m;
            } else {
                b = m;
            }
        }
        (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1))
    }

    /// Nächste Nullstelle bei `p`, höchstens um `room` entfernt.
    fn settle(&self, p: Uv, room: Uv) -> Option<Uv> {
        let ((u0, u1), (v0, v1)) = self.range;
        let (hu, hv) = (room.0 * 1e-4, room.1 * 1e-4);
        let clamp = |p: Uv| {
            let u = if self.wrap.0 { p.0 } else { p.0.clamp(u0, u1) };
            let v = if self.wrap.1 { p.1 } else { p.1.clamp(v0, v1) };
            (u, v)
        };
        let mut q = p;
        for _ in 0..30 {
            let g = self.raw(q);
            // In Einheiten der Zelle, damit beide Richtungen gleich zählen.
            let slope = |a: Uv, b: Uv, h: f64| {
                let (a, b) = (clamp(a), clamp(b));
                let step = ((b.0 - a.0) / hu.max(f64::MIN_POSITIVE))
                    .abs()
                    .max((b.1 - a.1).abs() / hv);
                (self.raw(b) - self.raw(a)) / step.max(1e-9) * h
            };
            let gu = slope((q.0 - hu, q.1), (q.0 + hu, q.1), 1e4);
            let gv = slope((q.0, q.1 - hv), (q.0, q.1 + hv), 1e4);
            let size = gu * gu + gv * gv;
            if size <= 0.0 {
                return None;
            }
            let next = clamp((q.0 - room.0 * g * gu / size, q.1 - room.1 * g * gv / size));
            let step = ((next.0 - q.0) / room.0)
                .abs()
                .max(((next.1 - q.1) / room.1).abs());
            q = next;
            if step < 1e-11 || self.raw(q).abs() < 1e-14 {
                break;
            }
        }
        let far = ((q.0 - p.0) / room.0)
            .abs()
            .max(((q.1 - p.1) / room.1).abs());
        (far <= 1.0 && self.raw(q).abs() < 1e-9).then_some(q)
    }
}

/// Umrisslinien der ganzen Fläche `d`.
pub(super) fn free_outline(d: &NurbsSurfaceData, view: DVec3) -> Result<Vec<Curve>, FaceOpError> {
    let field = Field {
        d,
        view: view.normalize(),
        range: d.surface().domain(),
        wrap: (d.is_periodic_u(), d.is_periodic_v()),
    };
    let spans = |knots: &[f64], (lo, hi): Uv| {
        let mut k: Vec<f64> = knots
            .iter()
            .copied()
            .filter(|k| *k > lo && *k < hi)
            .collect();
        k.insert(0, lo);
        k.push(hi);
        k.dedup_by(|b, a| *b - *a < 1e-9 * (hi - lo));
        // Der Rand bleibt genau.
        let last = k.len() - 1;
        k[last] = hi;
        k
    };
    let s = d.surface();
    let (ku, kv) = (
        spans(s.knots_u().knots(), field.range.0),
        spans(s.knots_v().knots(), field.range.1),
    );
    let mut fine = 1;
    loop {
        crate::boolean::budget::check()?;
        let split = |k: &[f64]| -> Vec<f64> {
            let n = CELLS.div_ceil(k.len() - 1) * fine;
            let mut out: Vec<f64> = k
                .windows(2)
                .flat_map(|w| (0..n).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / n as f64))
                .collect();
            out.push(k[k.len() - 1]);
            out
        };
        let (us, vs) = (split(&ku), split(&kv));
        if us.len().max(vs.len()) > MAX_CELLS + 1 {
            return Err(unclear());
        }
        if let Some(chains) = trace(&field, &us, &vs)?
            && !chains.iter().any(|c| kinked(&field, c))
        {
            let mut out = Vec::new();
            for c in chains {
                out.extend(curves(&field, &c)?);
            }
            return Ok(out);
        }
        fine *= 2;
    }
}

fn kinked(f: &Field<'_>, chain: &[Uv]) -> bool {
    let mut points: Vec<(DVec3, bool)> = Vec::new();
    for p in chain {
        let at = f.point(*p);
        if points.last().is_none_or(|l| l.0.distance(at) > 1e-7) {
            points.push((at, f.polar(p)));
        }
    }
    points.windows(3).any(|w| {
        let (a, b) = (w[1].0 - w[0].0, w[2].0 - w[1].0);
        !w[1].1 && a.normalize().dot(b.normalize()) < KINK
    })
}

/// Ein Umriss im Parameterbereich; geschlossen, wenn Anfang und Ende (bis auf Perioden) gleich sind.
type Chain = Vec<Uv>;

/// Kante des Rasters von Knoten `(i, j)` in Richtung u oder v.
type GridEdge = (usize, usize, bool);

/// Verbindet die Nullstellen des Rasters. `None`: Es ist zu grob.
fn trace(f: &Field<'_>, us: &[f64], vs: &[f64]) -> Result<Option<Vec<Chain>>, FaceOpError> {
    let (nu, nv) = (us.len() - 1, vs.len() - 1);
    let values: Vec<Vec<f64>> = us
        .iter()
        .map(|u| vs.iter().map(|v| f.at((*u, *v))).collect())
        .collect();
    // Perioden: Die letzte Reihe ist die erste.
    let (iu, iv) = (
        |i: usize| if f.wrap.0 && i == nu { 0 } else { i },
        |j: usize| if f.wrap.1 && j == nv { 0 } else { j },
    );
    let value = |i: usize, j: usize| values[iu(i)][iv(j)];
    let mut roots: HashMap<GridEdge, Uv> = HashMap::new();
    let mut links: HashMap<GridEdge, Vec<GridEdge>> = HashMap::new();
    for i in 0..nu {
        for j in 0..nv {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let g = corners.map(|(i, j)| value(i, j));
            if g.iter().all(|g| *g == 0.0) {
                return Err(unclear());
            }
            let at = |x: f64, y: f64| {
                let u = us[i] + (us[i + 1] - us[i]) * x;
                (u, vs[j] + (vs[j + 1] - vs[j]) * y)
            };
            let side = g.map(|g| g >= 0.0);
            let (lo, hi) = g
                .iter()
                .fold((f64::MAX, f64::MIN), |(l, h), g| (l.min(*g), h.max(*g)));
            if side.iter().all(|s| *s == side[0]) {
                // Dicht an null: Liegt ein Umriss ganz in der Zelle?
                let least = lo.abs().min(hi.abs());
                let hidden = |k: usize| {
                    let p = at((k % 5) as f64 / 4.0, (k / 5) as f64 / 4.0);
                    let g = f.at(p);
                    g != 0.0 && (g > 0.0) != side[0]
                };
                if least <= 2.0 * (hi - lo) && (0..25).any(hidden) {
                    return Ok(None);
                }
                continue;
            }
            let edges: [GridEdge; 4] = [
                (iu(i), iv(j), true),
                (iu(i + 1), iv(j), false),
                (iu(i), iv(j + 1), true),
                (iu(i), iv(j), false),
            ];
            let ends = [
                ((0.0, 0.0), (1.0, 0.0)),
                ((1.0, 0.0), (1.0, 1.0)),
                ((0.0, 1.0), (1.0, 1.0)),
                ((0.0, 0.0), (0.0, 1.0)),
            ];
            let changes = [(0, 1), (1, 2), (3, 2), (0, 3)].map(|(a, b)| side[a] != side[b]);
            let hit: Vec<usize> = (0..4).filter(|k| changes[*k]).collect();
            for k in &hit {
                let (a, b) = ends[*k];
                roots
                    .entry(edges[*k])
                    .or_insert_with(|| f.root(at(a.0, a.1), at(b.0, b.1)));
            }
            let pairs = match hit[..] {
                [a, b] => vec![(a, b)],
                _ => {
                    let middle = f.raw(at(0.5, 0.5));
                    if middle.abs() < 1e-7 {
                        return Err(unclear());
                    }
                    // Die Mitte gehört zur Ecke 0 oder nicht.
                    match (middle > 0.0) == side[0] {
                        true => vec![(0, 1), (2, 3)],
                        false => vec![(0, 3), (1, 2)],
                    }
                }
            };
            for (a, b) in pairs {
                links.entry(edges[a]).or_default().push(edges[b]);
                links.entry(edges[b]).or_default().push(edges[a]);
            }
        }
    }
    let mut keys: Vec<GridEdge> = roots.keys().copied().collect();
    // Offene Ketten zuerst.
    keys.sort_by_key(|k| (links[k].len(), *k));
    let mut chains = Vec::new();
    let mut used: HashMap<GridEdge, bool> = HashMap::new();
    for start in keys {
        if used.contains_key(&start) {
            continue;
        }
        used.insert(start, true);
        let mut run = vec![start];
        let mut now = start;
        while let Some(next) = links[&now].iter().find(|n| !used.contains_key(*n)) {
            now = *next;
            used.insert(now, true);
            run.push(now);
        }
        if run.len() > 2 && links[&now].contains(&start) && links[&start].len() > 1 {
            run.push(start);
        }
        // Über die Naht hinweg stetig weiterzählen.
        let (pu, pv) = (us[nu] - us[0], vs[nv] - vs[0]);
        let near = |x: f64, to: f64, p: f64, on: bool| match on {
            true => x - ((x - to) / p).round() * p,
            false => x,
        };
        let mut chain: Chain = Vec::new();
        for k in run {
            let (mut u, mut v) = roots[&k];
            if let Some(last) = chain.last() {
                u = near(u, last.0, pu, f.wrap.0);
                v = near(v, last.1, pv, f.wrap.1);
            }
            chain.push((u, v));
        }
        chains.push(chain);
    }
    Ok(Some(chains))
}

/// Kurven durch eine Kette. An einem Pol ist sie zu Ende: Dort laufen alle Richtungen zusammen.
fn curves(f: &Field<'_>, chain: &[Uv]) -> Result<Vec<Curve>, FaceOpError> {
    let polar = |p: &Uv| f.polar(p);
    let mut parts: Vec<Vec<Uv>> = vec![Vec::new()];
    for p in chain {
        let last = parts.len() - 1;
        parts[last].push(*p);
        if polar(p) {
            parts.push(vec![*p]);
        }
    }
    let mut out = Vec::new();
    for part in parts {
        let mut points: Vec<Uv> = Vec::new();
        for p in part {
            let far = |q: &Uv| f.point(*q).distance(f.point(p)) > 1e-7;
            if points.last().is_none_or(far) {
                points.push(p);
            }
        }
        if points.len() < 2 || points.iter().all(polar) {
            continue;
        }
        let closed = f
            .point(points[0])
            .distance(f.point(points[points.len() - 1]))
            < 1e-6;
        let least = if closed { 2 } else { 1 };
        let n = points.len() - 1;
        let count = n.div_ceil(PER_CURVE).max(least).min(n);
        for i in 0..count {
            let run = &points[n * i / count..=n * (i + 1) / count];
            out.push(fitted(f, run)?);
        }
    }
    Ok(out)
}

fn fitted(f: &Field<'_>, run: &[Uv]) -> Result<Curve, FaceOpError> {
    let between = |a: Uv, b: Uv, x: f64| {
        let room = |d: f64, (lo, hi): Uv| d.abs().max(1e-4 * (hi - lo));
        let room = (room(b.0 - a.0, f.range.0), room(b.1 - a.1, f.range.1));
        f.settle((a.0 + (b.0 - a.0) * x, a.1 + (b.1 - a.1) * x), room)
            .map(|q| f.point(q))
            .ok_or_else(unclear)
    };
    let per = (400 / run.len()).clamp(1, 32);
    for more in [per.min(4), per, 2 * per] {
        crate::boolean::budget::check()?;
        let mut points = vec![f.point(run[0])];
        let mut checks = Vec::new();
        for w in run.windows(2) {
            for i in 1..more {
                points.push(between(w[0], w[1], i as f64 / more as f64)?);
            }
            points.push(f.point(w[1]));
            checks.push(between(w[0], w[1], 0.5 / more as f64)?);
        }
        let Ok(c) = NurbsCurve::fit(&points, FIT) else {
            continue;
        };
        if checks.iter().all(|p| c.distance_to(*p) <= OFF) {
            return Ok(Curve::nurbs(c));
        }
    }
    Err(unclear())
}

/// Ist die Fläche eine gezogene Wand längs `view`?
pub(super) fn is_free_wall(s: &Surface, view: DVec3) -> bool {
    matches!(s, Surface::Nurbs(d) if ruling(d, view).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::nurbs::NurbsSurface;

    /// z = x²·y über x von `a` bis `b`: Von x aus gesehen kreuzen sich zwei Umrisse im Ursprung.
    #[test]
    fn crossing_outlines_are_refused() {
        for (a, b) in [(-1.0, 1.0), (-1.0, 1.37), (-0.71, 1.0)] {
            let mut control = Vec::new();
            for (x, square) in [(a, a * a), (0.5 * (a + b), a * b), (b, b * b)] {
                for y in [-1.0, 1.0] {
                    control.push(DVec3::new(x, y, square * y));
                }
            }
            let knots = |n: usize| [vec![0.0; n], vec![1.0; n]].concat();
            let s = NurbsSurface::new(2, 1, knots(3), knots(2), 3, 2, control, vec![1.0; 6]);
            let d = NurbsSurfaceData::new(s.unwrap(), false, false).unwrap();
            assert!(free_outline(&d, DVec3::X).is_err(), "{a} bis {b}");
            assert!(free_outline(&d, DVec3::Z).unwrap().is_empty());
        }
    }
}
