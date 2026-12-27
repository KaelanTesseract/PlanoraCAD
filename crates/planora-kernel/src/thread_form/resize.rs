//! Eine Zylinderwand versetzen, auch wenn anderswo am Körper Freiformflächen liegen, etwa die
//! Gänge eines früheren Gewindes.
//!
//! [`edit_faces`] nimmt keinen Körper mit solchen Flächen. Ein Rohr um die Achse der Wand trennt
//! deshalb das Stück mit der Wand und allem ab, was mit ihr wandert. Dieses Stück geht durch
//! [`edit_faces`], danach werden beide wieder vereinigt.
//!
//! Das Ergebnis stimmt genau dann mit dem am ganzen Körper überein, wenn die Änderung im Rohr
//! bleibt. Dann heben sich die Schnittflächen beider Stücke beim Vereinigen vollständig auf. Bleibt
//! etwas von ihnen übrig, oder ragt das Stück aus dem Rohr, gilt der Versuch als gescheitert.

use super::build::raised;
use super::rejoin::{rejoin, same_carrier};
use super::room::LazyFace;
use super::trimmed::{
    OWN, SEAM_ANGLE, mark, origin, own_index, points, prism, provisional, raise_cones,
    without_split_edges,
};
use crate::boolean::{BoolOp, BooleanError, boolean_cancellable, face_probe_point};
use crate::face_ops::detail::Details;
use crate::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use crate::geometry::Surface;
use crate::ids::Id;
use crate::lumps::{gather_lumps, split_lumps};
use crate::topology::{Face, Solid};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// So weit (Anteil des Radius) reicht das Rohr über die Wand und ihre Fasen hinaus. Trifft der
/// Schnitt dort ungünstig auf andere Flächen, folgen die weiteren Werte.
const REACHES: [f64; 3] = [0.3137, 0.1271, 0.7193];
/// Lage des Rohrs zwischen der Wand und einer Freiformfläche (Anteil des Abstands).
const SHARES: [f64; 3] = [0.4137, 0.2791, 0.6173];
/// Kleinerer Abstand (mm) zu einer Freiformfläche lässt dem Rohr keinen Platz.
const MIN_GAP: f64 = 0.01;
/// Stützpunkte je Kante bei der Suche nach der Ausdehnung einer Fläche.
const SAMPLES: u32 = 64;

/// Versetzt Zylinderwände wie [`edit_faces`] um `distance`, positiv aus dem Körper heraus. Anders
/// als dort dürfen abseits der Wände Freiformflächen liegen; sie bleiben, wie sie sind.
pub fn offset_walls(
    solid: &Solid,
    faces: &[Id<Face>],
    distance: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let edit = |solid: &Solid, faces: Vec<Id<Face>>| {
        let change = FaceChange::Offset(distance);
        edit_faces(solid, &FaceEdit { faces, change }, tol, cancel)
    };
    let is_wall = |f: &Id<Face>| {
        let face = solid.faces.get(*f);
        face.is_some_and(|f| matches!(f.surface, Surface::Cylinder { .. }))
    };
    let moves = distance.is_finite() && distance.abs() > tol.linear;
    let special = solid.faces.iter().any(|(_, f)| is_freeform(f));
    if !special || !moves || faces.is_empty() || !faces.iter().all(is_wall) {
        return edit(solid, faces.to_vec());
    }
    let never = AtomicBool::new(false);
    let cancel = cancel.unwrap_or(&never);
    let mut current = solid.clone();
    mark(&mut current, |i, _| Some(provisional(OWN, i)));
    raise_cones(&mut current);
    let mut todo: HashSet<usize> = faces.iter().map(|f| f.index()).collect();
    while let Some(first) = todo.iter().min().copied() {
        let details = Details::find(&current, tol);
        let Some(shift) = Shift::new(&current, &details, first, &todo, distance, tol) else {
            // Der vorige Schritt hat die Fläche aufgebraucht.
            todo.remove(&first);
            continue;
        };
        todo.retain(|i| !shift.chosen.contains(i));
        current = shift.run(&edit, tol, cancel)?;
    }
    for id in current.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let i = own_index(&current.faces[id]).ok_or_else(out_of_reach)?;
        current.faces[id].tag = solid.faces[Id::from_index(i)].tag.clone();
    }
    validate_with(&current, tol).map_err(|e| FaceOpError::Unsupported(e.to_string()))?;
    Ok(split_lumps(&current, tol))
}

fn is_freeform(f: &Face) -> bool {
    matches!(f.surface, Surface::Nurbs(_))
}

fn beside_freeform() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-beside-freeform"))
}

fn out_of_reach() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-out-of-reach"))
}

