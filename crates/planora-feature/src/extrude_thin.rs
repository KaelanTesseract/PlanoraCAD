//! Dünne Extrusion (TP 5a, Spec §4.1): Aus gewählten Skizzenkurven entsteht eine Wand der
//! Wandstärke `t`; die Wand ist das Profil, das danach denselben Weg wie jedes andere Profil
//! geht (Start, Richtung, Grenztyp, Konus).
//!
//! Lage der Wand (wie Fusion „Wandposition“):
//! - offene Kette: Seite 1 liegt links der Kettenrichtung (Wandlinien 0 und +t), Seite 2 rechts
//!   (0 und −t), Mittelpunkt ±t/2 um die Kurve;
//! - geschlossene Kette: Seite 1 liegt innen, Seite 2 außen, unabhängig davon, in welcher
//!   Richtung die Kette läuft (dafür wird die Richtung über den Umlaufsinn umgerechnet);
//! - Skizzenprofil oder ebene Fläche: Jede Randschleife ist eine geschlossene Kette; Seite 1
//!   geht in das Material hinein (Außenschleife nach innen, Loch nach außen), Seite 2 entgegen.
//!   Die Schleife wird dafür in eine Hilfsskizze übertragen, damit derselbe Versatz gilt.
//!
//! Die Wandlinien kommen aus dem Versatz der Skizze ([`Sketch::offset_plan`]); eine offene Kette
//! wird mit zwei geraden Enden zu einer Schleife geschlossen, eine geschlossene ergibt eine
//! äußere Schleife mit einem Loch (Rohr).

use crate::error::FeatureError;
use crate::extrude_options::{Thin, WallLocation};
use planora_i18n::tr;
use planora_kernel::{Profile, ProfileLoop, Segment, segment_end};
use planora_math::{DVec2, Frame, Tolerance};
use planora_sketch::model::{CurveId, CurveKind, Sketch};
use planora_sketch::offset::{OffsetGeom, OrderedChain};
use std::collections::BTreeSet;
use std::f64::consts::TAU;

/// Abtastschritte je Kurve, die weder Linie noch Bogen ist (Ellipse, Spline): als Linienzug.
const POLYLINE_STEPS: usize = 128;
/// Abtastung der Versatzschleife, nur um ihren Anfangspunkt zu bestimmen.
const OUTLINE_STEPS: usize = 64;
/// Zwei Kurven gelten als tangential verbunden, wenn der Sinus ihres Knickwinkels darunter liegt.
const TANGENT_SIN: f64 = 1e-4;

fn failed() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-thin-failed"))
}

/// Art einer Kette der dünnen Extrusion (für den Konus, Handtest F1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChainKind {
    /// Geschlossene Kette (Wand mit Loch).
    Closed,
    /// Offene Kette aus genau einer Linie von `a` nach `b`; die Wand liegt quer zur Linie
    /// zwischen `w0` und `w1` (positiv: links der Kettenrichtung, Seite 1).
    Line {
        a: DVec2,
        b: DVec2,
        w0: f64,
        w1: f64,
    },
    /// Andere offene Kette (mehrere Stücke, Bögen, Freiform).
    OpenOther,
}

/// Die Art jeder Kette, in derselben Reihenfolge wie [`thin_profiles`].
pub(crate) fn chain_kinds(
    sk: &Sketch,
    curves: &[CurveId],
    thin: &Thin,
) -> Result<Vec<ChainKind>, FeatureError> {
    let curves = if thin.tangent_chain {
        with_tangent_chain(sk, curves)
    } else {
        curves.to_vec()
    };
    let chains = sk.ordered_chains(&curves).map_err(|_| failed())?;
    let t = thin.thickness;
    let (w0, w1) = match thin.location {
        WallLocation::Side1 => (0.0, t),
        WallLocation::Side2 => (-t, 0.0),
        WallLocation::Center => (-t / 2.0, t / 2.0),
    };
    chains
        .iter()
        .map(|c| {
            if c.closed {
                return Ok(ChainKind::Closed);
            }
            let path = chain_path(sk, c).ok_or_else(failed)?;
            Ok(match path.segments.as_slice() {
                [Segment::Line { to }] => ChainKind::Line {
                    a: path.start,
                    b: *to,
                    w0,
                    w1,
                },
                _ => ChainKind::OpenOther,
            })
        })
        .collect()
}

