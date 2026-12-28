//! Ecken im Stil „rollende Kugel“ (Spec §4.3, R7, P6): Zwei gerundete Kanten an einer Ecke
//! treffen sich an der Schnittkurve ihrer Flächen (Gehrung): bei spiegelgleicher Lage auf der
//! winkelhalbierenden Ebene (`miter_pair`), sonst allgemein (`miter_general`, K4); drei
//! Rundungen mit gleichem Radius an einer Ecke aus drei Ebenen bekommen
//! ein Kugelstück um den Punkt im Abstand r von allen drei Ebenen (auch bei schiefen Ecken,
//! Task 17; die Ebenen dürfen nur nicht fast parallel sein, `MIN_CORNER_DET`).
//!
//! Grenzen (bewusst): keine Ecken an Hautflächen (Freiformkanten, variabler Radius; abgelehnt
//! schon in `build.rs` mit `march::variable_corner`), keine Ecken aus drei Fasen, keine konkaven Kugelecken, keine Kugelecken an gekrümmten Flächen.
//!
//! Die Gehrung ist die Schnittmenge der einzeln gerundeten Körper (P6), wenn alle drei Kanten
//! konvex sind, sonst ihre Vereinigung bzw. an einspringenden Ecken umgekehrt. Sie gilt erst als
//! bewiesen, wenn die Abschlusskurve an Stützstellen auf beiden Rundungsflächen liegt. Treffen
//! eine konvexe und eine konkave gerundete Kante zusammen, bleibt es bei einer Meldung.

use super::analytic::{EdgeGeom, outward_sense};
use super::build::{
    CapLink, CapOn, CapPiece, END_SEARCH_FACTOR, EndCut, ON_CURVE_FACTOR, blend_tol, chain_loop,
    cut_with, cut_within, end_param, loop_patch, orient_outer, same_cut, three_faces,
};
use super::cap::{cap_between, within_section};
use super::chain::leaving_direction;
use super::error::BlendError;
use super::topo::role_label;
use super::topo::{edge_angle, edge_sides, face_name, vertex_edges};
use crate::boolean::{Piece, Seg};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, Solid, Vertex};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};

/// Kleinster Betrag der Determinante der drei Normalen: darunter schneiden sich die drei
/// Ebenen nicht sicher in einem Punkt.
const MIN_CORNER_DET: f64 = 1e-6;
/// Spielraum der Pol-Prüfung des Kugelstücks (Baryzentrische Koordinaten).
const POLE_MARGIN: f64 = 1e-6;
/// Newton-Schritte bis zum Treffpunkt zweier Berührkurven.
const MEET_STEPS: usize = 20;
/// Stützstellen je Abschlusskurve, an denen geprüft wird, dass sie auf der anderen Rundungsfläche
/// (Gehrung) bzw. auf der Kugel (Kugelstück) liegt.
const CORNER_PROBES: usize = 16;

/// Abschlüsse an einer Ecke: (Index der Kante, Ende statt Anfang?, Abschluss).
pub type CornerCuts = Vec<(usize, bool, EndCut)>;

/// Benannte Ablehnung an der Ecke der Flächen `faces`.
fn at_corner(solid: &Solid, faces: &[Id<Face>], msg: String) -> BlendError {
    BlendError::Corner(tr!(
        "kernel-blend-at-corner",
        faces = names(solid, faces),
        msg = msg
    ))
}

