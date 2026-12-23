//! Anordnung versetzter Träger (Entwurf §5.2): Die Trägerstücke werden an allen Schnittkurven
//! zerlegt; aus den Zellen, vor und hinter denen `inside` verschieden ausfällt, entsteht der Körper.

use super::carrier::{feet, patch_face};
use super::error::FaceOpError;
use crate::boolean::{CurveSurface, Region};
use crate::boolean::{
    FaceGeom, Piece, Seg, SurfaceIntersection, curve_in_face, curve_surface_roots, interior_point,
    intersect_surfaces, mutual_sections, reverse_loop, seg_intersections, sew, split_face,
};
use crate::face_merge::merge_same_faces;
use crate::geometry::{Curve, Surface, UvRect};
use crate::topology::{FaceTag, Solid};
use crate::validate::validate_with;
use planora_math::{DVec3, Tolerance};

/// Eine Trägerfläche mit dem Stück, auf dem Zellen gesucht werden. Das Stück muss über die
/// gesuchten Zellen hinausreichen. Bei Drehflächen gilt immer der ganze Umlauf.
#[derive(Clone, Debug)]
pub struct Carrier {
    pub surface: Surface,
    pub patch: UvRect,
    pub tag: Option<FaceTag>,
    /// Kurven auf dem Träger, an denen er einen anderen nur berührt (mitgewanderte glatte
    /// Kanten). Der Flächenschnitt findet sie nicht.
    pub extra: Vec<Curve>,
}

/// Abstand der Proben vor und hinter einer Zelle, als Vielfaches von `tol.linear`.
const PROBE_FACTOR: f64 = 100.0;

/// Abstände (mm), in denen neben einem Kurvenstück geprüft wird, ob sich die Zugehörigkeit
/// ändert. Der kleinste erkennt schmale Zellen, die größeren flache Übergänge.
const SIDE_STEPS: [f64; 3] = [1e-3, 1e-2, 1e-1];

/// So weit (mm) neben einem bekannten Berührpunkt zählt eine gefundene Kreuzung als dieser Punkt:
/// Berühren sich zwei Kurven, liegen sie dort auf langer Strecke fast aufeinander.
const TOUCH_REACH: f64 = 0.05;

/// Vernähter Körper aus allen Zellen, vor und hinter denen `inside` verschieden ausfällt (die
/// Außenseite zeigt von `inside` weg). `None`: keine solche Zelle.
pub fn arrange(
    carriers: &[Carrier],
    inside: &dyn Fn(DVec3) -> bool,
    tol: &Tolerance,
) -> Result<Option<Solid>, FaceOpError> {
    let carriers = unite_coincident(carriers, tol);
    let faces: Vec<FaceGeom> = carriers
        .iter()
        .map(|c| patch_face(&c.surface, c.patch, c.tag.clone()))
        .collect();
    let mut sections = mutual_sections(&faces, tol)?;
    let mut extras: Vec<Vec<Seg>> = Vec::new();
    for (c, f) in carriers.iter().zip(&faces) {
        let mut own = Vec::new();
        for e in &c.extra {
            own.extend(curve_in_face(e, f, tol)?);
        }
        extras.push(own);
    }
    let all_extras: Vec<Seg> = extras.iter().flatten().cloned().collect();

    let mut pieces: Vec<Piece> = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        crate::boolean::budget::check()?;
        let probe = Probe { face, inside, tol };
        // Wo eine glatte Kante diesen Träger trifft, berühren sich seine Schnittkurven.
        let touch = touch_points(&all_extras, face, tol);
        let segs: Vec<(Seg, bool)> = std::mem::take(&mut sections[i])
            .into_iter()
            .map(|s| (s, false))
            .chain(extras[i].iter().map(|s| (s.clone(), true)))
            .collect();
        let segs = split_mutually(segs, &touch, tol);
        let segs: Vec<Seg> = segs
            .into_iter()
            .filter(|(s, always)| *always || probe.changes_across(s))
            .map(|(s, _)| s)
            .collect();
        let segs = without_loose_ends(segs, face, tol);
        for region in split_face(face, &segs, tol)? {
            if let Some(p) = probe.cell(region)? {
                pieces.push(p);
            }
        }
    }
    if pieces.is_empty() {
        return Ok(None);
    }
    let solid = sew(pieces, tol)?;
    let solid = merge_same_faces(&solid, tol).unwrap_or(solid);
    validate_with(&solid, tol)
        .map_err(|e| FaceOpError::Boolean(crate::BooleanError::ResultInvalid(e.to_string())))?;
    Ok(Some(solid))
}

