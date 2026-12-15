//! Trennt einen Körper mit mehreren getrennten Stücken in einzelne Körper.

use crate::boolean::{Location, face_probe_point, solid_contains, solid_faces};
use crate::ids::Id;
use crate::topology::{Edge, Face, HalfEdge, Loop, Shell, Solid, Vertex};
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

/// Ob die Flächen `faces` von `s` (eine Schale oder ein Bereich einer Schale nach
/// [`shell_regions`](crate::topology::shell_regions)) einen Hohlraum umschließen, also ihre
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
fn copy_shells(s: &Solid, shells: &[&Vec<Id<Face>>]) -> Solid {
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
