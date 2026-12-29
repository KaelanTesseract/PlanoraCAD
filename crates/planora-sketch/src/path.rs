//! Pfade aus Linien, Bögen und Linienzügen: Lage, Tangente und mitlaufende Drehung bei einer
//! Bogenlänge. Eine Rechnung für „Anordnung auf Pfad“ im Modell und in der Skizze, für Vorschau und
//! Griffe (gemessen in Fusion, `2026-12-26-tp12-muster-messung.md`).

use crate::model::{CurveId, CurveKind, Sketch};
use planora_kernel::Curve;
use planora_math::{DMat4, DQuat, DVec3, Frame, TAU};
use std::collections::VecDeque;

/// Teilung freier Kurven (Ellipsen, Splines) als Linienzug.
pub const PATH_POLY_STEPS: usize = 512;

/// Ein Stück eines Pfades in Laufrichtung.
#[derive(Clone, Debug, PartialEq)]
pub enum PathPiece {
    Line {
        a: DVec3,
        b: DVec3,
    },
    /// `center + radius (cos t ex + sin t ey)`, t von `t0` bis `t0 + sweep`.
    Arc {
        center: DVec3,
        ex: DVec3,
        ey: DVec3,
        radius: f64,
        t0: f64,
        sweep: f64,
    },
    /// Linienzug (Ellipse, Spline, Freiform: angenähert).
    Poly(Vec<DVec3>),
}

impl PathPiece {
    fn arc_point(center: DVec3, ex: DVec3, ey: DVec3, r: f64, t: f64) -> DVec3 {
        center + (ex * t.cos() + ey * t.sin()) * r
    }

    /// Anfangspunkt.
    pub fn start(&self) -> DVec3 {
        match self {
            PathPiece::Line { a, .. } => *a,
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                ..
            } => Self::arc_point(*center, *ex, *ey, *radius, *t0),
            PathPiece::Poly(p) => p[0],
        }
    }

    /// Endpunkt.
    pub fn end(&self) -> DVec3 {
        match self {
            PathPiece::Line { b, .. } => *b,
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => Self::arc_point(*center, *ex, *ey, *radius, t0 + sweep),
            PathPiece::Poly(p) => p[p.len() - 1],
        }
    }

    /// Länge in mm.
    pub fn length(&self) -> f64 {
        match self {
            PathPiece::Line { a, b } => a.distance(*b),
            PathPiece::Arc { radius, sweep, .. } => radius * sweep.abs(),
            PathPiece::Poly(p) => p.windows(2).map(|w| w[0].distance(w[1])).sum(),
        }
    }

    /// Dasselbe Stück andersherum.
    pub fn reversed(self) -> PathPiece {
        match self {
            PathPiece::Line { a, b } => PathPiece::Line { a: b, b: a },
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0: t0 + sweep,
                sweep: -sweep,
            },
            PathPiece::Poly(mut p) => {
                p.reverse();
                PathPiece::Poly(p)
            }
        }
    }

    /// Punkt und Einheitstangente bei der Bogenlänge `s` (0 ≤ s ≤ Länge).
    pub fn at(&self, s: f64) -> (DVec3, DVec3) {
        match self {
            PathPiece::Line { a, b } => {
                let d = (*b - *a).normalize_or_zero();
                (*a + d * s, d)
            }
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => {
                let t = t0 + sweep.signum() * s / radius;
                let tangent = (*ey * t.cos() - *ex * t.sin()) * sweep.signum();
                (Self::arc_point(*center, *ex, *ey, *radius, t), tangent)
            }
            PathPiece::Poly(p) => {
                let mut rest = s;
                for w in p.windows(2) {
                    let l = w[0].distance(w[1]);
                    if l <= 0.0 {
                        continue;
                    }
                    let d = (w[1] - w[0]) / l;
                    if rest <= l {
                        return (w[0] + d * rest, d);
                    }
                    rest -= l;
                }
                let n = p.len();
                let d = (p[n - 1] - p[n - 2]).normalize_or_zero();
                (p[n - 1], d)
            }
        }
    }

    /// Bogenlänge und Abstand des Punktes des Stücks, der `q` am nächsten liegt.
    pub fn closest(&self, q: DVec3) -> (f64, f64) {
        let on_segment = |a: DVec3, b: DVec3| {
            let l = a.distance(b);
            let s = if l > 0.0 {
                ((q - a).dot(b - a) / l).clamp(0.0, l)
            } else {
                0.0
            };
            let p = if l > 0.0 { a + (b - a) * (s / l) } else { a };
            (s, p.distance(q))
        };
        match self {
            PathPiece::Line { a, b } => on_segment(*a, *b),
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => {
                let l = q - *center;
                let t = l.dot(*ey).atan2(l.dot(*ex));
                // Winkel ab dem Anfang in Laufrichtung, in [0, 2π).
                let rel = ((t - t0) * sweep.signum()).rem_euclid(std::f64::consts::TAU);
                let mut best = (0.0, self.start().distance(q));
                let len = self.length();
                let e = (len, self.end().distance(q));
                if e.1 < best.1 {
                    best = e;
                }
                if rel <= sweep.abs() {
                    let s = rel * radius;
                    let d = self.at(s).0.distance(q);
                    if d < best.1 {
                        best = (s, d);
                    }
                }
                best
            }
            PathPiece::Poly(p) => {
                let mut acc = 0.0;
                let mut best = (0.0, f64::INFINITY);
                for w in p.windows(2) {
                    let (s, d) = on_segment(w[0], w[1]);
                    if d < best.1 {
                        best = (acc + s, d);
                    }
                    acc += w[0].distance(w[1]);
                }
                best
            }
        }
    }
}

