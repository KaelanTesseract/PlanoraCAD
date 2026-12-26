//! Trennt einen Körper mit mehreren getrennten Stücken in einzelne Körper.

use crate::boolean::sew::{drop_stale_slits, without_unused};
use crate::boolean::{Location, face_probe_point, solid_contains, solid_faces};
use crate::ids::Id;
use crate::topology::{
    Corners, Edge, Face, HalfEdge, Loop, Shell, Solid, UnionFind, Vertex, connected_shells,
    edge_pairs, edge_uses, nonmanifold_edges, nonmanifold_vertices,
};
use planora_math::{DVec3, Tolerance};
use std::collections::HashMap;

/// Schrittweite für den Orientierungstest, bezogen auf die Diagonale der Schale.
const PROBE_STEP_RATIO: f64 = 1e-3;
/// Höchstzahl Flächen, an denen die Orientierung einer Schale geprüft wird, bis ein Ergebnis
/// eindeutig ist.
const MAX_PROBE_FACES: usize = 8;

/// Teilt `s` in seine zusammenhängenden Stücke.
///
/// Jede äußere Schale bildet ein Stück; jede Hohlraum-Schale (nach innen gekehrt) gehört zur
/// kleinsten äußeren Schale, die sie umschließt. Die Stücke sind eigene Körper mit kopierten
/// Ecken, Kanten und Flächen; die [`FaceTag`](crate::FaceTag)s bleiben erhalten. Hat `s` höchstens
/// eine Schale, kommt `s` unverändert zurück; ebenso, wenn sich die Schalen nicht eindeutig
/// zuordnen lassen.
pub fn split_lumps(s: &Solid, tol: &Tolerance) -> Vec<Solid> {
    let shells: Vec<&Shell> = s.shells.iter().filter(|sh| !sh.faces.is_empty()).collect();
    if shells.len() <= 1 {
        return vec![s.clone()];
    }
    let subs: Vec<Solid> = shells
        .iter()
        .map(|sh| copy_shells(s, &[&sh.faces]))
        .collect();
    let Some(is_void) = subs
        .iter()
        .map(|sub| shell_is_void(sub, tol))
        .collect::<Option<Vec<bool>>>()
    else {
        return vec![s.clone()];
    };
    let outers: Vec<usize> = (0..subs.len()).filter(|&i| !is_void[i]).collect();
    if outers.is_empty() {
        return vec![s.clone()];
    }
    let sizes: Vec<f64> = subs.iter().map(diagonal_squared).collect();
    let geoms: Vec<_> = subs.iter().map(solid_faces).collect();
    // Hohlräume ihrer kleinsten umschließenden äußeren Schale zuordnen.
    let mut groups: Vec<Vec<usize>> = outers.iter().map(|&i| vec![i]).collect();
    for v in (0..subs.len()).filter(|&i| is_void[i]) {
        let Some(p) = probe_point(&subs[v], tol) else {
            return vec![s.clone()];
        };
        let owner = outers
            .iter()
            .enumerate()
            .filter(|(_, o)| matches!(solid_contains(&geoms[**o], p, tol), Ok(Location::Inside)))
            .min_by(|a, b| sizes[*a.1].total_cmp(&sizes[*b.1]))
            .map(|(g, _)| g);
        match owner {
            Some(g) => groups[g].push(v),
            None => return vec![s.clone()],
        }
    }
    groups
        .into_iter()
        .map(|g| {
            let lists: Vec<&Vec<Id<Face>>> = g.iter().map(|&i| &shells[i].faces).collect();
            copy_shells(s, &lists)
        })
        .collect()
}

/// Ob die Flächen `faces` von `s` (eine Schale oder eine Haut einer Schale nach
/// [`shell_skins`](crate::topology::shell_skins)) einen Hohlraum umschließen, also ihre
/// Normalen in den umschlossenen Raum zeigen. `None`, wenn kein Prüfpunkt eindeutig war.
pub(crate) fn region_is_void(s: &Solid, faces: &[Id<Face>], tol: &Tolerance) -> Option<bool> {
    let faces = faces.to_vec();
    shell_is_void(&copy_shells(s, &[&faces]), tol)
}

