//! Endabschlüsse der Rundungsflächen und Umbau der Nachbarflächen (Spec §4.1, §4.5, R6): Die
//! Nachbarflächen werden bis zu den Berührkurven gekürzt, Abschlussflächen bekommen die
//! Abschlusskurve als neue Kante, alle Flächen gehen als `Piece` in `sew`; danach prüft
//! `validate_with` das Ergebnis.

use super::analytic::{EdgeGeom, VolumeModel};
use super::chain::{CHAIN_ANGLE, leaving_direction};
use super::error::BlendError;
use super::seam::{LoopSeg, NewLoop, RailPart, cut_passing_seams, replace_rails, split_contact};
use super::topo::role_label;
use super::topo::{NEAR_TANGENT_ANGLE, face_name, outward_normal, vertex_edges, vertex_faces};
use super::vanish::{replace_rims, vanishing_faces};
use crate::boolean::{
    Containment, CurveSurface, FaceGeom, Piece, Seg, SurfaceIntersection, curve_surface_roots,
    face_geom, intersect_surfaces, loop_points, oriented_area, pipeline_tol, point_in_face,
    points_to_uv, reverse_loop, seg_intersections, sew,
};
use crate::geometry::{Curve, Surface, UvRect, curve_is_freeform};
use crate::ids::Id;
use crate::lumps::region_is_void;
use crate::topology::{Edge, Face, FaceTag, Shell, Solid, Vertex, shell_skins};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, PI, Tolerance};
use std::collections::{BTreeMap, HashMap};

/// Vielfaches der (ggf. erweiterten) Längentoleranz, bis zu dem ein Punkt auf einer Kurve liegt
/// oder zwei Punkte zusammenfallen (Abschlusskurven, gekürzte Nachbarkanten, Ecken). Die
/// analytischen Schnitte sind auf etwa 1e-12 genau; der Faktor lässt Spielraum für Newton.
pub const ON_CURVE_FACTOR: f64 = 10.0;
/// Suchfenster für den Schnitt einer Berührkurve mit der Abschlussfläche, in Vielfachen der
/// Reichweite (größter Abstand Kante–Berührpunkt). Schräge Abschlussflächen verschieben den
/// Schnitt höchstens um die Reichweite mal den Kotangens des Schnittwinkels.
pub const END_SEARCH_FACTOR: f64 = 4.0;
/// Kleinster Anteil, den eine gekürzte Nachbarkante von ihrer alten Länge behalten muss; darunter
/// (oder bei Umkehr) ist die Rundung zu groß für diese Fläche. Gleiche Schranke für die
/// Berührkurven zwischen den beiden Abschlüssen (relativ zum Kantenbereich).
const MIN_TRIMMED_FRACTION: f64 = 1e-6;
/// Stützpunkte je Stück beim Bestimmen des Parameterbereichs neuer Flächen (dichter als
/// `loop_points`, damit Bögen den Bereich nicht unterschätzen).
const PATCH_SAMPLES_PER_SEG: usize = 64;
/// Sinus des größten Winkels zwischen Normale der Abschlussebene und Kante, bei dem eine
/// Hautfläche noch als senkrecht abgeschlossen gilt (Ebenen aus Skizzen sind auf 1e-12 genau).
const PERPENDICULAR_SIN: f64 = 1e-9;
/// Stützstellen, an denen der Endquerschnitt einer Hautfläche in der Abschlussebene liegen muss.
const CAP_PROBES: usize = 16;
/// Größte Weite einer tangentialen Berührung am gemeinsamen Ende zweier Stücke, in Schweißweiten.
const CONTACT_REACH: f64 = 100.0;
/// Prüfstellen je Berührung.
const CONTACT_STEPS: usize = 8;

/// Woran ein Stück eines Abschlusses liegt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapOn {
    /// Fläche des Körpers; das Stück wird ihre neue Kante.
    Face(Id<Face>),
    /// Rundungsfläche dieser Nummer (Gehrung zweier Rundungen).
    Blend(usize),
    /// Eigener Querschnitt: Naht, glatter Übergang oder Rand eines Eckstücks.
    Own,
}

/// Ein Stück eines Abschlusses.
#[derive(Clone, Debug)]
pub struct CapPiece {
    pub on: CapOn,
    pub curve: Seg,
}

/// Neue Kante von der alten Ecke zum Ende einer Berührkurve, wo diese auf keiner vorhandenen
/// Kante endet (K3).
#[derive(Clone, Debug)]
pub struct CapLink {
    /// Von der Ecke zum Berührpunkt; bei einer Gehrung (K4) vom neuen Ende der dritten Kante.
    pub seg: Seg,
    /// Liegt sie auch auf der Nachbarfläche der Rundung? Sonst trennt sie die Abschlussfläche von
    /// deren Nachbarn, und die Kante gibt es dort schon.
    pub on_side: bool,
}

/// Abschluss einer Rundungsfläche an einem Ende.
#[derive(Clone, Debug)]
pub struct EndCut {
    /// Parameter der Berührkurven A und B am Abschluss.
    pub sa: f64,
    pub sb: f64,
    /// Abschlusskurve auf der Rundungsfläche, von A nach B: ein oder mehrere aneinander
    /// anschließende Stücke.
    pub pieces: Vec<CapPiece>,
    /// Ecke, an der die Kante endete, wenn Stücke auf Flächen des Körpers liegen ([`CapOn::Face`]).
    pub at: Option<Id<Vertex>>,
    /// Neue Kanten an den Enden der Berührkurven A und B.
    pub links: [Option<CapLink>; 2],
    /// Läuft die Abschlussfläche von der Seite A her in die Ecke? Nötig nur mit `links`; sonst
    /// zeigen es die Kanten an der Ecke.
    pub a_incoming: Option<bool>,
}

impl EndCut {
    /// Abschluss aus einem einzigen Stück.
    pub fn single(sa: f64, sb: f64, on: CapOn, curve: Seg, at: Option<Id<Vertex>>) -> EndCut {
        EndCut {
            sa,
            sb,
            pieces: vec![CapPiece { on, curve }],
            at,
            links: [None, None],
            a_incoming: None,
        }
    }

    /// Die Kurvenstücke von A nach B.
    pub fn segs(&self) -> impl DoubleEndedIterator<Item = &Seg> {
        self.pieces.iter().map(|p| &p.curve)
    }

    /// Neue Kante auf der Nachbarfläche A bzw. B, von der Ecke zum Ende der Berührkurve.
    pub(super) fn side_link(&self, on_a: bool) -> Option<&Seg> {
        let link = self.links[usize::from(!on_a)].as_ref()?;
        link.on_side.then_some(&link.seg)
    }

    /// Liegt kein Stück auf einer Fläche des Körpers (Naht, glatter Übergang, Gehrung, Ecke)?
    fn is_free(&self) -> bool {
        !self.pieces.iter().any(|p| matches!(p.on, CapOn::Face(_)))
    }

    /// Hüllquader aller Stücke (`None` ohne sicheren Quader).
    fn bounds(&self) -> Option<Aabb> {
        self.segs()
            .map(seg_box)
            .reduce(|a, b| Some((a?.0.min(b?.0), a?.1.max(b?.1))))?
    }
}

/// Rand einer Rundungsfläche: Berührkurve A, Abschluss am Ende, Berührkurve B zurück, Abschluss
/// am Anfang zurück. Die Berührkurven sind an den Stellen `cuts` geteilt (Fläche A?, Parameter),
/// wie in den Nachbarflächen.
fn blend_outline(g: &EdgeGeom, start: &EndCut, end: &EndCut, cuts: &[(bool, f64)]) -> Vec<Seg> {
    let on = |a: bool| -> Vec<f64> {
        cuts.iter()
            .filter(|(side, _)| *side == a)
            .map(|(_, s)| *s)
            .collect()
    };
    let mut segs = split_contact(&g.contact_a, start.sa, end.sa, &on(true));
    segs.extend(end.segs().cloned());
    segs.extend(split_contact(&g.contact_b, end.sb, start.sb, &on(false)));
    segs.extend(start.segs().rev().map(Seg::reversed));
    segs
}

/// Abschlüsse aller Kanten (Reihenfolge wie die Kanten) und Eckstücke.
#[derive(Clone, Debug, Default)]
pub struct EndPlan {
    pub starts: Vec<EndCut>,
    pub ends: Vec<EndCut>,
    pub corners: Vec<Piece>,
    /// Geschätzte Volumenänderung der Eckstücke (mm³, negativ = Material weg).
    pub corner_volume: f64,
    /// Summe der Beträge der Eckstück-Schätzungen (mm³, für [`super::Blended::volume_scale`]).
    pub corner_scale: f64,
}

/// Längentoleranz des Umbaus: mit Freiformflächen, Freiformkanten oder Hautflächen die weitere
/// Knotentoleranz (`pipeline_tol`), sonst unverändert.
pub fn blend_tol(solid: &Solid, geoms: &[EdgeGeom], tol: &Tolerance) -> Tolerance {
    let freeform = geoms.iter().any(|g| !g.analytic)
        || solid
            .faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        || solid.edges.iter().any(|(_, e)| curve_is_freeform(&e.curve));
    pipeline_tol(tol, freeform)
}

/// Parameter des Kurvenpunkts zu `p`; bei periodischen Kurven der Wert, der `near` am nächsten
/// liegt.
pub fn param_near(curve: &Curve, p: DVec3, near: f64) -> f64 {
    let t = curve.project(p);
    match curve.period() {
        Some(per) => t + per * ((near - t) / per).round(),
        None => t,
    }
}

/// Liegt `p` beim Parameter `t` auf der Kurve? NaN gilt als „nicht“.
fn on_curve(curve: &Curve, t: f64, p: DVec3, tol: &Tolerance) -> bool {
    curve.point(t).distance(p) <= ON_CURVE_FACTOR * tol.linear
}

/// Flächen an der Ecke `v`; genau drei werden unterstützt (Abschlüsse, glatte Übergänge, Ecken).
pub(crate) fn three_faces(solid: &Solid, v: Id<Vertex>) -> Result<Vec<Id<Face>>, BlendError> {
    let faces = vertex_faces(solid, v);
    if faces.len() != 3 {
        return Err(BlendError::Corner(tr!(
            "kernel-blend-corner-face-count",
            n = faces.len()
        )));
    }
    Ok(faces)
}

