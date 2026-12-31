//! Ziel der Grenze „Bis“ (TP 11): Treffer der Bohrachse, Verlauf der Zielfläche über dem Querschnitt
//! der Bohrung und der Bohrkörper, der genau an ihr endet.

use planora_i18n::tr;
use planora_kernel::boolean::{
    Containment, CurveSurface, FaceGeom, curve_surface_roots, face_geom, face_polys,
    point_in_face_at,
};
use planora_kernel::bounds::face_bounds;
use planora_kernel::face_ops::{FaceOpError, trim_by_sheet};
use planora_kernel::{
    AnalyticKernel, BoolOp, Curve, Edge, Face, FaceTag, Id, Kernel, Profile, ProfileLoop, Segment,
    Solid, Surface, gather_lumps, split_lumps,
};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use std::collections::HashMap;
use std::f64::consts::TAU;

use crate::compute::MAX_COORD_MM;
use crate::error::{FeatureError, HoleFault};
use crate::hole::HoleTarget;
use crate::hole_build::{SAME_SLOPE, fault, turned};
use crate::model::Document;
use crate::pattern::home::Home;
use crate::planes::{PARALLEL_SIN, PlaneBase, resolve_plane_base, resolve_point};
use crate::refs::resolve_face;

/// Aufgelöstes Ziel von „Bis“.
pub(crate) enum Target {
    /// Ebene, unbegrenzt gedacht.
    Surface(Surface),
    /// Runde Fläche eines Körpers; sie gilt nur, wo es sie gibt.
    Patch(Surface, Patch),
    /// Punkt; es zählt seine Höhe entlang der Bohrachse.
    Point(DVec3),
}

/// `home` bringt das Ziel für die Kopie einer Anordnung an den Ort des Originals.
pub(crate) fn resolve_target(
    doc: &Document,
    target: &HoleTarget,
    solids: &[&Solid],
    tol: &Tolerance,
    home: &Home,
) -> Result<Target, FeatureError> {
    let plane = |base: &PlaneBase, frame: &Frame| {
        let back = home.base(base);
        Target::Surface(Surface::Plane {
            frame: Frame::from_origin_normal(
                back.transform_point3(frame.origin),
                back.transform_vector3(frame.z),
            ),
        })
    };
    Ok(match target {
        HoleTarget::Point(p) => {
            let at = resolve_point(doc, p, solids, tol)?;
            Target::Point(home.point(p).transform_point3(at))
        }
        HoleTarget::Base(base @ PlaneBase::Face(r)) => {
            let found = resolve_face(solids, r, tol)?;
            let solid = solids[found.body];
            match &solid.faces[found.face].surface {
                Surface::Plane { frame } if !home.is_original() => plane(base, frame),
                plane @ Surface::Plane { .. } => Target::Surface(plane.clone()),
                other if home.is_original() => {
                    Target::Patch(other.clone(), Patch::new(solid, found.face, tol))
                }
                _ => {
                    let back = home.base(base);
                    let mut there = solid.transformed(&back).map_err(kernel_error)?;
                    if back.determinant() < 0.0 {
                        let faces: Vec<_> = there.faces.iter().map(|(f, _)| f).collect();
                        for f in faces {
                            planora_kernel::face_ops::upright(&mut there.faces[f]);
                        }
                    }
                    let surface = there.faces[found.face].surface.clone();
                    Target::Patch(surface, Patch::new(&there, found.face, tol))
                }
            }
        }
        HoleTarget::Base(base) => {
            let frame = resolve_plane_base(doc, base, solids, tol)?;
            if home.is_original() {
                Target::Surface(Surface::Plane { frame })
            } else {
                plane(base, &frame)
            }
        }
    })
}

/// Stück der Trägerfläche, das es am Körper gibt: die gewählte Fläche und, was über gemeinsame
/// Kanten auf derselben Trägerfläche anschließt (Halbschalen, Nähte).
pub(crate) struct Patch {
    /// Die gewählte Fläche zuerst; je mit den Randpolygonen.
    faces: Vec<(FaceGeom, Vec<Vec<DVec2>>)>,
    /// Kanten am Rand des ganzen Stücks, ohne die Nähte darin.
    rim: Vec<Edge>,
    /// Mitte und halbe Diagonale der Hülle.
    ball: (DVec3, f64),
}

