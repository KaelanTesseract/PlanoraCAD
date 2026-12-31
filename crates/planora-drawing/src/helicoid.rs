//! Schnitt von Strahl und Gewindeflanke als Gleichung mit einer Unbekannten (T-B16, T-B17).
//!
//! Eine Flanke ist eine Schraubenfläche: In Zylinderkoordinaten um die Gewindeachse gilt
//! `F = z − k·r − D(r) − c·θ − z0 = 0` (Neigung `k`, Anstieg `c` je Radiant). Der Kernel speichert sie
//! als Freiformfläche. Quer zum Gang weicht sie um etwa 5e-6 des Radius von der Geraden ab; das ist auf
//! jeder Höhe dasselbe und steht in `D`. Längs bleiben etwa 2e-8 des Radius. [`Helicoid::fit`] liest die
//! Werte aus der Fläche zurück und misst den Rest; passt er nicht (etwa nach ungleichem Skalieren quer
//! zur Achse), bleibt es bei der Flickenteilung.
//!
//! Längs eines Strahls `o + s·d` ist `F` ohne `D` zwischen höchstens zwei Umkehrstellen monoton, und die
//! stehen in einer quadratischen Gleichung. `D` zählt nur, wo der Rest kaum größer ist: meist auf
//! Bruchteilen eines Mikrometers. Läuft der Strahl genau längs der Flanke, ist es ein langes Stück; dort
//! genügen einige Dutzend Stützstellen statt Tausender Flicken. Wo `|F|` unter der gemessenen Abweichung
//! bleibt, gilt die Stelle als Berührung.

use crate::raycast::{Candidate, FaceTests};
use planora_kernel::NurbsSurfaceData;
use planora_math::nurbs::NurbsSurface;
use planora_math::{DVec3, Frame, PI, TAU};

/// Größte Abweichung der Freiformfläche von der Schraubenfläche, relativ zum Radius.
const FIT_REL: f64 = 1e-6;
/// Größte Abweichung `D` von der Geraden, relativ zum Radius.
const BEND_REL: f64 = 1e-3;
/// Zuschlag auf die an Stützstellen gemessene Abweichung und auf ihre Steigung.
const DEV_FACTOR: f64 = 1.5;
const SLOPE_FACTOR: f64 = 1.5;
/// Stützstellen je Knotenabschnitt beim Messen der Abweichung, und Zahl der Linien je Richtung.
const PER_SPAN: usize = 12;
const LINES: usize = 4;
/// Stützstellen der Anpassung (quer, längs) und ihre Schritte.
const FIT_GRID: (usize, usize) = (5, 13);
const FIT_STEPS: usize = 4;
/// Stützstellen der Tabelle über den Radius ([`Knot`]).
const TABLE: usize = 129;
/// Stützstellen auf einem Stück, auf dem der Strahl fast in der Fläche läuft: Die Abweichung `D`
/// schwankt über die Flanke in höchstens etwa 20 Wellen.
const GRAZE_PARTS: usize = 96;
/// Halbierungen beim Suchen einer Umkehrstelle zwischen drei Stützstellen.
const PEAK_STEPS: usize = 40;
/// So weit (relativ zum Radius bzw. in Radiant) reicht der untersuchte Bereich über die Fläche hinaus.
const REGION_PAD: f64 = 1e-3;
/// Größter Drehwinkel einer Flanke; darüber wäre der Winkel eines Punkts mehrdeutig.
const MAX_SWEEP: f64 = 0.95 * TAU;
/// Rundungsfehler von `F`, relativ zum Koordinatenmaß.
const NOISE_REL: f64 = 32.0 * f64::EPSILON;
/// Vom Strahlanfang auf der Fläche an wächst das Band mit dem Weg; Verhältnis zweier Teilstellen.
const BAND_STEP: f64 = 4.0;
/// Teile, in denen eine Berührstrecke gegen die Fläche und ihren Rand geprüft wird.
const TOUCH_PARTS: usize = 4;
const ROOT_STEPS: usize = 200;
const NEWTON_STEPS: usize = 16;
/// So viel weiter als die Unschärfe neben der Fläche verfehlt ein Strahl sie sicher.
const AWAY_FACTOR: f64 = 16.0;

