//! Beschnitt sammeln: Für jede Fläche beider Körper die Schnittsegmente in ihrem Inneren.
//!
//! Jede Schnittkurve zweier Trägerflächen wird an Haltepunkten zerlegt (dort, wo Randkanten der
//! einen Fläche die andere Trägerfläche treffen; dazu Nahtkreuzungen, Pole und Kegelspitzen).
//! Ein Stück gehört zu einer Fläche, wenn es in ihrem Inneren und nicht außerhalb der anderen
//! Fläche liegt.

use super::breaks::{bbox, breakpoints_counted, classify_seg, edge_hits, split_at};
use super::budget::{Effort, counted, par_run};
use super::classify::rim_box;
use super::compare::shortcuts;
use super::error::BooleanError;
use super::roots::seg_intersections;
use super::section::plane_cone_conic;
use super::seg::{SOUND_BOX_SLACK, Seg};
use super::split::seam_segments;
use super::surfsurf::{SurfaceIntersection, intersect_surfaces, surface_label, surface_name};
use super::uv::{Containment, FaceAccel, FaceGeom, check_loops_on_surface, face_geom, loop_points};
use super::{face_is_freeform, pipeline_tol};
use crate::geometry::{Curve, Surface, curve_is_freeform};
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
        // Wert (Totalordnung) sortiert, gleich sortierte Werte sind bitgleich. Der alte Weg
        // geht wie vor dem Umbau über alle Randstücke (ohne den Index der Hilfen).
        let mut meet = |t: &Seg| {
            for (fe, _) in seg_intersections(e, t, tol) {
                // bei geschlossenen Kanten ist 1 dasselbe wie 0
                fs.push(if closed && fe >= 1.0 - SAME_FRACTION {
                    0.0
                } else {
                    fe
                });
            }
        };
        if fast {
            let edges = target.accel.edges(&target.geom);
            edges.near_box(&e.sound_box(), tol.linear + SOUND_BOX_SLACK, &mut near);
            for &k in &near {
                meet(target.accel.seg(&target.geom, k));
            }
        } else {
            target.geom.loops.iter().flatten().for_each(meet);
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

/// Fügt `s` ein, wenn es noch nicht da ist; `true`, wenn eingefügt.
fn push_unique(sections: &mut Vec<Seg>, s: Seg, tol: &Tolerance) -> bool {
    let new = !sections.iter().any(|o| same_piece(o, &s, tol));
    if new {
        sections.push(s);
    }
    new
}

/// Flächen samt Nähten und Hüllquader. Freiformflächen, deren Randkanten nicht auf ihnen liegen,
/// ergeben eine benannte Meldung.
pub(super) fn prepare(solid: &Solid, tol: &Tolerance) -> Result<Vec<Prepared>, BooleanError> {
    solid
        .faces
        .iter()
        .map(|(id, _)| prepare_face(face_geom(solid, id), tol))
        .collect()
}

/// Eine Fläche samt Nähten und Hüllquader (siehe [`prepare`]).
fn prepare_face(geom: FaceGeom, tol: &Tolerance) -> Result<Prepared, BooleanError> {
    check_loops_on_surface(&geom, tol)?;
    let boundary: Vec<Seg> = geom.loops.iter().flatten().cloned().collect();
    let seams = seam_segments(
        &geom,
        &boundary,
        &pipeline_tol(tol, face_is_freeform(&geom)),
    );
    let bbox = bbox(&geom, tol);
    let accel = FaceAccel::new();
    Ok(Prepared {
        geom,
        seams,
        bbox,
        accel,
    })
}

/// Wie zwei lose Flächen zueinander stehen (für [`mutual_sections`]).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PairKind {
    /// Ihre gebrauchten Stücke kommen sich nicht nahe.
    Apart,
    /// Sie gehen längs einer bekannten Kurve glatt ineinander über.
    Smooth,
    Any,
}

/// Lose Flächen gegeneinander (Teilprojekt 13, `face_ops::arrange`): je Fläche alle Stücke der
/// Schnittkurven mit den übrigen Flächen, die in beiden Flächen liegen. Anders als bei
/// [`imprint`] dürfen Stücke im Inneren enden (am Rand der anderen Fläche), und die Flächen
/// dürfen nicht auf demselben Träger liegen (solche Paare werden übergangen). `kind` sagt je Paar,
/// ob der Schnitt gebraucht wird.
pub(crate) fn mutual_sections(
    faces: &[FaceGeom],
    kind: &dyn Fn(usize, usize) -> PairKind,
    tol: &Tolerance,
) -> Result<Vec<Vec<Seg>>, BooleanError> {
    let prepared: Vec<Prepared> = faces
        .iter()
        .map(|g| prepare_face(g.clone(), tol))
        .collect::<Result<_, _>>()?;
    let mut out: Vec<Vec<Seg>> = vec![Vec::new(); faces.len()];
    for i in 0..prepared.len() {
        for j in i + 1..prepared.len() {
            let (fa, fb) = (&prepared[i], &prepared[j]);
            let kind = kind(i, j);
            if kind == PairKind::Apart || !candidate(fa, fb, tol) {
                continue;
            }
            let found = match meeting(fa, fb, tol) {
                // Die Berührkurve ist bekannt; mehr braucht es an einem glatten Übergang nicht.
                Err(BooleanError::FreeformLimit(_) | BooleanError::AmbiguousContact)
                    if kind == PairKind::Smooth =>
                {
                    None
                }
                found => found?,
            };
            let Some(m) = found else {
                continue;
            };
            let Meeting::Curves { ptol, .. } = &m else {
                continue;
            };
            let hits = pair_hits(fa, fb, ptol, None);
            let s = pair_sections(fa, fb, &m, &hits);
            out[i].extend(s.to_a);
            out[j].extend(s.to_b);
        }
    }
    Ok(out)
}