/// Fasst Träger auf derselben Fläche zusammen: das Stück umschließt alle, die Marke ist die des
/// ersten.
fn unite_coincident(carriers: &[Carrier], tol: &Tolerance) -> Vec<Carrier> {
    let mut out: Vec<Carrier> = Vec::new();
    for c in carriers {
        let same = out.iter_mut().find(|o| {
            std::mem::discriminant(&o.surface) == std::mem::discriminant(&c.surface)
                && matches!(
                    intersect_surfaces(&o.surface, &c.surface, tol),
                    SurfaceIntersection::Coincident
                )
        });
        match same {
            Some(o) => {
                o.patch = united_patch(o, c);
                o.extra.extend(c.extra.iter().cloned());
            }
            None => out.push(c.clone()),
        }
    }
    out
}

/// Parameterbereich von `a`, der auch das Stück von `b` umschließt.
fn united_patch(a: &Carrier, b: &Carrier) -> UvRect {
    let p = b.patch;
    let mut r = a.patch;
    // Der Winkel um das Rohr läuft je nach Achsrichtung andersherum; das ganze Rohr deckt beides.
    if matches!(a.surface, Surface::Torus { .. } | Surface::Sphere { .. }) {
        r.v0 = r.v0.min(p.v0).min(-p.v1);
        r.v1 = r.v1.max(p.v1).max(-p.v0);
        return r;
    }
    for (u, v) in [(p.u0, p.v0), (p.u1, p.v0), (p.u0, p.v1), (p.u1, p.v1)] {
        let (u, v) = a.surface.project(b.surface.point(u, v));
        r.v0 = r.v0.min(v);
        r.v1 = r.v1.max(v);
        if matches!(a.surface, Surface::Plane { .. }) {
            r.u0 = r.u0.min(u);
            r.u1 = r.u1.max(u);
        }
    }
    r
}