/// Eine Gewindeflanke als Schraubenfläche.
pub(crate) struct Helicoid {
    /// Achse `z`; der Winkel zählt ab `x`, so dass die Fläche `(-π, π)` nicht verlässt.
    frame: Frame,
    /// Neigung (Höhe je Radius), Anstieg (Höhe je Radiant) und Höhe bei `r = θ = 0`.
    k: f64,
    c: f64,
    z0: f64,
    /// Größte Abweichung der Freiformfläche in `F` und deren größte Steigung (je Weg).
    dev: f64,
    slope: f64,
    /// Radien und Winkel der ganzen Trägerfläche.
    radius: (f64, f64),
    angle: (f64, f64),
    /// Werte über dem Radius (steigend), und Winkel je Schritt in `v`.
    table: Vec<Knot>,
    omega: f64,
    /// Größtes `|D|` und größte Steigung von `D`.
    bend: f64,
    bend_rate: f64,
    size: f64,
}

/// Zu einem Radius: Flächenparameter `u`, Winkel `θ − ω·v`, Abweichung `D` und ihre Steigung.
#[derive(Clone, Copy)]
struct Knot {
    r: f64,
    u: f64,
    angle: f64,
    bend: f64,
    rate: f64,
}

/// Ein Strahl in den Koordinaten der Schraubenfläche.
struct Line {
    o: DVec3,
    d: DVec3,
    /// Waagrechte Geschwindigkeit, Stelle und Abstand des kleinsten Radius, Drehimpuls.
    w: f64,
    near: f64,
    gap: f64,
    h: f64,
}

impl Helicoid {
    /// Die Schraubenfläche zu `n`; `None`, wenn `n` keine ist. Längs läuft `v`, wie der Kernel sie baut.
    pub(crate) fn fit(n: &NurbsSurfaceData) -> Option<Helicoid> {
        let sf = n.surface();
        let ((u0, u1), (v0, v1)) = sf.domain();
        let at = |x: f64, y: f64| sf.point(u0 + (u1 - u0) * x, v0 + (v1 - v0) * y);
        // Punkte einer Schraubenlinie in gleichen Winkelschritten: Die zweiten Differenzen zeigen zur Achse.
        let p = [0.0, 0.25, 0.5, 0.75, 1.0].map(|y| at(0.5, y));
        let turn = |i: usize| p[i - 1] - 2.0 * p[i] + p[i + 1];
        let axis = turn(1).cross(turn(3)).try_normalize()?;
        let flat = |q: DVec3| q - axis * axis.dot(q);
        // `|zweite Differenz| = 2·r·(1 − cos Schritt)`, die Sehne `2·r·sin(Schritt/2)`.
        let (bend, chord) = (turn(2), flat(p[2] - p[1]).length());
        if bend.length() <= 1e-9 * chord {
            return None;
        }
        let r = chord * chord / bend.length();
        let to_axis = flat(bend).try_normalize()?;
        let x = -to_axis;
        let y = axis.cross(x);
        let mut h = Helicoid {
            frame: Frame {
                origin: p[2] + to_axis * r,
                x,
                y,
                z: axis,
            },
            k: 0.0,
            c: 0.0,
            z0: 0.0,
            dev: 0.0,
            slope: 0.0,
            radius: (0.0, 0.0),
            angle: (0.0, 0.0),
            table: Vec::new(),
            omega: 0.0,
            bend: 0.0,
            bend_rate: 0.0,
            size: 0.0,
        };
        let (a, b) = (h.polar(p[1]), h.polar(p[3]));
        h.c = (b.2 - a.2) / (b.1 - a.1);
        let (a, b) = (h.polar(at(0.0, 0.5)), h.polar(at(1.0, 0.5)));
        h.k = (b.2 - a.2 - h.c * (b.1 - a.1)) / (b.0 - a.0);
        h.z0 = h.value(p[2]);
        if ![h.c, h.k, h.z0].iter().all(|x| x.is_finite()) || h.c == 0.0 {
            return None;
        }
        let (nu, nv) = FIT_GRID;
        let samples: Vec<DVec3> = (0..nu * nv)
            .map(|i| {
                at(
                    (i / nv) as f64 / (nu - 1) as f64,
                    (i % nv) as f64 / (nv - 1) as f64,
                )
            })
            .collect();
        let mut offsets = [h.z0; FIT_GRID.0];
        for _ in 0..FIT_STEPS {
            h.refine(&samples, &mut offsets)?;
        }
        h.measure(sf).then_some(h)
    }

    /// Radius, Winkel und Höhe in [`Helicoid::frame`].
    fn polar(&self, p: DVec3) -> (f64, f64, f64) {
        let q = self.frame.to_local(p);
        (q.x.hypot(q.y), q.y.atan2(q.x), q.z)
    }

