//! Gleiche Flächen nach dem Verbinden zusammenführen (TP 5b, Handtest Drehen Befund 5).
//!
//! Zwei Flächen auf demselben Träger (dieselbe Ebene; derselbe Zylinder oder Kegel um dieselbe
//! Achse, rund oder elliptisch), gleich orientiert und durch eine Kante getrennt, werden wie in
//! Fusion eine Fläche. Deckt ein Zylinder- oder Kegelband danach den vollen Umlauf, bleibt eine der
//! trennenden Kanten als Naht (wie bei einer vollen Drehung). Danach werden Kanten, die sich an
//! einer Ecke nur noch fortsetzen (Geraden auf einer Geraden, Bögen auf einem Kreis), zu einer
//! Kante.
//!
//! Gilt für jedes Verbinden (Extrudieren, Drehen); das Ergebnis wird geprüft, sonst bleibt der
//! Körper unverändert.

use crate::boolean::face_geom;
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::face_ops::arrange::with_patches;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::{Arena, Id};
use crate::rim::rim_range;
use crate::topology::{
    Edge, Face, HalfEdge, Loop, Solid, UnionFind, Vertex, connected_shells, edge_uses,
};
use crate::validate::validate_with;
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::collections::HashSet;

/// Winkelgrenze, unter der zwei Achsen oder Normalen als gleich gelten (1 − cos).
const DIR_TOL: f64 = 1e-12;
/// Rest (Bogenmaß), bis zu dem Winkelbereiche aneinanderstoßen bzw. den Umlauf decken.
const ANGLE_TOL: f64 = 1e-9;
/// Stützpunkte je gekrümmter Kante für den Flächeninhalt einer Schleife.
const CURVE_SAMPLES: usize = 16;

/// Art des gemeinsamen Trägers zweier Flächen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carrier {
    Plane,
    /// Zylinder oder Kegel (Winkel `u` um die Achse, Höhe `v`).
    Revolved,
}

/// Führt gleiche Flächen von `solid` zusammen; `None`, wenn es nichts zusammenzuführen gibt oder
/// das Ergebnis nicht gültig wäre.
pub fn merge_same_faces(solid: &Solid, tol: &Tolerance) -> Option<Solid> {
    merge_same_faces_at(solid, tol, None)
}

/// Wie [`merge_same_faces_at`], auch für Zylinder- und Kegelstücke, die nach einem Schnitt noch den
/// Bereich der ganzen Fläche tragen (halbe Bohrung). Eigener Weg, damit sich Körper älterer
/// Schritte nicht ändern.
pub fn merge_split_faces_at(solid: &Solid, tol: &Tolerance, tool: Option<u64>) -> Option<Solid> {
    merge_same_faces_at(&with_patches(solid, tol), tol, tool)
}

