//! Eine Zylinderwand versetzen, auch wenn anderswo am Körper Freiformflächen liegen, etwa die
//! Gänge eines früheren Gewindes.
//!
//! [`edit_faces`] nimmt keinen Körper mit solchen Flächen. Ein Rohr um die Achse der Wand trennt
//! deshalb das Stück mit der Wand und allem ab, was mit ihr wandert. Mehrere Wände bekommen je ein
//! Rohr und wandern gemeinsam, denn sie können sich kreuzen. Die Stücke gehen durch [`edit_faces`],
//! danach werden sie wieder mit dem übrigen Körper vereinigt.
//!
//! Das Ergebnis stimmt genau dann mit dem am ganzen Körper überein, wenn die Änderung im Rohr
//! bleibt. Dann heben sich die Schnittflächen beider Stücke beim Vereinigen vollständig auf. Bleibt
//! etwas von ihnen übrig, oder ragt das Stück aus dem Rohr, gilt der Versuch als gescheitert.

use super::ThreadFormError;
use super::build::raised;
use super::rejoin::{rejoin, same_carrier};
use super::room::LazyFace;
use super::seams::has_flanks;
use super::trimmed::{
    OWN, SEAM_ANGLE, mark, origin, own_index, points, prism, provisional, raise_cones,
    without_split_edges,
};
use super::under::resized_beside;
use crate::boolean::{BoolOp, BooleanError, boolean_cancellable, face_probe_point};
use crate::bounds::{ExactBounds, exact_bounds};
use crate::face_ops::detail::Details;
use crate::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use crate::geometry::Surface;
use crate::ids::Id;
use crate::lumps::{gather_lumps, split_lumps};
use crate::topology::{Edge, Face, FaceTag, Solid, edge_uses};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// So weit (Anteil des Radius) reicht das Rohr über die Wand und ihre Fasen hinaus. Trifft der
/// Schnitt dort ungünstig auf andere Flächen, folgen die weiteren Werte.
const REACHES: [f64; 3] = [0.3137, 0.1271, 0.7193];
/// Lage des Rohrs zwischen der Wand und einer Freiformfläche (Anteil des Abstands).
const SHARES: [f64; 3] = [0.4137, 0.2791, 0.6173];
/// Kleinerer Abstand (mm) zu einer Freiformfläche lässt dem Rohr keinen Platz.
const MIN_GAP: f64 = 0.01;
/// Marke der Stufe neben einem Stück, das stehen bleibt; `STEP` steht dafür, solange gerechnet wird.
const STEP_ROLE: &str = "Teilung";
const STEP: u64 = u64::MAX - 16;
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
    offset_marked(solid, faces, distance, has_flanks(solid), tol, cancel)
}

/// Wie [`offset_walls`]; `flanks` sagt, ob der Körper Gänge hat, falls seine Marken es nicht mehr tun.
pub(super) fn offset_marked(
    solid: &Solid,
    faces: &[Id<Face>],
    distance: f64,
    flanks: bool,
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
    let mut current = match Shift::new(&current, faces, distance, tol)?.run(&edit, tol, cancel) {
        Err(FaceOpError::Cancelled) => return Err(FaceOpError::Cancelled),
        // Mündet die Wand selbst in eine Freiformfläche, hilft kein Rohr. An Körpern ohne Gänge baut
        // [`edit_faces`] solche Nachbarn mit um.
        Err(e) if !flanks => {
            return edit(solid, faces.to_vec()).map_err(|whole| match whole {
                FaceOpError::Cancelled => whole,
                _ => e,
            });
        }
        // Grenzt die Wand an Gänge, bleiben die stehen, und sie bekommt eine Stufe.
        Err(e) => match resized_beside(&current, faces, distance, tol, cancel) {
            Err(ThreadFormError::Cancelled) => return Err(FaceOpError::Cancelled),
            done => done.map_err(|_| e)?,
        },
        moved => moved?,
    };
    finished(solid, &mut current, tol)
}

