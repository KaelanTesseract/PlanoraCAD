//! Rundungen und Fasen an der Form erkennen und beim Bewegen ihrer Nachbarn mitführen
//! (Teilprojekt 13, Entwurf §7.1). Eine Rundung ist die Hülle einer Kugel, die beide Stützflächen
//! berührt; eine Fase verbindet zwei Punkte im gleichen Abstand von der gedachten Kante. Beide
//! lassen sich deshalb zu jeder Lage der Stützflächen neu bestimmen.

use super::carrier::{offset_surface, smooth_between};
use super::hull::{Path, meet};
use crate::boolean::face_probe_point;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, edge_uses};
use planora_math::{DVec3, Frame, Tolerance};

/// Schritte, in denen die Mitte einer Rundung der Bewegung folgt.
const FOLLOW_STEPS: f64 = 16.0;
/// Gleichheit von Winkeln (als Skalarprodukt).
const SAME_DOT: f64 = 1e-7;

#[derive(Clone, Debug)]
pub(crate) enum Detail {
    /// Zylinder- oder Torusstück, glatt zwischen zwei Flächen. `sides`: auf welcher Seite der
    /// Stützflächen (in Richtung ihrer natürlichen Normale) die Kugelmitte liegt.
    Round {
        supports: [Id<Face>; 2],
        center: DVec3,
        across: Surface,
        sides: [f64; 2],
    },
    /// Kugelecke zwischen drei Rundungen mit demselben Radius.
    Ball {
        supports: [Id<Face>; 3],
        center: DVec3,
        sides: [f64; 3],
    },
    /// Streifen mit gleichen Schenkeln; `contacts`: seine Randpunkte in der Ebene `across`.
    Chamfer {
        supports: [Id<Face>; 2],
        corner: DVec3,
        contacts: [DVec3; 2],
        across: Surface,
        leg: f64,
    },
}

#[derive(Clone)]
pub(crate) struct Details {
    list: Vec<Option<Detail>>,
    /// Je Fläche ihre glatten Kanten mit dem Nachbarn.
    smooth: Vec<Vec<(Id<Edge>, Id<Face>)>>,
}

fn plane(origin: DVec3, normal: DVec3) -> Option<Surface> {
    Some(Surface::Plane {
        frame: Frame::from_origin_normal(origin, normal.try_normalize()?),
    })
}

fn natural(s: &Surface, p: DVec3) -> DVec3 {
    let (u, v) = s.project(p);
    s.normal(u, v)
}

fn middle(e: &Edge) -> DVec3 {
    e.curve.point(0.5 * (e.t0 + e.t1))
}

/// Derselbe Rahmen mit neuem Ursprung und neuer Achse.
fn turned(old: &Frame, origin: DVec3, z: DVec3) -> Option<Frame> {
    let z = z.try_normalize()?;
    let x = (old.x - z * old.x.dot(z)).try_normalize()?;
    Some(Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    })
}

/// Abstand von der Achse und Höhe.
fn meridian(f: &Frame, p: DVec3) -> (f64, f64) {
    let d = p - f.origin;
    let z = d.dot(f.z);
    ((d - f.z * z).length(), z)
}

/// Der Punkt der Achse `f.z` auf der Höhe von `p` und die Richtung von dort zu `p`.
fn spoke(f: &Frame, p: DVec3) -> Option<(DVec3, DVec3)> {
    let foot = f.origin + f.z * (p - f.origin).dot(f.z);
    Some((foot, (p - foot).try_normalize()?))
}

/// Ein Kreis um die Achse `f.z`?
fn coaxial(c: &Curve, f: &Frame, tol: &Tolerance) -> bool {
    match c {
        Curve::Circle { frame, .. } => {
            let (rho, _) = meridian(f, frame.origin);
            frame.z.cross(f.z).length() <= tol.angular && rho <= tol.linear
        }
        _ => false,
    }
}

pub(super) fn radius_of(s: &Surface) -> Option<f64> {
    match s {
        Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => Some(*radius),
        Surface::Torus { minor, .. } => Some(*minor),
        _ => None,
    }
}

