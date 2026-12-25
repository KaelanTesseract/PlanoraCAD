//! Lage eines Punkts zum beschnittenen Gebiet einer Fläche im Parameterraum. Der Rand liegt nur als
//! Sehnenzug vor; jede Sehne trägt eine Schranke, wie weit der echte Rand von ihr abweicht. Näher
//! am Rand ist die Lage offen ([`Side::Open`]) statt geraten.

use crate::rings::align_holes;
use crate::values::{loop_samples, sample_count};
use planora_kernel::Surface;
use planora_kernel::boolean::{FaceGeom, points_to_uv_indexed, winding};
use planora_math::{DVec2, DVec3};

/// Zulässige Abweichung der Sehnen vom Rand in mm. Ein innerer Hochpunkt so nah am Rand überragt
/// ihn um höchstens die halbe Krümmung mal dem Quadrat davon.
const SAG_MM: f64 = 2e-5;
const MAX_LEVEL: usize = 8;
const MAX_POINTS: usize = 40_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    In,
    Out,
    /// Näher am Rand, als die Sehnen ihn kennen.
    Open,
}

/// Eine Sehne des Rands, um ganze Perioden in den Grundbereich der Fläche verschoben.
#[derive(Clone, Copy)]
pub(crate) struct Chord {
    a: DVec2,
    b: DVec2,
    /// So weit liegt der echte Rand höchstens neben der Sehne (im Parameterraum).
    pub sag: f64,
}