/// Gibt den Flächen von `done` die Marken ihrer Quellen in `solid` zurück, prüft und trennt den Körper.
fn finished(solid: &Solid, done: &mut Solid, tol: &Tolerance) -> Result<Vec<Solid>, FaceOpError> {
    for id in done.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let i = own_index(&done.faces[id]).ok_or_else(out_of_reach)?;
        done.faces[id].tag = solid.faces[solid.faces.nth(i)].tag.clone();
    }
    validate_with(done, tol).map_err(|e| FaceOpError::Unsupported(e.to_string()))?;
    Ok(split_lumps(done, tol))
}

/// Wie [`offset_walls`], aber ein nicht gewähltes Stück einer quer geteilten Wand bleibt, wie es ist
/// (in Fusion gemessen, T-D5). [`edit_faces`] führt solche Stücke zusammen und versetzt sie gemeinsam;
/// deshalb kommt dort, wo das Stück liegt, danach der alte Körper wieder hinein. Dazwischen bleibt
/// eine Stufe. Schräg geteilte Wände wandern weiter ganz. Am glatten Rest neben Gängen ist deren Spitze
/// das andere Stück; geht es dort so nicht, hilft [`resized_beside`].
pub fn offset_wall_parts(
    solid: &Solid,
    faces: &[Id<Face>],
    distance: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let failed = match offset_parts(solid, faces, distance, tol, cancel) {
        Err(e) if e != FaceOpError::Cancelled && has_flanks(solid) => e,
        done => return done,
    };
    let never = AtomicBool::new(false);
    let mut body = solid.clone();
    mark(&mut body, |i, _| Some(provisional(OWN, i)));
    raise_cones(&mut body);
    match resized_beside(&body, faces, distance, tol, cancel.unwrap_or(&never)) {
        Err(ThreadFormError::Cancelled) => Err(FaceOpError::Cancelled),
        Err(_) => Err(failed),
        Ok(mut done) => finished(solid, &mut done, tol),
    }
}

fn offset_parts(
    solid: &Solid,
    faces: &[Id<Face>],
    distance: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let moves = distance.is_finite() && distance.abs() > tol.linear;
    let kept = if moves {
        kept_parts(solid, faces, tol)
    } else {
        Vec::new()
    };
    if kept.is_empty() {
        return offset_walls(solid, faces, distance, tol, cancel);
    }
    let never = AtomicBool::new(false);
    let stop = cancel.unwrap_or(&never);
    let mut before = solid.clone();
    mark(&mut before, |i, _| Some(provisional(OWN, i)));
    raise_cones(&mut before);
    let moved = gather_lumps(&offset_walls(&before, faces, distance, tol, cancel)?);
    let mut first = None;
    for (reach, share) in REACHES.into_iter().zip(SHARES) {
        if stop.load(Ordering::Relaxed) {
            return Err(FaceOpError::Cancelled);
        }
        let with =
            |moved, part: &KeptPart| part.restore(&before, &moved, [reach, share], tol, stop);
        match kept.iter().try_fold(moved.clone(), with) {
            Ok(mut done) => {
                for id in done.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
                    done.faces[id].tag = match own_index(&done.faces[id]) {
                        Some(i) => solid.faces[solid.faces.nth(i)].tag.clone(),
                        None => Some(FaceTag {
                            origin: 0,
                            role: STEP_ROLE.into(),
                        }),
                    };
                }
                validate_with(&done, tol).map_err(|e| FaceOpError::Unsupported(e.to_string()))?;
                return Ok(split_lumps(&done, tol));
            }
            Err(FaceOpError::Cancelled) => return Err(FaceOpError::Cancelled),
            Err(e) => first = first.or(Some(e)),
        }
    }
    Err(first.unwrap_or_else(out_of_reach))
}

