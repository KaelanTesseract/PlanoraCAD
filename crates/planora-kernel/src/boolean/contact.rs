//! Berührprüfung: Flächen zweier Körper, die auf derselben Trägerfläche liegen, sich flächig
//! überdecken und deren Körper auf entgegengesetzten Seiten liegen (Fläche an Fläche).
//!
//! Die Prüfung ist für die Kollisionsprüfung der Anwendung gedacht: Sie meldet Körper, die sich
//! nur berühren (Option „Berührende Flächen einbeziehen“), und entscheidet Passungen, bei denen
//! die Boolesche Operation `AmbiguousContact` oder `ResultInvalid` liefert.

use super::budget::{self, Scope};
use super::error::BooleanError;
use super::imprint::{coincident_pieces, overlaps, prepare};
use super::seg::Seg;
use super::surfsurf::{SurfaceIntersection, intersect_surfaces};
use super::uv::{Containment, loop_points, point_in_face};
use crate::blend::coincident_overlap;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Face, Solid};
use planora_math::{DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

/// Höchste Teilungstiefe beim Abtasten eines Randstücks.
const MAX_SAMPLE_DEPTH: u32 = 16;
/// Mindesttiefe: verhindert, dass ein geschlossenes Stück (Anfang = Ende) als Gerade gilt.
const MIN_SAMPLE_DEPTH: u32 = 2;

/// Ergebnis der Berührprüfung zweier Körper.
#[derive(Clone, Debug, Default)]
pub struct ContactReport {
    /// Umrisse der Berührflächen als Linienzüge. Geschlossene Umrisse wiederholen den
    /// Anfangspunkt am Ende (wie `edge_lines` in planora-render); offene Züge nicht.
    /// Gezeichnet werden nur Strecken zwischen benachbarten Punkten. Leer: keine flächige
    /// Berührung.
    pub outlines: Vec<Vec<DVec3>>,
    /// Es gab Flächenpaare (Torus, Freiform) mit möglicher Berührung, die nicht geprüft wurden.
    pub unsupported_surfaces: bool,
}

/// Prüft, ob sich `a` und `b` Fläche an Fläche berühren. `chord` ist die größte Abweichung
/// (Pfeilhöhe) der abgetasteten Umrisse von den Randstücken.
///
/// Wie [`coincident_contacts_cancellable`] ohne Abbruchflag.
pub fn coincident_contacts(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    chord: f64,
) -> Result<ContactReport, BooleanError> {
    contacts(a, b, tol, chord)
}

/// Wie [`coincident_contacts`]; sobald `cancel` (etwa von einem anderen Thread) auf `true`
/// gesetzt wird, endet die Prüfung am nächsten Flächenpaar mit [`BooleanError::Cancelled`].
pub fn coincident_contacts_cancellable(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    chord: f64,
    cancel: &AtomicBool,
) -> Result<ContactReport, BooleanError> {
    let _scope = Scope::start(None, Some(cancel));
    contacts(a, b, tol, chord)
}

/// Kann die Freiformfläche `nurbs` mit `other` dieselbe Trägerfläche haben? Gegen eine
/// analytische Fläche gilt das, wenn ein flächiger Anteil der Fläche auf ihr liegt: Es werden
/// nur Rasterpunkte innerhalb der Fläche (nicht außerhalb ihrer Randschleifen) abgetastet, und
/// mindestens ein Rasterkästchen mit vier benachbarten Punkten muss auf `other` liegen. Eine
/// bloße Berührlinie (etwa der Rand der Fläche in einer Ebene) genügt nicht. Grenze: ein
/// flächiger Anteil, der kleiner als ein Rasterkästchen (1/8 des Parameterbereichs je
/// Richtung) ist, wird übersehen. Gegen eine weitere Freiformfläche bleibt es offen (`true`).
fn could_share_support(nurbs: &super::uv::FaceGeom, other: &Surface, tol: &Tolerance) -> bool {
    const GRID: usize = 8;
    let Surface::Nurbs(d) = &nurbs.surface else {
        return false;
    };
    if matches!(other, Surface::Nurbs(_)) {
        return true;
    }
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    // Punkt liegt in der Fläche und auf `other`.
    let on = |i: usize, j: usize| {
        let u = u0 + (u1 - u0) * i as f64 / GRID as f64;
        let v = v0 + (v1 - v0) * j as f64 / GRID as f64;
        let p = d.point(u, v);
        other.implicit(p).abs() <= tol.linear
            && point_in_face(nurbs, p, tol) != Containment::Outside
    };
    let hit: Vec<Vec<bool>> = (0..=GRID)
        .map(|i| (0..=GRID).map(|j| on(i, j)).collect())
        .collect();
    (0..GRID).any(|i| {
        (0..GRID).any(|j| hit[i][j] && hit[i + 1][j] && hit[i][j + 1] && hit[i + 1][j + 1])
    })
}

/// Nach außen weisende Normale der Fläche in `p` (Orientierung der Fläche beachtet).
fn outward_normal(g: &super::uv::FaceGeom, p: DVec3) -> DVec3 {
    let (u, v) = g.surface.project(p);
    let n = g.surface.normal(u, v);
    if g.same_sense { n } else { -n }
}

/// Ein Randpunkt (Stützpunkt oder Stückmitte) einer der Flächen, der im Inneren der anderen liegt
/// (dieselbe Prüfung wie `coincident_overlap` mit `strict`).
fn strict_overlap_point(
    a: &super::uv::FaceGeom,
    b: &super::uv::FaceGeom,
    tol: &Tolerance,
) -> Option<DVec3> {
    [(a, b), (b, a)].iter().find_map(|(x, y)| {
        x.loops
            .iter()
            .flat_map(|l| {
                loop_points(l)
                    .into_iter()
                    .chain(l.iter().map(|s| s.at(0.5)))
            })
            .find(|&p| point_in_face(y, p, tol) == Containment::Inside)
    })
}

fn contacts(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    chord: f64,
) -> Result<ContactReport, BooleanError> {
    let pa = prepare(a, tol)?;
    let pb = prepare(b, tol)?;
    let ids_a: Vec<Id<Face>> = a.faces.iter().map(|(id, _)| id).collect();
    let ids_b: Vec<Id<Face>> = b.faces.iter().map(|(id, _)| id).collect();
    let mut report = ContactReport::default();
    for (fa, &ida) in pa.iter().zip(&ids_a) {
        for (fb, &idb) in pb.iter().zip(&ids_b) {
            if !overlaps(&fa.bbox, &fb.bbox) {
                continue;
            }
            budget::check()?;
            let (ga, gb) = (&fa.geom, &fb.geom);
            let meeting = intersect_surfaces(&ga.surface, &gb.surface, tol);
            if matches!(
                meeting,
                SurfaceIntersection::Unsupported | SurfaceIntersection::UnsupportedBecause(_)
            ) {
                // Flächenberührung braucht dieselbe Trägerfläche: nur zwei Tori, zwei
                // elliptische Flächen oder eine Freiformfläche könnten sie teilen, ohne dass der
                // Schnitt berechenbar ist.
                // Ein Torus gegen Ebene, Zylinder, Kegel oder Kugel kann keine Fläche teilen.
                let both_torus = matches!(ga.surface, Surface::Torus { .. })
                    && matches!(gb.surface, Surface::Torus { .. });
                let freeform = match (&ga.surface, &gb.surface) {
                    (Surface::Nurbs(_), o) => could_share_support(ga, o, tol),
                    (o, Surface::Nurbs(_)) => could_share_support(gb, o, tol),
                    _ => false,
                };
                // Elliptische Flächen teilen eine Trägerfläche nur mit ihresgleichen (die
                // Konstruktoren machen gleiche Halbachsen rund).
                let both_elliptic = ga.surface.is_elliptic() && gb.surface.is_elliptic();
                if both_torus || both_elliptic || freeform {
                    report.unsupported_surfaces = true;
                }
                continue;
            }
            if !matches!(meeting, SurfaceIntersection::Coincident) {
                continue;
            }
            let inside_a = coincident_pieces(fa, fb, tol, |c| c == Containment::Inside);
            let inside_b = coincident_pieces(fb, fa, tol, |c| c == Containment::Inside);
            // Probepunkte im Inneren: erfassen auch Flächen mit gleichem Rand (kein Randstück
            // liegt dann im Inneren der anderen).
            let probe_a = super::face_probe_point(a, ida, tol);
            let probe_b = super::face_probe_point(b, idb, tol);
            let a_in_b = probe_a.filter(|&p| point_in_face(gb, p, tol) == Containment::Inside);
            let b_in_a = probe_b.filter(|&p| point_in_face(ga, p, tol) == Containment::Inside);
            let area = !inside_a.is_empty()
                || !inside_b.is_empty()
                || a_in_b.is_some()
                || b_in_a.is_some()
                || coincident_overlap(ga, gb, true, tol);
            if !area {
                continue;
            }
            // Ein Punkt der Überdeckung für die Richtung der Normalen.
            let at = inside_a
                .first()
                .or(inside_b.first())
                .map(|s| s.at(0.5))
                .or(a_in_b)
                .or(b_in_a)
                .or_else(|| strict_overlap_point(ga, gb, tol));
            // Die Fläche ist nur über `coincident_overlap` festgestellt worden, dort liegt
            // immer ein Randpunkt im Inneren der anderen Fläche; `strict_overlap_point` findet ihn.
            let Some(p) = at else { continue };
            if outward_normal(ga, p).dot(outward_normal(gb, p)) >= 0.0 {
                continue;
            }
            let shared = coincident_pieces(fa, fb, tol, |c| c == Containment::Boundary);
            let pieces: Vec<Seg> = inside_a.into_iter().chain(inside_b).chain(shared).collect();
            report.outlines.extend(chain(&pieces, tol, chord));
        }
    }
    Ok(report)
}

/// Tastet ein Randstück so ab, dass die Pfeilhöhe höchstens `chord` beträgt (Anfangspunkt
/// eingeschlossen).
fn sample(seg: &Seg, chord: f64) -> Vec<DVec3> {
    fn rec(seg: &Seg, f0: f64, f1: f64, depth: u32, chord: f64, out: &mut Vec<DVec3>) {
        let (p0, p1) = (seg.at(f0), seg.at(f1));
        let mid = seg.at(0.5 * (f0 + f1));
        let flat = mid.distance((p0 + p1) * 0.5) <= chord;
        if depth >= MAX_SAMPLE_DEPTH || (depth >= MIN_SAMPLE_DEPTH && flat) {
            out.push(p1);
        } else {
            let m = 0.5 * (f0 + f1);
            rec(seg, f0, m, depth + 1, chord, out);
            rec(seg, m, f1, depth + 1, chord, out);
        }
    }
    let mut out = vec![seg.at(0.0)];
    rec(seg, 0.0, 1.0, 0, chord, &mut out);
    out
}

/// Verbindet Randstücke an gleichen Enden zu Linienzügen; ein Zug wächst an beiden Enden.
/// Geschlossene Züge enden mit dem wiederholten Anfangspunkt; Stücke ohne Anschluss bleiben
/// offene Linienzüge.
fn chain(pieces: &[Seg], tol: &Tolerance, chord: f64) -> Vec<Vec<DVec3>> {
    let near = tol.linear * 4.0;
    let mut rest: Vec<Vec<DVec3>> = pieces.iter().map(|s| sample(s, chord)).collect();
    let mut out = Vec::new();
    while let Some(mut line) = rest.pop() {
        // Erst am Ende verlängern; findet sich kein Anschluss mehr, den Zug umdrehen und am
        // anderen Ende weitermachen.
        let mut flipped = false;
        loop {
            let end = *line.last().expect("sample yields at least two points");
            if line.len() > 2 && end.distance(line[0]) <= near {
                // Geschlossen: Endpunkt exakt auf den Anfangspunkt setzen.
                let first = line[0];
                *line.last_mut().expect("line is not empty") = first;
                break;
            }
            let next = rest
                .iter()
                .position(|l| l[0].distance(end) <= near || l[l.len() - 1].distance(end) <= near);
            match next {
                Some(k) => {
                    let mut l = rest.swap_remove(k);
                    if l[0].distance(end) > near {
                        l.reverse();
                    }
                    line.extend(l.into_iter().skip(1));
                }
                None if !flipped => {
                    line.reverse();
                    flipped = true;
                }
                None => break,
            }
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Curve;

    /// Gerades Randstück von `a` nach `b`.
    fn line(a: DVec3, b: DVec3) -> Seg {
        let d = b - a;
        Seg::new(
            Curve::Line {
                origin: a,
                dir: d.normalize(),
            },
            0.0,
            d.length(),
        )
    }

    #[test]
    fn closed_chain_repeats_its_start_point() {
        let p = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let pieces: Vec<Seg> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
        let out = chain(&pieces, &Tolerance::default(), 0.01);
        assert_eq!(out.len(), 1);
        let l = &out[0];
        assert_eq!(l.first(), l.last(), "closed outline must repeat its start");
    }

    #[test]
    fn open_chain_grows_at_both_ends() {
        let (a, b, c, d) = (
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(3.0, 0.0, 0.0),
        );
        // Das zuletzt gelistete (zuerst entnommene) Stück liegt in der Mitte: der Zug muss
        // an beiden Enden wachsen, sonst zerfällt er in zwei Teile.
        let pieces = vec![line(a, b), line(c, d), line(b, c)];
        let out = chain(&pieces, &Tolerance::default(), 0.01);
        assert_eq!(out.len(), 1, "open path split: {out:?}");
        let l = &out[0];
        let ends = [l[0], l[l.len() - 1]];
        assert!(ends.contains(&a) && ends.contains(&d), "ends {ends:?}");
        assert!(l[0].distance(l[l.len() - 1]) > 1.0);
    }
}
