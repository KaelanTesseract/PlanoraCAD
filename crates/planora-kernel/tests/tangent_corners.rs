//! Prismen, deren Wände sich an einer gemeinsamen Kante berühren: gleiche Richtung, oft fast
//! gleiche Krümmung. Hier zählt die Reihenfolge der Kurven um die Ecke und der Flächen um die
//! Kante. Die Volumen stehen aus den Umrissen fest, ohne den Kernel.

use planora_kernel::*;
use planora_math::{DMat4, DQuat, DVec2, DVec3, Frame};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick(&mut self, from: &[f64]) -> f64 {
        from[(self.next() * from.len() as f64) as usize]
    }
}

/// Bogen oder Gerade von der Ecke bei 0 aus, Richtung `slope`, Krümmung `bend`.
#[derive(Clone, Copy, Debug)]
struct Wall {
    slope: f64,
    bend: f64,
    /// So weit reicht das Prisma nach rechts.
    long: f64,
    /// Material darüber oder darunter.
    above: bool,
}

const FAR: f64 = 7.0;

impl Wall {
    fn center(&self) -> DVec2 {
        DVec2::from_angle(self.slope).perp() / self.bend
    }

    fn y(&self, x: f64) -> f64 {
        if self.bend == 0.0 {
            return self.slope.tan() * x;
        }
        let c = self.center();
        c.y - (1.0 / self.bend).signum() * (self.bend.powi(-2) - (x - c.x).powi(2)).sqrt()
    }

    /// Grenzen des Materials bei `x`.
    fn span(&self, x: f64) -> [f64; 2] {
        if x > self.long {
            [0.0; 2]
        } else if self.above {
            [self.y(x), FAR]
        } else {
            [-FAR, self.y(x)]
        }
    }

    fn solid(&self, height: f64) -> Solid {
        let end = if self.above { FAR } else { -FAR };
        let l = self.long;
        let line = |x: f64, y: f64| Segment::Line {
            to: DVec2::new(x, y),
        };
        let wall = if self.bend == 0.0 {
            line(l, self.y(l))
        } else {
            let center = self.center();
            let sweep = (-center).angle_to(DVec2::new(l, self.y(l)) - center);
            Segment::Arc { center, sweep }
        };
        let outer = ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![wall, line(l, end), line(0.0, end), line(0.0, 0.0)],
        };
        let p = Profile {
            outer,
            holes: vec![],
        };
        AnalyticKernel::default()
            .extrude(&p, &Frame::WORLD, height)
            .unwrap()
    }
}