/// Namen der Flächen für Meldungen: „A“, „B“ und „C“.
fn names(solid: &Solid, faces: &[Id<Face>]) -> String {
    let n: Vec<String> = faces
        .iter()
        .map(|f| tr!("kernel-quoted", text = role_label(&face_name(solid, *f))))
        .collect();
    match n.split_last() {
        Some((last, rest)) if !rest.is_empty() => {
            tr!("kernel-names-and", rest = rest.join(", "), last = last)
        }
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// Liegt die Kurve an allen Stützstellen höchstens `weld` neben der Fläche? NaN gilt als „nicht“.
fn lies_on(seg: &Seg, surface: &Surface, weld: f64) -> bool {
    (0..=CORNER_PROBES).all(|k| {
        let p = seg.at(k as f64 / CORNER_PROBES as f64);
        surface.implicit(p).abs() <= weld
    })
}

/// Gehrung: zwei gerundete Kanten an einer Ecke mit drei Flächen, die dritte Kante bleibt.
pub fn miter_pair(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    (i, ei): (usize, bool),
    (j, ej): (usize, bool),
    tol: &Tolerance,
) -> Result<CornerCuts, BlendError> {
    let (gi, gj) = (&geoms[i], &geoms[j]);
    let faces = three_faces(solid, v)?;
    if gi.convex != gj.convex {
        return Err(at_corner(
            solid,
            &faces,
            tr!("kernel-corner-convex-concave"),
        ));
    }
    let fi = [gi.sides.a.face, gi.sides.b.face];
    let fj = [gj.sides.a.face, gj.sides.b.face];
    if fj.iter().filter(|f| fi.contains(f)).count() != 1
        || fi.iter().chain(&fj).any(|f| !faces.contains(f))
    {
        return Err(at_corner(
            solid,
            &faces,
            tr!("kernel-corner-no-common-face"),
        ));
    }
    // Die dritte, ungerundete Kante an der Ecke (zwischen den beiden nicht gemeinsamen Flächen).
    let third: Vec<_> = vertex_edges(solid, v)
        .into_iter()
        .filter(|&e| e != gi.rail.tip_edge(ei) && e != gj.rail.tip_edge(ej))
        .collect();
    let [third] = third.as_slice() else {
        return Err(BlendError::Corner(tr!(
            "kernel-corner-more-edges",
            faces = names(solid, &faces),
            n = third.len()
        )));
    };
    edge_sides(solid, *third, None)
        .and_then(|s| edge_angle(solid, *third, &s))
        .map_err(|_| {
            BlendError::Corner(tr!(
                "kernel-corner-third-not-sharp",
                faces = names(solid, &faces)
            ))
        })?;
    let vp = solid.vertices[v].point;
    let n = (leaving_direction(solid, gi.rail.tip_edge(ei), v)
        - leaving_direction(solid, gj.rail.tip_edge(ej), v))
    .normalize_or_zero();
    if !n.is_finite() || n == DVec3::ZERO {
        return Err(at_corner(
            solid,
            &faces,
            tr!("kernel-corner-same-direction"),
        ));
    }
    let plane = Surface::Plane {
        frame: Frame::from_origin_normal(vp, n),
    };
    let weld = ON_CURVE_FACTOR * blend_tol(solid, geoms, tol).linear;
    if let (Some((ia, ib, ci)), Some((ja, jb, cj))) = (
        cut_with(gi, ei, &plane, vp, tol),
        cut_with(gj, ej, &plane, vp, tol),
    ) && same_cut(&ci, &cj, weld)
        && lies_on(&ci, &gj.surface, weld)
        && lies_on(&cj, &gi.surface, weld)
    {
        return Ok(vec![
            (i, ei, EndCut::single(ia, ib, CapOn::Blend(j), ci, None)),
            (j, ej, EndCut::single(ja, jb, CapOn::Blend(i), cj, None)),
        ]);
    }
    let common = if fj.contains(&fi[0]) { fi[0] } else { fi[1] };
    let tip = |k: usize, end: bool| Tip {
        index: k,
        g: &geoms[k],
        end,
        common_a: geoms[k].sides.a.face == common,
    };
    miter_general(solid, &tip(i, ei), &tip(j, ej), vp, tol).ok_or_else(|| {
        BlendError::Corner(tr!(
            "kernel-corner-cannot-join",
            faces = names(solid, &faces)
        ))
    })
}

/// Ende einer Rundung an der Ecke; `common_a`: Ihre Seite A ist die Fläche, die beide Rundungen
/// gemeinsam haben.
struct Tip<'a> {
    index: usize,
    g: &'a EdgeGeom,
    end: bool,
    common_a: bool,
}

impl Tip<'_> {
    fn s_ref(&self) -> f64 {
        if self.end {
            self.g.range.1
        } else {
            self.g.range.0
        }
    }

    /// Berührkurve auf der gemeinsamen Fläche.
    fn near_contact(&self) -> &Curve {
        if self.common_a {
            &self.g.contact_a
        } else {
            &self.g.contact_b
        }
    }

    /// Berührkurve auf der eigenen anderen Fläche.
    fn far_contact(&self) -> &Curve {
        if self.common_a {
            &self.g.contact_b
        } else {
            &self.g.contact_a
        }
    }

    fn far_face(&self) -> Id<Face> {
        if self.common_a {
            self.g.sides.b.face
        } else {
            self.g.sides.a.face
        }
    }

    /// Abschluss aus Stücken von der gemeinsamen zur anderen Berührkurve.
    fn end_cut(&self, near: f64, far: f64, mut pieces: Vec<CapPiece>) -> EndCut {
        let (mut sa, mut sb) = (near, far);
        if !self.common_a {
            std::mem::swap(&mut sa, &mut sb);
            pieces.reverse();
            for p in &mut pieces {
                p.curve = p.curve.reversed();
            }
        }
        EndCut {
            sa,
            sb,
            pieces,
            at: None,
            links: [None, None],
            a_incoming: None,
        }
    }
}