impl Chord {
    pub fn distance(&self, q: DVec2) -> f64 {
        let d = self.b - self.a;
        let len = d.length_squared();
        let t = if len > 0.0 {
            ((q - self.a).dot(d) / len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (self.a + d * t).distance(q)
    }
}

pub(crate) struct Trim {
    rings: Vec<Vec<DVec2>>,
    shifts: Vec<DVec2>,
    /// Alle Sehnen in jeder Verschiebung, die den Grundbereich berührt.
    pub chords: Vec<Chord>,
    /// Pole im beschnittenen Gebiet oder an seinem Rand.
    pub poles: Vec<DVec3>,
    /// Liegt jedes Loch im äußeren Rand? Sonst ist der Rand widersprüchlich.
    pub placed: bool,
    /// Liegt der Sehnenzug überall nah genug am Rand?
    pub fine: bool,
}

/// Verschiebungen um ganze Perioden, mit denen `lo … hi` den Bereich `d0 … d1` trifft.
fn period_shifts(period: Option<f64>, lo: f64, hi: f64, d0: f64, d1: f64) -> Vec<f64> {
    let Some(p) = period else {
        return vec![0.0];
    };
    let slack = 1e-9 * p;
    let first = ((d0 - hi - slack) / p).ceil() as i64;
    let last = ((d1 - lo + slack) / p).floor() as i64;
    (first..=last.min(first + 8))
        .map(|k| k as f64 * p)
        .collect()
}

impl Trim {
    /// `domain`: der Grundbereich, in dem gefragt wird.
    pub fn new(g: &FaceGeom, domain: (DVec2, DVec2)) -> Trim {
        let mut level = 1;
        loop {
            let (trim, sag, points) = Trim::at_level(g, domain, level);
            if trim.fine || level >= MAX_LEVEL || points > MAX_POINTS {
                return trim;
            }
            // Jede Stufe viertelt die Abweichung.
            let steps = ((sag / SAG_MM).log2() / 2.0).ceil();
            level = (level + (steps.max(1.0) as usize)).min(MAX_LEVEL);
        }
    }

    fn at_level(g: &FaceGeom, domain: (DVec2, DVec2), level: usize) -> (Trim, f64, usize) {
        let freeform = matches!(g.surface, Surface::Nurbs(_));
        let mut rings: Vec<Vec<DVec2>> = Vec::with_capacity(g.loops.len());
        let mut sags: Vec<Vec<f64>> = Vec::with_capacity(g.loops.len());
        let mut poles = Vec::new();
        let (mut worst, mut count) = (0.0f64, 0);
        for lp in &g.loops {
            let pts = loop_samples(lp, level, freeform);
            count += pts.len();
            let uv = points_to_uv_indexed(&g.surface, g.same_sense, &pts);
            // Punkte, die auf der gröberen Stufe fehlen: jeder zweite eines Stücks.
            let added: Vec<bool> = lp
                .iter()
                .flat_map(|s| (0..sample_count(s, level, freeform)).map(|j| j % 2 == 1))
                .collect();
            let (sag, mm) = chord_sags(&g.surface, &uv, &added);
            worst = worst.max(mm);
            for (p, _) in uv.iter().filter(|(_, i)| i.is_none()) {
                poles.push(g.surface.point(p.x, p.y));
            }
            rings.push(uv.iter().map(|(p, _)| *p).collect());
            sags.push(sag);
        }
        let placed = align_holes(&g.surface, &mut rings);
        let (lo, hi) = rings.iter().flatten().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(l, h), p| (l.min(*p), h.max(*p)),
        );
        let finite = lo.is_finite() && hi.is_finite();
        let mut shifts = Vec::new();
        if finite {
            let (pu, pv) = (g.surface.u_period(), g.surface.v_period());
            for su in period_shifts(pu, lo.x, hi.x, domain.0.x, domain.1.x) {
                for sv in period_shifts(pv, lo.y, hi.y, domain.0.y, domain.1.y) {
                    shifts.push(DVec2::new(su, sv));
                }
            }
        }
        let mut chords = Vec::new();
        for (ring, sag) in rings.iter().zip(&sags) {
            for (k, sag) in sag.iter().enumerate() {
                let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                chords.extend(shifts.iter().map(|s| Chord {
                    a: a + *s,
                    b: b + *s,
                    sag: *sag,
                }));
            }
        }
        let trim = Trim {
            rings,
            shifts,
            chords,
            poles,
            placed: placed && finite,
            fine: worst <= SAG_MM,
        };
        (trim, worst, count)
    }

    /// Umschließt der Sehnenzug `q`? Nur fern vom Rand gleichbedeutend mit „im Gebiet“.
    pub fn encloses(&self, q: DVec2) -> bool {
        self.shifts.iter().any(|s| {
            let turns: i32 = self
                .rings
                .iter()
                .filter(|r| r.len() >= 3)
                .map(|r| winding(r, q - *s))
                .sum();
            turns != 0
        })
    }

    pub fn side(&self, q: DVec2) -> Side {
        if self.chords.iter().any(|c| c.distance(q) <= c.sag) {
            Side::Open
        } else if self.encloses(q) {
            Side::In
        } else {
            Side::Out
        }
    }
}

/// Abweichung des Rands von jeder Sehne `k → k + 1`, im Parameterraum und die größte in mm. Je zwei
/// Sehnen teilen sich einen Punkt, der auf der gröberen Stufe fehlt: Sein Abstand von deren Sehne
/// schätzt ihre Abweichung, die Hälfte davon deckt die feineren (sie haben ein Viertel). Strecken
/// am Pol und auf Mantellinien sind im Parameterraum gerade.
fn chord_sags(surface: &Surface, uv: &[(DVec2, Option<usize>)], added: &[bool]) -> (Vec<f64>, f64) {
    let n = uv.len();
    let mut own = vec![0.0f64; n];
    let mut worst = 0.0f64;
    for k in 0..n {
        let (prev, next) = ((k + n - 1) % n, (k + 1) % n);
        if !uv[k].1.is_some_and(|i| added[i]) {
            continue;
        }
        let (a, m, b) = (uv[prev].0, uv[k].0, uv[next].0);
        let chord = Chord { a, b, sag: 0.0 };
        let d = chord.distance(m);
        let near = {
            let ab = b - a;
            let t = (m - a).dot(ab) / ab.length_squared().max(f64::MIN_POSITIVE);
            a + ab * t.clamp(0.0, 1.0)
        };
        let mm = surface
            .point(near.x, near.y)
            .distance(surface.point(m.x, m.y));
        worst = worst.max(0.5 * mm);
        own[prev] = own[prev].max(0.5 * d);
        own[k] = own[k].max(0.5 * d);
    }
    // Nachbarn mitnehmen: An einem Wendepunkt trifft der Mittelpunkt die Sehne zufällig.
    let sags = (0..n)
        .map(|k| {
            let around = own[(k + n - 1) % n].max(own[(k + 1) % n]);
            let size = uv[k].0.abs().max_element().max(1.0);
            own[k].max(around) + 1e-12 * size
        })
        .collect();
    (sags, worst)
}
