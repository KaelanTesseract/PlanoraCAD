//! Dünne Extrusion (TP 5a, Spec §4.1): Aus gewählten Skizzenkurven entsteht eine Wand der
//! Wandstärke `t`; die Wand ist das Profil, das danach denselben Weg wie jedes andere Profil
//! geht (Start, Richtung, Grenztyp, Konus).
//!
//! Lage der Wand (wie Fusion „Wandposition“):
//! - offene Kette: Seite 1 liegt links der Kettenrichtung (Wandlinien 0 und +t), Seite 2 rechts
//!   (0 und −t), Mittelpunkt ±t/2 um die Kurve;
//! - geschlossene Kette: Seite 1 liegt innen, Seite 2 außen, unabhängig davon, in welcher
//!   Richtung die Kette läuft (dafür wird die Richtung über den Umlaufsinn umgerechnet).
//!
//! Die Wandlinien kommen aus dem Versatz der Skizze ([`Sketch::offset_plan`]); eine offene Kette
//! wird mit zwei geraden Enden zu einer Schleife geschlossen, eine geschlossene ergibt eine
//! äußere Schleife mit einem Loch (Rohr).

use crate::error::FeatureError;
use crate::extrude_options::{Thin, WallLocation};
use planora_i18n::tr;
use planora_kernel::{Profile, ProfileLoop, Segment};
use planora_math::DVec2;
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
    chains.iter().map(|c| wall(sk, c, thin)).collect()
}

/// Wand einer Kette.
fn wall(sk: &Sketch, chain: &OrderedChain, thin: &Thin) -> Result<Profile, FeatureError> {
    let t = thin.thickness;
    let source = chain_path(sk, chain).ok_or_else(failed)?;
    // `inner`: Vorzeichen des Versatzes (positiv = links), das bei Seite 1 gilt. Geschlossen:
    // links ist innen, wenn die Kette gegen den Uhrzeigersinn läuft.
    let inner = if chain.closed && source.signed_area() < 0.0 {
        -1.0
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
    let mut cur = start;
    let mut segments = Vec::new();
    for piece in &lp.pieces {
        match &piece.geom {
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
                for p in points.iter().skip(1) {
                    segments.push(Segment::Line { to: *p });
                }
                cur = points.last().copied().unwrap_or(cur);
            }
        }
    }
    Ok(ProfileLoop { start, segments })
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