/// Parameterbreite, die auf der Kurve bei `s` etwa der Länge `len` entspricht.
fn param_window(curve: &Curve, s: f64, len: f64) -> f64 {
    match curve {
        Curve::Line { .. } => len,
        Curve::Circle { radius, .. } => (len / radius).min(PI),
        _ => {
            let speed = curve.tangent(s).length();
            if speed > 0.0 { len / speed } else { len }
        }
    }
}

/// Schnitt der Kurve mit der Fläche, der `s_ref` am nächsten liegt. Liegen zwei verschiedene
/// Schnitte gleich weit (innerhalb `ON_CURVE_FACTOR · tol.linear`) vom Kurvenpunkt bei `s_ref`
/// entfernt (etwa symmetrisch um die Ecke, wenn die Abschlussfläche eine Kantenfläche glatt
/// fortsetzt), ist die Wahl nicht eindeutig: `None` statt eines Zufallstreffers.
pub(super) fn end_param(
    curve: &Curve,
    s_ref: f64,
    len: f64,
    surface: &Surface,
    tol: &Tolerance,
) -> Option<f64> {
    let w = param_window(curve, s_ref, len);
    let CurveSurface::Roots(rs) = curve_surface_roots(curve, s_ref - w, s_ref + w, surface, tol)
    else {
        return None;
    };
    let mut ts: Vec<f64> = rs.iter().map(|r| r.t).filter(|t| t.is_finite()).collect();
    ts.sort_by(|x, y| (x - s_ref).abs().total_cmp(&(y - s_ref).abs()));
    let best = *ts.first()?;
    let weld = ON_CURVE_FACTOR * tol.linear;
    let reference = curve.point(s_ref);
    let gap = |t: f64| curve.point(t).distance(reference);
    let ambiguous = ts.iter().skip(1).any(|&t| {
        (gap(t) - gap(best)).abs() <= weld && curve.point(t).distance(curve.point(best)) > weld
    });
    (!ambiguous).then_some(best)
}

/// Setzt die dritte Fläche `c` an der Ecke `vp` eine der Kantenflächen glatt fort (Normalen
/// fast parallel, wie `NEAR_TANGENT_ANGLE`)? Dann schneidet die Berührkurve diese Fläche
/// symmetrisch um die Ecke (oder gar nicht); ein Abschluss dort wäre geraten. Benannte Ablehnung;
/// weiter geht es dort nur als glatter Übergang, wenn die anschließende Kante mitgerundet wird
/// (Tangentenkette oder ausdrücklich gewählt, `smooth_pair`).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn check_transversal_end(
    solid: &Solid,
    g: &EdgeGeom,
    c: Id<Face>,
    vp: DVec3,
) -> Result<(), BlendError> {
    let nc = outward_normal(&solid.faces[c], vp);
    for side in [g.sides.a.face, g.sides.b.face] {
        let ns = outward_normal(&solid.faces[side], vp);
        // NaN (Normale nicht bestimmbar) zählt wie „glatt“.
        if !(nc.cross(ns).length() >= NEAR_TANGENT_ANGLE.sin()) {
            return Err(BlendError::Unsupported(tr!(
                "kernel-blend-face-continues-smooth",
                a = role_label(&face_name(solid, c)),
                b = role_label(&face_name(solid, side))
            )));
        }
    }
    Ok(())
}

/// Stück einer Schnittkurve von `qa` nach `qb`; bei geschlossenen Kurven der Bogen, dessen
/// Mitte näher an `near` (der alten Ecke) liegt.
pub(super) fn pick_arc(
    cs: &[Curve],
    qa: DVec3,
    qb: DVec3,
    near: DVec3,
    tol: &Tolerance,
) -> Option<Seg> {
    for c in cs {
        let ta = param_near(c, qa, 0.0);
        let tb = param_near(c, qb, ta);
        if !(on_curve(c, ta, qa, tol) && on_curve(c, tb, qb, tol)) {
            continue;
        }
        return Some(match c.period() {
            None => Seg::new(c.clone(), ta, tb),
            Some(per) => {
                let alt = if tb > ta { tb - per } else { tb + per };
                let gap = |t1: f64| Seg::new(c.clone(), ta, t1).at(0.5).distance(near);
                if gap(tb) <= gap(alt) {
                    Seg::new(c.clone(), ta, tb)
                } else {
                    Seg::new(c.clone(), ta, alt)
                }
            }
        });
    }
    None
}

/// Abschluss an einer Naht (geschlossene Kante): an beiden Enden derselbe Querschnitt.
pub fn seam_cut(g: &EdgeGeom, at_end: bool) -> EndCut {
    let s = if at_end { g.range.1 } else { g.range.0 };
    EndCut::single(s, s, CapOn::Own, g.section_start.clone(), None)
}

/// Schnitt der Rundung `g` an ihrem Anfang bzw. Ende mit `surface`: Parameter der
/// Berührkurven und Abschlusskurve von A nach B (der Bogen näher an `near`).
pub fn cut_with(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    near: DVec3,
    tol: &Tolerance,
) -> Option<(f64, f64, Seg)> {
    cut_within(g, at_end, surface, near, 0.0, tol)
}

/// Wie [`cut_with`], das Suchfenster auf den Berührkurven ist aber um `extra` länger. Für
/// Kugelecken an spitzen Ecken: Die Abschlussebene durch den Kugelmittelpunkt liegt dort bis
/// zum Abstand Ecke–Mittelpunkt von der Ecke entfernt, weiter als `END_SEARCH_FACTOR · reach`.
pub fn cut_within(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    near: DVec3,
    extra: f64,
    tol: &Tolerance,
) -> Option<(f64, f64, Seg)> {
    let s_ref = if at_end { g.range.1 } else { g.range.0 };
    let len = END_SEARCH_FACTOR * (g.reach + tol.linear) + extra;
    let sa = end_param(&g.contact_a, s_ref, len, surface, tol)?;
    let sb = end_param(&g.contact_b, s_ref, len, surface, tol)?;
    let (qa, qb) = (g.contact_a.point(sa), g.contact_b.point(sb));
    let SurfaceIntersection::Curves(cs) = intersect_surfaces(&g.surface, surface, tol) else {
        return None;
    };
    let curve = pick_arc(&cs, qa, qb, near, tol)?;
    // Schutz gegen entartete Schnitte (etwa sehr steile Kegel): alles endlich, Kurve nicht leer.
    let finite = sa.is_finite()
        && sb.is_finite()
        && curve.t0.is_finite()
        && curve.t1.is_finite()
        && curve.start().is_finite()
        && curve.end().is_finite();
    (finite && curve.start().distance(curve.end()) > tol.linear).then_some((sa, sb, curve))
}

/// Abschluss an der dritten Fläche der Ecke (Spec §4.1 „Enden“). An der Ecke müssen genau drei
/// Flächen zusammentreffen.
pub fn cap_cut(
    solid: &Solid,
    g: &EdgeGeom,
    at_end: bool,
    tol: &Tolerance,
) -> Result<EndCut, BlendError> {
    let v = g
        .rail
        .tip_vertex(solid, at_end)
        .ok_or(BlendError::EdgeNotFound)?;
    let faces = match three_faces(solid, v) {
        Ok(faces) => faces,
        Err(e) => return super::cap::cap_chain(solid, g, at_end, v, tol)?.ok_or(e),
    };
    let others: Vec<Id<Face>> = faces
        .iter()
        .copied()
        .filter(|f| *f != g.sides.a.face && *f != g.sides.b.face)
        .collect();
    if others.len() != 1 {
        return Err(BlendError::Corner(tr!(
            "kernel-blend-edge-not-two-of-three"
        )));
    }
    let c = others[0];
    let vp = solid.vertices[v].point;
    if !g.analytic {
        return skin_cap(solid, g, at_end, c, v, tol);
    }
    check_transversal_end(solid, g, c, vp)?;
    let (sa, sb, curve) = super::cap::cut_any(g, at_end, &solid.faces[c].surface, vp, tol)
        .ok_or_else(|| {
            BlendError::Unsupported(tr!(
                "kernel-blend-cannot-end-on-face",
                face = role_label(&face_name(solid, c))
            ))
        })?;
    Ok(EndCut::single(sa, sb, CapOn::Face(c), curve, Some(v)))
}

/// Abschluss einer Hautfläche (Task 14, P5) an der dritten Fläche `c` der Ecke `v`: nur an einer
/// Ebene senkrecht zur Kante durch die Ecke, und nur wenn der exakte Endquerschnitt in ihr liegt;
/// sonst [`oblique_end`](super::march::oblique_end).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn skin_cap(
    solid: &Solid,
    g: &EdgeGeom,
    at_end: bool,
    c: Id<Face>,
    v: Id<Vertex>,
    tol: &Tolerance,
) -> Result<EndCut, BlendError> {
    let vp = solid.vertices[v].point;
    let d = leaving_direction(solid, g.rail.tip_edge(at_end), v);
    let oblique = || BlendError::Unsupported(super::march::oblique_end());
    if g.free_ends {
        check_transversal_end(solid, g, c, vp)?;
        let (sa, sb, curve) =
            super::cap::cut_skin(g, at_end, &solid.faces[c].surface, tol).ok_or_else(oblique)?;
        return Ok(EndCut::single(sa, sb, CapOn::Face(c), curve, Some(v)));
    }
    let Surface::Plane { frame } = &solid.faces[c].surface else {
        return Err(oblique());
    };
    // NaN (Richtung nicht bestimmbar) gilt als schräg.
    if !(frame.z.cross(d).length() <= PERPENDICULAR_SIN
        && frame.z.dot(vp - frame.origin).abs() <= tol.linear)
    {
        return Err(oblique());
    }
    let (s, curve) = end_section(g, at_end);
    let weld = ON_CURVE_FACTOR * blend_tol(solid, std::slice::from_ref(g), tol).linear;
    let in_plane = (0..=CAP_PROBES).all(|k| {
        let p = curve.at(k as f64 / CAP_PROBES as f64);
        frame.z.dot(p - frame.origin).abs() <= weld
    });
    if !in_plane {
        return Err(oblique());
    }
    Ok(EndCut::single(s, s, CapOn::Face(c), curve.clone(), Some(v)))
}

