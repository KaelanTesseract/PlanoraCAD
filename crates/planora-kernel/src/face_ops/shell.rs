//! Schale (Entwurf §5): Körper mit gleichmäßiger Wand aushöhlen.
//!
//! Innen entsteht der Hohlraum, außen der um den Mantel gewachsene Körper, beide aus versetzten
//! Trägern ([`super::arrange`]). Das Ergebnis ist ihre Boolesche Differenz.

use super::arrange::{Carrier, arrange_in};
use super::carrier::{feet, offset_surface, smooth_between, tangent_faces};
use super::detail::Details;
use super::error::FaceOpError;
use super::reblend::{Reach, Sharp, marked_source};
use super::skin::{Corner, Side, SkinRule, closest, rim_band, true_rim};
use crate::blend::build::has_cavity;
use crate::blend::topo::outward_normal;
use crate::boolean::{
    BoolOp, BooleanError, Containment, FaceGeom, Seg, budget, face_box, face_geom,
    face_probe_point, point_in_face,
};
use crate::elliptic::unsupported;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::lumps::split_lumps;
use crate::topology::{Edge, Face, FaceTag, Solid, edge_uses};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::sync::atomic::AtomicBool;

/// Lage und Dicke der Wand (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShellWall {
    Inside(f64),
    Outside(f64),
    Both { inside: f64, outside: f64 },
}

/// Anfrage an den Kernel.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellRequest {
    /// Entfernte Flächen; keine oder alle: hohl ohne Öffnung.
    pub removed: Vec<Id<Face>>,
    /// Glatt anschließende Flächen mit entfernen.
    pub tangent_chain: bool,
    pub corner: Corner,
    pub wall: ShellWall,
}

/// So weit (Vielfaches der Dicke) reichen die Trägerstücke zuerst über ihre Quellfläche hinaus.
/// Reicht das nicht (sehr spitze Kanten), gilt im zweiten Versuch der ganze Körper.
const PATCH_REACH: f64 = 4.0;

/// Abstand (Vielfaches von `tol.linear`) der Gegenprobe an den Ergebnisflächen.
const CHECK_STEP: f64 = 50.0;

/// Kosinus, ab dem zwei Richtungen als gleich bzw. unter dem sie als rechtwinklig gelten.
const ALIGNED: f64 = 1e-9;

pub fn shell(
    solid: &Solid,
    request: &ShellRequest,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    if let Some(f) = freeform(solid) {
        // Rundungen sind auch als Freiform bekannt (`Job::skin_of_sharp`).
        if Sharp::without_skins(solid, tol).is_none() {
            return Err(FaceOpError::Freeform(f));
        }
    }
    // Der Versatz einer elliptischen Fläche ist keine elliptische Fläche mehr: ablehnen, mit Namen.
    if let Some((_, f)) = solid.faces.iter().find(|(_, f)| f.surface.is_elliptic()) {
        return Err(FaceOpError::Unsupported(unsupported(&f.surface)));
    }
    let (inside, outside) = match request.wall {
        ShellWall::Inside(t) => (Some(t), None),
        ShellWall::Outside(t) => (None, Some(t)),
        ShellWall::Both { inside, outside } => (Some(inside), Some(outside)),
    };
    if [inside, outside]
        .iter()
        .flatten()
        .any(|t| !(t.is_finite() && *t > PROBE_MIN * tol.linear))
    {
        return Err(FaceOpError::Unsupported(tr!("kernel-face-op-thickness")));
    }
    if has_cavity(solid) {
        return Err(FaceOpError::Cavity);
    }
    let removed = removed_faces(solid, request, tol)?;
    let job = Job {
        solid,
        removed: &removed,
        corner: request.corner,
        tol,
    };
    let (hollow, grown) = {
        let scope = budget::Scope::start(None, cancel);
        let handle = scope.fork();
        let hollow = match inside {
            Some(t) => Some(
                job.skin(t, Side::Inside, &handle, cancel)?
                    .ok_or(FaceOpError::TooThick)?,
            ),
            None => None,
        };
        let grown = match outside {
            Some(t) => job.skin(t, Side::Outside, &handle, cancel)?,
            None => None,
        };
        (hollow, grown)
    };
    for (skin, t) in [(&hollow, inside), (&grown, outside)] {
        if let (Some(skin), Some(t)) = (skin, t) {
            job.check_distance(skin, t)?;
        }
    }
    let body = grown.as_ref().unwrap_or(solid);
    let tool = hollow.as_ref().unwrap_or(solid);
    let result = match cancel {
        Some(c) => crate::boolean::boolean_cancellable(body, tool, BoolOp::Difference, tol, c)?,
        None => crate::boolean::boolean(body, tool, BoolOp::Difference, tol)?,
    };
    job.check_result(&result, inside, outside)?;
    Ok(split_lumps(&result, tol))
}