/// Ob die einzelne Schale ein Hohlraum ist (Normalen zeigen in den umschlossenen Raum statt aus
/// ihm heraus). `None`, wenn kein Prüfpunkt eindeutig war.
fn shell_is_void(sub: &Solid, tol: &Tolerance) -> Option<bool> {
    let geom = solid_faces(sub);
    let step = (PROBE_STEP_RATIO * diagonal_squared(sub).sqrt()).max(10.0 * tol.linear);
    for (fid, f) in sub.faces.iter().take(MAX_PROBE_FACES) {
        let Some(p) = face_probe_point(sub, fid, tol) else {
            continue;
        };
        let (u, v) = f.surface.project(p);
        let mut n = f.surface.normal(u, v);
        if !f.same_sense {
            n = -n;
        }
        if !n.is_finite() || n.length_squared() == 0.0 {
            continue;
        }
        let q = p + n.normalize() * step;
        match solid_contains(&geom, q, tol) {
            Ok(Location::Inside) => return Some(true),
            Ok(Location::Outside) => return Some(false),
            _ => {}
        }
    }
    None
}

/// Ein Punkt auf der Schale (für die Zuordnung eines Hohlraums).
fn probe_point(sub: &Solid, tol: &Tolerance) -> Option<DVec3> {
    sub.faces
        .iter()
        .find_map(|(fid, _)| face_probe_point(sub, fid, tol))
}

/// Quadrat der Diagonale der Eckenhülle.
fn diagonal_squared(s: &Solid) -> f64 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (_, v) in s.vertices.iter() {
        lo = lo.min(v.point);
        hi = hi.max(v.point);
    }
    if lo.x > hi.x {
        0.0
    } else {
        (hi - lo).length_squared()
    }
}

/// Neuer Körper aus den Flächen der angegebenen Schalen von `s`; Ecken und Kanten werden nur
/// einmal kopiert, die Marken der Flächen bleiben.
pub(crate) fn copy_shells(s: &Solid, shells: &[&Vec<Id<Face>>]) -> Solid {
    let mut out = Solid::new();
    copy_shells_into(&mut out, s, shells);
    out
}

/// Fasst die Körper `parts` ohne Boolesche Operation zu einem Körper mit allen ihren Schalen
/// zusammen (Ecken und Kanten je Teil kopiert, nichts verschmolzen). Für Stücke, die sich nicht
/// überlappen, etwa solche, die sich nur an einer Kante berühren.
pub fn gather_lumps(parts: &[Solid]) -> Solid {
    let mut out = Solid::new();
    for part in parts {
        let shells: Vec<Vec<Id<Face>>> = if part.shells.is_empty() {
            vec![part.faces.iter().map(|(id, _)| id).collect()]
        } else {
            part.shells.iter().map(|sh| sh.faces.clone()).collect()
        };
        let refs: Vec<&Vec<Id<Face>>> = shells.iter().collect();
        copy_shells_into(&mut out, part, &refs);
    }
    out
}

/// Kopiert die Flächen der Schalen `shells` von `s` als eigene Schalen nach `out`.
fn copy_shells_into(out: &mut Solid, s: &Solid, shells: &[&Vec<Id<Face>>]) {
    let mut vmap: HashMap<usize, Id<Vertex>> = HashMap::new();
    let mut emap: HashMap<usize, Id<Edge>> = HashMap::new();
    for faces in shells {
        let mut ids = Vec::with_capacity(faces.len());
        for &fid in faces.iter() {
            let src = &s.faces[fid];
            let mut f = src.clone();
            let map_loop = |lp: &Loop| Loop {
                half_edges: lp
                    .half_edges
                    .iter()
                    .map(|he| {
                        let eid = *emap.entry(he.edge.index()).or_insert_with(|| {
                            let e = &s.edges[he.edge];
                            let mut v = |id: Id<Vertex>| {
                                *vmap
                                    .entry(id.index())
                                    .or_insert_with(|| out.add_vertex(s.vertices[id].point))
                            };
                            let (a, b) = (v(e.start), v(e.end));
                            out.add_edge(e.curve.clone(), e.t0, e.t1, a, b)
                        });
                        HalfEdge {
                            edge: eid,
                            forward: he.forward,
                        }
                    })
                    .collect(),
            };
            let mut mapped = std::iter::once(&src.outer)
                .chain(src.inner.iter())
                .map(map_loop);
            f.outer = mapped.next().unwrap_or_default();
            f.inner = mapped.collect();
            ids.push(out.add_face(f));
        }
        out.shells.push(Shell { faces: ids });
    }
}