/// Die Stücke der ganzen Kurve `c`, die im Inneren der Fläche liegen (`c` liegt auf ihr).
pub(crate) fn curve_in_face(
    c: &Curve,
    geom: &FaceGeom,
    tol: &Tolerance,
) -> Result<Vec<Seg>, BooleanError> {
    let f = prepare_face(geom.clone(), tol)?;
    // Haltepunkte: Kreuzungen und Enden der Randkanten auf der Kurve. Eine Gerade wird dafür auf
    // die Ausdehnung der Fläche begrenzt.
    let mid = 0.5 * (f.bbox.0 + f.bbox.1);
    let reach = (f.bbox.1 - f.bbox.0).length();
    let whole = match c.period() {
        Some(p) => Seg::new(c.clone(), 0.0, p),
        None => {
            let t = c.project(mid);
            Seg::new(c.clone(), t - reach, t + reach)
        }
    };
    let mut hits = Vec::new();
    for e in f.geom.loops.iter().flatten() {
        for (x, _) in super::roots::seg_intersections(&whole, e, tol) {
            hits.push(whole.at(x));
        }
    }
    let (ts, _) = breakpoints_counted(c, &hits, &[&f.geom.surface], tol);
    Ok(split_at(c, ts, tol)
        .into_iter()
        .filter(|s| classify(&f, s, tol) == Containment::Inside)
        .collect())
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
///
/// Zuletzt läuft die Endenprüfung ([`Gathered::check`]): Ein Schnittstück mit offenem Ende ergibt
/// [`BooleanError::IntersectionGap`].
pub fn imprint(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
) -> Result<(Vec<FaceWork>, Vec<FaceWork>), BooleanError> {
    imprint_in(a, b, tol, None).map(|i| (i.work_a, i.work_b))
}

/// Ergebnis von [`imprint_in`]: die Flächen beider Körper samt Schnittstücken und ihre Hilfen
/// [`FaceAccel`] (in derselben Reihenfolge), die die Lagebestimmung weiterverwendet, statt sie
/// ein zweites Mal aufzubauen (Gesamtreview I1).
pub(super) struct Imprinted {
    pub(super) work_a: Vec<FaceWork>,
    pub(super) work_b: Vec<FaceWork>,
    pub(super) accel_a: Vec<FaceAccel>,
    pub(super) accel_b: Vec<FaceAccel>,
}

/// Schnitt eines Flächenpaars bis vor die Haltepunkte.
enum Meeting {
    /// Die Flächen liegen auf derselben Trägerfläche.
    Coincident { ptol: Tolerance },
    /// Schnittkurven; `freeform`: Freiformpaar (Haltepunkte über den Zwischenspeicher);
    /// `crossings`: Punkte, an denen sich die Kurven des Paars kreuzen oder treffen (nur beim
    /// exakten Zylinder–Zylinder-Schnitt), zusätzliche Haltepunkte.
    Curves {
        cs: Vec<Curve>,
        freeform: bool,
        ptol: Tolerance,
        crossings: Vec<DVec3>,
    },
}

/// Schnittstücke eines Flächenpaars `(i, j)`, je Fläche in der Reihenfolge, in der der serielle
/// Weg sie einfügt.
#[derive(Default)]
struct PairSections {
    to_a: Vec<Seg>,
    to_b: Vec<Seg>,
    /// Haltepunkte auf den Schnittkurven (Kantentreffer, Kreuzungen, Pole, Kegelspitzen; Enden
    /// offener Freiformkurven nur, wenn sie auf dem Rand einer der beiden Flächen liegen), für
    /// die Endenprüfung.
    stops: Vec<DVec3>,
}

/// Herkunft der Schnittstücke eines Flächenpaars für die Endenprüfung.
struct PairEnds {
    /// Kennungen der Flächenarten (A, B) für die Meldung.
    names: (&'static str, &'static str),
    /// Toleranz des Paars (`ptol.linear`).
    tol: f64,
    stops: Vec<DVec3>,
}

/// Kommt das Paar überhaupt in Frage (Quader überlappen, keine Ebene daneben, bei Freiform auch
/// die Quader ihrer Flicken)?
fn candidate(fa: &Prepared, fb: &Prepared, tol: &Tolerance) -> bool {
    let analytic = !face_is_freeform(&fa.geom) && !face_is_freeform(&fb.geom);
    overlaps(&fa.bbox, &fb.bbox)
        && !(analytic
            && (beside_plane(&fa.bbox, &fb.geom.surface, tol)
                || beside_plane(&fb.bbox, &fa.geom.surface, tol)))
        && patches_near(&fa.geom, fb)
        && patches_near(&fb.geom, fa)
        && !apart_along_axis(&fa.geom, &fb.geom, tol)
        && !apart_along_axis(&fb.geom, &fa.geom, tol)
}

/// Zuschlag zu den Höhen am Rand eines Zylinders als Anteil ihres Bereichs. Er deckt ab, was die
/// Abtastung schräger Ellipsen in Schritten von 5° verfehlt (höchstens 0,1 %).
const AXIS_MARGIN_FRACTION: f64 = 2e-3;

/// Liegt die Freiformfläche ganz über oder unter dem Zylinderstück? Seine Höhen entlang der Achse
/// reichen nur so weit wie sein Rand, ihre höchstens so weit wie ihre Kontrollpunkte. Das ist enger
/// als die Quader; sonst scheiterte der Schnitt an Trägern, die sich weiter weg berühren (Gewinde
/// und Wand daneben).
fn apart_along_axis(wall: &FaceGeom, freeform: &FaceGeom, tol: &Tolerance) -> bool {
    let (Surface::Cylinder { frame, .. }, Surface::Nurbs(d)) = (&wall.surface, &freeform.surface)
    else {
        return false;
    };
    if !shortcuts() {
        return false;
    }
    let range = |points: &mut dyn Iterator<Item = DVec3>| {
        points
            .map(|p| (p - frame.origin).dot(frame.z))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let sampled = wall.loops.iter().flat_map(|lp| loop_points(lp));
    // Eine Freiformkante kann sich zwischen den Abtastpunkten hinauswölben.
    let bent = wall.loops.iter().flatten().filter_map(|s| match &s.curve {
        Curve::Nurbs(c) => Some(c.control_points().iter().copied()),
        _ => None,
    });
    let (lo, hi) = range(&mut sampled.chain(bent.flatten()));
    let (nu, nv) = d.surface().counts();
    let mut controls = (0..nu)
        .flat_map(|i| (0..nv).map(move |j| (i, j)))
        .map(|(i, j)| d.surface().control_at(i, j));
    let (from, to) = range(&mut controls);
    let margin = AXIS_MARGIN_FRACTION * (hi - lo) + 10.0 * tol.linear;
    from > hi + margin || to < lo - margin
}

/// Reicht die Trägerfläche in den Quader der anderen Fläche? Für eine Freiformfläche über ihre
/// Bézier-Flicken (viel enger als ihr Hüllquader), sonst immer `true`.
///
/// Der abgetastete Quader einer Fläche mit Freiformkanten kann eine Wölbung zwischen zwei
/// Abtastpunkten verfehlen. Er gilt darum nur zusammen mit [`rim_box`]; gibt es den nicht, schließt
/// der enge Vergleich nichts aus.
fn patches_near(g: &FaceGeom, other: &Prepared) -> bool {
    let Surface::Nurbs(d) = &g.surface else {
        return true;
    };
    if !shortcuts() {
        return true;
    }
    let (mut lo, mut hi) = other.bbox;
    if face_is_freeform(&other.geom) {
        let Some(rim) = rim_box(&other.geom) else {
            return true;
        };
        (lo, hi) = (lo.min(rim.0), hi.max(rim.1));
    }
    d.may_meet_box((lo, hi), 0.0)
}

/// Fehler, wenn kein Weg den Schnitt der Flächen `a` und `b` rechnet: Läuft er durch eine
/// Kegelspitze, sagt die Meldung das (`kernel-boolean-cone-apex`, TP 6 Etappe 2), sonst
/// [`BooleanError::UnsupportedIntersection`].
fn unsupported_for(a: &Surface, b: &Surface, tol: &Tolerance) -> BooleanError {
    // `through_cone_apex` ist nur eine Vermutung zum Grund: Jedes `Unsupported` eines Paars mit
    // einer Spitze auf der anderen Fläche bekommt diesen Text. Bewusst unabhängig von
    // `compare::shortcuts()`, weil sich nur der Text ändert, nicht der Rechenweg.
    if super::quadric_pair::through_cone_apex(a, b, tol) {
        return BooleanError::Unsupported(tr!(
            "kernel-boolean-cone-apex",
            a = surface_label(surface_name(a)),
            b = surface_label(surface_name(b))
        ));
    }
    BooleanError::UnsupportedIntersection {
        a: surface_name(a),
        b: surface_name(b),
    }
}

/// Schnitt des Paars samt Meldungen und Prüfstellen (vor dem Schnitt und, bei Schnittkurven,
/// vor den Haltepunkten), in derselben Reihenfolge wie bisher in der Paarschleife.
fn meeting(fa: &Prepared, fb: &Prepared, tol: &Tolerance) -> Result<Option<Meeting>, BooleanError> {
    super::budget::check()?;
    let (ga, gb) = (&fa.geom, &fb.geom);
    // Der Schnitt selbst rechnet mit der Modelltoleranz; Haltepunkte, Stücke und ihre Lage
    // bei Freiformbeteiligung mit der weiteren Toleranz.
    let mut freeform = face_is_freeform(ga) || face_is_freeform(gb);
    let mut crossings = Vec::new();
    let mut meeting = if ga.surface.is_elliptic() || gb.surface.is_elliptic() {
        // Der ganze Weg elliptischer Flächen, vom exakten Kegelschnitt bis zur Freiform.
        let (pa, pb) = (rim_points(ga), rim_points(gb));
        let found =
            super::elliptic_pair::intersect_bounded(&ga.surface, &pa, &gb.surface, &pb, tol);
        freeform |= match &found {
            SurfaceIntersection::Curves(cs) => {
                let approximate = cs.iter().any(curve_is_freeform);
                let flat = |s: &Surface| matches!(s, Surface::Plane { .. });
                if !approximate && !flat(&ga.surface) && !flat(&gb.surface) {
                    // Exakter Quadrikschnitt: Haltepunkte wie bei runden Paaren (siehe unten).
                    super::budget::check()?;
                    crossings = super::quadric_pair::pair_crossings(cs, tol);
                }
                approximate
            }
            SurfaceIntersection::UnsupportedBecause(_) => true,
            _ => false,
        };
        // Verlässt die Kurve die Kegelspitze längs der Nahtkante, entscheidet ihre Richtung dort, und
        // die ist auf dem Umweg über den runden Raum zu ungenau.
        match super::apex_section::apex_section(&ga.surface, &pa, &gb.surface, &pb, tol) {
            Some(s) if s.along_seam && matches!(found, SurfaceIntersection::Curves(_)) => {
                freeform = true;
                crossings = s.stops;
                s.found
            }
            _ => found,
        }
    } else {
        intersect_surfaces(&ga.surface, &gb.surface, tol)
    };
    // Ebene–Kegel in jeder Lage (Kern-Tempo, Stufe 1): exakter Kegelschnitt, beschnitten
    // auf die Schnittmenge beider Hüllquader. Bézier-Stücke machen das Paar zum
    // Freiformpaar; liefert der Löser nichts, bleibt der numerische Weg.
    if matches!(meeting, SurfaceIntersection::Unsupported)
        && super::compare::shortcuts()
        && let Some(conic) = plane_cone(&ga.surface, &gb.surface, (fa.bbox, fb.bbox), tol)
        && !matches!(conic, SurfaceIntersection::Unsupported)
    {
        if let SurfaceIntersection::Curves(cs) = &conic {
            freeform |= cs.iter().any(curve_is_freeform);
        }
        meeting = conic;
    }
    // Zylinder, Kegel und Kugel gegeneinander (TP 6: Querbohrung, T-Stück, Senkung, Kugel auf
    // der Welle, Kegelspitze auf dem Mantel): exakter Schnitt mit als exakt gekennzeichneten
    // Kurven oder Kegelschnitten (kein Freiformpaar). Wo sich Kurven des Paars kreuzen (zwei
    // Ellipsen), treffen (Acht) oder in einer Kegelspitze enden, liegen zusätzliche
    // Haltepunkte. Liefert der Weg nichts Sicheres, bleibt der numerische Weg.
    if matches!(meeting, SurfaceIntersection::Unsupported)
        && super::compare::shortcuts()
        && let Some(exact) = quadrics(&ga.surface, &gb.surface, tol)
        && !matches!(exact, SurfaceIntersection::Unsupported)
    {
        // Eine Prüfstelle je Paar genügt, innerhalb von `quadric_quadric` ist keine nötig:
        // Die Rechnung ist durch `MAX_EXACT_POINTS` (Stützpunkte je Kurve, sonst Rückfall)
        // begrenzt, die anschließende Kreuzungssuche `pair_crossings` durch
        // `CROSS_SAMPLES` (Proben je Kurve). Beides läuft darum nie lange ohne Prüfstelle.
        super::budget::check()?;
        if let SurfaceIntersection::Curves(cs) = &exact {
            freeform |= cs.iter().any(curve_is_freeform);
            crossings = super::quadric_pair::pair_crossings(cs, tol);
        }
        meeting = exact;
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
    // Kegelspitze auf dem Mantel eines Zylinders, wo die anderen Wege abgelehnt haben.
    if matches!(
        meeting,
        SurfaceIntersection::Unsupported | SurfaceIntersection::UnsupportedBecause(_)
    ) && super::compare::shortcuts()
        && let Some(s) = super::apex_section::apex_section(
            &ga.surface,
            &rim_points(ga),
            &gb.surface,
            &rim_points(gb),
            tol,
        )
    {
        meeting = s.found;
        crossings = s.stops;
        freeform = true;
    }
    let ptol = pipeline_tol(tol, freeform);
    match meeting {
        SurfaceIntersection::None | SurfaceIntersection::Touch => Ok(None),
        SurfaceIntersection::Unsupported => Err(unsupported_for(&ga.surface, &gb.surface, tol)),
        // Läuft der Schnitt durch eine Kegelspitze, ist der Grund des numerischen Wegs (etwa
        // „berühren sich tangential“) irreführend: Die Meldung nennt dann die Spitze (Ruling 9).
        // Wie die exakten Wege nur mit `compare::shortcuts()`: Ohne Schalter bleibt der
        // C15-Weg samt seiner Meldung unverändert.
        SurfaceIntersection::UnsupportedBecause(_)
            if super::compare::shortcuts()
                && super::quadric_pair::through_cone_apex(&ga.surface, &gb.surface, tol) =>
        {
            Err(unsupported_for(&ga.surface, &gb.surface, tol))
        }
        SurfaceIntersection::UnsupportedBecause(msg) => {
            let text = tr!(
                "kernel-boolean-intersection-because",
                a = surface_label(surface_name(&ga.surface)),
                b = surface_label(surface_name(&gb.surface)),
                msg = msg
            );
            // Den Grund liefert nur der numerische Schnittrechner: bei einer Freiformfläche im
            // Paar oder auf dem C15-Weg, der auch reine Quadrikpaare (etwa zwei Kegel ohne
            // exakten Weg) mit einer als NURBS dargestellten Fläche rechnet und dabei
            // `freeform` setzt. Beides gilt als Freiform-Grenze. Der Zweig `Unsupported` ist
            // nur Absicherung und wird nie erreicht.
            Err(if freeform {
                BooleanError::FreeformLimit(text)
            } else {
                BooleanError::Unsupported(text)
            })
        }
        SurfaceIntersection::Coincident => Ok(Some(Meeting::Coincident { ptol })),
        SurfaceIntersection::Curves(cs) => {
            super::budget::check()?;
            Ok(Some(Meeting::Curves {
                cs,
                freeform,
                ptol,
                crossings,
            }))
        }
    }
}

/// Schnittstücke des Paars aus dem Schnitt; `hits` sind die Haltepunkt-Kandidaten
/// ([`pair_hits`]) bei Schnittkurven.
fn pair_sections(fa: &Prepared, fb: &Prepared, m: &Meeting, hits: &[DVec3]) -> PairSections {
    let mut out = PairSections::default();
    match m {
        Meeting::Coincident { ptol } => {
            out.to_a = coincident_sections(fb, fa, ptol);
            out.to_b = coincident_sections(fa, fb, ptol);
            // Die Stücke sind Teile echter Randkanten des Partners; sie enden an deren Ecken
            // (auch am freien Ende eines Schlitzes im Inneren der Fläche) oder auf dem Rand.
            for g in [&fa.geom, &fb.geom] {
                out.stops
                    .extend(g.loops.iter().flatten().flat_map(|e| [e.start(), e.end()]));
            }
        }
        Meeting::Curves {
            cs,
            ptol,
            crossings,
            ..
        } => {
            let (ga, gb) = (&fa.geom, &fb.geom);
            let with_crossings;
            let hits = if crossings.is_empty() {
                hits
            } else {
                with_crossings = [hits, crossings.as_slice()].concat();
                with_crossings.as_slice()
            };
            for c in cs {
                let (ts, n) = breakpoints_counted(c, hits, &[&ga.surface, &gb.surface], ptol);
                out.stops.extend(ts[..n].iter().map(|&t| c.point(t)));
                // Enden offener Freiformäste, die auf dem Rand einer der beiden Flächen liegen,
                // sind bekannte Punkte (Haltepunkte): Tritt ein Ast streifend über den Rand der
                // Partnerfläche aus, liegt der Kantentreffer dort längs der Kurve mehr als `ptol`
                // vom Astende entfernt; das Splitterstück dazwischen endet im Inneren der eigenen
                // Fläche, aber auf dem Rand der Partnerfläche. Astenden im Inneren beider Flächen
                // bleiben offene Enden und werden gemeldet.
                out.stops.extend(
                    ts[n..]
                        .iter()
                        .map(|&t| c.point(t))
                        .filter(|&p| on_rim(ga, p, ptol.linear) || on_rim(gb, p, ptol.linear)),
                );
                // Kein Längenabgleich zwischen `to_a` und `to_b` (Spec Abschnitt 4): Beide Seiten
                // kommen aus derselben Stückliste, ein Abgleich könnte hier nichts prüfen. Ein
                // künftiger Weg, der die Stücke beider Seiten getrennt erzeugt, braucht dort einen
                // echten Abgleich.
                for (seg, ca, cb) in pieces(c, ts, fa, fb, ptol) {
                    if ca == Containment::Inside && cb != Containment::Outside {
                        out.to_a.push(seg.clone());
                    }
                    if cb == Containment::Inside && ca != Containment::Outside {
                        out.to_b.push(seg);
                    }
                }
            }
        }
    }
    out
}

/// Wie [`imprint`]; mit `par` (nur ohne Freiformfläche, Abkürzungen an, siehe `run`) rechnen
/// die Flächenpaare parallel (Kern-Tempo Task 9). Das Ergebnis ist dasselbe wie seriell:
/// Schnitt und Meldungen je Paar parallel, die erste Meldung in Reihenfolge `(i, j)` gewinnt;
/// die Haltepunkte der Freiformpaare (Zwischenspeicher, dessen Inhalt von der Reihenfolge
/// abhängt) seriell in dieser Reihenfolge; Stücke und Lage wieder parallel; eingefügt wird
/// zuletzt seriell in Reihenfolge `(i, j)` mit `push_unique`.
pub(super) fn imprint_in(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    par: Option<super::budget::ScopeHandle<'_>>,
) -> Result<Imprinted, BooleanError> {
    let g = gather(a, b, tol, par)?;
    g.check()?;
    Ok(g.imprinted)
}

/// Ergebnis von [`gather`]: die Flächen samt Schnittstücken, dazu je Stück seine Herkunft
/// `(Paar, Toleranz des Paars)` in `origin_a`/`origin_b` (gleiche Reihenfolge wie die Stücke) und
/// je Paar die Haltepunkte (`pairs`, Reihenfolge `(i, j)`) für die Endenprüfung.
struct Gathered {
    imprinted: Imprinted,
    origin_a: Vec<Vec<(usize, f64)>>,
    origin_b: Vec<Vec<(usize, f64)>>,
    pairs: Vec<PairEnds>,
}

impl Gathered {
    /// Endenprüfung (TP 6, Spec Abschnitt 4): die Enden der Flächen von A, dann von B. Die
    /// Reihenfolge hängt nur von der Reihenfolge der Paare ab, seriell und parallel ist das
    /// Ergebnis darum dasselbe.
    fn check(&self) -> Result<(), BooleanError> {
        check_ends(&self.imprinted.work_a, &self.origin_a, &self.pairs)?;
        check_ends(&self.imprinted.work_b, &self.origin_b, &self.pairs)
    }
}

/// Ein Flächenpaar auf dem parallelen Weg von [`gather`], bis vor die Schnittstücke.
struct PairJob {
    i: usize,
    j: usize,
    meeting: Option<Meeting>,
    /// Haltepunkte, wenn sie schon seriell bestimmt sind (Freiformpaare).
    hits: Option<Vec<DVec3>>,
    /// Aufwand bisher, in serieller Reihenfolge.
    efforts: Vec<Effort>,
}

/// Schnittstücke aller Flächenpaare (ohne Endenprüfung), siehe [`imprint_in`].
fn gather(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    par: Option<super::budget::ScopeHandle<'_>>,
) -> Result<Gathered, BooleanError> {
    let pa = prepare(a, tol)?;
    let pb = prepare(b, tol)?;
    let mut sa: Vec<Vec<Seg>> = vec![Vec::new(); pa.len()];
    let mut sb: Vec<Vec<Seg>> = vec![Vec::new(); pb.len()];
    let mut oa: Vec<Vec<(usize, f64)>> = vec![Vec::new(); pa.len()];
    let mut ob: Vec<Vec<(usize, f64)>> = vec![Vec::new(); pb.len()];
    let mut ends: Vec<PairEnds> = Vec::new();
    let mut cache = HitCache {
        entries: Vec::new(),
    };

    // Kern-Tempo: Hüllquader-Index über die Flächen von `b`; je Fläche von `a` kommen nur die
    // Kandidaten in Frage (aufsteigend, damit die Reihenfolge der Einträge unverändert bleibt).
    // Ohne Abkürzungen läuft der alte Weg über alle Flächen von `b`.
    let index = super::compare::shortcuts()
        .then(|| super::index::BoxIndex::new(&pb.iter().map(|p| p.bbox).collect::<Vec<_>>()));
    let mut js: Vec<usize> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, fa) in pa.iter().enumerate() {
        match &index {
            Some(idx) => idx.near_box(&fa.bbox, 0.0, &mut js),
            None => {
                js.clear();
                js.extend(0..pb.len());
            }
        }
        for &j in &js {
            if !candidate(fa, &pb[j], tol) {
                continue;
            }
            match par {
                Some(_) => pairs.push((i, j)),
                None => {
                    let (fa, fb) = (fa, &pb[j]);
                    let Some(m) = meeting(fa, fb, tol)? else {
                        continue;
                    };
                    let hits = match &m {
                        Meeting::Curves { freeform, ptol, .. } => {
                            pair_hits(fa, fb, ptol, freeform.then_some((&mut cache, i, j)))
                        }
                        Meeting::Coincident { .. } => Vec::new(),
                    };
                    let out = pair_sections(fa, fb, &m, &hits);
                    let names = (
                        surface_name(&fa.geom.surface),
                        surface_name(&fb.geom.surface),
                    );
                    insert(
                        (&mut sa[i], &mut oa[i]),
                        (&mut sb[j], &mut ob[j]),
                        out,
                        &m,
                        names,
                        &mut ends,
                    );
                }
            }
        }
    }
    if let Some(handle) = par {
        for chunk in pairs.chunks(handle.chunk(pairs.len())) {
            let met = par_run(&handle, chunk, |&(i, j)| meeting(&pa[i], &pb[j], tol));
            // Die erste Meldung in serieller Reihenfolge gewinnt; was danach kommt, entfällt.
            let mut todo: Vec<PairJob> = Vec::new();
            let mut failed = None;
            for (&(i, j), (met, effort)) in chunk.iter().zip(met) {
                let meeting = match met {
                    Ok(m) => m,
                    Err(e) => {
                        failed = Some((e, effort));
                        break;
                    }
                };
                let mut job = PairJob {
                    i,
                    j,
                    meeting,
                    hits: None,
                    efforts: vec![effort],
                };
                // Haltepunkte der Freiformpaare seriell (Zwischenspeicher wie bisher).
                if let Some(Meeting::Curves {
                    freeform: true,
                    ptol,
                    ..
                }) = &job.meeting
                {
                    let (hits, effort) = counted(&handle, || {
                        pair_hits(&pa[i], &pb[j], ptol, Some((&mut cache, i, j)))
                    });
                    job.hits = Some(hits);
                    job.efforts.push(effort);
                }
                todo.push(job);
            }
            let outs = par_run(&handle, &todo, |job| {
                let (fa, fb) = (&pa[job.i], &pb[job.j]);
                let m = job.meeting.as_ref()?;
                Some(match (m, &job.hits) {
                    (_, Some(h)) => pair_sections(fa, fb, m, h),
                    (Meeting::Curves { ptol, .. }, None) => {
                        pair_sections(fa, fb, m, &pair_hits(fa, fb, ptol, None))
                    }
                    (Meeting::Coincident { .. }, None) => pair_sections(fa, fb, m, &[]),
                })
            });
            for (job, (out, effort)) in todo.into_iter().zip(outs) {
                let PairJob { i, j, .. } = job;
                for e in job.efforts {
                    e.settle()?;
                }
                effort.settle()?;
                let (Some(m), Some(out)) = (&job.meeting, out) else {
                    continue;
                };
                let names = (
                    surface_name(&pa[i].geom.surface),
                    surface_name(&pb[j].geom.surface),
                );
                insert(
                    (&mut sa[i], &mut oa[i]),
                    (&mut sb[j], &mut ob[j]),
                    out,
                    m,
                    names,
                    &mut ends,
                );
            }
            if let Some((e, effort)) = failed {
                effort.settle()?;
                return Err(e);
            }
        }
    }
    let work = |p: Vec<Prepared>, s: Vec<Vec<Seg>>| -> (Vec<FaceWork>, Vec<FaceAccel>) {
        p.into_iter()
            .zip(s)
            .map(|(p, sections)| {
                let w = FaceWork {
                    geom: p.geom,
                    sections,
                    bbox: p.bbox,
                };
                (w, p.accel)
            })
            .unzip()
    };
    let (work_a, accel_a) = work(pa, sa);
    let (work_b, accel_b) = work(pb, sb);
    Ok(Gathered {
        imprinted: Imprinted {
            work_a,
            work_b,
            accel_a,
            accel_b,
        },
        origin_a: oa,
        origin_b: ob,
        pairs: ends,
    })
}

/// Fügt die Schnittstücke eines Paars ein (doppelte nur einmal), je Seite mit der Herkunft der
/// eingefügten Stücke, und merkt das Paar (Flächenarten `names`) in `ends`.
fn insert(
    a: (&mut Vec<Seg>, &mut Vec<(usize, f64)>),
    b: (&mut Vec<Seg>, &mut Vec<(usize, f64)>),
    out: PairSections,
    m: &Meeting,
    names: (&'static str, &'static str),
    ends: &mut Vec<PairEnds>,
) {
    let ptol = match m {
        Meeting::Coincident { ptol } | Meeting::Curves { ptol, .. } => ptol,
    };
    let origin = (ends.len(), ptol.linear);
    for (side, list) in [(a, out.to_a), (b, out.to_b)] {
        for s in list {
            if push_unique(side.0, s, ptol) {
                side.1.push(origin);
            }
        }
    }
    ends.push(PairEnds {
        names,
        tol: ptol.linear,
        stops: out.stops,
    });
}

/// Kein Stück: Anker aus den Haltepunkten eines Paars (siehe [`face_ends`]).
const NO_PIECE: usize = usize::MAX;

/// Endenprüfung je Fläche (siehe [`face_ends`]); `origin` je Fläche die Herkunft
/// `(Paar, Toleranz)` jedes Stücks, `pairs` die Paare. Sie läuft auf jedem Weg, auch auf dem
/// alten (C15) ohne [`shortcuts`].
fn check_ends(
    work: &[FaceWork],
    origin: &[Vec<(usize, f64)>],
    pairs: &[PairEnds],
) -> Result<(), BooleanError> {
    for (w, org) in work.iter().zip(origin) {
        face_ends(w, org, pairs)?;
    }
    Ok(())
}

/// Jedes Ende eines Schnittstücks der Fläche liegt (b) an einem anderen Ende eines Stücks
/// derselben Fläche (auch am anderen Ende desselben Stücks: geschlossene Schleife), (c) an einem
/// Haltepunkt eines Paars, aus dem Stücke dieser Fläche stammen, oder (a) auf dem Rand der
/// Fläche (Nahtkanten eingeschlossen). Toleranz: die des eigenen Paars, bei zwei Enden oder Ende
/// und Haltepunkt die größere. Geschlossene Stücke (Anfang = Ende) haben keine Enden.
///
/// Die Suche nach nahen Enden und Haltepunkten läuft über eine nach der Achse größter
/// Ausdehnung sortierte Liste (nicht quadratisch); der teurere Randabstand nur für Enden, die
/// dort nichts finden (praktisch nur die Enden offener Freiformäste).
fn face_ends(w: &FaceWork, org: &[(usize, f64)], pairs: &[PairEnds]) -> Result<(), BooleanError> {
    if w.sections.is_empty() {
        return Ok(());
    }
    // Anker: (Punkt, Toleranz, Kennung). Kennung `2k`/`2k + 1`: Anfang/Ende von Stück `k`.
    let mut anchors: Vec<(DVec3, f64, usize)> = Vec::new();
    let mut from: Vec<usize> = org.iter().map(|o| o.0).collect();
    from.sort_unstable();
    from.dedup();
    for &p in &from {
        let pe = &pairs[p];
        anchors.extend(pe.stops.iter().map(|&q| (q, pe.tol, NO_PIECE)));
    }
    for (k, (s, &(_, t))) in w.sections.iter().zip(org).enumerate() {
        let (p0, p1) = (s.start(), s.end());
        if is_closed_curve(&s.curve) && p0.distance(p1) <= t {
            continue;
        }
        anchors.extend([(p0, t, 2 * k), (p1, t, 2 * k + 1)]);
    }
    // Sortierachse: die mit der größten Ausdehnung der Anker.
    let (lo, hi) = anchors.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), a| (lo.min(a.0), hi.max(a.0)),
    );
    let ext = hi - lo;
    let axis = if ext.x >= ext.y && ext.x >= ext.z {
        0
    } else if ext.y >= ext.z {
        1
    } else {
        2
    };
    anchors.sort_by(|x, y| x.0[axis].total_cmp(&y.0[axis]));
    let reach = anchors.iter().map(|a| a.1).fold(0.0, f64::max);
    for &(p, t, id) in &anchors {
        if id == NO_PIECE {
            continue;
        }
        let first = anchors.partition_point(|a| a.0[axis] < p[axis] - reach);
        let near = anchors[first..]
            .iter()
            .take_while(|a| a.0[axis] <= p[axis] + reach)
            .any(|a| a.2 != id && a.0.distance(p) <= t.max(a.1));
        if near || on_rim(&w.geom, p, t) {
            continue;
        }
        let pe = &pairs[org[id / 2].0];
        return Err(BooleanError::IntersectionGap {
            a: pe.names.0,
            b: pe.names.1,
        });
    }
    Ok(())
}