/// Vorsilben der Marken: Wand des Hohlraums und gewachsene Haut.
const INSIDE: &str = "innen";
const OUTSIDE: &str = "aussen";

/// Kleinste Dicke als Vielfaches von `tol.linear`: Darunter lägen die Proben der Anordnung
/// jenseits der Wand.
const PROBE_MIN: f64 = 1000.0;

/// Die entfernten Flächen samt Tangentenkette; leer, wenn alle gewählt sind.
fn removed_faces(
    solid: &Solid,
    request: &ShellRequest,
    tol: &Tolerance,
) -> Result<Vec<Id<Face>>, FaceOpError> {
    let mut out: Vec<Id<Face>> = Vec::new();
    for &f in &request.removed {
        if solid.faces.get(f).is_none() {
            return Err(FaceOpError::Unsupported(tr!("kernel-face-op-unknown-face")));
        }
        if request.tangent_chain {
            out.extend(tangent_faces(solid, f, tol));
        } else {
            out.push(f);
        }
    }
    out.sort_by_key(|f| f.index());
    out.dedup();
    if out.len() == solid.faces.len() {
        out.clear();
    }
    Ok(out)
}

struct Job<'a> {
    solid: &'a Solid,
    removed: &'a [Id<Face>],
    corner: Corner,
    tol: &'a Tolerance,
}

/// Der versetzte Träger einer behaltenen Fläche mit seiner Quelle.
struct Source {
    geom: FaceGeom,
    surface: Surface,
    tag: FaceTag,
}