/// Schnittpunkt zweier Kurven derselben Fläche nahe `sx` und `sy` (Newton auf dem kürzesten
/// Abstand; er ist am Schnittpunkt null).
pub(super) fn meet(cx: &Curve, sx: f64, cy: &Curve, sy: f64, weld: f64) -> Option<(f64, f64)> {
    let (mut s, mut t) = (sx, sy);
    for _ in 0..MEET_STEPS {
        let d = cx.point(s) - cy.point(t);
        let (u, v) = (cx.tangent(s), cy.tangent(t));
        let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
        let det = uu * vv - uv * uv;
        // Fast gleiche Richtung: kein sicherer Schnittpunkt.
        if det.is_nan() || det <= MIN_CORNER_DET * uu * vv {
            return None;
        }
        let (a, b) = (-d.dot(u), d.dot(v));
        s += (a * vv + b * uv) / det;
        t += (a * uv + b * uu) / det;
    }
    (cx.point(s).distance(cy.point(t)) <= weld).then_some((s, t))
}

/// Allgemeine Gehrung (K4): Die Rundungen enden an der Schnittkurve ihrer beiden Flächen. Sie
/// beginnt, wo sich die Berührkurven auf der gemeinsamen Fläche treffen, und endet, wo eine der
/// beiden Rundungen (`short`) ihre andere Fläche berührt. Von dort läuft die andere (`long`) auf
/// dieser Fläche weiter bis zur dritten Kante.
///
/// Haben alle drei Kanten dieselbe Art, ist das Ergebnis bei konvexen Kanten die Schnittmenge der
/// einzeln gerundeten Körper, bei konkaven ihre Vereinigung. An einer einspringenden Ecke (die
/// dritte Kante hat die andere Art) ist es umgekehrt; die Kurven sind dieselben.
fn miter_general(
    solid: &Solid,
    x: &Tip,
    y: &Tip,
    vp: DVec3,
    tol: &Tolerance,
) -> Option<CornerCuts> {
    let weld = ON_CURVE_FACTOR * tol.linear;
    let (nx, ny) = meet(
        x.near_contact(),
        x.s_ref(),
        y.near_contact(),
        y.s_ref(),
        weld,
    )?;
    let start = x.near_contact().point(nx);
    // Wo berührt eine der Rundungen ihre andere Fläche, noch auf der Rundung der anderen?
    let hit = |short: &Tip, long: &Tip| {
        let len = END_SEARCH_FACTOR * (short.g.reach + long.g.reach + tol.linear);
        let s = end_param(
            short.far_contact(),
            short.s_ref(),
            len,
            &long.g.surface,
            tol,
        )?;
        let q = short.far_contact().point(s);
        within_section(long.g, long.end, q, weld).then_some((s, q))
    };
    let (short, long, near_short, near_long, (far_short, q)) = match (hit(x, y), hit(y, x)) {
        (Some(h), None) => (x, y, nx, ny, h),
        (None, Some(h)) => (y, x, ny, nx, h),
        _ => return None,
    };
    // Vom Ende her gerechnet: Am Anfang berühren beide Rundungen dieselbe Fläche.
    let shared = cap_between(long.g, long.end, &short.g.surface, (q, start), vp, tol)?.reversed();
    if !(lies_on(&shared, &short.g.surface, weld) && lies_on(&shared, &long.g.surface, weld)) {
        return None;
    }
    let face = short.far_face();
    let surface = &solid.faces[face].surface;
    let len = END_SEARCH_FACTOR * (long.g.reach + tol.linear);
    let far_long = end_param(long.far_contact(), long.s_ref(), len, surface, tol)?;
    let r = long.far_contact().point(far_long);
    let rest = cap_between(long.g, long.end, surface, (q, r), vp, tol)?;
    let piece = |on: CapOn, curve: Seg| CapPiece { on, curve };
    let mut short_cut = short.end_cut(
        near_short,
        far_short,
        vec![piece(CapOn::Blend(long.index), shared.clone())],
    );
    // Auf der Fläche folgt nach der Berührkurve das Stück der langen Rundung.
    short_cut.links[usize::from(short.common_a)] = Some(CapLink {
        seg: rest.reversed(),
        on_side: true,
    });
    let long_cut = long.end_cut(
        near_long,
        far_long,
        vec![
            piece(CapOn::Blend(short.index), shared),
            piece(CapOn::Face(face), rest),
        ],
    );
    Some(vec![
        (short.index, short.end, short_cut),
        (long.index, long.end, long_cut),
    ])
}