/// Liegt `p` höchstens `t` neben einem Randstück der Fläche?
fn on_rim(g: &FaceGeom, p: DVec3, t: f64) -> bool {
    g.loops.iter().flatten().any(|e| {
        !e.surely_beyond(p, t)
            && (e.start().distance(p) <= t || e.end().distance(p) <= t || e.within(p, t))
    })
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

/// Schnittkurven zweier unbegrenzter Träger auf den exakten Wegen; leer, wenn sie sich nicht
/// schneiden oder nur der numerische Weg hilft.
pub(crate) fn exact_curves(a: &Surface, b: &Surface, tol: &Tolerance) -> Vec<Curve> {
    let got = match intersect_surfaces(a, b, tol) {
        SurfaceIntersection::Unsupported => quadrics(a, b, tol),
        got => Some(got),
    };
    match got {
        Some(SurfaceIntersection::Curves(cs)) => cs,
        _ => Vec::new(),
    }
}

/// Schnitt zweier Quadriken ohne Freiform (Zylinder, Kegel, Kugel) über
/// [`super::quadric_pair::quadric_quadric`]; `None`, wenn eine der Flächen keine davon ist.
/// Hierher kommen nur Paare, die `intersect_surfaces` mit `Unsupported` abgelehnt hat (etwa
/// parallele oder gleiche Achsen rechnet es schon selbst).
fn quadrics(a: &Surface, b: &Surface, tol: &Tolerance) -> Option<SurfaceIntersection> {
    let quadric = |s: &Surface| {
        matches!(
            s,
            Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. }
        )
    };
    (quadric(a) && quadric(b)).then(|| super::quadric_pair::quadric_quadric(a, b, tol))
}

