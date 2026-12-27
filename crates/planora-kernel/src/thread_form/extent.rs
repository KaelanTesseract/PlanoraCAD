//! Prüft, dass eine zusammengefügte Fläche genau so weit reicht wie ihre Teile zusammen. Dann bleibt auch
//! das Volumen des Körpers gleich.
//!
//! Der Beitrag einer Fläche zum Volumen ist `⅓ ∫ p·n dA`. Um den Ursprung `o` ihres Trägers zerlegt sind das
//! `∫ (p − o)·n dA` und `o · ∫ n dA`. Beides lässt sich allein aus dem Rand rechnen: das erste als
//! `∮ H(v) du` im Parameterraum, das zweite als `½ ∮ p × dp`. Die Teile und die ganze Fläche haben
//! dieselben Randkanten und damit dieselben Stützpunkte; die Summen stimmen deshalb auch bei wenigen
//! Schritten überein, bis auf Rundungsfehler und die winzigen Lücken zwischen zwei Kantenenden.

use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Edge, Face, Loop, Solid};
use planora_math::{DVec3, PI, TAU};

/// Schritte je Kante.
const STEPS: u32 = 32;
/// So nah (mm) an der Achse liegt ein Punkt auf der Spitze oder dem Pol.
const NEAR: f64 = 1e-6;
/// Weiter (mm) klafft kein Rand zwischen zwei Kanten.
const MAX_GAP: f64 = 1e-4;
/// Erlaubter Unterschied, gemessen an der Summe der Beträge.
const SLACK: f64 = 1e-9;

/// Was der Rand über die Fläche sagt.
#[derive(Clone, Copy, Default)]
struct Extent {
    /// `∫ (p − o)·n dA`
    flux: f64,
    /// `∫ n dA`
    area: DVec3,
    /// So oft laufen alle Ränder zusammen um die Achse. Bei einer richtig berandeten Fläche 0.
    turns: f64,
    /// Summen der Beträge, für den Vergleich; dazu nur die Beträge der Lücken.
    size: [f64; 2],
    gaps: [f64; 2],
}

/// Reicht `whole` so weit wie `members` zusammen? `seam` ist eine Kante von `solid`, die für `whole` länger wurde.
pub(super) fn is_kept(
    solid: &Solid,
    members: &[Id<Face>],
    whole: &Face,
    seam: Option<&(Id<Edge>, Edge)>,
) -> bool {
    let origin = whole.surface.frame().origin;
    let mut parts = Extent::default();
    for id in members {
        let Some(part) = extent(solid, &solid.faces[*id], None, origin) else {
            return false;
        };
        parts.flux += part.flux;
        parts.area += part.area;
        for i in 0..2 {
            parts.size[i] += part.size[i];
            parts.gaps[i] += part.gaps[i];
        }
    }
    let Some(whole_extent) = extent(solid, whole, seam, origin) else {
        return false;
    };
    let mut off = (whole_extent.flux - parts.flux).abs();
    if let Surface::Torus { major, minor, .. } = whole.surface {
        // Welcher Umlauf um das Rohr gemeint ist, sagt der Rand nicht.
        let all = TAU * (torus(major, minor, TAU) - torus(major, minor, 0.0));
        off = (off - all * (off / all).round()).abs();
    }
    let slack = |i: usize| SLACK * (1.0 + parts.size[i]) + parts.gaps[i] + whole_extent.gaps[i];
    whole_extent.turns.abs() < 0.5
        && off <= slack(0)
        && whole_extent.area.distance(parts.area) <= slack(1)
}

fn extent(
    solid: &Solid,
    face: &Face,
    seam: Option<&(Id<Edge>, Edge)>,
    origin: DVec3,
) -> Option<Extent> {
    let mut sum = Extent::default();
    for lp in std::iter::once(&face.outer).chain(&face.inner) {
        add_loop(&mut sum, solid, &face.surface, lp, seam, origin)?;
    }
    Some(sum)
}