/// Zwei Nachbarn und die Kanten zwischen ihnen.
type Border = ([Id<Face>; 2], Vec<Id<Edge>>);

/// Nicht gewählte Stücke einer Wand, die aneinanderstoßen und stehen bleiben.
struct KeptPart {
    faces: Vec<Id<Face>>,
    /// Das gewählte Stück daneben; seine Marke bekommt, was nach dem Versetzen übrig bleibt.
    beside: Id<Face>,
    tube: Tube,
    /// Höhen (im Rahmen des Rohrs), an denen das gewählte Stück anschließt.
    cuts: [Option<f64>; 2],
}

/// Die stehen bleibenden Stücke der Wände `chosen`: gleicher Zylinder, gleiche Seite, durch einen
/// Kreis quer zur Achse von einem gewählten getrennt.
fn kept_parts(solid: &Solid, chosen: &[Id<Face>], tol: &Tolerance) -> Vec<KeptPart> {
    let same_wall = |a: Id<Face>, b: Id<Face>| {
        let (a, b) = (&solid.faces[a], &solid.faces[b]);
        let (Surface::Cylinder { frame, radius: r }, Surface::Cylinder { radius: s, .. }) =
            (&a.surface, &b.surface)
        else {
            return false;
        };
        a.same_sense == b.same_sense
            && (r - s).abs() <= tol.linear
            && around(&b.surface, frame, tol)
    };
    // Grenzen zwischen Stücken derselben Wand: beide Flächen und die Kanten dazwischen.
    let mut borders: Vec<Border> = Vec::new();
    for ((edge, _), used) in solid.edges.iter().zip(edge_uses(solid).iter()) {
        let [a, b] = used[..] else { continue };
        if a.0 == b.0 || !same_wall(a.0, b.0) {
            continue;
        }
        let pair = [a.0.min(b.0), a.0.max(b.0)];
        match borders.iter_mut().find(|(p, _)| *p == pair) {
            Some((_, edges)) => edges.push(edge),
            None => borders.push((pair, vec![edge])),
        }
    }
    // Höhe der Grenze im Rahmen von `axis`, wenn sie quer zur Achse läuft und die Stücke auf
    // verschiedenen Seiten liegen.
    let height = |pair: &[Id<Face>; 2], edges: &[Id<Edge>], axis: &Frame| {
        let all = edges.iter().flat_map(|e| points(&solid.edges[*e], 4));
        let z: Vec<f64> = all.map(|p| axis.to_local(p).z).collect();
        let level = z.iter().all(|x| (x - z[0]).abs() <= tol.linear);
        let [a, b] = pair.map(|f| Zone::of(solid, f, axis, tol).z);
        let near = |x: f64| (x - z[0]).abs() <= tol.linear;
        (level && (near(a[1]) && near(b[0]) || near(b[1]) && near(a[0]))).then_some(z[0])
    };
    let details = Details::find(solid, tol);
    let mut out: Vec<KeptPart> = Vec::new();
    let mut seen: HashSet<Id<Face>> = chosen.iter().copied().collect();
    for beside in chosen {
        let Surface::Cylinder { frame: axis, .. } = solid.faces[*beside].surface else {
            continue;
        };
        for start in neighbours(&borders, *beside) {
            if seen.contains(&start) {
                continue;
            }
            // Alles, was ohne ein gewähltes Stück dazwischen zusammenhängt.
            let mut part = vec![start];
            let mut level = true;
            let mut at = 0;
            while at < part.len() {
                for next in neighbours(&borders, part[at]) {
                    if !chosen.contains(&next) && !part.contains(&next) {
                        part.push(next);
                    }
                }
                at += 1;
            }
            seen.extend(&part);
            let range = part.iter().map(|f| Zone::of(solid, *f, &axis, tol));
            let Some(range) = range.reduce(Zone::joined) else {
                continue;
            };
            let mut cuts = [None; 2];
            for (pair, edges) in &borders {
                let mixed = pair.iter().filter(|f| chosen.contains(f)).count() == 1
                    && pair.iter().any(|f| part.contains(f));
                if !mixed {
                    continue;
                }
                match height(pair, edges, &axis) {
                    Some(z) if (z - range.z[0]).abs() <= tol.linear => cuts[0] = Some(z),
                    Some(z) if (z - range.z[1]).abs() <= tol.linear => cuts[1] = Some(z),
                    _ => level = false,
                }
            }
            if !level {
                continue;
            }
            let tube = Tube::new(solid, &details, start, &mut Vec::new(), 0.0, tol);
            let Some(mut tube) = tube else { continue };
            tube.moving = part
                .iter()
                .filter_map(|f| Tube::new(solid, &details, *f, &mut Vec::new(), 0.0, tol))
                .map(|t| t.moving)
                .fold(tube.moving, Zone::joined);
            // Höhen zählen ab jetzt im Rahmen des Rohrs.
            let cuts = cuts.map(|z| Some(tube.axis.to_local(axis.point(0.0, 0.0, z?)).z));
            let flipped = tube.axis.z.dot(axis.z) < 0.0;
            out.push(KeptPart {
                faces: part,
                beside: *beside,
                tube,
                cuts: if flipped { [cuts[1], cuts[0]] } else { cuts },
            });
        }
    }
    out
}

