//! Beschnitt sammeln: Für jede Fläche beider Körper die Schnittsegmente in ihrem Inneren.
//!
//! Jede Schnittkurve zweier Trägerflächen wird an Haltepunkten zerlegt (dort, wo Randkanten der
//! einen Fläche die andere Trägerfläche treffen; dazu Nahtkreuzungen, Pole und Kegelspitzen).
//! Ein Stück gehört zu einer Fläche, wenn es in ihrem Inneren und nicht außerhalb der anderen
//! Fläche liegt.

use super::breaks::{bbox, breakpoints, classify_seg, edge_hits, split_at};
use super::compare::shortcuts;
use super::error::BooleanError;
use super::roots::seg_intersections;
use super::section::plane_cone_conic;
use super::seg::{SOUND_BOX_SLACK, Seg};
use super::split::seam_segments;
use super::surfsurf::{SurfaceIntersection, intersect_surfaces, surface_label, surface_name};
use super::uv::{Containment, FaceAccel, FaceGeom, check_loops_on_surface, face_geom};
use super::{face_is_freeform, pipeline_tol};
use crate::geometry::{Curve, Surface};
use crate::topology::Solid;
use planora_i18n::tr;
use planora_math::{DVec3, Tolerance};

/// Bruchteile auf einer Randkante, die näher beieinander liegen, gelten als derselbe Teilungspunkt.
const SAME_FRACTION: f64 = 1e-7;

/// Eine Fläche samt der Schnittsegmente, die in ihrem Inneren liegen.
#[derive(Clone, Debug)]
pub struct FaceWork {
    pub geom: FaceGeom,
    pub sections: Vec<Seg>,
    /// Sicherer Hüllquader der Fläche (mit Zuschlag, wie beim Vorfiltern der Flächenpaare).
    pub bbox: (DVec3, DVec3),
}

/// Eine Fläche mit ihren Nahtstücken (für die Lagebestimmung von Punkten auf der Naht).
pub(super) struct Prepared {
    pub(super) geom: FaceGeom,
    pub(super) seams: Vec<Seg>,
    pub(super) bbox: (DVec3, DVec3),
    /// Hilfen für Punkt-in-Fläche und die Suche nach Randstücken (siehe [`FaceAccel`]).
    pub(super) accel: FaceAccel,
}

pub(super) fn overlaps(a: &(DVec3, DVec3), b: &(DVec3, DVec3)) -> bool {
    a.0.x <= b.1.x
        && b.0.x <= a.1.x
        && a.0.y <= b.1.y
        && b.0.y <= a.1.y
        && a.0.z <= b.1.z
        && b.0.z <= a.1.z
}

fn is_closed_curve(c: &Curve) -> bool {
    c.period().is_some()
}

/// Bereits berechnete Kantentreffer (nur bei Freiformbeteiligung): Die Nullstellensuche gegen
/// eine Freiformfläche ist teuer, und jede Kante gehört zu zwei Flächen (die Naht sogar zweimal zu
/// derselben). Schlüssel: Seite und Index der getroffenen Fläche, dazu Enden und Mitte der Kante
/// (Richtung beliebig).
struct HitCache {
    entries: Vec<HitEntry>,
}

struct HitEntry {
    /// (Kante von A?, Index der getroffenen Fläche im anderen Körper)
    key: (bool, usize),
    start: DVec3,
    end: DVec3,
    mid: DVec3,
    hits: Vec<DVec3>,
}

impl HitCache {
    fn hits(
        &mut self,
        key: (bool, usize),
        e: &Seg,
        other: &Surface,
        tol: &Tolerance,
    ) -> Vec<DVec3> {
        let (a, b, m) = (e.start(), e.end(), e.at(0.5));
        let same = |x: DVec3, y: DVec3| x.distance(y) <= tol.linear;
        if let Some(entry) = self.entries.iter().find(|x| {
            x.key == key
                && ((same(x.start, a) && same(x.end, b)) || (same(x.start, b) && same(x.end, a)))
                && x.mid.distance(m) <= tol.linear * 4.0
        }) {
            return entry.hits.clone();
        }
        let hits = edge_hits(e, other, tol);
        self.entries.push(HitEntry {
            key,
            start: a,
            end: b,
            mid: m,
            hits: hits.clone(),
        });
        hits
    }
}

