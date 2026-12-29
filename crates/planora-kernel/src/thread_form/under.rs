//! Gewinde unter vorstehendem Material: Nase, Feder, schmaler Kopf, glatte Übergänge an einem
//! Langbolzen oder einer gerundeten Kante.
//!
//! Fusion schneidet die Gänge dort unsichtbar durch (gemessen, T-B12 und T-C5): Die Nut läuft ringsum
//! wie an einer freien Wand, und wo Material über ihr steht, bleibt eine Decke auf der Zylinderfläche.
//!
//! Der Körper entsteht ohne Schnitt. Das Gewinde wird an einer freien Säule (im Loch: Hülse)
//! aufgebaut, deren Mantel und Stirnen auf der Wand und ihren Enden liegen. Zusammengenäht werden
//! danach
//!
//! - die Flächen des Körpers außer der Wand und dem, was seine Stirnen in der Säule haben,
//! - Flanken und Grund des Gewindes,
//! - Spitze und Stirnen des Gewindes, soweit dort vorher Wand oder Stirn frei lag,
//! - die Decken: der übrige Mantel und die übrigen Stirnen über der Nut, umgedreht.
//!
//! Voraussetzung ist, dass der Körper zwischen Spitze und Grund ringsum voll ist. Mit Nuten oder
//! Querlöchern geht es nicht.

use super::build::{END_ROLE, raised, tag};
use super::insert::insert_in_front;
use super::trimmed::{
    CREST, CutWall, MARGIN, OWN, SEAM_ANGLE, from_boolean, own_index, points, prism, provisional,
    rejoined, resized_with, same_plane, source, trim,
};
use super::{ThreadCut, ThreadForm, ThreadFormError};
use crate::boolean::{
    BoolOp, BooleanError, Class, Containment, FaceGeom, Location, Piece, Seg, Side,
    boolean_cancellable, budget, face_geom, interior_point, pipeline_tol, point_in_face,
    seg_intersections, select_piece, sew, solid_contains, split_face,
};
use crate::face_ops::detail::Details;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, Solid, edge_uses};
use crate::validate::validate_with;
use planora_math::{DVec3, Frame, Tolerance};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

/// So weit (mm) neben Wand und Stirn wird gefragt, ob dort Material steht.
const BESIDE: f64 = 1e-3;
/// So weit (mm) reicht der Ring, der eine Wand abdreht, über sie hinaus.
const TURNED: f64 = 1.0;
/// So weit (mm) neben einer Ecke gilt ein flacher Schnittpunkt als diese Ecke.
const CORNER: f64 = 2e-3;