    fn value(&self, p: DVec3) -> f64 {
        let (r, a, z) = self.polar(p);
        z - self.k * r - self.c * a - self.z0
    }

    /// Ein Schritt der kleinsten Quadrate: Achse kippen und verschieben und `c` nachziehen. Jede
    /// Schraubenlinie (gleiches `u`) hat ihre eigene Höhe `offsets`, denn `D` ist noch unbekannt.
    fn refine(&mut self, samples: &[DVec3], offsets: &mut [f64; FIT_GRID.0]) -> Option<()> {
        const N: usize = 5 + FIT_GRID.0;
        let mut m = [[0.0_f64; N + 1]; N];
        for (i, p) in samples.iter().enumerate() {
            let line = i / FIT_GRID.1;
            let q = self.frame.to_local(*p);
            let r = q.x.hypot(q.y);
            if r <= 0.0 {
                return None;
            }
            let (kr, cr) = (self.k / r, self.c / (r * r));
            let angle = q.y.atan2(q.x);
            let f = q.z - self.k * r - self.c * angle - offsets[line];
            let mut row = [0.0; N];
            row[..5].copy_from_slice(&[
                -angle,
                kr * q.x - cr * q.y,
                kr * q.y + cr * q.x,
                -q.y - kr * q.y * q.z - cr * q.x * q.z,
                q.x + kr * q.x * q.z - cr * q.y * q.z,
            ]);
            row[5 + line] = -1.0;
            for i in 0..N {
                for j in 0..N {
                    m[i][j] += row[i] * row[j];
                }
                m[i][N] -= row[i] * f;
            }
        }
        let x = solve(m)?;
        self.c += x[0];
        for (o, x) in offsets.iter_mut().zip(&x[5..]) {
            *o += x;
        }
        let f = &self.frame;
        let origin = f.origin + f.x * x[1] + f.y * x[2];
        let z = (f.z - f.y * x[3] + f.x * x[4]).try_normalize()?;
        let fx = (f.x - z * z.dot(f.x)).try_normalize()?;
        self.frame = Frame {
            origin,
            x: fx,
            y: z.cross(fx),
            z,
        };
        self.z0 = offsets[FIT_GRID.0 / 2];
        origin.is_finite().then_some(())
    }