/// Zählt den Rand `lp` dazu. `None`, wenn der Träger keiner ist, dessen Teile sich zusammenfügen lassen,
/// wenn der Rand nicht zu ist oder wenn er über beide Pole läuft und trotzdem nicht aufgeht.
fn add_loop(
    sum: &mut Extent,
    solid: &Solid,
    surface: &Surface,
    lp: &Loop,
    seam: Option<&(Id<Edge>, Edge)>,
    origin: DVec3,
) -> Option<()> {
    let flat = matches!(surface, Surface::Plane { .. });
    let axis = surface.frame();
    let mut before: Option<DVec3> = None;
    // Letzter Winkel und Höhe abseits der Achse.
    let mut last: Option<(f64, f64)> = None;
    let mut first: Option<(f64, f64)> = None;
    let mut turned = 0.0;
    // Die Spitzen oder Pole auf dem Rand.
    let mut poles: Vec<f64> = Vec::new();
    let mut step = |sum: &mut Extent, from: (f64, f64), to: (f64, f64), gap: bool| -> Option<()> {
        let du = (to.0 - from.0 + PI).rem_euclid(TAU) - PI;
        let part = 0.5 * (height(surface, from.1)? + height(surface, to.1)?) * du;
        sum.flux -= part;
        sum.size[0] += part.abs();
        if gap {
            sum.gaps[0] += part.abs();
        }
        turned += du;
        Some(())
    };
    // Am Ende noch einmal zum Anfang: Auch dort kann eine Lücke sein.
    let count = lp.half_edges.len();
    for (n, he) in lp
        .half_edges
        .iter()
        .chain(lp.half_edges.first())
        .enumerate()
    {
        let edge = match seam {
            Some((id, longer)) if *id == he.edge => longer,
            _ => &solid.edges[he.edge],
        };
        for i in 0..=if n < count { STEPS } else { 0 } {
            let gap = i == 0;
            let k = f64::from(if he.forward { i } else { STEPS - i }) / f64::from(STEPS);
            let p = edge.curve.point(edge.t0 + (edge.t1 - edge.t0) * k);
            let q = p - origin;
            if let Some(b) = before {
                let part = 0.5 * b.cross(q);
                sum.area += part;
                sum.size[1] += part.length();
                if gap {
                    sum.gaps[1] += part.length();
                    if b.distance(q) > MAX_GAP {
                        return None;
                    }
                }
            }
            before = Some(q);
            if flat {
                continue;
            }
            let (u, v) = surface.project(p);
            if axis.to_local(p).truncate().length() <= NEAR {
                if !poles.iter().any(|other| (other - v).abs() <= NEAR) {
                    poles.push(v);
                }
                continue;
            }
            let v = match (last, surface) {
                // Auch um das Rohr eines Torus ohne Sprung weiterzählen.
                (Some((_, w)), Surface::Torus { .. }) => w + (v - w + PI).rem_euclid(TAU) - PI,
                _ => v,
            };
            if let Some(from) = last {
                step(sum, from, (u, v), gap)?;
            }
            first = first.or(Some((u, v)));
            last = Some((u, v));
        }
    }
    if let (Some(from), Some(to)) = (last, first) {
        // Beginnt der Rand am Pol, fehlt noch der Schritt darüber hinweg.
        step(sum, from, to, false)?;
    }
    let turns = (turned / TAU).round();
    if turns == 0.0 {
        return Some(());
    }
    match poles[..] {
        [] => sum.turns += turns,
        // An der Spitze springt der Winkel zurück.
        [v] => sum.flux += height(surface, v)? * turns * TAU,
        _ => return None,
    }
    Some(())
}