/// Gewinde an der Wand, zu der `face` gehört, auch wenn in ihrem Bereich Material vorsteht.
pub(super) fn insert_under(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let sized;
    let (solid, face, cut) = if cut.form.surplus(wall.radius, wall.inward, tol)? > tol.linear {
        // Was an der Wand ansetzt, wandert mit.
        let (body, face, cut) = resized_with(solid, face, cut, tol, |wall, marked, distance| {
            outline_moved(wall, marked, distance, tol, cancel)
        })?;
        sized = body;
        (&sized, face, cut)
    } else {
        (solid, face, *cut)
    };
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    if meets_thread(&wall, &cut, tol)? {
        return Err(ThreadFormError::Neighbour);
    }
    check_full(solid, &wall, &cut.form, tol, cancel)?;

    let around = 2.0 * cut.form.root.max(wall.radius);
    let radii = if wall.inward {
        vec![around, wall.radius]
    } else {
        vec![wall.radius]
    };
    let column = prism(radii, &turned(&wall, wall.low), wall.high - wall.low, tol)?;
    let is_wall = |f: &Face| {
        matches!(f.surface, Surface::Cylinder { radius, .. }
            if (radius - wall.radius).abs() <= tol.linear)
    };
    let (bare, _) = column
        .faces
        .iter()
        .find(|(_, f)| is_wall(f))
        .ok_or_else(|| trim(""))?;
    let threaded = insert_in_front(&column, bare, &cut, tol, cancel)?;

    let _scope = budget::Scope::start(None, cancel);
    let ptol = pipeline_tol(tol, true);
    let glue = Glue {
        body: geoms(solid),
        solid,
        wall: &wall,
        root: cut.form.root,
        tol: &ptol,
    };
    let mut pieces: Vec<Piece> = Vec::new();
    let mut spent = vec![false; solid.faces.len()];
    let mut used = vec![false; threaded.faces.len()];
    for (id, carrier) in column.faces.iter() {
        let outside = matches!(carrier.surface, Surface::Cylinder { .. }) && !is_wall(carrier);
        let on_carrier = |f: &Face| same_carrier(f, carrier, tol);
        let mine: Vec<usize> = if outside {
            Vec::new()
        } else if is_wall(carrier) {
            wall.pieces.iter().map(|p| p.index()).collect()
        } else {
            indices(solid, &on_carrier)
        };
        let new = indices(&threaded, &on_carrier);
        for i in &new {
            used[*i] = true;
        }
        if outside {
            continue;
        }
        for i in &mine {
            spent[*i] = true;
        }
        glue.join(
            &face_geom(&column, id),
            &mine,
            (&threaded, &new),
            &mut pieces,
        )?;
    }
    for (i, geom) in glue.body.iter().enumerate().filter(|(i, _)| !spent[*i]) {
        pieces.extend(glue.whole(geom, Some(provisional(OWN, i)))?);
    }
    let new = geoms(&threaded);
    for (geom, _) in new.iter().zip(&used).filter(|(_, used)| !**used) {
        pieces.extend(glue.whole(geom, geom.tag.clone())?);
    }
    budget::check().map_err(from_boolean)?;
    let sewn = sew(pieces, tol).map_err(from_boolean)?;
    let mut result = rejoined(sewn, tol);
    for id in result.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut result.faces[id];
        if let Some(i) = source(face) {
            face.tag = solid.faces[i].tag.clone();
        }
    }
    validate_with(&result, tol).map_err(trim)?;
    Ok(result)
}

/// Bringt die Wand auf Maß. Was glatt an sie anschließt, wandert mit, am Langbolzen der ganze Umriss.
/// Geht das nicht, weil am Ende der Wand ein Kopf übersteht, wird sie abgedreht.
pub(super) fn outline_moved(
    wall: &CutWall<'_>,
    marked: &Solid,
    distance: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let details = Details::find(marked, tol);
    let mut chain: Vec<Id<Face>> = wall.pieces.clone();
    let mut followers: HashSet<usize> = wall.rim().iter().map(|(_, at)| at.0.index()).collect();
    let mut next = 0;
    while next < chain.len() {
        let more = details.smooth_neighbours(chain[next]);
        chain.extend(more.filter(|f| !chain.contains(f)).collect::<Vec<_>>());
        next += 1;
    }
    for uses in edge_uses(marked) {
        if uses.iter().any(|u| chain.contains(&u.0)) {
            followers.extend(uses.iter().map(|u| u.0.index()));
        }
    }
    let pieces: HashSet<usize> = wall.pieces.iter().map(|p| p.index()).collect();
    match wall.moved_faces(marked, (&pieces, distance), &followers, tol, cancel) {
        Err(ThreadFormError::Cancelled) => Err(ThreadFormError::Cancelled),
        Err(e) if wall.inward => Err(e),
        Err(e) => turned_down(wall, marked, distance, tol, cancel)?.ok_or(e),
        done => done,
    }
}