/// Folgt dem gemeinsamen Punkt dreier Flächen von 0 bis `s`. `drift`: wie weit die Achse, um die
/// er liegt, bis dahin gewandert ist.
fn follow(
    p: DVec3,
    s: f64,
    drift: &dyn Fn(f64) -> DVec3,
    at: &dyn Fn(f64) -> Option<[Surface; 3]>,
) -> Option<DVec3> {
    let n = (FOLLOW_STEPS * s).ceil().max(1.0);
    let (mut p, mut before) = (p, DVec3::ZERO);
    for i in 1..=n as usize {
        let s = s * i as f64 / n;
        let [a, b, c] = at(s)?;
        let now = drift(s);
        p = meet(p + now - before, [&a, &b, &c])?;
        before = now;
    }
    Some(p)
}

fn moved_frame(f: &Frame, by: DVec3) -> Frame {
    Frame {
        origin: f.origin + by,
        ..*f
    }
}

/// Eine Ebene, um `by` verschoben.
fn shifted_plane(s: &Surface, by: DVec3) -> Surface {
    Surface::Plane {
        frame: moved_frame(s.frame(), by),
    }
}

impl Details {
    pub(crate) fn find(solid: &Solid, tol: &Tolerance) -> Details {
        let n = solid.faces.len();
        let mut near: Vec<Vec<(Id<Edge>, Id<Face>)>> = vec![Vec::new(); n];
        let mut smooth = near.clone();
        for (i, uses) in edge_uses(solid).iter().enumerate() {
            let [(a, ..), (b, ..)] = uses[..] else {
                continue;
            };
            if a == b {
                continue;
            }
            let e = solid.edges.nth(i);
            let list = if smooth_between(solid, e, a, b, tol) {
                &mut smooth
            } else {
                &mut near
            };
            list[a.index()].push((e, b));
            list[b.index()].push((e, a));
        }
        let mut list: Vec<Option<Detail>> = solid
            .faces
            .iter()
            .map(|(id, _)| round(solid, id, &smooth[id.index()], tol))
            .collect();
        // Zwei Bögen, die sich gegenseitig stützen (S-Bogen), sind eine glatte Kette.
        let mutual: Vec<bool> = (0..n)
            .map(|i| {
                supports(&list[i])
                    .iter()
                    .any(|g| supports(&list[g.index()]).contains(&solid.faces.nth(i)))
            })
            .collect();
        for (i, m) in mutual.into_iter().enumerate() {
            if m || encloses(solid, solid.faces.nth(i), &list[i]) {
                list[i] = None;
            }
        }
        let balls: Vec<_> = solid
            .faces
            .iter()
            .map(|(id, _)| ball(solid, id, &smooth[id.index()], &list))
            .collect();
        let strips: Vec<_> = solid
            .faces
            .iter()
            .map(|(id, _)| chamfer(solid, id, &near[id.index()], tol))
            .collect();
        let leg = |d: &Option<Detail>| match d {
            Some(Detail::Chamfer { leg, .. }) => Some(*leg),
            _ => None,
        };
        // Beim Sechskant wäre jede Seite eine Fase zwischen ihren Nachbarn: dann ist es keine.
        let narrow: Vec<bool> = strips
            .iter()
            .map(|s| {
                let own = leg(s).unwrap_or(0.0);
                supports(s)
                    .iter()
                    .filter_map(|g| leg(&strips[g.index()]))
                    .all(|other| other > own * (1.0 + 1e-6))
            })
            .collect();
        for (i, (b, s)) in balls.into_iter().zip(strips).enumerate() {
            if list[i].is_none() {
                list[i] = b.or(s.filter(|_| narrow[i]));
            }
        }
        Details { list, smooth }
    }

    /// Fasen gelten als gewöhnliche Flächen: Sie laufen weiter, statt ihren Nachbarn zu folgen.
    pub(super) fn without_chamfers(mut self) -> Details {
        for d in &mut self.list {
            if matches!(d, Some(Detail::Chamfer { .. })) {
                *d = None;
            }
        }
        self
    }

