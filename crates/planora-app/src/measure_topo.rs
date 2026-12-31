//! Flächen und Kanten der laufenden Messung nach einer Neuberechnung wiederfinden (TP 10,
//! Paket 1, Task 8). Die Auswahl hält den Körperstand ihres Messzeitpunkts; hier wird die Fläche
//! (Kante) des alten Körpers im neuen gesucht: erst über dieselbe Id mit gleichem Ort, dann über
//! die Flächenmarke ([`FaceTag`]), zuletzt über Art und Lage. Nicht eindeutig heißt nicht
//! gefunden: nie eine falsche Zuordnung. Nichts davon wird gespeichert.

use planora_kernel::{Edge, Face, Id, Solid};
use planora_math::DVec3;

/// Spielraum für „gleicher Ort“: relativ zur Diagonale des neuen Körpers (eigene Festlegung).
/// 1 % ist weit über dem Rundungsrauschen einer Neuberechnung (1e-9) und trägt kleine Änderungen
/// (eine Wand rückt um Bruchteile eines Millimeters); eine größere Verschiebung gilt nicht mehr
/// als „dieselbe Stelle“, dann ist Leeren sicherer als Raten. Dünne Teile (Dicke unter 1 % der
/// Diagonale) werden dadurch mehrdeutig und leeren die Auswahl, solange sie keine Marke trägt.
pub const REFIND_TOL_REL: f64 = 1e-2;

/// Spielraum für „derselbe Ort“ bei gleicher Id: dieselbe Rechnung ergibt dieselben Zahlen, hier
/// zählt nur Rundungsrauschen (relativ zur Diagonale des neuen Körpers).
const SAME_TOL_REL: f64 = 1e-9;

/// Stützstellen je Kante für den Schwerpunkt einer Fläche.
const BOUNDARY_SAMPLES: usize = 16;

/// Fläche `face` des alten Körpers im neuen: gleiche Id mit gleicher Flächenart und gleichem
/// Schwerpunkt → dieselbe; sonst genau eine Fläche mit gleichem `FaceTag` (und die Marke war
/// auch im alten Körper einmalig); sonst genau eine Fläche gleicher Art, gleicher Marke (auch
/// „keine“) und gleicher Orientierung mit Schwerpunkt innerhalb `REFIND_TOL_REL · Diagonale`;
/// sonst `None`.
///
/// Trug die Fläche eine Marke, die auch andere Flächen tragen (Muster, Spiegelung, zwei gleiche
/// Bohrungen), entscheidet der Ort allein nicht: eine rückende Nachbarin könnte an ihre Stelle
/// treten. Dann gilt die Fläche nur als wiedergefunden, wenn jede Fläche der Gruppe genau einen
/// Partner am unveränderten Ort hat (Spielraum des Rundungsrauschens); sonst `None`.
pub fn refind_face(old: &Solid, face: Id<Face>, new: &Solid) -> Option<Id<Face>> {
    let of = old.faces.get(face)?;
    let kind = of.surface.kind();
    let at_old = face_centroid(old, face);
    // 1. Dieselbe Nummer, dieselbe Art, derselbe Ort (bitgleich spart die Diagonale).
    let numbered = new.faces.counterpart(face);
    let moved = match (new.faces.get(numbered), at_old) {
        (Some(nf), Some(a)) if nf.surface.kind() == kind => {
            face_centroid(new, numbered).map(|b| a.distance(b))
        }
        _ => None,
    };
    if moved == Some(0.0) {
        return Some(numbered);
    }
    let diag = diagonal(new);
    if moved.is_some_and(|d| d <= SAME_TOL_REL * diag) {
        return Some(numbered);
    }
    // 2. Dieselbe Marke, wenn sie hier und dort genau eine Fläche trägt.
    let group = of.tag.as_ref().map(|t| old.faces_with_tag(t));
    if let Some(tag) = &of.tag
        && let [only] = new.faces_with_tag(tag)[..]
        && group.as_ref().is_some_and(|g| g.len() == 1)
    {
        return Some(only);
    }
    // 3. Gleiche Art, Marke und Orientierung, gleicher Ort, genau eine.
    let same_kind =
        |f: &Face| f.surface.kind() == kind && f.tag == of.tag && f.same_sense == of.same_sense;
    let candidate = |at: DVec3, tol: f64, skip: Option<Id<Face>>| {
        unique(new.faces.iter().filter_map(|(id, f)| {
            (skip != Some(id)
                && same_kind(f)
                && face_centroid(new, id).is_some_and(|c| at.distance(c) <= tol))
            .then_some(id)
        }))
    };
    let at = at_old?;
    match group {
        Some(g) if g.len() > 1 => {
            // Gruppe von Zwillingen: alle müssen unverändert an ihrem Ort wiederzufinden sein.
            let tight = SAME_TOL_REL * diag;
            for other in &g {
                let c = face_centroid(old, *other)?;
                let of_other = &old.faces[*other];
                let found = unique(new.faces.iter().filter_map(|(id, f)| {
                    (f.surface.kind() == of_other.surface.kind()
                        && f.tag == of_other.tag
                        && f.same_sense == of_other.same_sense
                        && face_centroid(new, id).is_some_and(|x| c.distance(x) <= tight))
                    .then_some(id)
                }));
                found?;
            }
            candidate(at, tight, None)
        }
        _ => candidate(at, REFIND_TOL_REL * diag, None),
    }
}

