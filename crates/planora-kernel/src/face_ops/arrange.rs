//! Anordnung versetzter Träger (Entwurf §5.2): Die Trägerstücke werden an allen Schnittkurven
//! zerlegt; aus den Zellen, vor und hinter denen `inside` verschieden ausfällt, entsteht der Körper.

use super::carrier::{feet, patch_face};
use super::error::FaceOpError;
use super::skin::closest;
use crate::boolean::budget::{self, ScopeHandle};
use crate::boolean::{CurveSurface, Region};
use crate::boolean::{
    FaceGeom, PairKind, Piece, Seg, SurfaceIntersection, curve_in_face, curve_surface_roots,
    interior_point, intersect_surfaces, mutual_sections, reverse_loop, seg_intersections, sew,
    split_face,
};
use crate::elliptic::unsupported;
use crate::face_merge::merge_same_faces;
use crate::geometry::{Curve, Surface, UvRect};
use crate::topology::{Face, FaceTag, Solid};
use crate::validate::validate_with;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use std::f64::consts::TAU;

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

impl Carrier {
    /// Merkt sich eine Berührkurve, jede nur einmal.
    pub(super) fn add_touching(&mut self, c: Curve, tol: &Tolerance) {
        if !self.extra.iter().any(|k| same_curve(k, &c, tol)) {
            self.extra.push(c);
        }
    }
}

/// Dieselbe Gerade oder derselbe Kreis?
fn same_curve(k: &Curve, c: &Curve, tol: &Tolerance) -> bool {
    match (k, c) {
        (Curve::Line { .. }, Curve::Line { origin, dir }) => [*origin, *origin + *dir * 100.0]
            .iter()
            .all(|p| k.point(k.project(*p)).distance(*p) <= tol.linear),
        (Curve::Circle { radius: r, .. }, Curve::Circle { radius, .. }) => {
            (r - radius).abs() <= tol.linear
                && [0.0, 2.0, 4.0]
                    .iter()
                    .all(|t| k.point(k.project(c.point(*t))).distance(c.point(*t)) <= tol.linear)
        }
        _ => false,
    }
}

/// Abstand der Proben vor und hinter einer Zelle, als Vielfaches von `tol.linear`.
const PROBE_FACTOR: f64 = 100.0;

/// Abstände (mm), in denen neben einem Kurvenstück geprüft wird, ob sich die Zugehörigkeit
/// ändert. Der kleinste erkennt schmale Zellen, die größeren flache Übergänge.
const SIDE_STEPS: [f64; 3] = [1e-3, 1e-2, 1e-1];

/// So weit (mm) neben einem bekannten Berührpunkt zählt eine gefundene Kreuzung als dieser Punkt:
/// Berühren sich zwei Kurven, liegen sie dort auf langer Strecke fast aufeinander.
const TOUCH_REACH: f64 = 0.05;

/// Sinus, unter dem zwei Richtungen als parallel gelten.
const PARALLEL: f64 = 1e-7;

/// Vernähter Körper aus allen Zellen, vor und hinter denen `inside` verschieden ausfällt (die
/// Außenseite zeigt von `inside` weg). `None`: keine solche Zelle.
pub fn arrange(
    carriers: &[Carrier],
    inside: &(dyn Fn(DVec3) -> bool + Sync),
    tol: &Tolerance,
) -> Result<Option<Solid>, FaceOpError> {
    arrange_in(
        carriers,
        &|_, _| false,
        inside,
        tol,
        &ScopeHandle::detached(),
    )
}

