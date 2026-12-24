//! Ausdehnung einer beschnittenen Freiformfläche längs der Weltachsen, mit Nachweis: Teilen und
//! Beschränken über die Bézier-Flicken. Das Kontrollnetz eines Flickens beschränkt seine Punkte von
//! außen, Punkte sicher im Gebiet von innen. Fertig ist eine Richtung, wenn beide Schranken
//! zusammenfallen; sonst gilt der Wert als nicht gesichert.
//!
//! Der Rand der Fläche gehört den Kanten: Ihre Extreme sind schon bekannt (`known`). Ein Flicken,
//! auf dem die Koordinate in einer Parameterrichtung streng steigt oder fällt, hat keinen eigenen
//! Hochpunkt und fällt weg, außer er grenzt an einen Knick der Fläche.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::rc::Rc;

use crate::trim::{Chord, Side, Trim};
use planora_kernel::NurbsSurfaceData;
use planora_kernel::boolean::FaceGeom;
use planora_math::nurbs::BezierPatch;
use planora_math::{DVec2, DVec3};

/// Was darüber hinausragt, wird noch gesucht (mm).
const SEARCH_MM: f64 = 5e-8;
/// Größte offene Lücke zwischen den Schranken, mit der ein Wert als gesichert gilt (mm).
const SECURED_MM: f64 = 1e-7;
/// Rundung der Rechnung, bezogen auf die Größe der Koordinaten.
const ROUNDING: f64 = 1e-13;
/// Geteilte Flicken je Richtung; danach ist der Wert nicht gesichert.
const MAX_STEPS: usize = 20_000;
/// Größter Winkel zwischen den Tangentialebenen beidseits einer Knotenlinie ohne Knick.
const SMOOTH: f64 = 1e-9;

pub(crate) struct Extent {
    /// Punkte im Gebiet, die über den bekannten Rahmen hinausragen.
    pub points: Vec<DVec3>,
    pub secured: bool,
}

/// Teilflicken für eine Richtung: `n = w·(f − f₀)` und `w` je Kontrollpunkt.
struct Cell {
    lo: DVec2,
    hi: DVec2,
    n: Vec<f64>,
    w: Vec<f64>,
    /// Größtes `f − f₀` des Kontrollnetzes.
    bound: f64,
    /// Knick an den Rändern u₀, u₁, v₀, v₁.
    kinks: [bool; 4],
    /// Sehnen des Rands, die den Flicken berühren können; leer: ganz im Gebiet.
    chords: Rc<Vec<Chord>>,
    split_u: bool,
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Cell {}
impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Cell {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bound.total_cmp(&other.bound)
    }
}

/// `known`: der Rahmen aus Ecken und Kanten des Körpers.
pub(crate) fn freeform_extent(g: &FaceGeom, d: &NurbsSurfaceData, known: (DVec3, DVec3)) -> Extent {
    let mut out = Extent {
        points: Vec::new(),
        secured: true,
    };
    let size = known.0.abs().max(known.1.abs()).max_element().max(1.0);
    let tol = SEARCH_MM + ROUNDING * size;
    let (lo, hi) = d.control_bounds();
    if (known.0 - lo).max_element() <= tol && (hi - known.1).max_element() <= tol {
        return out;
    }
    let patches = d.surface().bezier_patches();
    let patches = match patches {
        Ok(p) if p.iter().all(|p| p.weights.iter().all(|w| *w > 0.0)) => p,
        // Ohne Kontrollnetz (zu viele Flicken) gibt es keine Schranke.
        _ => Vec::new(),
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let trim = Trim::new(g, (DVec2::new(u0, v0), DVec2::new(u1, v1)));
    out.points.extend(&trim.poles);
    out.secured = trim.placed;
    if patches.is_empty() {
        out.points.extend(sampled(d, &trim));
        out.secured = false;
        return out;
    }
    let kinks = kinks(&patches, d);
    let chords = Rc::new(trim.chords.clone());
    for axis in 0..3 {
        for sign in [1.0, -1.0] {
            let edge = if sign > 0.0 { known.1 } else { known.0 }[axis] * sign;
            let base = trim
                .poles
                .iter()
                .fold(edge, |m: f64, p| m.max(sign * p[axis]));
            let search = Search {
                d,
                trim: &trim,
                axis,
                sign,
                base,
                tol,
            };
            let (point, secured) = search.run(&patches, &kinks, &chords, size);
            out.points.extend(point);
            out.secured &= secured;
        }
    }
    out
}

/// Näherung ohne Nachweis: die höchsten Rasterpunkte sicher im Gebiet.
fn sampled(d: &NurbsSurfaceData, trim: &Trim) -> Vec<DVec3> {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (lo, span) = (DVec2::new(u0, v0), DVec2::new(u1 - u0, v1 - v0));
    let grid = 48;
    (0..=grid)
        .flat_map(|i| (0..=grid).map(move |j| DVec2::new(i as f64, j as f64) / grid as f64))
        .map(|t| lo + span * t)
        .filter(|q| trim.side(*q) == Side::In)
        .map(|q| d.point(q.x, q.y))
        .collect()
}

struct Search<'a> {
    d: &'a NurbsSurfaceData,
    trim: &'a Trim,
    axis: usize,
    sign: f64,
    /// `f₀`: der bekannte größte Wert.
    base: f64,
    tol: f64,
}