    /// Misst Abweichung und Bereich; `false`, wenn die Fläche keine Schraubenfläche ist.
    fn measure(&mut self, sf: &NurbsSurface) -> bool {
        let ((u0, u1), (v0, v1)) = sf.domain();
        let mix = |a: f64, b: f64, i: usize, n: usize| a + (b - a) * i as f64 / n as f64;
        let vm = 0.5 * (v0 + v1);
        let quarter = 0.25 * (v1 - v0);
        let um = 0.5 * (u0 + u1);
        let angle = |u: f64, v: f64| self.polar(sf.point(u, v)).1;
        self.omega = (angle(um, vm + quarter) - angle(um, vm - quarter)) / (2.0 * quarter);
        let mut table: Vec<_> = (0..TABLE)
            .map(|i| {
                let u = mix(u0, u1, i, TABLE - 1);
                let [p, du, _] = sf.first_derivs(u, vm);
                let q = self.frame.to_local(p);
                let (r, a) = (q.x.hypot(q.y), q.y.atan2(q.x));
                let f = &self.frame;
                let (dx, dy) = (f.x.dot(du), f.y.dot(du));
                let dr = (q.x * dx + q.y * dy) / r;
                let da = (q.x * dy - q.y * dx) / (r * r);
                Knot {
                    r,
                    u,
                    angle: a - self.omega * vm,
                    bend: q.z - self.k * r - self.c * a - self.z0,
                    rate: (f.z.dot(du) - self.c * da) / dr - self.k,
                }
            })
            .collect();
        if table[0].r > table[TABLE - 1].r {
            table.reverse();
        }
        let ok = |k: &Knot| k.bend.is_finite() && k.rate.is_finite();
        if self.omega == 0.0
            || !self.omega.is_finite()
            || !table.iter().all(ok)
            || !table.windows(2).all(|w| w[1].r > w[0].r)
        {
            return false;
        }
        let most = |f: fn(&Knot) -> f64| table.iter().map(|k| f(k).abs()).fold(0.0, f64::max);
        self.bend = DEV_FACTOR * most(|k| k.bend);
        self.bend_rate = DEV_FACTOR * most(|k| k.rate);
        self.table = table;
        let spans = |knots: &[f64]| {
            let mut n = 0;
            for w in knots.windows(2) {
                n += usize::from(w[1] > w[0]);
            }
            n * PER_SPAN
        };
        let (nu, nv) = (spans(sf.knots_u().knots()), spans(sf.knots_v().knots()));
        let (mut dev, mut slope) = (0.0_f64, 0.0_f64);
        let (mut lo, mut hi) = ((f64::INFINITY, f64::INFINITY), (0.0_f64, f64::NEG_INFINITY));
        let mut size = 0.0_f64;
        let mut walk = |points: &mut dyn Iterator<Item = (f64, f64)>| {
            let mut last: Option<(DVec3, f64)> = None;
            for (u, v) in points {
                let p = sf.point(u, v);
                let (r, a, z) = self.polar(p);
                let f = z - self.k * r - self.bend_at(r) - self.c * a - self.z0;
                if let Some((q, g)) = last {
                    slope = slope.max((f - g).abs() / p.distance(q).max(f64::MIN_POSITIVE));
                }
                last = Some((p, f));
                dev = dev.max(f.abs());
                lo = (lo.0.min(r), lo.1.min(a));
                hi = (hi.0.max(r), hi.1.max(a));
                size = size.max(p.abs().max_element());
            }
        };
        for i in 0..LINES {
            let u = mix(u0, u1, i, LINES - 1);
            walk(&mut (0..=nv).map(|j| (u, mix(v0, v1, j, nv))));
            let v = mix(v0, v1, i, LINES - 1);
            walk(&mut (0..=nu).map(|j| (mix(u0, u1, j, nu), v)));
        }
        // Eine volle Drehung oder ein Sprung über den Winkel ±π fiele als große Abweichung auf.
        if !dev.is_finite()
            || dev > FIT_REL * hi.0
            || lo.0 <= FIT_REL * hi.0
            || self.bend > BEND_REL * hi.0
        {
            return false;
        }
        if hi.1 - lo.1 > MAX_SWEEP {
            return false;
        }
        self.size = size.max(hi.0);
        self.dev = DEV_FACTOR * dev + NOISE_REL * self.size;
        self.slope = SLOPE_FACTOR * slope;
        self.radius = (lo.0 * (1.0 - REGION_PAD), hi.0 * (1.0 + REGION_PAD));
        self.angle = ((lo.1 - REGION_PAD).max(-PI), (hi.1 + REGION_PAD).min(PI));
        true
    }

    /// Tabellenstück zum Radius `r` und die Stelle darin (`0..=1`).
    fn piece(&self, r: f64) -> (Knot, Knot, f64) {
        // Fast gleichmäßige Schritte: erst schätzen, dann nachrücken.
        let (first, last) = (self.table[0].r, self.table[TABLE - 1].r);
        let guess = (r - first) / (last - first) * (TABLE - 1) as f64;
        let mut i = (guess.max(0.0) as usize).min(TABLE - 2);
        while i > 0 && self.table[i].r > r {
            i -= 1;
        }
        while i < TABLE - 2 && self.table[i + 1].r < r {
            i += 1;
        }
        let (l, h) = (self.table[i], self.table[i + 1]);
        (l, h, ((r - l.r) / (h.r - l.r)).clamp(0.0, 1.0))
    }

    /// Abweichung `D` beim Radius `r` (kubisch zwischen den Stützstellen).
    fn bend_at(&self, r: f64) -> f64 {
        let (l, h, x) = self.piece(r);
        let (w, y) = (h.r - l.r, 1.0 - x);
        l.bend * y * y * (1.0 + 2.0 * x)
            + h.bend * x * x * (1.0 + 2.0 * y)
            + w * x * y * (l.rate * y - h.rate * x)
    }

    /// Flächenparameter zum Punkt `p` nahe der Fläche, auf etwa 1e-6 genau und auf die Fläche begrenzt.
    pub(crate) fn params(&self, n: &NurbsSurfaceData, p: DVec3) -> (f64, f64) {
        let (r, a, _) = self.polar(p);
        let (l, h, x) = self.piece(r);
        let ((u0, u1), (v0, v1)) = n.surface().domain();
        let u = l.u + (h.u - l.u) * x;
        let v = (a - (l.angle + (h.angle - l.angle) * x)) / self.omega;
        (u.clamp(u0, u1), v.clamp(v0, v1))
    }