/// Parameter der Berührkurven und Querschnitt am Anfang bzw. Ende der Kante.
fn end_section(g: &EdgeGeom, at_end: bool) -> (f64, &Seg) {
    if at_end {
        (g.range.1, &g.section_end)
    } else {
        (g.range.0, &g.section_start)
    }
}

/// Querschnitt als Abschluss am Anfang bzw. Ende (glatter Übergang, Task 9).
pub(crate) fn section_cut(g: &EdgeGeom, at_end: bool) -> EndCut {
    let (s, curve) = end_section(g, at_end);
    EndCut::single(s, s, CapOn::Own, curve.clone(), None)
}

/// Fallen zwei Abschlusskurven zusammen (Enden in beliebiger Reihenfolge, Mitte)? NaN gilt als
/// „nicht“.
pub(crate) fn same_cut(x: &Seg, y: &Seg, weld: f64) -> bool {
    let (a, b, c, d) = (x.start(), x.end(), y.start(), y.end());
    ((a.distance(c) <= weld && b.distance(d) <= weld)
        || (a.distance(d) <= weld && b.distance(c) <= weld))
        && x.at(0.5).distance(y.at(0.5)) <= weld
}

/// Glatter Übergang einer analytischen Rundung oder Fase in die nächste an einer geraden Grenze,
/// die schräg zur Kante steht (gekippte Eckrundung einer Verjüngung).
pub(super) struct Join {
    /// Querschnittsebene, in der beide enden.
    pub plane: Surface,
    /// Nachbarfläche der analytischen Rundung hinter der Grenze.
    pub next: Id<Face>,
    /// Punkt auf der Grenze und die Richtung quer zu ihr, zu `next` hin.
    pub at: DVec3,
    pub toward: DVec3,
    /// Hat die nächste Rundung dort ihre Seite A?
    pub on_a: bool,
    /// Die Grenze.
    third: Id<Edge>,
    /// Liegt der Berührpunkt in `plane` noch auf `next`, noch vor der Grenze? Dann läuft die
    /// nächste Fase dort noch ein Stück auf dieser Fläche.
    early: bool,
}

/// Der Übergang der Rundung `g` in `next` an der Ecke `v`.
///
/// Eine Rundung geht dort über, wo ihre Berührkurve die Grenze trifft: Die Kugel liegt dann an
/// beiden Flächen zugleich. Eine Fase misst von der Kante aus. Sie ist nur so lange eben, wie auch
/// die Kante gerade ist, und endet darum spätestens an der Ecke.
pub(super) fn smooth_join(
    solid: &Solid,
    (g, at_end): (&EdgeGeom, bool),
    next: &EdgeGeom,
    v: Id<Vertex>,
    tol: &Tolerance,
) -> Option<Join> {
    let beside = [next.sides.a.face, next.sides.b.face];
    let (face, common, contact) = match (
        beside.contains(&g.sides.a.face),
        beside.contains(&g.sides.b.face),
    ) {
        (true, false) => (g.sides.b.face, g.sides.a.face, &g.contact_b),
        (false, true) => (g.sides.a.face, g.sides.b.face, &g.contact_a),
        _ => return None,
    };
    let on_a = next.sides.b.face == common;
    let edges: Vec<Id<Edge>> = vertex_edges(solid, v)
        .into_iter()
        .filter(|&e| {
            ![false, true]
                .iter()
                .any(|&t| e == g.rail.tip_edge(t) || e == next.rail.tip_edge(t))
        })
        .collect();
    let &[third] = edges.as_slice() else {
        return None;
    };
    let border = &solid.edges[third];
    let t = if border.start == v {
        border.t0
    } else {
        border.t1
    };
    let s_ref = if at_end { g.range.1 } else { g.range.0 };
    let weld = ON_CURVE_FACTOR * tol.linear;
    let (s, _) = super::corner::meet(contact, s_ref, &border.curve, t, weld)?;
    let normal = contact.tangent(s).try_normalize()?;
    let vp = solid.vertices[v].point;
    let inward = leaving_direction(solid, g.rail.tip_edge(at_end), v);
    let chamfer = matches!(g.surface, Surface::Plane { .. } | Surface::Cone { .. });
    let early = chamfer && (contact.point(s) - vp).dot(inward) < 0.0;
    let origin = if early { vp } else { contact.point(s) };
    let (u, w) = solid.faces[face].surface.project(vp);
    let across = solid.faces[face]
        .surface
        .normal(u, w)
        .cross(border.curve.tangent(t));
    let across = across.try_normalize()?;
    Some(Join {
        plane: Surface::Plane {
            frame: Frame::from_origin_normal(origin, normal),
        },
        next: face,
        at: vp,
        toward: if across.dot(inward) < 0.0 {
            -across
        } else {
            across
        },
        on_a,
        third,
        early,
    })
}

/// Beide Rundungen enden an der Ebene ihres [`Join`]. `None`, wenn keine der beiden dafür über das
/// Kantenende hinausreicht ([`EdgeGeom::free_ends`]).
fn leaning_pair(
    solid: &Solid,
    x: (&EdgeGeom, bool),
    y: (&EdgeGeom, bool),
    v: Id<Vertex>,
    weld: f64,
    tol: &Tolerance,
) -> Option<(EndCut, EndCut)> {
    let swapped = x.0.free_ends;
    let (exact, skin) = if swapped { (y, x) } else { (x, y) };
    if !(exact.0.analytic && skin.0.free_ends) {
        return None;
    }
    let join = smooth_join(solid, exact, skin.0, v, tol)?;
    let vp = solid.vertices[v].point;
    let (ea, eb, c) = cut_with(exact.0, exact.1, &join.plane, vp, tol)?;
    let (sa, sb, d) = super::cap::cut_skin(skin.0, skin.1, &join.plane, tol)?;
    if !same_cut(&c, &d, weld) {
        return None;
    }
    let mut first = EndCut::single(ea, eb, CapOn::Own, c, None);
    let mut second = EndCut::single(sa, sb, CapOn::Own, d, None);
    if join.early {
        // Die Fase läuft noch ein Stück auf der Nachbarfläche der ersten bis zur Grenze. Wie bei
        // einer Gehrung ist es dort eine neue Kante, und die Grenze wird bis zu ihr gekürzt.
        let (contact, s) = if join.on_a {
            (&skin.0.contact_a, sa)
        } else {
            (&skin.0.contact_b, sb)
        };
        let border = &solid.edges[join.third];
        let t = if border.start == v {
            border.t0
        } else {
            border.t1
        };
        let (stop, _) = super::corner::meet(contact, s, &border.curve, t, weld)?;
        let rest = Seg::new(contact.clone(), stop, s);
        if rest.length() <= weld {
            return None;
        }
        let link = Some(CapLink {
            seg: rest.clone(),
            on_side: true,
        });
        first.links[usize::from(exact.0.sides.b.face == join.next)] = link;
        let on = CapOn::Face(join.next);
        if join.on_a {
            second.sa = stop;
            second.pieces.insert(0, CapPiece { on, curve: rest });
        } else {
            second.sb = stop;
            let curve = rest.reversed();
            second.pieces.push(CapPiece { on, curve });
        }
    }
    Some(if swapped {
        (second, first)
    } else {
        (first, second)
    })
}

/// Glatter Übergang an `v` zwischen den Enden `(i, ei)` und `(j, ej)`: beide Rundungsflächen
/// enden an ihrem Querschnitt, der derselbe sein muss. `None`, wenn die Kanten dort nicht glatt
/// anschließen (Richtungen nicht innerhalb `CHAIN_ANGLE` entgegengesetzt).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(super) fn smooth_pair(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    (i, ei): (usize, bool),
    (j, ej): (usize, bool),
    tol: &Tolerance,
) -> Result<Option<(EndCut, EndCut)>, BlendError> {
    let (gi, gj) = (&geoms[i], &geoms[j]);
    let (di, dj) = (
        leaving_direction(solid, gi.rail.tip_edge(ei), v),
        leaving_direction(solid, gj.rail.tip_edge(ej), v),
    );
    // NaN oder Nullrichtung zählt als „nicht glatt“.
    if !(di.dot(dj) <= -CHAIN_ANGLE.cos()) {
        return Ok(None);
    }
    three_faces(solid, v)?;
    if gi.convex != gj.convex {
        return Err(BlendError::Unsupported(tr!("kernel-blend-smooth-switch")));
    }
    let weld = ON_CURVE_FACTOR * blend_tol(solid, geoms, tol).linear;
    if let Some(cuts) = leaning_pair(solid, (gi, ei), (gj, ej), v, weld, tol) {
        return Ok(Some(cuts));
    }
    if !same_cut(end_section(gi, ei).1, end_section(gj, ej).1, weld) {
        return Err(BlendError::Unsupported(tr!(
            "kernel-blend-smooth-no-continue"
        )));
    }
    Ok(Some((section_cut(gi, ei), section_cut(gj, ej))))
}

/// Zwei gerundete Kanten an einer Ecke: glatter Übergang, sonst Gehrung (Task 11).
fn vertex_pair(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    x: (usize, bool),
    y: (usize, bool),
    tol: &Tolerance,
) -> Result<Vec<(usize, bool, EndCut)>, BlendError> {
    if geoms[x.0].analytic
        && geoms[y.0].analytic
        && let Some(cuts) = super::corner::kink_pair(solid, geoms, v, x, y, tol)
    {
        return cuts;
    }
    if let Some((cx, cy)) = smooth_pair(solid, geoms, v, x, y, tol)? {
        return Ok(vec![(x.0, x.1, cx), (y.0, y.1, cy)]);
    }
    if !(geoms[x.0].analytic && geoms[y.0].analytic) {
        return Err(BlendError::Corner(super::march::variable_corner()));
    }
    super::corner::miter_pair(solid, geoms, v, x, y, tol)
}