/// Reiht Stücke zu einer Kette in Laufrichtung des ersten; jedes weitere kommt an das Ende oder den
/// Anfang (wenn nötig umgedreht). `None`: leer oder nicht zusammenhängend.
pub fn chain<T>(
    items: Vec<T>,
    ends: impl Fn(&T) -> (DVec3, DVec3),
    reverse: impl Fn(T) -> T,
    tol: f64,
) -> Option<Vec<T>> {
    let near = |a: DVec3, b: DVec3| a.distance(b) <= tol;
    let mut rest = items.into_iter();
    let mut out = VecDeque::from([rest.next()?]);
    let mut rest: Vec<T> = rest.collect();
    while !rest.is_empty() {
        let (head, tail) = (ends(&out[0]).0, ends(&out[out.len() - 1]).1);
        let i = rest.iter().position(|p| {
            let (a, b) = ends(p);
            near(a, tail) || near(b, tail) || near(b, head) || near(a, head)
        })?;
        let p = rest.remove(i);
        let (a, b) = ends(&p);
        if near(a, tail) {
            out.push_back(p);
        } else if near(b, tail) {
            out.push_back(reverse(p));
        } else if near(b, head) {
            out.push_front(p);
        } else {
            out.push_front(reverse(p));
        }
    }
    Some(out.into())
}

/// Kürzeste Drehung von `a` nach `b` (Einheitsvektoren). Bei einer Kehrtwende um Z, wenn `a`
/// senkrecht dazu steht, damit ein Pfad in der Skizzenebene darin bleibt.
fn bend(a: DVec3, b: DVec3) -> DQuat {
    if a.dot(b) > -1.0 + 1e-12 {
        return DQuat::from_rotation_arc(a, b);
    }
    let axis = if a.z.abs() < 1e-9 {
        DVec3::Z
    } else {
        a.any_orthonormal_vector()
    };
    DQuat::from_axis_angle(axis, std::f64::consts::PI)
}

impl PathPiece {
    /// Drehung der Tangente vom Anfang bis zur Bogenlänge `s`.
    fn turn(&self, s: f64) -> DQuat {
        match self {
            PathPiece::Line { .. } => DQuat::IDENTITY,
            PathPiece::Arc {
                ex,
                ey,
                radius,
                sweep,
                ..
            } => DQuat::from_axis_angle(
                ex.cross(*ey).normalize_or(DVec3::Z),
                sweep.signum() * s / radius,
            ),
            PathPiece::Poly(p) => {
                let mut out = DQuat::IDENTITY;
                let mut last: Option<DVec3> = None;
                let mut acc = 0.0;
                for w in p.windows(2) {
                    let l = w[0].distance(w[1]);
                    if l <= 0.0 {
                        continue;
                    }
                    if last.is_some() && acc >= s {
                        break;
                    }
                    let d = (w[1] - w[0]) / l;
                    if let Some(a) = last {
                        out = bend(a, d) * out;
                    }
                    last = Some(d);
                    acc += l;
                }
                out
            }
        }
    }
}