/// Wie [`merge_same_faces`]; mit `tool = Some(o)` nur an der Berührung des Werkzeugs (Flächen mit
/// der Herkunft `o`) mit dem übrigen Körper (Fix-Runde 1, I1): Eine Kante fällt nur weg, wenn
/// genau eine ihrer beiden Flächen vom Werkzeug stammt; Flächen ohne Werkzeug-Anteil bleiben
/// unberührt. Die zusammengeführte Fläche trägt die Marke ihrer ersten Fläche, die nicht vom
/// Werkzeug stammt – Bezüge auf den Zielkörper bleiben so auflösbar.
pub fn merge_same_faces_at(solid: &Solid, tol: &Tolerance, tool: Option<u64>) -> Option<Solid> {
    let from_tool = |f: Id<Face>| {
        tool.is_some_and(|o| solid.faces[f].tag.as_ref().is_some_and(|t| t.origin == o))
    };
    let face_ids: Vec<Id<Face>> = solid.faces.iter().map(|(id, _)| id).collect();
    let pos = |f: Id<Face>| face_ids.iter().position(|&x| x == f);
    let uses = edge_uses(solid);
    let mut uf = UnionFind::new(face_ids.len());
    let mut removed: HashSet<Id<Edge>> = HashSet::new();
    let mut carrier: Vec<Option<Carrier>> = vec![None; face_ids.len()];
    for (eid, edge) in solid.edges.iter() {
        let [ua, ub] = uses[eid.index()][..] else {
            continue;
        };
        let (fa, fb) = (ua.0, ub.0);
        if fa == fb || edge.is_point() {
            continue;
        }
        let (ha, hb) = (solid.half_edge_at(ua), solid.half_edge_at(ub));
        if ha.forward == hb.forward {
            continue;
        }
        if tool.is_some() && from_tool(fa) == from_tool(fb) {
            continue;
        }
        let Some(c) = same_carrier(&solid.faces[fa], &solid.faces[fb], tol) else {
            continue;
        };
        // Zwischen Zylinder- oder Kegelstücken trennt nur eine Meridiankante (gerade).
        if c == Carrier::Revolved && !matches!(edge.curve, Curve::Line { .. }) {
            continue;
        }
        let (Some(ia), Some(ib)) = (pos(fa), pos(fb)) else {
            continue;
        };
        uf.union(ia, ib);
        carrier[ia] = Some(c);
        carrier[ib] = Some(c);
        removed.insert(eid);
    }
    if removed.is_empty() {
        return None;
    }

    // Gruppen in Reihenfolge ihrer ersten Fläche.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of_root: Vec<Option<usize>> = vec![None; face_ids.len()];
    for i in 0..face_ids.len() {
        let r = uf.find(i);
        match group_of_root[r] {
            Some(g) => groups[g].push(i),
            None => {
                group_of_root[r] = Some(groups.len());
                groups.push(vec![i]);
            }
        }
    }

    // Trennt eine Kante zwei Flächen derselben Gruppe, fällt sie mit weg (sonst stünde sie mitten
    // in der zusammengeführten Fläche); das betrifft nur Flächen, die ohnehin eins werden.
    if tool.is_some() {
        for (eid, edge) in solid.edges.iter() {
            let [ua, ub] = uses[eid.index()][..] else {
                continue;
            };
            let (Some(ia), Some(ib)) = (pos(ua.0), pos(ub.0)) else {
                continue;
            };
            if ia != ib
                && uf.find(ia) == uf.find(ib)
                && !edge.is_point()
                && solid.half_edge_at(ua).forward != solid.half_edge_at(ub).forward
                && (carrier[ia] != Some(Carrier::Revolved)
                    || matches!(edge.curve, Curve::Line { .. }))
            {
                removed.insert(eid);
            }
        }
    }

    let mut merged: Vec<Option<Face>> = vec![None; groups.len()];
    let mut kept_seams: HashSet<Id<Edge>> = HashSet::new();
    let mut any = false;
    for (g, members) in groups.iter().enumerate() {
        if members.len() < 2 {
            continue;
        }
        let faces: Vec<Id<Face>> = members.iter().map(|&i| face_ids[i]).collect();
        let inside: HashSet<Id<Edge>> = removed
            .iter()
            .copied()
            .filter(|e| uses[e.index()].iter().all(|u| faces.contains(&u.0)))
            .collect();
        let face = match carrier[members[0]] {
            Some(Carrier::Plane) => merge_planar(solid, &faces, &inside),
            Some(Carrier::Revolved) => merge_revolved(solid, &faces, &inside).map(|(f, seam)| {
                if let Some(s) = seam {
                    kept_seams.insert(s);
                }
                f
            }),
            None => None,
        };
        // Marke: die erste Fläche, die nicht vom Werkzeug stammt (Bezüge auf den Zielkörper).
        let face = face.map(|mut f| {
            if let Some(&keep) = faces.iter().find(|&&m| !from_tool(m)) {
                f.tag = solid.faces[keep].tag.clone();
            }
            f
        });
        if face.is_some() {
            any = true;
        }
        merged[g] = face;
    }
    if !any {
        return None;
    }

    // Neuer Körper: gleiche Ecken und Kanten, die Flächen jeder Gruppe als eine (an der Stelle
    // ihrer ersten Fläche).
    let mut out = Solid {
        vertices: solid.vertices.clone(),
        edges: solid.edges.clone(),
        faces: Arena::new(),
        shells: Vec::new(),
    };
    let mut touched: Vec<Id<Vertex>> = Vec::new();
    for (i, id) in face_ids.iter().enumerate() {
        let g = group_of_root[uf.find(i)].expect("every face is in a group");
        match &merged[g] {
            Some(f) => {
                if groups[g][0] == i {
                    out.add_face(f.clone());
                }
            }
            None => {
                out.add_face(solid.faces[*id].clone());
            }
        }
    }
    for e in removed.iter().filter(|e| !kept_seams.contains(e)) {
        let edge = &solid.edges[*e];
        touched.extend([edge.start, edge.end]);
    }
    touched.sort_by_key(|v| v.index());
    touched.dedup();
    for v in touched {
        merge_collinear_at(&mut out, v);
        merge_cocircular_at(&mut out, v, tol);
    }
    let mut out = without_unused(&out);
    out.shells = connected_shells(&out);
    validate_with(&out, tol).ok()?;
    Some(out)
}