impl Job<'_> {
    fn is_removed(&self, f: Id<Face>) -> bool {
        self.removed.contains(&f)
    }

    /// Der Hohlraum (`Inside`) oder der gewachsene Körper (`Outside`) bei Dicke `t`; `None`, wenn
    /// kein Hohlraum bleibt.
    fn skin(
        &self,
        t: f64,
        side: Side,
        handle: &budget::ScopeHandle<'_>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Solid>, FaceOpError> {
        let direct = match freeform(self.solid) {
            Some(f) => Err(FaceOpError::Freeform(f)),
            None => self.skin_directly(t, side, handle),
        };
        match direct {
            Err(FaceOpError::Boolean(_) | FaceOpError::Freeform(_)) => self
                .skin_of_sharp(t, side, handle, cancel)
                .map_or(direct, |s| Ok(Some(s))),
            _ => direct,
        }
    }

    /// Wie [`Job::skin`] am Körper ohne seine Rundungen: Der Versatz einer Rundung ist wieder eine,
    /// mit um die Dicke anderem Radius. Nötig an Freiformrundungen und an gekippten Eckrundungen
    /// mit einem Knick, deren Versatz sich dort fast nur berührt. `None`: So geht es nicht.
    fn skin_of_sharp(
        &self,
        t: f64,
        side: Side,
        handle: &budget::ScopeHandle<'_>,
        cancel: Option<&AtomicBool>,
    ) -> Option<Solid> {
        let solid = self.solid;
        let sharp = if freeform(solid).is_some() {
            Sharp::without_skins(solid, self.tol)?
        } else {
            let details = Details::find(solid, self.tol);
            Sharp::new(solid, &details, &[], Reach::All, self.tol, cancel)?
        };
        let removed: Vec<Id<Face>> = self
            .removed
            .iter()
            .map(|f| sharp.face(*f))
            .collect::<Option<_>>()?;
        let job = Job {
            solid: &sharp.solid,
            removed: &removed,
            ..*self
        };
        let body = job.skin(t, side, handle, cancel).ok()??;
        let (prefix, out) = match side {
            Side::Inside => (INSIDE, -1.0),
            Side::Outside => (OUTSIDE, 1.0),
        };
        sharp.round_shifted(
            &body,
            self.removed,
            &|tag| marked_source(tag.role.strip_prefix(prefix)?.strip_prefix('/')?),
            &|f| own_tag(prefix, &[&solid.faces[f]]),
            // Außen wächst der Radius konvexer Kanten, innen schrumpft er; an einspringenden
            // umgekehrt.
            &|e, [a, b]| {
                if opens(&sharp.solid, e, a, b, out) {
                    t
                } else {
                    -t
                }
            },
            self.tol,
        )
    }

    fn skin_directly(
        &self,
        t: f64,
        side: Side,
        handle: &budget::ScopeHandle<'_>,
    ) -> Result<Option<Solid>, FaceOpError> {
        let rule = SkinRule::new(self.solid, self.removed, t, side, self.corner, self.tol);
        let (lo, hi) = self.bounds();
        let mut last = None;
        for reach in [PATCH_REACH * t, (hi - lo).length() + PATCH_REACH * t] {
            let (carriers, sources) = self.carriers(t, side, reach)?;
            match arrange_in(
                &carriers,
                &|_, _| false,
                &|p| rule.body(p),
                self.tol,
                handle,
            ) {
                Ok(None) => return Ok(None),
                Ok(Some(s)) => return Ok(Some(self.name_by_source(s, &sources))),
                Err(FaceOpError::Boolean(e)) => last = Some(FaceOpError::Boolean(e)),
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or(FaceOpError::Boolean(BooleanError::NotClosed)))
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let boxes = self.solid.faces.iter();
        boxes
            .map(|(id, _)| face_box(&face_geom(self.solid, id), self.tol))
            .fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), b| (lo.min(b.0), hi.max(b.1)),
            )
    }

    /// Alle Träger: versetzte behaltene Flächen, entfernte Flächen, Streifen an glatten Kanten
    /// zu entfernten Flächen und bei „rund“ Rohre und Kugeln an den Kanten, die sich öffnen.
    fn carriers(
        &self,
        t: f64,
        side: Side,
        reach: f64,
    ) -> Result<(Vec<Carrier>, Vec<Source>), FaceOpError> {
        let (tol, solid) = (self.tol, self.solid);
        let out = match side {
            Side::Inside => -1.0,
            Side::Outside => 1.0,
        };
        let prefix = match side {
            Side::Inside => INSIDE,
            Side::Outside => OUTSIDE,
        };
        let mut carriers: Vec<Carrier> = Vec::new();
        let mut sources = Vec::new();
        // Nummer des Trägers je behaltener Fläche (keiner: Radius umgeschlagen).
        let mut of_face: Vec<Option<usize>> = vec![None; solid.faces.len()];
        for (id, f) in solid.faces.iter() {
            let geom = face_geom(solid, id);
            let removed = self.is_removed(id);
            let (surface, tag) = if removed {
                (Some(f.surface.clone()), own_tag("rand", &[f]))
            } else {
                (
                    offset_surface(&f.surface, f.same_sense, out * t),
                    own_tag(prefix, &[f]),
                )
            };
            let Some(surface) = surface else { continue };
            of_face[id.index()] = Some(carriers.len());
            carriers.push(Carrier {
                patch: patch_near(&surface, &geom, reach, tol),
                surface: surface.clone(),
                tag: Some(tag.clone()),
                extra: vec![],
            });
            if !removed {
                sources.push(Source { geom, surface, tag });
            }
        }
        let uses = edge_uses(solid);
        // Rohre an sich öffnenden Kanten: `(Kante, Nummer des Trägers)`.
        let mut pipes: Vec<(Id<Edge>, usize)> = Vec::new();
        for (eid, e) in solid.edges.iter() {
            let [(a, ..), (b, ..)] = uses[eid.index()][..] else {
                continue;
            };
            if a == b {
                continue;
            }
            let normals = |f: Id<Face>| {
                [0.0, 0.5, 1.0].map(|s| {
                    outward_normal(&solid.faces[f], e.curve.point(e.t0 + (e.t1 - e.t0) * s)) * out
                })
            };
            let pair = [&solid.faces[a], &solid.faces[b]];
            if smooth_between(solid, eid, a, b, tol) {
                if self.is_removed(a) != self.is_removed(b) {
                    let kept = if self.is_removed(a) { b } else { a };
                    let surface = strip(e, normals(kept)).ok_or_else(smooth_edge_shape)?;
                    let patch = patch_at(&surface, e, reach + t);
                    carriers.push(Carrier {
                        surface,
                        patch,
                        tag: Some(own_tag("rand", &pair)),
                        extra: vec![],
                    });
                    continue;
                }
                // Zwischen zwei entfernten Flächen bleibt die Kante, wo sie ist.
                let by = if self.is_removed(a) { 0.0 } else { t };
                let (Some(ca), Some(cb)) = (of_face[a.index()], of_face[b.index()]) else {
                    continue;
                };
                if let Some(c) =
                    offset_edge(e, normals(a), by, tol).ok_or_else(smooth_edge_shape)?
                {
                    carriers[ca].extra.push(c.clone());
                    carriers[cb].extra.push(c);
                }
                continue;
            }
            if self.corner == Corner::Sharp
                || self.is_removed(a)
                || self.is_removed(b)
                || !opens(solid, eid, a, b, out)
            {
                continue;
            }
            let surface = pipe(e, t).ok_or(FaceOpError::RoundEdge)?;
            let mut extra = Vec::new();
            for f in [a, b] {
                let c = offset_edge(e, normals(f), t, tol).ok_or(FaceOpError::RoundEdge)?;
                if let (Some(c), Some(i)) = (c, of_face[f.index()]) {
                    carriers[i].extra.push(c.clone());
                    extra.push(c);
                }
            }
            pipes.push((eid, carriers.len()));
            carriers.push(Carrier {
                patch: patch_at(&surface, e, reach + t),
                surface,
                tag: Some(own_tag("kante", &pair)),
                extra,
            });
        }
        self.corner_balls(&pipes, t, &mut carriers);
        if self.corner == Corner::Round {
            self.tip_balls(&of_face, t, out, &mut carriers);
        }
        Ok((carriers, sources))
    }

    /// Kugeln an den Ecken, an denen Rohre enden; Kugel und Rohr berühren sich in einem Kreis.
    fn corner_balls(&self, pipes: &[(Id<Edge>, usize)], t: f64, carriers: &mut Vec<Carrier>) {
        let solid = self.solid;
        for (vid, v) in solid.vertices.iter() {
            let mut extra = Vec::new();
            let mut faces: Vec<&Face> = Vec::new();
            for &(eid, i) in pipes {
                let e = &solid.edges[eid];
                if e.start == e.end || (e.start != vid && e.end != vid) {
                    continue;
                }
                let at = if e.start == vid { e.t0 } else { e.t1 };
                let c = Curve::Circle {
                    frame: Frame::from_origin_normal(v.point, e.curve.tangent(at)),
                    radius: t,
                };
                carriers[i].extra.push(c.clone());
                extra.push(c);
                for f in edge_uses(solid)[eid.index()].iter().map(|u| u.0) {
                    let f = &solid.faces[f];
                    if !faces.iter().any(|g| std::ptr::eq(*g, f)) {
                        faces.push(f);
                    }
                }
            }
            // Mit weniger als drei Rohren bleibt keine Kugelfläche übrig.
            if extra.len() < 3 {
                continue;
            }
            carriers.push(Carrier {
                surface: Surface::Sphere {
                    frame: ball_frame(
                        v.point,
                        faces.iter().map(|f| outward_normal(f, v.point)).sum(),
                    ),
                    radius: t,
                },
                patch: full_turn(-1.0, 1.0, TAU),
                tag: Some(own_tag("ecke", &faces)),
                extra,
            });
        }
    }

    /// Kugeln an Kegelspitzen, die sich öffnen (außen an einer Spitze, innen an einer Kuhle);
    /// Kugel und versetzter Kegel berühren sich in einem Kreis.
    fn tip_balls(&self, of_face: &[Option<usize>], t: f64, out: f64, carriers: &mut Vec<Carrier>) {
        for (id, f) in self.solid.faces.iter() {
            let (
                Surface::Cone {
                    frame,
                    radius,
                    slope,
                },
                Some(i),
            ) = (&f.surface, of_face[id.index()])
            else {
                continue;
            };
            // Spitze und Achse von ihr in den Kegel hinein.
            let tip = frame.origin - frame.z * (radius / slope);
            let axis = frame.z * slope.signum();
            let mut on_tip = self.solid.vertices.iter().map(|(_, v)| v.point);
            if self.is_removed(id) || !on_tip.any(|p| p.distance(tip) <= self.tol.linear) {
                continue;
            }
            let geom = face_geom(self.solid, id);
            let Some(q) = geom
                .loops
                .iter()
                .flatten()
                .map(|s| s.at(0.5))
                .find(|q| q.distance(tip) > self.tol.linear)
            else {
                continue;
            };
            // Die Wand liegt vor der Mantelfläche, die Kugelkuppe also gegen die Achse.
            let n = outward_normal(f, q) * out;
            let along = n.dot(axis);
            if along >= -self.tol.angular {
                continue; // Die Kuhle schließt sich auf dieser Seite.
            }
            let c = Curve::Circle {
                frame: Frame::from_origin_normal(tip + axis * (along * t), axis),
                radius: t * (1.0 - along * along).sqrt(),
            };
            carriers[i].extra.push(c.clone());
            carriers.push(Carrier {
                surface: Surface::Sphere {
                    frame: ball_frame(tip, -axis),
                    radius: t,
                },
                patch: full_turn(-1.0, 1.0, TAU),
                tag: Some(own_tag("ecke", &[f])),
                extra: vec![c],
            });
        }
    }

    /// Liegen versetzte Flächen aufeinander, trägt eine Ergebnisfläche nur die Marke der ersten.
    /// Hier bekommt sie die ihrer nächsten Quelle, damit Bezüge an ihrer Stelle bleiben.
    fn name_by_source(&self, mut s: Solid, sources: &[Source]) -> Solid {
        let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            let Some(q) = face_probe_point(&s, id, self.tol) else {
                continue;
            };
            let own = s.faces[id].tag.clone();
            if !sources.iter().any(|c| Some(&c.tag) == own.as_ref()) {
                continue;
            }
            let nearest = sources
                .iter()
                .filter(|c| c.surface.implicit(q).abs() <= 10.0 * self.tol.linear)
                .map(|c| (distance_to_face(&c.geom, q, self.tol), &c.tag))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, tag)) = nearest {
                s.faces[id].tag = Some(tag.clone());
            }
        }
        s
    }

    /// Misst nach, unabhängig von der Abstandsregel: Die neuen Flächen liegen nirgends näher als
    /// `t` an der Haut, und bei „abgerundet“ ohne Öffnung liegt auch jede ihrer Ecken genau in
    /// diesem Abstand. Der Rand zu einer entfernten Fläche zählt nicht zur Haut.
    fn check_distance(&self, skin: &Solid, t: f64) -> Result<(), FaceOpError> {
        let solid = self.solid;
        let kept: Vec<(FaceGeom, Vec<Seg>, f64)> = solid
            .faces
            .iter()
            .filter(|(id, _)| !self.is_removed(*id))
            .map(|(id, _)| {
                let g = face_geom(solid, id);
                let band = rim_band(&g, &face_box(&g, self.tol));
                let rim = true_rim(&g, self.tol);
                (g, rim, band)
            })
            .collect();
        let uses = edge_uses(solid);
        let rims: Vec<Seg> = solid
            .edges
            .iter()
            .filter(|(id, _)| !uses[id.index()].iter().any(|u| self.is_removed(u.0)))
            .map(|(_, e)| Seg::new(e.curve.clone(), e.t0, e.t1))
            .collect();
        let distance = |q: DVec3| {
            let inner = kept.iter().flat_map(|(g, rim, band)| {
                feet(&g.surface, q)
                    .into_iter()
                    .filter(|&p| {
                        // Dicht am Rand ist das Randpolygon ungenau; dort misst der Rand selbst.
                        point_in_face(g, p, self.tol) == Containment::Inside
                            && (*band == 0.0 || rim.iter().all(|s| closest(s, p).1 > *band))
                    })
                    .map(|p| p.distance(q))
                    .collect::<Vec<_>>()
            });
            inner
                .chain(rims.iter().map(|s| closest(s, q).1))
                .fold(f64::MAX, f64::min)
        };
        let slack = DISTANCE_SLACK * self.tol.linear;
        let new = skin.faces.iter().filter(|(_, f)| {
            let rim = |tag: &FaceTag| tag.role.starts_with("rand/");
            !f.tag.as_ref().is_some_and(rim)
        });
        let probes = new.filter_map(|(id, _)| face_probe_point(skin, id, self.tol));
        let mut ok = probes.map(distance).all(|d| d >= t - slack);
        if self.removed.is_empty() {
            let exact = self.corner == Corner::Round;
            ok &= skin
                .vertices
                .iter()
                .map(|(_, v)| distance(v.point))
                .all(|d| d >= t - slack && (!exact || d <= t + slack));
        }
        if ok { Ok(()) } else { Err(check_failed()) }
    }

    /// Gegenprobe: Dicht vor jeder Ergebnisfläche ist Leere, dicht dahinter Wand.
    fn check_result(
        &self,
        result: &Solid,
        inside: Option<f64>,
        outside: Option<f64>,
    ) -> Result<(), FaceOpError> {
        let rule =
            |t, side| SkinRule::new(self.solid, self.removed, t, side, self.corner, self.tol);
        let hollow = inside.map(|t| rule(t, Side::Inside));
        let grown = outside.map(|t| rule(t, Side::Outside));
        let base = rule(1.0, Side::Inside);
        let wall = |p: DVec3| {
            grown
                .as_ref()
                .map_or_else(|| base.is_in_solid(p), |g| g.body(p))
                && !hollow
                    .as_ref()
                    .map_or_else(|| base.is_in_solid(p), |h| h.body(p))
        };
        // Ohne Richtung nach innen ist der ursprüngliche Körper selbst der Hohlraum.
        for (id, f) in result.faces.iter() {
            let Some(q) = face_probe_point(result, id, self.tol) else {
                continue;
            };
            let step = outward_normal(f, q) * (CHECK_STEP * self.tol.linear);
            if wall(q + step) || !wall(q - step) {
                return Err(check_failed());
            }
        }
        Ok(())
    }
}