/// Kandidaten für Haltepunkte eines Flächenpaars (unabhängig von der Schnittkurve): Treffer der
/// Randkanten beider Flächen auf der jeweils anderen Trägerfläche, in der Reihenfolge der Kanten.
/// `cache` (nur mit Freiformbeteiligung) mit den Indizes `(i, j)` der Flächen in A und B.
///
/// Ohne Freiformbeteiligung entfallen Kanten, deren sicherer Quader den der anderen Fläche nicht
/// trifft: Ihre Treffer lägen außerhalb der anderen Fläche, auf Stücken der Schnittkurve, die
/// ohnehin außerhalb liegen und wegfallen (die Grenze der Fläche liefert eigene Haltepunkte).
fn pair_hits(
    fa: &Prepared,
    fb: &Prepared,
    tol: &Tolerance,
    mut cache: Option<(&mut HitCache, usize, usize)>,
) -> Vec<DVec3> {
    let mut out = Vec::new();
    for (own, other, a_edges) in [(fa, fb, true), (fb, fa, false)] {
        for e in own.geom.loops.iter().flatten() {
            let (other, other_box) = (&other.geom, &other.bbox);
            match cache.as_mut() {
                Some((c, i, j)) => {
                    // Kanten von A treffen Fläche j von B, Kanten von B Fläche i von A.
                    let key = (a_edges, if a_edges { *j } else { *i });
                    out.extend(c.hits(key, e, &other.surface, tol));
                }
                None => {
                    if overlaps(&e.sound_box(), other_box) {
                        out.extend(edge_hits(e, &other.surface, tol));
                    }
                }
            }
        }
    }
    out
}

/// Liegt der Quader `bbox` ganz auf einer Seite der Ebene `surface` (alle Ecken weiter als
/// `10 · tol.linear` von ihr entfernt)? Dann trifft die Fläche im Quader die Ebene nicht, und das
/// Paar liefert keine Schnittstücke. Spart vor allem die numerische Rechnung für Paare ohne
/// exakten Weg (etwa eine Ebene parallel zur Achse eines Kegels). Nur für Ebenen; sonst `false`.
/// Nur für analytische Paare (mit Freiformbeteiligung gilt die weitere Toleranz `pipeline_tol`).
fn beside_plane(bbox: &(DVec3, DVec3), surface: &Surface, tol: &Tolerance) -> bool {
    let Surface::Plane { .. } = surface else {
        return false;
    };
    let (lo, hi) = *bbox;
    let limit = tol.linear * 10.0;
    let (mut below, mut above) = (true, true);
    for k in 0..8 {
        let p = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let d = surface.implicit(p);
        below &= d < -limit;
        above &= d > limit;
    }
    below || above
}

/// Lage eines Stücks zur Fläche (siehe [`classify_seg`]).
fn classify(face: &Prepared, seg: &Seg, tol: &Tolerance) -> Containment {
    let accel = shortcuts().then_some(&face.accel);
    classify_seg(&face.geom, &face.seams, accel, seg, tol)
}

/// Zerlegt die Schnittkurve an den Haltepunkten und liefert die Stücke samt Lage in beiden
/// Flächen. Stücke kürzer als die Toleranz entfallen.
fn pieces(
    c: &Curve,
    ts: Vec<f64>,
    fa: &Prepared,
    fb: &Prepared,
    tol: &Tolerance,
) -> Vec<(Seg, Containment, Containment)> {
    split_at(c, ts, tol)
        .into_iter()
        .map(|seg| {
            let (ca, cb) = (classify(fa, &seg, tol), classify(fb, &seg, tol));
            (seg, ca, cb)
        })
        .collect()
}