/// Liegen die Flächen auf demselben Träger und zeigen ihre Außennormalen gleich?
fn same_carrier(a: &Face, b: &Face, tol: &Tolerance) -> Option<Carrier> {
    if a.same_sense != b.same_sense {
        return None;
    }
    let same_axis = |fa: &Frame, fb: &Frame| {
        fa.z.dot(fb.z) > 1.0 - DIR_TOL && (fb.origin - fa.origin).length() <= tol.linear
    };
    match (&a.surface, &b.surface) {
        (Surface::Plane { frame: fa }, Surface::Plane { frame: fb }) => (fa.z.dot(fb.z)
            > 1.0 - DIR_TOL
            && (fb.origin - fa.origin).dot(fa.z).abs() <= tol.linear)
            .then_some(Carrier::Plane),
        (
            Surface::Cylinder {
                frame: fa,
                radius: ra,
            },
            Surface::Cylinder {
                frame: fb,
                radius: rb,
            },
        ) => (same_axis(fa, fb) && (ra - rb).abs() <= tol.linear).then_some(Carrier::Revolved),
        (
            Surface::Cone {
                frame: fa,
                radius: ra,
                slope: sa,
            },
            Surface::Cone {
                frame: fb,
                radius: rb,
                slope: sb,
            },
        ) => (same_axis(fa, fb) && (ra - rb).abs() <= tol.linear && (sa - sb).abs() <= DIR_TOL)
            .then_some(Carrier::Revolved),
        (
            Surface::EllipticCylinder {
                frame: fa,
                major: aa,
                minor: ba,
            },
            Surface::EllipticCylinder {
                frame: fb,
                major: ab,
                minor: bb,
            },
        ) => (same_axis(fa, fb)
            && same_line(fa.x, fb.x)
            && (aa - ab).abs() <= tol.linear
            && (ba - bb).abs() <= tol.linear)
            .then_some(Carrier::Revolved),
        (
            Surface::EllipticCone {
                frame: fa,
                radius: ra,
                slope: sa,
                ratio: ka,
            },
            Surface::EllipticCone {
                frame: fb,
                radius: rb,
                slope: sb,
                ratio: kb,
            },
        ) => (same_axis(fa, fb)
            && same_line(fa.x, fb.x)
            && (ra - rb).abs() <= tol.linear
            && (ra * ka - rb * kb).abs() <= tol.linear
            && (sa - sb).abs() <= DIR_TOL
            && (sa * ka - sb * kb).abs() <= DIR_TOL)
            .then_some(Carrier::Revolved),
        _ => None,
    }
}