impl Patch {
    fn new(solid: &Solid, chosen: Id<Face>, tol: &Tolerance) -> Patch {
        let edges = |f: Id<Face>| {
            let f = &solid.faces[f];
            std::iter::once(&f.outer)
                .chain(&f.inner)
                .flat_map(|l| &l.half_edges)
                .map(|h| h.edge)
        };
        let carrier = &solid.faces[chosen].surface;
        let mut open: Vec<Id<Face>> = solid
            .faces
            .iter()
            .filter(|(id, f)| *id != chosen && same_carrier(carrier, &f.surface, tol))
            .map(|(id, _)| id)
            .collect();
        let mut faces = vec![chosen];
        let mut uses: HashMap<Id<Edge>, usize> = HashMap::new();
        let mut next = 0;
        while let Some(f) = faces.get(next) {
            next += 1;
            for e in edges(*f) {
                *uses.entry(e).or_default() += 1;
            }
            let (near, far) = open
                .into_iter()
                .partition(|g| edges(*g).any(|e| uses.contains_key(&e)));
            open = far;
            faces.extend::<Vec<_>>(near);
        }
        // Eine Kante mit zwei Seiten im Stück ist eine Naht.
        let rim = uses
            .into_iter()
            .filter(|(_, n)| *n == 1)
            .map(|(e, _)| solid.edges[e].clone())
            .collect();
        let bounds = faces.iter().map(|f| face_bounds(solid, *f, tol));
        let (lo, hi) = bounds.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), (a, b)| {
            (lo.min(a), hi.max(b))
        });
        let ball = ((lo + hi) / 2.0, lo.distance(hi) / 2.0 + 1.0);
        let faces = faces
            .into_iter()
            .map(|f| {
                let geom = face_geom(solid, f);
                let polys = face_polys(&geom);
                (geom, polys)
            })
            .collect();
        Patch { faces, rim, ball }
    }

    /// Liegt der Punkt `p` der Trägerfläche auf der gewählten Fläche oder ihrem Rand; mit `joined`
    /// zählen auch die anschließenden Flächen.
    fn contains(&self, p: DVec3, joined: bool, tol: &Tolerance) -> bool {
        let count = if joined { self.faces.len() } else { 1 };
        self.faces[..count].iter().any(|(geom, polys)| {
            let uv = geom.surface.project(p);
            point_in_face_at(geom, polys, p, uv, tol) != Containment::Outside
        })
    }

    /// Alle Treffer der Geraden `o + t·d` mit der Trägerfläche `s` im Bereich des Stücks.
    fn crossings(&self, s: &Surface, o: DVec3, d: DVec3, tol: &Tolerance) -> Vec<f64> {
        let (center, reach) = self.ball;
        let mid = (center - o).dot(d);
        let line = Curve::Line { origin: o, dir: d };
        match curve_surface_roots(&line, mid - reach, mid + reach, s, tol) {
            CurveSurface::Roots(roots) => roots.iter().map(|r| r.t).collect(),
            CurveSurface::Lies => vec![],
        }
    }

    /// Kleinster Wert von `f` auf dem Rand des Stücks: Stützstellen je Kante, dann Dreiteilung an
    /// jedem örtlichen Tiefpunkt.
    fn lowest_on_rim(&self, f: impl Fn(DVec3) -> f64) -> f64 {
        const STEPS: usize = 128;
        let mut best = f64::INFINITY;
        for e in &self.rim {
            let at = |i: f64| f(e.curve.point(e.t0 + (e.t1 - e.t0) * (i / STEPS as f64)));
            let values: Vec<f64> = (0..=STEPS).map(|i| at(i as f64)).collect();
            for i in 0..=STEPS {
                let (lo, hi) = (i.saturating_sub(1), (i + 1).min(STEPS));
                best = best.min(values[i]);
                if !values[i].is_finite() || values[i] > values[lo] || values[i] > values[hi] {
                    continue;
                }
                let (mut a, mut b) = (lo as f64, hi as f64);
                for _ in 0..48 {
                    let third = (b - a) / 3.0;
                    let (va, vb) = (at(a + third), at(b - third));
                    best = best.min(va).min(vb);
                    if va < vb {
                        b -= third;
                    } else {
                        a += third;
                    }
                }
            }
        }
        best
    }
}

/// Liegen beide Flächen auf demselben Zylinder, Kegel, Torus oder derselben Kugel?
fn same_carrier(a: &Surface, b: &Surface, tol: &Tolerance) -> bool {
    let (fa, fb) = (a.frame(), b.frame());
    let near = |x: f64, y: f64| (x - y).abs() <= tol.linear;
    let between = fb.origin - fa.origin;
    let along = between.dot(fa.z);
    let coaxial =
        fa.z.cross(fb.z).length() <= SAME_SLOPE && (between - fa.z * along).length() <= tol.linear;
    match (a, b) {
        (Surface::Cylinder { radius: ra, .. }, Surface::Cylinder { radius: rb, .. }) => {
            coaxial && near(*ra, *rb)
        }
        (
            Surface::Cone {
                radius: ra,
                slope: sa,
                ..
            },
            Surface::Cone {
                radius: rb,
                slope: sb,
                ..
            },
        ) => {
            let turned = fa.z.dot(fb.z).signum();
            coaxial && (sa - sb * turned).abs() <= SAME_SLOPE && near(ra + sa * along, *rb)
        }
        (Surface::Sphere { radius: ra, .. }, Surface::Sphere { radius: rb, .. }) => {
            between.length() <= tol.linear && near(*ra, *rb)
        }
        (
            Surface::Torus {
                major: ra,
                minor: sa,
                ..
            },
            Surface::Torus {
                major: rb,
                minor: sb,
                ..
            },
        ) => coaxial && along.abs() <= tol.linear && near(*ra, *rb) && near(*sa, *sb),
        // Beide im Raum, in dem die erste rund ist.
        (a, b) if a.is_elliptic() && b.is_elliptic() => {
            let across = fa.x.cross(fb.x).length() <= SAME_SLOPE;
            let ratio = (a.axis_ratio() - b.axis_ratio()).abs() <= SAME_SLOPE;
            let round = |s: &Surface| s.round_counterpart();
            across
                && ratio
                && round(a)
                    .zip(round(b))
                    .is_some_and(|(a, b)| same_carrier(&a, &b, tol))
        }
        _ => false,
    }
}

impl Target {
    /// Maßgeblicher Treffer der Bohrachse, siehe [`nearest`]. Bei runden Flächen zählen nur Treffer
    /// auf der gewählten Fläche, sonst die auf ihren anschließenden Teilen.
    pub(crate) fn depth_on_axis(
        &self,
        o: DVec3,
        d: DVec3,
        tol: &Tolerance,
    ) -> Result<f64, FeatureError> {
        let mut hits = self.hits(o, d, tol)?;
        if let Target::Patch(_, patch) = self {
            let on = |joined| {
                let mut hits = hits.clone();
                hits.retain(|t| patch.contains(o + d * *t, joined, tol));
                hits
            };
            let chosen = on(false);
            hits = if chosen.is_empty() { on(true) } else { chosen };
        }
        nearest(&hits, tol.linear)
    }