/// Bereich um eine Achse: Abstände von ihr und Höhen.
#[derive(Clone, Copy, Debug)]
struct Zone {
    r: [f64; 2],
    z: [f64; 2],
}

impl Zone {
    /// Ausdehnung der Fläche um die Achse von `axis`.
    fn of(solid: &Solid, face: Id<Face>, axis: &Frame, tol: &Tolerance) -> Zone {
        let face = &solid.faces[face];
        let mut zone = Zone {
            r: [f64::INFINITY, 0.0],
            z: [f64::INFINITY, f64::NEG_INFINITY],
        };
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for he in std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|lp| &lp.half_edges)
        {
            for p in points(&solid.edges[he.edge], SAMPLES) {
                let local = axis.to_local(p);
                (lo, hi) = (lo.min(local), hi.max(local));
                let r = local.truncate().length();
                zone.r = [zone.r[0].min(r), zone.r[1].max(r)];
                zone.z = [zone.z[0].min(local.z), zone.z[1].max(local.z)];
            }
        }
        // Läuft die Fläche um die Achse oder an ihr entlang, liegt ihr kleinster Abstand am Rand. Jede
        // andere kommt ihr zwischen den Rändern höchstens um die halbe Größe näher.
        let along = match &face.surface {
            Surface::Plane { frame } => frame.z.dot(axis.z).abs() <= 1e-9,
            Surface::Cylinder { frame, .. } => frame.z.cross(axis.z).length() <= 1e-9,
            // Gänge: Grund und Spitze laufen bis an ihre Ränder.
            Surface::Nurbs(_) => true,
            s => around(s, axis, tol),
        };
        if !along {
            zone.r[0] = (zone.r[0] - 0.5 * (hi - lo).length()).max(0.0);
        }
        zone
    }

    fn joined(self, other: Zone) -> Zone {
        Zone {
            r: [self.r[0].min(other.r[0]), self.r[1].max(other.r[1])],
            z: [self.z[0].min(other.z[0]), self.z[1].max(other.z[1])],
        }
    }

    fn overlaps(&self, other: &Zone) -> bool {
        let apart = |a: [f64; 2], b: [f64; 2]| a[1] <= b[0] || b[1] <= a[0];
        !apart(self.r, other.r) && !apart(self.z, other.z)
    }

    /// Weicht der Freiformfläche `other` aus, ohne `inner` anzuschneiden: an der Seite mit dem
    /// meisten Platz.
    fn avoid(&mut self, other: &Zone, inner: &Zone, share: f64) -> Result<(), FaceOpError> {
        if !self.overlaps(other) {
            return Ok(());
        }
        let gaps = [
            inner.r[0] - other.r[1],
            other.r[0] - inner.r[1],
            inner.z[0] - other.z[1],
            other.z[0] - inner.z[1],
        ];
        let side = (0..4)
            .max_by(|a, b| gaps[*a].total_cmp(&gaps[*b]))
            .unwrap_or(0);
        if gaps[side] < MIN_GAP {
            return Err(beside_freeform());
        }
        let by = share * gaps[side];
        match side {
            0 => self.r[0] = inner.r[0] - by,
            1 => self.r[1] = inner.r[1] + by,
            2 => self.z[0] = inner.z[0] - by,
            _ => self.z[1] = inner.z[1] + by,
        }
        Ok(())
    }

    /// Liegt das Stück ganz im Rohr?
    fn holds(&self, solid: &Solid, axis: &Frame, tol: &Tolerance) -> bool {
        solid.edges.iter().all(|(_, e)| {
            points(e, SAMPLES).into_iter().all(|p| {
                let local = axis.to_local(p);
                let r = local.truncate().length();
                let within = |x: f64, [a, b]: [f64; 2]| {
                    x >= a - 10.0 * tol.linear && x <= b + 10.0 * tol.linear
                };
                within(r, self.r) && within(local.z, self.z)
            })
        })
    }
}

/// Läuft die Fläche um die Achse?
fn around(s: &Surface, axis: &Frame, tol: &Tolerance) -> bool {
    let frame = match s {
        Surface::Cylinder { frame, .. }
        | Surface::Cone { frame, .. }
        | Surface::Torus { frame, .. } => frame,
        _ => return false,
    };
    frame.z.cross(axis.z).length() <= 1e-9
        && axis.to_local(frame.origin).truncate().length() <= tol.linear
}

/// Versetzt die genannten Flächen eines Körpers ohne Freiformflächen.
type Edit<'a> = &'a dyn Fn(&Solid, Vec<Id<Face>>) -> Result<Vec<Solid>, FaceOpError>;