/// Bringt eine glatte Wand neben Gängen auf Maß, ohne diese anzufassen: Ein Ring trägt auf oder nimmt
/// weg, um `distance` aus dem Körper heraus. An den Gängen bleibt eine Stufe (Fusion, gemessen an M10x1
/// neben M10x1,5, T-C5). Nur für Wände, die ringsum laufen und an Ebenen quer zur Achse oder an der
/// Spitze eines Gangs enden.
pub(super) fn resized_beside(
    marked: &Solid,
    faces: &[Id<Face>],
    distance: f64,
    tol: &Tolerance,
    cancel: &AtomicBool,
) -> Result<Solid, ThreadFormError> {
    let first = faces.first().ok_or(ThreadFormError::Wall)?;
    let wall = CutWall::new(marked, *first, tol).ok_or(ThreadFormError::Wall)?;
    let unsuitable = || trim("");
    if !faces.iter().all(|f| wall.pieces.contains(f)) {
        return Err(unsuitable());
    }
    let ends = [wall.low, wall.high];
    for (edge, at) in wall.rim() {
        let level = ends.iter().any(|z| wall.is_at(edge, *z, tol));
        let beside = &marked.faces[at.0];
        let same = matches!(beside.surface, Surface::Cylinder { radius, .. }
            if (radius - wall.radius).abs() <= tol.linear);
        if !level || !(same || wall.is_across(beside, tol)) {
            return Err(unsuitable());
        }
    }
    let [low, high] = ends;
    let size = wall.beyond(distance);
    let margin = MARGIN * wall.radius;
    let grows = distance > 0.0;
    let other = wall.beyond(if grows { -margin } else { margin });
    let ring = |[a, b]: [f64; 2], [z0, z1]: [f64; 2]| {
        prism(vec![a.max(b), a.min(b)], &turned(&wall, z0), z1 - z0, tol)
    };
    if size.min(other) <= tol.linear {
        return Err(unsuitable());
    }
    // Im neuen Material oder in dem, was wegfällt, darf nichts anderes stehen.
    let clear = wall.beyond(BESIDE.min(0.1 * distance.abs()));
    let far = if grows { size } else { other };
    let zone = ring([clear, far], [low + BESIDE, high - BESIDE])?;
    match boolean_cancellable(marked, &zone, BoolOp::Intersection, tol, cancel) {
        Err(BooleanError::EmptyResult) => {}
        Err(e) => return Err(from_boolean(e)),
        Ok(_) => return Err(unsuitable()),
    }
    let mut ring = ring([size, other], [low, high])?;
    let own = wall.pieces[0].index();
    for id in ring.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        // Was der Ring an einer Stirn freilegt oder anfügt, setzt die Fläche fort, die dort schon liegt.
        let mut new = ring.faces[id].clone();
        new.same_sense ^= !grows;
        let level = |f: &Face| same_plane(f, &new, tol);
        let beside = marked.faces.iter().find(|(_, f)| level(f));
        let index = beside.and_then(|(_, f)| own_index(f)).unwrap_or(own);
        ring.faces[id].tag = Some(provisional(OWN, index));
    }
    let op = if grows {
        BoolOp::Union
    } else {
        BoolOp::Difference
    };
    let done = boolean_cancellable(marked, &ring, op, tol, cancel).map_err(from_boolean)?;
    Ok(rejoined(done, tol))
}

/// Dreht die Wand eines Zapfens ab. `None`, wenn in ihrer Höhe etwas vorsteht.
fn turned_down(
    wall: &CutWall<'_>,
    marked: &Solid,
    distance: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Solid>, ThreadFormError> {
    let never = AtomicBool::new(false);
    let cancel = cancel.unwrap_or(&never);
    let [low, high] = [wall.low, wall.high];
    let outer = wall.radius + TURNED;
    let near = vec![outer, wall.radius + BESIDE];
    let around = prism(
        near,
        &turned(wall, low + BESIDE),
        high - low - 2.0 * BESIDE,
        tol,
    )?;
    match boolean_cancellable(marked, &around, BoolOp::Intersection, tol, cancel) {
        Err(BooleanError::EmptyResult) => {}
        Err(e) => return Err(from_boolean(e)),
        Ok(_) => return Ok(None),
    }
    let ring = vec![outer, wall.radius + distance];
    let mut ring = prism(ring, &turned(wall, low), high - low, tol)?;
    let own = wall.pieces[0].index();
    for id in ring.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        // Was der Ring an einer Stirn freilegt, setzt die Fläche fort, die dort schon liegt.
        let mut cut = ring.faces[id].clone();
        cut.same_sense = !cut.same_sense;
        let level = |f: &Face| same_plane(f, &cut, tol);
        let beside = marked.faces.iter().find(|(_, f)| level(f));
        let index = beside.and_then(|(_, f)| own_index(f)).unwrap_or(own);
        ring.faces[id].tag = Some(provisional(OWN, index));
    }
    let done = boolean_cancellable(marked, &ring, BoolOp::Difference, tol, cancel);
    Ok(Some(rejoined(done.map_err(from_boolean)?, tol)))
}