/// Wie [`refind_face`] für Kanten, in drei Stufen:
/// 1. Gleiche Id mit gleichem Ort → dieselbe Kante.
/// 2. Hat die alte Kante genau zwei verschiedene Nachbarflächen, die sich nur in dieser Kante
///    treffen, und werden beide eindeutig wiedergefunden (etwa über ihre Marken): die einzige
///    Kante gleicher Art zwischen den wiedergefundenen Flächen. So folgt die Kante ihrer Fläche,
///    auch wenn der ganze Körper verschoben wurde.
/// 3. Sonst, auch bei Schwesterkanten: die einzige Kante gleicher Kurvenart mit Mittelpunkt und
///    Endpunkten (in beliebiger Richtung) innerhalb `REFIND_TOL_REL · Diagonale`.
///
/// Passt keine Stufe eindeutig, `None`.
pub fn refind_edge(old: &Solid, edge: Id<Edge>, new: &Solid) -> Option<Id<Edge>> {
    let oe = old.edges.get(edge)?;
    let kind = oe.curve.kind();
    let key = edge_key(old, edge)?;
    // Dieselbe Nummer und bitgleich derselbe Ort: spart die Diagonale.
    let numbered = new.edges.counterpart(edge);
    if new
        .edges
        .get(numbered)
        .is_some_and(|e| e.curve.kind() == kind)
        && edge_key(new, numbered).is_some_and(|k| k.mid == key.mid && k.ends == key.ends)
    {
        return Some(numbered);
    }
    let diag = diagonal(new);
    let near = |nid: Id<Edge>, tol: f64| {
        let ne = &new.edges[nid];
        ne.curve.kind() == kind
            && edge_key(new, nid).is_some_and(|k| {
                k.mid.distance(key.mid) <= tol
                    && ((k.ends[0].distance(key.ends[0]) <= tol
                        && k.ends[1].distance(key.ends[1]) <= tol)
                        || (k.ends[0].distance(key.ends[1]) <= tol
                            && k.ends[1].distance(key.ends[0]) <= tol))
            })
    };
    if new.edges.contains(numbered) && near(numbered, SAME_TOL_REL * diag) {
        return Some(numbered);
    }
    // Über die Nachbarflächen, aber nur, wenn die Kante im alten Körper die einzige gemeinsame
    // Kante der beiden Flächen war (sonst wäre eine Schwesterkante nicht zu unterscheiden, und
    // fiele die gewählte weg, würde die andere falsch zugeordnet). Kein Treffer: Geometrie.
    if let [fa, fb] = edge_faces(old, edge)[..]
        && face_edges(old, fa)
            .iter()
            .filter(|e| face_edges(old, fb).contains(e))
            .count()
            == 1
        && let (Some(na), Some(nb)) = (refind_face(old, fa, new), refind_face(old, fb, new))
        && na != nb
    {
        let (ea, eb) = (face_edges(new, na), face_edges(new, nb));
        let shared = ea
            .into_iter()
            .filter(|e| eb.contains(e) && new.edges[*e].curve.kind() == kind);
        if let Some(found) = unique(shared) {
            return Some(found);
        }
    }
    unique(
        new.edges
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| near(id, REFIND_TOL_REL * diag)),
    )
}