    /// Alle Treffer der Geraden `o + t·d` (`d` hat die Länge 1) mit dem Ziel, als Werte von `t`; die
    /// Trägerfläche gilt hier unbegrenzt.
    pub(crate) fn hits(
        &self,
        o: DVec3,
        d: DVec3,
        tol: &Tolerance,
    ) -> Result<Vec<f64>, FeatureError> {
        let surface = match self {
            Target::Point(p) => return Ok(vec![(*p - o).dot(d)]),
            Target::Surface(s) | Target::Patch(s, _) => s,
        };
        if let (Some(map), Some(round)) = (surface.round_map(), surface.round_counterpart()) {
            // Rund gestreckt; der Wert von `t` bleibt dabei.
            let (o, d) = (map.transform_point3(o), map.transform_vector3(d));
            return Target::Surface(round).hits(o, d, tol);
        }
        if let Target::Patch(s, patch) = self
            && is_sheet(s)
        {
            return Ok(patch.crossings(s, o, d, tol));
        }
        let r = o - surface.frame().origin;
        let axis = surface.frame().z;
        // Anteile quer zur Achse der Fläche.
        let (rq, dq) = (r - axis * r.dot(axis), d - axis * d.dot(axis));
        let hits = match surface {
            Surface::Plane { .. } => {
                let den = d.dot(axis);
                if den.abs() <= tol.angular.max(PARALLEL_SIN) {
                    vec![]
                } else {
                    vec![-r.dot(axis) / den]
                }
            }
            Surface::Cylinder { radius, .. } => quadratic(
                dq.length_squared(),
                dq.dot(rq),
                (rq.length() - radius) * (rq.length() + radius),
                *radius,
                tol.linear,
            ),
            Surface::Cone { radius, slope, .. } => {
                // Radius der Fläche auf der Höhe des Geradenpunkts: r0 + r1·t. Negativ wäre der
                // Gegenkegel jenseits der Spitze, der gehört nicht zur Fläche.
                let (r0, r1) = (radius + slope * r.dot(axis), slope * d.dot(axis));
                let mut hits = quadratic(
                    dq.length_squared() - r1 * r1,
                    dq.dot(rq) - r0 * r1,
                    (rq.length() - r0) * (rq.length() + r0),
                    r0.abs(),
                    tol.linear,
                );
                hits.retain(|t| r0 + r1 * t >= -tol.linear);
                hits
            }
            Surface::Sphere { radius, .. } => quadratic(
                1.0,
                d.dot(r),
                (r.length() - radius) * (r.length() + radius),
                *radius,
                tol.linear,
            ),
            // Ovale Flächen, Torus und Freiform sind oben schon behandelt.
            Surface::Torus { .. }
            | Surface::EllipticCylinder { .. }
            | Surface::EllipticCone { .. }
            | Surface::Nurbs(_) => {
                return Err(fault(HoleFault::Target, tr!("hole-error-target-surface")));
            }
        };
        Ok(hits)
    }
}

/// Reelle Lösungen von a·t² + 2b·t + c = 0 im darstellbaren Bereich. Stabil auch für kleines `a`
/// (Achse fast parallel zu Mantellinie oder Zylinder); eine Berührung zählt als Treffer. `radius` ist
/// der Radius der Fläche am Start, `linear` die Genauigkeit der Lage.
fn quadratic(a: f64, b: f64, c: f64, radius: f64, linear: f64) -> Vec<f64> {
    /// Rundungsfehler der Diskriminante bei Berührung, bezogen auf ihre Summanden.
    const TOUCH: f64 = 1e-12;
    // Berührung im Start selbst: Er liegt auf der Fläche (c = Abstand · 2r) und die Achse läuft an
    // ihr entlang. Beide Summanden der Diskriminante sind dann nur noch Rundung.
    if a.abs() > PARALLEL_SIN
        && b.abs() <= a.abs() * linear
        && c.abs() <= linear * (2.0 * radius + linear)
    {
        return vec![0.0];
    }
    let disc = b * b - a * c;
    if disc < -TOUCH * (b * b).max((a * c).abs()) {
        return vec![];
    }
    let q = -(b + disc.max(0.0).sqrt().copysign(b));
    [q / a, c / q]
        .into_iter()
        .filter(|t| t.is_finite() && t.abs() <= MAX_COORD_MM)
        .collect()
}

/// Der maßgebliche Treffer: der nächste vor dem Start, sonst der nächste dahinter (negativ, die
/// Bohrung dreht dann um). Ein Treffer im Start selbst zählt nicht.
fn nearest(hits: &[f64], linear: f64) -> Result<f64, FeatureError> {
    let ahead = hits.iter().copied().filter(|t| *t > linear);
    let behind = hits.iter().copied().filter(|t| *t < -linear);
    ahead
        .min_by(f64::total_cmp)
        .or_else(|| behind.max_by(f64::total_cmp))
        .ok_or_else(|| {
            fault(
                HoleFault::Target,
                if hits.is_empty() {
                    tr!("hole-error-target-miss")
                } else {
                    tr!("hole-error-target-at-start")
                },
            )
        })
}

/// Zielfläche, die nicht eben und senkrecht zur Bohrachse liegt: Sie ist selbst der Boden des
/// Bohrlochs. Tiefen zählen ab der Platzierungsebene in Bohrrichtung.
pub(crate) struct Floor {
    surface: Surface,
    /// Tritt die Bohrung in den Körper der Zielfläche ein (sonst kommt sie aus seinem Inneren)?
    entering: bool,
    /// Flachste und tiefste Stelle der Zielfläche über dem Querschnitt der Bohrung.
    pub lo: f64,
    pub hi: f64,
    /// Liegt beim Austritt aus dem Körper der Zielfläche ein Teil des Lochs noch vor ihm? Dann ist
    /// das die Tiefe, in der auch der letzte Teil eintritt.
    inside_from: f64,
    /// Torus und Freiform: die Flächen des Stücks. Sie schneiden das Bohrloch selbst ab.
    sheet: Vec<FaceGeom>,
}

