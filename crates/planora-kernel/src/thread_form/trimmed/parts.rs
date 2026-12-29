//! Hilfskörper und vorläufige Marken für den Schnitt.

use super::{CREST, CUT, OWN, trim};
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::extrude::extrude;
use crate::geometry::Surface;
use crate::ids::{Arena, Id};
use crate::profile::{Profile, ProfileLoop};
use crate::thread_form::ThreadFormError;
use crate::thread_form::rejoin::rejoin;
use crate::topology::{Face, FaceTag, Solid, Vertex};
use planora_math::{DVec2, DVec3, Frame, Tolerance};

/// Fügt gerade Kanten wieder zusammen, die erst das Trennen von `whole` geteilt hat.
pub(in crate::thread_form) fn without_split_edges(
    mut solid: Solid,
    whole: &Solid,
    tol: &Tolerance,
) -> Solid {
    let before: Vec<DVec3> = whole.vertices.iter().map(|(_, v)| v.point).collect();
    let new: Vec<Id<Vertex>> = solid
        .vertices
        .iter()
        .filter(|(_, v)| before.iter().all(|p| p.distance(v.point) > tol.linear))
        .map(|(id, _)| id)
        .collect();
    for v in new {
        merge_collinear_at(&mut solid, v);
    }
    without_unused(&solid)
}

/// Prisma über Kreisen um den Ursprung: der erste außen, die übrigen Löcher.
pub(in crate::thread_form) fn prism(
    radii: Vec<f64>,
    frame: &Frame,
    height: f64,
    tol: &Tolerance,
) -> Result<Solid, ThreadFormError> {
    let mut circles = radii
        .into_iter()
        .map(|r| ProfileLoop::circle(DVec2::ZERO, r));
    let profile = Profile {
        outer: circles.next().ok_or(ThreadFormError::Wall)?,
        holes: circles.collect(),
    };
    let mut solid = extrude(&profile, frame, height, tol).map_err(trim)?;
    mark(&mut solid, |_, _| Some(provisional(CUT, 0)));
    Ok(solid)
}

/// Der Kern im Loch einer Hülse, deren Außenwand den Radius `outer` hat.
pub(super) fn core(sleeve: &Solid, outer: f64, tol: &Tolerance) -> Solid {
    let mut out = Solid {
        faces: Arena::new(),
        ..sleeve.clone()
    };
    let around = |f: &Face| {
        matches!(f.surface, Surface::Cylinder { radius, .. }
            if (radius - outer).abs() <= tol.linear)
    };
    for (_, face) in sleeve.faces.iter().filter(|(_, f)| !around(f)) {
        let mut face = face.clone();
        if let [hole] = &face.inner[..] {
            // Stirn: Aus ihrem Loch wird die Fläche.
            face.outer = hole.reversed();
            face.inner.clear();
        } else {
            face.outer = face.outer.reversed();
            face.same_sense = !face.same_sense;
        }
        out.add_face(face);
    }
    out.seal();
    without_unused(&out)
}

pub(in crate::thread_form) fn provisional(origin: u64, index: usize) -> FaceTag {
    FaceTag {
        origin,
        role: index.to_string(),
    }
}

/// Gibt jeder Fläche die Marke `new(Nummer, bisherige Marke)`.
pub(in crate::thread_form) fn mark(
    solid: &mut Solid,
    new: impl Fn(usize, &Option<FaceTag>) -> Option<FaceTag>,
) {
    for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut solid.faces[id];
        face.tag = new(id.index(), &face.tag);
    }
}

/// Legt den Ursprung von Kegeln, der jenseits ihrer Spitze liegt, auf die Fläche. Der
/// Schnittrechner für Freiformflächen lehnt sie sonst ab.
pub(in crate::thread_form) fn raise_cones(solid: &mut Solid) {
    for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let Face { surface, patch, .. } = &mut solid.faces[id];
        let (
            Surface::Cone {
                frame,
                radius,
                slope,
            },
            Some(patch),
        ) = (surface, patch)
        else {
            continue;
        };
        if *radius < 0.0 {
            let v = 0.5 * (patch.v0 + patch.v1);
            frame.origin = frame.point(0.0, 0.0, v);
            *radius += *slope * v;
            patch.v0 -= v;
            patch.v1 -= v;
        }
    }
}

/// Fügt Flächen wieder zusammen, die erst das Trennen und Vereinigen geteilt hat.
pub(in crate::thread_form) fn rejoined(solid: Solid, tol: &Tolerance) -> Solid {
    rejoin(solid, tol, &|a, b| {
        // Die Abschnitte der Spitze bleiben eigene Flächen, wie am glatten Gewinde.
        let own = own_index(a).is_some() || own_index(b).is_some();
        own && source(a).is_some() && source(a) == source(b)
    })
}

/// Fläche des Körpers, zu der diese am Ende gehört.
pub(in crate::thread_form) fn source(face: &Face) -> Option<Id<Face>> {
    let tag = face.tag.as_ref();
    let tag = tag.filter(|t| t.origin == OWN || t.origin == CREST)?;
    tag.role.parse().ok().map(Id::from_index)
}

pub(in crate::thread_form) fn origin(solid: &Solid, face: Id<Face>) -> Option<u64> {
    solid.faces[face].tag.as_ref().map(|t| t.origin)
}

/// Nummer der Fläche des Körpers, von der diese stammt.
pub(in crate::thread_form) fn own_index(face: &Face) -> Option<usize> {
    let tag = face.tag.as_ref().filter(|t| t.origin == OWN)?;
    tag.role.parse().ok()
}

/// Liegen beide Flächen in einer Ebene, das Material auf derselben Seite?
pub(in crate::thread_form) fn same_plane(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    let (Surface::Plane { frame: fa }, Surface::Plane { frame: fb }) = (&a.surface, &b.surface)
    else {
        return false;
    };
    let side = |f: &Frame, same: bool| if same { f.z } else { -f.z };
    let (na, nb) = (side(fa, a.same_sense), side(fb, b.same_sense));
    na.dot(nb) > 1.0 - 1e-12 && (fb.origin - fa.origin).dot(na).abs() <= tol.linear
}