    /// Schnitte des Strahls `o + s·d` (`d` normiert) mit der Fläche für `s` in `[start, end]`, nach `s`
    /// sortiert, wie die Flickenteilung sie liefert: `Err`, wenn er sie oder ihren Rand nur berührt.
    /// Bis `skip` zählt eine Berührung nicht, wenn der Strahl auf der Fläche beginnt (Abstand ≤ `on`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hits(
        &self,
        n: &NurbsSurfaceData,
        o: DVec3,
        d: DVec3,
        (start, end): (f64, f64),
        (skip, on): (f64, f64),
        (on_face, near_rim, done): FaceTests,
    ) -> Result<Vec<Candidate>, &'static str> {
        let line = Line::new(self.frame.to_local(o), {
            let f = &self.frame;
            DVec3::new(f.x.dot(d), f.y.dot(d), f.z.dot(d))
        });
        // Beginnt der Strahl auf der Fläche, zählt ihre Abweichung nur noch, soweit sie sich von der am
        // Anfang unterscheidet. Ein Strahl, der sie unter 1e-5 verlässt, ist so sofort entschieden.
        let (r, a, _) = self.polar(o);
        let inside = within(r, self.radius) && within(a, self.angle);
        let at_start = self.along(&line, 0.0);
        let steep = (1.0 + self.k * self.k + (self.c / r.max(self.radius.0)).powi(2)).sqrt();
        let starts_on = inside && at_start.abs() <= on * steep;
        let anchored = inside && at_start.abs() <= self.dev;
        let base = if anchored { at_start } else { 0.0 };
        let noise = NOISE_REL * self.size.max(o.abs().max_element());
        let full = if anchored { 2.0 * self.dev } else { self.dev } + noise;
        let g = |s: f64| self.along(&line, s) - base;
        let band = |s: f64| {
            if anchored {
                (self.slope * s + noise).min(full)
            } else {
                full
            }
        };
        let mut out: Vec<Candidate> = Vec::new();
        let touch = |lo: f64, hi: f64| {
            let lo = if starts_on { lo.max(skip) } else { lo };
            if hi <= lo && starts_on {
                return Ok(());
            }
            let part = (hi - lo) / TOUCH_PARTS as f64;
            for i in 0..TOUCH_PARTS {
                let p = o + d * (lo + part * (i as f64 + 0.5));
                if on_face(p) {
                    return Err("ray grazes a thread flank");
                } else if near_rim(p, part.max(full)) {
                    return Err("ray grazes the rim of a thread flank");
                }
            }
            Ok(())
        };
        let zone = self.bend + full + base.abs();
        for (lo, hi) in self.stretches(&line, start, end) {
            let mut turns = vec![lo, hi];
            turns.extend(self.turning_points(&line).filter(|s| *s > lo && *s < hi));
            turns.sort_by(f64::total_cmp);
            let mut stops = Vec::new();
            for w in turns.windows(2).filter(|w| w[1] > w[0]) {
                self.near_stops(&line, (w[0], w[1]), zone, &g, &mut stops);
            }
            if anchored && self.slope > 0.0 {
                let (first, last) = (lo.max(noise / self.slope), full / self.slope);
                let mut s = first;
                while s < hi && s < last * BAND_STEP {
                    if let Some(i) = stops.iter().position(|(a, b)| s > *a && s < *b) {
                        let (a, b) = stops[i];
                        stops.splice(i..=i, [(a, s), (s, b)]);
                    }
                    s *= BAND_STEP;
                }
            }
            for (a, b) in stops {
                let (ga, gb) = (g(a), g(b));
                let limit = band(b);
                let (flat_a, flat_b) = (ga.abs() <= limit, gb.abs() <= limit);
                if flat_a && flat_b {
                    touch(a, b)?;
                } else if flat_a {
                    touch(a, solve_between(&|s| g(s) - limit.copysign(gb), a, b))?;
                } else if flat_b {
                    touch(solve_between(&|s| g(s) - limit.copysign(ga), a, b), b)?;
                } else if (ga > 0.0) != (gb > 0.0) {
                    let s = solve_between(&g, a, b);
                    let blur = limit * (b - a) / (gb - ga).abs();
                    let Some(hit) = self.settle(n, (o, d), s, blur, near_rim)? else {
                        continue;
                    };
                    if hit.0 < start || hit.0 > end {
                        continue;
                    }
                    if let Some(uv) = hit.1
                        && done(hit.0, uv)
                    {
                        return Ok(vec![hit]);
                    }
                    out.push(hit);
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(out)
    }

    /// Der genaue Durchstoß durch die Freiformfläche nahe `s`; `None` neben der Fläche.
    fn settle(
        &self,
        n: &NurbsSurfaceData,
        (o, d): (DVec3, DVec3),
        s: f64,
        blur: f64,
        near_rim: &dyn Fn(DVec3, f64) -> bool,
    ) -> Result<Option<Candidate>, &'static str> {
        let sf = n.surface();
        let ((u0, u1), (v0, v1)) = sf.domain();
        let limit = 1e-12 * self.size.max(1.0);
        let (mut u, mut v) = self.params(n, o + d * s);
        let mut t = s;
        let slack = |lo: f64, hi: f64| 1e-9 * (hi - lo);
        let (su, sv) = (slack(u0, u1), slack(v0, v1));
        let mut outside = 0;
        for _ in 0..NEWTON_STEPS {
            let [q, a, b] = sf.first_derivs(u, v);
            let r = q - o - d * t;
            if r.length() <= limit {
                if (t - s).abs() > 4.0 * blur + limit {
                    break;
                }
                return Ok(Some((t, Some((u, v)))));
            }
            let c = -d;
            let det = a.dot(b.cross(c));
            if !det.is_finite() || det.abs() <= 1e-14 * a.length() * b.length() {
                break;
            }
            let rhs = -r;
            u += rhs.dot(b.cross(c)) / det;
            v += a.dot(rhs.cross(c)) / det;
            t += a.dot(b.cross(rhs)) / det;
            // Zweimal nacheinander neben dem Parameterbereich: Dort ist die Fläche zu Ende. Der Abstand
            // dorthin zählt, denn die Lage steht nur auf `blur` genau fest.
            let (cu, cv) = (u.clamp(u0, u1), v.clamp(v0, v1));
            let leaves = (u - cu).abs() > su || (v - cv).abs() > sv;
            outside = if leaves { outside + 1 } else { 0 };
            if outside == 2 {
                let away = (a * (u - cu)).length().max((b * (v - cv)).length());
                if away > AWAY_FACTOR * blur + limit {
                    return Ok(None);
                }
                break;
            }
            (u, v) = (cu, cv);
        }
        // Kein sauberer Durchstoß: Die Lage steht nur auf `blur` genau fest.
        let p = o + d * s;
        if near_rim(p, blur) {
            return Err("ray grazes the rim of a thread flank");
        }
        if outside == 2 {
            return Ok(None);
        }
        let (u, v) = self.params(n, p);
        let off = sf.point(u, v).distance(p);
        Ok((off <= 4.0 * self.dev).then_some((s, Some((u, v)))))
    }

    /// `F` ohne `D` an der Stelle `s`.
    fn straight(&self, l: &Line, s: f64) -> f64 {
        let q = l.o + l.d * s;
        q.z - self.k * q.x.hypot(q.y) - self.c * q.y.atan2(q.x) - self.z0
    }

    /// `F` an der Stelle `s`.
    fn along(&self, l: &Line, s: f64) -> f64 {
        let q = l.o + l.d * s;
        let r = q.x.hypot(q.y);
        q.z - self.k * r - self.bend_at(r) - self.c * q.y.atan2(q.x) - self.z0
    }

    /// Der Teil von `[a, b]` (ohne `D` monoton), auf dem `F` null werden kann, als Stücke, auf denen `g`
    /// monoton ist: ein einziges, wenn der Strahl dort steiler steht als `D`, sonst zwischen dichten
    /// Stützstellen samt den Umkehrstellen dazwischen.
    fn near_stops(
        &self,
        l: &Line,
        (mut a, mut b): (f64, f64),
        zone: f64,
        g: &dyn Fn(f64) -> f64,
        out: &mut Vec<(f64, f64)>,
    ) {
        let f = |s: f64| self.straight(l, s);
        let (fa, fb) = (f(a), f(b));
        if (fa > zone && fb > zone) || (fa < -zone && fb < -zone) {
            return;
        }
        let ends = (a, b);
        if fa.abs() > zone {
            a = solve_between(&|s| f(s) - zone.copysign(fa), ends.0, ends.1);
        }
        if fb.abs() > zone {
            b = solve_between(&|s| f(s) - zone.copysign(fb), ends.0, ends.1);
        }
        // Rundung: ein Hauch mehr, damit der Rand der Strecke sicher außerhalb liegt.
        let more = 1e-3 * (b - a);
        (a, b) = ((a - more).max(ends.0), (b + more).min(ends.1));
        if b <= a {
            return;
        }
        let slowest = [a, 0.5 * (a + b), b]
            .map(|s| self.rate(l, s).abs())
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        if slowest > 2.0 * self.bend_rate * l.w {
            out.push((a, b));
            return;
        }
        let at = |i: usize| a + (b - a) * i as f64 / GRAZE_PARTS as f64;
        let values: Vec<f64> = (0..=GRAZE_PARTS).map(|i| g(at(i))).collect();
        let mut last = a;
        for i in 1..=GRAZE_PARTS {
            if i < GRAZE_PARTS {
                let up = values[i] - values[i - 1];
                let on = values[i + 1] - values[i];
                if up * on < 0.0 {
                    let sign = up.signum();
                    let s = peak(&|s| sign * g(s), at(i - 1), at(i + 1));
                    // Zwei Umkehrstellen dicht beieinander dürfen sich nicht überholen.
                    if s > last {
                        out.push((last, s));
                        last = s;
                    }
                    continue;
                }
            }
            if at(i) > last {
                out.push((last, at(i)));
                last = at(i);
            }
        }
        if b > last {
            out.push((last, b));
        }
    }

    /// Ableitung von `F` ohne `D`.
    fn rate(&self, l: &Line, s: f64) -> f64 {
        let x = l.w * (s - l.near);
        let r2 = l.gap * l.gap + x * x;
        l.d.z - self.k * l.w * x / r2.sqrt() - self.c * l.h / r2
    }

    /// Nullstellen der Ableitung ([`Helicoid::rate`]). Mit `x = ϱ·tan φ` (Abstand `ϱ` von der Achse) und `t = sin φ` wird daraus
    /// `c·h·t² − k·w·ϱ²·t + (d_z·ϱ² − c·h) = 0`.
    fn turning_points(&self, l: &Line) -> impl Iterator<Item = f64> + use<> {
        let mut out = [None; 2];
        if l.w > 0.0 {
            let g2 = l.gap * l.gap;
            let (a, b, c) = (self.c * l.h, -self.k * l.w * g2, l.d.z * g2 - self.c * l.h);
            let disc = b * b - 4.0 * a * c;
            let roots = if disc < 0.0 {
                [f64::NAN; 2]
            } else {
                let q = -0.5 * (b + disc.sqrt().copysign(b));
                [q / a, c / q]
            };
            for (o, t) in out.iter_mut().zip(roots) {
                let rest = (1.0 - t) * (1.0 + t);
                if rest <= 0.0 || !rest.is_finite() {
                    continue;
                }
                // Nahe `|t| = 1` (der Strahl geht fast durch die Achse) aus `r² = c·h / (d_z − k·w·t)`.
                let x = if rest > 1e-6 {
                    l.gap * t / rest.sqrt()
                } else {
                    let r2 = a / (l.d.z - self.k * l.w * t);
                    (r2 - g2).max(0.0).sqrt().copysign(t)
                };
                let s = l.near + x / l.w;
                *o = s.is_finite().then_some(s);
            }
        }
        out.into_iter().flatten()
    }

    /// Strecken von `[start, end]`, auf denen der Strahl im Bereich von Radius und Winkel liegt.
    fn stretches(&self, l: &Line, start: f64, end: f64) -> Vec<(f64, f64)> {
        let mut stops = vec![start, end];
        for r in [self.radius.0, self.radius.1] {
            let x2 = r * r - l.gap * l.gap;
            if l.w > 0.0 && x2 > 0.0 {
                let x = x2.sqrt() / l.w;
                stops.extend([l.near - x, l.near + x]);
            }
        }
        for a in [self.angle.0, self.angle.1] {
            let (sin, cos) = a.sin_cos();
            let s = -(l.o.y * cos - l.o.x * sin) / (l.d.y * cos - l.d.x * sin);
            if s.is_finite() {
                stops.push(s);
            }
        }
        stops.retain(|s| *s >= start && *s <= end);
        stops.sort_by(f64::total_cmp);
        let mut out: Vec<(f64, f64)> = Vec::new();
        for w in stops.windows(2).filter(|w| w[1] > w[0]) {
            let q = l.o + l.d * (0.5 * (w[0] + w[1]));
            if !within(q.x.hypot(q.y), self.radius) || !within(q.y.atan2(q.x), self.angle) {
                continue;
            }
            out.push((w[0], w[1]));
        }
        out
    }
}