/// Wände, die zusammen wandern: auf derselben Achse aneinander oder über glatte Übergänge
/// verbunden.
struct Shift<'a> {
    solid: &'a Solid,
    axis: Frame,
    radius: f64,
    /// Nummern der gewählten Flächen darin.
    chosen: HashSet<usize>,
    /// Alles, was wandert, vorher und nachher.
    moving: Zone,
    freeform: Vec<Zone>,
}

impl<'a> Shift<'a> {
    fn new(
        solid: &'a Solid,
        details: &Details,
        first: usize,
        todo: &HashSet<usize>,
        distance: f64,
        tol: &Tolerance,
    ) -> Option<Shift<'a>> {
        let index = |id: Id<Face>| own_index(&solid.faces[id]);
        let candidates: Vec<Id<Face>> = solid
            .faces
            .iter()
            .map(|(id, _)| id)
            .filter(|id| index(*id).is_some_and(|i| todo.contains(&i)))
            .collect();
        let start = *candidates.iter().find(|id| index(**id) == Some(first))?;
        let Surface::Cylinder {
            frame: axis,
            radius,
        } = solid.faces[start].surface
        else {
            return None;
        };
        let zone = |id: Id<Face>| Zone::of(solid, id, &axis, tol);
        let touches = |a: [f64; 2], b: [f64; 2]| {
            a[0] <= b[1] + 10.0 * tol.linear && b[0] <= a[1] + 10.0 * tol.linear
        };
        let mut walls = vec![start];
        let mut moved = details.moved_with(&walls);
        let mut heights = zone(start).z;
        loop {
            let next = candidates.iter().find(|id| {
                let beside = || {
                    around(&solid.faces[**id].surface, &axis, tol) && touches(zone(**id).z, heights)
                };
                !walls.contains(id) && (moved.contains(id) || beside())
            });
            let Some(next) = next else { break };
            let z = zone(*next).z;
            heights = [heights[0].min(z[0]), heights[1].max(z[1])];
            walls.push(*next);
            moved = details.moved_with(&walls);
        }
        // Fasen und Rundungen, die an einer wandernden Fläche hängen, und Nachbarn, die mit der Wand
        // zu einer Fläche verschmelzen.
        let inward = !solid.faces[start].same_sense;
        let new = radius + if inward { -distance } else { distance };
        let merges = |f: &Face| {
            f.same_sense != inward
                && around(&f.surface, &axis, tol)
                && matches!(f.surface, Surface::Cylinder { radius, .. }
                    if (radius - new).abs() <= 10.0 * tol.linear)
        };
        let follows = |id: Id<Face>| {
            let detail = details.get(id);
            detail.is_some_and(|d| d.supports().iter().any(|s| moved.contains(s)))
        };
        let along = solid.faces.iter().filter(|(id, f)| {
            moved.contains(id) || follows(*id) || (merges(f) && touches(zone(*id).z, heights))
        });
        let moving = along.map(|(id, _)| zone(id)).reduce(Zone::joined)?;
        // Fasen rücken so weit wie die Wand. Was nicht um die Achse läuft, wandert auch zu ihr hin oder
        // von ihr weg.
        let by = 2.0 * distance.abs();
        let turns = |id: &Id<Face>| around(&solid.faces[*id].surface, &axis, tol);
        let [closer, farther] = if moved.iter().all(turns) {
            [(new - radius).min(0.0), (new - radius).max(0.0)]
        } else {
            [-by, by]
        };
        Some(Shift {
            solid,
            axis,
            radius,
            chosen: walls.iter().filter_map(|id| index(*id)).collect(),
            moving: Zone {
                r: [(moving.r[0] + closer).max(0.0), moving.r[1] + farther],
                z: [moving.z[0] - by, moving.z[1] + by],
            },
            freeform: solid
                .faces
                .iter()
                .filter(|(_, f)| is_freeform(f))
                .map(|(id, _)| zone(id))
                .collect(),
        })
    }

    fn run(
        &self,
        edit: Edit<'_>,
        tol: &Tolerance,
        cancel: &AtomicBool,
    ) -> Result<Solid, FaceOpError> {
        let mut first = None;
        for (reach, share) in REACHES.into_iter().zip(SHARES) {
            if cancel.load(Ordering::Relaxed) {
                return Err(FaceOpError::Cancelled);
            }
            match self.attempt(reach * self.radius, share, edit, tol, cancel) {
                Ok(solid) => return Ok(solid),
                Err(FaceOpError::Cancelled) => return Err(FaceOpError::Cancelled),
                Err(e) => first = first.or(Some(e)),
            }
        }
        Err(first.unwrap_or_else(out_of_reach))
    }

    fn attempt(
        &self,
        reach: f64,
        share: f64,
        edit: Edit<'_>,
        tol: &Tolerance,
        cancel: &AtomicBool,
    ) -> Result<Solid, FaceOpError> {
        let inner = &self.moving;
        let mut zone = Zone {
            r: [0.0, inner.r[1] + reach],
            z: [inner.z[0] - reach, inner.z[1] + reach],
        };
        for other in &self.freeform {
            zone.avoid(other, inner, share)?;
        }
        let region = self.tube(&zone, tol)?;
        let part = |op: BoolOp| match boolean_cancellable(self.solid, &region, op, tol, cancel) {
            Err(BooleanError::EmptyResult) => Ok(None),
            part => Ok::<_, FaceOpError>(Some(part?)),
        };
        let work = part(BoolOp::Intersection)?.ok_or_else(out_of_reach)?;
        let rest = part(BoolOp::Difference)?;
        let chosen = work
            .faces
            .iter()
            .filter(|(_, f)| own_index(f).is_some_and(|i| self.chosen.contains(&i)));
        let moved = gather_lumps(&edit(&work, chosen.map(|(id, _)| id).collect())?);
        if !zone.holds(&moved, &self.axis, tol) {
            return Err(out_of_reach());
        }
        let Some(mut rest) = rest else {
            return Ok(moved);
        };
        let merged = follow_merged(&work, &moved, &mut rest, tol);
        let united = boolean_cancellable(&moved, &rest, BoolOp::Union, tol, cancel)?;
        if united
            .faces
            .iter()
            .any(|(id, _)| origin(&united, id) != Some(OWN))
        {
            return Err(out_of_reach());
        }
        let whole = rejoin(united, tol, &|a, b| own_index(a) == own_index(b));
        let mut whole = without_split_edges(whole, self.solid, tol);
        self.name_merged(&mut whole, &merged, tol);
        Ok(whole)
    }

    /// Welche Marke zusammengeführte Flächen behalten, hinge sonst vom Rohr ab. Wie in [`edit_faces`]
    /// zählt der Prüfpunkt der ganzen Fläche; Bezüge bleiben so dieselben wie ohne Freiformflächen.
    fn name_merged(&self, whole: &mut Solid, merged: &[[usize; 2]], tol: &Tolerance) {
        for id in whole.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let Some(own) = own_index(&whole.faces[id]) else {
                continue;
            };
            let twins = merged.iter().filter(|[_, kept]| *kept == own);
            let twins: Vec<usize> = twins.map(|[lost, _]| *lost).collect();
            if twins.is_empty() {
                continue;
            }
            let Some(p) = face_probe_point(whole, id, tol) else {
                continue;
            };
            let old = self.solid.faces.iter().find(|(old, f)| {
                own_index(f).is_some_and(|i| i == own || twins.contains(&i))
                    && LazyFace::new(self.solid, *old).covers(p, tol)
            });
            if let Some((_, old)) = old {
                whole.faces[id].tag = old.tag.clone();
            }
        }
    }

    fn tube(&self, zone: &Zone, tol: &Tolerance) -> Result<Solid, FaceOpError> {
        let base = raised(&self.axis, zone.z[0]);
        let (sin, cos) = SEAM_ANGLE.sin_cos();
        let frame = Frame {
            x: base.x * cos + base.y * sin,
            y: base.y * cos - base.x * sin,
            ..base
        };
        let mut radii = vec![zone.r[1]];
        radii.extend((zone.r[0] > 0.0).then_some(zone.r[0]));
        prism(radii, &frame, zone.z[1] - zone.z[0], tol)
            .map_err(|e| FaceOpError::Unsupported(e.to_string()))
    }
}