/// Die Stücke, die an `face` grenzen.
fn neighbours(borders: &[Border], face: Id<Face>) -> impl Iterator<Item = Id<Face>> {
    borders.iter().filter_map(move |([a, b], _)| {
        if *a == face {
            Some(*b)
        } else {
            (*b == face).then_some(*a)
        }
    })
}

impl KeptPart {
    /// `moved` mit dem alten Stück aus `before`.
    fn restore(
        &self,
        before: &Solid,
        moved: &Solid,
        [reach, share]: [f64; 2],
        tol: &Tolerance,
        cancel: &AtomicBool,
    ) -> Result<Solid, FaceOpError> {
        let mut zone = self.tube.zone(reach * self.tube.radius, share)?;
        zone.r[0] = 0.0;
        for i in 0..2 {
            zone.z[i] = self.cuts[i].unwrap_or(zone.z[i]);
        }
        let region = self.tube.body(&zone, tol)?;
        let mut rest = boolean_cancellable(moved, &region, BoolOp::Difference, tol, cancel)?;
        // Beim Versetzen sind beide Stücke eine Fläche geworden; der Rest gehört zum gewählten.
        let own = |i: usize| self.faces.iter().any(|f| f.index() == i);
        for id in rest.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            if own_index(&rest.faces[id]).is_some_and(own) {
                rest.faces[id].tag = Some(provisional(OWN, self.beside.index()));
            }
        }
        let part = boolean_cancellable(before, &region, BoolOp::Intersection, tol, cancel)?;
        let mut united = boolean_cancellable(&rest, &part, BoolOp::Union, tol, cancel)?;
        // Neu ist nur die Stufe.
        let axis = &self.tube.axis;
        let at_cut = |f: &Face| {
            matches!(&f.surface, Surface::Plane { frame }
            if frame.z.cross(axis.z).length() <= 1e-9
                && self.cuts.iter().flatten().any(|z| {
                    (axis.to_local(frame.origin).z - z).abs() <= tol.linear
                }))
        };
        for id in united.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            if own_index(&united.faces[id]).is_some() || origin(&united, id) == Some(STEP) {
                continue;
            }
            if !at_cut(&united.faces[id]) {
                return Err(out_of_reach());
            }
            united.faces[id].tag = Some(provisional(STEP, 0));
        }
        let whole = rejoin(united, tol, &|a, b| {
            own_index(a).is_some() && own_index(a) == own_index(b)
        });
        Ok(without_split_edges(whole, before, tol))
    }
}