/// Knick (K4): Zwei gerundete Kanten setzen sich an einer Ecke mit vier Flächen fort, je eine
/// ungerundete Kante trennt ihre Nachbarflächen auf jeder Seite (Trennfuge einer Verjüngung).
/// `None`: Die Ecke sieht anders aus.
///
/// Treffen sich die Berührkurven auf beiden Fugen, enden die Rundungen an einer gemeinsamen
/// Kurve. Sonst läuft die Rundung, die weiter in die Flächen reicht (`long`), über die Fuge hinaus
/// bis zur anderen: Jede Hälfte ist für sich gerundet, und auf den Flächen der anderen bleibt je
/// ein kleines Reststück.
pub fn kink_pair(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    x: (usize, bool),
    y: (usize, bool),
    tol: &Tolerance,
) -> Option<Result<CornerCuts, BlendError>> {
    let (gx, gy) = (&geoms[x.0], &geoms[y.0]);
    let tips = [gx.rail.tip_edge(x.1), gy.rail.tip_edge(y.1)];
    let between: Vec<Vec<Id<Face>>> = vertex_edges(solid, v)
        .into_iter()
        .filter(|e| !tips.contains(e))
        .map(|e| edge_faces(solid, e))
        .collect();
    let joined = |f: Id<Face>, g: Id<Face>| {
        f != g && between.iter().any(|b| b.contains(&f) && b.contains(&g))
    };
    let (xa, xb) = (gx.sides.a.face, gx.sides.b.face);
    let (ya, yb) = (gy.sides.a.face, gy.sides.b.face);
    // Liegt die Seite A der zweiten Rundung auf der Seite A der ersten?
    let same_way = joined(xa, ya) && joined(xb, yb);
    if between.len() != 2 || !(same_way || joined(xa, yb) && joined(xb, ya)) {
        return None;
    }
    let faces = [xa, xb, ya, yb];
    if gx.convex != gy.convex {
        let text = tr!("kernel-corner-convex-concave");
        return Some(Err(at_corner(solid, &faces, text)));
    }
    let vp = solid.vertices[v].point;
    let cuts = kink(solid, geoms, x, y, same_way, vp, tol);
    Some(cuts.ok_or_else(|| {
        BlendError::Corner(tr!(
            "kernel-corner-cannot-join",
            faces = names(solid, &faces)
        ))
    }))
}