/// Fläche der Verknüpfung, aus den Grenzen aufsummiert.
fn area(a: &Wall, b: &Wall, op: BoolOp) -> f64 {
    let n = 100_000;
    let long = a.long.max(b.long);
    let sum: f64 = (0..n)
        .map(|i| {
            let x = long * (i as f64 + 0.5) / n as f64;
            let ([a0, a1], [b0, b1]) = (a.span(x), b.span(x));
            let both = (a1.min(b1) - a0.max(b0)).max(0.0);
            match op {
                BoolOp::Union => a1 - a0 + b1 - b0 - both,
                BoolOp::Difference => a1 - a0 - both,
                BoolOp::Intersection => both,
            }
        })
        .sum();
    sum * long / n as f64
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Prismen `a` (Höhe 5) und `b` (Höhe `tall`), beide gleich gedreht und verschoben.
struct Pair {
    a: Wall,
    b: Wall,
    tall: f64,
    turn: DMat4,
}

impl Pair {
    fn want(&self, op: BoolOp) -> f64 {
        let more = match op {
            BoolOp::Union => (self.tall - 5.0) * area(&self.b, &self.b, op),
            _ => 0.0,
        };
        area(&self.a, &self.b, op) * 5.0 + more
    }

    fn solids(&self) -> [Solid; 2] {
        [(self.a, 5.0), (self.b, self.tall)].map(|(wall, height)| {
            let k = AnalyticKernel::default();
            k.transform(&wall.solid(height), &self.turn).unwrap()
        })
    }

    fn combined(&self, op: BoolOp) -> Result<Solid, BooleanError> {
        let [a, b] = self.solids();
        AnalyticKernel::default().boolean(&a, &b, op)
    }
}

#[track_caller]
fn assert_body(what: &str, s: &Solid, want: f64) {
    validate(s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let got = volume(s);
    assert!((got - want).abs() < 1e-3, "{what}: {got} statt {want}");
}

#[track_caller]
fn assert_mesh(what: &str, s: &Solid) {
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.01,
    };
    let mesh = planora_mesh::tessellate(s, &options).unwrap();
    assert!(planora_mesh::is_watertight(&mesh, 1e-6), "{what}: undicht");
}

/// Zwei Körper stehen Rücken an Rücken und berühren sich an einer Kante, an der ihre Wände in
/// dieselbe Richtung laufen: vier Flächen an einer Kante, zwei davon tangential.
#[test]
fn touching_walls_share_an_edge() {
    for (lower, upper) in [
        (-0.05, 0.05),
        (0.0, 0.05),
        (-0.05, 0.0),
        (0.05, 0.1),
        (-0.1, -0.05),
    ] {
        for tall in [5.0, 8.0] {
            let wall = |bend: f64, above: bool| Wall {
                slope: 0.0,
                bend,
                long: 6.0,
                above,
            };
            let pair = Pair {
                a: wall(upper, true),
                b: wall(lower, false),
                tall,
                turn: DMat4::from_rotation_translation(
                    DQuat::from_axis_angle(DVec3::new(0.6, 0.0, 0.8), 1.1),
                    DVec3::new(4.0, 3.0, -7.0),
                ),
            };
            let what = format!("{lower} unter {upper}, Höhe {tall}");
            let both = pair.combined(BoolOp::Union);
            let both = both.unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_body(&what, &both, pair.want(BoolOp::Union));
            assert_mesh(&what, &both);
            // Ein Körper davon lässt sich wieder abziehen.
            let [a, b] = pair.solids();
            let rest = AnalyticKernel::default().boolean(&both, &a, BoolOp::Difference);
            let rest = rest.unwrap_or_else(|e| panic!("{what}, zurück: {e}"));
            assert_body(&what, &rest, volume(&b));
        }
    }
}

/// Zufällige Paare mit festem Startwert, auch mit Richtungen und Krümmungen, die sich nur um
/// Rundung bis Toleranz unterscheiden. Was gelingt, muss stimmen.
#[test]
fn random_tangent_corners() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut done = 0;
    for round in 0..ROUNDS {
        let bends = [0.0, 0.05, -0.05, 0.1, 0.0500001, 0.0501];
        let slopes = [0.0, 0.0, 0.0, 1e-8, 4e-7, 3e-6, -2e-7, 1e-3];
        let mut wall = || Wall {
            bend: rng.pick(&bends),
            slope: rng.pick(&slopes),
            long: rng.pick(&[4.0, 6.0, 6.0]),
            above: rng.next() < 0.5,
        };
        let (a, b) = (wall(), wall());
        let op = [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection][round % 3];
        let pair = Pair {
            a,
            b,
            tall: rng.pick(&[5.0, 5.0, 8.0]),
            turn: DMat4::from_rotation_translation(
                DQuat::from_axis_angle(DVec3::new(0.3, -0.5, 0.8).normalize(), 6.0 * rng.next()),
                DVec3::new(20.0 * rng.next(), 3.0, -7.0),
            ),
        };
        let what = format!("{round}: {a:?} {b:?} {op:?} {}", pair.tall);
        let want = pair.want(op);
        match pair.combined(op) {
            Ok(s) => {
                assert_body(&what, &s, want);
                done += 1;
            }
            Err(_) if want < 1e-3 => done += 1,
            Err(e) => println!("{what}: {e:?}"),
        }
    }
    println!("{done} von {ROUNDS}");
    assert!(done >= DONE, "{done} von {ROUNDS}");
}

const ROUNDS: usize = 1500;
/// Gemessen 1314, mit dem früheren Winkelvergleich waren es 1243. Etwas Luft für andere Rechner.
const DONE: usize = 1300;