/// Wie [`refind_edge`], mit einem Ende der Kante: Läuft sie im neuen Körper andersherum, folgt das
/// Ende seinem Ort. `end`: das Ende, sonst der Anfang. Der Abstand zum alten Ort entscheidet nicht:
/// Ein verschobener Körper hat an der Stelle der einen Ecke vielleicht jetzt die andere.
pub fn refind_edge_end(
    old: &Solid,
    (edge, end): (Id<Edge>, bool),
    new: &Solid,
) -> Option<(Id<Edge>, bool)> {
    let found = refind_edge(old, edge, new)?;
    let was = edge_key(old, edge)?.ends;
    let now = edge_key(new, found)?.ends;
    let tol = SAME_TOL_REL * was[0].distance(was[1]);
    let swapped = was[0].distance(was[1]) > 0.0
        && now[0].distance(was[1]) <= tol
        && now[1].distance(was[0]) <= tol;
    // Gleiche Nummer: der Körper ist nur umgebaut (verschoben, gedreht), die Kante läuft weiter.
    let against = found.index() != edge.index() && (now[1] - now[0]).dot(was[1] - was[0]) < 0.0;
    Some((found, end != (swapped || against)))
}

/// Die verschiedenen Flächen, deren Schleifen `edge` benutzen.
fn edge_faces(solid: &Solid, edge: Id<Edge>) -> Vec<Id<Face>> {
    solid
        .faces
        .iter()
        .filter(|(_, f)| {
            std::iter::once(&f.outer)
                .chain(f.inner.iter())
                .any(|lp| lp.half_edges.iter().any(|he| he.edge == edge))
        })
        .map(|(id, _)| id)
        .collect()
}

/// Die verschiedenen Kanten der Schleifen von `face`.
fn face_edges(solid: &Solid, face: Id<Face>) -> Vec<Id<Edge>> {
    let mut out: Vec<Id<Edge>> = Vec::new();
    let f = &solid.faces[face];
    for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for he in &lp.half_edges {
            if !out.contains(&he.edge) {
                out.push(he.edge);
            }
        }
    }
    out
}

/// Schwerpunkt einer Fläche: Mittelwert der Randpunkte, je Kante [`BOUNDARY_SAMPLES`]
/// gleichmäßig verteilte Parameterwerte (Mitten der Teilstücke), ohne Netz. `None` ohne Rand.
pub fn face_centroid(solid: &Solid, face: Id<Face>) -> Option<DVec3> {
    let f = solid.faces.get(face)?;
    let mut sum = DVec3::ZERO;
    let mut n = 0usize;
    for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for he in &lp.half_edges {
            let e = solid.edges.get(he.edge)?;
            // Kante einer Eckenschleife (Länge 0): kein Rand.
            if e.is_point() {
                continue;
            }
            for i in 0..BOUNDARY_SAMPLES {
                let s = (i as f64 + 0.5) / BOUNDARY_SAMPLES as f64;
                sum += e.curve.point(e.t0 + (e.t1 - e.t0) * s);
                n += 1;
            }
        }
    }
    (n > 0).then(|| sum / n as f64)
}

struct EdgeKey {
    mid: DVec3,
    ends: [DVec3; 2],
}

fn edge_key(solid: &Solid, edge: Id<Edge>) -> Option<EdgeKey> {
    let e = solid.edges.get(edge)?;
    Some(EdgeKey {
        mid: e.curve.point(0.5 * (e.t0 + e.t1)),
        ends: [
            solid.vertices.get(e.start)?.point,
            solid.vertices.get(e.end)?.point,
        ],
    })
}

/// Diagonale des Hüllquaders aus Eckpunkten und Kantenpunkten; nie 0 (Rückfall 1).
fn diagonal(solid: &Solid) -> f64 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut add = |p: DVec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for (_, v) in solid.vertices.iter() {
        add(v.point);
    }
    for (_, e) in solid.edges.iter() {
        for i in 0..BOUNDARY_SAMPLES {
            let s = (i as f64 + 0.5) / BOUNDARY_SAMPLES as f64;
            add(e.curve.point(e.t0 + (e.t1 - e.t0) * s));
        }
    }
    let d = (hi - lo).length();
    if d.is_finite() && d > 0.0 { d } else { 1.0 }
}

