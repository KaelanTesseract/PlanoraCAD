use crate::geometry::{Curve, Surface, curve_is_freeform};
use crate::ids::Id;
use crate::topology::{
    Corners, Edge, EdgeUse, Face, Solid, UnionFind, Vertex, edge_pairs, edge_uses,
};
use planora_i18n::tr;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Tolerance};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

/// Toleranz (mm), mit der eine Ecke oder Kante auf einer Fläche liegt, wenn Freiformkurven oder
/// -flächen beteiligt sind (Annäherung von Schnittkurven, Spec N4).
pub const NURBS_EDGE_TOL: f64 = 1e-5;

/// Toleranz für „Kante liegt auf Fläche“: `tol.linear`, mit einer Freiformkurve oder -fläche als
/// Beteiligter mindestens [`NURBS_EDGE_TOL`].
pub fn edge_surface_tol(curve: &Curve, surface: &Surface, tol: &Tolerance) -> f64 {
    if curve_is_freeform(curve) {
        tol.linear.max(NURBS_EDGE_TOL)
    } else {
        point_surface_tol(surface, tol)
    }
}

/// Toleranz für „Punkt liegt auf Fläche“: `tol.linear`, bei Freiformflächen mindestens
/// [`NURBS_EDGE_TOL`].
pub fn point_surface_tol(surface: &Surface, tol: &Tolerance) -> f64 {
    if matches!(surface, Surface::Nurbs(_)) {
        tol.linear.max(NURBS_EDGE_TOL)
    } else {
        tol.linear
    }
}

/// Proben je Kurve in [`exact_on_quadrics`] (gleichmäßig im Parameterbereich, beide Enden
/// eingeschlossen); dazu kommt je Lücke zwischen zwei Proben ihr Mittelpunkt, zusammen
/// `2 · EXACT_CHECK_POINTS − 1` Stellen. Die Mittelpunkte fangen Abweichungen, die nur zwischen
/// zwei Proben wirken (belegt im Test `exact_on_quadrics_checks_between_the_samples`). Eine
/// gekennzeichnete Kante prüft `check_freeform_edges` danach nicht mehr; geprüft ist sie an
/// diesen Stellen, nicht stetig. Die exakten Schnittkurven haben höchstens `MAX_EXACT_POINTS`
/// (1024) Stützpunkte und liegen auch zwischen ihnen auf `0.5 · tol.linear`.
const EXACT_CHECK_POINTS: usize = 256;

/// Liegt die NURBS-Kurve `c` exakt auf beiden Flächen? Beide müssen Zylinder, Kegel oder Kugel
/// sein, und alle Prüfstellen der Kurve (siehe [`EXACT_CHECK_POINTS`]) liegen höchstens
/// `tol.linear` von beiden entfernt (echter Abstand, `|implicit|`). Damit erkennt der STEP-Import
/// eine exakte Schnittkante wieder, deren Kennzeichen `is_exact_quadric` die Datei nicht trägt.
pub fn exact_on_quadrics(c: &NurbsCurve, a: &Surface, b: &Surface, tol: &Tolerance) -> bool {
    let quadric = |s: &Surface| {
        matches!(
            s,
            Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. }
        )
    };
    if !quadric(a) || !quadric(b) {
        return false;
    }
    let (t0, t1) = c.domain();
    // Halbe Schritte: gerade Stellen sind die Proben, ungerade die Mittelpunkte dazwischen.
    let steps = 2 * (EXACT_CHECK_POINTS - 1);
    (0..=steps).all(|k| {
        let p = c.point(t0 + (t1 - t0) * k as f64 / steps as f64);
        // `<=` ist für NaN falsch: nicht endliche Punkte lehnen die Kurve ab.
        a.implicit(p).abs() <= tol.linear && b.implicit(p).abs() <= tol.linear
    })
}