/// [`edit_faces`] führt Flächen zusammen, die nur geteilt waren. Ihre Teile außerhalb des Rohrs
/// bekommen dieselbe Marke, damit auch sie eine Fläche werden, wie am Körper ohne Freiformflächen.
/// Gibt je verlorener Fläche ihre Nummer und die der gebliebenen zurück.
fn follow_merged(
    before: &Solid,
    after: &Solid,
    rest: &mut Solid,
    tol: &Tolerance,
) -> Vec<[usize; 2]> {
    let mut merged = Vec::new();
    let left: HashSet<usize> = after
        .faces
        .iter()
        .filter_map(|(_, f)| own_index(f))
        .collect();
    for (_, lost) in before.faces.iter() {
        let Some(i) = own_index(lost).filter(|i| !left.contains(i)) else {
            continue;
        };
        let twin = before.faces.iter().find_map(|(_, f)| {
            let j = own_index(f).filter(|j| left.contains(j))?;
            same_carrier(lost, f, tol).then_some(j)
        });
        if let Some(j) = twin {
            merged.push([i, j]);
            mark(rest, |_, tag| match tag {
                Some(t) if *t == provisional(OWN, i) => Some(provisional(OWN, j)),
                tag => tag.clone(),
            });
        }
    }
    merged
}