/// Die Wandprofile der dünnen Extrusion: eines je Kette der gewählten Kurven.
pub(crate) fn thin_profiles(
    sk: &Sketch,
    curves: &[CurveId],
    thin: &Thin,
) -> Result<Vec<Profile>, FeatureError> {
    let t = thin.thickness;
    if !t.is_finite() || t <= sk.tolerance().linear {
        return Err(failed());
    }
    let curves = if thin.tangent_chain {
        with_tangent_chain(sk, curves)
    } else {
        curves.to_vec()
    };
    let chains = sk.ordered_chains(&curves).map_err(|_| failed())?;
    if chains.is_empty() {
        return Err(failed());
    }
    chains.iter().map(|c| wall(sk, c, thin, 1.0)).collect()
}

/// Wandprofile der dünnen Extrusion aus fertigen Profilen (Skizzenprofil oder ebene Fläche):
/// eine Wand je Randschleife, Seite 1 in das Material hinein.
pub(crate) fn thin_profiles_from_loops(
    profiles: &[Profile],
    thin: &Thin,
    tol: &Tolerance,
) -> Result<Vec<Profile>, FeatureError> {
    let t = thin.thickness;
    if !t.is_finite() || t <= tol.linear {
        return Err(failed());
    }
    let mut out = Vec::new();
    for p in profiles {
        let loops = std::iter::once((&p.outer, 1.0)).chain(p.holes.iter().map(|h| (h, -1.0)));
        for (lp, into) in loops {
            let (sk, chain) = loop_sketch(lp, tol).ok_or_else(failed)?;
            out.push(wall(&sk, &chain, thin, into)?);
        }
    }
    Ok(out)
}

/// Überträgt eine geschlossene Profilschleife in eine Hilfsskizze (Linien, Bögen, Kreise;
/// Freiformstücke als Linienzug) und liefert ihre Kette.
fn loop_sketch(lp: &ProfileLoop, tol: &Tolerance) -> Option<(Sketch, OrderedChain)> {
    let mut sk = Sketch::new(Frame::WORLD, "thin-wall", *tol);
    let first = sk.add_point(lp.start.x, lp.start.y).ok()?;
    let (mut cur, mut cur_id) = (lp.start, first);
    let mut curves = Vec::new();
    let n = lp.segments.len();
    for (i, seg) in lp.segments.iter().enumerate() {
        let end = segment_end(cur, seg);
        let last = i + 1 == n;
        let point_to = |sk: &mut Sketch, q: DVec2, close: bool| {
            if close {
                Some(first)
            } else {
                sk.add_point(q.x, q.y).ok()
            }
        };
        match seg {
            Segment::Line { .. } => {
                let b = point_to(&mut sk, end, last)?;
                curves.push(sk.add_line(cur_id, b).ok()?);
                cur_id = b;
            }
            Segment::Arc { center, sweep } if sweep.abs() >= TAU - 1e-9 => {
                let c = sk.add_point(center.x, center.y).ok()?;
                curves.push(sk.add_circle(c, cur.distance(*center)).ok()?);
            }
            Segment::Arc { center, sweep } => {
                let c = sk.add_point(center.x, center.y).ok()?;
                let b = point_to(&mut sk, end, last)?;
                let (s, e) = if *sweep > 0.0 {
                    (cur_id, b)
                } else {
                    (b, cur_id)
                };
                curves.push(sk.add_arc(c, s, e).ok()?);
                cur_id = b;
            }
            Segment::Nurbs { curve } => {
                let (lo, hi) = curve.domain();
                for k in 1..=POLYLINE_STEPS {
                    let q = curve.point(lo + (hi - lo) * k as f64 / POLYLINE_STEPS as f64);
                    let b = point_to(&mut sk, DVec2::new(q.x, q.y), last && k == POLYLINE_STEPS)?;
                    curves.push(sk.add_line(cur_id, b).ok()?);
                    cur_id = b;
                }
            }
        }
        cur = end;
    }
    let chains = sk.ordered_chains(&curves).ok()?;
    let [chain] = chains.as_slice() else {
        return None;
    };
    if !chain.closed {
        return None;
    }
    let chain = chain.clone();
    Some((sk, chain))
}