/// Flächen, zu denen es keinen einfachen Hilfskörper gibt.
fn is_sheet(s: &Surface) -> bool {
    matches!(s, Surface::Torus { .. } | Surface::Nurbs(_))
}

fn partial() -> FeatureError {
    fault(HoleFault::Target, tr!("hole-error-target-partial"))
}

/// Außennormale (nicht normiert) der unbegrenzten Fläche am Punkt `p`, von ihrem Körper weg.
fn outward(surface: &Surface, p: DVec3) -> DVec3 {
    if let (Some(map), Some(round)) = (surface.round_map(), surface.round_counterpart()) {
        return map.transform_vector3(outward(&round, map.transform_point3(p)));
    }
    let Frame { origin, z, .. } = *surface.frame();
    let r = p - origin;
    let across = r - z * r.dot(z);
    match surface {
        Surface::Plane { .. } => z,
        Surface::Cone { slope, .. } => across.normalize_or_zero() - z * *slope,
        Surface::Sphere { .. } => r,
        _ => across,
    }
}

impl Target {
    /// Verlauf der Zielfläche unter der Bohrung mit dem Rahmen `frame` (z in Bohrrichtung), deren
    /// Achse sie in der Tiefe `depth` trifft; `radius` ist der Radius des Bohrlochs je Tiefe. `None`
    /// bei einem Punkt und bei einer Ebene senkrecht zur Achse: Dort bleiben Schulter und Spitze.
    ///
    /// Fehler, wenn nicht der ganze Querschnitt die Fläche trifft.
    pub(crate) fn floor(
        &self,
        frame: &Frame,
        depth: f64,
        radius: impl Fn(f64) -> f64,
        tol: &Tolerance,
    ) -> Result<Option<Floor>, FeatureError> {
        /// Stützstellen am Rand, zwischen denen danach verfeinert wird.
        const RIM: usize = 64;
        /// Sinus des Winkels zwischen Bohrachse und Zielebene, unter dem der Kernel den langen,
        /// flachen Schnitt nicht mehr sicher rechnet (knapp 1°; bei 0,5° scheitert er schon).
        const TOO_FLAT: f64 = 0.0174;
        /// So weit darf der Rand der Zielfläche rechnerisch in das Loch ragen (mm).
        const RIM_TOUCH: f64 = 1e-5;
        let (surface, patch) = match self {
            Target::Point(_) => return Ok(None),
            Target::Patch(s, p) if is_sheet(s) => {
                return p.floor(s, frame, depth, &radius, tol).map(Some);
            }
            Target::Surface(s) => (s, None),
            Target::Patch(s, p) => (s, Some(p)),
        };
        let (o, d) = (frame.origin, frame.z);
        // Die Ebene bekommt ihren Körper auf der fernen Seite.
        let surface = match surface {
            Surface::Plane { frame: f } => {
                if f.z.cross(d).length() <= SAME_SLOPE {
                    return Ok(None);
                }
                if f.z.dot(d).abs() < TOO_FLAT {
                    return Err(fault(HoleFault::Target, tr!("hole-error-target-parallel")));
                }
                let away = if f.z.dot(d) > 0.0 { -f.z } else { f.z };
                Surface::Plane {
                    frame: Frame::from_origin_normal(f.origin, away),
                }
            }
            other => other.clone(),
        };
        let target = Target::Surface(surface.clone());
        // Treffer der Mantellinie durch `p`, die in den Körper eintritt bzw. aus ihm austritt. Jede
        // dieser Flächen begrenzt einen konvexen Körper: Es gibt höchstens einen.
        let hit = |p: DVec3, entering: bool| -> Result<Option<f64>, FeatureError> {
            let hits = target.hits(p, d, tol)?;
            Ok(hits.into_iter().find(|t| {
                let c = outward(&surface, p + d * *t).normalize_or_zero().dot(d);
                if entering {
                    c < -SAME_SLOPE
                } else {
                    c > SAME_SLOPE
                }
            }))
        };
        let entering = outward(&surface, o + d * depth).dot(d) < 0.0;
        if let Some(patch) = patch {
            // Die Achse liegt auf dem Stück. Ragt sein Rand auf dieser Seite nirgends ins Loch, deckt
            // es den ganzen Querschnitt. Was vor der Platzierungsebene liegt, zählt nicht.
            let inside = patch.lowest_on_rim(|p| {
                let t = (p - o).dot(d);
                let same_side = (outward(&surface, p).dot(d) < 0.0) == entering;
                if t <= tol.linear || !same_side {
                    return f64::INFINITY;
                }
                (p - o - d * t).length() - radius(t)
            });
            if inside < -RIM_TOUCH {
                return Err(partial());
            }
        }
        // Tiefe am Rand unter dem Winkel `a`; beim Gewindekegel hängt der Radius von ihr ab.
        let rim = |a: f64, entering: bool| -> Result<Option<f64>, FeatureError> {
            let u = frame.x * a.cos() + frame.y * a.sin();
            let mut t = depth;
            for _ in 0..8 {
                let Some(next) = hit(o + u * radius(t), entering)? else {
                    return Ok(None);
                };
                let same = (next - t).abs() < tol.linear * 1e-3;
                t = next;
                if same {
                    break;
                }
            }
            Ok(Some(t))
        };
        let step = TAU / RIM as f64;
        let mut at = Vec::with_capacity(RIM);
        for i in 0..RIM {
            at.push(rim(i as f64 * step, entering)?.ok_or_else(partial)?);
        }
        // Kleinster Wert von sign·Tiefe am Rand: beste Stützstelle, dann Dreiteilung daneben.
        let extreme = |sign: f64| -> Result<f64, FeatureError> {
            let best = (0..RIM)
                .min_by(|a, b| (sign * at[*a]).total_cmp(&(sign * at[*b])))
                .unwrap_or(0) as f64;
            let (mut a, mut b) = ((best - 1.0) * step, (best + 1.0) * step);
            let value = |x: f64| Ok(sign * rim(x, entering)?.ok_or_else(partial)?);
            for _ in 0..48 {
                let third = (b - a) / 3.0;
                if value(a + third)? < value(b - third)? {
                    b -= third;
                } else {
                    a += third;
                }
            }
            Ok(sign * value((a + b) / 2.0)?)
        };
        let (mut lo, mut hi) = (extreme(1.0)?, extreme(-1.0)?);
        // Im Inneren des Querschnitts ist nur der Scheitel der Kugel oder die Kegelspitze extrem.
        let f = surface.frame();
        let inner = match &surface {
            Surface::Sphere { radius, .. } => {
                Some(f.origin + d * if entering { -radius } else { *radius })
            }
            Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. }
                if *slope != 0.0 =>
            {
                let into = f.z * slope.signum();
                ((into.dot(d) > 0.0) == entering).then(|| f.origin - f.z * (radius / slope))
            }
            _ => None,
        };
        if let Some(p) = inner {
            let t = (p - o).dot(d);
            if (p - o - d * t).length() < radius(t) {
                (lo, hi) = (lo.min(t), hi.max(t));
            }
        }
        let mut inside_from = f64::NEG_INFINITY;
        if !entering {
            for i in 0..RIM {
                if let Some(t) = rim(i as f64 * step, true)? {
                    inside_from = inside_from.max(t);
                }
            }
        }
        Ok(Some(Floor {
            surface,
            entering,
            lo,
            hi,
            inside_from,
            sheet: vec![],
        }))
    }
}