impl Search<'_> {
    fn value(&self, q: DVec2) -> f64 {
        self.sign * self.d.point(q.x, q.y)[self.axis] - self.base
    }

    fn run(
        &self,
        patches: &[BezierPatch],
        kinks: &[[bool; 4]],
        chords: &Rc<Vec<Chord>>,
        size: f64,
    ) -> (Option<DVec3>, bool) {
        let mut heap = BinaryHeap::new();
        for (p, k) in patches.iter().zip(kinks) {
            let f = p.control.iter().map(|c| self.sign * c[self.axis]);
            let n: Vec<f64> = f
                .zip(&p.weights)
                .map(|(f, w)| (f - self.base) * w)
                .collect();
            let (lo, hi) = (DVec2::new(p.u.0, p.v.0), DVec2::new(p.u.1, p.v.1));
            let cell = Cell::new(lo, hi, n, p.weights.clone(), *k, chords.clone());
            if cell.bound > self.tol {
                heap.push(cell);
            }
        }
        let Some(first) = patches.first() else {
            return (None, false);
        };
        let (nu, nv) = (first.degree_u + 1, first.degree_v + 1);
        // Werte über `base`; `open`: Schranke von Flicken, die sich nicht weiter klären lassen.
        let (mut best, mut at, mut open) = (0.0f64, None, 0.0f64);
        let mut steps = 0;
        while let Some(mut c) = heap.pop() {
            if c.bound <= best + self.tol {
                break;
            }
            steps += 1;
            if steps > MAX_STEPS {
                open = open.max(c.bound);
                break;
            }
            if !c.kinks.contains(&true) && c.monotone(nu, nv, size) {
                continue;
            }
            let mid = 0.5 * (c.lo + c.hi);
            let half = 0.5 * (c.hi - c.lo).length();
            if !c.chords.is_empty() {
                let near = |k: &&Chord| k.distance(mid) <= half + k.sag;
                let near: Vec<Chord> = c.chords.iter().filter(near).copied().collect();
                if near.is_empty() && !self.trim.encloses(mid) {
                    continue;
                }
                // Der Flicken ist kleiner als das, was die Sehnen vom Rand wissen.
                if near.iter().any(|k| k.sag >= half) {
                    open = open.max(c.bound);
                    continue;
                }
                if near.len() < c.chords.len() {
                    c.chords = Rc::new(near);
                }
            }
            let mut tries = vec![mid, self.climb(mid)];
            if c.kinks.contains(&true) {
                tries.extend([c.lo, c.hi, DVec2::new(c.lo.x, c.hi.y)]);
                tries.push(DVec2::new(c.hi.x, c.lo.y));
            }
            for q in tries {
                let f = self.value(q);
                if f > best && self.trim.side(q) == Side::In {
                    best = f;
                    at = Some(q);
                }
            }
            let parts = c.split(nu, nv);
            heap.extend(parts.into_iter().filter(|p| p.bound > best + self.tol));
        }
        let secured = open <= best + SECURED_MM + ROUNDING * size;
        (at.map(|q| self.d.point(q.x, q.y)), secured)
    }

    /// Newton auf den nächsten Hochpunkt; ohne einen der Punkt, bis zu dem es bergauf ging.
    fn climb(&self, start: DVec2) -> DVec2 {
        let mut q = start;
        for _ in 0..12 {
            let (u, v) = self.d.wrap(q.x, q.y);
            let s = self.d.surface().derivs(u, v, 2);
            let f = |i: usize, j: usize| self.sign * s[i][j][self.axis];
            let (gu, gv) = (f(1, 0), f(0, 1));
            let (huu, huv, hvv) = (f(2, 0), f(1, 1), f(0, 2));
            let det = huu * hvv - huv * huv;
            if !(det > 0.0 && huu < 0.0) {
                break;
            }
            let step = DVec2::new(huv * gv - hvv * gu, huv * gu - huu * gv) / det;
            if !step.is_finite() {
                break;
            }
            q += step;
            if step.length() <= 1e-15 * (1.0 + q.length()) {
                break;
            }
        }
        // Außerhalb einer nicht geschlossenen Fläche gibt es keinen Punkt.
        let ((u0, u1), (v0, v1)) = self.d.surface().domain();
        let inside = |x: f64, a: f64, b: f64, closed: bool| closed || (a..=b).contains(&x);
        let valid = inside(q.x, u0, u1, self.d.is_periodic_u())
            && inside(q.y, v0, v1, self.d.is_periodic_v());
        if valid {
            let (u, v) = self.d.wrap(q.x, q.y);
            DVec2::new(u, v)
        } else {
            start
        }
    }
}

