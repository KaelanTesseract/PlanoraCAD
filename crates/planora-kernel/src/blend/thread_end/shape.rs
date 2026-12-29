//! Umriss des Gewindes an der Stirn als Höhenfunktion über Winkel und Tiefe.
//!
//! Alles rechnet in Zylinderkoordinaten um die Gewindeachse: Winkel `phi` (so gezählt, dass die
//! Gänge mit der Tiefe zu größeren Winkeln wandern) und Tiefe unter der Stirn. Der Wert `s` ist
//! der Radius, innen der negative Radius; Material liegt immer bei kleinerem `s`.
//!
//! Die Stirn ist die Vereinigung aus dem Kern (Grund) und den Zähnen. Jede Fläche bekommt ihren
//! eigenen Fasen- oder Rundungsstreifen, dann werden die Teile wieder zusammengesetzt: am Zahn
//! gilt das kleinste `s`, zwischen Zahn und Kern das größte. Die Streifen laufen dadurch an den
//! Ecken auf Gehrung und enden nicht an den schmalen Flächen des Gewindes.

use planora_math::{DVec2, PI, TAU};
use std::f64::consts::FRAC_PI_2;

/// Ab diesem Winkel zählt die Tiefe unter einer Rundung geradlinig weiter.
pub(super) const LAST_ANGLE: f64 = 3.0;
const STEPS: usize = 60;
const NEAR: f64 = 1e-14;
const SPRING_PROBES: usize = 24;

/// Maße der Fase (auf der Stirn, auf der Seitenfläche) oder Radius der Rundung.
#[derive(Clone, Copy, Debug)]
pub(super) enum Law {
    Chamfer { flat: f64, side: f64 },
    Fillet(f64),
}

/// Gewindeflanke `s = crest + slope · (phi − turn · Tiefe − at)`, dazu die kleine Abweichung der
/// gespeicherten Kurve von dieser Geraden.
#[derive(Clone, Debug)]
pub(super) struct Flank {
    pub at: f64,
    pub slope: f64,
    /// Winkel von der Spitze bis zum Grund, mit Vorzeichen.
    pub width: f64,
    pub ripple: Ripple,
}

/// Abweichung einer Flanke von der gleichmäßigen Steigung (bis etwa 1e-5 mm). Der Gewindebau
/// nähert den Umriss mit einer Freiformkurve an; ohne die Abweichung lägen neue Kanten neben der
/// Fläche. Gezählt von 0 (Spitze) bis 1 (Grund), stückweise zwischen den Knoten der Kurve.
#[derive(Clone, Debug, Default)]
pub(super) struct Ripple {
    pieces: Vec<Piece>,
}

#[derive(Clone, Debug)]
struct Piece {
    from: f64,
    to: f64,
    values: [f64; NODES],
}

/// Stützstellen je Stück (Tschebyschow).
const NODES: usize = 14;
/// Auf dieser Länge klingt die Abweichung neben der Flanke aus.
const FADE: f64 = 0.1;

impl Piece {
    fn node(k: usize) -> f64 {
        0.5 - 0.5 * (PI * k as f64 / (NODES - 1) as f64).cos()
    }

    fn at(&self, x: f64) -> f64 {
        let y = (x - self.from) / (self.to - self.from);
        let (mut top, mut bottom) = (0.0, 0.0);
        for (k, value) in self.values.iter().enumerate() {
            let d = y - Self::node(k);
            if d == 0.0 {
                return *value;
            }
            let half = if k == 0 || k == NODES - 1 { 0.5 } else { 1.0 };
            let weight = if k % 2 == 0 { half } else { -half } / d;
            top += weight * value;
            bottom += weight;
        }
        top / bottom
    }
}

impl Ripple {
    /// `off(x)` an den Stellen zwischen den Grenzen `breaks`.
    pub fn new(breaks: &[f64], off: impl Fn(usize, f64) -> Option<f64>) -> Option<Ripple> {
        let mut pieces = Vec::new();
        for (i, w) in breaks.windows(2).enumerate() {
            let mut values = [0.0; NODES];
            for (k, value) in values.iter_mut().enumerate() {
                *value = off(i, w[0] + (w[1] - w[0]) * Piece::node(k))?;
            }
            pieces.push(Piece {
                from: w[0],
                to: w[1],
                values,
            });
        }
        Some(Ripple { pieces })
    }