/// Eine Kette in Laufrichtung. Offen läuft sie hinter den Enden gerade weiter, geschlossen im
/// Kreis.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pieces: Vec<PathPiece>,
    length: f64,
    closed: bool,
}

impl Path {
    /// Aus Stücken in Laufrichtung ([`chain`]). `None`, wenn der Pfad keine Länge hat.
    pub fn new(mut pieces: Vec<PathPiece>, tol: f64) -> Option<Path> {
        pieces.retain(|p| p.length() > 0.0);
        let length: f64 = pieces.iter().map(PathPiece::length).sum();
        if !(length.is_finite() && length > tol) {
            return None;
        }
        let closed = pieces[0].start().distance(pieces[pieces.len() - 1].end()) <= tol;
        Some(Path {
            pieces,
            length,
            closed,
        })
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Derselbe Pfad vom anderen Ende.
    pub fn reversed(self) -> Path {
        Path {
            pieces: self
                .pieces
                .into_iter()
                .rev()
                .map(PathPiece::reversed)
                .collect(),
            ..self
        }
    }

    /// Umläufe und Rest eines geschlossenen Pfads; offen immer 0 Umläufe.
    fn wrap(&self, s: f64) -> (i32, f64) {
        if !self.closed {
            return (0, s);
        }
        // Knapp vor dem Umlauf ist der Umlauf: `n · (L/n)` trifft L nicht immer genau.
        let k = ((s / self.length) + 1e-12).floor();
        (k as i32, (s - k * self.length).max(0.0))
    }

    /// Stück bei der Bogenlänge `s ≥ 0` ab dem Anfang und der Rest darin; hinter dem Ende das
    /// letzte. An einer Ecke gilt das Stück davor (gemessen).
    fn piece_at(&self, s: f64) -> (usize, f64) {
        let mut rest = s;
        for (i, p) in self.pieces.iter().enumerate() {
            let l = p.length();
            if rest <= l + 1e-9 || i + 1 == self.pieces.len() {
                return (i, rest);
            }
            rest -= l;
        }
        (0, 0.0)
    }

    /// Punkt und Einheitstangente bei der Bogenlänge `s`.
    pub fn at(&self, s: f64) -> (DVec3, DVec3) {
        let (_, s) = self.wrap(s);
        if s < 0.0 {
            let (p, t) = self.pieces[0].at(0.0);
            return (p + t * s, t);
        }
        let (i, rest) = self.piece_at(s);
        let piece = &self.pieces[i];
        let l = piece.length();
        let (p, t) = piece.at(rest.min(l));
        (p + t * (rest - l).max(0.0), t)
    }

    /// Bogenlänge des Pfadpunkts, der `q` am nächsten liegt.
    pub fn closest(&self, q: DVec3) -> f64 {
        let mut acc = 0.0;
        let mut best = (0.0, f64::INFINITY);
        for p in &self.pieces {
            let (s, d) = p.closest(q);
            if d < best.1 {
                best = (acc + s, d);
            }
            acc += p.length();
        }
        best.0
    }

    /// Ein beim Wählen geschlossener Pfad, der seitdem offen ist (Ecke gerundet oder gefast): Er
    /// beginnt wie in Fusion am freien Ende der zuerst gewählten Kurve (M-D6). `parts` sind die
    /// Enden der Kurven in der Reihenfolge der Auswahl.
    pub fn from_first_free_end(
        self,
        parts: impl IntoIterator<Item = [DVec3; 2]>,
        tol: f64,
    ) -> Path {
        if self.closed {
            return self;
        }
        let [head, tail] = [self.at(0.0).0, self.at(self.length).0];
        let touches = |e: &[DVec3; 2], q: DVec3| e.iter().any(|p| p.distance(q) <= tol);
        let first = parts
            .into_iter()
            .find(|e| touches(e, head) || touches(e, tail));
        match first {
            Some(e) if !touches(&e, head) => self.reversed(),
            _ => self,
        }
    }

    /// Liegt das Ende näher an `q` als der Anfang? Dann beginnt eine neue Anordnung dort.
    pub fn starts_far_from(&self, q: DVec3) -> bool {
        !self.closed && self.at(self.length).0.distance(q) < self.at(0.0).0.distance(q)
    }

    /// Mitlaufende Drehung vom Anfang bis `s`.
    fn turn_from_start(&self, s: f64) -> DQuat {
        let (loops, s) = self.wrap(s);
        let upto = |last: usize, rest: f64| {
            let mut out = DQuat::IDENTITY;
            for i in 0..=last {
                let p = &self.pieces[i];
                if i > 0 {
                    let before = &self.pieces[i - 1];
                    out = bend(before.at(before.length()).1, p.at(0.0).1) * out;
                }
                let l = p.length();
                out = p.turn(if i == last { rest.clamp(0.0, l) } else { l }) * out;
            }
            out
        };
        let (i, rest) = self.piece_at(s.max(0.0));
        let part = upto(i, rest);
        if loops == 0 {
            return part;
        }
        let end = self.pieces.len() - 1;
        let last = &self.pieces[end];
        let mut round =
            bend(last.at(last.length()).1, self.pieces[0].at(0.0).1) * upto(end, last.length());
        if loops < 0 {
            round = round.inverse();
        }
        (0..loops.unsigned_abs()).fold(part, |q, _| q * round)
    }

    /// Drehung, die ein mit dem Pfad laufendes Objekt von `from` bis `to` macht.
    pub fn turn(&self, from: f64, to: f64) -> DQuat {
        (self.turn_from_start(to) * self.turn_from_start(from).inverse()).normalize()
    }
}

impl Sketch {
    /// Die Kurve als Pfadstück in ihrer Laufrichtung, mit `frame` als Lage der Skizze. `None`, wenn
    /// es sie nicht gibt.
    pub fn path_piece(&self, curve: CurveId, frame: &Frame) -> Option<PathPiece> {
        if let Some(piece) = self.lifted_piece(curve, frame) {
            return Some(piece);
        }
        let arc = |center: planora_math::DVec2, radius, t0, sweep| PathPiece::Arc {
            center: frame.point(center.x, center.y, 0.0),
            ex: frame.x,
            ey: frame.y,
            radius,
            t0,
            sweep,
        };
        Some(match &self.curve(curve)?.kind {
            CurveKind::Line { a, b } => {
                let world = |p| self.point_xyz(p).ok().map(|l| frame.point(l.x, l.y, l.z));
                PathPiece::Line {
                    a: world(*a)?,
                    b: world(*b)?,
                }
            }
            CurveKind::Circle { center, radius } => {
                arc(self.pos(*center), self.vars[*radius], 0.0, TAU)
            }
            CurveKind::Arc { center, start, end } => {
                let c = self.pos(*center);
                let (ds, de) = (self.pos(*start) - c, self.pos(*end) - c);
                let t0 = ds.y.atan2(ds.x);
                let sweep = (de.y.atan2(de.x) - t0).rem_euclid(TAU);
                arc(c, ds.length(), t0, if sweep > 0.0 { sweep } else { TAU })
            }
            _ => {
                let line = self.curve_polyline(curve, PATH_POLY_STEPS)?;
                PathPiece::Poly(line.iter().map(|p| frame.point(p.x, p.y, 0.0)).collect())
            }
        })
    }