/// Drei gerundete Kanten an einer Ecke: Kugelstück (Task 11); mehr: benannt abgelehnt.
fn corner_many(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    list: &[(usize, bool)],
    plan: &mut EndPlan,
    tol: &Tolerance,
) -> Result<Vec<(usize, bool, EndCut)>, BlendError> {
    if list.iter().any(|&(i, _)| !geoms[i].analytic) {
        return Err(BlendError::Corner(super::march::variable_corner()));
    }
    let index = plan.corners.len() + 1;
    let (cuts, piece, volume) = super::corner::corner_three(solid, geoms, v, list, index, tol)?;
    plan.corners.push(piece);
    plan.corner_volume += volume;
    plan.corner_scale += volume.abs();
    Ok(cuts)
}

/// Abschlüsse aller Kanten, je Ecke entschieden: geschlossene Kanten an ihrer Naht, eine
/// gerundete Kante an der Ecke → dritte Fläche, zwei → glatter Übergang (oder Ecke), drei → Ecke.
/// Die Ecken werden nach ihrer Id abgearbeitet (deterministisch).
pub fn end_cuts(solid: &Solid, geoms: &[EdgeGeom], tol: &Tolerance) -> Result<EndPlan, BlendError> {
    let n = geoms.len();
    let mut starts: Vec<Option<EndCut>> = vec![None; n];
    let mut ends: Vec<Option<EndCut>> = vec![None; n];
    let mut at: BTreeMap<Id<Vertex>, Vec<(usize, bool)>> = BTreeMap::new();
    for (i, g) in geoms.iter().enumerate() {
        if g.closed {
            starts[i] = Some(seam_cut(g, false));
            ends[i] = Some(seam_cut(g, true));
            continue;
        }
        for end in [false, true] {
            let v = g
                .rail
                .tip_vertex(solid, end)
                .ok_or(BlendError::EdgeNotFound)?;
            at.entry(v).or_default().push((i, end));
        }
    }
    let mut plan = EndPlan::default();
    for (v, list) in at {
        let cuts = match list.as_slice() {
            [(i, end)] => vec![(*i, *end, cap_cut(solid, &geoms[*i], *end, tol)?)],
            [x, y] => vertex_pair(solid, geoms, v, *x, *y, tol)?,
            _ => corner_many(solid, geoms, v, &list, &mut plan, tol)?,
        };
        for (i, end, cut) in cuts {
            if end {
                ends[i] = Some(cut);
            } else {
                starts[i] = Some(cut);
            }
        }
    }
    let missing = || BlendError::ResultInvalid(tr!("kernel-blend-end-missing"));
    plan.starts = starts
        .into_iter()
        .map(|c| c.ok_or_else(missing))
        .collect::<Result<_, _>>()?;
    plan.ends = ends
        .into_iter()
        .map(|c| c.ok_or_else(missing))
        .collect::<Result<_, _>>()?;
    Ok(plan)
}

/// Kürzt das Stück am Ende (`at_end`) bzw. Anfang bis `p`. Liegt `p` nicht auf der Kurve:
/// `Unsupported`; bliebe vom Stück nichts übrig (oder kehrte es sich um): `TooLarge`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn retarget(
    seg: &Seg,
    p: DVec3,
    at_end: bool,
    face: &str,
    tol: &Tolerance,
) -> Result<Seg, BlendError> {
    let old = if at_end { seg.t1 } else { seg.t0 };
    let t = param_near(&seg.curve, p, old);
    if !on_curve(&seg.curve, t, p, tol) {
        return Err(BlendError::Unsupported(tr!(
            "kernel-blend-edge-mismatch",
            face = role_label(face)
        )));
    }
    let (t0, t1) = if at_end { (seg.t0, t) } else { (t, seg.t1) };
    let before = seg.t1 - seg.t0;
    let out = Seg::new(seg.curve.clone(), t0, t1);
    // Auch ein Rest unter der Verschweißweite fiele in `sew` zu einem Punkt zusammen.
    if !((t1 - t0) * before.signum() > MIN_TRIMMED_FRACTION * before.abs()
        && out.length() > ON_CURVE_FACTOR * tol.linear)
    {
        return Err(BlendError::TooLarge {
            face: face.to_string(),
        });
    }
    Ok(out)
}

/// Schließt eine Schleife nach dem Ersetzen: Nachbarn ersetzter Stücke werden bis an deren Enden
/// gekürzt; zwei ersetzte Nachbarn müssen sich schon treffen.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn reconnect(
    segs: &mut [Seg],
    replaced: &[bool],
    face: &str,
    tol: &Tolerance,
) -> Result<(), BlendError> {
    let n = segs.len();
    if n < 2 {
        return Ok(());
    }
    for k in 0..n {
        let prev = (k + n - 1) % n;
        match (replaced[prev], replaced[k]) {
            (false, true) => {
                let p = segs[k].start();
                segs[prev] = retarget(&segs[prev], p, true, face, tol)?;
            }
            (true, false) => {
                let p = segs[prev].end();
                segs[k] = retarget(&segs[k], p, false, face, tol)?;
            }
            (true, true) => {
                // NaN gilt als „treffen sich nicht“.
                let gap = segs[prev].end().distance(segs[k].start());
                if !(gap <= ON_CURVE_FACTOR * tol.linear) {
                    return Err(BlendError::Corner(tr!(
                        "kernel-blend-blends-dont-meet",
                        face = role_label(face)
                    )));
                }
            }
            (false, false) => {}
        }
    }
    Ok(())
}

/// Stück eines Abschlusses auf einer Fläche des Körpers und der ganze Abschluss.
type OnFace<'a> = (&'a EndCut, &'a Seg);

/// Setzt die Abschlusskurve `cap` an der Ecke `vp` in eine Schleife der Abschlussfläche ein und
/// kürzt die beiden Kanten an der Ecke bis zu ihren Enden.
///
/// Periodische Abschlussflächen (Zylinder, Kegel …): Die Ecke wird im Raum gesucht, die Naht der
/// Fläche spielt dafür keine Rolle. Ist aber eine der beiden Kanten an der Ecke selbst die Naht,
/// wird nur diese eine Verwendung gekürzt, die zweite nicht; dann sollte `sew` nicht schließen
/// oder `validate_with` ablehnen (`ResultInvalid`). Dieser Fall ist nicht getestet.
fn insert_cap(
    loops: &mut [Vec<Seg>],
    vp: DVec3,
    (cut, cap): OnFace,
    gone: &[[DVec3; 2]],
    face: &str,
    tol: &Tolerance,
) -> Result<(), BlendError> {
    let weld = ON_CURVE_FACTOR * tol.linear;
    let on = |s: &Seg, p: DVec3, at_end: bool| {
        let t = param_near(&s.curve, p, if at_end { s.t1 } else { s.t0 });
        on_curve(&s.curve, t, p, tol)
    };
    for lp in loops.iter_mut() {
        let n = lp.len();
        for j in 0..n {
            let k = (j + 1) % n;
            if lp[j].end().distance(vp) > weld || lp[k].start().distance(vp) > weld {
                continue;
            }
            if let Some(a_incoming) = cut.a_incoming {
                let [link_a, link_b] = &cut.links;
                let forward = |l: &Option<CapLink>| l.as_ref().map(|l| l.seg.clone());
                let (first, middle, last) = if a_incoming {
                    (forward(link_a), cap.clone(), forward(link_b))
                } else {
                    (forward(link_b), cap.reversed(), forward(link_a))
                };
                if first.is_none() {
                    lp[j] = retarget(&lp[j], middle.start(), true, face, tol)?;
                }
                if last.is_none() {
                    lp[k] = retarget(&lp[k], middle.end(), false, face, tol)?;
                }
                let new = first
                    .into_iter()
                    .chain([middle])
                    .chain(last.map(|l| l.reversed()));
                lp.splice(j + 1..j + 1, new);
                return Ok(());
            }
            let oriented = if on(&lp[j], cap.start(), true) && on(&lp[k], cap.end(), false) {
                cap.clone()
            } else if on(&lp[j], cap.end(), true) && on(&lp[k], cap.start(), false) {
                cap.reversed()
            } else {
                return Err(BlendError::Unsupported(tr!(
                    "kernel-blend-cap-mismatch",
                    face = role_label(face)
                )));
            };
            // Kante einer wegfallenden Fläche: Der Abschluss reicht bis zu ihrem anderen Ende.
            let near = |p: DVec3, q: DVec3| p.distance(q) <= weld;
            let lost = |s: &Seg, far: DVec3, cap_end: DVec3| {
                near(far, cap_end)
                    && gone.iter().any(|&[a, b]| {
                        (near(a, s.start()) && near(b, s.end()))
                            || (near(b, s.start()) && near(a, s.end()))
                    })
            };
            let lost_j = lost(&lp[j], lp[j].start(), oriented.start());
            let lost_k = lost(&lp[k], lp[k].end(), oriented.end());
            if !lost_j {
                lp[j] = retarget(&lp[j], oriented.start(), true, face, tol)?;
            }
            if !lost_k {
                lp[k] = retarget(&lp[k], oriented.end(), false, face, tol)?;
            }
            // Erst einsetzen, dann die entfallenen Nachbarn herausnehmen.
            let before = std::mem::take(lp);
            for (i, s) in before.into_iter().enumerate() {
                if !(i == j && lost_j || i == k && lost_k) {
                    lp.push(s);
                }
                if i == j {
                    lp.push(oriented.clone());
                }
            }
            return Ok(());
        }
    }
    Err(BlendError::ResultInvalid(tr!(
        "kernel-blend-corner-not-found",
        face = role_label(face)
    )))
}

/// Dreht eine Schleife so, dass sie Außenkontur der Fläche ist (gegen den Uhrzeigersinn um die
/// Außennormale).
pub fn orient_outer(surface: &Surface, same_sense: bool, segs: Vec<Seg>) -> Vec<Seg> {
    let poly = points_to_uv(surface, same_sense, &loop_points(&segs));
    if oriented_area(&poly, same_sense) < 0.0 {
        reverse_loop(&segs)
    } else {
        segs
    }
}

/// Dichte Punkte einer Schleife (für den Parameterbereich).
fn dense_points(lp: &[Seg]) -> Vec<DVec3> {
    let mut pts = Vec::with_capacity(lp.len() * PATCH_SAMPLES_PER_SEG);
    for s in lp {
        for i in 0..PATCH_SAMPLES_PER_SEG {
            pts.push(s.at(i as f64 / PATCH_SAMPLES_PER_SEG as f64));
        }
    }
    pts
}