/// Jede Kante mit Freiformkurve oder an einer Freiformfläche liegt auf dieser Fläche.
fn check_freeform_edges(solid: &Solid, tol: &Tolerance) -> Result<(), ValidationError> {
    for (fid, face) in solid.faces.iter() {
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                let e = &solid.edges[he.edge];
                let freeform =
                    curve_is_freeform(&e.curve) || matches!(face.surface, Surface::Nurbs(_));
                if !freeform {
                    continue;
                }
                let limit = edge_surface_tol(&e.curve, &face.surface, tol);
                let off = (0..=EDGE_CHECK_SECTIONS).any(|k| {
                    let t = e.t0 + (e.t1 - e.t0) * k as f64 / EDGE_CHECK_SECTIONS as f64;
                    // `implicit` ist nie NaN; ein nicht endlicher Punkt ergibt einen riesigen Wert.
                    face.surface.implicit(e.curve.point(t)).abs() > limit
                });
                if off {
                    return Err(ValidationError::EdgeOffSurface(
                        he.edge.index(),
                        fid.index(),
                    ));
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    EdgeUseCount(usize, usize),
    EdgeOrientation(usize),
    /// Die Benutzungen einer Kante mit mehr als zwei Flächen bilden keine getrennten
    /// Materialkeile (Flächen aufeinander, überlappende Keile, lose Fläche an der Kante).
    EdgeWedges(usize),
    OpenLoop(usize),
    EmptyLoop(usize),
    MissingPatch(usize),
    InvalidEulerCharacteristic(i64),
    ShellMembership(usize),
    EdgeOffSurface(usize, usize),
    HoleAcrossSeam(usize),
    /// Kante, deren Kurve nicht an ihren Eckpunkten endet.
    EdgeEnd(usize),
    /// Fläche, deren Ränder verkehrt herum laufen oder nicht ineinander liegen.
    LoopLayout(usize),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ValidationError::EdgeUseCount(e, n) => {
                tr!("kernel-validate-edge-use-count", edge = *e, n = *n)
            }
            ValidationError::EdgeOrientation(e) => {
                tr!("kernel-validate-edge-orientation", edge = *e)
            }
            ValidationError::EdgeWedges(e) => tr!("kernel-validate-edge-wedges", edge = *e),
            ValidationError::OpenLoop(fc) => tr!("kernel-validate-open-loop", face = *fc),
            ValidationError::EmptyLoop(fc) => tr!("kernel-validate-empty-loop", face = *fc),
            ValidationError::MissingPatch(fc) => tr!("kernel-validate-missing-patch", face = *fc),
            ValidationError::InvalidEulerCharacteristic(c) => {
                tr!("kernel-validate-euler", value = *c)
            }
            ValidationError::ShellMembership(fc) => tr!("kernel-validate-shell", face = *fc),
            ValidationError::EdgeOffSurface(e, fc) => {
                tr!("kernel-validate-edge-off-surface", edge = *e, face = *fc)
            }
            ValidationError::HoleAcrossSeam(fc) => tr!("kernel-validate-hole-seam", face = *fc),
            ValidationError::EdgeEnd(e) => tr!("kernel-validate-edge-end", edge = *e),
            ValidationError::LoopLayout(fc) => tr!("kernel-validate-loop-layout", face = *fc),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for ValidationError {}

/// So weit (mm) darf das Ende einer Kurve neben seinem Eckpunkt liegen. Der STEP-Leser verschweißt
/// Lücken bis 1e-3 mm; eigene Körper bleiben unter 1e-5 mm.
const EDGE_END_TOL: f64 = 2e-3;

/// Jede Kante beginnt und endet an ihren Eckpunkten. Ungültige Zahlen (NaN) sind nicht Sache dieser
/// Prüfung; sie meldet der STEP-Schreiber mit ihrem Ort.
fn check_ends(solid: &Solid) -> Result<(), ValidationError> {
    for (id, e) in solid.edges.iter() {
        let meets = |t: f64, v: Id<Vertex>| {
            let corner = solid.vertices.get(v);
            corner.is_some_and(|v| {
                let gap = e.curve.point(t).distance(v.point);
                gap <= EDGE_END_TOL || gap.is_nan()
            })
        };
        if !meets(e.t0, e.start) || !meets(e.t1, e.end) {
            return Err(ValidationError::EdgeEnd(id.index()));
        }
    }
    Ok(())
}

/// So viele Punkte je Kurve braucht der erste Blick auf die Ränder in [`check_loops`].
const FIRST_LOOK_POINTS: usize = 8;

/// Ränder ebener Flächen: Die äußere Schleife läuft gegen den Uhrzeigersinn, jedes Loch im Uhrzeigersinn.
/// Jedes Loch liegt in der äußeren Schleife und keines ganz in einem anderen.
///
/// Geprüft wird an abgetasteten Rändern, zuerst grob. Ein Befund gilt nur, wenn ihn die feinste Teilung
/// bestätigt: Dünne Gebilde liegen dichter beieinander als der Sehnenfehler der groben.
fn check_loops(solid: &Solid) -> Result<(), ValidationError> {
    use crate::boolean::uv::{MAX_ARC_REFINE, loop_points_refined};
    use crate::boolean::{Seg, face_geom, points_to_uv};
    let coarse = |lp: &Vec<Seg>| -> Vec<DVec3> {
        let points = |s: &Seg| match s.curve {
            Curve::Line { .. } => 1,
            _ => FIRST_LOOK_POINTS,
        };
        lp.iter()
            .flat_map(|s| (0..points(s)).map(|k| s.at(k as f64 / points(s) as f64)))
            .collect()
    };
    for (fid, face) in solid.faces.iter() {
        if !matches!(face.surface, Surface::Plane { .. }) {
            continue;
        }
        let g = face_geom(solid, fid);
        let wrong = |points: &dyn Fn(&Vec<Seg>) -> Vec<DVec3>| {
            let polys: Vec<Vec<DVec2>> = g
                .loops
                .iter()
                .map(|lp| points_to_uv(&g.surface, g.same_sense, &points(lp)))
                .collect();
            wrong_way(&polys, g.same_sense) || wrong_place(&polys)
        };
        if wrong(&coarse) && wrong(&|lp| loop_points_refined(lp, MAX_ARC_REFINE)) {
            return Err(ValidationError::LoopLayout(fid.index()));
        }
    }
    Ok(())
}

/// Umschließt eine Schleife ihre Fläche verkehrt herum? Schlitze ohne Inhalt haben keine Richtung.
fn wrong_way(polys: &[Vec<DVec2>], same_sense: bool) -> bool {
    use crate::boolean::uv::oriented_area;
    polys.iter().enumerate().any(|(i, p)| {
        let length: f64 = (0..p.len())
            .map(|k| p[k].distance(p[(k + 1) % p.len()]))
            .sum();
        let area = oriented_area(p, same_sense);
        let inward = if i == 0 { area } else { -area };
        inward < -length * EDGE_END_TOL
    })
}

/// Liegt ein Loch ganz außerhalb der äußeren Schleife oder ganz in einem anderen Loch?
fn wrong_place(polys: &[Vec<DVec2>]) -> bool {
    use crate::boolean::uv::winding;
    let Some((outer, holes)) = polys.split_first() else {
        return false;
    };
    let boxes: Vec<(DVec2, DVec2)> = holes
        .iter()
        .map(|p| {
            p.iter()
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| {
                    (lo.min(*q), hi.max(*q))
                })
        })
        .collect();
    holes.iter().enumerate().any(|(i, hole)| {
        !hole.iter().any(|q| winding(outer, *q) != 0)
            || holes.iter().enumerate().any(|(j, other)| {
                let fits = boxes[i].0.cmpgt(boxes[j].0).all() && boxes[i].1.cmplt(boxes[j].1).all();
                i != j && fits && hole.iter().all(|q| winding(other, *q) != 0)
            })
    })
}

/// Spielraum (Anteil der Periode), um den ein Loch über den Nahtrand der äußeren Schleife ragen
/// darf, ohne als „über die Naht“ zu gelten: deckt Rundungsfehler der Rückrechnung auf Parameter
/// ab (bei einem Zylinder r = 3 etwa 1,9e-5 mm am Umfang, also unter der Knotentoleranz der
/// Booleschen Operationen); echte Überschreitungen sind viel größer. Bekannte Grenze: Der
/// Spielraum ist relativ zur Periode, nicht zur Länge. Bei Radien unter etwa 0,16 mm ist er
/// kürzer als `tol.linear` (1e-6 mm); ein Loch, das die Naht nur innerhalb der Modelltoleranz
/// berührt, würde dort schon abgelehnt (nicht beobachtet).
const SEAM_MARGIN_REL: f64 = 1e-6;

/// Grenze, ab der eine Schleife eine ganze Periode überspannt (Anteil der Periode).
const FULL_PERIOD_REL: f64 = 1e-9;

/// Löcher periodischer Flächen liegen innerhalb der Naht: Überspannt die äußere Schleife einer
/// Fläche in einer geschlossenen Richtung eine ganze Periode (sie läuft an der Naht entlang, wie
/// der Mantel eines Zylinders oder einer Kugel mit ungeteilter Nahtkante), muss jedes Loch, um
/// ganze Perioden verschoben, zwischen den beiden Nahträndern liegen. Ein Loch, das über die Naht
/// reicht (die Naht wäre beim Verschneiden zu teilen gewesen), ergibt eine Fläche, die sich im
/// Parameterraum nicht beschreiben und nicht vernetzen lässt.
///
/// Bewusst eng: Geprüft werden nur Löcher mit einer Ausdehnung unter einer Periode an äußeren
/// Schleifen über eine ganze Periode; Kreuzungen von Schleifen ohne Naht werden nicht gesucht (die
/// abgetasteten Polygone liegen bei dünnen Gebilden dichter beieinander als ihr Sehnenfehler).
fn check_holes_within_seams(solid: &Solid) -> Result<(), ValidationError> {
    use crate::boolean::{face_geom, loop_points, points_to_uv};
    for (fid, face) in solid.faces.iter() {
        if face.inner.is_empty() {
            continue;
        }
        let periods = [face.surface.u_period(), face.surface.v_period()];
        if periods.iter().all(Option::is_none) {
            continue;
        }
        let g = face_geom(solid, fid);
        let polys: Vec<Vec<planora_math::DVec2>> = g
            .loops
            .iter()
            .map(|lp| points_to_uv(&g.surface, g.same_sense, &loop_points(lp)))
            .collect();
        for (axis, period) in periods.into_iter().enumerate() {
            let Some(t) = period.filter(|t| t.is_finite() && *t > 0.0) else {
                continue;
            };
            let extent = |poly: &[planora_math::DVec2]| {
                poly.iter()
                    .map(|p| if axis == 0 { p.x } else { p.y })
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    })
            };
            let (o0, o1) = extent(&polys[0]);
            let spans_period = o1 - o0 >= t * (1.0 - FULL_PERIOD_REL);
            if !spans_period {
                continue;
            }
            let margin = SEAM_MARGIN_REL * t;
            for hole in &polys[1..] {
                let (h0, h1) = extent(hole);
                let below_period = h1 - h0 < t * (1.0 - FULL_PERIOD_REL);
                if !below_period {
                    continue;
                }
                let inside = (-2..=2).any(|k| {
                    let s = f64::from(k) * t;
                    h0 + s >= o0 - margin && h1 + s <= o1 + margin
                });
                if !inside {
                    return Err(ValidationError::HoleAcrossSeam(fid.index()));
                }
            }
        }
    }
    Ok(())
}