/// Liegen die Richtungen auf einer Geraden? Die große Halbachse zeigt nach beiden Seiten.
fn same_line(a: DVec3, b: DVec3) -> bool {
    a.dot(b).abs() > 1.0 - DIR_TOL
}

/// Alle Halbkanten der Flächen `faces` ohne die Kanten `skip`.
fn pool(solid: &Solid, faces: &[Id<Face>], skip: &HashSet<Id<Edge>>) -> Vec<HalfEdge> {
    faces
        .iter()
        .flat_map(|&f| {
            let face = &solid.faces[f];
            std::iter::once(&face.outer).chain(face.inner.iter())
        })
        .flat_map(|lp| lp.half_edges.iter().copied())
        .filter(|h| !skip.contains(&h.edge))
        .collect()
}

/// Fügt Halbkanten zu geschlossenen Schleifen; `None`, wenn eine Ecke mehrdeutig ist (mehr als
/// eine freie Fortsetzung) oder eine Schleife offen bleibt.
fn chain(solid: &Solid, pool: &[HalfEdge]) -> Option<Vec<Loop>> {
    let mut used = vec![false; pool.len()];
    let mut loops = Vec::new();
    for first in 0..pool.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let start = solid.half_edge_start(pool[first]);
        let mut lp = vec![pool[first]];
        let mut at = solid.half_edge_end(pool[first]);
        while at != start {
            let mut next =
                (0..pool.len()).filter(|&k| !used[k] && solid.half_edge_start(pool[k]) == at);
            let k = next.next()?;
            if next.next().is_some() {
                return None;
            }
            used[k] = true;
            lp.push(pool[k]);
            at = solid.half_edge_end(pool[k]);
        }
        loops.push(Loop { half_edges: lp });
    }
    Some(loops)
}

/// Ebene Flächen einer Gruppe als eine Fläche: genau eine Schleife mit positivem Inhalt um die
/// Außennormale (außen), die übrigen negativ (Löcher).
fn merge_planar(solid: &Solid, faces: &[Id<Face>], inside: &HashSet<Id<Edge>>) -> Option<Face> {
    let first = &solid.faces[faces[0]];
    let Surface::Plane { frame } = &first.surface else {
        return None;
    };
    let n = if first.same_sense { frame.z } else { -frame.z };
    let loops = chain(solid, &pool(solid, faces, inside))?;
    let areas: Vec<f64> = loops.iter().map(|lp| loop_area(solid, lp, n)).collect();
    let largest = areas.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
    let eps = 1e-9 * largest.max(1.0);
    let outer: Vec<usize> = (0..loops.len()).filter(|&i| areas[i] > eps).collect();
    if outer.len() != 1 || areas.iter().any(|a| a.abs() <= eps) {
        return None;
    }
    let o = outer[0];
    let mut inner = Vec::new();
    let mut outer_loop = None;
    for (i, lp) in loops.into_iter().enumerate() {
        if i == o {
            outer_loop = Some(lp);
        } else {
            inner.push(lp);
        }
    }
    Some(Face {
        outer: outer_loop?,
        inner,
        ..first.clone()
    })
}

/// Winkel des Punktes bzw. der Richtung `d` um die Achse von `f` (ab `f.x`).
fn angle_in(f: &Frame, d: DVec3) -> f64 {
    d.dot(f.y).atan2(d.dot(f.x))
}

/// `f` um seine z-Achse um `angle` gedreht (Rechtsdrehung).
fn rotated(f: &Frame, angle: f64) -> Frame {
    let (sin, cos) = angle.sin_cos();
    Frame {
        origin: f.origin,
        x: f.x * cos + f.y * sin,
        y: f.y * cos - f.x * sin,
        z: f.z,
    }
}