    /// Nur Fasen aus einem Fasenschritt: Eine schräge Linie im Profil ergibt dieselbe Form, ist
    /// aber eine gewöhnliche Fläche. Unterscheiden lässt sich das nur an der Flächenmarke.
    pub(super) fn without_drawn_chamfers(&self, solid: &Solid) -> Details {
        let mut own = self.clone();
        for (id, f) in solid.faces.iter() {
            let step = f.tag.as_ref().is_some_and(|t| {
                // Die Schale nennt mehrere Herkunftsflächen: „innen/5/Fase 1|5/Wand 2“.
                t.role.split(['/', '|']).any(|r| r.starts_with("Fase "))
            });
            let d = &mut own.list[id.index()];
            if !step && matches!(d, Some(Detail::Chamfer { .. })) {
                *d = None;
            }
        }
        own
    }

    pub(crate) fn get(&self, face: Id<Face>) -> Option<&Detail> {
        self.list[face.index()].as_ref()
    }

    pub(crate) fn smooth_neighbours(&self, face: Id<Face>) -> impl Iterator<Item = Id<Face>> {
        self.smooth[face.index()].iter().map(|(_, g)| *g)
    }

    /// Kanten, an denen `face` glatt in eine andere Fläche übergeht.
    pub(crate) fn smooth_edges(&self, face: Id<Face>) -> &[(Id<Edge>, Id<Face>)] {
        &self.smooth[face.index()]
    }

    pub(crate) fn is_round(&self, face: Id<Face>) -> bool {
        matches!(
            self.get(face),
            Some(Detail::Round { .. } | Detail::Ball { .. })
        )
    }

    /// Alle Flächen, die mit den gewählten wandern: die Stützflächen einer gewählten Rundung und
    /// ganze Ketten glatt anschließender Flächen (Langloch). Eine Kugelecke allein bewegt nichts.
    pub(crate) fn moved_with(&self, chosen: &[Id<Face>]) -> Vec<Id<Face>> {
        let mut out: Vec<Id<Face>> = Vec::new();
        let mut todo = chosen.to_vec();
        while let Some(f) = todo.pop() {
            if out.contains(&f) {
                continue;
            }
            match self.get(f) {
                Some(Detail::Ball { .. }) => continue,
                Some(Detail::Round { supports, .. }) => todo.extend(supports),
                _ => todo.extend(
                    self.smooth[f.index()]
                        .iter()
                        .map(|(_, g)| *g)
                        .filter(|g| !self.is_round(*g)),
                ),
            }
            out.push(f);
        }
        out
    }
}

fn supports(d: &Option<Detail>) -> &[Id<Face>] {
    d.as_ref().map_or(&[], Detail::supports)
}

impl Detail {
    pub(crate) fn supports(&self) -> &[Id<Face>] {
        match self {
            Detail::Round { supports, .. } | Detail::Chamfer { supports, .. } => supports,
            Detail::Ball { supports, .. } => supports,
        }
    }