/// Stößt das Gewinde ohne einen Gang Abstand an das Ende eines anderen? Der Steg dazwischen wäre beliebig
/// dünn, oder beide Nuten liefen ineinander.
fn meets_thread(
    wall: &CutWall<'_>,
    cut: &ThreadCut,
    tol: &Tolerance,
) -> Result<bool, ThreadFormError> {
    let (span, _) = cut.on_wall([wall.low, wall.high], tol)?;
    let near = |z: f64| span.iter().any(|end| (z - end).abs() < cut.form.pitch);
    let rim = wall.rim();
    Ok(rim.iter().any(|(edge, at)| {
        let tag = wall.solid.faces[at.0].tag.as_ref();
        let height = |p: DVec3| wall.frame.to_local(p).z;
        tag.is_some_and(|t| t.role == END_ROLE)
            && points(edge, 4).into_iter().any(|p| near(height(p)))
    }))
}

/// Steht zwischen Spitze und Grund ringsum Material? Ein Hauch neben Wand und Stirnen bleibt außen vor,
/// damit sich dort nichts bloß berührt.
fn check_full(
    solid: &Solid,
    wall: &CutWall<'_>,
    form: &ThreadForm,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<(), ThreadFormError> {
    let near = wall.beyond(-BESIDE);
    // Am Grund bleibt so viel stehen wie beim Schnitt von vorn.
    let far = form.root * (1.0 + if wall.inward { MARGIN } else { -MARGIN });
    let radii = vec![near.max(far), near.min(far)];
    let height = wall.high - wall.low - 2.0 * BESIDE;
    if height <= 0.0 {
        return Err(ThreadFormError::TooShort);
    }
    let zone = prism(radii, &turned(wall, wall.low + BESIDE), height, tol)?;
    let never = AtomicBool::new(false);
    let cancel = cancel.unwrap_or(&never);
    match boolean_cancellable(&zone, solid, BoolOp::Difference, tol, cancel) {
        Err(BooleanError::EmptyResult) => Ok(()),
        Err(e) => Err(from_boolean(e)),
        Ok(_) => Err(trim("")),
    }
}

/// Rahmen der Wand in der Höhe `z`, mit der Naht neben allen üblichen Aussparungen.
fn turned(wall: &CutWall<'_>, z: f64) -> Frame {
    let frame = raised(&wall.frame, z);
    let (sin, cos) = SEAM_ANGLE.sin_cos();
    Frame {
        x: frame.x * cos + frame.y * sin,
        y: frame.y * cos - frame.x * sin,
        ..frame
    }
}

fn geoms(solid: &Solid) -> Vec<FaceGeom> {
    let ids = solid.faces.iter().map(|(id, _)| id);
    ids.map(|id| face_geom(solid, id)).collect()
}

fn indices(solid: &Solid, wanted: &dyn Fn(&Face) -> bool) -> Vec<usize> {
    let all = solid.faces.iter().filter(|(_, f)| wanted(f));
    all.map(|(id, _)| id.index()).collect()
}

/// Liegen beide Flächen auf demselben Zylinder oder derselben Ebene, mit dem Material auf derselben Seite?
fn same_carrier(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    match (&a.surface, &b.surface) {
        (Surface::Plane { .. }, Surface::Plane { .. }) => same_plane(a, b, tol),
        (Surface::Cylinder { radius: ra, .. }, Surface::Cylinder { radius: rb, .. }) => {
            (ra - rb).abs() <= tol.linear && a.same_sense == b.same_sense
        }
        _ => false,
    }
}

/// Die Teile der Kurven, die in der Fläche verlaufen und nicht auf ihrem Rand, geteilt an allen
/// Kreuzungen.
fn curves_inside(face: &FaceGeom, curves: &[Seg], tol: &Tolerance) -> Vec<Seg> {
    let on_line = |s: &Seg, p: DVec3| s.closest(p).1 <= tol.linear * 10.0;
    let mut inside = Vec::new();
    for (i, c) in curves.iter().enumerate() {
        let others = curves.iter().enumerate().filter(|(k, _)| *k != i);
        let all = others.map(|(_, d)| d).chain(face.loops.iter().flatten());
        let mut stops = vec![0.0, 1.0];
        stops.extend(all.flat_map(|d| crossings(c, d, tol)));
        stops.sort_by(f64::total_cmp);
        for w in stops.windows(2) {
            let part = c.sub(w[0], w[1]);
            if part.length() <= tol.linear * 4.0 {
                continue;
            }
            let probes = [0.25, 0.5, 0.75].map(|f| part.at(f));
            let on_edge = |p: &DVec3| face.loops.iter().flatten().any(|e| on_line(e, *p));
            let within = |p: &DVec3| point_in_face(face, *p, tol) != Containment::Outside;
            if !probes.iter().all(on_edge) && probes.iter().all(within) {
                inside.push(part);
            }
        }
    }
    inside
}

/// Die Nähte der Fläche: Randstücke, die in beiden Richtungen vorkommen.
fn seams(face: &FaceGeom, tol: &Tolerance) -> Vec<Seg> {
    let edges: Vec<&Seg> = face.loops.iter().flatten().collect();
    let near = |a: DVec3, b: DVec3| a.distance(b) <= tol.linear;
    let back = |a: &Seg, b: &Seg| {
        near(a.start(), b.end()) && near(a.end(), b.start()) && near(a.at(0.5), b.at(0.5))
    };
    let twice = |i: usize| edges[i + 1..].iter().any(|b| back(edges[i], b));
    let found = (0..edges.len()).filter(|i| twice(*i));
    found.map(|i| edges[i].clone()).collect()
}

/// Wo `c` die Kurve `d` trifft, als Anteil von `c`. Laufen beide flach auseinander, wie Schraubenlinie
/// und Stirnkreis, liegt ein gefundener Punkt bis zu [`CORNER`] neben der gemeinsamen Ecke; dann gilt
/// die Ecke.
fn crossings(c: &Seg, d: &Seg, tol: &Tolerance) -> Vec<f64> {
    let near = tol.linear * 2.0;
    let snap = |f: f64| {
        let p = c.at(f);
        let own = [(0.0, c.start()), (1.0, c.end())];
        let own = own.into_iter().filter(|(_, q)| d.closest(*q).1 <= near);
        let of_other = [d.start(), d.end()].map(|q| (q, c.closest(q)));
        let of_other = of_other.into_iter().filter(|(_, (_, gap))| *gap <= near);
        own.chain(of_other.map(|(q, (f, _))| (f, q)))
            .map(|(f, q)| (f, q.distance(p)))
            .filter(|(_, gap)| *gap <= CORNER)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(f, |(f, _)| f)
    };
    let found = seg_intersections(c, d, tol);
    found.into_iter().map(|(f, _)| snap(f)).collect()
}

/// Ein Stück, das bleibt: ob umgedreht, und seine Marke.
type Kept = (bool, Option<FaceTag>);

/// Setzt Körper und Gewinde an den gemeinsamen Trägern zusammen.
struct Glue<'a> {
    solid: &'a Solid,
    wall: &'a CutWall<'a>,
    /// Radius am Grund des Gewindes.
    root: f64,
    body: Vec<FaceGeom>,
    tol: &'a Tolerance,
}