/// Die Flächen an der Kante.
fn edge_faces(solid: &Solid, edge: Id<Edge>) -> Vec<Id<Face>> {
    let uses = |f: &Face| {
        let loops = std::iter::once(&f.outer).chain(&f.inner);
        loops.flat_map(|l| &l.half_edges).any(|h| h.edge == edge)
    };
    let all = solid.faces.iter();
    all.filter(|(_, f)| uses(f)).map(|(id, _)| id).collect()
}

/// Eine der beiden Rundungen am Knick. Seite 0 und 1 zählen für beide gleich.
struct Limb<'a> {
    index: usize,
    end: bool,
    g: &'a EdgeGeom,
    /// Ist Seite 0 ihre Seite A?
    a_first: bool,
    s_ref: f64,
}

impl Limb<'_> {
    fn on_a(&self, side: usize) -> bool {
        (side == 0) == self.a_first
    }

    fn contact(&self, side: usize) -> &Curve {
        if self.on_a(side) {
            &self.g.contact_a
        } else {
            &self.g.contact_b
        }
    }

    fn face(&self, side: usize) -> Id<Face> {
        if self.on_a(side) {
            self.g.sides.a.face
        } else {
            self.g.sides.b.face
        }
    }

    /// Wo die Berührkurve der Seite auf `surface` trifft.
    fn hit(&self, side: usize, surface: &Surface, tol: &Tolerance) -> Option<(f64, DVec3)> {
        let len = END_SEARCH_FACTOR * (self.g.reach + tol.linear);
        let s = end_param(self.contact(side), self.s_ref, len, surface, tol)?;
        Some((s, self.contact(side).point(s)))
    }

    /// Abschluss aus Stücken von Seite 0 nach Seite 1.
    fn end_cut(&self, at: [f64; 2], mut pieces: Vec<CapPiece>) -> EndCut {
        let [mut sa, mut sb] = at;
        if !self.a_first {
            std::mem::swap(&mut sa, &mut sb);
            pieces.reverse();
            for p in &mut pieces {
                p.curve = p.curve.reversed();
            }
        }
        EndCut {
            sa,
            sb,
            pieces,
            at: None,
            links: [None, None],
            a_incoming: None,
        }
    }
}