/// Punkte auf den Rändern einer Fläche (je Randstück 17), für den Bereich der Ersatzfläche im
/// Schnitt in allgemeiner Lage (C15).
pub(crate) fn rim_points(g: &FaceGeom) -> Vec<DVec3> {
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
    use std::sync::Arc;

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

    /// Eine Freiformfläche, die nur mit einem Flicken in die Beule einer Ebene reicht, bleibt
    /// Kandidat: Der abgetastete Quader der Ebene verfehlt die Beule zwischen zwei Abtastpunkten.
    /// Der Rest der Freiformfläche läuft um die Ebene herum, darum überlappen die Hüllquader.
    #[test]
    fn a_patch_in_the_bulge_of_a_plane_stays_a_candidate() {
        use crate::boolean::classify::tests::ebene_mit_beule;
        let tol = Tolerance::default();
        let plane = prepare_face(ebene_mit_beule(), &tol).unwrap();
        // Linienzug in x, y, von z = -1 bis 1; der erste Abschnitt schneidet die Beule bei y = 50.
        let line = [(5.0, 48.0), (5.0, 60.0), (-60.0, 60.0), (-60.0, -20.0)];
        let n = line.len();
        let control = line
            .iter()
            .flat_map(|&(x, y)| [-1.0, 1.0].map(|z| DVec3::new(x, y, z)))
            .collect();
        let surface = planora_math::nurbs::NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0],
            vec![0.0, 0.0, 1.0, 1.0],
            n,
            2,
            control,
            vec![1.0; 2 * n],
        )
        .unwrap();
        let geom = FaceGeom {
            surface: Surface::nurbs(surface, false, false).unwrap(),
            same_sense: true,
            domain: None,
            loops: vec![],
            tag: None,
        };
        let bent = Prepared {
            bbox: bbox(&geom, &tol),
            geom,
            seams: vec![],
            accel: FaceAccel::new(),
        };
        assert!(plane.bbox.1.y < 48.0, "Voraussetzung: {:?}", plane.bbox);
        assert!(overlaps(&plane.bbox, &bent.bbox), "Voraussetzung");
        assert!(candidate(&plane, &bent, &tol));
        assert!(candidate(&bent, &plane, &tol));
    }

    /// Eine Freiformfläche dicht über einem Zylinder scheidet aus, obwohl die Quader überlappen;
    /// reicht sie auf seine Höhe, bleibt sie ein Kandidat. Auch schräg im Raum.
    #[test]
    fn freeform_beside_a_cylinder_along_its_axis_is_no_candidate() {
        let tol = Tolerance::default();
        for z in [DVec3::Z, DVec3::new(0.3, -0.5, 0.8).normalize()] {
            let frame = Frame::from_origin_normal(DVec3::new(3.0, 1.0, -2.0), z);
            let place = DMat4::from_cols(
                frame.x.extend(0.0),
                frame.y.extend(0.0),
                frame.z.extend(0.0),
                frame.origin.extend(1.0),
            );
            let wall = k().make_cylinder(5.0, 10.0).unwrap();
            let wall = k().transform(&wall, &place).unwrap();
            let (id, _) = wall
                .faces
                .iter()
                .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
                .unwrap();
            let wall = prepare_face(face_geom(&wall, id), &tol).unwrap();
            for (height, near) in [(10.05, false), (9.99, true), (-1.05, false), (-0.99, true)] {
                let control = [(4.0, -3.0), (6.0, -3.0), (4.0, 3.0), (6.0, 3.0)]
                    .iter()
                    .zip([0.0, 0.5, 0.7, 1.0])
                    .map(|((x, y), up)| frame.point(*x, *y, height + up))
                    .collect();
                let knots = vec![0.0, 0.0, 1.0, 1.0];
                let surface = planora_math::nurbs::NurbsSurface::new(
                    1,
                    1,
                    knots.clone(),
                    knots,
                    2,
                    2,
                    control,
                    vec![1.0; 4],
                )
                .unwrap();
                let geom = FaceGeom {
                    surface: Surface::nurbs(surface, false, false).unwrap(),
                    same_sense: true,
                    domain: None,
                    loops: vec![],
                    tag: None,
                };
                let patch = Prepared {
                    bbox: bbox(&geom, &tol),
                    geom,
                    seams: vec![],
                    accel: FaceAccel::new(),
                };
                assert!(overlaps(&wall.bbox, &patch.bbox), "Voraussetzung {height}");
                assert_eq!(candidate(&wall, &patch, &tol), near, "{height}");
                assert_eq!(candidate(&patch, &wall, &tol), near, "{height}");
            }
        }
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

    /// Jeder Punkt der Stücke einer Seite liegt höchstens `NURBS_EDGE_TOL` neben einem Stück
    /// der anderen Seite derselben Fläche (an 9 Stellen je Stück, in beide Richtungen).
    fn sections_within_freeform_tol(new: &[FaceWork], old: &[FaceWork]) {
        assert_eq!(new.len(), old.len());
        for (i, (n, o)) in new.iter().zip(old).enumerate() {
            assert_eq!(n.sections.is_empty(), o.sections.is_empty(), "Fläche {i}");
            for (from, to) in [(n, o), (o, n)] {
                for s in &from.sections {
                    for f in (0..=8).map(|k| k as f64 / 8.0) {
                        let p = s.at(f);
                        let d = to
                            .sections
                            .iter()
                            .map(|t| t.closest(p).1)
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            d <= crate::validate::NURBS_EDGE_TOL,
                            "Fläche {i}: {p:?} {d:e}"
                        );
                    }
                }
            }
        }
    }

    /// Querbohrung (Welle r = 10, Bohrung r = 4 bei y = 3, TP 6 Task 5): Zylinder–Zylinder
    /// läuft mit den Abkürzungen exakt (ohne numerischen Schnittrechner, Stücke nicht
    /// freiform); der alte Weg (C15) liefert dieselben Stücke innerhalb seiner Freiform-Toleranz
    /// `NURBS_EDGE_TOL` (er nähert die Schnittkurve, darum kein Vergleich auf `NURBS_NODE_TOL`
    /// mit gleicher Stückzahl wie bei Ebene–Kegel).
    #[test]
    fn zylinder_zylinder_ohne_schnittrechner() {
        let tol = Tolerance::default();
        let (shaft, hole) = cross_bore();
        let start = calls_for_tests();
        let (ns, nh) = imprint(&shaft, &hole, &tol).unwrap();
        assert_eq!(calls_for_tests(), start, "numerischer Weg im neuen Weg");
        for w in ns.iter().chain(&nh) {
            assert!(w.sections.iter().all(|s| !curve_is_freeform(&s.curve)));
        }
        let (os, oh) = {
            let _alt = legacy_paths_for_tests();
            imprint(&shaft, &hole, &tol).unwrap()
        };
        assert!(calls_for_tests() > start, "alter Weg ohne Schnittrechner");
        assert!(ns.iter().any(|w| !w.sections.is_empty()));
        sections_within_freeform_tol(&ns, &os);
        sections_within_freeform_tol(&nh, &oh);
    }

    /// Welle (r = 10, Achse z) und Bohrung (r = 4, Achse x, bei y = 3), beide ganz durch.
    fn cross_bore() -> (Solid, Solid) {
        let shaft = k()
            .transform(
                &k().make_cylinder(10.0, 40.0).unwrap(),
                &DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
            )
            .unwrap();
        let hole = k()
            .transform(
                &k().make_cylinder(4.0, 60.0).unwrap(),
                &(DMat4::from_translation(DVec3::new(-30.0, 3.0, 0.0))
                    * DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2)),
            )
            .unwrap();
        (shaft, hole)
    }

    /// Endenprüfung (TP 6 Task 8): Das unveränderte Beispiel (Querbohrung, Ebene schräg durch
    /// den Kegelstumpf) geht durch; wird ein Stück künstlich gekürzt, hat es ein offenes Ende
    /// mitten in der Fläche, und die Prüfung meldet eine Lücke mit beiden Flächenarten.
    #[test]
    fn a_cut_curve_with_an_open_end_is_reported() {
        let tol = Tolerance::default();
        let (shaft, hole) = cross_bore();
        let c = frustum();
        let b = slab(DVec3::new(0.0, 0.0, -3.75), -20f64.to_radians());
        for (x, y, want) in [
            (&shaft, &hole, ("Zylinder", "Zylinder")),
            (&c, &b, ("Kegel", "Ebene")),
        ] {
            let mut g = gather(x, y, &tol, None).unwrap();
            assert_eq!(g.check(), Ok(()));
            let w = g
                .imprinted
                .work_a
                .iter_mut()
                .find(|w| !w.sections.is_empty())
                .expect("face with a cut piece");
            let cut = w.sections[0].sub(0.0, 0.6);
            w.sections[0] = cut;
            let Err(BooleanError::IntersectionGap { a, b }) = g.check() else {
                panic!("no gap reported: {:?}", g.check())
            };
            assert_eq!((a, b), want);
        }
    }

    /// Endenprüfung der Stücke eines Paars allein: je Fläche des Paars ihre Stücke gegen die
    /// Haltepunkte aus [`pair_sections`] mit den Haltepunkt-Kandidaten `hits`.
    fn pair_ends(
        fa: &Prepared,
        fb: &Prepared,
        m: &Meeting,
        hits: &[DVec3],
    ) -> Result<(), BooleanError> {
        let Meeting::Curves { ptol, .. } = m else {
            panic!("no cut curves")
        };
        let out = pair_sections(fa, fb, m, hits);
        assert!(
            !out.to_a.is_empty() && !out.to_b.is_empty(),
            "no cut pieces"
        );
        let pairs = [PairEnds {
            names: (
                surface_name(&fa.geom.surface),
                surface_name(&fb.geom.surface),
            ),
            tol: ptol.linear,
            stops: out.stops,
        }];
        for (g, sections) in [(&fa.geom, out.to_a), (&fb.geom, out.to_b)] {
            let org = vec![(0, ptol.linear); sections.len()];
            let w = FaceWork {
                geom: g.clone(),
                sections,
                bbox: (DVec3::ZERO, DVec3::ZERO),
            };
            face_ends(&w, &org, &pairs)?;
        }
        Ok(())
    }

    /// Ein Freiformast endet auf dem Rand der Partnerfläche, und der Kantentreffer dort liegt
    /// weiter als `ptol` vom Astende entfernt (streifender Austritt, Schlussprüfung Important 1).
    /// Nachgestellt auf dem alten Weg (Ebene `x = 3` gegen den Kegelstumpf über den numerischen
    /// Schnittrechner): Der Hyperbelast wird am Treffer auf dem Randkreis des Kegels beschnitten,
    /// der Treffer selbst um `3 · ptol` ins Innere der Kegelfläche verschoben. Das Splitterstück
    /// zwischen Astende und Treffer landet auf der Ebene; sein Ende liegt dort im Inneren, aber auf
    /// dem Rand der Partnerfläche und ist damit kein offenes Ende. Ein Astende im Inneren beider
    /// Flächen bleibt eine Lücke.
    #[test]
    fn a_freeform_branch_ending_on_the_partner_rim_is_no_gap() {
        let tol = Tolerance::default();
        let c = frustum();
        let b = {
            let q = k().make_box(DVec3::new(11.0, 16.0, 4.0)).unwrap();
            k().transform(&q, &DMat4::from_translation(DVec3::new(-8.0, -8.0, -1.0)))
                .unwrap()
        };
        let _alt = legacy_paths_for_tests();
        let (pc, pb) = (prepare(&c, &tol).unwrap(), prepare(&b, &tol).unwrap());
        let mut branches = 0;
        for fa in &pc {
            for fb in &pb {
                if !candidate(fa, fb, &tol) {
                    continue;
                }
                let Some(Meeting::Curves {
                    cs,
                    freeform: true,
                    ptol,
                    ..
                }) = meeting(fa, fb, &tol).unwrap()
                else {
                    continue;
                };
                let hits = pair_hits(fa, fb, &tol, None);
                for c in &cs {
                    let Curve::Nurbs(n) = c else { continue };
                    if c.period().is_some() {
                        continue;
                    }
                    let (ts, nh) =
                        breakpoints_counted(c, &hits, &[&fa.geom.surface, &fb.geom.surface], &ptol);
                    let mut ts = ts[..nh].to_vec();
                    ts.sort_by(|x, y| x.total_cmp(y));
                    // Erster Treffer auf dem Rand des Kegels (nicht dem der Ebene) und der nächste
                    // dahinter: Dazwischen liegt der Ast in beiden Flächen.
                    let rim = |t: f64| {
                        let p = c.point(t);
                        on_rim(&fa.geom, p, ptol.linear) && !on_rim(&fb.geom, p, ptol.linear)
                    };
                    let Some(i) = ts.iter().position(|&t| rim(t)) else {
                        continue;
                    };
                    let (t0, t1) = (ts[i], ts[i + 1]);
                    let (_, u1) = n.domain();
                    let from = |u: f64| Curve::Nurbs(Arc::new(n.sub_curve(u, u1).unwrap()));
                    // Treffer um 3·ptol längs der Kurve nach innen versetzt.
                    let p0 = c.point(t0);
                    let mut t = t0;
                    while c.point(t).distance(p0) < 3.0 * ptol.linear {
                        t += (t1 - t0) * 1e-6;
                    }
                    let mut moved: Vec<DVec3> = ts.iter().map(|&t| c.point(t)).collect();
                    moved[i] = c.point(t);
                    branches += 1;
                    let m = Meeting::Curves {
                        cs: vec![from(t0)],
                        freeform: true,
                        ptol,
                        crossings: vec![],
                    };
                    assert_eq!(pair_ends(fa, fb, &m, &moved), Ok(()));
                    // Derselbe Ast, mitten zwischen den beiden Treffern beschnitten: Das Astende
                    // liegt im Inneren beider Flächen und wird gemeldet.
                    let m = Meeting::Curves {
                        cs: vec![from(0.5 * (t0 + t1))],
                        freeform: true,
                        ptol,
                        crossings: vec![],
                    };
                    assert!(
                        matches!(
                            pair_ends(fa, fb, &m, &moved[i + 1..]),
                            Err(BooleanError::IntersectionGap { .. })
                        ),
                        "inner branch end not reported"
                    );
                }
            }
        }
        assert!(branches > 0, "no open freeform branch");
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

    /// Task 4 (Spec Abschnitt 3, benannter Fehler): Kegel–Kegel mit beiden Spitzen auf dem
    /// eigenen Ast der jeweils anderen Fläche, nicht koaxial (`parameter_side` = `None`). Ohne
    /// Spitze auf der anderen Fläche bleibt die allgemeine Meldung. Der C15-Weg scheitert an
    /// diesem Paar schon vorher mit eigener Meldung (Berührung), darum wird die Auswahl direkt
    /// geprüft.
    #[test]
    fn unsupported_names_the_cone_apex() {
        let tol = Tolerance::default();
        let up = Surface::Cone {
            frame: Frame::WORLD,
            radius: 0.0,
            slope: 1.0,
        };
        let side = |origin: DVec3| Surface::Cone {
            frame: Frame {
                origin,
                x: DVec3::Z,
                y: DVec3::Y,
                z: -DVec3::X,
            },
            radius: 0.0,
            slope: 1.0,
        };
        let apex = side(DVec3::new(5.0, 0.0, 5.0));
        let cone = surface_label(surface_name(&up));
        let want = tr!("kernel-boolean-cone-apex", a = cone.clone(), b = cone);
        for (a, b) in [(&up, &apex), (&apex, &up)] {
            match unsupported_for(a, b, &tol) {
                BooleanError::Unsupported(msg) => assert_eq!(msg, want),
                e => panic!("expected the cone apex message, got {e:?}"),
            }
        }
        let apart = side(DVec3::new(7.0, 0.0, 5.0));
        assert!(matches!(
            unsupported_for(&up, &apart, &tol),
            BooleanError::UnsupportedIntersection { .. }
        ));
    }
}
