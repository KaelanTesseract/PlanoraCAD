//! Der Schnitt selbst: Stück mit der Wand abtrennen, Wand wegrücken, schneiden, wieder vereinigen.

use super::parts::{
    core, mark, origin, own_index, prism, provisional, raise_cones, rejoined, same_plane, source,
    without_split_edges,
};
use super::wall::{CutWall, SAMPLES, Surroundings, edge_heights, face_heights, points};
use super::{CREST, CUT, OWN, from_boolean, trim};
use crate::boolean::{
    BoolOp, BooleanError, Location, boolean_cancellable, solid_contains, solid_faces,
};
use crate::bounds::exact_bounds;
use crate::face_merge::merge_same_faces;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::lumps::{gather_lumps, split_lumps};
use crate::thread_form::build::{CREST_ROLE, END_ROLE, raised, tag};
use crate::thread_form::insert::SmoothWall;
use crate::thread_form::profile::MIN_SIZE;
use crate::thread_form::room::{LazyFace, Room};
use crate::thread_form::{ThreadForm, ThreadFormError};
use crate::topology::{Face, Solid, edge_uses};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// So weit (Anteil des Radius) reicht der Schnitt über die weggerückte Wand hinaus.
pub(in crate::thread_form) const MARGIN: f64 = 0.01;
/// Abstand zur Wand, ab dem Material davor gesucht wird. Was an der Wand selbst ansetzt, findet
/// [`CutWall::ledges`].
pub(in crate::thread_form) const CLEARANCE: f64 = 2e-3;
/// Näher am Ende des Gewindes (mm) misslingt der Schnitt durch die Wand neben einem Vorsprung oft.
const TIGHT: f64 = 0.05;
/// So weit (in Steigungen) steht der Gewindekörper über die Enden des Gewindes hinaus.
const OVERRUN: f64 = 0.3;
/// So weit (Anteil der Gewindetiefe) neben Spitze und Grund sucht [`Trimmer::exit`] das Material der Nut.
const EXIT_GAP: f64 = 0.05;
/// Außenrand des abgetrennten Stücks neben einer Lochwand, ab dem Grund in Gewindetiefen.
const SLEEVE: f64 = 0.3;
/// Drehung der Naht des Trennzylinders. Krumm, damit sie nicht auf einer Aussparung liegt.
pub(in crate::thread_form) const SEAM_ANGLE: f64 = 0.7137;

/// Der Körper in zwei Stücken.
struct Parts {
    /// Das Stück mit der Wand. Sie endet hier an freien Ebenen.
    work: Solid,
    rest: Option<Solid>,
}

#[derive(Clone)]
pub(in crate::thread_form) struct Trimmer<'a> {
    pub(in crate::thread_form) wall: &'a CutWall<'a>,
    pub(in crate::thread_form) form: ThreadForm,
    /// Anfang und Ende des Gewindes im Rahmen der Wand.
    pub(in crate::thread_form) span: [f64; 2],
    /// Reicht das Gewinde bis an dieses Ende der Wand?
    pub(in crate::thread_form) reaches: [bool; 2],
    /// Bereich längs der Achse, den der Schnitt bearbeitet: die ganze Wand, oder weniger, wenn neben
    /// dem Gewinde Material vorsteht, oder mehr, wenn sie in einen Kegel hinein länger wird.
    pub(in crate::thread_form) range: [f64; 2],
    /// So weit läuft die Nut an diesem Ende noch im Material, wenn sie dahinter ins Freie kommt
    /// ([`Trimmer::exit`]), etwa an einer Bohrung quer zur Wand; samt Überstand des Schnitts.
    pub(in crate::thread_form) exits: [Option<f64>; 2],
    /// Höhe, in der der Gang beginnt: das untere Ende der fertigen Wand.
    pub(in crate::thread_form) anchor: f64,
    pub(in crate::thread_form) tol: &'a Tolerance,
    pub(in crate::thread_form) cancel: &'a AtomicBool,
}

/// Material vor der Wand.
struct Obstacle {
    heights: [f64; 2],
    /// Setzt es an der Wand an?
    on_wall: bool,
}