fn smooth_edge_shape() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-smooth-edge"))
}

fn freeform(solid: &Solid) -> Option<Id<Face>> {
    let nurbs = |(_, f): &(Id<Face>, &Face)| matches!(f.surface, Surface::Nurbs(_));
    solid.faces.iter().find(nurbs).map(|(id, _)| id)
}

/// Marke einer neuen Fläche: Vorsilbe und die Marken der Quellen (Entwurf §5.4). Die Herkunft
/// setzt der Zeitleistenschritt.
fn own_tag(prefix: &str, sources: &[&Face]) -> FaceTag {
    let names: Vec<String> = sources
        .iter()
        .map(|f| match &f.tag {
            Some(t) => format!("{}/{}", t.origin, t.role),
            None => "0/".to_string(),
        })
        .collect();
    FaceTag {
        origin: 0,
        role: format!("{prefix}/{}", names.join("|")),
    }
}

fn check_failed() -> FaceOpError {
    FaceOpError::Boolean(BooleanError::ResultInvalid(tr!(
        "kernel-face-op-check-failed"
    )))
}

/// Spielraum der Abstandsmessung (Vielfaches von `tol.linear`).
const DISTANCE_SLACK: f64 = 10.0;

/// Abstand von `q` zur Fläche: zum nächsten Lotfußpunkt in ihr oder zu ihrem Rand.
fn distance_to_face(g: &FaceGeom, q: DVec3, tol: &Tolerance) -> f64 {
    let feet = feet(&g.surface, q)
        .into_iter()
        .filter(|&p| point_in_face(g, p, tol) != Containment::Outside)
        .map(|p| p.distance(q));
    let rim = g.loops.iter().flatten().map(|s| s.closest(q).1);
    feet.chain(rim).fold(f64::MAX, f64::min)
}