fn kink(
    solid: &Solid,
    geoms: &[EdgeGeom],
    x: (usize, bool),
    y: (usize, bool),
    same_way: bool,
    vp: DVec3,
    tol: &Tolerance,
) -> Option<CornerCuts> {
    let weld = ON_CURVE_FACTOR * tol.linear;
    let limb = |(index, end): (usize, bool), a_first: bool| {
        let g = &geoms[index];
        Limb {
            index,
            end,
            g,
            a_first,
            s_ref: if end { g.range.1 } else { g.range.0 },
        }
    };
    let (x, y) = (limb(x, true), limb(y, same_way));
    let surface = |l: &Limb, side: usize| &solid.faces[l.face(side)].surface;
    // Berührpunkte auf der Fuge und wie weit sie von der Ecke weg liegen.
    let on_seam = |l: &Limb, other: &Limb| -> Option<[(f64, DVec3); 2]> {
        let at = |side: usize| l.hit(side, surface(other, side), tol);
        Some([at(0)?, at(1)?])
    };
    let (px, py) = (on_seam(&x, &y)?, on_seam(&y, &x)?);
    let ahead = [0, 1].map(|k| px[k].1.distance(vp) - py[k].1.distance(vp));
    let meets = [0, 1].map(|k| px[k].1.distance(py[k].1) <= weld);
    let (long, short, reach, back) = if (0..2).all(|k| meets[k] || ahead[k] > 0.0) {
        (&x, &y, px, py)
    } else if (0..2).all(|k| meets[k] || ahead[k] < 0.0) {
        (&y, &x, py, px)
    } else {
        // Jede reicht auf einer anderen Seite weiter.
        return None;
    };
    // Wo die kurze Rundung an der langen endet.
    let stop = |k: usize| {
        if meets[k] {
            return Some(back[k]);
        }
        let (s, q) = short.hit(k, &long.g.surface, tol)?;
        within_section(long.g, long.end, q, weld).then_some((s, q))
    };
    let ends = [stop(0)?, stop(1)?];
    let on_long = |other: &Surface, from: DVec3, to: DVec3| {
        cap_between(long.g, long.end, other, (from, to), vp, tol)
    };
    let shared = on_long(&short.g.surface, ends[0].1, ends[1].1)?;
    if !(lies_on(&shared, &short.g.surface, weld) && lies_on(&shared, &long.g.surface, weld)) {
        return None;
    }
    // Reststück der langen Rundung auf der Fläche der kurzen, von der Fuge zur kurzen.
    let rest = |k: usize| -> Option<Option<Seg>> {
        if meets[k] {
            return Some(None);
        }
        let on = surface(short, k);
        let seg = on_long(on, reach[k].1, ends[k].1)?;
        (lies_on(&seg, on, weld) && lies_on(&seg, &long.g.surface, weld)).then_some(Some(seg))
    };
    let rests = [rest(0)?, rest(1)?];
    let piece = |on: CapOn, curve: Seg| CapPiece { on, curve };
    let mut pieces = vec![piece(CapOn::Blend(short.index), shared.clone())];
    if let Some(seg) = &rests[0] {
        pieces.insert(0, piece(CapOn::Face(short.face(0)), seg.clone()));
    }
    if let Some(seg) = &rests[1] {
        pieces.push(piece(CapOn::Face(short.face(1)), seg.reversed()));
    }
    let long_cut = long.end_cut([reach[0].0, reach[1].0], pieces);
    let mut short_cut = short.end_cut(
        [ends[0].0, ends[1].0],
        vec![piece(CapOn::Blend(long.index), shared)],
    );
    for (k, seg) in rests.into_iter().enumerate() {
        short_cut.links[usize::from(!short.on_a(k))] =
            seg.map(|seg| CapLink { seg, on_side: true });
    }
    Some(vec![
        (short.index, short.end, short_cut),
        (long.index, long.end, long_cut),
    ])
}

/// Punkt im Abstand `r` innerhalb aller drei Ebenen durch `vp` mit den Außennormalen `n`:
/// Lösung von `nₖ · S = nₖ · vp − r` (Cramer); `None`, wenn die Ebenen fast parallel sind.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn ball_center(n: [DVec3; 3], vp: DVec3, r: f64) -> Option<DVec3> {
    let det = n[0].dot(n[1].cross(n[2]));
    if !(det.abs() > MIN_CORNER_DET) {
        return None;
    }
    let d: Vec<f64> = n.iter().map(|x| x.dot(vp) - r).collect();
    let s = (n[1].cross(n[2]) * d[0] + n[2].cross(n[0]) * d[1] + n[0].cross(n[1]) * d[2]) / det;
    s.is_finite().then_some(s)
}

/// Baryzentrische Koordinaten von `d` in der Basis `n` (alle ≥ 0: `d` liegt im Kegel der drei
/// Normalen, also im Kugeldreieck der Ecke).
fn inside_cone(n: [DVec3; 3], d: DVec3) -> bool {
    let det = n[0].dot(n[1].cross(n[2]));
    let a = d.dot(n[1].cross(n[2])) / det;
    let b = n[0].dot(d.cross(n[2])) / det;
    let c = n[0].dot(n[1].cross(d)) / det;
    a > -POLE_MARGIN && b > -POLE_MARGIN && c > -POLE_MARGIN
}