/// Wand einer Kette. `into` = +1: Seite 1 liegt bei geschlossener Kette innen (Kurven,
/// Außenschleife); −1: außen (Loch eines Profils, dort ist das Material).
fn wall(
    sk: &Sketch,
    chain: &OrderedChain,
    thin: &Thin,
    into: f64,
) -> Result<Profile, FeatureError> {
    let t = thin.thickness;
    let source = chain_path(sk, chain).ok_or_else(failed)?;
    // `inner`: Vorzeichen des Versatzes (positiv = links), das bei Seite 1 gilt. Geschlossen:
    // links ist innen, wenn die Kette gegen den Uhrzeigersinn läuft.
    let inner = if chain.closed && source.signed_area() < 0.0 {
        -into
    } else if chain.closed {
        into
    } else {
        1.0
    };
    let (d1, d2) = match thin.location {
        WallLocation::Side1 => (0.0, inner * t),
        WallLocation::Side2 => (0.0, -inner * t),
        WallLocation::Center => (-t / 2.0, t / 2.0),
    };
    let line = |d: f64| {
        if d == 0.0 {
            Ok(source.clone())
        } else {
            offset_path(sk, chain, d)
        }
    };
    let (a, b) = (line(d1)?, line(d2)?);
    let profile = if chain.closed {
        let (outer, hole) = if a.signed_area().abs() >= b.signed_area().abs() {
            (a, b)
        } else {
            (b, a)
        };
        Profile {
            outer,
            holes: vec![hole],
        }
    } else {
        // a hin, gerade zum Ende von b, b zurück, gerade zum Anfang von a.
        let back = b.try_reversed().map_err(|_| failed())?;
        let mut segments = a.segments;
        segments.push(Segment::Line { to: back.start });
        segments.extend(back.segments);
        segments.push(Segment::Line { to: a.start });
        Profile {
            outer: ProfileLoop {
                start: a.start,
                segments,
            },
            holes: vec![],
        }
    };
    profile.try_oriented().map_err(|_| failed())
}

/// Die Kette selbst als Linienzug mit Bögen, in Kettenrichtung.
fn chain_path(sk: &Sketch, chain: &OrderedChain) -> Option<ProfileLoop> {
    let mut start = None;
    let mut segments = Vec::new();
    for &(c, against) in &chain.items {
        let data = sk.curve(c)?;
        let (lo, hi) = sk.curve_domain(c)?;
        let (t0, t1) = if against { (hi, lo) } else { (lo, hi) };
        let from = sk.curve_eval(c, t0)?;
        start.get_or_insert(from);
        match &data.kind {
            CurveKind::Line { .. } => segments.push(Segment::Line {
                to: sk.curve_eval(c, t1)?,
            }),
            CurveKind::Arc { center, .. } => segments.push(Segment::Arc {
                center: sk.point_xy(*center).ok()?,
                sweep: t1 - t0,
            }),
            CurveKind::Circle { center, .. } => segments.push(Segment::Arc {
                center: sk.point_xy(*center).ok()?,
                sweep: if against { -TAU } else { TAU },
            }),
            _ => {
                for i in 1..=POLYLINE_STEPS {
                    let s = t0 + (t1 - t0) * i as f64 / POLYLINE_STEPS as f64;
                    segments.push(Segment::Line {
                        to: sk.curve_eval(c, s)?,
                    });
                }
            }
        }
    }
    Some(ProfileLoop {
        start: start?,
        segments,
    })
}