/// Das einzige Element, sonst `None` (keines oder mehrere).
fn unique<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, Arena, FaceTag, Kernel};

    fn cube() -> Solid {
        AnalyticKernel::default()
            .make_box(DVec3::splat(10.0))
            .unwrap()
    }

    /// Dieselbe Geometrie mit umgekehrter Reihenfolge der Flächen (Ids verschoben).
    fn shuffled(s: &Solid, strip_tags: bool) -> Solid {
        let mut out = s.clone();
        let mut faces: Arena<Face> = Arena::new();
        let n = s.faces.len();
        let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids.iter().rev() {
            let mut f = s.faces[*id].clone();
            if strip_tags {
                f.tag = None;
            }
            faces.push(f);
        }
        out.faces = faces;
        for sh in &mut out.shells {
            for f in &mut sh.faces {
                *f = Id::from_index(n - 1 - f.index());
            }
        }
        out
    }

    fn top(s: &Solid) -> Id<Face> {
        s.faces
            .iter()
            .max_by(|a, b| {
                let z = |i| face_centroid(s, i).unwrap().z;
                z(a.0).total_cmp(&z(b.0))
            })
            .map(|(id, _)| id)
            .unwrap()
    }

    #[test]
    fn same_solid_gives_the_same_face_and_edge() {
        let s = cube();
        for (id, _) in s.faces.iter() {
            assert_eq!(refind_face(&s, id, &s), Some(id));
        }
        for (id, _) in s.edges.iter() {
            assert_eq!(refind_edge(&s, id, &s), Some(id));
        }
    }

    #[test]
    fn tagged_face_is_refound_by_tag_after_shuffle() {
        let s = tagged(&cube(), |id| format!("R{}", id.index()));
        let n = shuffled(&s, false);
        let f = top(&s);
        let g = refind_face(&s, f, &n).unwrap();
        assert_ne!(g, f, "Id verschoben");
        assert_eq!(top(&n), g);
    }

    #[test]
    fn untagged_face_is_refound_by_geometry_after_shuffle() {
        let s = shuffled(&cube(), true);
        let n = shuffled(&s, true);
        for (f, _) in s.faces.iter() {
            let g = refind_face(&s, f, &n).expect("eindeutig");
            let (a, b) = (face_centroid(&s, f).unwrap(), face_centroid(&n, g).unwrap());
            assert!(a.distance(b) < 1e-9);
        }
    }

    #[test]
    fn two_faces_in_range_are_not_unique() {
        let s = shuffled(&cube(), true);
        let mut n = shuffled(&s, true);
        let f = top(&s);
        let g = refind_face(&s, f, &n).unwrap();
        // Eine zweite gleichartige Fläche am selben Ort; die Id der alten verliert den Ort.
        let twin = n.faces[g].clone();
        let id = n.faces.push(twin);
        n.shells[0].faces.push(id);
        assert_ne!(f, g);
        assert_eq!(refind_face(&s, f, &n), None);
    }

    #[test]
    fn edge_is_refound_by_geometry_in_a_shuffled_solid() {
        let s = cube();
        let mut n = s.clone();
        // Kantenreihenfolge umdrehen: Ids verschoben, Schleifen zeigen auf die neuen Ids.
        let m = s.edges.len();
        let mut edges: Arena<Edge> = Arena::new();
        let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
        for id in ids.iter().rev() {
            edges.push(s.edges[*id].clone());
        }
        n.edges = edges;
        let fids: Vec<Id<Face>> = n.faces.iter().map(|(i, _)| i).collect();
        for fid in fids {
            let f = &mut n.faces[fid];
            for lp in std::iter::once(&mut f.outer).chain(f.inner.iter_mut()) {
                for he in &mut lp.half_edges {
                    he.edge = Id::from_index(m - 1 - he.edge.index());
                }
            }
        }
        for (id, _) in s.edges.iter() {
            let g = refind_edge(&s, id, &n).expect("eindeutig");
            assert_eq!(g.index(), m - 1 - id.index());
        }
    }

    /// Würfel, dessen Flächen die Marken `role(Id)` tragen (Herkunft 1).
    fn tagged(s: &Solid, role: impl Fn(Id<Face>) -> String) -> Solid {
        let mut out = s.clone();
        let ids: Vec<Id<Face>> = out.faces.iter().map(|(i, _)| i).collect();
        for id in ids {
            out.faces[id].tag = Some(FaceTag {
                origin: 1,
                role: role(id),
            });
        }
        out
    }

    #[test]
    fn tagged_twins_are_found_when_nothing_moved_and_cleared_when_one_takes_the_others_place() {
        let base = cube();
        let t = top(&base);
        let b = base
            .faces
            .iter()
            .min_by(|a, c| {
                let z = |i| face_centroid(&base, i).unwrap().z;
                z(a.0).total_cmp(&z(c.0))
            })
            .map(|(id, _)| id)
            .unwrap();
        // Oben und unten tragen dieselbe Marke (zwei gleiche Bohrungen), der Rest eigene.
        let old = tagged(&base, |id| {
            if id == t || id == b {
                "Zwilling".into()
            } else {
                format!("Wand {}", id.index())
            }
        });
        let shifted = shuffled(&old, false);
        let g = refind_face(&old, t, &shifted).expect("unverändert: eindeutig");
        assert_eq!(top(&shifted), g);
        // Die untere Fläche rückt an den Ort der oberen: die obere ist nicht mehr zu erkennen.
        let mut moved = shuffled(&old, false);
        let ids: Vec<Id<Face>> = moved.faces.iter().map(|(i, _)| i).collect();
        let (hi, lo) = (top(&moved), {
            *ids.iter()
                .min_by(|a, c| {
                    let z = |i| face_centroid(&moved, i).unwrap().z;
                    z(**a).total_cmp(&z(**c))
                })
                .unwrap()
        });
        let hi_face = moved.faces[hi].clone();
        moved.faces[lo].outer = hi_face.outer.clone();
        moved.faces[lo].surface = hi_face.surface.clone();
        assert_eq!(refind_face(&old, t, &moved), None, "nicht springen");
        assert_eq!(refind_face(&old, b, &moved), None);
    }

    #[test]
    fn marked_face_does_not_fall_on_a_differently_marked_neighbour() {
        let base = cube();
        let t = top(&base);
        let old = tagged(&base, |id| format!("R{}", id.index()));
        // Die Marke der Deckfläche entfällt im neuen Körper, an ihrem Ort liegt eine Fläche mit
        // anderer Marke: kein Treffer.
        let mut new = shuffled(&old, false);
        let nt = top(&new);
        new.faces[nt].tag = Some(FaceTag {
            origin: 1,
            role: "andere".into(),
        });
        assert_eq!(refind_face(&old, t, &new), None);
    }

    #[test]
    fn opposite_orientation_is_not_the_same_face() {
        let base = cube();
        let t = top(&base);
        let mut new = shuffled(&base, true);
        let nt = top(&new);
        new.faces[nt].same_sense = !new.faces[nt].same_sense;
        assert_eq!(refind_face(&base, t, &new), None);
    }

    #[test]
    fn edge_follows_its_marked_faces_when_the_whole_body_moves_far() {
        let base = cube();
        let old = tagged(&base, |id| format!("R{}", id.index()));
        let moved = AnalyticKernel::default()
            .transform(
                &old,
                &planora_math::DMat4::from_translation(DVec3::new(50.0, 0.0, 0.0)),
            )
            .unwrap();
        let moved = shuffled(&moved, false);
        // Die Marken müssen die Verschiebung überstehen (sonst prüft der Test nichts).
        assert!(moved.faces.iter().all(|(_, f)| f.tag.is_some()));
        let t = top(&old);
        let e = old.edges_between(|_| true, |_| true)[0];
        let faces: Vec<_> = edge_faces(&old, e);
        assert_eq!(faces.len(), 2);
        let g = refind_edge(&old, e, &moved).expect("folgt seinen Flächen");
        // Gleiche Kante: der Mittelpunkt ist um 50 nach x verschoben.
        let (a, b) = (edge_key(&old, e).unwrap(), edge_key(&moved, g).unwrap());
        assert!((b.mid - a.mid - DVec3::new(50.0, 0.0, 0.0)).length() < 1e-9);
        assert!(refind_face(&old, t, &moved).is_some());
    }

    /// Würfel mit Marken, bei dem Deckel und Wand 1 zwei Kanten gemeinsam haben (wie Ebene und
    /// Halbzylinder eines Langlochs): `(Körper, Deckel, Wand, Kante 1, Kante 2)`.
    fn slot_like() -> (Solid, Id<Face>, Id<Face>, Id<Edge>, Id<Edge>) {
        let mut s = tagged(&cube(), |id| format!("R{}", id.index()));
        let t = top(&s);
        let t_edges = face_edges(&s, t);
        let e1 = t_edges[0];
        // Wand: die Fläche, die e1 mit dem Deckel teilt.
        let w = edge_faces(&s, e1).into_iter().find(|f| *f != t).unwrap();
        // e2: eine Kante, die der Deckel nicht benutzt; beide Flächen bekommen sie dazu.
        let e2 = s
            .edges
            .iter()
            .map(|(id, _)| id)
            .find(|e| !face_edges(&s, t).contains(e) && !face_edges(&s, w).contains(e))
            .unwrap();
        for f in [t, w] {
            s.faces[f].outer.half_edges.push(planora_kernel::HalfEdge {
                edge: e2,
                forward: true,
            });
        }
        (s, t, w, e1, e2)
    }

    /// Ids der Kanten umdrehen (Schleifen zeigen auf die neuen Ids).
    fn reversed_edge_ids(s: &Solid) -> Solid {
        let mut n = s.clone();
        let m = s.edges.len();
        let mut edges: Arena<Edge> = Arena::new();
        let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
        for id in ids.iter().rev() {
            edges.push(s.edges[*id].clone());
        }
        n.edges = edges;
        let fids: Vec<Id<Face>> = n.faces.iter().map(|(i, _)| i).collect();
        for fid in fids {
            let f = &mut n.faces[fid];
            for lp in std::iter::once(&mut f.outer).chain(f.inner.iter_mut()) {
                for he in &mut lp.half_edges {
                    he.edge = Id::from_index(m - 1 - he.edge.index());
                }
            }
        }
        n
    }

    #[test]
    fn sister_edges_between_the_same_faces_are_told_apart_by_geometry() {
        let (old, _, _, e1, e2) = slot_like();
        let new = reversed_edge_ids(&old);
        let m = old.edges.len();
        assert_eq!(
            refind_edge(&old, e1, &new).unwrap().index(),
            m - 1 - e1.index()
        );
        assert_eq!(
            refind_edge(&old, e2, &new).unwrap().index(),
            m - 1 - e2.index()
        );
    }

    #[test]
    fn vanished_edge_is_not_replaced_by_its_sister() {
        let (old, _, _, e1, e2) = slot_like();
        // e1 entfällt ganz (aus der Arena und aus allen Schleifen); e2 bleibt.
        let mut new = old.clone();
        let mut edges: Arena<Edge> = Arena::new();
        for (id, e) in old.edges.iter() {
            if id != e1 {
                edges.push(e.clone());
            }
        }
        new.edges = edges;
        let fids: Vec<Id<Face>> = new.faces.iter().map(|(i, _)| i).collect();
        for fid in fids {
            let f = &mut new.faces[fid];
            for lp in std::iter::once(&mut f.outer).chain(f.inner.iter_mut()) {
                lp.half_edges.retain(|he| he.edge != e1);
                for he in &mut lp.half_edges {
                    if he.edge.index() > e1.index() {
                        he.edge = Id::from_index(he.edge.index() - 1);
                    }
                }
            }
        }
        assert_eq!(
            refind_edge(&old, e1, &new),
            None,
            "leeren, nicht Schwesterkante"
        );
        assert!(
            refind_edge(&old, e2, &new).is_some(),
            "Schwesterkante selbst bleibt"
        );
    }

    #[test]
    fn twin_that_moved_by_a_fraction_is_not_refound() {
        let base = cube();
        let t = top(&base);
        let b = base
            .faces
            .iter()
            .min_by(|a, c| {
                let z = |i| face_centroid(&base, i).unwrap().z;
                z(a.0).total_cmp(&z(c.0))
            })
            .map(|(id, _)| id)
            .unwrap();
        let old = tagged(&base, |id| {
            if id == t || id == b {
                "Zwilling".into()
            } else {
                format!("Wand {}", id.index())
            }
        });
        let nudged = AnalyticKernel::default()
            .transform(
                &old,
                &planora_math::DMat4::from_translation(DVec3::new(1e-3, 0.0, 0.0)),
            )
            .unwrap();
        assert_eq!(
            refind_face(&old, t, &nudged),
            None,
            "Zwillinge nur unverändert"
        );
        // Eine eindeutig markierte Fläche folgt derselben Verschiebung über ihre Marke.
        let wall = old
            .faces
            .iter()
            .map(|(i, _)| i)
            .find(|i| *i != t && *i != b)
            .unwrap();
        assert!(refind_face(&old, wall, &nudged).is_some());
    }

    #[test]
    fn missing_ids_give_none() {
        let s = cube();
        assert_eq!(refind_face(&s, Id::from_index(1000), &s), None);
        assert_eq!(refind_edge(&s, Id::from_index(1000), &s), None);
    }
}