/// Parameterbereich einer gekrümmten Fläche aus ihrer Schleife (Ebenen: keiner).
pub fn loop_patch(surface: &Surface, same_sense: bool, lp: &[Seg]) -> Option<UvRect> {
    if matches!(surface, Surface::Plane { .. }) {
        return None;
    }
    let poly = points_to_uv(surface, same_sense, &dense_points(lp));
    let mut r = UvRect {
        u0: f64::INFINITY,
        u1: f64::NEG_INFINITY,
        v0: f64::INFINITY,
        v1: f64::NEG_INFINITY,
    };
    for p in &poly {
        r.u0 = r.u0.min(p.x);
        r.u1 = r.u1.max(p.x);
        r.v0 = r.v0.min(p.y);
        r.v1 = r.v1.max(p.y);
    }
    poly.first().map(|_| r)
}

/// Alter Parameterbereich, in nicht geschlossenen Richtungen bis zu den neuen Schleifen erweitert
/// (P10).
fn grow_patch(
    surface: &Surface,
    same_sense: bool,
    old: Option<UvRect>,
    loops: &[Vec<Seg>],
) -> Option<UvRect> {
    let mut r = old?;
    for lp in loops {
        if let Some(p) = loop_patch(surface, same_sense, lp) {
            if surface.u_period().is_none() {
                r.u0 = r.u0.min(p.u0);
                r.u1 = r.u1.max(p.u1);
            }
            if surface.v_period().is_none() {
                r.v0 = r.v0.min(p.v0);
                r.v1 = r.v1.max(p.v1);
            }
        }
    }
    Some(r)
}

/// Ordnet lose Stücke zu einer geschlossenen Schleife (Stücke werden bei Bedarf umgedreht);
/// `None`, wenn sie sich nicht schließen.
pub fn chain_loop(mut segs: Vec<Seg>, weld: f64) -> Option<Vec<Seg>> {
    if segs.is_empty() {
        return None;
    }
    let mut out = vec![segs.remove(0)];
    while !segs.is_empty() {
        let end = out.last()?.end();
        let i = segs
            .iter()
            .position(|s| s.start().distance(end) <= weld || s.end().distance(end) <= weld)?;
        let s = segs.remove(i);
        out.push(if s.start().distance(end) <= weld {
            s
        } else {
            s.reversed()
        });
    }
    (out.last()?.end().distance(out[0].start()) <= weld).then_some(out)
}

/// Berührkurve von `s0` nach `s1` brauchbar? Sie muss in Kantenrichtung (Vorzeichen von
/// `range`) laufen und mehr als `MIN_TRIMMED_FRACTION` des Kantenbereichs behalten; sonst
/// überschneiden sich die Abschlüsse (Kante zu kurz für das Maß).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn contact_span_ok(range: (f64, f64), s0: f64, s1: f64) -> bool {
    let full = range.1 - range.0;
    (s1 - s0) * full.signum() > MIN_TRIMMED_FRACTION * full.abs()
}

/// Meldung für Löcher und Flächen, die in den Bereich der Rundung reichen.
fn in_blend_area(what: &str) -> BlendError {
    BlendError::Unsupported(tr!("kernel-blend-in-area", what = what))
}

/// Liegen alle Löcher einer umgebauten Fläche noch ganz innerhalb ihrer neuen Außenschleife, ohne
/// sie oder einander zu berühren? Sonst bliebe ein Loch (samt Wand) über der Rundung stehen oder
/// würde von der Berührkurve geschnitten: benannte Ablehnung statt eines falschen Körpers.
fn check_holes(
    surface: &Surface,
    same_sense: bool,
    loops: &[Vec<Seg>],
    face: &str,
    tol: &Tolerance,
) -> Result<(), BlendError> {
    let Some((outer, holes)) = loops.split_first() else {
        return Ok(());
    };
    let refuse = || in_blend_area(&tr!("kernel-blend-what-hole", face = role_label(face)));
    let shape = FaceGeom {
        surface: surface.clone(),
        same_sense,
        domain: None,
        loops: vec![outer.clone()],
        tag: None,
    };
    for (k, hole) in holes.iter().enumerate() {
        let inside = loop_points(hole)
            .into_iter()
            .chain(hole.iter().map(|s| s.at(0.5)))
            .all(|p| point_in_face(&shape, p, tol) == Containment::Inside);
        if !inside {
            return Err(refuse());
        }
        for other in std::iter::once(outer).chain(holes[k + 1..].iter()) {
            for a in hole {
                if other
                    .iter()
                    .any(|b| !seg_intersections(a, b, tol).is_empty())
                {
                    return Err(refuse());
                }
            }
        }
    }
    Ok(())
}

/// Gehört der Treffer bei `fa` auf `a` noch zu einem gemeinsamen Ende der beiden Stücke? Laufen
/// sie dort tangential zusammen (Abschluss einer Rundung am Rand ihrer Nachbarfläche), meldet der
/// Schnitt die Berührung ein zweites Mal knapp daneben. Es ist dieselbe, wenn `a` vom Ende bis
/// zum Treffer durchweg auf `b` liegt; höchstens [`CONTACT_REACH`] Schweißweiten weit, damit
/// aufeinanderliegende Stücke weiter auffallen.
fn same_contact(a: &Seg, b: &Seg, fa: f64, weld: f64, tol: &Tolerance) -> bool {
    [0.0, 1.0].into_iter().any(|end| {
        let p = a.at(end);
        let joined = b.start().distance(p) <= weld || b.end().distance(p) <= weld;
        joined
            && a.at(fa).distance(p) <= CONTACT_REACH * weld
            && (1..=CONTACT_STEPS).all(|k| {
                let f = end + (fa - end) * k as f64 / CONTACT_STEPS as f64;
                b.closest(a.at(f)).1 <= tol.linear
            })
    })
}

/// Kreuzt oder berührt ein neues oder gekürztes Stück einer umgebauten Fläche (Berührkurve,
/// Abschlusskurve, gekürzte Nachbarkante) irgendein anderes Stück ihrer Schleifen außerhalb einer
/// gemeinsamen Ecke? Dann liefe die Berührkurve etwa durch eine Aussparung der Fläche (Sackloch,
/// das die Wand anschneidet) und die Schleife durchdränge sich selbst: benannte Ablehnung statt
/// eines Körpers, der `validate` besteht, sich aber nicht vernetzen lässt. Genau über
/// `seg_intersections` (nicht über Stichproben); erlaubt sind nur Treffer an Punkten, die Ende
/// beider Stücke sind. Überlappungen zählen als Treffer. Unveränderte Stücke (gleiche Enden wie im
/// Eingangskörper) werden nur gegen veränderte geprüft; Hüllquader filtern sicher vor.
fn check_crossings(
    original: &[Vec<Seg>],
    loops: &[Vec<Seg>],
    face: &str,
    tol: &Tolerance,
) -> Result<(), BlendError> {
    let weld = ON_CURVE_FACTOR * tol.linear;
    let same = |a: &Seg, b: &Seg| a.start() == b.start() && a.end() == b.end();
    let segs: Vec<&Seg> = loops.iter().flatten().collect();
    let changed: Vec<bool> = segs
        .iter()
        .map(|s| !original.iter().flatten().any(|o| same(o, s)))
        .collect();
    let boxes: Vec<Option<Aabb>> = segs.iter().map(|s| seg_box(s)).collect();
    let ends = |s: &Seg| [s.start(), s.end()];
    for i in 0..segs.len() {
        if !changed[i] {
            continue;
        }
        for j in 0..segs.len() {
            if i == j || (changed[j] && j < i) {
                continue;
            }
            if let (Some(a), Some(b)) = (&boxes[i], &boxes[j])
                && apart(a, b, weld)
            {
                continue;
            }
            let (a, b) = (segs[i], segs[j]);
            let shared = |p: DVec3| {
                ends(a).iter().any(|q| q.distance(p) <= weld)
                    && ends(b).iter().any(|q| q.distance(p) <= weld)
            };
            if seg_intersections(a, b, tol)
                .iter()
                .any(|&(fa, _)| !shared(a.at(fa)) && !same_contact(a, b, fa, weld, tol))
            {
                return Err(in_blend_area(&tr!(
                    "kernel-blend-what-cutout",
                    face = role_label(face)
                )));
            }
        }
    }
    Ok(())
}

/// Achsenparalleler Quader (kleinste, größte Ecke).
pub(super) type Aabb = (DVec3, DVec3);

/// Komponentenweise Schranke für `|a cos t + b sin t|` über alle `t`: `sqrt(a_i² + b_i²)`.
fn swing(a: DVec3, b: DVec3) -> DVec3 {
    (a * a + b * b).map(f64::sqrt)
}