/// Zylinder- oder Kegelstücke einer Gruppe als eine Fläche. Die Winkelbereiche müssen
/// aneinanderstoßen; decken sie den Umlauf, bleibt eine trennende Kante als Naht (zurückgegeben).
fn merge_revolved(
    solid: &Solid,
    faces: &[Id<Face>],
    inside: &HashSet<Id<Edge>>,
) -> Option<(Face, Option<Id<Edge>>)> {
    let first = &solid.faces[faces[0]];
    let base = *first.surface.frame();
    // Winkelbereiche im Rahmen der ersten Fläche.
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &f in faces {
        let face = &solid.faces[f];
        // Nach einem Schnitt trägt ein Stück noch den Bereich der ganzen Fläche. Elliptische
        // Flächen zählen deshalb ihren wirklichen Rand; runde bleiben wie bisher, damit sich die
        // Flächen alter Dateien nicht ändern.
        let p = if face.surface.is_elliptic() {
            rim_range(&face_geom(solid, f))?
        } else {
            face.patch?
        };
        let phi = angle_in(&base, face.surface.frame().x);
        spans.push((phi + p.u0, p.u1 - p.u0));
        v0 = v0.min(p.v0);
        v1 = v1.max(p.v1);
    }
    let total: f64 = spans.iter().map(|s| s.1).sum();
    let wrap = |a: f64| a.rem_euclid(TAU);
    let meets = |a: f64, b: f64| {
        let d = wrap(a - b);
        d < ANGLE_TOL || TAU - d < ANGLE_TOL
    };
    let full = (total - TAU).abs() < ANGLE_TOL * spans.len() as f64;
    if !full && total > TAU {
        return None;
    }
    // Anfang des Bandes: ein Bereich, an dessen Anfang kein anderer endet (beim vollen Umlauf
    // gleich welcher); jeder weitere muss am Ende eines anderen beginnen.
    let start = if full {
        spans[0].0
    } else {
        let free: Vec<f64> = spans
            .iter()
            .map(|s| s.0)
            .filter(|&a| !spans.iter().any(|t| meets(t.0 + t.1, a)))
            .collect();
        let [a] = free[..] else {
            return None;
        };
        a
    };
    for s in &spans {
        if !meets(s.0, start) && !spans.iter().any(|t| meets(t.0 + t.1, s.0)) {
            return None;
        }
    }
    // Runde Flächen beginnen danach bei `u = 0`; der Rahmen einer elliptischen liegt fest, bei ihr
    // beginnt der Bereich beim Winkel selbst.
    let starting_at = |angle: f64| match &first.surface {
        Surface::Cylinder { radius, .. } => Some((
            Surface::Cylinder {
                frame: rotated(&base, angle),
                radius: *radius,
            },
            0.0,
        )),
        Surface::Cone { radius, slope, .. } => Some((
            Surface::Cone {
                frame: rotated(&base, angle),
                radius: *radius,
                slope: *slope,
            },
            0.0,
        )),
        s if s.is_elliptic() => Some((s.clone(), angle)),
        _ => None,
    };
    if !full {
        let loops = chain(solid, &pool(solid, faces, inside))?;
        let [outer] = <[Loop; 1]>::try_from(loops).ok()?;
        let (surface, u0) = starting_at(start)?;
        let face = Face {
            surface,
            outer,
            inner: vec![],
            patch: Some(UvRect {
                u0,
                u1: u0 + total,
                v0,
                v1,
            }),
            ..first.clone()
        };
        return Some((face, None));
    }
    // Voller Umlauf: eine trennende Kante bleibt als Naht und verbindet die beiden Randkreise
    // (wie bei der vollen Drehung: Naht hin, oberer Rand, Naht zurück, unterer Rand).
    let seam = inside.iter().copied().min_by_key(|e| e.index())?;
    let mut skip = inside.clone();
    skip.insert(seam);
    let loops = chain(solid, &pool(solid, faces, &skip))?;
    let [la, lb] = <[Loop; 2]>::try_from(loops).ok()?;
    let s = &solid.edges[seam];
    let (sa, sb) = (s.start, s.end);
    let starting = |lp: &Loop, v: Id<Vertex>| -> Option<Vec<HalfEdge>> {
        let k = lp
            .half_edges
            .iter()
            .position(|h| solid.half_edge_start(*h) == v)?;
        let mut hs = lp.half_edges.clone();
        hs.rotate_left(k);
        Some(hs)
    };
    let (at_b, at_a) = match (starting(&la, sb), starting(&lb, sa)) {
        (Some(x), Some(y)) => (x, y),
        _ => (starting(&lb, sb)?, starting(&la, sa)?),
    };
    let mut half_edges = vec![HalfEdge {
        edge: seam,
        forward: true,
    }];
    half_edges.extend(at_b);
    half_edges.push(HalfEdge {
        edge: seam,
        forward: false,
    });
    half_edges.extend(at_a);
    let p = solid.vertices[sa].point;
    let (surface, u0) = starting_at(first.surface.project(p).0)?;
    let face = Face {
        surface,
        outer: Loop { half_edges },
        inner: vec![],
        patch: Some(UvRect {
            u0,
            u1: u0 + TAU,
            v0,
            v1,
        }),
        ..first.clone()
    };
    Some((face, Some(seam)))
}