    fn at(&self, x: f64) -> f64 {
        let (Some(first), Some(last)) = (self.pieces.first(), self.pieces.last()) else {
            return 0.0;
        };
        let past = (first.from - x).max(x - last.to).max(0.0) / FADE;
        if past > 2.0 {
            return 0.0;
        }
        let piece = self.pieces.iter().find(|p| x < p.to).unwrap_or(last);
        // Neben der Flanke läuft die Abweichung glatt aus.
        piece.at(x) * (-past.powi(4)).exp()
    }
}

/// Teil des Umrisses. Die Zahl ist die Nummer des Zahns, die zweite der Abschnitt der Höhe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Plane,
    Floor,
    CrestBlend(i32),
    Crest(i32, usize),
    RootBlend,
    Root(usize),
    Strip(usize, i32),
    Flank(usize, i32, usize),
}

impl Part {
    /// Derselbe Teil eine Umdrehung weiter.
    pub fn next_turn(self) -> Part {
        match self {
            Part::CrestBlend(n) => Part::CrestBlend(n + 1),
            Part::Crest(n, b) => Part::Crest(n + 1, b),
            Part::Strip(i, n) => Part::Strip(i, n + 1),
            Part::Flank(i, n, b) => Part::Flank(i, n + 1, b),
            other => other,
        }
    }

    fn band(self) -> Option<usize> {
        match self {
            Part::Crest(_, b) | Part::Root(b) | Part::Flank(_, _, b) => Some(b),
            _ => None,
        }
    }

    /// Fläche des Gewindes selbst, kein Streifen?
    pub fn is_thread(self) -> bool {
        self.band().is_some()
    }

    /// Liegen beide auf derselben Fläche, nur in verschiedenen Abschnitten?
    pub fn same_face(self, other: Part) -> bool {
        match (self, other) {
            (Part::Crest(a, _), Part::Crest(b, _)) => a == b,
            (Part::Root(_), Part::Root(_)) => true,
            (Part::Flank(i, a, _), Part::Flank(j, b, _)) => i == j && a == b,
            _ => false,
        }
    }
}

/// Querschnitt eines Streifens senkrecht zu seiner Kante.
#[derive(Clone, Copy, Debug)]
struct Cross {
    from: DVec2,
    /// Fase: Weg bis zur Seitenfläche. Rundung: Einheitsrichtung zum Berührpunkt.
    to: DVec2,
    /// Laufwert am Berührpunkt der Seitenfläche.
    end: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Shape {
    /// 1 außen, −1 innen.
    pub side: f64,
    /// Drehung je Tiefe, immer positiv.
    pub turn: f64,
    pub crest: f64,
    pub root: f64,
    /// Flanke hinter und vor dem Zahn (in Richtung `phi`).
    pub flanks: [Flank; 2],
    pub law: Law,
    /// Laufwerte der Abschnittsgrenzen.
    pub bands: Vec<f64>,
    /// Laufwert am unteren Rand.
    pub floor: f64,
    /// Kleinster und größter Laufwert, an dem jeder Streifen auf seiner Flanke endet.
    pub springs: [[f64; 2]; 2],
}

impl Shape {
    /// Tiefe unter der Stirn zum Laufwert `w`. Bei der Fase ist er die Tiefe selbst, bei der
    /// Rundung der Winkel am Kreis: So bleibt alles glatt bis an die Stirn.
    pub fn depth(&self, w: f64) -> f64 {
        match self.law {
            Law::Chamfer { .. } => w,
            Law::Fillet(r) if w <= LAST_ANGLE => r * (1.0 - w.cos()),
            Law::Fillet(r) => r * (1.0 - LAST_ANGLE.cos() + LAST_ANGLE.sin() * (w - LAST_ANGLE)),
        }
    }

    /// Umkehrung von [`Self::depth`].
    pub fn run(&self, depth: f64) -> f64 {
        match self.law {
            Law::Chamfer { .. } => depth,
            Law::Fillet(r) => {
                let last = 1.0 - LAST_ANGLE.cos();
                let x = depth / r;
                if x <= last {
                    (1.0 - x).acos()
                } else {
                    LAST_ANGLE + (x - last) / LAST_ANGLE.sin()
                }
            }
        }
    }

    /// Maß auf der Stirn.
    pub fn flat(&self) -> f64 {
        match self.law {
            Law::Chamfer { flat, .. } => flat,
            Law::Fillet(r) => r,
        }
    }