/// Sicherer Hüllquader eines Kurvenstücks: Gerade über ihre Enden, Kreis und Ellipse ganz
/// (unabhängig vom Parameterbereich), Freiformkurven über die Hülle ihrer Kontrollpunkte (bei
/// positiven Gewichten liegt die Kurve in deren konvexer Hülle; `Seg::sound_box`). `None` bei
/// nicht endlichen Zahlen (dann kein Vorfilter).
pub(super) fn seg_box(seg: &Seg) -> Option<Aabb> {
    let around = |c: DVec3, h: DVec3| Some((c - h, c + h));
    match &seg.curve {
        Curve::Line { .. } => {
            let (a, b) = (seg.start(), seg.end());
            Some((a.min(b), a.max(b)))
        }
        Curve::Circle { frame, radius } => {
            around(frame.origin, swing(frame.x, frame.y) * radius.abs())
        }
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => around(frame.origin, swing(frame.x * *major, frame.y * *minor)),
        Curve::Nurbs(_) => {
            let (lo, hi) = seg.sound_box();
            (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
        }
    }
}

/// Sicherer Hüllquader der Rundungsfläche der Kante `g` mit den Abschlüssen `start` und `end`,
/// wo er sich ohne Annahmen über Abschlusskurven angeben lässt (sonst `None`, kein Vorfilter):
/// - Torus (Rundung an einer Kreiskante): der ganze Torus.
/// - Prisma (gerade Kante) mit Querschnitten an beiden Enden (glatter Übergang): die Fläche ist der
///   zwischen ihnen verschobene Querschnitt, liegt also im Quader beider Querschnitte.
/// - Hautfläche: die Hülle ihrer Kontrollpunkte (ganz, unabhängig von den Abschlüssen).
/// - Drehfläche einer Fase (Kegel, Zylinder, Ebene um die Achse) mit Querschnitten oder Naht an
///   beiden Enden: der volle Umlauf des Querschnitts um die Achse (`frame.z`, Ursprung auf ihr);
///   Höhe und Abstand von der Achse sind längs der Querschnittsstrecke an ihren Enden extrem.
fn blend_box(g: &EdgeGeom, start: &EndCut, end: &EndCut) -> Option<Aabb> {
    let sections = start.is_free() && end.is_free();
    match (&g.surface, g.volume) {
        // Hautfläche (Task 14): Hülle der Kontrollpunkte; die Fläche liegt bei positiven
        // Gewichten in deren konvexer Hülle, das beschnittene Stück erst recht.
        (Surface::Nurbs(d), _) => {
            let (lo, hi) = d.control_bounds();
            (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
        }
        (
            Surface::Torus {
                frame,
                major,
                minor,
            },
            _,
        ) => {
            let h =
                swing(frame.x, frame.y) * (major.abs() + minor.abs()) + frame.z.abs() * minor.abs();
            Some((frame.origin - h, frame.origin + h))
        }
        (_, VolumeModel::Prism { .. }) if sections => {
            let (a0, a1) = start.bounds()?;
            let (b0, b1) = end.bounds()?;
            Some((a0.min(b0), a1.max(b1)))
        }
        (
            Surface::Cone { frame, .. }
            | Surface::Cylinder { frame, .. }
            | Surface::Plane { frame },
            VolumeModel::Pappus { .. },
        ) if sections
            && start.pieces.len() == 1
            && matches!(start.pieces[0].curve.curve, Curve::Line { .. }) =>
        {
            let (o, z) = (frame.origin, frame.z);
            let line = &start.pieces[0].curve;
            let (pa, pb) = (line.start(), line.end());
            let height = |p: DVec3| (p - o).dot(z);
            let rho = |p: DVec3| (p - o - z * height(p)).length();
            let (h0, h1) = (height(pa).min(height(pb)), height(pa).max(height(pb)));
            let r = rho(pa).max(rho(pb));
            let (lo, hi) = ((z * h0).min(z * h1), (z * h0).max(z * h1));
            let side = swing(frame.x, frame.y) * r;
            Some((o + lo - side, o + hi + side))
        }
        _ => None,
    }
}

/// Sicherer Hüllquader eines Eckstücks: Kugelstücke liegen in der ganzen Kugel; sonst keiner.
fn corner_box(piece: &Piece) -> Option<Aabb> {
    match &piece.surface {
        Surface::Sphere { frame, radius } => {
            let h = DVec3::splat(radius.abs());
            Some((frame.origin - h, frame.origin + h))
        }
        _ => None,
    }
}

/// Liegen die Quader mehr als `margin` auseinander? NaN gilt als „nicht“.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(super) fn apart(a: &Aabb, b: &Aabb, margin: f64) -> bool {
    let gap = (b.0 - a.1).max(a.0 - b.1);
    gap.x > margin || gap.y > margin || gap.z > margin
}

/// Reicht eine Kante der umgebauten Fläche `piece` ins Innere der neuen Rundungsfläche `blend`
/// (etwa die Wand eines Lochs oder einer Tasche im abgetragenen Bereich)? Treffer auf dem Rand der
/// Rundungsfläche (gekürzte Nachbarkanten, Berühr- und Abschlusskurven) zählen nicht.
///
/// Vorfilter: Ist `bound` ein sicherer Hüllquader der Rundungsfläche und liegt der sichere
/// Hüllquader eines Kurvenstücks weiter als die Verschweißweite davon entfernt, kann kein Punkt des
/// Stücks in der Fläche liegen; die Nullstellensuche entfällt dann.
fn check_piercing(
    piece: &Piece,
    blend: &Piece,
    bound: Option<&Aabb>,
    face: &str,
    tol: &Tolerance,
) -> Result<(), BlendError> {
    let margin = ON_CURVE_FACTOR * tol.linear;
    let shape = FaceGeom {
        surface: blend.surface.clone(),
        same_sense: blend.same_sense,
        domain: blend.domain,
        loops: vec![blend.outer.clone()],
        tag: None,
    };
    // Treffer im Inneren zählen immer; Treffer auf dem Rand der Rundungsfläche nur dann nicht,
    // wenn sie an einem Ende des Kurvenstücks liegen (gemeinsame Ecke). Ein Stück, das den Rand
    // mitten auf seinem Lauf berührt (etwa die Kante einer Aussparung, die die Berührkurve
    // tangential trifft), gilt als Durchdringung.
    let hit_at = |seg: &Seg, p: DVec3| match point_in_face(&shape, p, tol) {
        Containment::Inside => true,
        Containment::Boundary => seg.start().distance(p) > margin && seg.end().distance(p) > margin,
        Containment::Outside => false,
    };
    let inside = |p: DVec3| point_in_face(&shape, p, tol) == Containment::Inside;
    for seg in std::iter::once(&piece.outer)
        .chain(piece.holes.iter())
        .flatten()
    {
        if let (Some(b), Some(sb)) = (bound, seg_box(seg))
            && apart(b, &sb, margin)
        {
            continue;
        }
        let (lo, hi) = (seg.t0.min(seg.t1), seg.t0.max(seg.t1));
        let hit = match curve_surface_roots(&seg.curve, lo, hi, &blend.surface, tol) {
            CurveSurface::Roots(rs) => rs.iter().any(|r| hit_at(seg, seg.curve.point(r.t))),
            // Das Stück liegt ganz auf der Trägerfläche: an seinen Kreuzungen mit dem Rand der
            // Rundungsfläche teilen und jedes Teilstück an seiner Mitte befragen (früher nur die
            // Mitte des ganzen Stücks, Ledger Task 4).
            CurveSurface::Lies => {
                let mut fs: Vec<f64> = blend
                    .outer
                    .iter()
                    .flat_map(|b| seg_intersections(seg, b, tol))
                    .map(|(f, _)| f)
                    .chain([0.0, 1.0])
                    .collect();
                fs.sort_by(f64::total_cmp);
                fs.windows(2).any(|w| inside(seg.at(0.5 * (w[0] + w[1]))))
            }
        };
        if hit {
            return Err(in_blend_area(&tr!(
                "kernel-blend-what-face",
                face = role_label(face)
            )));
        }
    }
    Ok(())
}

/// Meldung für Körper mit mehreren Schalen (Hohlraum oder getrennte Teile).
pub fn cavity() -> String {
    tr!("kernel-blend-cavity")
}

/// Hat der Körper mehr als eine Schale mit Flächen (Hohlraum oder getrennte Teile), oder einen
/// Hohlraum, der die Außenhaut nur an einer Kante oder Ecke berührt? Eine solche Schale berührt
/// keine Fläche der Kante; ob sie im abgetragenen Bereich liegt oder die neue Fläche schneidet,
/// prüfen weder `check_holes` noch `check_piercing` sicher. Deshalb vorerst immer abgelehnt (auch
/// Hohlräume weit weg von der Kante). Keine Schalenliste gilt wie bei `validate` als eine Schale.
/// `blend` prüft das schon vor der Geometrie (billig zuerst).
///
/// Ein Hohlraum an einer Klemmstelle liegt in derselben Schale wie die Außenhaut
/// ([`connected_shells`](crate::topology::connected_shells)). Er ist dann eine eigene Haut der
/// Schale ([`shell_skins`]: an Klemmkanten und -ecken getrennt), deren Normalen in den
/// umschlossenen Raum zeigen ([`region_is_void`]). Zwei Würfel Kante an Kante sind keiner.
pub fn has_cavity(solid: &Solid) -> bool {
    let shells: Vec<&Shell> = solid
        .shells
        .iter()
        .filter(|s| !s.faces.is_empty())
        .collect();
    if shells.len() > 1 {
        return true;
    }
    let faces: Vec<Id<Face>> = match shells.first() {
        Some(sh) => sh.faces.clone(),
        None => solid.faces.iter().map(|(id, _)| id).collect(),
    };
    let skins = shell_skins(solid, &faces);
    if skins.len() < 2 {
        return false;
    }
    let tol = Tolerance::default();
    // Ohne eindeutige Lage vorsichtig: als Hohlraum ablehnen.
    skins
        .iter()
        .any(|r| region_is_void(solid, r, &tol).unwrap_or(true))
}

/// Baut den neuen Körper: alle Flächen mit ersetzten und gekürzten Kanten, Abschlusskurven in den
/// Abschlussflächen, die Rundungsflächen (Rollen `roles`) und die Eckstücke des Plans; danach
/// `sew` und `validate_with`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn assemble(
    solid: &Solid,
    geoms: &[EdgeGeom],
    plan: &EndPlan,
    roles: &[String],
    tol: &Tolerance,
) -> Result<Solid, BlendError> {
    if plan.starts.len() != geoms.len()
        || plan.ends.len() != geoms.len()
        || roles.len() != geoms.len()
    {
        return Err(BlendError::ResultInvalid(tr!(
            "kernel-blend-mismatch-names"
        )));
    }
    if has_cavity(solid) {
        return Err(BlendError::Unsupported(cavity()));
    }
    // Ein gerechneter Abschluss (`cap::trace`) ist eine Freiformkurve, auch zwischen
    // analytischen Flächen.
    let mut caps = plan.starts.iter().chain(&plan.ends).flat_map(EndCut::segs);
    let btol = if caps.any(|s| curve_is_freeform(&s.curve)) {
        pipeline_tol(tol, true)
    } else {
        blend_tol(solid, geoms, tol)
    };
    let weld = ON_CURVE_FACTOR * btol.linear;
    for cap in plan.starts.iter().chain(&plan.ends).flat_map(EndCut::segs) {
        // NaN gilt als zu kurz.
        if !(cap.length() > weld) {
            return Err(BlendError::InvalidParameter(tr!(
                "kernel-blend-cap-too-short",
                mm = planora_i18n::len_arg(weld, super::show_num(weld)),
                unit = planora_i18n::unit_symbol()
            )));
        }
    }
    // Stücke der Kantenzüge nach ihrer Stelle im Körper.
    let mut parts: HashMap<(Id<Face>, usize, usize), RailPart> = HashMap::new();
    for (i, g) in geoms.iter().enumerate() {
        let (s, e) = (&plan.starts[i], &plan.ends[i]);
        for (u, curve, s0, s1) in [
            (g.sides.a, &g.contact_a, s.sa, e.sa),
            (g.sides.b, &g.contact_b, s.sb, e.sb),
        ] {
            let seg = Seg::new(curve.clone(), s0, s1);
            if !(contact_span_ok(g.range, s0, s1) && seg.length() > weld) {
                return Err(BlendError::TooLarge {
                    face: face_name(solid, u.face),
                });
            }
        }
        for (k, &(_, forward)) in g.rail.parts.iter().enumerate() {
            let sides = g.rail.sides(solid, k, g.sides.a.face)?;
            for (u, on_a) in [(sides.a, true), (sides.b, false)] {
                parts.insert(
                    (u.face, u.loop_index, u.position),
                    RailPart {
                        geom: i,
                        part: k,
                        on_a,
                        along: u.forward == forward,
                    },
                );
            }
        }
    }
    let mut caps: HashMap<Id<Face>, Vec<(Id<Vertex>, OnFace)>> = HashMap::new();
    for cut in plan.starts.iter().chain(&plan.ends) {
        let Some(v) = cut.at else {
            continue;
        };
        for p in &cut.pieces {
            if let CapOn::Face(f) = p.on {
                caps.entry(f).or_default().push((v, (cut, &p.curve)));
            }
        }
    }
    let vanishing = vanishing_faces(solid, geoms, plan, &btol, tol);
    // Teilungen der Berührkurven an Nähten der Nachbarflächen (Rundung, Fläche A?, Parameter).
    let mut cuts: Vec<(usize, bool, f64)> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::with_capacity(solid.faces.len() + geoms.len());
    let mut names: Vec<String> = Vec::with_capacity(solid.faces.len());
    let mut fids: Vec<Id<Face>> = Vec::with_capacity(solid.faces.len());
    for (fid, face) in solid.faces.iter() {
        if vanishing.faces.contains(&fid) {
            continue;
        }
        fids.push(fid);
        let g = face_geom(solid, fid);
        let name = face_name(solid, fid);
        let mut rebuilt: Vec<NewLoop> = Vec::with_capacity(g.loops.len());
        let mut on_rim = false;
        for (li, lp) in loop_indices(solid, face).zip(&g.loops) {
            let part = |k: usize| parts.get(&(fid, li, k)).copied();
            let rims: Vec<_> = (0..lp.len())
                .map(|k| {
                    let e = half_edge(face, li, k)?;
                    vanishing.rims.get(&e).copied()
                })
                .collect();
            let old: Vec<LoopSeg> = if rims.iter().any(Option::is_some) {
                on_rim = true;
                replace_rims(lp, &rims, geoms, plan, &mut cuts, tol)
                    .into_iter()
                    .map(|(seg, k)| LoopSeg {
                        seg,
                        part: k.and_then(part),
                        seam: k.and_then(|k| seam_at(face, li, k)),
                    })
                    .collect()
            } else {
                lp.iter()
                    .enumerate()
                    .map(|(k, s)| LoopSeg {
                        seg: s.clone(),
                        part: part(k),
                        seam: seam_at(face, li, k),
                    })
                    .collect()
            };
            let mut lp = replace_rails(
                &old,
                &face.surface,
                geoms,
                (&plan.starts, &plan.ends),
                &mut cuts,
                &name,
                &btol,
            )?;
            let replaced = lp.replaced();
            reconnect(&mut lp.segs, &replaced, &name, &btol)?;
            for q in shared_link_ends(geoms, plan, fid) {
                lp.split_other_use(q, weld);
            }
            rebuilt.push(lp);
        }
        let mut loops = cut_passing_seams(rebuilt, &face.surface, geoms, &mut cuts, &btol);
        for (v, cap) in caps.get(&fid).map(Vec::as_slice).unwrap_or(&[]) {
            let vp = solid
                .vertices
                .get(*v)
                .ok_or_else(|| {
                    BlendError::ResultInvalid(tr!(
                        "kernel-blend-corner-not-found-name",
                        name = role_label(&name)
                    ))
                })?
                .point;
            insert_cap(&mut loops, vp, *cap, &vanishing.gone, &name, &btol)?;
        }
        let touched = on_rim || caps.contains_key(&fid) || parts.keys().any(|(f, _, _)| *f == fid);
        if touched {
            check_crossings(&g.loops, &loops, &name, &btol)?;
            check_holes(&face.surface, face.same_sense, &loops, &name, &btol)?;
        }
        let domain = grow_patch(&face.surface, face.same_sense, face.patch, &loops);
        let mut it = loops.into_iter();
        let outer = it.next().unwrap_or_default();
        pieces.push(Piece {
            surface: face.surface.clone(),
            same_sense: face.same_sense,
            domain,
            outer,
            holes: it.collect(),
            tag: face.tag.clone(),
            source: None,
        });
        names.push(name);
    }
    let kept = pieces.len();
    for (i, g) in geoms.iter().enumerate() {
        let own: Vec<(bool, f64)> = cuts
            .iter()
            .filter(|(k, _, _)| *k == i)
            .map(|&(_, a, s)| (a, s))
            .collect();
        let segs = blend_outline(g, &plan.starts[i], &plan.ends[i], &own);
        let outer = orient_outer(&g.surface, g.same_sense, segs);
        pieces.push(Piece {
            surface: g.surface.clone(),
            same_sense: g.same_sense,
            domain: loop_patch(&g.surface, g.same_sense, &outer),
            outer,
            holes: Vec::new(),
            tag: Some(FaceTag {
                origin: 0,
                role: roles[i].clone(),
            }),
            source: None,
        });
    }
    for (i, blend) in pieces[kept..].iter().enumerate() {
        let bound = blend_box(&geoms[i], &plan.starts[i], &plan.ends[i]);
        for (piece, name) in pieces[..kept].iter().zip(&names) {
            super::march::check_budget()?;
            check_piercing(piece, blend, bound.as_ref(), name, &btol)?;
        }
    }
    // Eckstücke ebenso: Keine Kante des Eingangskörpers (Loch- oder Taschenwand) darf ins Innere
    // eines Kugelstücks reichen.
    for blend in &plan.corners {
        let bound = corner_box(blend);
        for (piece, name) in pieces[..kept].iter().zip(&names) {
            super::march::check_budget()?;
            check_piercing(piece, blend, bound.as_ref(), name, &btol)?;
        }
    }
    pieces.extend(plan.corners.iter().cloned());
    // Fläche gegen Fläche (K1): Das Innere einer behaltenen Fläche (etwa einer Kugeltasche) kann
    // die neue Fläche schneiden, ohne dass eine Kante sie trifft; ebenso zwei neue Flächen
    // untereinander. Die beiden Nachbarflächen einer Rundung berühren sie längs der Berührkurven
    // tangential (durch die Konstruktion und die Krümmungsprüfungen abgedeckt) und entfallen.
    let mut new_names: Vec<String> = roles.to_vec();
    new_names.extend(plan.corners.iter().map(|c| {
        c.tag
            .as_ref()
            .map_or_else(|| "Ecke".to_string(), |t| t.role.clone())
    }));
    for (n, new_name) in new_names.iter().enumerate() {
        let blend = &pieces[kept + n];
        let sides: Vec<Id<Face>> = geoms
            .get(n)
            .map(|g| vec![g.sides.a.face, g.sides.b.face])
            .unwrap_or_default();
        let others = (0..kept)
            .filter(|&k| !sides.contains(&fids[k]))
            // Eine ebene Nachbarfläche berührt die Rundung nur an der Berührkurve. Ein anderes
            // Stück derselben Ebene (etwa der Boden im Rohr) trifft sie darum nie.
            .filter(|&k| {
                let on =
                    |f: &Id<Face>| same_plane(&solid.faces[*f].surface, &pieces[k].surface, tol);
                !sides.iter().any(on)
            })
            .map(|k| (k, &names[k]))
            .chain(((kept + n + 1)..pieces.len()).map(|m| (m, &new_names[m - kept])));
        for (k, name) in others {
            super::march::check_budget()?;
            match super::overlap::crossing(&pieces[k], blend, tol, &btol) {
                super::overlap::Crossing::Clear => {}
                super::overlap::Crossing::Hit => {
                    return Err(in_blend_area(&tr!(
                        "kernel-blend-what-face-name",
                        name = role_label(name)
                    )));
                }
                super::overlap::Crossing::Unknown => {
                    return Err(BlendError::Unsupported(tr!(
                        "kernel-blend-near-new-face",
                        name = role_label(name),
                        new_name = role_label(new_name)
                    )));
                }
            }
        }
    }
    super::march::check_budget()?;
    let result = sew(pieces, tol).map_err(|e| BlendError::ResultInvalid(e.to_string()))?;
    validate_with(&result, tol).map_err(|e| BlendError::ResultInvalid(e.to_string()))?;
    Ok(result)
}

