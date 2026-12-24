//! Ziel der Grenze „Bis“ (TP 11): Treffer der Bohrachse, Verlauf der Zielfläche über dem Querschnitt
//! der Bohrung und der Bohrkörper, der genau an ihr endet.

use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, BoolOp, Kernel, Profile, ProfileLoop, Segment, Solid, Surface, gather_lumps,
    split_lumps,
};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use std::f64::consts::TAU;

use crate::compute::MAX_COORD_MM;
use crate::error::FeatureError;
use crate::hole::HoleTarget;
use crate::hole_build::{SAME_SLOPE, invalid, turned};
use crate::model::Document;
use crate::planes::{PARALLEL_SIN, PlaneBase, resolve_plane_base, resolve_point};
use crate::refs::resolve_face;

/// Aufgelöstes Ziel von „Bis“.
pub(crate) enum Target {
    /// Trägerfläche, unbegrenzt gedacht.
    Surface(Surface),
    /// Punkt; es zählt seine Höhe entlang der Bohrachse.
    Point(DVec3),
}

pub(crate) fn resolve_target(
    doc: &Document,
    target: &HoleTarget,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Target, FeatureError> {
    Ok(match target {
        HoleTarget::Point(p) => Target::Point(resolve_point(doc, p, solids, tol)?),
        HoleTarget::Base(PlaneBase::Face(r)) => {
            let found = resolve_face(solids, r, tol)?;
            Target::Surface(solids[found.body].faces[found.face].surface.clone())
        }
        HoleTarget::Base(base) => Target::Surface(Surface::Plane {
            frame: resolve_plane_base(doc, base, solids, tol)?,
        }),
    })
}

impl Target {
    /// Alle Treffer der Geraden `o + t·d` (`d` hat die Länge 1) mit dem Ziel, als Werte von `t`.
    pub(crate) fn hits(
        &self,
        o: DVec3,
        d: DVec3,
        tol: &Tolerance,
    ) -> Result<Vec<f64>, FeatureError> {
        let surface = match self {
            Target::Point(p) => return Ok(vec![(*p - o).dot(d)]),
            Target::Surface(s) => s,
        };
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
            ),
            Surface::Cone { radius, slope, .. } => {
                // Radius der Fläche auf der Höhe des Geradenpunkts: r0 + r1·t. Negativ wäre der
                // Gegenkegel jenseits der Spitze, der gehört nicht zur Fläche.
                let (r0, r1) = (radius + slope * r.dot(axis), slope * d.dot(axis));
                let mut hits = quadratic(
                    dq.length_squared() - r1 * r1,
                    dq.dot(rq) - r0 * r1,
                    (rq.length() - r0) * (rq.length() + r0),
                );
                hits.retain(|t| r0 + r1 * t >= -tol.linear);
                hits
            }
            Surface::Sphere { radius, .. } => {
                quadratic(1.0, d.dot(r), (r.length() - radius) * (r.length() + radius))
            }
            Surface::Torus { .. } | Surface::Nurbs(_) => {
                return Err(invalid(tr!("hole-error-target-surface")));
            }
        };
        Ok(hits)
    }
}

/// Reelle Lösungen von a·t² + 2b·t + c = 0 im darstellbaren Bereich. Stabil auch für kleines `a`
/// (Achse fast parallel zu Mantellinie oder Zylinder); eine Berührung zählt als Treffer.
fn quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    /// Rundungsfehler der Diskriminante bei Berührung, bezogen auf ihre Summanden.
    const TOUCH: f64 = 1e-12;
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
pub(crate) fn nearest(hits: &[f64], linear: f64) -> Result<f64, FeatureError> {
    let ahead = hits.iter().copied().filter(|t| *t > linear);
    let behind = hits.iter().copied().filter(|t| *t < -linear);
    ahead
        .min_by(f64::total_cmp)
        .or_else(|| behind.max_by(f64::total_cmp))
        .ok_or_else(|| {
            invalid(if hits.is_empty() {
                tr!("hole-error-target-miss")
            } else {
                tr!("hole-error-target-at-start")
            })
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
    /// Tiefster Eintritt in den Körper der Zielfläche, wenn die Bohrung aus ihm austritt.
    inside_from: f64,
}

fn partial() -> FeatureError {
    invalid(tr!("hole-error-target-partial"))
}

/// Außennormale (nicht normiert) der unbegrenzten Fläche am Punkt `p`, von ihrem Körper weg.
fn outward(surface: &Surface, p: DVec3) -> DVec3 {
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
        let Target::Surface(surface) = self else {
            return Ok(None);
        };
        let (o, d) = (frame.origin, frame.z);
        // Die Ebene bekommt ihren Körper auf der fernen Seite.
        let surface = match surface {
            Surface::Plane { frame: f } => {
                if f.z.cross(d).length() <= SAME_SLOPE {
                    return Ok(None);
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
            Surface::Cone { radius, slope, .. } if *slope != 0.0 => {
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
        }))
    }
}

/// Rollen, die nur beim Bauen vorkommen. Bleibt eine übrig, schließt die Zielfläche das Loch nicht.
const HELPER: &str = "Hilfsfläche";
pub(crate) const OVERLONG: &str = "Hilfsfläche Überlänge";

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
        let cut = |a: &Solid, b: &Solid, op| kernel.boolean(a, b, op).map_err(kernel_error);
        let solid = if self.entering {
            let target = self.body(kernel, frame, (top, end), radius, role)?;
            cut(bore, &target, BoolOp::Difference)?
        } else if self.inside_from <= top {
            let target = self.body(kernel, frame, (top, end), radius, role)?;
            cut(bore, &target, BoolOp::Intersection)?
        } else {
            // Ein Teil der Bohrung beginnt noch vor dem Körper der Zielfläche. Bis zur Tiefe `from`
            // liegt sie ganz darin, abzuziehen ist nur, was erst danach wieder außerhalb ist.
            if self.inside_from >= self.lo {
                return Err(partial());
            }
            let from = (self.inside_from.max(top) + self.lo) / 2.0;
            let wide = radius + 1.0;
            let target = self.body(kernel, frame, (from, end + 1.0), wide, role)?;
            let helper = |_| HELPER.to_string();
            let points = [
                (0.0, from),
                (wide, from),
                (wide, end + 1.0),
                (0.0, end + 1.0),
            ];
            let block = turned(kernel, frame, &points.map(DVec2::from), helper)?;
            cut(
                bore,
                &cut(&block, &target, BoolOp::Difference)?,
                BoolOp::Difference,
            )?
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
            _ => {
                // Quader auf der fernen Seite der Ebene, unter der Mitte der Bohrung.
                let mid = frame.origin + frame.z * ((from + to) / 2.0);
                let foot = mid - f.z * (mid - f.origin).dot(f.z);
                let half = 2.0 * (to - from + 2.0 * margin);
                let rect = Profile {
                    outer: ProfileLoop::rectangle(DVec2::splat(-half), DVec2::splat(half)),
                    holes: vec![],
                };
                let base = Frame::from_origin_normal(foot, -f.z);
                let mut s = kernel.extrude(&rect, &base, half).map_err(kernel_error)?;
                planora_compound::rename_roles(&mut s, |r| {
                    if r == "Boden" { role } else { HELPER }.to_string()
                });
                Ok(s)
            }
        }
    }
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