impl Patch {
    /// Wie [`Target::floor`] für Torus und Freiform: vom Treffer der Achse stetig nach außen
    /// verfolgt. Fehler, wo die Fläche dabei endet oder sich von der Bohrung abwendet.
    fn floor(
        &self,
        surface: &Surface,
        frame: &Frame,
        depth: f64,
        radius: &dyn Fn(f64) -> f64,
        tol: &Tolerance,
    ) -> Result<Floor, FeatureError> {
        /// Strahlen von der Achse nach außen und Schritte auf jedem.
        const RAYS: usize = 32;
        const STEPS: usize = 8;
        /// Kleinster Schritt der Suche nach der flachsten und tiefsten Stelle (Anteil des Radius).
        const FINE: f64 = 1e-6;
        let (o, d) = (frame.origin, frame.z);
        let uv = surface.project(o + d * depth);
        let entering = surface.normal(uv.0, uv.1).dot(d);
        if entering.abs() <= SAME_SLOPE {
            return Err(partial());
        }
        // Stelle (x, y) im Einheitskreis des Querschnitts, von der Tiefe und dem Fußpunkt daneben.
        type Spot = (f64, (f64, f64));
        let at = |c: DVec2, near: Spot| -> Result<Spot, FeatureError> {
            let (mut t, mut uv) = near;
            for _ in 0..40 {
                let p = o + (frame.x * c.x + frame.y * c.y) * radius(t);
                let x = p + d * t;
                uv = surface.project_near(x, uv);
                let (q, n) = (surface.point(uv.0, uv.1), surface.normal(uv.0, uv.1));
                let slope = n.dot(d);
                if slope * entering.signum() <= SAME_SLOPE {
                    return Err(partial());
                }
                let step = (q - x).dot(n) / slope;
                t += step;
                if step.abs() <= tol.linear * 1e-3 {
                    let on = q.distance(x) <= tol.linear && self.contains(q, true, tol);
                    return if on { Ok((t, uv)) } else { Err(partial()) };
                }
            }
            Err(partial())
        };
        let middle = at(DVec2::ZERO, (depth, uv))?;
        let mut spots = vec![(DVec2::ZERO, middle)];
        for ray in 0..RAYS {
            let (s, c) = (TAU * ray as f64 / RAYS as f64).sin_cos();
            let mut near = middle;
            for step in 1..=STEPS {
                let c = DVec2::new(c, s) * (step as f64 / STEPS as f64);
                near = at(c, near)?;
                spots.push((c, near));
            }
        }
        // Von der besten Stelle aus in acht Richtungen weiter, mit halbierten Schritten.
        let extreme = |sign: f64| -> Result<f64, FeatureError> {
            let value = |s: &(DVec2, Spot)| sign * s.1.0;
            let best = spots.iter().min_by(|a, b| value(a).total_cmp(&value(b)));
            let mut best = *best.unwrap_or(&spots[0]);
            let mut width = 1.0 / STEPS as f64;
            while width > FINE {
                let mut next = best;
                for k in 0..8 {
                    let turn = DVec2::from_angle(TAU * f64::from(k) / 8.0) * width;
                    let c = (best.0 + turn).clamp_length_max(1.0);
                    let spot = (c, at(c, best.1)?);
                    if value(&spot) < value(&next) {
                        next = spot;
                    }
                }
                if next.0 == best.0 {
                    width /= 2.0;
                }
                best = next;
            }
            Ok(best.1.0)
        };
        Ok(Floor {
            surface: surface.clone(),
            entering: (entering < 0.0) == self.faces[0].0.same_sense,
            lo: extreme(1.0)?,
            hi: extreme(-1.0)?,
            inside_from: f64::NEG_INFINITY,
            sheet: self.faces.iter().map(|(g, _)| g.clone()).collect(),
        })
    }
}

/// Rollen, die nur beim Bauen vorkommen und nie gespeichert werden. Bleibt eine übrig, schließt die Zielfläche das Loch nicht.
const HELPER: &str = "Helfer";
pub(crate) const OVERLONG: &str = "Helfer Ende";

fn kernel_error(e: impl std::fmt::Display) -> FeatureError {
    FeatureError::Kernel(e.to_string())
}