    /// Pfadstück einer Kurve, die die Skizzenebene verlässt (3D-Skizze). `None`, wenn sie darin
    /// liegt (dann bleibt es bei der Rechnung in der Ebene) oder eine Linie ist.
    fn lifted_piece(&self, curve: CurveId, frame: &Frame) -> Option<PathPiece> {
        if !self.is_3d_curve(curve) {
            return None;
        }
        let steps = match &self.curve(curve)?.kind {
            CurveKind::Line { .. } => return None,
            // Je Spanne eines Splines so fein wie sonst je Kurve.
            CurveKind::Spline { points, .. } => PATH_POLY_STEPS.max(64 * (points.len() - 1)),
            _ => PATH_POLY_STEPS,
        };
        let (local, t0, t1) = self.curve_in(curve, &Frame::WORLD)?;
        let at = |k: usize| local.point(t0 + (t1 - t0) * k as f64 / steps as f64);
        if (0..=steps).all(|k| at(k).z == 0.0) {
            return None;
        }
        let world = |p: DVec3| frame.point(p.x, p.y, p.z);
        Some(match &local {
            Curve::Circle { frame: f, radius } => {
                let dir = |v: DVec3| frame.x * v.x + frame.y * v.y + frame.z * v.z;
                PathPiece::Arc {
                    center: world(f.origin),
                    ex: dir(f.x),
                    ey: dir(f.y),
                    radius: *radius,
                    t0,
                    sweep: t1 - t0,
                }
            }
            _ => PathPiece::Poly((0..=steps).map(|k| world(at(k))).collect()),
        })
    }
}

/// Exemplare auf einem Pfad: Nummer und Bogenlänge ab dem Startpunkt. Bei gerader Anzahl und
/// „Symmetrisch“ liegt das überzählige in Minusrichtung. Anzahl 0 zählt wie 1.
pub fn path_steps(count: u32, value: f64, extent: bool, symmetric: bool) -> Vec<(i32, f64)> {
    let n = count.max(1);
    let gaps = f64::from((n - 1).max(1));
    let step = match (extent, symmetric) {
        (false, _) => value,
        (true, false) => value / gaps,
        (true, true) => 2.0 * value / gaps,
    };
    let first = if symmetric { -((n / 2) as i32) } else { 0 };
    (first..first + n as i32)
        .map(|k| (k, f64::from(k) * step))
        .collect()
}

/// Wie Objekte einem Pfad folgen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathRun {
    /// Startpunkt als Anteil der Länge, 0…1.
    pub start: f64,
    /// „Pfadrichtung“: Die Objekte drehen sich mit. Sonst („Identisch“) nur verschoben.
    pub along: bool,
    /// Mitte der gemeinsamen Hülle aller Objekte: Um ihren nächsten Pfadpunkt wird gedreht.
    pub near: DVec3,
}