impl Glue<'_> {
    /// Eine Fläche, die ganz bleibt.
    fn whole(&self, geom: &FaceGeom, tag: Option<FaceTag>) -> Result<Vec<Piece>, ThreadFormError> {
        self.parts(geom, &[], &|_| Ok(Some((false, tag.clone()))))
    }

    /// Teilt `geom` an den Kurven. `take` sagt je Stück, ob es bleibt, ob umgedreht und mit welcher Marke.
    fn parts(
        &self,
        geom: &FaceGeom,
        curves: &[Seg],
        take: &dyn Fn(DVec3) -> Result<Option<Kept>, ThreadFormError>,
    ) -> Result<Vec<Piece>, ThreadFormError> {
        let mut sections = curves_inside(geom, curves, self.tol);
        // Über mehrere Gänge darf ein Stück nicht laufen, darum schneidet die Naht mit.
        if !curves.is_empty() {
            sections.extend(seams(geom, self.tol));
        }
        let mut out = Vec::new();
        for region in split_face(geom, &sections, self.tol).map_err(from_boolean)? {
            let p = interior_point(geom, &region, self.tol).ok_or_else(|| trim(""))?;
            let Some((flip, tag)) = take(p)? else {
                continue;
            };
            let (op, side, class) = if flip {
                (BoolOp::Difference, Side::B, Class::Inside)
            } else {
                (BoolOp::Union, Side::A, Class::Outside)
            };
            let piece = select_piece(op, side, class, geom, region);
            out.extend(piece.map(|p| Piece { tag, ..p }));
        }
        Ok(out)
    }

    /// Ein Träger: `free` ist die ganze Fläche der Säule auf ihm, `mine` nennt die Flächen des Körpers
    /// auf ihm, `new` die des Gewindes.
    fn join(
        &self,
        free: &FaceGeom,
        mine: &[usize],
        (threaded, new): (&Solid, &[usize]),
        pieces: &mut Vec<Piece>,
    ) -> Result<(), ThreadFormError> {
        let is_wall = matches!(free.surface, Surface::Cylinder { .. });
        let rim = |solid: &Solid, faces: &[usize], outer: bool| -> Vec<Seg> {
            let uses = edge_uses(solid);
            let edges = solid.edges.iter().zip(uses);
            edges
                .filter(|((_, e), used)| {
                    let inside = used.iter().filter(|u| faces.contains(&u.0.index())).count();
                    let seam = matches!(used[..], [a, b] if a.0 == b.0);
                    !e.is_point() && !seam && (inside == 1 || inside == 2 && !outer)
                })
                .map(|((_, e), _): ((Id<Edge>, &Edge), _)| Seg::new(e.curve.clone(), e.t0, e.t1))
                .collect()
        };
        let borders = rim(self.solid, mine, false);
        let grooves = rim(threaded, new, true);
        let covered = |p: DVec3| {
            let on =
                |i: &&usize| point_in_face(&self.body[**i], p, self.tol) != Containment::Outside;
            mine.iter().find(on).copied()
        };
        let new: Vec<FaceGeom> = new
            .iter()
            .map(|i| face_geom(threaded, threaded.faces.nth(*i)))
            .collect();
        let on_new = |p: DVec3| {
            let on = |g: &FaceGeom| point_in_face(g, p, self.tol) != Containment::Outside;
            new.iter().any(on)
        };
        for geom in &new {
            pieces.extend(self.parts(geom, &borders, &|p| {
                let origin = if is_wall { CREST } else { OWN };
                Ok(covered(p).map(|i| (false, Some(provisional(origin, i)))))
            })?);
        }

        // Die Decken über der Nut. Wo weder Wand noch Material ist, passt der Weg nicht.
        let all: Vec<Seg> = borders.iter().chain(&grooves).cloned().collect();
        let normal = |p: DVec3| {
            let (u, v) = free.surface.project(p);
            free.surface.normal(u, v) * if free.same_sense { 1.0 } else { -1.0 }
        };
        pieces.extend(self.parts(free, &all, &|p| {
            if covered(p).is_some() {
                return Ok(None);
            }
            // Neben einer Fläche, die glatt weiterläuft, ist das Material erst hauchdünn.
            let mut full = false;
            for gap in [BESIDE, BESIDE / 10.0, BESIDE / 100.0] {
                let beyond = p + normal(p) * gap;
                let there = solid_contains(&self.body, beyond, self.tol).map_err(from_boolean)?;
                full |= there == Location::Inside;
            }
            // Weiter außen an der Hülse darf der Körper zu Ende sein, am Gewinde nicht.
            let far = !is_wall && self.wall.frame.to_local(p).truncate().length() > self.root;
            if !full && !(far && self.wall.inward) {
                return Err(trim(""));
            }
            if on_new(p) {
                return Ok(None);
            }
            let tag = if is_wall {
                self.wall_tag(mine)
            } else {
                tag(END_ROLE)
            };
            Ok(Some((true, tag)))
        })?);

        // Was die Stirn des Körpers außerhalb der Säule hat.
        if !is_wall {
            let edge: Vec<Seg> = free.loops.iter().flatten().cloned().collect();
            for i in mine {
                let geom = &self.body[*i];
                pieces.extend(self.parts(geom, &edge, &|p| {
                    let inside = point_in_face(free, p, self.tol) != Containment::Outside;
                    Ok((!inside).then(|| (false, Some(provisional(OWN, *i)))))
                })?);
            }
        }
        Ok(())
    }

    fn wall_tag(&self, mine: &[usize]) -> Option<FaceTag> {
        mine.first().and_then(|i| self.body[*i].tag.clone())
    }
}