/// Berührpunkte auf `face`, bis zu denen eine Kante der Fläche schon reicht ([`CapLink`] ohne
/// eigene Kante auf der Seite). Ist sie die Naht der Fläche, wird nur eine ihrer beiden
/// Verwendungen gekürzt, die andere muss dort geteilt werden.
fn shared_link_ends(geoms: &[EdgeGeom], plan: &EndPlan, face: Id<Face>) -> Vec<DVec3> {
    let mut out = Vec::new();
    for (i, g) in geoms.iter().enumerate() {
        for cut in [&plan.starts[i], &plan.ends[i]] {
            for (side, link) in [g.sides.a.face, g.sides.b.face].iter().zip(&cut.links) {
                if let Some(l) = link.as_ref().filter(|l| *side == face && !l.on_side) {
                    out.push(l.seg.end());
                }
            }
        }
    }
    out
}

/// Nummern (wie `EdgeUse::loop_index`) der Schleifen, die `face_geom` liefert: alle außer den
/// Eckenschleifen unter den inneren.
fn loop_indices(solid: &Solid, face: &Face) -> impl Iterator<Item = usize> {
    let inner = face.inner.iter().enumerate();
    let real = inner.filter(|(_, l)| !solid.is_vertex_loop(l));
    std::iter::once(0).chain(real.map(|(k, _)| k + 1))
}