/// Öffnet sich die Kante auf der Seite der Wand (`out` = 1 außen, −1 innen)? Außen an konvexen,
/// innen an einspringenden Kanten.
fn opens(solid: &Solid, edge: Id<Edge>, a: Id<Face>, b: Id<Face>, out: f64) -> bool {
    let e = &solid.edges[edge];
    let p = e.curve.point(0.5 * (e.t0 + e.t1));
    let (na, nb) = (
        outward_normal(&solid.faces[a], p),
        outward_normal(&solid.faces[b], p),
    );
    let forward = std::iter::once(&solid.faces[a].outer)
        .chain(&solid.faces[a].inner)
        .flat_map(|l| &l.half_edges)
        .find(|h| h.edge == edge)
        .is_none_or(|h| h.forward);
    let along = e.curve.tangent(0.5 * (e.t0 + e.t1))
        * (e.t1 - e.t0).signum()
        * if forward { 1.0 } else { -1.0 };
    // Quer zur Kante in Fläche a hinein; konvex, wenn b's Normale davon weg zeigt.
    na.cross(along).dot(nb) * out < 0.0
}

/// Achsen einer Eckkugel: Pole und Naht liegen abseits des gebrauchten Stücks, das in Richtung
/// `toward` (oder genau gegenüber) sitzt.
fn ball_frame(p: DVec3, toward: DVec3) -> Frame {
    let y = toward.normalize_or(DVec3::Y);
    let x = y.any_orthonormal_vector();
    Frame {
        origin: p,
        x,
        y,
        z: x.cross(y),
    }
}