impl Cell {
    fn new(
        lo: DVec2,
        hi: DVec2,
        n: Vec<f64>,
        w: Vec<f64>,
        kinks: [bool; 4],
        chords: Rc<Vec<Chord>>,
    ) -> Cell {
        let ratio = n.iter().zip(&w).map(|(n, w)| n / w);
        Cell {
            bound: ratio.fold(f64::NEG_INFINITY, f64::max),
            lo,
            hi,
            n,
            w,
            kinks,
            chords,
            split_u: true,
        }
    }

    /// Steigt oder fällt `f` auf dem ganzen Flicken streng in u oder in v?
    fn monotone(&self, nu: usize, nv: usize, size: f64) -> bool {
        // Um den Wert in der Mitte des Netzes gerechnet, sind die Terme mit `∂w` klein.
        let mid = (nu / 2) * nv + nv / 2;
        let f0 = self.n[mid] / self.w[mid];
        let n: Vec<f64> = self
            .n
            .iter()
            .zip(&self.w)
            .map(|(n, w)| n - f0 * w)
            .collect();
        let abs = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let (wlo, whi) = self
            .w
            .iter()
            .fold((f64::INFINITY, 0.0f64), |(l, h), w| (l.min(*w), h.max(*w)));
        let n_abs = abs(&n);
        let strict = |step: usize, pairs: &dyn Fn(usize) -> bool| {
            let (mut lo, mut hi, mut dw) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
            for k in (0..n.len() - step).filter(|k| pairs(*k)) {
                let d = n[k + step] - n[k];
                (lo, hi) = (lo.min(d), hi.max(d));
                dw = dw.max((self.w[k + step] - self.w[k]).abs());
            }
            // `∂f·w² = ∂n·w − n·∂w`
            let noise = n_abs * dw + 1e-15 * size * whi * whi;
            (lo > 0.0 && lo * wlo > noise) || (hi < 0.0 && -hi * wlo > noise)
        };
        (nu > 1 && strict(nv, &|_| true)) || (nv > 1 && strict(1, &|k| k % nv + 1 < nv))
    }

    /// Schwankung von `f` im Netz je Richtung (u, v).
    fn spread(&self, nu: usize, nv: usize) -> (f64, f64) {
        let f = |i: usize, j: usize| self.n[i * nv + j] / self.w[i * nv + j];
        let (mut u, mut v) = (0.0f64, 0.0f64);
        for i in 0..nu {
            for j in 0..nv {
                if i + 1 < nu {
                    u = u.max((f(i + 1, j) - f(i, j)).abs());
                }
                if j + 1 < nv {
                    v = v.max((f(i, j + 1) - f(i, j)).abs());
                }
            }
        }
        (u, v)
    }