impl Floor {
    /// Schneidet das überlange Bohrloch `bore` an der Zielfläche ab. `bore` reicht vom Deckel mit
    /// der Rolle `cap` in der Tiefe `top` bis `end`, höchstens `radius` weit; der neue Boden
    /// bekommt die Rolle `role`. Setzt `top < hi < end` voraus.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn trim(
        &self,
        kernel: &AnalyticKernel,
        bore: &Solid,
        frame: &Frame,
        (top, end): (f64, f64),
        radius: f64,
        cap: &str,
        role: &str,
    ) -> Result<Solid, FeatureError> {
        if !self.sheet.is_empty() {
            return self.trim_at_sheet(kernel, bore, (top, frame), cap, role);
        }
        let cut = |a: &Solid, b: &Solid, op| kernel.boolean(a, b, op).map_err(kernel_error);
        let solid = if self.entering {
            let target = self.body(kernel, frame, (top, end), radius, role)?;
            cut(bore, &target, BoolOp::Difference)?
        } else if self.inside_from <= top {
            let target = self.body(kernel, frame, (top, end), radius, role)?;
            cut(bore, &target, BoolOp::Intersection)?
        } else {
            // Ein Teil der Bohrung beginnt noch vor dem Körper der Zielfläche. Abzuziehen ist nur,
            // was hinter ihrem Umriss und außerhalb des Körpers liegt.
            let target = self.body(kernel, frame, (top, end), radius, role)?;
            let behind = self.outline(frame.z);
            let block = half_space(kernel, frame, (top, end), radius, &behind, HELPER)?;
            let beyond = cut(&block, &target, BoolOp::Difference)?;
            cut(bore, &beyond, BoolOp::Difference)?
        };
        // Hinter der Zielfläche kann ein Rest stehen bleiben; zum Loch gehört, was am Deckel hängt.
        let has = |s: &Solid, want: &dyn Fn(&str) -> bool| {
            let mut faces = s.faces.iter();
            faces.any(|(_, f)| f.tag.as_ref().is_some_and(|t| want(&t.role)))
        };
        let lumps = split_lumps(&solid, &kernel.tolerance);
        let count = lumps.len();
        let kept: Vec<Solid> = lumps
            .into_iter()
            .filter(|s| has(s, &|r| r == cap))
            .collect();
        let solid = match kept.len() {
            0 => return Err(partial()),
            n if n == count => solid,
            _ => gather_lumps(&kept),
        };
        if has(&solid, &|r| r.starts_with(HELPER)) {
            return Err(partial());
        }
        Ok(solid)
    }

    /// Wie [`Floor::trim`], abgeschnitten am Flächenstück selbst.
    fn trim_at_sheet(
        &self,
        kernel: &AnalyticKernel,
        bore: &Solid,
        (top, frame): (f64, &Frame),
        cap: &str,
        role: &str,
    ) -> Result<Solid, FeatureError> {
        let tags = bore.faces.iter().filter_map(|(_, f)| f.tag.as_ref());
        let cap = tags.into_iter().find(|t| t.role == cap);
        let origin = cap.ok_or_else(partial)?.origin;
        let floor = FaceTag {
            origin,
            role: role.to_string(),
        };
        let facing = if self.entering { -frame.z } else { frame.z };
        let start = (frame.origin + frame.z * top, facing);
        let solid = trim_by_sheet(bore, &self.sheet, start, &floor, &kernel.tolerance).map_err(
            |e| match e {
                FaceOpError::NoIntersection | FaceOpError::ToolTooShort => partial(),
                e => kernel_error(e),
            },
        )?;
        let is_end = |f: &Face| f.tag.as_ref().is_some_and(|t| t.role.starts_with(HELPER));
        if solid.faces.iter().any(|(_, f)| is_end(f)) {
            return Err(partial());
        }
        Ok(solid)
    }

    /// Berührt der Scheitel der Zielfläche im Loch gerade die Ebene quer zur Bohrachse in der Tiefe
    /// `depth`? Der ganze Körper der Zielfläche liegt dann hinter dieser Ebene.
    pub(crate) fn touches(&self, frame: &Frame, depth: f64, tol: &Tolerance) -> bool {
        let f = self.surface.frame();
        let radius = match &self.surface {
            Surface::Cylinder { radius, .. } if f.z.dot(frame.z).abs() <= SAME_SLOPE => *radius,
            Surface::EllipticCylinder { major, minor, .. }
                if f.z.dot(frame.z).abs() <= SAME_SLOPE =>
            {
                (major * f.x.dot(frame.z)).hypot(minor * f.y.dot(frame.z))
            }
            Surface::Sphere { radius, .. } => *radius,
            _ => return false,
        };
        let crest = (f.origin - frame.origin).dot(frame.z) - radius;
        let near = |t: f64| (t - depth).abs() <= tol.linear;
        self.entering && near(crest) && near(self.lo)
    }

    /// Körper, den die Zielfläche begrenzt, so groß, dass seine übrigen Flächen außerhalb der
    /// Bohrung zwischen den Tiefen `from` und `to` liegen.
    fn body(
        &self,
        kernel: &AnalyticKernel,
        frame: &Frame,
        (from, to): (f64, f64),
        width: f64,
        role: &str,
    ) -> Result<Solid, FeatureError> {
        if let Some(round) = self.surface.round_counterpart() {
            return self.oval_body(round, kernel, frame, (from, to), width, role);
        }
        let f = self.surface.frame();
        let margin = 1.0 + width;
        // Bereich der Bohrung entlang der Achse der Zielfläche.
        let ends = [from, to].map(|t| (frame.origin + frame.z * t - f.origin).dot(f.z));
        let mut z0 = ends[0].min(ends[1]) - margin;
        let mut z1 = ends[0].max(ends[1]) + margin;
        let at = |z: f64| Frame {
            origin: f.origin + f.z * z,
            ..*f
        };
        let side = |i: usize| if i == 1 { role } else { HELPER }.to_string();
        match &self.surface {
            Surface::Cylinder { radius, .. } => {
                let h = z1 - z0;
                let points = [(0.0, 0.0), (*radius, 0.0), (*radius, h), (0.0, h)];
                turned(kernel, &at(z0), &points.map(DVec2::from), side)
            }
            Surface::Cone { radius, slope, .. } => {
                /// Schmaler als das endet der Kegel in seiner Spitze (mm).
                const POINTED: f64 = 1e-3;
                let r = |z: f64| radius + slope * z;
                let apex = -radius / slope;
                let (mut points, mut roles) = (vec![], vec![]);
                if r(z0) < POINTED {
                    z0 = apex;
                } else {
                    points.push(DVec2::ZERO);
                    roles.push(HELPER);
                }
                let pointed = r(z1) < POINTED;
                if pointed {
                    z1 = apex;
                }
                let h = z1 - z0;
                points.push(DVec2::new(r(z0).max(0.0), 0.0));
                roles.push(role);
                if pointed {
                    points.push(DVec2::new(0.0, h));
                } else {
                    points.extend([DVec2::new(r(z1), h), DVec2::new(0.0, h)]);
                    roles.push(HELPER);
                }
                if let Some(p) = points.first_mut() {
                    p.x = 0.0;
                }
                turned(kernel, &at(z0), &points, |i| roles[i].to_string())
            }
            Surface::Sphere { radius, .. } => {
                let mut s = planora_kernel::revolve(
                    &ProfileLoop {
                        start: DVec2::new(0.0, -radius),
                        segments: vec![Segment::Arc {
                            center: DVec2::ZERO,
                            sweep: std::f64::consts::PI,
                        }],
                    },
                    f,
                    &kernel.tolerance,
                )
                .map_err(kernel_error)?;
                planora_compound::rename_roles(&mut s, |_| role.to_string());
                Ok(s)
            }
            Surface::Plane { frame: plane } => {
                half_space(kernel, frame, (from, to), width, plane, role)
            }
            _ => Err(fault(HoleFault::Target, tr!("hole-error-target-surface"))),
        }
    }

    /// [`Floor::body`] einer ovalen Fläche: rund in ihren eigenen Koordinaten gebaut und dort entlang
    /// der kleinen Halbachse gestaucht. `round` ist ihre runde Fläche.
    fn oval_body(
        &self,
        mut round: Surface,
        kernel: &AnalyticKernel,
        frame: &Frame,
        depths: (f64, f64),
        width: f64,
        role: &str,
    ) -> Result<Solid, FeatureError> {
        let f = *self.surface.frame();
        let there = DMat4::from_cols(
            f.x.extend(0.0),
            f.y.extend(0.0),
            f.z.extend(0.0),
            f.origin.extend(1.0),
        );
        let back = there.inverse();
        if let Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } = &mut round {
            *frame = Frame {
                origin: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                z: DVec3::Z,
            };
        }
        let round = Floor {
            surface: round,
            sheet: vec![],
            ..*self
        };
        let squeeze = DVec3::new(1.0, self.surface.axis_ratio(), 1.0);
        round
            .body(kernel, &frame.transformed(&back), depths, width, role)?
            .scaled(DVec3::ZERO, squeeze)
            .and_then(|s| s.transformed(&there))
            .map_err(kernel_error)
    }

    /// Ebene durch den Umriss der runden Fläche in Richtung `d` (Polarebene): Auf der einen Seite
    /// treten Geraden dieser Richtung ein, auf der anderen aus. Die Normale zeigt zur Eintrittsseite.
    fn outline(&self, d: DVec3) -> Frame {
        if let (Some(map), Some(surface)) =
            (self.surface.round_map(), self.surface.round_counterpart())
        {
            let round = Floor {
                surface,
                sheet: vec![],
                ..*self
            }
            .outline(map.transform_vector3(d).normalize());
            return Frame::from_origin_normal(
                map.inverse().transform_point3(round.origin),
                map.transform_vector3(round.z).normalize(),
            );
        }
        let f = self.surface.frame();
        let along = d.dot(f.z);
        let (normal, offset) = match &self.surface {
            Surface::Cone { radius, slope, .. } => (
                d - f.z * (along * (1.0 + slope * slope)),
                slope * radius * along,
            ),
            Surface::Cylinder { .. } => (d - f.z * along, 0.0),
            _ => (d, 0.0),
        };
        let origin = f.origin + normal * (offset / normal.length_squared());
        Frame::from_origin_normal(origin, -normal)
    }
}