/// Vorzeichenbehafteter Inhalt einer Schleife um die Normale `n` (gekrümmte Kanten über
/// Stützpunkte).
fn loop_area(solid: &Solid, lp: &Loop, n: DVec3) -> f64 {
    let mut pts: Vec<DVec3> = Vec::new();
    for h in &lp.half_edges {
        let e = &solid.edges[h.edge];
        let samples = if matches!(e.curve, Curve::Line { .. }) || e.is_point() {
            1
        } else {
            CURVE_SAMPLES
        };
        for k in 0..samples {
            let s = k as f64 / samples as f64;
            let t = if h.forward {
                e.t0 + (e.t1 - e.t0) * s
            } else {
                e.t1 + (e.t0 - e.t1) * s
            };
            pts.push(e.curve.point(t));
        }
    }
    let Some(&o) = pts.first() else {
        return 0.0;
    };
    pts.windows(2)
        .map(|w| (w[0] - o).cross(w[1] - o).dot(n))
        .sum::<f64>()
        * 0.5
}

/// Rahmen und Halbachsen eines Kreises oder einer Ellipse.
fn conic(c: &Curve) -> Option<(Frame, f64, f64)> {
    match c {
        Curve::Circle { frame, radius } => Some((*frame, *radius, *radius)),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => Some((*frame, *major, *minor)),
        Curve::Line { .. } | Curve::Nurbs(_) => None,
    }
}