    fn split(self, nu: usize, nv: usize) -> [Cell; 2] {
        // Am Rand zählt auch die Lage, sonst nur die Richtung, in der sich der Wert ändert.
        let (du, dv) = self.spread(nu, nv);
        let in_u = if self.chords.is_empty() {
            du >= dv
        } else {
            self.split_u
        };
        let halves = |v: &[f64]| -> (Vec<f64>, Vec<f64>) {
            let (mut a, mut b) = (v.to_vec(), v.to_vec());
            let (count, stride, len, step) = if in_u {
                (nv, 1, nu, nv)
            } else {
                (nu, nv, nv, 1)
            };
            for row in 0..count {
                let at = |k: usize| row * stride + k * step;
                let mut p: Vec<f64> = (0..len).map(|k| v[at(k)]).collect();
                for k in 0..len {
                    a[at(k)] = p[0];
                    b[at(len - 1 - k)] = p[len - 1 - k];
                    for m in 0..len - 1 - k {
                        p[m] = 0.5 * (p[m] + p[m + 1]);
                    }
                }
            }
            (a, b)
        };
        let ((na, nb), (wa, wb)) = (halves(&self.n), halves(&self.w));
        let mid = 0.5 * (self.lo + self.hi);
        let (mut hi, mut lo) = (self.hi, self.lo);
        let (mut ka, mut kb) = (self.kinks, self.kinks);
        if in_u {
            (hi.x, lo.x) = (mid.x, mid.x);
            (ka[1], kb[0]) = (false, false);
        } else {
            (hi.y, lo.y) = (mid.y, mid.y);
            (ka[3], kb[2]) = (false, false);
        }
        let mut parts = [
            Cell::new(self.lo, hi, na, wa, ka, self.chords.clone()),
            Cell::new(lo, self.hi, nb, wb, kb, self.chords),
        ];
        for p in &mut parts {
            p.split_u = !in_u;
        }
        parts
    }
}

/// Je Flicken: Ist die Fläche an seinen Rändern u₀, u₁, v₀, v₁ geknickt? Die Ränder des
/// Parameterbereichs zählen nur, wenn sich die Fläche dort schließt; sonst liegt dort eine Kante.
fn kinks(patches: &[BezierPatch], d: &NurbsSurfaceData) -> Vec<[bool; 4]> {
    let nv = patches.iter().take_while(|p| p.u == patches[0].u).count();
    let nu = patches.len() / nv.max(1);
    let mut out = vec![[false; 4]; patches.len()];
    for a in 0..nu {
        for b in 0..nv {
            let here = a * nv + b;
            if a + 1 < nu || d.is_periodic_u() {
                let next = ((a + 1) % nu) * nv + b;
                if bent(&patches[here], &patches[next], true) {
                    out[here][1] = true;
                    out[next][0] = true;
                }
            }
            if b + 1 < nv || d.is_periodic_v() {
                let next = a * nv + (b + 1) % nv;
                if bent(&patches[here], &patches[next], false) {
                    out[here][3] = true;
                    out[next][2] = true;
                }
            }
        }
    }
    out
}

/// Weichen die Tangentialebenen von `a` und `b` an der gemeinsamen Seite voneinander ab? (`in_u`:
/// `b` folgt in u auf `a`.) Verglichen an mehr Stellen, als die Grade der Seite Nullstellen
/// zulassen; an einem Pol ist die Seite ein Punkt.
fn bent(a: &BezierPatch, b: &BezierPatch, in_u: bool) -> bool {
    let (nu, nv) = (a.degree_u + 1, a.degree_v + 1);
    let along = if in_u { nv } else { nu };
    let row = |p: &BezierPatch, k: usize, t: f64| -> (DVec3, DVec3) {
        let at = |m: usize| if in_u { k * nv + m } else { m * nv + k };
        let mut pts: Vec<(DVec3, f64)> = (0..along)
            .map(|m| (p.control[at(m)] * p.weights[at(m)], p.weights[at(m)]))
            .collect();
        let mut tangent = DVec3::ZERO;
        for len in (1..along).rev() {
            if len == 1 {
                tangent = pts[1].0 / pts[1].1 - pts[0].0 / pts[0].1;
            }
            for m in 0..len {
                let (x, y) = (pts[m], pts[m + 1]);
                pts[m] = (x.0.lerp(y.0, t), x.1 + (y.1 - x.1) * t);
            }
        }
        (pts[0].0 / pts[0].1, tangent)
    };
    let last = if in_u { nu - 1 } else { nv - 1 };
    if last == 0 {
        return true;
    }
    let samples = 6 * along + 1;
    let mut compared = false;
    let bent = (0..=samples).any(|k| {
        let t = k as f64 / samples as f64;
        let ((p, along_a), (before, _)) = (row(a, last, t), row(a, last - 1, t));
        let ((q, _), (after, _)) = (row(b, 0, t), row(b, 1, t));
        let (s, t) = (p - before, after - q);
        let size = p.abs().max_element().max(1.0);
        let short = s.length().min(t.length()).min(along_a.length());
        // Am Pol sagen die verschwindenden Ableitungen nichts über die Tangentialebene.
        if short <= 1e-6 * size {
            return false;
        }
        compared = true;
        let m = s.cross(along_a).normalize_or_zero();
        let n = t.cross(along_a).normalize_or_zero();
        // Je kürzer die Ableitung, desto größer die Rundung im Winkel.
        (m - n).length() > SMOOTH + 1e-14 * size / short
    });
    bent || !compared
}