/// Rohr vom Radius `t` um eine gerade Kante oder Kreiskante.
fn pipe(e: &Edge, t: f64) -> Option<Surface> {
    match &e.curve {
        Curve::Line { dir, .. } => Some(Surface::Cylinder {
            frame: Frame::from_origin_normal(e.curve.point(e.t0), *dir),
            radius: t,
        }),
        Curve::Circle { frame, radius } => Some(Surface::Torus {
            frame: *frame,
            major: *radius,
            minor: t,
        }),
        _ => None,
    }
}

/// Die Kante, um `t` entlang der Flächennormale versetzt (`n` an Anfang, Mitte, Ende), als ganze
/// Kurve. `Some(None)`: Sie schrumpft auf einen Punkt. `None`: weder Gerade noch Kreis, oder die
/// Normale dreht sich gegen die Kante.
fn offset_edge(e: &Edge, n: [DVec3; 3], t: f64, tol: &Tolerance) -> Option<Option<Curve>> {
    match &e.curve {
        Curve::Line { origin, dir } => (n[0].distance(n[2]) < 1e-6 && n[0].distance(n[1]) < 1e-6)
            .then(|| {
                Some(Curve::Line {
                    origin: *origin + n[1] * t,
                    dir: *dir,
                })
            }),
        Curve::Circle { frame, radius } => {
            let (up, away) = circle_normal(e, frame, n)?;
            let r = radius + away * t;
            if r.abs() <= tol.linear * 10.0 {
                return Some(None);
            }
            Some(Some(Curve::Circle {
                frame: Frame {
                    origin: frame.origin + frame.z * (up * t),
                    ..*frame
                },
                radius: r.abs(),
            }))
        }
        _ => None,
    }
}