/// Zahl der Abschnitte, an deren Grenzen eine Kante mit Freiformbeteiligung auf ihrer Fläche
/// geprüft wird (Enden eingeschlossen).
const EDGE_CHECK_SECTIONS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    /// Zahl der Ecken, die von mindestens einer Kante benutzt werden.
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    /// Zahl der inneren Schleifen (Löcher in Flächen).
    pub inner_loops: usize,
    /// Zahl der „Henkel“ (Torus = 1). Mit Klemmkanten oder -ecken: Summe über die Bereiche, die
    /// sich beim gedanklichen Aufschneiden dort ergeben.
    pub genus: usize,
    /// Zahl der Kanten mit mehr als zwei Benutzungen ([`nonmanifold_edges`]).
    ///
    /// [`nonmanifold_edges`]: crate::topology::nonmanifold_edges
    pub nonmanifold_edges: usize,
    /// Zahl der Ecken, an denen sich Bereiche nur punktförmig berühren
    /// ([`nonmanifold_vertices`]).
    ///
    /// [`nonmanifold_vertices`]: crate::topology::nonmanifold_vertices
    pub nonmanifold_vertices: usize,
}

/// Euler-Poincaré einer Schale; liefert ihre Henkelzahl und trägt ihre Ecken in `used` ein.
///
/// Klemmkanten und -ecken werden gedanklich aufgeschnitten: An einer Kante mit 2k Benutzungen
/// bleiben je zwei Flächen desselben Materialkeils verbunden ([`edge_pairs`]; gibt es keine
/// solche Paarung, ist das [`ValidationError::EdgeWedges`]), die Kante zählt k-mal. Eine Ecke zählt so oft, wie die Flächenwinkel um sie in Fächer zerfallen, die über
/// die verbundenen Kanten zusammenhängen. Für die so entstehenden geschlossenen Bereiche (Zahl B)
/// gilt V − E + F − R = 2B − 2g. Ohne Klemmstellen ist B = 1, und es ist die bisherige Formel.
///
/// Fehler ([`ValidationError::InvalidEulerCharacteristic`] mit V − E + F − R nach dem
/// Aufschneiden): Die Schale hängt nicht über gemeinsame Kanten oder Ecken zusammen, eine Kante
/// wird innerhalb der Schale ungleich benutzt (ihre übrigen Flächen liegen in einer anderen
/// Schale). Die Prüfung „2B − (V − E + F − R) gerade und ≥ 0“ bleibt als Absicherung; bei
/// geschlossenen Schleifen und ausgeglichenen Kanten ist sie immer erfüllt (das Aufschneiden
/// ergibt geschlossene, orientierbare Flächen). Eine leere Schale hat keinen Henkel.
fn shell_genus(
    solid: &Solid,
    faces: &[Id<Face>],
    used: &mut HashSet<Id<Vertex>>,
) -> Result<usize, ValidationError> {
    if faces.is_empty() {
        return Ok(0);
    }
    let pos: HashMap<Id<Face>, usize> = faces.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    let mut uses: BTreeMap<Id<Edge>, Vec<EdgeUse>> = BTreeMap::new();
    let mut rings = 0i64;
    // Zusammenhang über gemeinsame Kanten oder Ecken.
    let mut touch = UnionFind::new(faces.len());
    let mut first_at: HashMap<Id<Vertex>, usize> = HashMap::new();
    for (i, &fid) in faces.iter().enumerate() {
        let face = &solid.faces[fid];
        rings += face.inner.len() as i64;
        for (li, lp) in std::iter::once(&face.outer)
            .chain(face.inner.iter())
            .enumerate()
        {
            // Eckenschleife: Ecke und Ring zählen, die Kante wird beim Aufschneiden zum Punkt
            // (keine Kante, keine Verbindung zu anderen Flächen über Kanten).
            let point = solid.is_vertex_loop(lp);
            for (hi, he) in lp.half_edges.iter().enumerate() {
                if !point {
                    uses.entry(he.edge).or_default().push((fid, li, hi));
                }
                let e = &solid.edges[he.edge];
                for v in [e.start, e.end] {
                    let j = *first_at.entry(v).or_insert(i);
                    touch.union(i, j);
                }
            }
        }
    }
    used.extend(first_at.keys().copied());

    let corners = Corners::of_faces(solid, faces.iter().copied());
    let mut fans = UnionFind::new(corners.len());
    let mut sheets = UnionFind::new(faces.len());
    let mut cut_edges = 0i64;
    let mut balanced = true;
    for (&eid, us) in &uses {
        let forward = us
            .iter()
            .filter(|&&u| solid.half_edge_at(u).forward)
            .count();
        if 2 * forward != us.len() {
            balanced = false;
            continue;
        }
        cut_edges += (us.len() / 2) as i64;
        let pairs = edge_pairs(solid, eid, us).ok_or(ValidationError::EdgeWedges(eid.index()))?;
        for [a, b] in pairs {
            let (ua, ub) = (us[a], us[b]);
            fans.union(corners.at_end(ua), corners.at_start(ub));
            fans.union(corners.at_start(ua), corners.at_end(ub));
            sheets.union(pos[&ua.0], pos[&ub.0]);
        }
    }
    let n_fans = fans.groups(0..corners.len()) as i64;
    let n_sheets = sheets.groups(0..faces.len()) as i64;
    let characteristic = n_fans - cut_edges + faces.len() as i64 - rings;
    let twice_genus = 2 * n_sheets - characteristic;
    if !balanced || touch.groups(0..faces.len()) != 1 || twice_genus < 0 || twice_genus % 2 != 0 {
        return Err(ValidationError::InvalidEulerCharacteristic(characteristic));
    }
    Ok((twice_genus / 2) as usize)
}