/// Versatz der Kette um `d` (positiv links) als Linienzug mit Bögen in Kettenrichtung.
/// `OffsetGeom::Approx` wird als Linienzug übernommen.
fn offset_path(sk: &Sketch, chain: &OrderedChain, d: f64) -> Result<ProfileLoop, FeatureError> {
    let plan = sk
        .offset_plan(std::slice::from_ref(chain), d)
        .map_err(|_| failed())?;
    let [lp] = plan.loops.as_slice() else {
        return Err(failed());
    };
    if lp.closed != chain.closed {
        return Err(failed());
    }
    let outline = plan.outline(OUTLINE_STEPS);
    let start = *outline.first().and_then(|o| o.first()).ok_or_else(failed)?;
    let geoms: Vec<&OffsetGeom> = lp.pieces.iter().map(|p| &p.geom).collect();
    Ok(pieces_path(start, &geoms, sk.tolerance().linear))
}

/// Stücke eines Versatzes ab `start` als Linienzug mit Bögen. Bögen und Näherungsstücke laufen
/// vom näheren Ende aus weiter.
fn pieces_path(start: DVec2, pieces: &[&OffsetGeom], tol: f64) -> ProfileLoop {
    let mut cur = start;
    let mut segments = Vec::new();
    for geom in pieces {
        match geom {
            OffsetGeom::Line { b, .. } => {
                segments.push(Segment::Line { to: *b });
                cur = *b;
            }
            OffsetGeom::Arc(arc) => {
                // Bögen stehen immer gegen den Uhrzeigersinn; die Schleife läuft vom näheren Ende.
                let forward = cur.distance(arc.start) <= cur.distance(arc.end);
                let sweep = arc.sweep();
                segments.push(Segment::Arc {
                    center: arc.center,
                    sweep: if forward { sweep } else { -sweep },
                });
                cur = if forward { arc.end } else { arc.start };
            }
            OffsetGeom::Circle { center, .. } => {
                segments.push(Segment::Arc {
                    center: *center,
                    sweep: TAU,
                });
            }
            OffsetGeom::Approx { points } => {
                // Der Linienzug läuft vom näheren Ende aus weiter (sonst entstünde ein Zickzack).
                let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
                    continue;
                };
                let ordered: Vec<DVec2> = if cur.distance(a) <= cur.distance(b) {
                    points.clone()
                } else {
                    points.iter().rev().copied().collect()
                };
                for p in &ordered {
                    if p.distance(cur) > tol {
                        segments.push(Segment::Line { to: *p });
                        cur = *p;
                    }
                }
            }
        }
    }
    ProfileLoop { start, segments }
}

/// Kurve `curve` samt allen tangential angeschlossenen Kurven der Skizze (Tangentenkette), die
/// angeklickte zuerst: Sie gibt die Laufrichtung eines Pfads vor („Ebene entlang Pfad“).
pub fn sketch_tangent_chain(sk: &Sketch, curve: CurveId) -> Vec<CurveId> {
    let mut chain = with_tangent_chain(sk, &[curve]);
    chain.retain(|c| *c != curve);
    chain.insert(0, curve);
    chain
}

/// Der Pfad um die Kurve `curve`, wie ihn in Fusion ein Klick auf eine Skizzenkurve nimmt: alles,
/// was an ihren Enden weitergeht, auch über Ecken. An einer Verzweigung geht es nur glatt weiter,
/// sonst ist dort Schluss. `usable` schließt Kurven aus; Hilfslinien kommen nie von selbst dazu.
pub fn sketch_path_chain(
    sk: &Sketch,
    curve: CurveId,
    usable: impl Fn(CurveId) -> bool,
) -> Vec<CurveId> {
    let mut chain = vec![curve];
    let Some([(back, _), (front, _)]) = ends(sk, curve) else {
        return chain;
    };
    let tol = sk.tolerance().linear;
    let mut around = sk.connected_chain(curve);
    around.retain(|&c| c != curve && usable(c) && sk.curve(c).is_some_and(|d| !d.construction));
    for (mut tip, other) in [(front, back), (back, front)] {
        let mut last = curve;
        loop {
            // Der Ring ist zu; was an seiner Naht noch abzweigt, gehört nicht dazu.
            if tip.distance(other) <= tol {
                return chain;
            }
            let next: Vec<(CurveId, DVec2)> = around
                .iter()
                .filter(|c| !chain.contains(c))
                .filter_map(|&c| {
                    let [(a, _), (b, _)] = ends(sk, c)?;
                    let far = if a.distance(tip) <= tol {
                        b
                    } else if b.distance(tip) <= tol {
                        a
                    } else {
                        return None;
                    };
                    Some((c, far))
                })
                .collect();
            let smooth: Vec<_> = next
                .iter()
                .filter(|(c, _)| tangent_joined(sk, last, *c))
                .collect();
            let (c, far) = match (next.as_slice(), smooth.as_slice()) {
                ([one], _) => *one,
                (_, [one]) => **one,
                _ => break,
            };
            chain.push(c);
            (last, tip) = (c, far);
        }
    }
    chain
}