/// Punkte, an denen die Kurvenstücke `extras` die Fläche treffen, ohne auf ihr zu liegen.
fn touch_points(extras: &[Seg], face: &FaceGeom, tol: &Tolerance) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for s in extras {
        let (a, b) = (s.t0.min(s.t1), s.t0.max(s.t1));
        if let CurveSurface::Roots(roots) = curve_surface_roots(&s.curve, a, b, &face.surface, tol)
        {
            for r in roots {
                let p = s.curve.point(r.t);
                if !out.iter().any(|q| q.distance(p) <= tol.linear) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Teilt die Stücke an ihren gegenseitigen Kreuzungen und an den Berührpunkten `touch`; gleiche
/// Stücke bleiben einmal. Der Merker „immer behalten“ gilt für alle Teile und gewinnt.
fn split_mutually(segs: Vec<(Seg, bool)>, touch: &[DVec3], tol: &Tolerance) -> Vec<(Seg, bool)> {
    let mut cuts: Vec<Vec<DVec3>> = vec![touch.to_vec(); segs.len()];
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            let (a, b) = (&segs[i].0, &segs[j].0);
            for (fa, fb) in seg_intersections(a, b, tol) {
                let p = a.at(fa);
                let flat = a.tangent_at(fa).cross(b.tangent_at(fb)).length() < TOUCH_REACH;
                if flat
                    && touch.iter().any(|q| {
                        q.distance(p) < TOUCH_REACH
                            && a.closest(*q).1 <= tol.linear
                            && b.closest(*q).1 <= tol.linear
                    })
                {
                    continue;
                }
                cuts[i].push(p);
                cuts[j].push(p);
            }
        }
    }
    let mut out: Vec<(Seg, bool)> = Vec::new();
    for ((s, always), cuts) in segs.into_iter().zip(cuts) {
        let mut fs: Vec<f64> = cuts
            .into_iter()
            .filter(|p| p.distance(s.start()) > tol.linear && p.distance(s.end()) > tol.linear)
            .filter_map(|p| {
                let (f, d) = s.closest(p);
                (d <= 2.0 * tol.linear && f > 0.0 && f < 1.0).then_some(f)
            })
            .collect();
        fs.sort_by(f64::total_cmp);
        let mut from = 0.0;
        let mut last = s.start();
        for f in fs.into_iter().chain([1.0]) {
            let here = s.at(f);
            if f < 1.0 && here.distance(last) <= 4.0 * tol.linear {
                continue;
            }
            let part = s.sub(from, f);
            (from, last) = (f, here);
            match out.iter_mut().find(|(o, _)| same_piece(o, &part, tol)) {
                Some((_, a)) => *a |= always,
                None => out.push((part, always)),
            }
        }
    }
    out
}

fn same_piece(a: &Seg, b: &Seg, tol: &Tolerance) -> bool {
    let near = |p: DVec3, q: DVec3| p.distance(q) <= 4.0 * tol.linear;
    ((near(a.start(), b.start()) && near(a.end(), b.end()))
        || (near(a.start(), b.end()) && near(a.end(), b.start())))
        && a.closest(b.at(0.5)).1 <= 4.0 * tol.linear
}

/// Entfernt Stücke mit einem freien Ende im Inneren der Fläche, bis keines mehr übrig ist.
fn without_loose_ends(mut segs: Vec<Seg>, face: &FaceGeom, tol: &Tolerance) -> Vec<Seg> {
    let near = 4.0 * tol.linear;
    let on_rim = |p: DVec3| face.loops.iter().flatten().any(|s| s.closest(p).1 <= near);
    loop {
        let ends: Vec<DVec3> = segs.iter().flat_map(|s| [s.start(), s.end()]).collect();
        let held =
            |p: DVec3| ends.iter().filter(|q| q.distance(p) <= near).count() > 1 || on_rim(p);
        let keep: Vec<bool> = segs
            .iter()
            .map(|s| held(s.start()) && held(s.end()))
            .collect();
        if keep.iter().all(|k| *k) {
            return segs;
        }
        let mut k = keep.into_iter();
        segs.retain(|_| k.next().unwrap_or(false));
    }
}

/// Proben vor und hinter den Zellen eines Trägers.
struct Probe<'a> {
    face: &'a FaceGeom,
    inside: &'a dyn Fn(DVec3) -> bool,
    tol: &'a Tolerance,
}

impl Probe<'_> {
    /// `(vor, hinter)` der Fläche am Flächenpunkt `q`, in Richtung der natürlichen Normale.
    fn sides(&self, q: DVec3) -> (bool, bool) {
        let (u, v) = self.face.surface.project(q);
        let step = self.face.surface.normal(u, v) * (PROBE_FACTOR * self.tol.linear);
        ((self.inside)(q + step), (self.inside)(q - step))
    }

    /// Fällt die Probe links und rechts des Stücks verschieden aus?
    fn changes_across(&self, s: &Seg) -> bool {
        let q = s.at(0.5);
        let (u, v) = self.face.surface.project(q);
        let across = self
            .face
            .surface
            .normal(u, v)
            .cross(s.tangent_at(0.5))
            .normalize_or_zero();
        SIDE_STEPS.iter().any(|d| {
            let at = |sign: f64| {
                let p = q + across * (sign * d);
                let foot = feet(&self.face.surface, p)
                    .into_iter()
                    .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                    .unwrap_or(p);
                self.sides(foot)
            };
            at(1.0) != at(-1.0)
        })
    }

    /// Das Flächenstück zur Zelle, wenn sie den Körper begrenzt.
    fn cell(&self, region: Region) -> Result<Option<Piece>, FaceOpError> {
        let q = interior_point(self.face, &region, self.tol)
            .ok_or(crate::BooleanError::AmbiguousClassification)?;
        let (front, back) = self.sides(q);
        if front == back {
            return Ok(None);
        }
        let same_sense = back;
        let turn = |l: Vec<Seg>| if same_sense { l } else { reverse_loop(&l) };
        Ok(Some(Piece {
            surface: self.face.surface.clone(),
            same_sense,
            domain: self.face.domain,
            outer: turn(region.outer),
            holes: region.holes.into_iter().map(turn).collect(),
            tag: self.face.tag.clone(),
            source: None,
        }))
    }
}