/// Quader auf der Rückseite der Ebene `plane` (gegen ihre Normale), der die Bohrung zwischen den
/// Tiefen `from` und `to` dort ganz enthält; seine Fläche in der Ebene heißt `role`.
fn half_space(
    kernel: &AnalyticKernel,
    frame: &Frame,
    (from, to): (f64, f64),
    width: f64,
    plane: &Frame,
    role: &str,
) -> Result<Solid, FeatureError> {
    let mid = frame.origin + frame.z * ((from + to) / 2.0);
    let foot = mid - plane.z * (mid - plane.origin).dot(plane.z);
    let half = 2.0 * (to - from + 2.0 * (1.0 + width));
    let rect = Profile {
        outer: ProfileLoop::rectangle(DVec2::splat(-half), DVec2::splat(half)),
        holes: vec![],
    };
    let base = Frame::from_origin_normal(foot, -plane.z);
    let mut s = kernel.extrude(&rect, &base, half).map_err(kernel_error)?;
    planora_compound::rename_roles(&mut s, |r| {
        if r == "Boden" { role } else { HELPER }.to_string()
    });
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Treffer entlang z ab `o` auf der Fläche; negativ heißt umgekehrt.
    fn hit(surface: Surface, o: [f64; 3], d: DVec3) -> Result<f64, String> {
        let tol = Tolerance::default();
        Target::Surface(surface)
            .hits(DVec3::from_array(o), d.normalize(), &tol)
            .and_then(|hits| nearest(&hits, tol.linear))
            .map_err(|e| e.to_string())
    }

    #[track_caller]
    fn assert_hit(surface: Surface, o: [f64; 3], d: DVec3, expected: f64) {
        let t = hit(surface, o, d).unwrap();
        assert!((t - expected).abs() < 1e-6, "{t} statt {expected}");
    }

    #[track_caller]
    fn assert_miss(surface: Surface, o: [f64; 3], d: DVec3, expected: String) {
        let text = hit(surface, o, d).unwrap_err();
        assert!(text.contains(&expected), "{text}");
    }

    #[test]
    fn a_cylinder_is_hit_ahead_first_and_behind_otherwise() {
        let c = || Surface::Cylinder {
            frame: Frame::WORLD,
            radius: 10.0,
        };
        assert_hit(c(), [-30.0, 0.0, 5.0], DVec3::X, 20.0);
        // Start im Zylinder: der Treffer davor, nicht der nähere dahinter.
        assert_hit(c(), [-8.0, 0.0, 5.0], DVec3::X, 18.0);
        // Start auf der Fläche: dieser Treffer zählt nicht.
        assert_hit(c(), [-10.0, 0.0, 5.0], DVec3::X, 20.0);
        assert_hit(c(), [10.0, 0.0, 5.0], DVec3::X, -20.0);
        // Ganz dahinter: umkehren, bis zur nächsten Wand.
        assert_hit(c(), [30.0, 0.0, 5.0], DVec3::X, -20.0);
        // Berührung zählt, vorbei und längs nicht.
        assert_hit(c(), [-30.0, 10.0, 5.0], DVec3::X, 30.0);
        for (o, d) in [([-30.0, 10.1, 5.0], DVec3::X), ([3.0, 0.0, 0.0], DVec3::Z)] {
            assert_miss(c(), o, d, tr!("hole-error-target-miss"));
        }
        // Die Fläche ist unbegrenzt: schräg weit oberhalb des Körpers.
        let d = DVec3::new(1.0, 0.0, 1.0);
        assert_hit(c(), [-30.0, 0.0, 500.0], d, 20.0 * 2.0_f64.sqrt());
    }

    /// T-A1: Berührt die Achse eine runde Fläche genau am Start, liegt das Ziel dort; es wird nicht
    /// verfehlt. Rundung darf daran nichts ändern.
    #[test]
    fn a_target_touched_at_the_start_lies_in_the_placement_plane() {
        let frame = Frame::from_origin_normal(DVec3::new(0.3, -0.7, 1.1), DVec3::Z);
        let (r, slope) = (7.3, -0.4);
        for k in 0..60 {
            let (s, c) = (0.1 + 0.1 * f64::from(k)).sin_cos();
            let (out, along) = (DVec3::new(c, s, 0.0), DVec3::new(-s, c, 0.0));
            // Genau darauf und um weniger als die Genauigkeit daneben.
            for off in [0.0, 4e-7, -4e-7] {
                let o = (frame.origin + out * (r + off)).to_array();
                for surface in [
                    Surface::Cylinder { frame, radius: r },
                    Surface::Sphere { frame, radius: r },
                    Surface::Cone {
                        frame,
                        radius: r,
                        slope,
                    },
                ] {
                    assert_miss(surface, o, along, tr!("hole-error-target-at-start"));
                }
            }
            // Deutlich daneben bleibt es verfehlt.
            let o = (frame.origin + out * (r + 1e-3)).to_array();
            let surface = Surface::Cylinder { frame, radius: r };
            assert_miss(surface, o, along, tr!("hole-error-target-miss"));
        }
    }

    #[test]
    fn a_cone_is_hit_on_its_own_side_of_the_apex_only() {
        // Radius 10 bei z = 0, Spitze bei z = 20.
        let c = || Surface::Cone {
            frame: Frame::WORLD,
            radius: 10.0,
            slope: -0.5,
        };
        assert_hit(c(), [-30.0, 0.0, 10.0], DVec3::X, 25.0);
        // Von oben parallel zur Achse: der Gegenkegel bei z = 28 zählt nicht, sondern z = 12.
        assert_hit(c(), [4.0, 0.0, 40.0], -DVec3::Z, 28.0);
        // Parallel zu einer Mantellinie gibt es nur einen Treffer.
        let along = DVec3::new(-0.5, 0.0, 1.0);
        let t = hit(c(), [0.0, 0.0, 0.0], along).unwrap();
        let p = along.normalize() * t;
        assert!((p.x.abs() - (10.0 - 0.5 * p.z)).abs() < 1e-6, "{p}");
        // Waagerecht über der Spitze trifft die Achse nur den Gegenkegel.
        assert_miss(
            c(),
            [-30.0, 0.0, 30.0],
            DVec3::X,
            tr!("hole-error-target-miss"),
        );
    }

    #[test]
    fn a_sphere_is_hit_and_other_surfaces_are_refused() {
        let s = Surface::Sphere {
            frame: Frame::WORLD,
            radius: 10.0,
        };
        assert_hit(s.clone(), [6.0, 0.0, 30.0], -DVec3::Z, 22.0);
        assert_miss(
            s,
            [11.0, 0.0, 30.0],
            -DVec3::Z,
            tr!("hole-error-target-miss"),
        );
        let line = planora_math::nurbs::NurbsCurve::new(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![DVec3::X, DVec3::new(1.0, 0.0, 1.0)],
            vec![1.0; 2],
        )
        .unwrap();
        let freeform =
            planora_math::nurbs::NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, 1.0)
                .unwrap();
        for surface in [
            Surface::nurbs(freeform, false, false).unwrap(),
            Surface::Torus {
                frame: Frame::WORLD,
                major: 10.0,
                minor: 2.0,
            },
        ] {
            let expected = tr!("hole-error-target-surface");
            assert_miss(surface, [10.0, 0.0, 30.0], -DVec3::Z, expected);
        }
    }
}