/// Flächen, die kein abgetrenntes Stück haben darf.
fn is_foreign(f: &Face) -> bool {
    is_freeform(f) || f.surface.is_elliptic()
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
            // Ihnen weicht das Rohr nur aus; träfe es sie doch, lehnte [`edit_faces`] das Stück ab.
            _ if is_foreign(face) => true,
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

    /// Liegt der Punkt (im Rahmen der Achse) im Rohr oder auf seiner Wand?
    fn holds(&self, local: DVec3, tol: &Tolerance) -> bool {
        let slack = 10.0 * tol.linear;
        let within = |x: f64, [a, b]: [f64; 2]| x >= a - slack && x <= b + slack;
        within(local.truncate().length(), self.r) && within(local.z, self.z)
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

/// Rohr um Wände, die auf derselben Achse aneinanderstoßen oder über glatte Übergänge verbunden sind.
struct Tube {
    axis: Frame,
    radius: f64,
    /// Alles, was wandert, vorher und nachher.
    moving: Zone,
    /// Flächen, denen das Rohr ausweicht.
    foreign: Vec<Zone>,
}

impl Tube {
    /// Rohr um die Wand `start`; nimmt die Wände aus `todo`, die es umfasst.
    fn new(
        solid: &Solid,
        details: &Details,
        start: Id<Face>,
        todo: &mut Vec<Id<Face>>,
        distance: f64,
        tol: &Tolerance,
    ) -> Option<Tube> {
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
        todo.retain(|id| *id != start);
        while let Some(i) = todo.iter().position(|id| {
            moved.contains(id)
                || around(&solid.faces[*id].surface, &axis, tol) && touches(zone(*id).z, heights)
        }) {
            let next = todo.swap_remove(i);
            let z = zone(next).z;
            heights = [heights[0].min(z[0]), heights[1].max(z[1])];
            walls.push(next);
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
        let foreign = solid.faces.iter().filter(|(_, f)| is_foreign(f));
        Some(Tube {
            axis,
            radius,
            moving: Zone {
                r: [(moving.r[0] + closer).max(0.0), moving.r[1] + farther],
                z: [moving.z[0] - by, moving.z[1] + by],
            },
            foreign: foreign.map(|(id, _)| zone(id)).collect(),
        })
    }

    /// So groß wird das Rohr: um `reach` weiter als alles, was wandert, aber neben den fremden Flächen.
    fn zone(&self, reach: f64, share: f64) -> Result<Zone, FaceOpError> {
        let inner = &self.moving;
        let mut zone = Zone {
            r: [0.0, inner.r[1] + reach],
            z: [inner.z[0] - reach, inner.z[1] + reach],
        };
        for other in &self.foreign {
            zone.avoid(other, inner, share)?;
        }
        Ok(zone)
    }

    fn body(&self, zone: &Zone, tol: &Tolerance) -> Result<Solid, FaceOpError> {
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

/// Die Rohre `tubes` als ein Körper. Nur solche, die sich berühren können, werden vereinigt.
fn joined(tubes: Vec<Solid>, tol: &Tolerance, cancel: &AtomicBool) -> Result<Solid, FaceOpError> {
    let mut apart: Vec<(Solid, ExactBounds)> = Vec::new();
    for tube in tubes {
        let mut all = tube;
        let mut bounds = exact_bounds(&all, &[], tol).ok_or_else(out_of_reach)?;
        while let Some(i) = apart.iter().position(|(_, b)| {
            b.min.cmple(bounds.max + 1.0).all() && bounds.min.cmple(b.max + 1.0).all()
        }) {
            let (other, _) = apart.swap_remove(i);
            all = boolean_cancellable(&other, &all, BoolOp::Union, tol, cancel)?;
            bounds = exact_bounds(&all, &[], tol).ok_or_else(out_of_reach)?;
        }
        apart.push((all, bounds));
    }
    let lumps: Vec<Solid> = apart.into_iter().map(|(s, _)| s).collect();
    Ok(gather_lumps(&lumps))
}

/// Alle gewählten Wände mit ihren Rohren.
struct Shift<'a> {
    solid: &'a Solid,
    /// Nummern der gewählten Flächen.
    chosen: HashSet<usize>,
    tubes: Vec<Tube>,
}

impl<'a> Shift<'a> {
    fn new(
        solid: &'a Solid,
        faces: &[Id<Face>],
        distance: f64,
        tol: &Tolerance,
    ) -> Result<Shift<'a>, FaceOpError> {
        let details = Details::find(solid, tol);
        let mut todo = faces.to_vec();
        let mut tubes = Vec::new();
        while let Some(start) = todo.first().copied() {
            let tube = Tube::new(solid, &details, start, &mut todo, distance, tol);
            tubes.push(tube.ok_or_else(out_of_reach)?);
        }
        Ok(Shift {
            solid,
            chosen: faces.iter().map(|f| f.index()).collect(),
            tubes,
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
            match self.attempt(reach, share, edit, tol, cancel) {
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
        // Verschieden große Rohre: Gleich dicke, die sich kreuzen, berührten sich nur.
        let sizes = (0..7).map(|k| 1.0 + 0.0371 * f64::from(k)).cycle();
        let zones: Vec<(&Tube, Zone)> = self
            .tubes
            .iter()
            .zip(sizes)
            .map(|(t, size)| Ok((t, t.zone(reach * size * t.radius, share)?)))
            .collect::<Result<_, FaceOpError>>()?;
        let tubes = zones.iter().map(|(t, zone)| t.body(zone, tol));
        let region = joined(tubes.collect::<Result<_, _>>()?, tol, cancel)?;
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
        let held = |p: DVec3| {
            zones
                .iter()
                .any(|(t, zone)| zone.holds(t.axis.to_local(p), tol))
        };
        let inside = moved
            .edges
            .iter()
            .all(|(_, e)| points(e, SAMPLES).into_iter().all(held));
        if !inside {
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
        // Was schon beim Versetzen oder vorher zerfiel, zerfällt auch ohne Freiformflächen.
        let known = split_faces(&moved);
        if split_faces(&whole)
            .iter()
            .any(|(i, n)| known.get(i).is_none_or(|k| n > k))
        {
            return Err(FaceOpError::Unsupported(tr!("kernel-face-op-left-split")));
        }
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

/// Nummern der Flächen, deren Teile noch aneinanderstoßen, mit der Zahl der Kanten dazwischen.
fn split_faces(solid: &Solid) -> HashMap<usize, usize> {
    let number = |f: Id<Face>| own_index(&solid.faces[f]);
    let mut out = HashMap::new();
    for uses in edge_uses(solid).iter() {
        if let [a, b] = uses[..]
            && a.0 != b.0
            && number(a.0) == number(b.0)
            && let Some(i) = number(a.0)
        {
            *out.entry(i).or_default() += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::make_cylinder;

    /// Der Mantel stößt an Boden und Deckel. Tragen Mantel und Deckel dieselbe Nummer, gelten sie als
    /// Teile einer Fläche.
    #[test]
    fn faces_that_stay_split_are_counted() {
        let mut s = make_cylinder(5.0, 10.0, &Tolerance::default()).unwrap();
        mark(&mut s, |i, _| Some(provisional(OWN, i)));
        assert!(split_faces(&s).is_empty());
        let is_wall = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
        let wall = s.faces.iter().find(|(_, f)| is_wall(f)).unwrap().0;
        let lids = s.faces.iter().filter(|(_, f)| !is_wall(f));
        let lids: Vec<_> = lids.map(|(id, _)| id).collect();
        for (n, lid) in lids.into_iter().enumerate() {
            s.faces[lid].tag = s.faces[wall].tag.clone();
            let split = split_faces(&s);
            assert_eq!(split, HashMap::from([(wall.index(), n + 1)]));
        }
    }
}