impl PathRun {
    /// Strecke, auf die sich die Exemplare verteilen: Der eingegebene Abstand `value` zählt wie in
    /// Fusion ab dem Anfang des Pfads, nicht ab dem Startpunkt. Nicht positiv, wenn er davor endet.
    pub fn span(&self, path: &Path, value: f64) -> f64 {
        value - self.start * path.length()
    }

    /// Bogenlänge ab dem Startpunkt, bei der die Mitte `near` eines mitlaufenden Objekts der
    /// Stelle `p` am nächsten kommt (Zug an einem Griff). Hinter offenen Enden zählt der gerade
    /// Verlauf weiter.
    pub fn travel(&self, path: &Path, p: DVec3) -> f64 {
        let start = self.start * path.length;
        let anchor = if self.along {
            path.at(path.closest(self.near)).0
        } else {
            self.near
        };
        let p = p - anchor + path.at(start).0;
        let s = path.closest(p);
        let end = s <= 1e-9 || s >= path.length - 1e-9;
        let beyond = if end && !path.closed {
            let (q, t) = path.at(s);
            (p - q).dot(t)
        } else {
            0.0
        };
        s + beyond - start
    }

    /// Bewegung des Exemplars bei der Bogenlänge `s` ab dem Startpunkt.
    pub fn motion(&self, path: &Path, s: f64) -> DMat4 {
        let start = self.start * path.length();
        let shift = path.at(start + s).0 - path.at(start).0;
        if !self.along || s == 0.0 {
            return DMat4::from_translation(shift);
        }
        let q = path.closest(self.near);
        let foot = path.at(q).0;
        DMat4::from_translation(foot + shift)
            * DMat4::from_quat(path.turn(q, start + s))
            * DMat4::from_translation(-foot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, TAU};

    const TOL: f64 = 1e-6;

    fn v(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    fn arc(center: DVec3, radius: f64, t0: f64, sweep: f64) -> PathPiece {
        PathPiece::Arc {
            center,
            ex: DVec3::X,
            ey: DVec3::Y,
            radius,
            t0,
            sweep,
        }
    }

    fn line(a: DVec3, b: DVec3) -> PathPiece {
        PathPiece::Line { a, b }
    }

    fn joined(pieces: Vec<PathPiece>) -> Path {
        let ends = |p: &PathPiece| (p.start(), p.end());
        Path::new(chain(pieces, ends, PathPiece::reversed, TOL).unwrap(), TOL).unwrap()
    }

    /// Linie 40 mm in X, dann Viertelbogen r = 20 nach +Y.
    fn line_arc() -> Path {
        joined(vec![
            line(DVec3::ZERO, v(40.0, 0.0, 0.0)),
            arc(v(40.0, 20.0, 0.0), 20.0, -FRAC_PI_2, FRAC_PI_2),
        ])
    }

    fn run(near: DVec3) -> PathRun {
        PathRun {
            start: 0.0,
            along: true,
            near,
        }
    }

    #[track_caller]
    fn near(a: DVec3, b: DVec3, tol: f64) {
        assert!(a.distance(b) <= tol, "{a} instead of {b}");
    }

    /// Winkel (Grad) um `axis`.
    #[track_caller]
    fn turned(m: &DMat4, axis: DVec3, degrees: f64) {
        let q = DQuat::from_mat4(m);
        let want = DQuat::from_axis_angle(axis.normalize(), degrees.to_radians());
        assert!(
            q.angle_between(want) < 2e-5,
            "{:?} instead of {degrees} about {axis}",
            q.to_axis_angle()
        );
    }

    #[test]
    fn copies_follow_line_and_arc() {
        let p = line_arc();
        // Ebene bei x = 15, Punkt (10,10), Achse (10,10): Exemplar 3 im Abstand 20.
        let m = run(v(15.0, 0.0, 0.0)).motion(&p, 60.0);
        near(
            m.transform_point3(v(15.0, 0.0, 0.0)),
            v(71.829, 9.194, 0.0),
            1e-3,
        );
        turned(&m, DVec3::Z, 57.296);
        let m = run(v(10.0, 10.0, 0.0)).motion(&p, 60.0);
        near(
            m.transform_point3(v(10.0, 10.0, 0.0)),
            v(58.415, 14.597, 0.0),
            1e-3,
        );
        // Auf der Linie nur verschoben, auch genau am Übergang.
        for s in [20.0, 40.0] {
            let m = run(v(28.75, 11.5, 2.0)).motion(&p, s);
            near(m.transform_point3(DVec3::ZERO), v(s, 0.0, 0.0), 1e-9);
            turned(&m, DVec3::Z, 0.0);
        }
    }

    #[test]
    fn identical_only_shifts() {
        let r = PathRun {
            along: false,
            ..run(v(15.0, 0.0, 0.0))
        };
        let m = r.motion(&line_arc(), 60.0);
        near(m.transform_point3(DVec3::ZERO), v(56.829, 9.194, 0.0), 1e-3);
        turned(&m, DVec3::Z, 0.0);
    }

    #[test]
    fn the_turn_starts_at_the_point_next_to_the_objects() {
        // L-Körper am Bogen: Mitte seiner Hülle, hier hinter dem Anfang gemessen (−20).
        let m = run(v(56.0, 16.5, 5.0)).motion(&line_arc(), -20.0);
        turned(&m, DVec3::NEG_Z, 77.661);
        near(
            m.transform_point3(DVec3::ZERO),
            v(11.452, 70.528, 0.0),
            2e-3,
        );
        // Körper am fernen Ende, Pfad von dort (Start 1 und umgekehrt in Fusion).
        let m = run(v(57.5, 22.5, 2.0)).motion(&line_arc().reversed(), 10.0);
        turned(&m, DVec3::NEG_Z, 28.648);
        near(
            m.transform_point3(DVec3::ZERO),
            v(-4.692, 21.625, 0.0),
            1e-3,
        );
        assert!(line_arc().starts_far_from(v(57.5, 22.5, 2.0)));
        assert!(!line_arc().starts_far_from(v(1.0, 2.0, 0.0)));
    }

    #[test]
    fn the_turn_runs_along_around_corners_in_space() {
        let p = joined(vec![
            line(DVec3::ZERO, v(30.0, 0.0, 0.0)),
            line(v(30.0, 30.0, 0.0), v(30.0, 0.0, 0.0)),
            line(v(30.0, 30.0, 0.0), v(30.0, 30.0, 30.0)),
        ]);
        let r = run(v(0.0, -4.0, 1.0));
        let m = r.motion(&p, 42.0);
        turned(&m, DVec3::Z, 90.0);
        near(m.transform_point3(DVec3::ZERO), v(30.0, 12.0, 0.0), 1e-9);
        let m = r.motion(&p, 70.0);
        turned(&m, v(1.0, -1.0, 1.0), 120.0);
        near(m.transform_point3(DVec3::ZERO), v(30.0, 30.0, 10.0), 1e-9);
    }

    #[test]
    fn half_turns_and_closed_paths() {
        let start = v(0.0, 0.0, 0.0);
        let p = joined(vec![arc(
            v(0.0, 20.0, 0.0),
            20.0,
            -FRAC_PI_2,
            1.5 * TAU / 2.0,
        )]);
        turned(&run(start).motion(&p, 20.0 * TAU / 2.0), DVec3::Z, 180.0);
        let circle = joined(vec![arc(DVec3::ZERO, 20.0, 0.0, TAU)]);
        assert!(circle.is_closed());
        let r = run(v(20.0, 0.0, 2.0));
        for (s, w) in [
            (40.0, 114.592),
            (80.0, -130.817),
            (160.0, 98.366),
            (-40.0, -114.592),
        ] {
            let m = r.motion(&circle, s);
            turned(&m, DVec3::Z, w);
            near(m.transform_point3(DVec3::ZERO), DVec3::ZERO, 1e-9);
        }
    }

    /// Ausdehnung = Umfang: Das letzte Exemplar liegt gerade auf dem Original.
    #[test]
    fn a_full_round_of_a_rectangle_ends_on_the_original() {
        let c = [
            v(0.0, 0.0, 0.0),
            v(30.0, 0.0, 0.0),
            v(30.0, 10.0, 0.0),
            v(0.0, 10.0, 0.0),
        ];
        let p = joined((0..4).map(|k| line(c[k], c[(k + 1) % 4])).collect());
        for (n, start) in [(4, 0.0), (7, 0.0), (7, 0.3)] {
            let r = PathRun {
                start,
                ..run(v(1.0, 0.0, 0.0))
            };
            let (_, s) = *path_steps(n, p.length(), true, false).last().unwrap();
            let m = r.motion(&p, s);
            near(m.transform_point3(v(1.0, 2.0, 0.0)), v(1.0, 2.0, 0.0), 1e-6);
        }
    }

    #[test]
    fn chains_need_connected_pieces() {
        let ends = |p: &PathPiece| (p.start(), p.end());
        let far = vec![
            line(DVec3::ZERO, DVec3::X),
            line(v(3.0, 0.0, 0.0), v(4.0, 0.0, 0.0)),
        ];
        assert!(chain(far, ends, PathPiece::reversed, TOL).is_none());
        assert!(chain(Vec::new(), ends, PathPiece::reversed, TOL).is_none());
        assert!(Path::new(vec![line(DVec3::X, DVec3::X)], TOL).is_none());
        assert!(Path::new(Vec::new(), TOL).is_none());
    }

    #[test]
    fn steps_as_measured() {
        let numbers = |s: &[(i32, f64)]| s.iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(
            path_steps(3, 20.0, false, false),
            [(0, 0.0), (1, 20.0), (2, 40.0)]
        );
        let s = path_steps(4, 10.0, false, true);
        assert_eq!(numbers(&s), [-2, -1, 0, 1]);
        assert_eq!(s[0].1, -20.0);
        assert!((path_steps(4, 40.0, true, true)[3].1 - 26.667).abs() < 1e-3);
        assert_eq!(path_steps(3, 40.0, true, true)[2].1, 40.0);
        assert_eq!(path_steps(3, 40.0, true, false)[2], (2, 40.0));
        for n in [0, 1] {
            assert_eq!(path_steps(n, 40.0, true, true), [(0, 0.0)]);
        }
    }

    /// Ein Linienzug dreht wie der Bogen, den er annähert.
    #[test]
    fn a_polyline_turns_like_its_arc() {
        let a = arc(v(0.0, 20.0, 0.0), 20.0, -FRAC_PI_2, FRAC_PI_2);
        let l = a.length();
        let pts = (0..=512)
            .map(|k| a.at(l * f64::from(k) / 512.0).0)
            .collect();
        let p = joined(vec![PathPiece::Poly(pts)]);
        let m = run(DVec3::ZERO).motion(&p, l * 0.5);
        let q = DQuat::from_mat4(&m).to_axis_angle();
        assert!((q.1.to_degrees() - 45.0).abs() < 0.2, "{q:?}");
    }
}