impl Trimmer<'_> {
    /// Schneidet mit dem ersten Wert aus `raises`, bei dem es gelingt.
    pub(in crate::thread_form) fn run(&self, raises: &[f64]) -> Result<Solid, ThreadFormError> {
        self.check_cancel()?;
        let ledges: Vec<Obstacle> = self
            .wall
            .ledges(self.tol)
            .into_iter()
            .map(|heights| Obstacle {
                heights,
                on_wall: true,
            })
            .collect();
        self.beside(&ledges, self.tol.linear)?;
        self.check_rest()?;
        let around = self.wall.surroundings(&self.form, self.span, self.tol);
        self.check_room(&around)?;
        let mut first = None;
        for raise in raises {
            match self.cut(*raise, &ledges, &around) {
                // Der Grund des ersten Versuchs sagt am meisten.
                Err(ThreadFormError::Trim(reason)) => first = first.or(Some(reason)),
                done => return done,
            }
        }
        Err(ThreadFormError::Trim(first.unwrap_or_default()))
    }

    fn cut(
        &self,
        raise: f64,
        ledges: &[Obstacle],
        around: &Surroundings<'_>,
    ) -> Result<Solid, ThreadFormError> {
        // Die Suche spart an den Enden der Wand etwas aus.
        let slack = CLEARANCE + self.tol.linear;
        let mut this = self
            .beside(ledges, self.tol.linear)?
            .beside(&self.obstacles(raise)?, slack)?;
        if raise == 0.0 && this.range != self.range {
            // Neben dem Vorsprung bliebe die Wand sonst auf ihrem alten Maß.
            return Err(trim(""));
        }
        let mut at_bore = [false; 2];
        if raise > 0.0 {
            for (end, at_bore) in at_bore.iter_mut().enumerate() {
                *at_bore = this.ends_in_points(end) && !this.is_free(end, raise)?;
                if *at_bore {
                    this.exits[end] = this.exit(end)?;
                }
            }
        }
        if this.exits != [None; 2] {
            match this.cut_through(raise, self.range, around) {
                // Sonst der Weg mit Säule: Die Nut hört dann in der Höhe auf, in der die Wand endet.
                Err(ThreadFormError::Trim(_)) => this.exits = [None; 2],
                done => return done,
            }
        }
        let with_column = this.cut_through(raise, self.range, around);
        if !matches!(with_column, Err(ThreadFormError::Trim(_))) || at_bore == [false; 2] {
            return with_column;
        }
        // Ist die Bohrung quer zur Wand enger als der Grund des Gewindes, kommt die Nut nie ins
        // Freie. Sie endet dann im Material, knapp hinter der Wand.
        this.exits = at_bore.map(|at_bore| at_bore.then_some(OVERRUN * self.form.pitch));
        match this.cut_through(raise, self.range, around) {
            Err(ThreadFormError::Trim(_)) => Err(trim(tr!("kernel-thread-into-bore"))),
            done => done,
        }
    }

    /// Schneidet im Bereich `self.range`, dessen Enden feststehen; `whole` ist der Bereich ohne
    /// Rücksicht auf vorstehendes Material.
    fn cut_through(
        &self,
        raise: f64,
        whole: [f64; 2],
        around: &Surroundings<'_>,
    ) -> Result<Solid, ThreadFormError> {
        let tool = self.tool(raise)?;
        let Parts { work, rest } = self.separate(raise)?;
        let work = self.raise(work, raise)?;
        let op = if self.wall.inward {
            BoolOp::Difference
        } else {
            BoolOp::Intersection
        };
        let mut result = self.boolean(&work, &tool, op)?;
        self.mark_crest(&mut result)?;
        if let Some(rest) = rest {
            result = match self.boolean(&result, &rest, BoolOp::Union) {
                Err(ThreadFormError::Trim(_)) if self.is_tight(whole) => {
                    return Err(trim(tr!("kernel-thread-cutout-next")));
                }
                united => united?,
            };
        }
        result = without_split_edges(rejoined(result, self.tol), self.wall.solid, self.tol);
        self.check_edges(&result, around)?;
        self.restore_tags(&mut result)?;
        self.check_cancel()?;
        validate_with(&result, self.tol).map_err(trim)?;
        Ok(result)
    }

    /// Beginnt vorstehendes Material so dicht neben dem Gewinde, dass der Schnitt durch die Wand am
    /// Gang selbst liegt?
    fn is_tight(&self, whole: [f64; 2]) -> bool {
        (0..2).any(|i| {
            (self.range[i] - whole[i]).abs() > self.tol.linear
                && (self.range[i] - self.span[i]).abs() < TIGHT
        })
    }

    /// So weit reicht der Schnitt über die Wand hinaus.
    fn limit(&self, raise: f64) -> f64 {
        self.wall.beyond((raise + MARGIN) * self.wall.radius)
    }

    /// Material vor der Wand, das der Schnitt beim Wegrücken um `raise` mitnähme.
    fn obstacles(&self, raise: f64) -> Result<Vec<Obstacle>, ThreadFormError> {
        let wall = self.wall;
        let near = wall.beyond(CLEARANCE);
        let z = [wall.low + CLEARANCE, wall.high - CLEARANCE];
        let zone = self.tube([near, self.limit(raise)], z)?;
        let found = match boolean_cancellable(
            wall.solid,
            &zone,
            BoolOp::Intersection,
            self.tol,
            self.cancel,
        ) {
            Err(BooleanError::EmptyResult) => return Ok(Vec::new()),
            found => found.map_err(from_boolean)?,
        };
        let on_wall = |f: &Face| {
            matches!(f.surface, Surface::Cylinder { radius, .. } if (radius - near).abs() <= self.tol.linear)
                && f.tag.as_ref().is_some_and(|t| t.origin == CUT)
        };
        let lumps = split_lumps(&found, self.tol);
        let obstacle = |lump: &Solid| Obstacle {
            heights: lump
                .faces
                .iter()
                .map(|(_, f)| face_heights(lump, f, &wall.frame))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| {
                    [a.min(c), b.max(d)]
                }),
            on_wall: lump.faces.iter().any(|(_, f)| on_wall(f)),
        };
        Ok(lumps.iter().map(obstacle).collect())
    }

    /// Beschränkt den Schnitt auf den Bereich zwischen den Hindernissen. Ein Fehler, wenn eines mehr
    /// als `slack` in den Bereich des Gewindes reicht.
    fn beside(&self, obstacles: &[Obstacle], slack: f64) -> Result<Self, ThreadFormError> {
        let mut this = self.clone();
        let [start, end] = self.span;
        for Obstacle {
            heights: [a, b],
            on_wall,
        } in obstacles
        {
            if *b <= start + slack {
                this.range[0] = this.range[0].max(0.5 * (b.min(start) + start));
            } else if *a >= end - slack {
                this.range[1] = this.range[1].min(0.5 * (a.max(end) + end));
            } else if *on_wall {
                return Err(ThreadFormError::Protrusion);
            } else {
                return Err(trim(tr!("kernel-thread-cutout-close")));
            }
        }
        for (i, sign) in [(0, -1.0), (1, 1.0)] {
            // Für einen so schmalen glatten Rest ist kein Platz.
            if sign * (this.range[i] - this.span[i]) < MIN_SIZE {
                this.range[i] = this.span[i];
                this.reaches[i] = true;
            }
        }
        Ok(this)
    }

    /// Ein Steg am Ende der Wand muss breit genug bleiben, um ihn später noch auflösen zu können.
    fn check_rest(&self) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        for (edge, _) in wall.rim() {
            let [a, b] = edge_heights(edge, &wall.frame);
            let thin = [a - wall.low, wall.high - b]
                .iter()
                .zip(self.reaches)
                .any(|(gap, reached)| reached && *gap > self.tol.linear && *gap < MIN_SIZE);
            if thin {
                return Err(trim(tr!("kernel-thread-cutout-thin")));
            }
        }
        Ok(())
    }

    fn check_cancel(&self) -> Result<(), ThreadFormError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(ThreadFormError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn boolean(&self, a: &Solid, b: &Solid, op: BoolOp) -> Result<Solid, ThreadFormError> {
        boolean_cancellable(a, b, op, self.tol, self.cancel).map_err(from_boolean)
    }

    /// Gewindekörper für den ganzen Bereich, innen sein Kern: neben dem Gewinde glatt, an beiden Enden
    /// des Bereichs übersteht er. Innen fehlt ihm die Mitte.
    fn tool(&self, raise: f64) -> Result<Solid, ThreadFormError> {
        let wall = self.wall;
        let over = OVERRUN * self.form.pitch;
        let [below, above] = self.exits.map(|exit| exit.unwrap_or(over));
        let (low, high) = (self.range[0] - below, self.range[1] + above);
        let outer = 2.0 * self.form.root;
        let crest = self.form.crest;
        let mut host = self.cylinder(crest, low, high, 0.0)?;
        if wall.inward {
            // Hülse, weit genug für die Nut.
            let block = self.cylinder(outer, low, high, 0.0)?;
            let bore = self.cylinder(crest, low - over, high + over, 0.0)?;
            host = self.boolean(&block, &bore, BoolOp::Difference)?;
        }
        let is_wall = |f: &Face| {
            matches!(f.surface, Surface::Cylinder { radius, .. }
                if (radius - crest).abs() <= self.tol.linear)
        };
        let id = host
            .faces
            .iter()
            .find(|(_, f)| is_wall(f))
            .map(|(id, _)| id);
        let id = id.ok_or(ThreadFormError::Wall)?;
        host.faces[id].tag = tag(CREST_ROLE);
        let smooth = SmoothWall::new(&host, id, self.tol).ok_or(ThreadFormError::Wall)?;
        // Der Rahmen der Hülle ist längs der Achse verschoben.
        let shift = smooth.frame.to_local(wall.frame.origin).z;
        let [z0, z1] = self.span;
        let ends = [
            if self.reaches[0] { low } else { z0 },
            if self.reaches[1] { high } else { z1 },
        ];
        let threaded = smooth.insert(
            &host,
            id,
            &self.form,
            (ends.map(|z| z + shift), self.reaches),
            self.anchor + shift,
            self.tol,
        )?;
        if !wall.inward {
            return Ok(threaded);
        }
        let middle = self.cylinder(self.limit(raise), low - over, high + over, SEAM_ANGLE)?;
        let core = core(&threaded, outer, self.tol);
        self.boolean(&core, &middle, BoolOp::Difference)
    }

    fn separate(&self, raise: f64) -> Result<Parts, ThreadFormError> {
        let mut marked = self.wall.solid.clone();
        mark(&mut marked, |i, _| Some(provisional(OWN, i)));
        raise_cones(&mut marked);
        // Kommt die Nut hinter dem Ende ins Freie, gehört auch ihr Auslauf zum bearbeiteten Stück.
        let [below, above] = self.exits.map(Option::unwrap_or_default);
        let [z0, z1] = [self.range[0] - below, self.range[1] + above];
        let depth = (self.form.crest - self.form.root).abs();
        let sleeve = self.form.root + SLEEVE * depth;
        // `edit_faces` nimmt nur Körper ohne solche Flächen, auch wenn sie weit weg liegen.
        let special = |f: &Face| matches!(f.surface, Surface::Nurbs(_)) || f.surface.is_elliptic();
        let special = marked.faces.iter().any(|(_, f)| special(f))
            // Geteilte Flächen führte es zusammen, auch weit weg.
            || merge_same_faces(&marked, self.tol).is_some();
        if !self.wall.inward || special {
            // Nur der Schaft oder die Hülse um das Loch.
            let radius = if self.wall.inward {
                sleeve
            } else {
                self.limit(raise)
            };
            let region = self.cylinder(radius, z0, z1, SEAM_ANGLE)?;
            let work = self.part(&marked, &region, BoolOp::Intersection)?;
            return Ok(Parts {
                work: work.ok_or(ThreadFormError::Wall)?,
                rest: self.part(&marked, &region, BoolOp::Difference)?,
            });
        }
        // Lochwand: Nur was an einem nicht freien Ende neben dem Loch liegt, kommt weg.
        let bounds = exact_bounds(self.wall.solid, &[], self.tol).ok_or(ThreadFormError::Wall)?;
        let far = (bounds.max - bounds.min).length() + 1.0;
        let mut columns = Vec::new();
        for (end, a, b) in [(0, z0 - far, z0), (1, z1, z1 + far)] {
            if self.exits[end].is_none() && !self.is_free(end, raise)? {
                columns.push(self.cylinder(sleeve, a, b, SEAM_ANGLE)?);
            }
        }
        if columns.is_empty() {
            return Ok(Parts {
                work: marked,
                rest: None,
            });
        }
        let region = gather_lumps(&columns);
        let work = self.part(&marked, &region, BoolOp::Difference)?;
        Ok(Parts {
            work: work.ok_or(ThreadFormError::Wall)?,
            rest: self.part(&marked, &region, BoolOp::Intersection)?,
        })
    }

    /// Ein Teil des Körpers; `None`, wenn nichts übrig bleibt.
    fn part(
        &self,
        solid: &Solid,
        region: &Solid,
        op: BoolOp,
    ) -> Result<Option<Solid>, ThreadFormError> {
        match boolean_cancellable(solid, region, op, self.tol, self.cancel) {
            Err(BooleanError::EmptyResult) => Ok(None),
            part => Ok(Some(self.adopt(part.map_err(from_boolean)?))),
        }
    }

    /// Setzt eine Schnittebene eine ebene Fläche des Körpers fort, wird sie ein Teil von ihr. Grenzt
    /// sie an mehrere solche Flächen, bleibt deren Teilung stehen und die Schnittebene eine eigene
    /// Fläche.
    fn adopt(&self, mut part: Solid) -> Solid {
        let mut partners: HashMap<Id<Face>, Vec<Id<Face>>> = HashMap::new();
        for uses in edge_uses(&part) {
            let [a, b] = uses[..] else { continue };
            for (cut, own) in [(a.0, b.0), (b.0, a.0)] {
                let coplanar = origin(&part, cut) == Some(CUT)
                    && origin(&part, own) == Some(OWN)
                    && same_plane(&part.faces[cut], &part.faces[own], self.tol);
                if coplanar {
                    partners.entry(cut).or_default().push(own);
                }
            }
        }
        for (cut, own) in partners {
            let like = &part.faces[own[0]];
            if own.iter().any(|f| part.faces[*f].tag != like.tag) {
                continue;
            }
            // Zusammengeführt wird nur bei gleichem Rahmen.
            let (surface, same_sense, tag) =
                (like.surface.clone(), like.same_sense, like.tag.clone());
            let face = &mut part.faces[cut];
            (face.surface, face.same_sense, face.tag) = (surface, same_sense, tag);
        }
        rejoined(part, self.tol)
    }

    /// Zylinder um die Achse der Wand, seine Naht beim Winkel `seam`.
    fn cylinder(&self, radius: f64, z0: f64, z1: f64, seam: f64) -> Result<Solid, ThreadFormError> {
        let frame = raised(&self.wall.frame, z0);
        let (sin, cos) = seam.sin_cos();
        let turned = Frame {
            x: frame.x * cos + frame.y * sin,
            y: frame.y * cos - frame.x * sin,
            ..frame
        };
        prism(vec![radius], &turned, z1 - z0, self.tol)
    }

    /// Rohr um die Achse der Wand zwischen zwei Radien und zwei Höhen.
    fn tube(&self, [a, b]: [f64; 2], [z0, z1]: [f64; 2]) -> Result<Solid, ThreadFormError> {
        let frame = raised(&self.wall.frame, z0);
        prism(vec![a.max(b), a.min(b)], &frame, z1 - z0, self.tol)
    }

    /// Endet die Wand eines Lochs hier nur in einzelnen Punkten, wie an einer Bohrung quer dazu? Läuft
    /// der Rand in dieser Höhe um die Achse, liegt dahinter ein Bohrgrund oder ein Absatz.
    fn ends_in_points(&self, end: usize) -> bool {
        let from = [self.wall.low, self.wall.high][end];
        let near = |z: f64| (z - from).abs() <= CLEARANCE;
        self.wall.inward
            && self.range[end] == from
            && self.reaches[end]
            && !self
                .wall
                .rim()
                .iter()
                .any(|(edge, _)| edge_heights(edge, &self.wall.frame).into_iter().all(near))
    }

    /// Wie weit muss der Schnitt über dieses Ende der Wand hinaus, damit die Nut dort ganz ins Freie
    /// läuft? An einer Bohrung quer zur Wand endet die Wand auf einer Sattellinie: Neben ihrem tiefsten
    /// Punkt steht in der Nut noch Material. `None`, wenn dort nichts steht oder wenn das Material nicht
    /// aufhört. Nur für Enden nach [`Self::ends_in_points`].
    fn exit(&self, end: usize) -> Result<Option<f64>, ThreadFormError> {
        let (wall, form) = (self.wall, &self.form);
        let from = [wall.low, wall.high][end];
        let sign = [-1.0, 1.0][end];
        let gap = EXIT_GAP * (form.root - form.crest);
        let reach = form.root;
        let far = from + sign * reach;
        let zone = self.tube(
            [form.crest + gap, form.root + gap],
            [from.min(far), from.max(far)],
        )?;
        let found = match boolean_cancellable(
            wall.solid,
            &zone,
            BoolOp::Intersection,
            self.tol,
            self.cancel,
        ) {
            Err(BooleanError::EmptyResult) => return Ok(None),
            found => found.map_err(from_boolean)?,
        };
        // Abstand jedes Stücks vom Ende der Wand: Anfang und Ende.
        let lumps = split_lumps(&found, self.tol).into_iter().map(|lump| {
            lump.faces
                .iter()
                .map(|(_, f)| face_heights(&lump, f, &wall.frame))
                .map(|[a, b]| [sign * (a - from), sign * (b - from)])
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], [a, b]| {
                    [lo.min(a.min(b)), hi.max(a.max(b))]
                })
        });
        let (at_wall, beyond): (Vec<_>, Vec<_>) = lumps.partition(|[a, _]| *a <= CLEARANCE);
        let depth = at_wall.iter().map(|[_, b]| *b).fold(0.0, f64::max);
        if depth == 0.0 || depth >= reach - CLEARANCE {
            return Ok(None);
        }
        // Zur nächsten Wand gegenüber bleibt der halbe Abstand.
        let next = beyond.iter().map(|[a, _]| *a).fold(f64::INFINITY, f64::min);
        let free = 0.5 * (next - depth);
        Ok((free > MIN_SIZE).then(|| depth + free.min(OVERRUN * form.pitch)))
    }

    /// Endet die Wand hier, und liegt neben ihr weit genug nichts, wo der Gewindekörper übersteht?
    fn is_free(&self, end: usize, raise: f64) -> Result<bool, ThreadFormError> {
        if self.range[end] != [self.wall.low, self.wall.high][end] {
            return Ok(false);
        }
        let pitch = self.form.pitch;
        let (near, far) = (0.02 * pitch, 1.2 * OVERRUN * pitch);
        let span = if end == 0 {
            [self.wall.low - far, self.wall.low - near]
        } else {
            [self.wall.high + near, self.wall.high + far]
        };
        match self.room(self.limit(raise), span).check() {
            Err(ThreadFormError::Neighbour) => return Ok(false),
            checked => checked?,
        }
        // Keine Fläche reicht in den Ring: Er liegt ganz im Material oder ganz außerhalb.
        let r = 0.5 * (self.form.crest + self.form.root);
        let probe = self.wall.frame.point(r, 0.0, 0.5 * (span[0] + span[1]));
        let faces = solid_faces(self.wall.solid);
        let place = solid_contains(&faces, probe, self.tol).map_err(from_boolean)?;
        Ok(place == Location::Outside)
    }

    /// Rückt die Wand vom Material weg.
    fn raise(&self, work: Solid, raise: f64) -> Result<Solid, ThreadFormError> {
        if raise == 0.0 {
            return Ok(work);
        }
        let wall = self.wall;
        let distance = raise * wall.radius;
        if SmoothWall::new(wall.solid, wall.pieces[0], self.tol).is_none() {
            return wall.moved(&work, distance, true, self.tol, Some(self.cancel));
        }
        // Eine glatte Wand kommt nur mit einer geteilten Stirn hierher, und die verlöre beim
        // Versetzen ihre Teilung. Ein Rohr darum bringt die Wand genauso weg.
        let inside = 0.5 * (self.form.root + wall.radius);
        let sleeve = self.tube([inside, wall.beyond(distance)], self.range)?;
        self.boolean(&work, &sleeve, BoolOp::Union)
    }

    /// Trifft die Nut eine andere Fläche, die ganz um die Achse läuft? Das fiele nach dem Schnitt
    /// auch auf, aber solche Schnitte scheitern oft vorher.
    fn check_room(&self, around: &Surroundings<'_>) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let room = self.room(self.form.crest, self.span);
        for (id, _) in wall
            .solid
            .faces
            .iter()
            .filter(|(id, _)| !around.may_touch(*id))
        {
            let points = room.coaxial_points(id);
            if points.is_empty() {
                continue;
            }
            let face = LazyFace::new(wall.solid, id);
            let hit = (0..SAMPLES).any(|i| {
                let angle = TAU * f64::from(i) / f64::from(SAMPLES);
                points.iter().any(|p| {
                    let p = wall.frame.point(p.x * angle.cos(), p.x * angle.sin(), p.y);
                    face.covers(p, self.tol) && around.behind_wall(p)
                })
            });
            if hit {
                return Err(ThreadFormError::Neighbour);
            }
        }
        Ok(())
    }

    /// Dieselbe Frage am fertigen Körper, für alle Flächen.
    fn check_edges(
        &self,
        result: &Solid,
        around: &Surroundings<'_>,
    ) -> Result<(), ThreadFormError> {
        for ((_, edge), uses) in result.edges.iter().zip(edge_uses(result)) {
            let [a, b] = uses[..] else { continue };
            let other = match (own_index(&result.faces[a.0]), own_index(&result.faces[b.0])) {
                (Some(i), None) | (None, Some(i)) => Id::from_index(i),
                _ => continue,
            };
            if !around.may_touch(other)
                && points(edge, 4)[1..4].iter().any(|p| around.behind_wall(*p))
            {
                return Err(ThreadFormError::Neighbour);
            }
        }
        Ok(())
    }

    fn room(&self, crest: f64, span: [f64; 2]) -> Room<'_> {
        Room {
            solid: self.wall.solid,
            wall: self.wall.pieces[0],
            frame: &self.wall.frame,
            crest,
            root: self.form.root,
            span,
            end_planes: Vec::new(),
            tol: self.tol,
            cancel: Some(self.cancel),
        }
    }

    /// Merkt sich an Spitze und glattem Rest, zu welchem Stück der Wand sie gehören.
    fn mark_crest(&self, cut: &mut Solid) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let pieces: Vec<LazyFace> = wall
            .pieces
            .iter()
            .map(|p| LazyFace::new(wall.solid, *p))
            .collect();
        for id in cut.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &cut.faces[id];
            // Von der weggerückten Wand darf nichts übrig sein.
            if wall.is_wall(face) {
                return Err(trim(tr!("kernel-thread-cutout-leftover")));
            }
            if !face.tag.as_ref().is_some_and(|t| t.role == CREST_ROLE) {
                continue;
            }
            let rim: Vec<DVec3> = face
                .outer
                .half_edges
                .iter()
                .flat_map(|he| points(&cut.edges[he.edge], 4))
                .map(|p| wall.on_wall(p))
                .collect();
            let hits = |i: &usize| {
                rim.iter()
                    .filter(|p| pieces[*i].covers(**p, self.tol))
                    .count()
            };
            // Bei Gleichstand das erste Stück.
            let best = (0..pieces.len()).rev().max_by_key(hits).unwrap_or(0);
            cut.faces[id].tag = Some(provisional(CREST, wall.pieces[best].index()));
        }
        Ok(())
    }

    fn restore_tags(&self, result: &mut Solid) -> Result<(), ThreadFormError> {
        for id in result.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &mut result.faces[id];
            let plane = matches!(face.surface, Surface::Plane { .. });
            match (source(face), face.tag.as_ref()) {
                (Some(i), _) => face.tag = self.wall.solid.faces[i].tag.clone(),
                (None, Some(t)) if t.origin == CUT && plane => face.tag = tag(END_ROLE),
                (None, Some(t)) if t.origin != CUT => {}
                _ => return Err(trim(tr!("kernel-thread-cutout-leftover"))),
            }
        }
        Ok(())
    }
}