/// Ist das Stück eine geschlossene Kurve (Vollkreis/Vollellipse, Anfang = Ende)?
fn is_closed_seg(s: &Seg, tol: &Tolerance) -> bool {
    is_closed_curve(&s.curve) && s.start().distance(s.end()) <= tol.linear
}

/// Randstücke von `own`, die im Inneren von `target` liegen (beide auf derselben Trägerfläche).
///
/// Nähte von `own` sind keine Beschnittkanten und liefern nichts. Geschlossene Randkanten
/// (Vollkreise) werden nur an echten Schnittpunkten geteilt, nicht an ihrem willkürlichen
/// Anfangspunkt: so entsteht dasselbe Stück wie über den Kurvenschnitt mit der Nachbarfläche.
fn coincident_sections(own: &Prepared, target: &Prepared, tol: &Tolerance) -> Vec<Seg> {
    coincident_pieces(own, target, tol, |c| c == Containment::Inside)
}

/// Wie [`coincident_sections`], aber mit frei wählbarer Lage: Randstücke von `own`, deren Lage zu
/// `target` `keep` erfüllt (etwa auch `Boundary` für gemeinsame Randstücke).
pub(super) fn coincident_pieces(
    own: &Prepared,
    target: &Prepared,
    tol: &Tolerance,
    keep: impl Fn(Containment) -> bool,
) -> Vec<Seg> {
    let is_seam = |e: &Seg| {
        own.seams
            .iter()
            .any(|m| m.closest(e.at(0.5)).1 <= tol.linear * 4.0)
    };
    let mut out = Vec::new();
    let fast = shortcuts();
    let mut near: Vec<usize> = Vec::new();
    for e in own.geom.loops.iter().flatten().filter(|e| !is_seam(e)) {
        let closed = is_closed_seg(e, tol);
        let mut fs: Vec<f64> = Vec::new();
        // Kandidaten: Randstücke von `target`, deren sicherer Quader dem von `e` höchstens
        // `tol.linear + SOUND_BOX_SLACK` nahekommt; `seg_intersections` liefert für alle anderen
        // nichts (gleiche Quaderprüfung). Die Reihenfolge der `fs` ist egal: sie werden nach
        // Wert (Totalordnung) sortiert, gleich sortierte Werte sind bitgleich.
        if fast {
            target
                .accel
                .edges
                .near_box(&e.sound_box(), tol.linear + SOUND_BOX_SLACK, &mut near);
        } else {
            near.clear();
            near.extend(0..target.geom.loops.iter().map(Vec::len).sum());
        }
        for &k in &near {
            let t = target.accel.seg(&target.geom, k);
            for (fe, _) in seg_intersections(e, t, tol) {
                // bei geschlossenen Kanten ist 1 dasselbe wie 0
                fs.push(if closed && fe >= 1.0 - SAME_FRACTION {
                    0.0
                } else {
                    fe
                });
            }
        }
        if !closed {
            fs.extend([0.0, 1.0]);
        }
        fs.sort_by(|x, y| x.total_cmp(y));
        fs.dedup_by(|a, b| (*a - *b).abs() < SAME_FRACTION);
        let mut spans: Vec<(f64, f64)> = fs.windows(2).map(|w| (w[0], w[1])).collect();
        if closed {
            match (fs.first(), fs.last()) {
                (Some(&first), Some(&last)) => spans.push((last, first + 1.0)),
                _ => spans.push((0.0, 1.0)),
            }
        }
        for (f0, f1) in spans {
            let piece = e.sub(f0, f1);
            if piece.length() <= tol.linear {
                continue;
            }
            if keep(classify(target, &piece, tol)) {
                out.push(piece);
            }
        }
    }
    out
}

/// Dasselbe Stück (gleiche Enden in beliebiger Richtung, gleiche Mitte)?
fn same_piece(a: &Seg, b: &Seg, tol: &Tolerance) -> bool {
    let ends = (a.start().distance(b.start()) <= tol.linear
        && a.end().distance(b.end()) <= tol.linear)
        || (a.start().distance(b.end()) <= tol.linear && a.end().distance(b.start()) <= tol.linear);
    ends && a.at(0.5).distance(b.at(0.5)) <= tol.linear * 4.0
}