/// Treffen sich an der Ecke `v` genau zwei Bögen desselben Kreises oder derselben Ellipse,
/// die in jeder Schleife unmittelbar aufeinander folgen, werden sie ein Bogen (ein ganzer Kreis
/// oder eine ganze Ellipse, wenn sie den Umlauf schließen). Sonst bleibt alles, wie es ist.
pub(crate) fn merge_cocircular_at(solid: &mut Solid, v: Id<Vertex>, tol: &Tolerance) {
    let mut at_v: Vec<Id<Edge>> = solid
        .faces
        .iter()
        .flat_map(|(_, f)| std::iter::once(&f.outer).chain(&f.inner))
        .flat_map(|lp| lp.half_edges.iter().map(|h| h.edge))
        .filter(|&e| {
            let e = &solid.edges[e];
            e.start == v || e.end == v
        })
        .collect();
    at_v.sort_by_key(|e| e.index());
    at_v.dedup();
    let [e1, e2] = at_v[..] else {
        return;
    };
    let (c1, c2) = (&solid.edges[e1], &solid.edges[e2]);
    let (Some((f1, a1, b1)), Some((f2, a2, b2))) = (conic(&c1.curve), conic(&c2.curve)) else {
        return;
    };
    let round = |c: &Curve| matches!(c, Curve::Circle { .. });
    if c1.start == c1.end
        || c2.start == c2.end
        || round(&c1.curve) != round(&c2.curve)
        || (a1 - a2).abs() > tol.linear
        || (b1 - b2).abs() > tol.linear
        || (f1.origin - f2.origin).length() > tol.linear
        || !same_line(f1.z, f2.z)
        || !(round(&c1.curve) || same_line(f1.x, f2.x))
    {
        return;
    }
    // Bogenlängen (Bogenmaß) im Drehsinn von `f1`: e1 von a nach v, e2 von v nach b.
    let sense = |e: &Edge, from: Id<Vertex>| {
        let Some((frame, ..)) = conic(&e.curve) else {
            return 0.0;
        };
        let k = if frame.z.dot(f1.z) > 0.0 { 1.0 } else { -1.0 };
        let d = (e.t1 - e.t0) * k;
        if e.start == from { d } else { -d }
    };
    let a = if c1.start == v { c1.end } else { c1.start };
    let b = if c2.start == v { c2.end } else { c2.start };
    let (s1, s2) = (sense(c1, a), sense(c2, v));
    if s1 * s2 <= 0.0 {
        return;
    }
    let total = s1 + s2;
    let closed = (total.abs() - TAU).abs() < ANGLE_TOL;
    if closed != (a == b) || total.abs() > TAU + ANGLE_TOL {
        return;
    }
    let frame = if total > 0.0 {
        f1
    } else {
        Frame {
            y: -f1.y,
            z: -f1.z,
            ..f1
        }
    };
    let curve = if round(&c1.curve) {
        Curve::Circle { frame, radius: a1 }
    } else {
        Curve::Ellipse {
            frame,
            major: a1,
            minor: b1,
        }
    };
    let t0 = curve.project(solid.vertices[a].point);
    let t1 = if closed { t0 + TAU } else { t0 + total.abs() };
    let merged = solid.add_edge(curve, t0, t1, a, b);
    replace_pair(solid, v, e1, e2, merged);
}

/// Ersetzt in allen Schleifen das Paar e1, e2 an der Ecke `v` durch `merged` (läuft wie e1 → e2);
/// folgt das Paar irgendwo nicht unmittelbar aufeinander, bleibt alles unverändert.
fn replace_pair(solid: &mut Solid, v: Id<Vertex>, e1: Id<Edge>, e2: Id<Edge>, merged: Id<Edge>) {
    let into_v = |s: &Solid, h: &HalfEdge| s.half_edge_end(*h) == v;
    let mut patched: Vec<(Id<Face>, usize, Loop)> = Vec::new();
    for (fid, f) in solid.faces.iter() {
        for (li, lp) in std::iter::once(&f.outer).chain(&f.inner).enumerate() {
            if !lp.half_edges.iter().any(|h| h.edge == e1 || h.edge == e2) {
                continue;
            }
            let mut hs = lp.half_edges.clone();
            if (hs[0].edge == e1 || hs[0].edge == e2) && !into_v(solid, &hs[0]) {
                hs.rotate_right(1);
            }
            let n = hs.len();
            let mut out: Vec<HalfEdge> = Vec::with_capacity(n);
            let mut skip_first = false;
            let mut i = 0;
            while i < n {
                let h = hs[i];
                if h.edge == e1 || h.edge == e2 {
                    let j = (i + 1) % n;
                    let g = hs[j];
                    let pair = (g.edge == e1 || g.edge == e2) && g.edge != h.edge;
                    if !pair || !into_v(solid, &h) {
                        return;
                    }
                    // Kommt die Schleife über e1 an, läuft sie wie die neue Kante.
                    out.push(HalfEdge {
                        edge: merged,
                        forward: h.edge == e1,
                    });
                    if j == 0 {
                        skip_first = true;
                    }
                    i += 2;
                } else {
                    out.push(h);
                    i += 1;
                }
            }
            if skip_first {
                out.remove(0);
            }
            patched.push((fid, li, Loop { half_edges: out }));
        }
    }
    for (fid, li, lp) in patched {
        let f = &mut solid.faces[fid];
        if li == 0 {
            f.outer = lp;
        } else {
            f.inner[li - 1] = lp;
        }
    }
}