impl Line {
    fn new(o: DVec3, d: DVec3) -> Line {
        let w = d.x.hypot(d.y);
        let h = o.x * d.y - o.y * d.x;
        let (near, gap) = if w > 0.0 {
            (-(o.x * d.x + o.y * d.y) / (w * w), h.abs() / w)
        } else {
            (0.0, o.x.hypot(o.y))
        };
        Line {
            o,
            d,
            w,
            near,
            gap,
            h,
        }
    }
}

fn within(x: f64, (lo, hi): (f64, f64)) -> bool {
    x >= lo && x <= hi
}

/// Nullstelle der auf `[a, b]` monotonen Funktion `f` mit Vorzeichenwechsel (Regula falsi, abwechselnd
/// mit Halbieren).
fn solve_between(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let (mut fa, mut fb) = (f(a), f(b));
    for i in 0..ROOT_STEPS {
        let mid = 0.5 * (a + b);
        if mid <= a || mid >= b || fa == 0.0 || fb == 0.0 {
            break;
        }
        let cut = b - fb * (b - a) / (fb - fa);
        let m = if i % 3 != 2 && cut > a && cut < b {
            cut
        } else {
            mid
        };
        let fm = f(m);
        if (fm > 0.0) == (fa > 0.0) {
            (a, fa) = (m, fm);
        } else {
            (b, fb) = (m, fm);
        }
    }
    if fa.abs() < fb.abs() { a } else { b }
}