/// Prüft Topologie und Orientierung. Dass die Normalen nach außen zeigen, wird nicht hier,
/// sondern in `planora-mesh` über ein positives Volumen geprüft (für Freiformflächen genauso).
///
/// Ist eine Freiformkurve oder -fläche beteiligt, wird zusätzlich geprüft, dass jede Kante auf
/// den Flächen liegt, die sie begrenzt (Abstand höchstens [`edge_surface_tol`], also
/// [`NURBS_EDGE_TOL`]); rein analytische Körper werden wie bisher nur topologisch geprüft.
///
/// Jede Schale wird für sich geprüft: Zwei gespeicherte Schalen, die sich nur an einer Ecke
/// berühren, gelten weiter als gültig (keine Prüfung über Schalengrenzen hinweg); neue Ergebnisse
/// fassen solche Flächen nach [`connected_shells`](crate::topology::connected_shells) in eine
/// Schale.
///
/// Mit der Standardtoleranz; [`validate_with`] nimmt die Toleranz des Kernels.
pub fn validate(solid: &Solid) -> Result<ValidationReport, ValidationError> {
    validate_with(solid, &Tolerance::default())
}

/// Schlitze und Eckenschleifen (TP 5a) brauchen einen anliegenden Körper: Eine Kante, die nur
/// eine einzige Ebene benutzt (hin und zurück), ist ein frei stehender Schlitz; die Ecke einer
/// Eckenschleife muss eine echte Kante einer anderen Fläche berühren. Sonst `EdgeUseCount`.
fn check_slits_and_vertex_loops(solid: &Solid) -> Result<(), ValidationError> {
    // Erste Fläche und ob weitere Flächen dazukommen, je Kante und je Ecke (echte Kanten).
    let mut edge_faces: Vec<Option<(Id<Face>, bool)>> = vec![None; solid.edges.len()];
    let mut vertex_faces: Vec<Option<(Id<Face>, bool)>> = vec![None; solid.vertices.len()];
    let note = |slot: &mut Option<(Id<Face>, bool)>, fid: Id<Face>| match slot {
        Some((first, single)) => *single &= *first == fid,
        None => *slot = Some((fid, true)),
    };
    for (fid, face) in solid.faces.iter() {
        for lp in std::iter::once(&face.outer).chain(&face.inner) {
            if solid.is_vertex_loop(lp) {
                continue;
            }
            for he in &lp.half_edges {
                note(&mut edge_faces[he.edge.index()], fid);
                let e = &solid.edges[he.edge];
                for v in [e.start, e.end] {
                    if let Some(slot) = vertex_faces.get_mut(v.index()) {
                        note(slot, fid);
                    }
                }
            }
        }
    }
    for (fid, face) in solid.faces.iter() {
        let plane = matches!(face.surface, Surface::Plane { .. });
        for lp in std::iter::once(&face.outer).chain(&face.inner) {
            if solid.is_vertex_loop(lp) {
                let e = lp.half_edges[0].edge;
                let v = solid.edges[e].start;
                let touched = vertex_faces
                    .get(v.index())
                    .copied()
                    .flatten()
                    .is_some_and(|(first, single)| !single || first != fid);
                if !touched {
                    return Err(ValidationError::EdgeUseCount(e.index(), 1));
                }
                continue;
            }
            if !plane {
                continue;
            }
            for he in &lp.half_edges {
                if edge_faces[he.edge.index()].is_some_and(|(_, single)| single) {
                    return Err(ValidationError::EdgeUseCount(he.edge.index(), 2));
                }
            }
        }
    }
    Ok(())
}