/// Kante der Halbkante `k` in der Schleife `li`.
fn half_edge(face: &Face, li: usize, k: usize) -> Option<Id<Edge>> {
    let lp = std::iter::once(&face.outer).chain(&face.inner).nth(li)?;
    Some(lp.half_edges.get(k)?.edge)
}

/// Kante der Halbkante `k` in der Schleife `li`, wenn sie eine Naht der Fläche ist (die Fläche
/// benutzt sie zweimal).
fn seam_at(face: &Face, li: usize, k: usize) -> Option<Id<Edge>> {
    let edge = half_edge(face, li, k)?;
    let uses = std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|l| &l.half_edges)
        .filter(|h| h.edge == edge)
        .count();
    (uses == 2).then_some(edge)
}

/// Liegen beide auf derselben Ebene?
fn same_plane(a: &Surface, b: &Surface, tol: &Tolerance) -> bool {
    let (Surface::Plane { frame: a }, Surface::Plane { frame: b }) = (a, b) else {
        return false;
    };
    a.z.cross(b.z).length() <= tol.angular.max(1e-9)
        && (b.origin - a.origin).dot(a.z).abs() <= tol.linear
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::analytic::SectionKind;
    use crate::blend::chain::select_edges;
    use crate::blend::section::ChamferSpec;
    use crate::blend::{BlendKind, BlendRequest};
    use crate::{AnalyticKernel, Kernel, Profile, ProfileLoop, Segment};
    use planora_math::{DVec2, Frame};

    /// Rasterweite der Stichproben je Richtung.
    const GRID: usize = 40;
    /// Spielraum der Enthaltenseins-Prüfung (Rundung der Auswertung).
    const SLACK: f64 = 1e-9;

    fn stadium() -> Solid {
        let profile = Profile {
            outer: ProfileLoop {
                start: DVec2::ZERO,
                segments: vec![
                    Segment::Line {
                        to: DVec2::new(10.0, 0.0),
                    },
                    Segment::Arc {
                        center: DVec2::new(10.0, 2.0),
                        sweep: PI,
                    },
                    Segment::Line {
                        to: DVec2::new(0.0, 4.0),
                    },
                    Segment::Arc {
                        center: DVec2::new(0.0, 2.0),
                        sweep: PI,
                    },
                ],
            },
            holes: vec![],
        };
        AnalyticKernel::default()
            .extrude(&profile, &Frame::WORLD, 3.0)
            .unwrap()
    }

    fn inside_box(b: &Aabb, p: DVec3) -> bool {
        p.cmpge(b.0 - SLACK).all() && p.cmple(b.1 + SLACK).all()
    }

    /// Geometrien und Abschlüsse der Tangentenkette ab `edge`.
    fn chain_plan(
        s: &Solid,
        edge: Id<crate::topology::Edge>,
        kind: SectionKind,
        bk: BlendKind,
    ) -> (Vec<EdgeGeom>, EndPlan) {
        let tol = Tolerance::default();
        let r = BlendRequest {
            edges: vec![crate::blend::BlendEdge {
                edge,
                first_face: None,
            }],
            kind: bk,
            tangent_chain: true,
        };
        let geoms: Vec<EdgeGeom> = select_edges(s, &r)
            .unwrap()
            .iter()
            .map(|c| super::super::edge_geom(s, &c.edge, kind, &tol).unwrap())
            .collect();
        let plan = end_cuts(s, &geoms, &tol).unwrap();
        (geoms, plan)
    }

    /// Prüft für jede Rundungsfläche mit Hüllquader, dass Stichproben der Fläche darin liegen;
    /// gibt die Zahl der Flächen mit Quader zurück.
    fn check_boxes(geoms: &[EdgeGeom], plan: &EndPlan) -> usize {
        let tol = Tolerance::default();
        let mut boxed = 0;
        for (i, g) in geoms.iter().enumerate() {
            let (s, e) = (&plan.starts[i], &plan.ends[i]);
            let Some(b) = blend_box(g, s, e) else {
                continue;
            };
            boxed += 1;
            let segs = blend_outline(g, s, e, &[]);
            let outer = orient_outer(&g.surface, g.same_sense, segs);
            for p in dense_points(&outer) {
                assert!(inside_box(&b, p), "Rand {i}: {p} nicht in {b:?}");
            }
            // Querschnitte zwischen den Abschlüssen (Prisma: verschoben, Drehfläche: gedreht).
            let mut hits = 0;
            if let Some(dom) = loop_patch(&g.surface, g.same_sense, &outer) {
                let shape = FaceGeom {
                    surface: g.surface.clone(),
                    same_sense: g.same_sense,
                    domain: Some(dom),
                    loops: vec![outer.clone()],
                    tag: None,
                };
                for a in 0..=GRID {
                    for c in 0..=GRID {
                        let u = dom.u0 + (dom.u1 - dom.u0) * a as f64 / GRID as f64;
                        let v = dom.v0 + (dom.v1 - dom.v0) * c as f64 / GRID as f64;
                        let p = g.surface.point(u, v);
                        if point_in_face(&shape, p, &tol) == Containment::Inside {
                            hits += 1;
                            assert!(inside_box(&b, p), "Fläche {i}: {p} nicht in {b:?}");
                        }
                    }
                }
            } else {
                for a in 0..=GRID {
                    for c in 0..=GRID {
                        let (f, t) = (a as f64 / GRID as f64, c as f64 / GRID as f64);
                        let p = s.pieces[0].curve.at(t).lerp(e.pieces[0].curve.at(t), f);
                        hits += 1;
                        assert!(inside_box(&b, p), "Ebene {i}: {p} nicht in {b:?}");
                    }
                }
            }
            assert!(hits > 0, "Fläche {i} ohne Stichprobe");
        }
        boxed
    }

    fn top_edge(s: &Solid) -> Id<crate::topology::Edge> {
        s.edges
            .iter()
            .map(|(id, _)| id)
            .find(|&id| {
                let e = &s.edges[id];
                matches!(e.curve, Curve::Line { .. })
                    && s.vertices[e.start].point.z > 2.5
                    && s.vertices[e.end].point.z > 2.5
            })
            .unwrap()
    }

    #[test]
    fn blend_boxes_contain_their_faces() {
        let s = stadium();
        let e = top_edge(&s);
        let fillet = (
            SectionKind::Fillet { radius: 0.5 },
            BlendKind::Fillet { radius: 0.5 },
        );
        let chamfer = (
            SectionKind::Chamfer(ChamferSpec::Distances { a: 0.3, b: 0.6 }),
            BlendKind::ChamferTwo {
                distance1: 0.3,
                distance2: 0.6,
            },
        );
        for (kind, bk) in [fillet, chamfer] {
            let (geoms, plan) = chain_plan(&s, e, kind, bk);
            assert_eq!(geoms.len(), 4);
            // Alle vier Flächen enden an Querschnitten: alle bekommen einen Quader.
            assert_eq!(check_boxes(&geoms, &plan), 4, "{kind:?}");
        }
        // Zylinderdeckel: Torus bzw. Kegel mit Naht.
        let cyl = AnalyticKernel::default().make_cylinder(5.0, 8.0).unwrap();
        let rim = cyl
            .edges
            .iter()
            .map(|(id, _)| id)
            .find(|&id| matches!(cyl.edges[id].curve, Curve::Circle { .. }))
            .unwrap();
        for (kind, bk) in [
            (
                SectionKind::Fillet { radius: 1.0 },
                BlendKind::Fillet { radius: 1.0 },
            ),
            (
                SectionKind::Chamfer(ChamferSpec::Distances { a: 1.0, b: 0.5 }),
                BlendKind::ChamferTwo {
                    distance1: 1.0,
                    distance2: 0.5,
                },
            ),
        ] {
            let (geoms, plan) = chain_plan(&cyl, rim, kind, bk);
            assert_eq!(check_boxes(&geoms, &plan), 1, "{kind:?}");
        }
        // Würfelkante mit Abschlussflächen: kein Quader (Abschlusskurven ohne sichere Hülle).
        let cube = AnalyticKernel::default()
            .make_box(DVec3::splat(10.0))
            .unwrap();
        let (geoms, plan) = chain_plan(
            &cube,
            top_edge(&cube),
            SectionKind::Fillet { radius: 1.0 },
            BlendKind::Fillet { radius: 1.0 },
        );
        assert_eq!(check_boxes(&geoms, &plan), 0);
    }

    #[test]
    fn segment_boxes_contain_their_curves() {
        let frame = Frame {
            origin: DVec3::new(1.0, -2.0, 3.0),
            x: DVec3::new(0.6, 0.8, 0.0),
            y: DVec3::new(0.0, 0.0, 1.0),
            z: DVec3::new(0.8, -0.6, 0.0),
        };
        let segs = [
            Seg::new(
                Curve::Line {
                    origin: DVec3::new(1.0, 2.0, 3.0),
                    dir: DVec3::new(0.0, 0.6, -0.8),
                },
                -2.0,
                5.0,
            ),
            Seg::new(Curve::Circle { frame, radius: 2.5 }, 0.3, 2.0),
            Seg::new(
                Curve::Ellipse {
                    frame,
                    major: 3.0,
                    minor: 1.0,
                },
                -1.0,
                4.0,
            ),
        ];
        for seg in &segs {
            let b = seg_box(seg).unwrap();
            for k in 0..=200 {
                let p = seg.at(k as f64 / 200.0);
                assert!(inside_box(&b, p), "{p} nicht in {b:?}");
            }
        }
        assert!(apart(
            &(DVec3::ZERO, DVec3::ONE),
            &(DVec3::splat(2.0), DVec3::splat(3.0)),
            0.5
        ));
        assert!(!apart(
            &(DVec3::ZERO, DVec3::ONE),
            &(DVec3::splat(1.2), DVec3::splat(3.0)),
            0.5
        ));
        let nan = DVec3::splat(f64::NAN);
        assert!(!apart(&(nan, nan), &(DVec3::ZERO, DVec3::ONE), 0.5));
    }
}