/// Anteile der Normale entlang der Kreisachse und radial nach außen, wenn sie überall gleich sind.
fn circle_normal(e: &Edge, frame: &Frame, n: [DVec3; 3]) -> Option<(f64, f64)> {
    let parts = [0.0, 0.5, 1.0].map(|s| {
        let p = e.curve.point(e.t0 + (e.t1 - e.t0) * s) - frame.origin;
        let radial = p.normalize_or_zero();
        let m = n[(s * 2.0) as usize];
        (m.dot(frame.z), m.dot(radial))
    });
    parts
        .iter()
        .all(|(u, r)| (u - parts[0].0).abs() < 1e-6 && (r - parts[0].1).abs() < 1e-6)
        .then_some(parts[1])
}

/// Der Streifen aus den Flächennormalen entlang einer glatten Kante (Ebene, Zylinder oder Kegel).
fn strip(e: &Edge, n: [DVec3; 3]) -> Option<Surface> {
    match &e.curve {
        Curve::Line { dir, .. } => (n[0].distance(n[2]) < 1e-6).then(|| Surface::Plane {
            frame: Frame {
                origin: e.curve.point(e.t0),
                x: *dir,
                y: n[1],
                z: dir.cross(n[1]),
            },
        }),
        Curve::Circle { frame, radius } => {
            let (up, away) = circle_normal(e, frame, n)?;
            Some(if away.abs() < ALIGNED {
                Surface::Cylinder {
                    frame: *frame,
                    radius: *radius,
                }
            } else if up.abs() < ALIGNED {
                Surface::Plane { frame: *frame }
            } else {
                Surface::Cone {
                    frame: *frame,
                    radius: *radius,
                    slope: away / up,
                }
            })
        }
        _ => None,
    }
}