/// Wie [`arrange`], abbrechbar über das Flag in `handle`; die Träger werden parallel zerlegt.
/// `apart`: Kommen sich die gesuchten Zellen dieser beiden Träger sicher nicht nahe?
pub(crate) fn arrange_in(
    carriers: &[Carrier],
    apart: &dyn Fn(usize, usize) -> bool,
    inside: &(dyn Fn(DVec3) -> bool + Sync),
    tol: &Tolerance,
    handle: &ScopeHandle<'_>,
) -> Result<Option<Solid>, FaceOpError> {
    // Trägerstücke und ihre Ränder gibt es nur für runde Flächen ([`patch_face`]).
    if let Some(c) = carriers.iter().find(|c| c.surface.is_elliptic()) {
        return Err(FaceOpError::Unsupported(unsupported(&c.surface)));
    }
    let (carriers, sources) = unite_coincident(carriers, tol);
    let kind = |i: usize, j: usize| {
        let far = |a: &usize| sources[j].iter().all(|b| apart(*a, *b));
        let smooth = |c: &Curve| carriers[j].extra.iter().any(|k| same_curve(k, c, tol));
        if sources[i].iter().all(far) {
            PairKind::Apart
        } else if carriers[i].extra.iter().any(smooth) {
            PairKind::Smooth
        } else {
            PairKind::Any
        }
    };
    let faces: Vec<FaceGeom> = carriers
        .iter()
        .map(|c| patch_face(&c.surface, c.patch, c.tag.clone()))
        .collect();
    let mut sections = mutual_sections(&faces, &kind, tol)?;
    let mut extras: Vec<Vec<Seg>> = Vec::new();
    for (c, f) in carriers.iter().zip(&faces) {
        let mut own = Vec::new();
        for e in &c.extra {
            own.extend(curve_in_face(e, f, tol)?);
        }
        extras.push(own);
    }
    let all_extras: Vec<Seg> = extras.iter().flatten().cloned().collect();
    let work: Vec<(&FaceGeom, Vec<(Seg, bool)>)> = faces
        .iter()
        .zip(sections.drain(..).zip(extras))
        .map(|(face, (own, extra))| {
            let own = own.into_iter().map(|s| (s, false));
            let extra = extra.into_iter().map(|s| (s, true));
            (face, own.chain(extra).collect())
        })
        .collect();
    let cells = |(face, segs): &(&FaceGeom, Vec<(Seg, bool)>)| {
        face_cells(face, segs, &all_extras, inside, tol)
    };
    let found: Vec<Result<Vec<Piece>, FaceOpError>> = if budget::parallel_allowed() {
        budget::par_map(handle, &work, cells)
    } else {
        work.iter().map(cells).collect()
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for p in found {
        pieces.extend(p?);
    }
    if pieces.is_empty() {
        return Ok(None);
    }
    let solid = sew(pieces, tol)?;
    let solid = merge_same_faces(&with_patches(&solid, tol), tol).unwrap_or(solid);
    validate_with(&solid, tol)
        .map_err(|e| FaceOpError::Boolean(crate::BooleanError::ResultInvalid(e.to_string())))?;
    Ok(Some(solid))
}

/// Der Körper mit genauem Parameterbereich (statt des ganzen Umlaufs) an allen Zylinder- und Kegelstücken, die ein
/// Rechteck aus Mantellinien und Kreisbögen sind. Nur solche führt [`merge_same_faces`] zusammen.
pub(crate) fn with_patches(solid: &Solid, tol: &Tolerance) -> Solid {
    let mut out = solid.clone();
    for (id, f) in solid.faces.iter() {
        if f.inner.is_empty()
            && let Some(patch) = rectangle(solid, f, tol)
        {
            out.faces[id].patch = Some(patch);
        }
    }
    out
}

fn rectangle(solid: &Solid, f: &Face, tol: &Tolerance) -> Option<UvRect> {
    let (Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. }) = &f.surface else {
        return None;
    };
    // Winkel fortlaufend entlang des Rands.
    let mut u_last: Option<f64> = None;
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut levels: Vec<f64> = Vec::new();
    for h in &f.outer.half_edges {
        let e = &solid.edges[h.edge];
        let steps = match &e.curve {
            Curve::Line { .. } => 1,
            Curve::Circle { frame: c, .. } if c.z.cross(frame.z).length() <= tol.angular => 8,
            _ => return None,
        };
        for i in 0..=steps {
            let k = i as f64 / steps as f64;
            let k = if h.forward { k } else { 1.0 - k };
            let (u, v) = f.surface.project(e.curve.point(e.t0 + (e.t1 - e.t0) * k));
            let u = u_last.map_or(u, |l| u + TAU * ((l - u) / TAU).round());
            u_last = Some(u);
            (lo, hi) = (lo.min(DVec2::new(u, v)), hi.max(DVec2::new(u, v)));
            if steps > 1 && !levels.iter().any(|l| (l - v).abs() <= tol.linear) {
                levels.push(v);
            }
        }
    }
    (levels.len() == 2 && hi.x - lo.x < TAU - 1e-6).then_some(UvRect {
        u0: lo.x,
        u1: hi.x,
        v0: lo.y,
        v1: hi.y,
    })
}