    /// Laufwert, an dem der Streifen an Spitze und Grund endet.
    pub fn wall_end(&self) -> f64 {
        match self.law {
            Law::Chamfer { side, .. } => side,
            Law::Fillet(_) => FRAC_PI_2,
        }
    }

    fn flank(&self, i: usize, phi: f64, depth: f64) -> f64 {
        let f = &self.flanks[i];
        let behind = phi - self.turn * depth - f.at;
        self.crest + f.slope * behind + f.ripple.at(behind / f.width)
    }

    /// Winkel zum Anteil `x` der Flanke (0 Spitze, 1 Grund) in der Tiefe `depth`, und `s` dort.
    pub fn flank_point(&self, i: usize, x: f64, depth: f64) -> (f64, f64) {
        let f = &self.flanks[i];
        let phi = f.at + self.turn * depth + x * f.width;
        (phi, self.flank(i, phi, depth))
    }

    /// Abtrag an einer Wand mit festem Radius.
    fn wall_cut(&self, w: f64) -> f64 {
        match self.law {
            Law::Chamfer { flat, side } => flat * (1.0 - w / side),
            Law::Fillet(r) => r * (1.0 - w.sin()),
        }
    }

    fn cross(&self, i: usize, u: f64) -> Option<Cross> {
        match self.law {
            Law::Chamfer { flat, side } => self.chamfer_cross(i, u, flat, side),
            Law::Fillet(r) => self.fillet_cross(i, u, r),
        }
    }

    /// `u` ist der Winkel des Kantenpunkts. Beide Abstände sind Sehnen im Schnitt senkrecht zur
    /// Kante, wie bei jeder anderen Fase.
    fn chamfer_cross(&self, i: usize, u: f64, flat: f64, side: f64) -> Option<Cross> {
        let radius = self.side * self.flank(i, u, 0.0);
        if radius <= 2.0 * flat.max(side) * f64::EPSILON.sqrt() {
            return None;
        }
        let out = DVec2::from_angle(u);
        let p = out * radius;
        // Ins Material: gegen die Steigung von `s − Flanke`.
        let into = -(out * self.side - out.perp() * (self.flanks[i].slope / radius)).normalize();
        let over = |a: f64| {
            let q = p + into * (side * a.cos());
            let phi = u + wrapped(q.to_angle() - u);
            self.side * q.length() - self.flank(i, phi, side * a.sin())
        };
        // An der Tangentialebene gemessen, dann Sekanten auf der wirklichen Flanke.
        let slope = self.flanks[i].slope;
        let mut a0 = (1.0f64.hypot(slope / radius)).atan2(slope * self.turn);
        let mut f0 = over(a0);
        let mut a = a0 + 1e-4;
        for _ in 0..STEPS {
            let f = over(a);
            if f == f0 {
                break;
            }
            let next = a - f * (a - a0) / (f - f0);
            if !(next > 0.0 && next < PI) {
                return None;
            }
            (a0, f0) = (a, f);
            a = next;
            if (a - a0).abs() < NEAR {
                break;
            }
        }
        if over(a).abs() > 1e-9 {
            return None;
        }
        let from = p + into * flat;
        Some(Cross {
            from,
            to: p + into * (side * a.cos()) - from,
            end: side * a.sin(),
        })
    }

    /// `u` ist der Winkel des Berührpunkts auf der Flanke; die Kugelmitte liegt in der Tiefe `r`.
    fn fillet_cross(&self, i: usize, u: f64, r: f64) -> Option<Cross> {
        let slope = self.flanks[i].slope;
        let down = slope * self.turn;
        let mut depth = r;
        let mut last = f64::INFINITY;
        for _ in 0..STEPS {
            let radius = self.side * self.flank(i, u, depth);
            if radius <= r * f64::EPSILON.sqrt() {
                return None;
            }
            let steep = 1.0 + (slope / radius).powi(2) + down * down;
            let next = r * (1.0 + down / steep.sqrt());
            let step = (next - depth).abs();
            depth = next;
            if step >= last || step < NEAR * r {
                break;
            }
            last = step;
        }
        let radius = self.side * self.flank(i, u, depth);
        let out = DVec2::from_angle(u);
        let flat = out * self.side - out.perp() * (slope / radius);
        let length = (flat.length_squared() + down * down).sqrt();
        let across = flat / length;
        Some(Cross {
            from: out * radius - across * r,
            to: across.normalize(),
            end: (-down / length).acos(),
        })
    }