/// Stammfunktion von `(p − o)·n dA` über `v`, je Winkel.
fn height(surface: &Surface, v: f64) -> Option<f64> {
    Some(match *surface {
        Surface::Plane { .. } => 0.0,
        Surface::Cylinder { radius, .. } => radius * radius * v,
        Surface::Cone { radius, slope, .. } => radius * (radius + 0.5 * slope * v) * v,
        Surface::Sphere { radius, .. } => radius.powi(3) * v.sin(),
        Surface::Torus { major, minor, .. } => torus(major, minor, v),
        _ => return None,
    })
}

fn torus(major: f64, minor: f64, v: f64) -> f64 {
    let (sin, sin2) = (v.sin(), (2.0 * v).sin());
    let square = major * minor * (0.5 * v + 0.25 * sin2);
    minor * ((major * major + minor * minor) * sin + square + major * minor * v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{BoolOp, boolean};
    use crate::primitives::{make_box, make_cylinder, make_sphere, make_torus};
    use crate::topology::HalfEdge;
    use planora_math::{DMat4, Tolerance};

    fn placed(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
        let place = DMat4::from_translation(DVec3::new(x, y, z));
        s.transformed(&place).unwrap()
    }

    /// Quader mit einer Mulde (ihr Pol liegt in der Fläche) und einem Loch mit Querloch.
    fn body() -> Solid {
        let tol = Tolerance::default();
        let minus = |a: &Solid, b: &Solid| boolean(a, b, BoolOp::Difference, &tol).unwrap();
        let block = make_box(DVec3::new(40.0, 20.0, 20.0), &tol).unwrap();
        let ball = placed(&make_sphere(4.0, &tol).unwrap(), 8.0, 10.0, 20.0);
        let hole = placed(&make_cylinder(5.0, 30.0, &tol).unwrap(), 28.0, 10.0, -5.0);
        let across = make_cylinder(2.0, 30.0, &tol).unwrap();
        let tip = DMat4::from_rotation_y(0.5 * PI);
        let across = across.transformed(&tip).unwrap();
        let s = minus(&minus(&block, &ball), &hole);
        minus(&s, &placed(&across, 28.0, 10.0, 10.0))
    }

    fn all_kept(s: &Solid) {
        for (id, face) in s.faces.iter() {
            assert!(is_kept(s, &[id], face, None), "{:?}", face.surface);
        }
    }

    #[test]
    fn a_face_reaches_as_far_as_itself() {
        all_kept(&body());
        all_kept(&make_sphere(3.0, &Tolerance::default()).unwrap());
        all_kept(&make_torus(6.0, 2.0));
    }

    /// Ohne den Rand eines Lochs reichte die Fläche weiter als vorher.
    #[test]
    fn a_lost_hole_is_noticed() {
        let s = body();
        let mut checked = 0;
        for (id, face) in s.faces.iter().filter(|(_, f)| !f.inner.is_empty()) {
            let mut larger = face.clone();
            larger.inner.pop();
            assert!(!is_kept(&s, &[id], &larger, None), "{:?}", face.surface);
            checked += 1;
        }
        assert!(checked >= 2);
    }

    /// Die Naht zum Pol hängt nicht am Rand: So war das Volumen einmal still falsch.
    #[test]
    fn a_loose_seam_is_noticed() {
        let s = body();
        let is_ball = |f: &Face| matches!(f.surface, Surface::Sphere { .. });
        let (id, face) = s.faces.iter().find(|(_, f)| is_ball(f)).unwrap();
        let uses = |he: &HalfEdge| {
            let all = &face.outer.half_edges;
            all.iter().filter(|o| o.edge == he.edge).count()
        };
        let (seam, rim): (Vec<_>, Vec<_>) =
            face.outer.half_edges.iter().partition(|he| uses(he) == 2);
        assert_eq!(seam.len(), 2);
        let broken = Face {
            outer: Loop { half_edges: rim },
            inner: vec![Loop { half_edges: seam }],
            ..face.clone()
        };
        assert!(!is_kept(&s, &[id], &broken, None));
    }
}