    /// Der Träger bei `s`. `path` liefert die Stützflächen, `radius` den Radius der Rundung.
    pub(crate) fn surface(
        &self,
        old: &Surface,
        s: f64,
        path: &dyn Path,
        radius: &dyn Fn(f64) -> Option<f64>,
    ) -> Option<Surface> {
        let carrier = |f: Id<Face>, s: f64| path.surface(f, s);
        let shifted = |f: Id<Face>, side: f64, s: f64| {
            offset_surface(&carrier(f, s)?, true, side * path.turn(f, s) * radius(s)?)
        };
        let facing =
            |f: Id<Face>, p: DVec3, s: f64| Some(natural(&carrier(f, s)?, p) * path.turn(f, s));
        // Um eine Bohrung oder einen Zapfen wandern Rundung und Fase mit deren Achse.
        let round_about = match old {
            Surface::Torus { .. } | Surface::Cone { .. } => {
                self.supports().iter().copied().find(|f| {
                    matches!(
                        carrier(*f, 0.0),
                        Some(Surface::Cylinder { .. } | Surface::Cone { .. })
                    )
                })
            }
            _ => None,
        };
        let drift = |s: f64| {
            let origin = |f: Id<Face>, s: f64| Some(carrier(f, s)?.frame().origin);
            round_about
                .and_then(|f| Some(origin(f, s)? - origin(f, 0.0)?))
                .unwrap_or(DVec3::ZERO)
        };
        match self {
            Detail::Round {
                supports: [a, b],
                center,
                across,
                sides,
            } => {
                let c = follow(*center, s, &drift, &|s| {
                    Some([
                        shifted(*a, sides[0], s)?,
                        shifted(*b, sides[1], s)?,
                        shifted_plane(across, drift(s)),
                    ])
                })?;
                match old {
                    Surface::Cylinder { frame, .. } => {
                        let axis = match (carrier(*a, s)?, carrier(*b, s)?) {
                            (Surface::Plane { frame: p }, Surface::Plane { frame: q }) => {
                                let z = p.z.cross(q.z);
                                z * z.dot(frame.z).signum()
                            }
                            _ => frame.z,
                        };
                        Some(Surface::Cylinder {
                            frame: turned(frame, c, axis)?,
                            radius: radius(s)?,
                        })
                    }
                    Surface::Torus {
                        frame,
                        major: before,
                        minor: r0,
                    } => {
                        let frame = &moved_frame(frame, drift(s));
                        let (major, z) = meridian(frame, c);
                        let minor = radius(s)?;
                        // Die Rundung liefe über die Achse hinaus.
                        if major < minor && before >= r0 {
                            return None;
                        }
                        Some(Surface::Torus {
                            frame: Frame {
                                origin: frame.origin + frame.z * z,
                                ..*frame
                            },
                            major,
                            minor,
                        })
                    }
                    _ => None,
                }
            }
            Detail::Ball {
                supports: [a, b, c],
                center,
                sides,
            } => {
                let origin = follow(*center, s, &drift, &|s| {
                    Some([
                        shifted(*a, sides[0], s)?,
                        shifted(*b, sides[1], s)?,
                        shifted(*c, sides[2], s)?,
                    ])
                })?;
                let Surface::Sphere { frame, radius } = old else {
                    return None;
                };
                Some(Surface::Sphere {
                    frame: Frame { origin, ..*frame },
                    radius: *radius,
                })
            }
            Detail::Chamfer {
                supports: [a, b],
                corner,
                contacts,
                across,
                leg,
            } => {
                let p = follow(*corner, s, &drift, &|s| {
                    Some([
                        carrier(*a, s)?,
                        carrier(*b, s)?,
                        shifted_plane(across, drift(s)),
                    ])
                })?;
                let m = across.frame().z;
                let end = |f: Id<Face>, contact: DVec3| {
                    let along = facing(f, p, s)?.cross(m).try_normalize()?;
                    // Bei s = 0 zeigt dieselbe Richtung zum alten Randpunkt.
                    let first = natural(&carrier(f, 0.0)?, *corner).cross(m);
                    Some(p + along * (leg * (contact - *corner).dot(first).signum()))
                };
                let (pa, pb) = (end(*a, contacts[0])?, end(*b, contacts[1])?);
                match old {
                    Surface::Plane { frame } => {
                        let edge = facing(*a, p, s)?.cross(facing(*b, p, s)?);
                        let z = (pb - pa).cross(edge);
                        Some(Surface::Plane {
                            frame: turned(frame, pa, z * z.dot(frame.z).signum())?,
                        })
                    }
                    Surface::Cone { frame, .. } => {
                        let frame = &moved_frame(frame, drift(s));
                        let (x, y) = (meridian(frame, pa), meridian(frame, pb));
                        let (rho, z) = if x.0 > y.0 { x } else { y };
                        Some(Surface::Cone {
                            frame: Frame {
                                origin: frame.origin + frame.z * z,
                                ..*frame
                            },
                            radius: rho,
                            slope: (y.0 - x.0) / (y.1 - x.1),
                        })
                    }
                    _ => None,
                }
            }
        }
    }
}