    fn strip_at(&self, cross: &Cross, w: f64) -> DVec2 {
        match self.law {
            Law::Chamfer { .. } => cross.from + cross.to * (w / cross.end),
            Law::Fillet(r) => cross.from + cross.to * (r * w.sin()),
        }
    }

    /// Punkt des Streifens (in der Stirnebene) und Laufwert: `u` längs der Kante, `x` quer von 0
    /// (Stirn) bis 1 (Flanke).
    pub fn strip_point(&self, i: usize, u: f64, x: f64) -> Option<(DVec2, f64)> {
        let cross = self.cross(i, u)?;
        let w = x * cross.end;
        Some((self.strip_at(&cross, w), w))
    }

    /// Lage `(u, x)` auf dem Streifen zum Winkel `phi` und Laufwert `w`.
    pub fn strip_place(&self, i: usize, phi: f64, w: f64) -> Option<(f64, f64)> {
        let u = self.along(i, phi, |_| w)?;
        Some((u, w / self.cross(i, u)?.end))
    }

    /// Sucht `u` so, dass der Streifen beim Laufwert `run(Querschnitt)` den Winkel `phi` hat.
    fn along(&self, i: usize, phi: f64, run: impl Fn(&Cross) -> f64) -> Option<f64> {
        let miss = |u: f64| {
            let cross = self.cross(i, u)?;
            let p = self.strip_at(&cross, run(&cross));
            Some(wrapped(p.to_angle() - phi))
        };
        let (mut u0, mut f0) = (phi, miss(phi)?);
        if f0 == 0.0 {
            return Some(u0);
        }
        let mut u1 = u0 - f0;
        for _ in 0..STEPS {
            let f1 = miss(u1)?;
            if f1.abs() < NEAR || f1 == f0 {
                return Some(u1);
            }
            let next = u1 - f1 * (u1 - u0) / (f1 - f0);
            if !next.is_finite() || (next - phi).abs() > PI {
                return None;
            }
            (u0, f0) = (u1, f1);
            if (next - u1).abs() < NEAR {
                return Some(next);
            }
            u1 = next;
        }
        Some(u1)
    }

    /// Laufwert, an dem der Streifen beim Winkel `phi` auf seiner Flanke endet.
    fn spring(&self, i: usize, phi: f64) -> Option<f64> {
        let u = self.along(i, phi, |c| c.end)?;
        Some(self.cross(i, u)?.end)
    }

    fn strip(&self, i: usize, phi: f64, w: f64) -> Option<f64> {
        let u = self.along(i, phi, |_| w)?;
        Some(self.side * self.strip_at(&self.cross(i, u)?, w).length())
    }

    /// `s` des Teils beim Winkel `phi` und Laufwert `w`, auch außerhalb seines Bereichs.
    pub fn value(&self, part: Part, phi: f64, w: f64) -> Option<f64> {
        let around = |n: i32| phi - TAU * n as f64;
        match part {
            Part::Plane | Part::Floor => None,
            Part::CrestBlend(_) => Some(self.crest - self.wall_cut(w)),
            Part::Crest(..) => Some(self.crest),
            Part::RootBlend => Some(self.root - self.wall_cut(w)),
            Part::Root(_) => Some(self.root),
            Part::Strip(i, n) => self.strip(i, around(n), w),
            Part::Flank(i, n, _) => Some(self.flank(i, around(n), self.depth(w))),
        }
    }

    /// Null auf der Grenze zwischen zwei Teilen.
    pub fn gap(&self, a: Part, b: Part, phi: f64, w: f64) -> Option<f64> {
        match (a, b) {
            (Part::Plane, _) | (_, Part::Plane) => Some(w),
            (Part::Floor, _) | (_, Part::Floor) => Some(w - self.floor),
            _ if a.same_face(b) => Some(w - self.bands[a.band()?.min(b.band()?)]),
            (Part::CrestBlend(_), Part::Crest(..))
            | (Part::Crest(..), Part::CrestBlend(_))
            | (Part::RootBlend, Part::Root(_))
            | (Part::Root(_), Part::RootBlend) => Some(w - self.wall_end()),
            (Part::Strip(i, n), Part::Flank(j, m, _))
            | (Part::Flank(j, m, _), Part::Strip(i, n))
                if i == j && n == m =>
            {
                Some(w - self.spring(i, phi - TAU * n as f64)?)
            }
            _ => Some(self.value(a, phi, w)? - self.value(b, phi, w)?),
        }
    }