/// Trennt `s` an Klemmkanten und -ecken in mannigfaltige Teile (für den STEP-Export: wie Fusion
/// je Volumen ein `MANIFOLD_SOLID_BREP`).
///
/// Jede Klemmkante bekommt je Materialkeil eine eigene Kante, jede Klemmecke je Gruppe von
/// Flächenwinkeln eine eigene Ecke; Schlitze, Abstecher und Eckenschleifen (sie hängen nur an
/// der Berührung) fallen weg. Danach teilt [`split_lumps`] in die Stücke. Jedes Teil ist ein
/// eigener Körper mit eigenen Kennungen und ohne nicht-mannigfaltige Kanten oder Ecken; ein
/// Stück, das sich selbst berührt, bleibt ein Teil (mit getrennten Kanten an der Stelle). Ein
/// Körper ohne Berührung (siehe [`needs_manifold_split`]) kommt unverändert als einziges Teil
/// zurück.
///
/// `None`, wenn sich die Keile einer Kante oder die Winkel einer Ecke nicht eindeutig bestimmen
/// lassen oder ein Teil danach noch nicht mannigfaltig oder nicht gültig (`validate`) wäre: Der Aufrufer muss das als Fehler
/// behandeln (nie den Körper ungetrennt weitergeben).
pub fn split_into_manifold(s: &Solid) -> Option<Vec<Solid>> {
    if !needs_manifold_split(s) {
        return Some(vec![s.clone()]);
    }
    let parts = split_lumps(&opened(s)?, &Tolerance::default());
    parts
        .iter()
        .all(|p| !needs_manifold_split(p) && crate::validate::validate(p).is_ok())
        .then_some(parts)
}

/// Hat `s` Klemmkanten, Klemmecken oder Eckenschleifen, muss also für den STEP-Export mit
/// [`split_into_manifold`] getrennt werden?
pub fn needs_manifold_split(s: &Solid) -> bool {
    !nonmanifold_edges(s).is_empty()
        || !nonmanifold_vertices(s).is_empty()
        || s.faces
            .iter()
            .any(|(_, f)| f.inner.iter().any(|l| s.is_vertex_loop(l)))
}

/// `s` an Klemmkanten und -ecken aufgeschnitten (siehe [`split_into_manifold`]).
fn opened(s: &Solid) -> Option<Solid> {
    let mut t = s.clone();
    for (fid, _) in s.faces.iter() {
        t.faces[fid].inner.retain(|l| !s.is_vertex_loop(l));
    }
    // Je Materialkeil eine eigene Kante (der erste Keil behält die alte).
    let uses = edge_uses(&t);
    for (i, us) in uses.iter().enumerate() {
        if us.len() <= 2 {
            continue;
        }
        let eid: Id<Edge> = Id::from_index(i);
        let pairs = edge_pairs(&t, eid, us)?;
        for pair in &pairs[1..] {
            let e = &t.edges[eid];
            let copy = t.add_edge(e.curve.clone(), e.t0, e.t1, e.start, e.end);
            for &k in pair {
                let (fid, li, hi) = us[k];
                let face = &mut t.faces[fid];
                let lp = if li == 0 {
                    &mut face.outer
                } else {
                    &mut face.inner[li - 1]
                };
                lp.half_edges[hi].edge = copy;
            }
        }
    }
    let mut t = drop_stale_slits(t);
    // Je Gruppe von Flächenwinkeln an einer Ecke eine eigene Ecke.
    let corners = Corners::new(&t);
    let mut uf = UnionFind::new(corners.len());
    let uses = edge_uses(&t);
    for us in &uses {
        if let [a, b] = us[..] {
            let (ha, hb) = (t.half_edge_at(a), t.half_edge_at(b));
            if ha.forward == hb.forward {
                return None;
            }
            uf.union(corners.at_end(a), corners.at_start(b));
            uf.union(corners.at_start(a), corners.at_end(b));
        } else if !us.is_empty() {
            return None;
        }
    }
    let mut vertex_of_root: HashMap<usize, Id<Vertex>> = HashMap::new();
    let mut taken: Vec<bool> = vec![false; t.vertices.len()];
    let mut vertex_for = |t: &mut Solid, c: usize| -> Id<Vertex> {
        let root = uf.find(c);
        if let Some(&v) = vertex_of_root.get(&root) {
            return v;
        }
        let v = corners.vertex(t, c);
        let v = if std::mem::replace(&mut taken[v.index()], true) {
            let p = t.vertices[v].point;
            t.add_vertex(p)
        } else {
            v
        };
        vertex_of_root.insert(root, v);
        v
    };
    for (i, us) in uses.iter().enumerate() {
        let Some(&u) = us.first() else {
            continue;
        };
        let eid: Id<Edge> = Id::from_index(i);
        let (at_start, at_end) = (corners.at_start(u), corners.at_end(u));
        let (s0, s1) = if t.half_edge_at(u).forward {
            (at_start, at_end)
        } else {
            (at_end, at_start)
        };
        let (a, b) = (vertex_for(&mut t, s0), vertex_for(&mut t, s1));
        let e = &mut t.edges[eid];
        e.start = a;
        e.end = b;
    }
    let mut t = without_unused(&t);
    t.shells = connected_shells(&t);
    Some(t)
}