/// Drei Rundungen mit gleichem Radius an einer Ecke aus drei Ebenen: jede Rundung endet an der
/// Ebene durch den Kugelmittelpunkt senkrecht zu ihrer Kante; dazwischen ein Kugelstück
/// („Ecke `index`“). Liefert die Abschlüsse, das Stück und seine geschätzte Volumenänderung.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn corner_three(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    list: &[(usize, bool)],
    index: usize,
    tol: &Tolerance,
) -> Result<(CornerCuts, Piece, f64), BlendError> {
    if list.len() != 3 {
        return Err(BlendError::Corner(tr!(
            "kernel-corner-rounded-count",
            n = list.len()
        )));
    }
    let faces = three_faces(solid, v)?;
    let mut radius: Option<f64> = None;
    let mut pairs: Vec<[Id<Face>; 2]> = Vec::with_capacity(3);
    for &(i, _) in list {
        let g = &geoms[i];
        let r = match g.surface {
            Surface::Cylinder { radius, .. } if g.analytic => radius,
            Surface::Plane { .. } if g.analytic => {
                return Err(at_corner(
                    solid,
                    &faces,
                    tr!("kernel-corner-three-chamfers"),
                ));
            }
            _ => {
                return Err(BlendError::Corner(tr!(
                    "kernel-corner-straight-only",
                    faces = names(solid, &[g.sides.a.face, g.sides.b.face])
                )));
            }
        };
        if !g.convex {
            return Err(BlendError::Corner(tr!(
                "kernel-corner-concave",
                faces = names(solid, &faces)
            )));
        }
        match radius {
            Some(r0) if !((r0 - r).abs() <= tol.linear) => {
                return Err(BlendError::Corner(tr!(
                    "kernel-corner-radii-differ",
                    faces = names(solid, &faces)
                )));
            }
            _ => radius = Some(r),
        }
        let mut pair = [g.sides.a.face, g.sides.b.face];
        pair.sort();
        if !pair.iter().all(|f| faces.contains(f)) || pairs.contains(&pair) {
            return Err(BlendError::Corner(tr!(
                "kernel-corner-edges-not-between",
                faces = names(solid, &faces)
            )));
        }
        pairs.push(pair);
    }
    let r = radius.ok_or_else(|| at_corner(solid, &faces, tr!("kernel-corner-blend-missing")))?;
    let mut n = [DVec3::ZERO; 3];
    for (k, f) in faces.iter().enumerate() {
        let face = &solid.faces[*f];
        let Surface::Plane { frame } = &face.surface else {
            return Err(BlendError::Corner(tr!(
                "kernel-corner-three-planes",
                face = role_label(&face_name(solid, *f))
            )));
        };
        n[k] = if face.same_sense { frame.z } else { -frame.z };
    }
    let vp = solid.vertices[v].point;
    let center = ball_center(n, vp, r)
        .ok_or_else(|| at_corner(solid, &faces, tr!("kernel-corner-no-point")))?;
    let weld = ON_CURVE_FACTOR * blend_tol(solid, geoms, tol).linear;
    let sphere_miss = || {
        BlendError::Corner(tr!(
            "kernel-corner-sphere-miss",
            faces = names(solid, &faces)
        ))
    };
    let mut cuts = Vec::with_capacity(3);
    for &(i, end) in list {
        let g = &geoms[i];
        let plane = Surface::Plane {
            frame: Frame::from_origin_normal(
                center,
                leaving_direction(solid, g.rail.tip_edge(end), v),
            ),
        };
        // Suchfenster bis zum Kugelmittelpunkt (spitze Ecken: Mittelpunkt weit von der Ecke).
        let reach = center.distance(vp);
        let (sa, sb, curve) = cut_within(g, end, &plane, vp, reach, tol).ok_or_else(|| {
            BlendError::Corner(tr!(
                "kernel-corner-sphere-no-end",
                faces = names(solid, &[g.sides.a.face, g.sides.b.face])
            ))
        })?;
        // Der Abschluss muss ein Bogen der Kugel sein (Kugelmitte auf der Rundungsachse).
        let on_sphere = (0..=CORNER_PROBES).all(|k| {
            let p = curve.at(k as f64 / CORNER_PROBES as f64);
            (p.distance(center) - r).abs() <= weld
        });
        if !on_sphere {
            return Err(sphere_miss());
        }
        cuts.push((i, end, EndCut::single(sa, sb, CapOn::Own, curve, None)));
    }
    // Kugel so legen, dass beide Pole außerhalb des Kugeldreiecks liegen.
    let z = [n[0] - n[1], n[1] - n[2], n[2] - n[0]]
        .into_iter()
        .map(|d| d.normalize())
        .find(|d| !inside_cone(n, *d) && !inside_cone(n, -*d))
        .ok_or_else(|| at_corner(solid, &faces, tr!("kernel-corner-no-pole-free")))?;
    let mid = (n[0] + n[1] + n[2]).normalize();
    let x = (mid - z * mid.dot(z)).normalize();
    let frame = Frame {
        origin: center,
        x,
        y: z.cross(x),
        z,
    };
    let surface = Surface::Sphere { frame, radius: r };
    let segs = chain_loop(
        cuts.iter()
            .flat_map(|(_, _, c)| c.segs().cloned())
            .collect(),
        weld,
    )
    .ok_or_else(sphere_miss)?;
    let m = center + mid * r;
    let same_sense = outward_sense(mid, m, vp, true);
    let outer = orient_outer(&surface, same_sense, segs);
    let piece = Piece {
        domain: loop_patch(&surface, same_sense, &outer),
        surface,
        same_sense,
        outer,
        holes: Vec::new(),
        tag: Some(FaceTag {
            origin: 0,
            role: format!("Ecke {index}"),
        }),
        source: None,
    };
    let volume = -corner_cell_volume(solid, geoms, v, list, &faces, n, center, r);
    Ok((cuts, piece, volume))
}