/// Die Zellen eines Trägers, die den Körper begrenzen. `segs`: Kurvenstücke auf ihm mit dem
/// Merker „Berührkante“, `extras`: die Berührkanten aller Träger.
fn face_cells(
    face: &FaceGeom,
    segs: &[(Seg, bool)],
    extras: &[Seg],
    inside: &(dyn Fn(DVec3) -> bool + Sync),
    tol: &Tolerance,
) -> Result<Vec<Piece>, FaceOpError> {
    budget::check()?;
    let probe = Probe { face, inside, tol };
    // Wo eine glatte Kante diesen Träger trifft, berühren sich seine Schnittkurven.
    let touch = touch_points(extras, face, tol);
    let segs: Vec<Seg> = split_mutually(segs.to_vec(), &touch, tol)
        .into_iter()
        .filter(|(s, touching)| probe.matters(s, *touching))
        .map(|(s, _)| s)
        .collect();
    let segs = without_loose_ends(segs, tol);
    let mut out = Vec::new();
    for region in split_face(face, &segs, tol)? {
        budget::check()?;
        out.extend(probe.cell(region)?);
    }
    Ok(out)
}

/// Fasst Träger auf derselben Fläche zusammen: das Stück umschließt alle, die Marke ist die des
/// ersten. Dazu je Ergebnis die Nummern der Träger, aus denen es entstand.
fn unite_coincident(carriers: &[Carrier], tol: &Tolerance) -> (Vec<Carrier>, Vec<Vec<usize>>) {
    let mut out: Vec<Carrier> = Vec::new();
    let mut sources: Vec<Vec<usize>> = Vec::new();
    for (i, c) in carriers.iter().enumerate() {
        let same = out.iter().position(|o| {
            std::mem::discriminant(&o.surface) == std::mem::discriminant(&c.surface)
                && matches!(
                    intersect_surfaces(&o.surface, &c.surface, tol),
                    SurfaceIntersection::Coincident
                )
        });
        match same {
            Some(k) => {
                sources[k].push(i);
                let o = &mut out[k];
                o.patch = united_patch(o, c);
                for e in &c.extra {
                    o.add_touching(e.clone(), tol);
                }
            }
            None => {
                out.push(c.clone());
                sources.push(vec![i]);
            }
        }
    }
    (out, sources)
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
            for (fa, fb, p) in crossings(a, b, tol) {
                let flat = a.tangent_at(fa).cross(b.tangent_at(fb)).length() < TOUCH_REACH;
                if flat
                    && touch.iter().any(|q| {
                        q.distance(p) < TOUCH_REACH
                            && closest(a, *q).1 <= tol.linear
                            && closest(b, *q).1 <= tol.linear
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
                let (f, d) = closest(&s, p);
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

/// Gemeinsame Punkte zweier Stücke derselben Fläche mit ihren Bruchteilen. Geraden, Kreise
/// und Ellipsen werden gerechnet, alles andere sucht [`seg_intersections`].
fn crossings(a: &Seg, b: &Seg, tol: &Tolerance) -> Vec<(f64, f64, DVec3)> {
    let Some(points) = conic_points(a, b, tol) else {
        return seg_intersections(a, b, tol)
            .into_iter()
            .map(|(fa, fb)| (fa, fb, a.at(fa)))
            .collect();
    };
    // Enden, die auf dem anderen Stück liegen, gehören immer dazu (auch bei Überdeckung).
    let ends = [a.start(), a.end(), b.start(), b.end()];
    let mut out: Vec<(f64, f64, DVec3)> = Vec::new();
    for p in ends.into_iter().chain(points) {
        let ((fa, da), (fb, db)) = (closest(a, p), closest(b, p));
        if da <= tol.linear
            && db <= tol.linear
            && !out.iter().any(|o| o.2.distance(p) <= tol.linear)
        {
            out.push((fa, fb, p));
        }
    }
    out
}

/// Schnittpunkt zweier Geraden (keiner bei gleicher Richtung).
fn line_line(a: &Seg, b: &Seg) -> Vec<DVec3> {
    let (p, d) = (a.start(), a.tangent_at(0.0));
    let (q, e) = (b.start(), b.tangent_at(0.0));
    let n = d.cross(e);
    if n.length_squared() < 1e-18 {
        return vec![];
    }
    vec![p + d * ((q - p).cross(e).dot(n) / n.length_squared())]
}

/// Kandidaten für gemeinsame Punkte zweier Geraden, Kreise oder Ellipsen; `None`, wenn die
/// Suche nötig ist (Freiformkurven, zwei Kegelschnitte einer Ebene außer Kreisen).
fn conic_points(a: &Seg, b: &Seg, tol: &Tolerance) -> Option<Vec<DVec3>> {
    let plane = |c: &Curve| match c {
        Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => Some(*frame),
        _ => None,
    };
    let flat = !matches!(a.curve, Curve::Nurbs(_)) && !matches!(b.curve, Curve::Nurbs(_));
    if !flat {
        return None;
    }
    let (pa, pb) = (plane(&a.curve), plane(&b.curve));
    let (Some(f), other) = (match (pa, pb) {
        (None, None) => return Some(line_line(a, b)),
        (Some(f), _) => (Some(f), b),
        (None, f) => (f, a),
    }) else {
        return None;
    };
    if let Some(points) = conic_meets_plane(&other.curve, &f, tol) {
        return Some(points);
    }
    // Beide in einer Ebene.
    match (&a.curve, &b.curve) {
        (Curve::Line { .. }, Curve::Circle { frame, radius }) => {
            Some(line_circle(a, frame, *radius))
        }
        (Curve::Circle { frame, radius }, Curve::Line { .. }) => {
            Some(line_circle(b, frame, *radius))
        }
        (
            Curve::Circle {
                frame: fa,
                radius: ra,
            },
            Curve::Circle {
                frame: fb,
                radius: rb,
            },
        ) => Some(circle_circle((fa, *ra), (fb, *rb), tol)),
        (
            Curve::Line { .. },
            Curve::Ellipse {
                frame,
                major,
                minor,
            },
        ) => Some(line_ellipse(a, frame, *major, *minor)),
        (
            Curve::Ellipse {
                frame,
                major,
                minor,
            },
            Curve::Line { .. },
        ) => Some(line_ellipse(b, frame, *major, *minor)),
        _ => None,
    }
}

/// Punkte der Kurve in der Ebene `f`; `None`, wenn die Kurve in ihr (oder parallel zu ihr) liegt.
fn conic_meets_plane(c: &Curve, f: &Frame, tol: &Tolerance) -> Option<Vec<DVec3>> {
    let (center, u, v) = match c {
        Curve::Line { origin, dir } => {
            let across = dir.dot(f.z);
            return (across.abs() > PARALLEL)
                .then(|| vec![*origin + *dir * ((f.origin - *origin).dot(f.z) / across)]);
        }
        Curve::Circle { frame, radius } => (frame.origin, frame.x * *radius, frame.y * *radius),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => (frame.origin, frame.x * *major, frame.y * *minor),
        Curve::Nurbs(_) => return None,
    };
    // `a·cos t + b·sin t = d`
    let (a, b) = (u.dot(f.z), v.dot(f.z));
    let d = (f.origin - center).dot(f.z);
    let size = a.hypot(b);
    if size <= PARALLEL * u.length().max(v.length()) {
        return if d.abs() <= tol.linear {
            None
        } else {
            Some(vec![])
        };
    }
    if d.abs() > size + tol.linear {
        return Some(vec![]);
    }
    let (mid, half) = (b.atan2(a), (d / size).clamp(-1.0, 1.0).acos());
    Some(
        [mid - half, mid + half]
            .iter()
            .map(|t| center + u * t.cos() + v * t.sin())
            .collect(),
    )
}

/// Schnittpunkte einer Geraden mit einer Ellipse in derselben Ebene, gerechnet am Einheitskreis.
/// Wo die Gerade nur berührt, ist es ein Punkt, auch wenn sie um Rundungsfehler danebenliegt.
fn line_ellipse(l: &Seg, f: &Frame, major: f64, minor: f64) -> Vec<DVec3> {
    let flat = |v: DVec3| DVec2::new(v.dot(f.x) / major, v.dot(f.y) / minor);
    let (p, dir) = (l.start(), l.tangent_at(0.0));
    let (q, d) = (flat(p - f.origin), flat(dir));
    let len = d.length();
    let foot = -q.dot(d) / (len * len);
    let room = 1.0 - (q + d * foot).length_squared();
    if room.abs() <= 1e-9 {
        return vec![p + dir * foot];
    }
    if room < 0.0 {
        return vec![];
    }
    let half = room.sqrt() / len;
    vec![p + dir * (foot - half), p + dir * (foot + half)]
}

/// Schnittpunkte einer Geraden mit einem Kreis in derselben Ebene.
fn line_circle(l: &Seg, f: &Frame, r: f64) -> Vec<DVec3> {
    let (p, d) = (l.start(), l.tangent_at(0.0));
    let foot = p + d * (f.origin - p).dot(d);
    let half = (r * r - foot.distance_squared(f.origin)).max(0.0).sqrt();
    vec![foot - d * half, foot + d * half]
}

/// Schnittpunkte zweier Kreise einer Ebene (keine, wenn es derselbe ist).
fn circle_circle((fa, ra): (&Frame, f64), (fb, rb): (&Frame, f64), tol: &Tolerance) -> Vec<DVec3> {
    let between = fb.origin - fa.origin;
    let gap = between.length();
    if gap <= tol.linear {
        return vec![];
    }
    let to_b = between / gap;
    let x = (gap * gap + ra * ra - rb * rb) / (2.0 * gap);
    let y = (ra * ra - x * x).max(0.0).sqrt();
    let side = fa.z.cross(to_b);
    let mid = fa.origin + to_b * x;
    vec![mid + side * y, mid - side * y]
}

fn same_piece(a: &Seg, b: &Seg, tol: &Tolerance) -> bool {
    let near = |p: DVec3, q: DVec3| p.distance(q) <= 4.0 * tol.linear;
    ((near(a.start(), b.start()) && near(a.end(), b.end()))
        || (near(a.start(), b.end()) && near(a.end(), b.start())))
        && closest(a, b.at(0.5)).1 <= 4.0 * tol.linear
}

/// Entfernt Stücke mit einem freien Ende, bis keines mehr übrig ist. Auch ein Ende am Rand des
/// Trägers ist frei: Der Träger reicht überall über den Körper hinaus, eine Zelle an seinem Rand
/// begrenzt ihn nie.
fn without_loose_ends(mut segs: Vec<Seg>, tol: &Tolerance) -> Vec<Seg> {
    let near = 4.0 * tol.linear;
    loop {
        let ends: Vec<DVec3> = segs.iter().flat_map(|s| [s.start(), s.end()]).collect();
        let held = |p: DVec3| ends.iter().filter(|q| q.distance(p) <= near).count() > 1;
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
    inside: &'a (dyn Fn(DVec3) -> bool + Sync),
    tol: &'a Tolerance,
}

impl Probe<'_> {
    /// `(vor, hinter)` der Fläche am Flächenpunkt `q`, in Richtung der natürlichen Normale.
    fn sides(&self, q: DVec3) -> (bool, bool) {
        let (u, v) = self.face.surface.project(q);
        let step = self.face.surface.normal(u, v) * (PROBE_FACTOR * self.tol.linear);
        ((self.inside)(q + step), (self.inside)(q - step))
    }

    /// Grenzt das Stück eine Zelle des Körpers ab? Es muss links und rechts verschieden
    /// aussehen; bei Berührkanten (`touching`) reicht eine Körperzelle auf einer der Seiten, denn
    /// dicht neben ihnen sind beide Träger noch nicht zu unterscheiden.
    fn matters(&self, s: &Seg, touching: bool) -> bool {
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
            let (left, right) = (at(1.0), at(-1.0));
            let bounds = |side: (bool, bool)| side.0 != side.1;
            // Zwei Zellen, die beide nicht zum Körper gehören, braucht niemand zu trennen, auch
            // wenn die eine im Körper liegt und die andere draußen.
            (left != right && (bounds(left) || bounds(right))) || (touching && bounds(left))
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