/// Stelle des größten Werts von `f` in `[a, b]` (ein Buckel) durch Dritteln.
fn peak(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    for _ in 0..PEAK_STEPS {
        let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if f(p) < f(q) {
            a = p;
        } else {
            b = q;
        }
    }
    0.5 * (a + b)
}

/// Löst das Gleichungssystem (rechte Seite in der letzten Spalte) mit Spaltentausch.
fn solve<const N: usize, const M: usize>(mut m: [[f64; M]; N]) -> Option<[f64; N]> {
    for i in 0..N {
        let p = (i..N).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, p);
        let pivot = m[i];
        if pivot[i] == 0.0 || !pivot[i].is_finite() {
            return None;
        }
        for row in m.iter_mut().skip(i + 1) {
            let f = row[i] / pivot[i];
            for (x, y) in row.iter_mut().zip(pivot) {
                *x -= f * y;
            }
        }
    }
    let mut x = [0.0; N];
    for i in (0..N).rev() {
        let known: f64 = (i + 1..N).map(|j| m[i][j] * x[j]).sum();
        x[i] = (m[i][M - 1] - known) / m[i][i];
    }
    x.iter().all(|x| x.is_finite()).then_some(x)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use planora_kernel::thread_form::{ThreadForm, is_thread_flank, thread_body};
    use planora_kernel::{Solid, Surface};
    use planora_math::DMat4;

    fn thread(right_handed: bool) -> Solid {
        let form = ThreadForm {
            crest: 4.925,
            root: 4.0705,
            flank: 4.464,
            pitch: 1.5,
            half_angle: PI / 6.0,
            right_handed,
        };
        thread_body(&form, &Frame::WORLD, 0.0, 4.6, 0.0).unwrap()
    }

    fn flanks(s: &Solid) -> Vec<std::sync::Arc<NurbsSurfaceData>> {
        s.faces
            .iter()
            .filter(|(_, f)| is_thread_flank(&f.surface, f.tag.as_ref()))
            .filter_map(|(_, f)| match &f.surface {
                Surface::Nurbs(n) => Some(n.clone()),
                _ => None,
            })
            .collect()
    }

    /// Jede Flanke eines gedrehten Gewindes wird erkannt: Anstieg, Neigung und Abweichung stimmen.
    #[test]
    fn every_flank_is_a_helicoid() {
        for right in [true, false] {
            let turn =
                DMat4::from_rotation_x(0.7) * DMat4::from_translation(DVec3::new(9.0, 3.0, 1.0));
            let s = thread(right).transformed(&turn).unwrap();
            let all = flanks(&s);
            assert!(all.len() >= 12);
            for n in all {
                let h = Helicoid::fit(&n).expect("Schraubenfläche");
                assert!((h.c.abs() - 1.5 / TAU).abs() < 1e-6, "{}", h.c);
                assert!((h.k.abs() - (PI / 6.0).tan()).abs() < 1e-5, "{}", h.k);
                assert!(h.dev < 1e-6, "{}", h.dev);
            }
        }
    }
}