/// Bereich einer Drehfläche: ganzer Umlauf, `v` um die Mitte (bei Kugel und Torus alles).
fn full_turn(v0: f64, v1: f64, reach: f64) -> UvRect {
    UvRect {
        u0: 0.0,
        u1: TAU,
        v0: v0 - reach,
        v1: v1 + reach,
    }
}

/// Parameterbereich des Trägers `s`, der die Punkte `pts` um `reach` überragt.
pub(super) fn patch_around(s: &Surface, pts: &[DVec3], reach: f64) -> UvRect {
    if matches!(s, Surface::Sphere { .. } | Surface::Torus { .. }) {
        return full_turn(0.0, 0.0, TAU);
    }
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in pts {
        let (u, v) = s.project(*p);
        lo = (lo.0.min(u), lo.1.min(v));
        hi = (hi.0.max(u), hi.1.max(v));
    }
    let mut r = full_turn(lo.1, hi.1, reach);
    if matches!(s, Surface::Plane { .. }) {
        (r.u0, r.u1) = (lo.0 - reach, hi.0 + reach);
    }
    r
}

/// Trägerstück um die Quellfläche `g`.
fn patch_near(s: &Surface, g: &FaceGeom, reach: f64, tol: &Tolerance) -> UvRect {
    let mut pts: Vec<DVec3> = g
        .loops
        .iter()
        .flatten()
        .flat_map(|s| (0..=16).map(|i| s.at(i as f64 / 16.0)))
        .collect();
    if pts.is_empty() {
        let (lo, hi) = face_box(g, tol);
        pts = vec![lo, hi];
    }
    patch_around(s, &pts, reach)
}

/// Trägerstück um die Kante `e`.
fn patch_at(s: &Surface, e: &Edge, reach: f64) -> UvRect {
    let pts: Vec<DVec3> = (0..=16)
        .map(|i| e.curve.point(e.t0 + (e.t1 - e.t0) * i as f64 / 16.0))
        .collect();
    patch_around(s, &pts, reach)
}