/// Gewählte Kurven samt allen tangential angeschlossenen (Häkchen „Tangentenkette“).
fn with_tangent_chain(sk: &Sketch, picked: &[CurveId]) -> Vec<CurveId> {
    let mut set: BTreeSet<CurveId> = picked.iter().copied().collect();
    loop {
        let mut grew = false;
        for c in set.clone() {
            for n in sk.connected_chain(c) {
                let normal = sk.curve(n).is_some_and(|d| !d.construction);
                if normal && !set.contains(&n) && tangent_joined(sk, c, n) {
                    set.insert(n);
                    grew = true;
                }
            }
        }
        if !grew {
            return set.into_iter().collect();
        }
    }
}

/// Enden einer Kurve mit der Richtung aus der Kurve hinaus; `None` bei geschlossenen Kurven.
fn ends(sk: &Sketch, c: CurveId) -> Option<[(DVec2, DVec2); 2]> {
    let (lo, hi) = sk.curve_domain(c)?;
    let h = (hi - lo) * 1e-6;
    let a = sk.curve_eval(c, lo)?;
    let b = sk.curve_eval(c, hi)?;
    if a.distance(b) <= sk.tolerance().linear {
        return None;
    }
    let da = (a - sk.curve_eval(c, lo + h)?).try_normalize()?;
    let db = (b - sk.curve_eval(c, hi - h)?).try_normalize()?;
    Some([(a, da), (b, db)])
}

/// `a` und `b` stoßen an einem Ende ohne Knick aneinander.
fn tangent_joined(sk: &Sketch, a: CurveId, b: CurveId) -> bool {
    let (Some(ea), Some(eb)) = (ends(sk, a), ends(sk, b)) else {
        return false;
    };
    let tol = sk.tolerance().linear * 10.0;
    ea.iter().any(|(pa, da)| {
        eb.iter().any(|(pb, db)| {
            pa.distance(*pb) <= tol && da.dot(*db) < 0.0 && da.perp_dot(*db).abs() < TANGENT_SIN
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_running_backwards_is_reversed() {
        // Näherungsstück, dessen Punkte vom Ende her kommen: Der Linienzug muss trotzdem vom
        // aktuellen Punkt aus laufen (kein Zickzack zurück zum Anfang).
        let line = OffsetGeom::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(10.0, 0.0),
        };
        let approx = OffsetGeom::Approx {
            points: vec![
                DVec2::new(10.0, 10.0),
                DVec2::new(12.0, 5.0),
                DVec2::new(10.0, 0.0),
            ],
        };
        let lp = pieces_path(DVec2::ZERO, &[&line, &approx], 1e-6);
        let tos: Vec<DVec2> = lp
            .segments
            .iter()
            .map(|s| match s {
                Segment::Line { to } => *to,
                _ => panic!("{s:?}"),
            })
            .collect();
        assert_eq!(
            tos,
            vec![
                DVec2::new(10.0, 0.0),
                DVec2::new(12.0, 5.0),
                DVec2::new(10.0, 10.0)
            ]
        );
    }
}