/// Wie [`validate`], mit vorgegebener Toleranz für die Lage der Kanten auf Freiformflächen
/// ([`edge_surface_tol`]; die topologischen Prüfungen brauchen keine).
pub fn validate_with(solid: &Solid, tol: &Tolerance) -> Result<ValidationReport, ValidationError> {
    let n_edges = solid.edges.len();
    let mut forward = vec![0usize; n_edges];
    let mut backward = vec![0usize; n_edges];
    // Benutzungen als Eckenschleife (siehe `Solid::is_vertex_loop`).
    let mut as_vertex_loop = vec![0usize; n_edges];
    let mut inner_loops = 0;

    for (fid, face) in solid.faces.iter() {
        if !matches!(face.surface, Surface::Plane { .. }) && face.patch.is_none() {
            return Err(ValidationError::MissingPatch(fid.index()));
        }
        inner_loops += face.inner.len();
        for (li, lp) in std::iter::once(&face.outer)
            .chain(face.inner.iter())
            .enumerate()
        {
            if lp.half_edges.is_empty() {
                return Err(ValidationError::EmptyLoop(fid.index()));
            }
            // Ein Schlitz (TP 5a) umschließt ebenso nichts. Nur auf Ebenen: Auf gekrümmten
            // Flächen sieht eine Schleife allein aus einer Naht hin und zurück gleich aus.
            if li == 0 && matches!(face.surface, Surface::Plane { .. }) && lp.is_slit() {
                return Err(ValidationError::EmptyLoop(fid.index()));
            }
            // Eine Eckenschleife umschließt nichts: als äußere Schleife bliebe keine Fläche.
            if solid.is_vertex_loop(lp) {
                if li == 0 {
                    return Err(ValidationError::EmptyLoop(fid.index()));
                }
                as_vertex_loop[lp.half_edges[0].edge.index()] += 1;
                continue;
            }
            for (i, he) in lp.half_edges.iter().enumerate() {
                if he.forward {
                    forward[he.edge.index()] += 1;
                } else {
                    backward[he.edge.index()] += 1;
                }
                let next = lp.half_edges[(i + 1) % lp.half_edges.len()];
                if solid.half_edge_end(*he) != solid.half_edge_start(next) {
                    return Err(ValidationError::OpenLoop(fid.index()));
                }
            }
        }
    }

    // Jede Kante wird gerade oft und mindestens zweimal benutzt, ebenso oft vorwärts wie
    // rückwärts: zwei Flächen an einer gewöhnlichen Kante, 2k an einer Klemmkante, an der sich
    // k Materialkeile berühren.
    for e in 0..n_edges {
        let total = forward[e] + backward[e];
        // Die Kante einer Eckenschleife gehört genau dieser einen Schleife.
        if as_vertex_loop[e] > 0 {
            if as_vertex_loop[e] != 1 || total != 0 {
                return Err(ValidationError::EdgeUseCount(e, total + as_vertex_loop[e]));
            }
            continue;
        }
        if total < 2 || !total.is_multiple_of(2) {
            return Err(ValidationError::EdgeUseCount(e, total));
        }
        if forward[e] != backward[e] {
            return Err(ValidationError::EdgeOrientation(e));
        }
    }
    check_slits_and_vertex_loops(solid)?;
    // Mehr als zwei Benutzungen: Die Flächen müssen sich um die Kante zu getrennten
    // Materialkeilen ordnen (keine aufeinanderliegenden Flächen, keine überlappenden Keile,
    // keine lose Fläche).
    for (e, us) in edge_uses(solid).iter().enumerate() {
        if us.len() > 2 && edge_pairs(solid, solid.edges.nth(e), us).is_none() {
            return Err(ValidationError::EdgeWedges(e));
        }
    }

    check_freeform_edges(solid, tol)?;

    // Euler-Poincaré je Schale: V − E + F − R = 2 − 2g (Henkel g); ohne Schalen gilt das Solid
    // als eine Schale.
    let shell_faces: Vec<Vec<Id<Face>>> = if solid.shells.is_empty() {
        vec![solid.faces.iter().map(|(id, _)| id).collect()]
    } else {
        solid.shells.iter().map(|s| s.faces.clone()).collect()
    };
    // Jede Fläche gehört zu genau einer Schale.
    let mut membership = vec![0usize; solid.faces.len()];
    for &fid in shell_faces.iter().flatten() {
        match membership.get_mut(fid.index()) {
            Some(m) => *m += 1,
            None => return Err(ValidationError::ShellMembership(fid.index())),
        }
    }
    if let Some(f) = membership.iter().position(|&m| m != 1) {
        return Err(ValidationError::ShellMembership(f));
    }
    let mut total_genus = 0usize;
    let mut used_all: HashSet<Id<Vertex>> = HashSet::new();
    for faces in &shell_faces {
        total_genus += shell_genus(solid, faces, &mut used_all)?;
    }

    check_ends(solid)?;
    check_loops(solid)?;
    check_holes_within_seams(solid)?;

    Ok(ValidationReport {
        vertices: used_all.len(),
        edges: n_edges,
        faces: solid.faces.len(),
        inner_loops,
        genus: total_genus,
        nonmanifold_edges: crate::topology::nonmanifold_edges(solid).len(),
        nonmanifold_vertices: crate::topology::nonmanifold_vertices(solid).len(),
    })
}