/// Entferntes Volumen im Eckstück, passend zu den Kantenschätzungen (`edge_volume`: Querschnitt
/// mal Weg zwischen den Abschlussebenen): Die Zelle zwischen den drei Flächen und den drei
/// Abschlussebenen durch den Kugelmittelpunkt `c` ist ein Sechsflach mit den Ecken `v`, den drei
/// Fußpunkten `v + αₑ·eₑ` auf den Kanten (`αₑ = (c − v)·eₑ`, vorzeichenbehaftet, `eₑ` von der
/// Ecke weg), den drei Berührpunkten `c + r·nᵢ` und `c`. Von `c` aus zerfällt es in drei
/// Pyramiden der Höhe r über den Vierecken in den Flächen; jedes Viereck besteht aus zwei
/// rechtwinkligen Dreiecken `½·αₑ·r·cot(θₑ/2)` (Abstand des Berührpunkts von der Kante,
/// θₑ = Innenwinkel der Kante). Jede Kante liegt in zwei Flächen:
/// `V = (r²/3)·Σₑ αₑ·cot(θₑ/2)`. Davon bleibt das Kugelstück mit dem Raumwinkel Ω des
/// Kugeldreiecks der Normalen (Van Oosterom–Strackee) übrig: `V − Ω·r³/3`. Bei rechtwinkligen
/// Ecken (α = r, cot 45° = 1, Ω = π/2) ist das `r³·(1 − π/6)`.
#[allow(clippy::too_many_arguments)]
fn corner_cell_volume(
    solid: &Solid,
    geoms: &[EdgeGeom],
    v: Id<Vertex>,
    list: &[(usize, bool)],
    faces: &[Id<Face>],
    n: [DVec3; 3],
    center: DVec3,
    r: f64,
) -> f64 {
    let vp = solid.vertices[v].point;
    let normal = |f: Id<Face>| faces.iter().position(|x| *x == f).map(|k| n[k]);
    let mut cell = 0.0;
    for &(i, end) in list {
        let g = &geoms[i];
        let (Some(na), Some(nb)) = (normal(g.sides.a.face), normal(g.sides.b.face)) else {
            continue;
        };
        // cot(θ/2) = tan(φ/2) mit φ = Winkel zwischen den Außennormalen = π − θ.
        let cot_half = na.cross(nb).length() / (1.0 + na.dot(nb));
        let alpha = (center - vp).dot(leaving_direction(solid, g.rail.tip_edge(end), v));
        cell += alpha * cot_half;
    }
    let det = n[0].dot(n[1].cross(n[2])).abs();
    let omega = 2.0 * det.atan2(1.0 + n[0].dot(n[1]) + n[1].dot(n[2]) + n[2].dot(n[0]));
    r * r / 3.0 * cell - omega * r * r * r / 3.0
}