/// Rundung: glatt zwischen genau zwei Flächen, deren Verlängerungen sich schneiden.
fn round(
    solid: &Solid,
    id: Id<Face>,
    smooth: &[(Id<Edge>, Id<Face>)],
    tol: &Tolerance,
) -> Option<Detail> {
    let s = &solid.faces[id].surface;
    let along: Vec<_> = smooth
        .iter()
        .filter(|(e, _)| {
            let c = &solid.edges[*e].curve;
            match s {
                Surface::Cylinder { .. } => matches!(c, Curve::Line { .. }),
                Surface::Torus { frame, .. } => coaxial(c, frame, tol),
                _ => false,
            }
        })
        .collect();
    let (e, a) = **along.first()?;
    let (g, b) = **along.iter().find(|(_, f)| *f != a)?;
    if along.iter().any(|(_, f)| *f != a && *f != b) {
        return None;
    }
    let ka = middle(&solid.edges[e]);
    // Richtungen von der Mitte zu den Berührkanten und zur Fläche, im selben Schnitt.
    let (center, across, flat): (DVec3, Surface, Box<dyn Fn(DVec3) -> DVec3>) = match s {
        Surface::Cylinder { frame, .. } => {
            let (foot, _) = spoke(frame, ka)?;
            let f = *frame;
            let dir = move |p: DVec3| spoke(&f, p).map_or(DVec3::ZERO, |x| x.1);
            (foot, plane(foot, frame.z)?, Box::new(dir))
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let (_, out) = spoke(frame, ka)?;
            let (f, major, minor) = (*frame, *major, *minor);
            let dir = move |p: DVec3| {
                let (rho, z) = meridian(&f, p);
                (out * (rho - major) + f.z * z) / minor
            };
            let c = frame.origin + out * major;
            (c, plane(c, frame.z.cross(out))?, Box::new(dir))
        }
        _ => return None,
    };
    let (ua, ub) = (flat(ka), flat(middle(&solid.edges[g])));
    let inner = flat(face_probe_point(solid, id, tol)?);
    // Gegenüberliegende Berührkanten: Die Nachbarn sind parallel (Langloch).
    if (ua + ub).length() < 1e-4 || (ua - ub).length() < 1e-4 || inner.dot(ua + ub) <= 0.0 {
        return None;
    }
    let side = |f: Id<Face>| solid.faces[f].surface.implicit(center).signum();
    Some(Detail::Round {
        supports: [a, b],
        center,
        across,
        sides: [side(a), side(b)],
    })
}

/// Umschließt der Bogen eine seiner runden Stützflächen von außen (gebogenes Langloch)? So rollt er an
/// keiner Kante ab und gehört zur glatten Kette.
fn encloses(solid: &Solid, id: Id<Face>, round: &Option<Detail>) -> bool {
    let (
        Surface::Cylinder { radius, .. },
        Some(Detail::Round {
            supports, center, ..
        }),
    ) = (&solid.faces[id].surface, round)
    else {
        return false;
    };
    supports.iter().any(|f| match &solid.faces[*f].surface {
        // Berührt er sie von innen her, ist die Mitte weiter von ihrer Wand weg als ihr Radius.
        s @ Surface::Cylinder { radius: r, .. } => {
            let away = s.implicit(*center);
            radius > r && (away - radius).abs() > (away + 2.0 * r - radius).abs()
        }
        _ => false,
    })
}