    /// Welcher Teil hier die Oberfläche bildet, und sein `s`.
    pub fn top(&self, phi: f64, w: f64) -> (Part, f64) {
        let depth = self.depth(w);
        let band = self.bands.iter().filter(|b| w > **b).count();
        let at_wall = w < self.wall_end();
        let cut = self.wall_cut(w);
        let mut best = if at_wall {
            (Part::RootBlend, self.root - cut)
        } else {
            (Part::Root(band), self.root)
        };
        let middle = 0.5 * (self.flanks[0].at + self.flanks[1].at) + self.turn * depth;
        let nearest = ((phi - middle) / TAU).round() as i32;
        for n in nearest - 1..=nearest + 1 {
            let around = phi - TAU * n as f64;
            let mut tooth = if at_wall {
                (Part::CrestBlend(n), self.crest - cut)
            } else {
                (Part::Crest(n, band), self.crest)
            };
            for i in 0..2 {
                let raw = self.flank(i, around, depth);
                if raw < tooth.1 {
                    tooth = (Part::Flank(i, n, band), raw);
                }
            }
            if tooth.1 <= best.1 {
                continue;
            }
            for i in 0..2 {
                // Weit außerhalb des Zahns begrenzt der Streifen nichts mehr.
                if self.flank(i, around, 0.0) > self.crest + self.reach(i) {
                    continue;
                }
                let [first, last] = self.springs[i];
                if w > last {
                    continue;
                }
                if w > first {
                    match self.spring(i, around) {
                        Some(end) if w >= end => continue,
                        Some(_) => {}
                        None => tooth.1 = f64::NEG_INFINITY,
                    }
                }
                let s = self.strip(i, around, w).unwrap_or(f64::NEG_INFINITY);
                if s < tooth.1 {
                    tooth = (Part::Strip(i, n), s);
                }
            }
            if tooth.1 > best.1 {
                best = tooth;
            }
        }
        best
    }

    /// So weit greift der Streifen auf der Stirn höchstens ins Material.
    fn reach(&self, i: usize) -> f64 {
        match self.law {
            Law::Chamfer { flat, side } => 2.0 * flat.max(side),
            Law::Fillet(r) => {
                let end = self.cross(i, self.flanks[i].at).map_or(PI, |c| c.end);
                2.0 * r * (1.0 + (0.5 * end).min(1.55).tan())
            }
        }
    }

    /// Misst, wo die Streifen enden; der größte Laufwert ist das Ergebnis. Gemessen wird bis so
    /// weit hinter den Grund, wie die Streifen dort noch sichtbar sind.
    pub fn measure(&mut self) -> Option<f64> {
        let mut deepest = self.wall_end();
        for i in 0..2 {
            let f = &self.flanks[i];
            let past = 2.0 * self.flat() / (self.crest - self.root);
            let mut ends = [f64::INFINITY, 0.0f64];
            for k in 0..=SPRING_PROBES {
                let x = -0.5 + (1.5 + past) * k as f64 / SPRING_PROBES as f64;
                let Some(cross) = self.cross(i, f.at + f.width * x) else {
                    // Zu nah an der Achse; dort begrenzt nichts mehr.
                    continue;
                };
                ends = [ends[0].min(cross.end), ends[1].max(cross.end)];
                if (0.0..=1.0).contains(&x) {
                    deepest = deepest.max(cross.end);
                }
            }
            if ends[1] == 0.0 {
                return None;
            }
            let slack = 0.1 * (ends[1] - ends[0]) + 1e-4 * ends[1];
            self.springs[i] = [ends[0] - slack, ends[1] + slack];
        }
        Some(deepest)
    }

    /// Punkt in der Ebene senkrecht zur Achse zum Winkel und `s`.
    pub fn flat_point(&self, phi: f64, s: f64) -> DVec2 {
        DVec2::from_angle(phi) * (self.side * s)
    }
}

/// Winkel in `[−π, π]`.
fn wrapped(a: f64) -> f64 {
    a - TAU * (a / TAU).round()
}