fn push_unique(sections: &mut Vec<Seg>, s: Seg, tol: &Tolerance) {
    if !sections.iter().any(|o| same_piece(o, &s, tol)) {
        sections.push(s);
    }
}

/// Flächen samt Nähten und Hüllquader. Freiformflächen, deren Randkanten nicht auf ihnen liegen,
/// ergeben eine benannte Meldung.
pub(super) fn prepare(solid: &Solid, tol: &Tolerance) -> Result<Vec<Prepared>, BooleanError> {
    solid
        .faces
        .iter()
        .map(|(id, _)| {
            let geom = face_geom(solid, id);
            check_loops_on_surface(&geom, tol)?;
            let boundary: Vec<Seg> = geom.loops.iter().flatten().cloned().collect();
            let seams = seam_segments(
                &geom,
                &boundary,
                &pipeline_tol(tol, face_is_freeform(&geom)),
            );
            let bbox = bbox(&geom, tol);
            let accel = FaceAccel::new(&geom);
            Ok(Prepared {
                geom,
                seams,
                bbox,
                accel,
            })
        })
        .collect()
}

/// Berechnet für jede Fläche beider Körper die Schnittsegmente in ihrem Inneren.
///
/// Die Listen folgen der Reihenfolge der Flächen im jeweiligen Körper. Ein Flächenpaar, dessen
/// Schnitt nicht unterstützt wird und dessen Hüllquader sich überlappen, liefert
/// [`BooleanError::UnsupportedIntersection`] (analytische Paare ohne Rechenweg) bzw.
/// [`BooleanError::Unsupported`] mit der Ursache des numerischen Schnittrechners. Ist eine
/// Freiformfläche oder -kurve beteiligt, gilt für Haltepunkte, Stücke und Lage die Toleranz
/// [`pipeline_tol`] (Schnittkurven liegen nur auf `NURBS_FIT_TOL` genau), und eine Randkante
/// neben ihrer Freiformfläche ergibt [`BooleanError::Unsupported`]. Doppelte Schnittstücke
/// einer Fläche (etwa von einer zusammenfallenden Fläche und einer anstoßenden Seitenfläche)
/// werden nur einmal geführt.
pub fn imprint(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
) -> Result<(Vec<FaceWork>, Vec<FaceWork>), BooleanError> {
    let pa = prepare(a, tol)?;
    let pb = prepare(b, tol)?;
    let mut sa: Vec<Vec<Seg>> = vec![Vec::new(); pa.len()];
    let mut sb: Vec<Vec<Seg>> = vec![Vec::new(); pb.len()];
    let mut cache = HitCache {
        entries: Vec::new(),
    };

    // Kern-Tempo: Hüllquader-Index über die Flächen von `b`; je Fläche von `a` kommen nur die
    // Kandidaten in Frage (aufsteigend, damit die Reihenfolge der Einträge unverändert bleibt).
    // Ohne Abkürzungen läuft der alte Weg über alle Flächen von `b`.
    let index = super::compare::shortcuts()
        .then(|| super::index::BoxIndex::new(&pb.iter().map(|p| p.bbox).collect::<Vec<_>>()));
    let mut js: Vec<usize> = Vec::new();
    for (i, fa) in pa.iter().enumerate() {
        match &index {
            Some(idx) => idx.near_box(&fa.bbox, 0.0, &mut js),
            None => {
                js.clear();
                js.extend(0..pb.len());
            }
        }
        for &j in &js {
            let fb = &pb[j];
            let analytic = !face_is_freeform(&fa.geom) && !face_is_freeform(&fb.geom);
            if !overlaps(&fa.bbox, &fb.bbox)
                || (analytic
                    && (beside_plane(&fa.bbox, &fb.geom.surface, tol)
                        || beside_plane(&fb.bbox, &fa.geom.surface, tol)))
            {
                continue;
            }
            super::budget::check()?;
            let (ga, gb) = (&fa.geom, &fb.geom);
            let unsupported = || BooleanError::UnsupportedIntersection {
                a: surface_name(&ga.surface),
                b: surface_name(&gb.surface),
            };
            // Der Schnitt selbst rechnet mit der Modelltoleranz; Haltepunkte, Stücke und ihre Lage
            // bei Freiformbeteiligung mit der weiteren Toleranz.
            let mut freeform = face_is_freeform(ga) || face_is_freeform(gb);
            let mut meeting = intersect_surfaces(&ga.surface, &gb.surface, tol);
            // Ebene–Kegel in jeder Lage (Kern-Tempo, Stufe 1): exakter Kegelschnitt, beschnitten
            // auf die Schnittmenge beider Hüllquader. Bézier-Stücke machen das Paar zum
            // Freiformpaar; liefert der Löser nichts, bleibt der numerische Weg.
            if matches!(meeting, SurfaceIntersection::Unsupported)
                && super::compare::shortcuts()
                && let Some(conic) = plane_cone(&ga.surface, &gb.surface, (fa.bbox, fb.bbox), tol)
                && !matches!(conic, SurfaceIntersection::Unsupported)
            {
                if let SurfaceIntersection::Curves(cs) = &conic {
                    freeform |= cs.iter().any(|c| matches!(c, Curve::Nurbs(_)));
                }
                meeting = conic;
            }
            // Allgemeine Lage (C15): Paare ohne exakten Weg rechnet der numerische Schnittrechner
            // mit einer exakt als NURBS dargestellten Fläche; danach gilt die Freiform-Toleranz.
            if matches!(meeting, SurfaceIntersection::Unsupported)
                && let Some(general) = super::general::intersect_general(
                    &ga.surface,
                    &rim_points(ga),
                    &gb.surface,
                    &rim_points(gb),
                    tol,
                )
            {
                meeting = general;
                freeform = true;
            }
            let ptol = pipeline_tol(tol, freeform);
            let tol_p = &ptol;
            match meeting {
                SurfaceIntersection::None | SurfaceIntersection::Touch => {}
                SurfaceIntersection::Unsupported => return Err(unsupported()),
                SurfaceIntersection::UnsupportedBecause(msg) => {
                    let text = tr!(
                        "kernel-boolean-intersection-because",
                        a = surface_label(surface_name(&ga.surface)),
                        b = surface_label(surface_name(&gb.surface)),
                        msg = msg
                    );
                    // Nur Wege mit Freiformflächen kommen hierher (der Schnittrechner braucht
                    // mindestens eine); sie gelten als Freiform-Grenze. Der Zweig `Unsupported`
                    // ist nur Absicherung und wird nie erreicht.
                    return Err(if freeform {
                        BooleanError::FreeformLimit(text)
                    } else {
                        BooleanError::Unsupported(text)
                    });
                }
                SurfaceIntersection::Coincident => {
                    for s in coincident_sections(fb, fa, tol_p) {
                        push_unique(&mut sa[i], s, tol_p);
                    }
                    for s in coincident_sections(fa, fb, tol_p) {
                        push_unique(&mut sb[j], s, tol_p);
                    }
                }
                SurfaceIntersection::Curves(cs) => {
                    super::budget::check()?;
                    let cache = freeform.then_some((&mut cache, i, j));
                    let hits = pair_hits(fa, fb, tol_p, cache);
                    for c in cs {
                        let ts = breakpoints(&c, &hits, &[&ga.surface, &gb.surface], tol_p);
                        for (seg, ca, cb) in pieces(&c, ts, fa, fb, tol_p) {
                            if ca == Containment::Inside && cb != Containment::Outside {
                                push_unique(&mut sa[i], seg.clone(), tol_p);
                            }
                            if cb == Containment::Inside && ca != Containment::Outside {
                                push_unique(&mut sb[j], seg, tol_p);
                            }
                        }
                    }
                }
            }
        }
    }
    let work = |p: Vec<Prepared>, s: Vec<Vec<Seg>>| -> Vec<FaceWork> {
        p.into_iter()
            .zip(s)
            .map(|(p, sections)| FaceWork {
                geom: p.geom,
                sections,
                bbox: p.bbox,
            })
            .collect()
    };
    Ok((work(pa, sa), work(pb, sb)))
}