/// Kugelecke: alle Nachbarn sind Rundungen mit ihrem Radius, zusammen auf drei Stützflächen.
fn ball(
    solid: &Solid,
    id: Id<Face>,
    smooth: &[(Id<Edge>, Id<Face>)],
    list: &[Option<Detail>],
) -> Option<Detail> {
    let Surface::Sphere { frame, radius } = &solid.faces[id].surface else {
        return None;
    };
    let mut on: Vec<Id<Face>> = Vec::new();
    for (_, g) in smooth {
        if (radius_of(&solid.faces[*g].surface)? - radius).abs() > 1e-6 {
            return None;
        }
        let two = supports(&list[g.index()]);
        if two.is_empty() {
            return None;
        }
        on.extend(
            two.iter()
                .filter(|f| !on.contains(f))
                .copied()
                .collect::<Vec<_>>(),
        );
    }
    let supports: [Id<Face>; 3] = on.try_into().ok()?;
    let center = frame.origin;
    Some(Detail::Ball {
        supports,
        center,
        sides: supports.map(|f| solid.faces[f].surface.implicit(center).signum()),
    })
}

/// Fase: ebener oder kegliger Streifen mit gleichen Winkeln und Schenkeln zu zwei Flächen.
fn chamfer(
    solid: &Solid,
    id: Id<Face>,
    near: &[(Id<Edge>, Id<Face>)],
    tol: &Tolerance,
) -> Option<Detail> {
    let own = &solid.faces[id];
    let sense = |f: Id<Face>| if solid.faces[f].same_sense { 1.0 } else { -1.0 };
    let mut found: Option<Detail> = None;
    for (i, (e, a)) in near.iter().enumerate() {
        for (g, b) in &near[i + 1..] {
            if a == b {
                continue;
            }
            let (ea, eb) = (&solid.edges[*e], &solid.edges[*g]);
            let (sa, sb) = (&solid.faces[*a].surface, &solid.faces[*b].surface);
            let ka = middle(ea);
            // Schnittebene quer zum Streifen und der zweite Randpunkt in ihr.
            let (m, kb) = match (&own.surface, &ea.curve, &eb.curve) {
                (
                    Surface::Plane { .. },
                    Curve::Line { dir: x, .. },
                    Curve::Line { dir: y, origin },
                ) => {
                    let planes = matches!((sa, sb), (Surface::Plane { .. }, Surface::Plane { .. }));
                    if !planes || x.cross(*y).length() > tol.angular {
                        continue;
                    }
                    (
                        *x,
                        *origin + *y * (ka - *origin).dot(*y) / y.length_squared(),
                    )
                }
                (Surface::Cone { frame, .. }, x, y)
                    if coaxial(x, frame, tol) && coaxial(y, frame, tol) =>
                {
                    let Some((_, out)) = spoke(frame, ka) else {
                        continue;
                    };
                    let (rho, z) = meridian(frame, middle(eb));
                    (frame.z.cross(out), frame.origin + out * rho + frame.z * z)
                }
                _ => continue,
            };
            let Some(across) = plane(ka, m) else { continue };
            let n = natural(&own.surface, ka) * sense(id);
            let (na, nb) = (natural(sa, ka) * sense(*a), natural(sb, kb) * sense(*b));
            let mid = (ka + kb) * 0.5;
            let bulges = [(sa, *a), (sb, *b)].map(|(s, f)| s.implicit(mid) * sense(f) < 0.0);
            if n.dot(na) < 1e-6
                || (n.dot(na) - n.dot(nb)).abs() > SAME_DOT
                || bulges[0] != bulges[1]
            {
                continue;
            }
            let Some(corner) = meet(mid, [sa, sb, &across]) else {
                continue;
            };
            let leg = corner.distance(ka);
            if (corner.distance(kb) - leg).abs() > tol.linear || leg <= tol.linear {
                continue;
            }
            // Ein zweites Paar (Deckel eines Pyramidenstumpfs): keine Fase.
            if found.is_some() {
                let two = supports(&found);
                if two.contains(a) && two.contains(b) {
                    continue;
                }
                return None;
            }
            found = Some(Detail::Chamfer {
                supports: [*a, *b],
                corner,
                contacts: [ka, kb],
                across,
                leg,
            });
        }
    }
    found
}