/// Schnitt einer Ebene mit einem Kegel (in beliebiger Reihenfolge) über
/// [`plane_cone_conic`], beschnitten auf die Schnittmenge der Hüllquader `boxes` beider Flächen;
/// `None`, wenn das Paar nicht Ebene–Kegel ist.
fn plane_cone(
    a: &Surface,
    b: &Surface,
    boxes: ((DVec3, DVec3), (DVec3, DVec3)),
    tol: &Tolerance,
) -> Option<SurfaceIntersection> {
    let ((
        Surface::Plane { frame: plane },
        Surface::Cone {
            frame,
            radius,
            slope,
        },
    )
    | (
        Surface::Cone {
            frame,
            radius,
            slope,
        },
        Surface::Plane { frame: plane },
    )) = (a, b)
    else {
        return None;
    };
    let ((lo_a, hi_a), (lo_b, hi_b)) = boxes;
    let bounds = (lo_a.max(lo_b), hi_a.min(hi_b));
    Some(plane_cone_conic(plane, frame, *radius, *slope, bounds, tol))
}

/// Punkte auf den Rändern einer Fläche (je Randstück 17), für den Bereich der Ersatzfläche im
/// Schnitt in allgemeiner Lage (C15).
fn rim_points(g: &FaceGeom) -> Vec<DVec3> {
    g.loops
        .iter()
        .flatten()
        .flat_map(|s| (0..=16).map(move |i| s.at(i as f64 / 16.0)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::NURBS_NODE_TOL;
    use crate::boolean::compare::legacy_paths_for_tests;
    use crate::boolean::general::calls_for_tests;
    use crate::{AnalyticKernel, Kernel, Profile, ProfileLoop};
    use planora_math::{DMat4, DVec2, Frame};

    fn k() -> AnalyticKernel {
        AnalyticKernel::default()
    }

    /// Verjüngte Extrusion eines Kreises (Radius 3,75, 45°, Höhe 2): Kegel mit `slope` 1 um z.
    fn frustum() -> Solid {
        let p = Profile {
            outer: ProfileLoop::circle(DVec2::ZERO, 3.75),
            holes: vec![],
        };
        k().extrude_tapered(&p, &Frame::WORLD, 2.0, 45.0).unwrap()
    }

    /// Quader `[0, 20] × [-10, 10] × [-10, 10]`, um y gedreht und verschoben: Seine Fläche
    /// `x = 0` liegt danach in der Ebene durch `at`, deren Normale `(cos φ, 0, −sin φ)` ist.
    fn slab(at: DVec3, phi: f64) -> Solid {
        let b = k().make_box(DVec3::new(20.0, 20.0, 20.0)).unwrap();
        let m = DMat4::from_translation(at)
            * DMat4::from_rotation_y(phi)
            * DMat4::from_translation(DVec3::new(0.0, -10.0, -10.0));
        k().transform(&b, &m).unwrap()
    }

    fn cone_face(w: &[FaceWork]) -> &FaceWork {
        w.iter()
            .find(|f| matches!(f.geom.surface, Surface::Cone { .. }))
            .expect("Kegelfläche")
    }

    /// Gleiche Stücke je Fläche: gleiche Zahl, und zu jedem Stück eines mit Enden (in beliebiger
    /// Richtung) höchstens `NURBS_NODE_TOL` entfernt.
    fn same_sections(new: &[FaceWork], old: &[FaceWork]) {
        assert_eq!(new.len(), old.len());
        for (i, (n, o)) in new.iter().zip(old).enumerate() {
            assert_eq!(n.sections.len(), o.sections.len(), "Fläche {i}");
            for s in &n.sections {
                let near = |p: DVec3, q: DVec3| p.distance(q) <= NURBS_NODE_TOL;
                assert!(
                    o.sections.iter().any(|t| {
                        (near(s.start(), t.start()) && near(s.end(), t.end()))
                            || (near(s.start(), t.end()) && near(s.end(), t.start()))
                    }),
                    "Fläche {i}: kein altes Stück zu {:?} – {:?}",
                    s.start(),
                    s.end()
                );
            }
        }
    }

    /// Ebene im Abstand 3 parallel zur Kegelachse (Hyperbel): dieselben Stücke wie auf dem alten
    /// Weg, aber ohne den numerischen Schnittrechner.
    #[test]
    fn ebene_kegel_ohne_schnittrechner() {
        let tol = Tolerance::default();
        let c = frustum();
        let b = {
            let q = k().make_box(DVec3::new(11.0, 16.0, 4.0)).unwrap();
            k().transform(&q, &DMat4::from_translation(DVec3::new(-8.0, -8.0, -1.0)))
                .unwrap()
        };
        let kegel = prepare(&c, &tol).unwrap();
        let Some(Surface::Cone { radius, slope, .. }) = kegel
            .iter()
            .map(|p| &p.geom.surface)
            .find(|s| matches!(s, Surface::Cone { .. }))
        else {
            panic!("keine Kegelfläche")
        };
        assert!((radius - 3.75).abs() < 1e-12 && (slope - 1.0).abs() < 1e-12);

        let start = calls_for_tests();
        let (nc, nb) = imprint(&c, &b, &tol).unwrap();
        assert_eq!(calls_for_tests(), start, "numerischer Weg im neuen Weg");
        let (oc, ob) = {
            let _alt = legacy_paths_for_tests();
            imprint(&c, &b, &tol).unwrap()
        };
        assert!(calls_for_tests() > start, "alter Weg ohne Schnittrechner");
        assert!(!cone_face(&nc).sections.is_empty());
        same_sections(&nc, &oc);
        same_sections(&nb, &ob);
    }

    /// Ebene tangential an einer Mantellinie: kein Stück, kein Fehler. Schräge Ebene durch die
    /// Spitze: zwei Geradenstücke auf beiden Flächen.
    #[test]
    fn ebene_kegel_mantellinie_und_spitze() {
        let tol = Tolerance::default();
        let c = frustum();
        let apex = DVec3::new(0.0, 0.0, -3.75);

        let start = calls_for_tests();
        let (fc, _) = imprint(&c, &slab(apex, -std::f64::consts::FRAC_PI_4), &tol).unwrap();
        assert!(cone_face(&fc).sections.is_empty());

        let b = slab(apex, -20f64.to_radians());
        let (fc, fb) = imprint(&c, &b, &tol).unwrap();
        assert_eq!(calls_for_tests(), start, "numerischer Weg im neuen Weg");
        let cone = cone_face(&fc);
        assert_eq!(cone.sections.len(), 2);
        let plane = fb
            .iter()
            .find(|f| {
                let Surface::Plane { frame } = &f.geom.surface else {
                    return false;
                };
                frame.z.y.abs() < 1e-9 && {
                    let n = DVec3::new(20f64.to_radians().cos(), 0.0, 20f64.to_radians().sin());
                    frame.z.dot(n).abs() > 1.0 - 1e-9 && (frame.origin - apex).dot(n).abs() < 1e-9
                }
            })
            .expect("Ebene durch die Spitze");
        for s in &cone.sections {
            assert!(
                matches!(s.curve, Curve::Line { .. }),
                "keine Gerade: {:?}",
                s.curve
            );
            for i in 0..=8 {
                let p = s.at(i as f64 / 8.0);
                assert!(
                    cone.geom.surface.implicit(p).abs() <= tol.linear,
                    "{p:?} neben dem Kegel"
                );
                assert!(
                    plane.geom.surface.implicit(p).abs() <= tol.linear,
                    "{p:?} neben der Ebene"
                );
            }
        }
    }
}
