//! Arbeitsschritte anordnen und spiegeln: Der Schritt spielt die gewählten Schritte an jeder Lage
//! noch einmal ab. Wie in Fusion erst alle Kopien des ersten Schritts, dann alle des nächsten.
//!
//! Gerechnet wird auf der Werkbank ([`Bench`]), nicht im Dokument: Eine Rundung sitzt oft auf
//! einem Körper, den derselbe Schritt eben erst verändert hat.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendRequest, FaceTag, Solid, copy_role, merge_same_faces_at,
};
use planora_math::{DMat4, DVec3, Frame};

use super::bodies::place_number;
use super::exits::{Exit, exits, shortened};
use super::faces::{FaceSource, face_plays, optimized_plays};
use super::home::{Home, Level};
use super::kin::heirs;
use super::layout::MAX_REPEATS;
use super::mirror::mirror_matrix;
use super::step::{PatternStep, PlacedObjects, too_many};
use super::threads::{Tap, ThreadSource, ThreadedWall, moved_frame};
use crate::combine::{
    Candidate, Refused, Seams, combine_candidates, no_target, piece_key, piece_owners, tools_for,
    tools_of,
};
use crate::compute::Computed;
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Extent, ExtrudeDirection2, ExtrudeStart};
use crate::hole::{HoleExtent, HoleFeature, HoleTap};
use crate::hole_build::{Drill, drills};
use crate::hole_profile::HoleShape;
use crate::model::{BlendArt, BodyRef, Document, FeatureId, FeatureKind};
use crate::plane_rect::exact_box;
use crate::planes::resolve_plane_base;
use crate::refs::{EdgeRef, FaceRef, edge_uses, first_face, resolve_edge};
use crate::revolve_options::RevolveExtent;
use crate::shell::{ShellSpec, ShellTarget};

/// Wie eine Kopie entsteht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compute {
    /// Das fertige Werkzeug wird bewegt.
    Identical,
    /// Das Werkzeug wird am neuen Ort neu bestimmt.
    #[default]
    Adjusted,
    /// Die Flächen der Schritte am fertigen Körper werden kopiert und eingesetzt.
    Optimized,
}

/// Die gewählten Schritte. Gerechnet wird in der Reihenfolge der Zeitleiste.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureSet {
    pub steps: Vec<FeatureId>,
    pub compute: Compute,
}

impl FeatureSet {
    pub(super) fn check(&self) -> Result<(), FeatureError> {
        if self.steps.is_empty() {
            return Err(invalid(tr!("pattern-error-no-steps")));
        }
        let mut seen = HashSet::new();
        if !self.steps.iter().all(|s| seen.insert(*s)) {
            return Err(invalid(tr!("pattern-error-double-step")));
        }
        Ok(())
    }
}

pub(super) fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

/// Warum sich ein Schritt nicht anordnen lässt; `None`, wenn es geht.
pub fn unsupported_reason(kind: &FeatureKind) -> Option<String> {
    let intersects = |op| (op == BodyOp::Intersect).then(|| tr!("pattern-error-intersect"));
    match kind {
        FeatureKind::Box { .. }
        | FeatureKind::Cylinder { .. }
        | FeatureKind::Sphere { .. }
        | FeatureKind::Cone { .. }
        | FeatureKind::Verrunden { .. }
        | FeatureKind::Shell(_)
        | FeatureKind::Hole(_)
        | FeatureKind::Thread(_) => None,
        FeatureKind::Extrude { options, .. } => options.as_ref().and_then(|o| intersects(o.op)),
        FeatureKind::Revolve { options, .. } => options.as_ref().and_then(|o| intersects(o.op)),
        FeatureKind::Pattern(p) if p.objects.construction().is_none() => None,
        FeatureKind::Mirror(m) if m.objects.construction().is_none() && !m.join => None,
        other => Some(tr!("pattern-error-step-kind", name = other.label())),
    }
}

/// Hängt die Form von Körpern ab, die an einer anderen Lage anders liegen („Auf Objekt“,
/// „Alle“, Start „Objekt“)?
fn has_limits(kind: &FeatureKind) -> bool {
    match kind {
        FeatureKind::Extrude {
            options: Some(o), ..
        } => {
            let second = match &o.direction {
                ExtrudeDirection2::TwoSides(s) => s.extent != Extent::Distance,
                _ => false,
            };
            let start = matches!(o.start, ExtrudeStart::Object(_));
            start || second || o.extent != Extent::Distance
        }
        FeatureKind::Revolve {
            options: Some(o), ..
        } => {
            let to_object = |e: &RevolveExtent| matches!(e, RevolveExtent::ToObject(_));
            to_object(&o.extent) || o.side2().is_some_and(|s| to_object(&s.extent))
        }
        FeatureKind::Hole(h) => !matches!(h.extent, HoleExtent::Distance(_)),
        _ => false,
    }
}

/// Eine Kopie in einer Ebene der Verschachtelung.
#[derive(Clone)]
pub(super) struct Move {
    pub(super) id: FeatureId,
    pub(super) place: usize,
    pub(super) matrix: DMat4,
    pub(super) compute: Compute,
    /// Die Schritte dieser Ebene: Nur ihre Flächen haben eine Kopie.
    pub(super) steps: Arc<[FeatureId]>,
}

impl Move {
    pub(super) fn level(&self) -> Level {
        Level {
            matrix: self.matrix,
            id: self.id,
            steps: self.steps.clone(),
        }
    }

    fn face(&self, r: &FaceRef) -> FaceRef {
        let own = self.steps.contains(&FeatureId(r.origin));
        FaceRef {
            origin: if own { self.id.0 } else { r.origin },
            role: if own {
                copy_role(&r.role, self.place, r.origin)
            } else {
                r.role.clone()
            },
            hint: self.matrix.transform_point3(r.hint),
        }
    }
}

/// Wo eine Kopie liegt: von innen nach außen, leer für das Original.
pub(super) type Moves = Vec<Move>;

pub(super) fn moved_face(moves: &[Move], r: &FaceRef) -> FaceRef {
    moves.iter().fold(r.clone(), |r, m| m.face(&r))
}

fn moved_edge(moves: &[Move], r: &EdgeRef) -> EdgeRef {
    EdgeRef {
        a: moved_face(moves, &r.a),
        b: moved_face(moves, &r.b),
        hint: moves
            .iter()
            .fold(r.hint, |p, m| m.matrix.transform_point3(p)),
    }
}

/// Gehört die Fläche `r` zu einem der gewählten Schritte?
pub(super) fn is_own(moves: &[Move], r: &FaceRef) -> bool {
    moves
        .first()
        .is_some_and(|m| m.steps.contains(&FeatureId(r.origin)))
}

/// `solid` bewegt, jede Fläche mit eigener Marke.
fn moved_solid(moves: &[Move], solid: &Solid) -> Result<Solid, FeatureError> {
    let mut out = solid.clone();
    for m in moves {
        out = out
            .transformed(&m.matrix)
            .map_err(|e| FeatureError::Kernel(e.to_string()))?;
        let mirrored = m.matrix.determinant() < 0.0;
        let faces: Vec<_> = out.faces.iter().map(|(f, _)| f).collect();
        for f in faces {
            let face = &mut out.faces[f];
            if mirrored {
                planora_kernel::face_ops::upright(face);
            }
            if let Some(tag) = face.tag.as_mut() {
                tag.role = copy_role(&tag.role, m.place, tag.origin);
                tag.origin = m.id.0;
            }
        }
    }
    Ok(out)
}

/// Vorläufige Herkunft der Kopie, die gerade verbunden wird: Gleiche Flächen verschmelzen nur
/// zwischen Werkzeug und übrigem Körper, und dort liegen schon andere Kopien.
const JOINING: FeatureId = FeatureId(u64::MAX);

/// Ersetzt die Herkunft `from` aller Flächen durch `to`.
fn reorigin(solid: &mut Solid, from: FeatureId, to: FeatureId) {
    let faces: Vec<_> = solid.faces.iter().map(|(f, _)| f).collect();
    for f in faces {
        if let Some(tag) = solid.faces[f].tag.as_mut().filter(|t| t.origin == from.0) {
            tag.origin = to.0;
        }
    }
}

/// Gibt den eben entstandenen Flächen die Marke der Kopie von `step`.
pub(super) fn mark_new(solid: &mut Solid, step: FeatureId, moves: &[Move]) {
    let faces: Vec<_> = solid.faces.iter().map(|(f, _)| f).collect();
    for f in faces {
        let Some(tag) = solid.faces[f].tag.as_mut().filter(|t| t.origin == 0) else {
            continue;
        };
        tag.origin = step.0;
        for m in moves {
            tag.role = copy_role(&tag.role, m.place, tag.origin);
            tag.origin = m.id.0;
        }
    }
}

/// Was das Werkzeug einer Bohrung schneidet.
struct Bore {
    frame: Frame,
    radius: f64,
    /// Das modellierte Gewinde, das danach hineinkommt.
    tap: Option<Tap>,
    /// Werkzeug nur für die Senkung; das Bohrloch darin ist zu eng für die Wand.
    sink: Option<Arc<Solid>>,
}

/// Ein Werkzeug an seinem ursprünglichen Ort und die Wege seiner Kopie.
#[derive(Clone)]
pub(super) struct Tool {
    solid: Arc<Solid>,
    /// Der Körper, den das Original ergäbe.
    source: BodyKey,
    /// Körper nach dem Schritt: Von ihm hat eine Kopie, die ein eigener Körper wird, Namen und
    /// Farbe.
    of: BodyRef,
    /// Platz unter den Werkzeugen des Schritts, wenn „Angepasst“ es neu bauen muss.
    limited: Option<usize>,
    /// Wo ein Schnitt durch „Alle“ am Original austritt.
    exits: Arc<[Exit]>,
    bore: Option<Arc<Bore>>,
    moves: Moves,
}

#[derive(Clone)]
pub(super) enum Action {
    Combine {
        op: BodyOp,
        merge: bool,
        refused: Refused,
        tools: Vec<Tool>,
    },
    Blend {
        edges: Arc<[EdgeRef]>,
        art: BlendArt,
        chain: bool,
        moves: Vec<Moves>,
    },
    Shell {
        spec: Arc<ShellSpec>,
        moves: Vec<Moves>,
    },
    Paste {
        source: Arc<FaceSource>,
        moves: Vec<Moves>,
    },
    /// Gewinde an Wänden, die ein anderer Schritt macht (bei der Bohrung ihr Abzug davor).
    Thread {
        source: Arc<ThreadSource>,
        moves: Vec<Moves>,
    },
}

/// Ein gewählter Schritt mit allen seinen Kopien.
#[derive(Clone)]
pub(super) struct Play {
    pub(super) step: FeatureId,
    /// Körper, die das Original verändert hat, in [`repeat`] auch die, in denen sie weiterleben.
    pub(super) changed: Vec<BodyKey>,
    pub(super) action: Action,
}

impl Play {
    /// An so vielen Lagen geschieht es.
    fn repeats(&self) -> usize {
        match &self.action {
            Action::Combine { tools, .. } => tools.len(),
            Action::Blend { moves, .. }
            | Action::Shell { moves, .. }
            | Action::Paste { moves, .. }
            | Action::Thread { moves, .. } => moves.len(),
        }
    }

    /// Dieselbe Handlung an jeder der Lagen `at`.
    pub(super) fn at_each(mut self, at: &[Move]) -> Play {
        let spread = |old: &[Moves]| -> Vec<Moves> {
            let one = |m: &Move| {
                let m = m.clone();
                old.iter()
                    .map(move |o| o.iter().cloned().chain([m.clone()]).collect())
            };
            at.iter().flat_map(one).collect()
        };
        match &mut self.action {
            Action::Combine { tools, .. } => {
                let one = |m: &Move| {
                    let m = m.clone();
                    tools.iter().map(move |t| {
                        let mut t = t.clone();
                        t.moves.push(m.clone());
                        t
                    })
                };
                *tools = at.iter().flat_map(one).collect();
            }
            Action::Blend { moves, .. }
            | Action::Shell { moves, .. }
            | Action::Paste { moves, .. }
            | Action::Thread { moves, .. } => *moves = spread(moves),
        }
        self
    }
}

/// `action`, jedes Werkzeug mit seinen Austritten.
fn with_exits(mut action: Action, exits: Vec<Vec<Exit>>) -> Action {
    if let Action::Combine { tools, .. } = &mut action {
        for (t, exits) in tools.iter_mut().zip(exits) {
            t.exits = exits.into();
        }
    }
    action
}

/// Die Bohrungen von `h` in der Reihenfolge ihrer Werkzeuge.
fn bores(
    doc: &Document,
    kernel: &AnalyticKernel,
    step: FeatureId,
    h: &HoleFeature,
    taps: Vec<Option<Tap>>,
) -> Result<Vec<Bore>, FeatureError> {
    let at = doc.index_of(step).ok_or(FeatureError::UnknownFeature)?;
    let visible = doc.visible_at(at);
    let all = drills(doc, kernel, h, &visible)?.all;
    let radius = |d: &Drill| d.profile.radius_at(d.profile.wall_start);
    let sunk = h.shape != HoleShape::Simple && taps.iter().any(Option::is_some);
    let mut sinks = Vec::new();
    if let Some(d) = all.first().filter(|_| sunk) {
        let mut slim = h.clone();
        slim.tap = HoleTap::None;
        slim.diameter = radius(d);
        let kind = FeatureKind::Hole(Box::new(slim));
        sinks = tools_of(doc, kernel, step, &kind, &visible)?;
    }
    let mut sinks = sinks.into_iter().map(Arc::new);
    let mut taps = taps.into_iter();
    let one = |d: &Drill| Bore {
        frame: d.frame,
        radius: radius(d),
        tap: taps.next().flatten(),
        sink: sinks.next(),
    };
    Ok(all.iter().map(one).collect())
}

/// Was der Schritt `step` tut; eine Anordnung zerfällt in die Schritte, die sie wiederholt.
pub(super) fn plays_of(
    doc: &Document,
    kernel: &AnalyticKernel,
    step: FeatureId,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Play>, FeatureError> {
    let at = doc.index_of(step).ok_or(FeatureError::UnknownFeature)?;
    let f = &doc.features[at];
    if let Some(reason) = unsupported_reason(&f.kind) {
        return Err(invalid(reason));
    }
    let result = f.result.as_ref();
    let changed: Vec<BodyKey> = result
        .iter()
        .flat_map(|r| r.participants.iter().chain(&r.absorbed))
        .map(|r| doc.body_key(*r))
        .collect();
    let one = |changed, action| {
        Ok(vec![Play {
            step,
            changed,
            action,
        }])
    };
    let combine = |op, merge, solids: Vec<Solid>, keys: &dyn Fn(usize) -> BodyKey| {
        let tool = |(n, solid)| Tool {
            solid: Arc::new(solid),
            source: keys(n),
            of: BodyRef {
                feature: step,
                index: if op == BodyOp::NewBody { n } else { 0 },
            },
            limited: has_limits(&f.kind).then_some(n),
            exits: Arc::from([]),
            bore: None,
            moves: Vec::new(),
        };
        let hole = matches!(f.kind, FeatureKind::Hole(_));
        Action::Combine {
            op,
            merge,
            refused: if hole { Refused::Skip } else { Refused::Error },
            tools: solids.into_iter().enumerate().map(tool).collect(),
        }
    };
    let key = |index| BodyKey {
        feature: step.0,
        index: index as u32,
    };
    // Die Körper, wie der Schritt sie hinterlassen hat, als neue Körper.
    let as_bodies = || {
        let bodies = result.map(|r| r.bodies.clone()).unwrap_or_default();
        combine(BodyOp::NewBody, false, bodies, &|index| {
            doc.body_key(BodyRef {
                feature: step,
                index,
            })
        })
    };
    let exits_of = |op, tools: &[Solid]| {
        if op != BodyOp::Cut || !has_limits(&f.kind) {
            return Ok(Vec::new());
        }
        let bodies = result.map_or(&[][..], |r| &r.bodies);
        exits(doc, kernel, &f.kind, &doc.visible_at(at), tools, bodies)
    };
    let thread = |source| Action::Thread {
        source: Arc::new(source),
        moves: vec![Vec::new()],
    };
    let op = match &f.kind {
        FeatureKind::Extrude { options, .. } => options.as_ref().map(|o| (o.op, o.merge_faces)),
        FeatureKind::Revolve { options, .. } => options.as_ref().map(|o| (o.op, o.merge_faces)),
        _ => None,
    };
    match &f.kind {
        _ if op.is_some_and(|(op, _)| op != BodyOp::NewBody) => {
            let (op, merge) = op.unwrap_or_default();
            let tools = tools_of(doc, kernel, step, &f.kind, &doc.visible_at(at))?;
            let exits = exits_of(op, &tools)?;
            one(changed, with_exits(combine(op, merge, tools, &key), exits))
        }
        FeatureKind::Verrunden {
            body,
            edges,
            art,
            tangentenkette,
        } => one(
            vec![doc.body_key(*body)],
            Action::Blend {
                edges: edges.clone().into(),
                art: art.clone(),
                chain: *tangentenkette,
                moves: vec![Vec::new()],
            },
        ),
        FeatureKind::Hole(h) => {
            let tools = tools_of(doc, kernel, step, &f.kind, &doc.visible_at(at))?;
            let exits = exits_of(BodyOp::Cut, &tools)?;
            let mut cut = with_exits(combine(BodyOp::Cut, false, tools, &key), exits);
            let source = ThreadSource::of_hole(doc, kernel, step, h)?;
            let taps = source.as_ref().map(|s| s.taps(doc)).unwrap_or_default();
            if let Action::Combine { tools, .. } = &mut cut {
                let bores = bores(doc, kernel, step, h, taps)?;
                for (t, bore) in tools.iter_mut().zip(bores) {
                    t.bore = Some(Arc::new(bore));
                }
            }
            let mut out = one(changed.clone(), cut)?;
            if let Some(source) = source {
                out.extend(one(changed, thread(source))?);
            }
            Ok(out)
        }
        FeatureKind::Thread(spec) => {
            let source = ThreadSource::of_step(doc, kernel, spec)?;
            one(changed, thread(source))
        }
        FeatureKind::Shell(spec) => one(
            changed,
            Action::Shell {
                spec: Arc::new(spec.clone()),
                moves: vec![Vec::new()],
            },
        ),
        FeatureKind::Pattern(p) => match &p.objects {
            PlacedObjects::Features(set) => {
                let solids = doc.solids_before(at);
                let places = p.feature_places(doc, kernel, &solids, set)?;
                plays(doc, kernel, step, set, &places, cancel)
            }
            PlacedObjects::Faces(picks) => {
                let solids = doc.solids_before(at);
                let places = p.face_places(doc, kernel, &solids, picks)?;
                face_plays(
                    doc,
                    kernel,
                    step,
                    picks,
                    &places,
                    &doc.visible_at(at),
                    cancel,
                )
            }
            _ => one(changed, as_bodies()),
        },
        FeatureKind::Mirror(m) => match &m.objects {
            PlacedObjects::Features(set) => {
                let solids = doc.solids_before(at);
                let plane = resolve_plane_base(doc, &m.plane, &solids, &kernel.tolerance)?;
                plays(
                    doc,
                    kernel,
                    step,
                    set,
                    &[(1, mirror_matrix(&plane))],
                    cancel,
                )
            }
            PlacedObjects::Faces(picks) => {
                let solids = doc.solids_before(at);
                let plane = resolve_plane_base(doc, &m.plane, &solids, &kernel.tolerance)?;
                let places = [(1, mirror_matrix(&plane))];
                face_plays(
                    doc,
                    kernel,
                    step,
                    picks,
                    &places,
                    &doc.visible_at(at),
                    cancel,
                )
            }
            _ => one(changed, as_bodies()),
        },
        _ => one(changed, as_bodies()),
    }
}

/// Kopiert der Schritt Flächen? Dann hat er keine Werkzeuge.
fn copies_faces(doc: &Document, step: FeatureId) -> bool {
    let objects = match doc.feature(step).map(|f| &f.kind) {
        Some(FeatureKind::Pattern(p)) => &p.objects,
        Some(FeatureKind::Mirror(m)) => &m.objects,
        _ => return false,
    };
    match objects {
        PlacedObjects::Features(set) => set.compute == Compute::Optimized,
        objects => matches!(objects, PlacedObjects::Faces(_)),
    }
}

/// Hülle dessen, was die Schritte hinzufügen oder wegnehmen; ohne Werkzeug (nur Rundungen)
/// keine.
pub fn steps_box(doc: &Document, steps: &[FeatureId]) -> Option<(DVec3, DVec3)> {
    let kernel = &doc.kernel;
    let boxes = steps
        .iter()
        .filter(|s| !copies_faces(doc, **s))
        .filter_map(|s| plays_of(doc, kernel, *s, None).ok())
        .flatten()
        .flat_map(|p| match p.action {
            Action::Combine { tools, .. } => tools,
            _ => Vec::new(),
        })
        .filter_map(|t| exact_box(&t.solid, &kernel.tolerance));
    boxes.reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

impl PatternStep {
    /// Die nicht abgewählten Lagen mit der festen Nummer ihres Exemplars, ohne Original.
    pub(super) fn feature_places(
        &self,
        doc: &Document,
        kernel: &AnalyticKernel,
        solids: &[&Solid],
        set: &FeatureSet,
    ) -> Result<Vec<(usize, DMat4)>, FeatureError> {
        let tol = &kernel.tolerance;
        // Nur für „Pfadrichtung“: die Mitte dessen, was die Schritte hinzufügen oder wegnehmen.
        let middle = || {
            let hull = steps_box(doc, &set.steps);
            hull.map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5)
        };
        let motions = self.layout.motions(doc, solids, tol, middle)?;
        let copies = motions.into_iter().filter(|(at, _)| self.is_copy(at));
        Ok(copies.map(|(at, m)| (place_number(at), m)).collect())
    }
}

impl Document {
    pub(super) fn solids_before(&self, at: usize) -> Vec<&Solid> {
        let visible = self.visible_at(at);
        visible.iter().filter_map(|r| self.body(*r)).collect()
    }
}

/// Alle Schritte von `set` in der Reihenfolge der Zeitleiste, an jeder Lage.
fn plays(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    set: &FeatureSet,
    places: &[(usize, DMat4)],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Play>, FeatureError> {
    let mut order = set.steps.clone();
    order.sort_by_key(|s| doc.index_of(*s));
    let steps: Arc<[FeatureId]> = order.clone().into();
    if set.compute == Compute::Optimized {
        return optimized_plays(doc, id, &steps, places, cancel);
    }
    let at: Moves = places
        .iter()
        .map(|(place, matrix)| Move {
            id,
            place: *place,
            matrix: *matrix,
            compute: set.compute,
            steps: steps.clone(),
        })
        .collect();
    let mut out = Vec::new();
    let mut repeats = 0;
    for step in order {
        let inner = plays_of(doc, kernel, step, cancel)?;
        repeats += inner.iter().map(Play::repeats).sum::<usize>() * at.len();
        if repeats > MAX_REPEATS {
            return Err(too_many(MAX_REPEATS));
        }
        out.extend(inner.into_iter().map(|p| p.at_each(&at)));
    }
    Ok(out)
}

/// Schritt und Nummer des Exemplars je Ebene der Verschachtelung.
pub(super) type CopyPath = Vec<(FeatureId, usize)>;

/// Ist die Kopie von `source` am Ende von `path` eine Kopie des Körpers `key` entlang `rest`? Die
/// inneren Kopien stehen selbst im Dokument, darum passt auch ein Teil des Wegs.
fn is_copy_of(source: BodyKey, path: &CopyPath, key: BodyKey, rest: &CopyPath) -> bool {
    let inner = path.len().checked_sub(rest.len());
    inner.is_some_and(|n| path[n..] == rest[..] && inner_key(source, &path[..n]) == key)
}

/// Kennung der Kopie von `source` im Dokument.
fn inner_key(source: BodyKey, path: &[(FeatureId, usize)]) -> BodyKey {
    path.iter()
        .fold(source, |k, (id, place)| piece_key(*id, k, *place, &[]))
}

/// Woher ein Körper der Werkbank kommt.
#[derive(Clone, PartialEq)]
pub(super) enum Stock {
    /// Er stand schon vor dem Schritt da.
    Given(BodyRef),
    /// Kopie eines neuen Körpers.
    Copied(BodyKey, CopyPath),
    /// Eine Kopie, die beim Verbinden nichts traf, oder ein abgeschnittenes Stück.
    Loose,
}

#[derive(Clone)]
pub(super) struct BenchBody {
    pub(super) solid: Solid,
    pub(super) key: BodyKey,
    /// Platzhalter für [`Candidate::body`].
    pub(super) handle: BodyRef,
    pub(super) stock: Stock,
    pub(super) of: Option<BodyRef>,
    pub(super) touched: bool,
}

/// Was an Kopien von Bohrungen nicht ging, je mit dem Grund.
#[derive(Default)]
pub(super) struct Faults {
    pub(super) whole: Vec<String>,
    pub(super) partial: Vec<String>,
}

impl Faults {
    /// Warnungen aus den Texten für ganz und für teilweise Fehlendes.
    fn warnings(
        &self,
        whole: impl Fn(usize, &str) -> String,
        partial: impl Fn(usize, &str) -> String,
    ) -> Vec<String> {
        let one = |list: &[String], text: &dyn Fn(usize, &str) -> String| {
            list.first().map(|cause| text(list.len(), cause))
        };
        let both = [one(&self.whole, &whole), one(&self.partial, &partial)];
        both.into_iter().flatten().collect()
    }
}

pub(super) struct Bench<'a> {
    pub(super) doc: &'a Document,
    pub(super) kernel: &'a AnalyticKernel,
    pub(super) id: FeatureId,
    pub(super) compute: Compute,
    pub(super) cancel: Option<&'a AtomicBool>,
    /// Bohrungen, die sich nicht schneiden ließen.
    uncut: Faults,
    /// Bohrungen, deren Gewinde sich nicht modellieren ließ.
    pub(super) smooth: Faults,
    /// „Optimierte“ Kopien eines Kegellochs, deren Spitze im Material läge.
    pub(super) tips: usize,
    /// Lag eine Kopie genau auf einer Bohrung, die schon da ist?
    settled: bool,
    /// Wände des Schritts „Gewinde“, auf denen das Original oder eine andere Kopie schon genau so
    /// sitzt, am Ort des Originals und mit dem Weg der Kopie: Dort bleibt alles, wie es ist (M-G3).
    kept: Vec<(CopyPath, ThreadedWall)>,
    pub(super) bodies: Vec<BenchBody>,
    absorbed: Vec<BodyRef>,
    /// Zu jedem Eintrag von `absorbed` der Körper, in dem er aufging.
    taken_by: Vec<Option<BodyRef>>,
    /// Körper, in dem zuletzt ein anderer aufging.
    joined: Option<BodyRef>,
    made: usize,
}

pub(super) fn path_of(moves: &[Move]) -> CopyPath {
    moves.iter().map(|m| (m.id, m.place)).collect()
}

impl Bench<'_> {
    pub(super) fn keys(&self) -> Vec<BodyKey> {
        self.bodies.iter().map(|b| b.key).collect()
    }

    pub(super) fn add(&mut self, solid: Solid, key: BodyKey, stock: Stock, of: Option<BodyRef>) {
        self.made += 1;
        self.bodies.push(BenchBody {
            solid,
            key,
            // Kein Körper des Dokuments hat so einen Platz.
            handle: BodyRef {
                feature: self.id,
                index: usize::MAX - self.made,
            },
            stock,
            of,
            touched: true,
        });
    }

    /// Feste Kennung der Kopie von `source` an der Lage `moves`.
    pub(super) fn copy_key(&self, source: BodyKey, moves: &[Move]) -> BodyKey {
        let taken = self.keys();
        moves
            .iter()
            .fold(source, |k, m| piece_key(m.id, k, m.place, &taken))
    }

    pub(super) fn takes_part(b: &BenchBody, changed: &[BodyKey]) -> bool {
        match &b.stock {
            Stock::Given(_) => changed.contains(&b.key),
            Stock::Copied(source, path) => {
                (0..path.len()).any(|n| changed.contains(&inner_key(*source, &path[..n])))
            }
            Stock::Loose => true,
        }
    }

    /// Alle Werkzeuge des Schritts von `t` mit den Grenzen am Ort der Kopie.
    fn rebuilt(&self, t: &Tool) -> Result<Vec<Solid>, FeatureError> {
        let step = t.of.feature;
        let at = self
            .doc
            .index_of(step)
            .ok_or(FeatureError::UnknownFeature)?;
        let home = Home::new(t.moves.iter().map(Move::level).collect());
        let kind = &self.doc.features[at].kind;
        let visible = self.doc.visible_at(at);
        tools_for(self.doc, self.kernel, step, kind, &visible, &home)
    }

    /// Merkt die Kopien des Schritts „Gewinde“ vor, die genau auf dem Original oder einer Kopie
    /// von vorher liegen. „Optimiert“ kann das nicht, die Meldung sagt warum.
    fn keep_threads(&mut self, plays: &[Play]) -> Result<(), FeatureError> {
        let tol = &self.kernel.tolerance;
        let all = || {
            plays.iter().flat_map(|p| match &p.action {
                Action::Thread { source, moves } => {
                    moves.iter().map(move |m| (source, m)).collect()
                }
                _ => Vec::new(),
            })
        };
        let before: Vec<ThreadedWall> = all()
            .flat_map(|(source, m)| source.walls(&m[..m.len().saturating_sub(1)], m))
            .collect();
        let mut kept = Vec::new();
        for (source, m) in all() {
            for (wall, there) in source.walls(&[], m).into_iter().zip(source.walls(m, m)) {
                if !before.iter().any(|b| b.is_same(&there, tol)) {
                    continue;
                }
                if m.last().is_some_and(|m| m.compute == Compute::Optimized) {
                    return Err(invalid(if wall.internal {
                        tr!("pattern-error-bore-on-itself")
                    } else {
                        tr!("pattern-error-thread-on-itself")
                    }));
                }
                kept.push((path_of(m), wall));
            }
        }
        self.kept = kept;
        Ok(())
    }

    /// Ist das Gewinde aus `source` an der Lage `moves` schon da?
    pub(super) fn is_kept(&self, moves: &[Move], wall: &ThreadedWall) -> bool {
        let tol = &self.kernel.tolerance;
        let path = path_of(moves);
        let mut kept = self.kept.iter();
        kept.any(|(p, k)| *p == path && k.is_same(wall, tol))
    }

    fn combine(
        &mut self,
        (op, merge, refused): (BodyOp, bool, Refused),
        tools: &[Tool],
        changed: &[BodyKey],
    ) -> Result<(), FeatureError> {
        let mut free = Vec::with_capacity(tools.len());
        let tol = &self.kernel.tolerance;
        for t in tools {
            let path = path_of(&t.moves);
            let mut kept = self.kept.iter();
            if kept.any(|(p, wall)| *p == path && wall.is_made_by(&t.solid, tol)) {
                continue;
            }
            let Some(bore) = &t.bore else {
                free.push(t.clone());
                continue;
            };
            let there = (moved_frame(&t.moves, &bore.frame), bore.radius);
            self.settled |= self.is_bored(&there, changed);
            let tap = bore.tap.as_ref().map(|tap| tap.at(&t.moves));
            if !tap.is_some_and(|tap| self.is_tapped(&tap, changed)) {
                free.push(t.clone());
                continue;
            }
            self.settled = true;
            // Von einer Bohrung mit Senkung fehlt dort noch die Senkung.
            if let Some(sink) = &bore.sink {
                free.push(Tool {
                    solid: sink.clone(),
                    limited: None,
                    ..t.clone()
                });
            }
        }
        if free.is_empty() {
            return Ok(());
        }
        let threaded = free
            .iter()
            .any(|t| t.bore.as_ref().is_some_and(|b| b.tap.is_some()));
        let tools = free;
        let mut solids = Vec::with_capacity(tools.len());
        // Zuletzt gebaute Werkzeuge: Die eines Exemplars liegen hintereinander.
        let mut built: Option<(CopyPath, Vec<Solid>)> = None;
        for t in &tools {
            let adjusted = t.moves.iter().all(|m| m.compute == Compute::Adjusted);
            let Some(n) = t.limited.filter(|_| adjusted) else {
                let solid = moved_solid(&t.moves, &t.solid)?;
                solids.push(if t.exits.is_empty() {
                    solid
                } else {
                    let with = self.bodies.iter().filter(|b| Self::takes_part(b, changed));
                    let bounds: Vec<_> = with
                        .filter_map(|b| crate::combine::body_bounds(self.doc, &b.solid))
                        .collect();
                    shortened(self.kernel, solid, &t.exits, &t.moves, &bounds)?
                });
                continue;
            };
            let path = path_of(&t.moves);
            if built.as_ref().is_none_or(|(p, _)| *p != path) {
                built = Some((path, self.rebuilt(t)?));
            }
            // Ein Ziel kann ein Werkzeug nicht verschwinden lassen, nur ändern.
            let solid = built.as_ref().and_then(|(_, all)| all.get(n));
            solids.push(moved_solid(&t.moves, solid.unwrap_or(&t.solid))?);
        }
        match op {
            BodyOp::NewBody => {
                for (t, solid) in tools.iter().zip(solids) {
                    let key = self.copy_key(t.source, &t.moves);
                    let stock = Stock::Copied(t.source, path_of(&t.moves));
                    self.add(solid, key, stock, Some(t.of));
                }
            }
            // Einzeln: Nur so ist klar, welche Kopie frei bleibt.
            BodyOp::Join => {
                for (t, solid) in tools.iter().zip(solids) {
                    let key = self.copy_key(t.source, &t.moves);
                    if let Some(free) = self.apply(op, merge, refused, vec![solid], changed)? {
                        for solid in free {
                            self.add(solid, key, Stock::Loose, Some(t.of));
                        }
                    }
                }
            }
            BodyOp::Cut | BodyOp::Intersect => {
                let done = self.apply(op, merge, refused, solids, changed);
                done.map_err(|e| match e {
                    FeatureError::Kernel(cause) if threaded => {
                        invalid(tr!("pattern-error-thread-meets", cause = cause))
                    }
                    e => e,
                })?;
            }
        }
        Ok(())
    }

    /// Verrechnet `tools` mit den beteiligten Körpern; `Some` sind Werkzeuge, die beim Verbinden
    /// nichts trafen.
    fn apply(
        &mut self,
        op: BodyOp,
        merge: bool,
        refused: Refused,
        tools: Vec<Solid>,
        changed: &[BodyKey],
    ) -> Result<Option<Vec<Solid>>, FeatureError> {
        let with = self.bodies.iter().filter(|b| Self::takes_part(b, changed));
        let with: Vec<BodyRef> = with.map(|b| b.handle).collect();
        self.apply_to(op, merge, refused, tools, &with)
    }

    /// [`Bench::apply`] mit genau den Körpern `with`.
    pub(super) fn apply_to(
        &mut self,
        op: BodyOp,
        merge: bool,
        refused: Refused,
        mut tools: Vec<Solid>,
        with: &[BodyRef],
    ) -> Result<Option<Vec<Solid>>, FeatureError> {
        let join = op == BodyOp::Join;
        let id = if join { JOINING } else { self.id };
        if join {
            for t in &mut tools {
                reorigin(t, self.id, JOINING);
            }
        }
        let offered: Vec<Candidate> = self
            .bodies
            .iter()
            .filter(|b| with.contains(&b.handle))
            .map(|b| Candidate {
                body: b.handle,
                solid: &b.solid,
                key: b.key,
                name: String::new(),
            })
            .collect();
        let marks: Vec<Option<FaceTag>> = if refused == Refused::Skip {
            let mark = |t: &Solid| t.faces.iter().find_map(|(_, f)| f.tag.clone());
            tools.iter().map(mark).collect()
        } else {
            Vec::new()
        };
        let done = combine_candidates(
            self.doc,
            self.kernel,
            id,
            op,
            tools,
            offered,
            true,
            Seams::of(merge, false),
            refused,
        );
        let done = match done {
            // Ein Exemplar neben dem Körper fällt still weg.
            Err(e) if e == no_target() => return Ok(None),
            done => done?,
        };
        let mut done = done;
        if join {
            for b in &mut done.bodies {
                // Überlappen sich zwei Kopien, zerfällt ihr gemeinsamer Deckel in drei Stücke;
                // jeder Durchgang nimmt eines dazu.
                while merge
                    && let Some(whole) =
                        merge_same_faces_at(b, &self.kernel.tolerance, Some(JOINING.0))
                {
                    *b = whole;
                }
                reorigin(b, JOINING, self.id);
            }
        }
        if join && done.joined.is_none() {
            return Ok(Some(done.bodies));
        }
        let owners = piece_owners(id, &self.keys(), &done.piece_keys);
        let owners: Vec<Option<BodyRef>> = owners.into_iter().map(|n| self.bodies[n?].of).collect();
        let mut solids = done.bodies.into_iter();
        for (r, solid) in done.participants.iter().zip(solids.by_ref()) {
            if let Some(b) = self.bodies.iter_mut().find(|b| b.handle == *r) {
                b.solid = solid;
                b.touched = true;
            }
        }
        let into = done.joined.and_then(|n| done.participants.get(n));
        for r in &done.absorbed {
            if let Some(n) = self.bodies.iter().position(|b| b.handle == *r)
                && let Stock::Given(given) = self.bodies.remove(n).stock
            {
                self.absorbed.push(given);
                self.taken_by.push(into.copied());
                self.joined = into.copied().or(self.joined);
            }
        }
        for ((solid, key), of) in solids.zip(done.piece_keys).zip(owners) {
            let taken = self.keys();
            let key = if taken.contains(&key) {
                piece_key(self.id, key, 1, &taken)
            } else {
                key
            };
            self.add(solid, key, Stock::Loose, of);
        }
        for (n, mark) in marks.iter().enumerate() {
            let Some(first) = done.tangent_tools.iter().find(|u| u.tool == n) else {
                continue;
            };
            let cuts = |b: &BenchBody| {
                let mark = mark.as_ref();
                mark.is_some_and(|m| !b.solid.faces_with_tag(m).is_empty())
            };
            let list = if self.bodies.iter().any(cuts) {
                &mut self.uncut.partial
            } else {
                &mut self.uncut.whole
            };
            list.push(match &first.cause {
                FeatureError::Kernel(text) => text.clone(),
                other => other.to_string(),
            });
        }
        Ok(None)
    }

    /// Die Kante zu `r` an einer Kopie: Körper und Kante.
    fn edge(&self, r: &EdgeRef, moves: &[Move]) -> Option<(usize, BlendEdge)> {
        let solids: Vec<&Solid> = self.bodies.iter().map(|b| &b.solid).collect();
        let tol = &self.kernel.tolerance;
        let there = moved_edge(moves, r);
        if let Ok(found) = resolve_edge(&solids, &there, tol) {
            let edge = BlendEdge {
                edge: found.edge,
                first_face: first_face(solids[found.body], found.edge, &there.a),
            };
            // „Identisch“ rundet wie Fusion nicht an einer frei gebliebenen Kopie.
            let loose = self.bodies[found.body].stock == Stock::Loose;
            return (self.compute == Compute::Adjusted || !loose).then_some((found.body, edge));
        }
        if self.compute == Compute::Identical {
            return None;
        }
        // Der Nachbar fehlt, etwa die Platte unter einem freien Zapfen: die Kante der eigenen
        // Fläche an derselben Stelle.
        let sides = [(&r.a, &there.a), (&r.b, &there.b)];
        sides
            .into_iter()
            .filter(|(was, _)| is_own(moves, was))
            .find_map(|(_, own)| {
                solids.iter().enumerate().find_map(|(n, s)| {
                    let edge = edge_at(s, own, &there, tol.linear * 100.0, tol)?;
                    let first_face = first_face(s, edge.edge, own);
                    Some((
                        n,
                        BlendEdge {
                            edge: edge.edge,
                            first_face,
                        },
                    ))
                })
            })
    }

    fn blend(
        &mut self,
        step: FeatureId,
        edges: &[EdgeRef],
        art: &BlendArt,
        chain: bool,
        moves: &[Move],
    ) -> Result<(), FeatureError> {
        let name = || {
            let f = self.doc.feature(step);
            f.map(|f| f.name.to_string()).unwrap_or_default()
        };
        // Kanten anderer Schritte bleiben wie in Fusion an den Kopien weg.
        let own = |e: &&EdgeRef| is_own(moves, &e.a) || is_own(moves, &e.b);
        let edges: Vec<&EdgeRef> = edges.iter().filter(own).collect();
        if edges.is_empty() {
            return Err(invalid(tr!("pattern-error-edge-alone", name = name())));
        }
        let mut by_body: Vec<(usize, Vec<BlendEdge>)> = Vec::new();
        for r in edges {
            let (body, edge) = self
                .edge(r, moves)
                .ok_or_else(|| invalid(tr!("pattern-error-no-edge", name = name())))?;
            match by_body.iter_mut().find(|(b, _)| *b == body) {
                Some((_, list)) => list.push(edge),
                None => by_body.push((body, vec![edge])),
            }
        }
        for (n, edges) in by_body {
            let b = &mut self.bodies[n];
            let request = BlendRequest {
                edges,
                kind: art.kernel_kind(),
                tangent_chain: chain,
            };
            let mut solid = crate::compute::blended(self.doc, self.kernel, &b.solid, &request)?;
            mark_new(&mut solid, step, moves);
            b.solid = solid;
            b.touched = true;
        }
        Ok(())
    }

    fn shell(
        &mut self,
        step: FeatureId,
        spec: &ShellSpec,
        moves: &[Move],
    ) -> Result<(), FeatureError> {
        for target in &spec.targets {
            let (key, rest) = (self.doc.body_key(target.body), path_of(moves));
            let own = |b: &BenchBody| match &b.stock {
                Stock::Copied(source, path) => is_copy_of(*source, path, key, &rest),
                _ => false,
            };
            let Some(n) = self.bodies.iter().position(own) else {
                let f = self.doc.feature(step);
                let name = f.map(|f| f.name.to_string()).unwrap_or_default();
                return Err(invalid(tr!("pattern-error-shell-alone", name = name)));
            };
            let there = ShellTarget {
                body: target.body,
                faces: target.faces.iter().map(|r| moved_face(moves, r)).collect(),
            };
            let solid = &self.bodies[n].solid;
            let pieces = crate::shell::hollow(self.doc, self.kernel, spec, &there, solid, None)?;
            for (k, mut piece) in pieces.into_iter().enumerate() {
                mark_new(&mut piece, step, moves);
                if k == 0 {
                    self.bodies[n].solid = piece;
                } else {
                    let key = piece_key(self.id, self.bodies[n].key, k, &self.keys());
                    let of = self.bodies[n].of;
                    self.add(piece, key, Stock::Loose, of);
                }
            }
        }
        Ok(())
    }

    /// Erst die veränderten Körper in alter Reihenfolge, dann die neuen.
    fn finish(self) -> Result<Computed, FeatureError> {
        let mut out = Computed {
            absorbed: self.absorbed,
            ..Computed::default()
        };
        let touched = self.bodies.into_iter().filter(|b| b.touched);
        let (old, new): (Vec<_>, Vec<_>) =
            touched.partition(|b| matches!(b.stock, Stock::Given(_)));
        if old.is_empty() && new.is_empty() {
            if let Some(cause) = self.uncut.whole.first() {
                return Err(invalid(tr!("hole-error-not-cut", cause = cause.as_str())));
            }
            if self.tips > 0 {
                return Err(invalid(tr!("pattern-error-cone-tip")));
            }
            return Err(invalid(tr!("pattern-error-no-instance-hits")));
        }
        for b in old {
            out.participants.push(b.handle);
            out.bodies.push(b.solid);
        }
        let mut warnings = self.uncut.warnings(
            |n, _| tr!("hole-warning-missing", n = n),
            |n, _| tr!("hole-warning-partial", n = n),
        );
        warnings.extend(self.smooth.warnings(
            |n, cause| tr!("hole-warning-modeled", n = n, cause = cause),
            |n, cause| tr!("hole-warning-modeled-partial", n = n, cause = cause),
        ));
        if self.tips > 0 {
            warnings.push(tr!("pattern-warning-cone-tip", n = self.tips));
        }
        out.warning = (!warnings.is_empty()).then(|| warnings.join("; "));
        let joined = self.joined;
        out.joined = out.participants.iter().position(|r| Some(*r) == joined);
        // Wer selbst aufging, gibt weiter; der Weg ist höchstens so lang wie die Liste.
        let heir = |first: &Option<BodyRef>| {
            let mut into = (*first)?;
            for _ in 0..=self.taken_by.len() {
                if let Some(place) = out.participants.iter().position(|r| *r == into) {
                    return Some(place);
                }
                let next = out.absorbed.iter().position(|r| *r == into)?;
                into = self.taken_by[next]?;
            }
            None
        };
        out.heirs = self.taken_by.iter().map(heir).collect();
        for b in new {
            out.bodies.push(b.solid);
            out.piece_keys.push(b.key);
            out.piece_sources.push(b.of);
        }
        Ok(out)
    }
}

/// Die Kante der Fläche `own`, deren Prüfpunkt höchstens `near` neben dem von `there` liegt.
fn edge_at(
    s: &Solid,
    own: &FaceRef,
    there: &EdgeRef,
    near: f64,
    tol: &planora_math::Tolerance,
) -> Option<crate::refs::ResolvedEdge> {
    let tag = own.tag();
    let mut best: Option<crate::refs::ResolvedEdge> = None;
    for faces in edge_uses(s).values() {
        let tags = || faces.iter().filter_map(|f| s.faces.get(*f)?.tag.as_ref());
        if !tags().any(|t| *t == tag) {
            continue;
        }
        for other in tags().filter(|t| **t != tag) {
            let r = EdgeRef {
                a: own.clone(),
                b: FaceRef {
                    origin: other.origin,
                    role: other.role.clone(),
                    hint: own.hint,
                },
                hint: there.hint,
            };
            let Ok(found) = resolve_edge(&[s], &r, tol) else {
                continue;
            };
            let far = |e: &crate::refs::ResolvedEdge| e.hint.distance(there.hint);
            if far(&found) <= near && best.as_ref().is_none_or(|b| far(&found) < far(b)) {
                best = Some(found);
            }
        }
    }
    best
}

/// Rechnet die Kopien aller Schritte von `set` an den Lagen `places`.
pub(super) fn repeat(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    set: &FeatureSet,
    places: &[(usize, DMat4)],
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let plays = plays(doc, kernel, id, set, places, cancel)?;
    play(
        doc,
        kernel,
        id,
        set.compute,
        plays,
        places.is_empty(),
        visible,
        cancel,
    )
}

/// Spielt `plays` auf der Werkbank ab.
#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    compute: Compute,
    mut plays: Vec<Play>,
    idle: bool,
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    for p in &mut plays {
        p.changed = heirs(doc, p.step, id, &p.changed);
    }
    if idle {
        return Ok(Computed::default());
    }
    let needed = |key: &BodyKey| plays.iter().any(|p| p.changed.contains(key));
    let bodies = visible
        .iter()
        .filter_map(|r| {
            let key = doc.body_key(*r);
            let solid = needed(&key).then(|| doc.body(*r))??.clone();
            Some(BenchBody {
                solid,
                key,
                handle: *r,
                stock: Stock::Given(*r),
                of: Some(*r),
                touched: false,
            })
        })
        .collect();
    let mut bench = Bench {
        doc,
        kernel,
        id,
        compute,
        cancel,
        uncut: Faults::default(),
        smooth: Faults::default(),
        tips: 0,
        settled: false,
        kept: Vec::new(),
        bodies,
        absorbed: Vec::new(),
        taken_by: Vec::new(),
        joined: None,
        made: 0,
    };
    // „Optimiert“ setzt die glatte Wand als Fläche ein; auf einem Gewinde geht das nicht.
    for p in &plays {
        if let Action::Thread { source, moves } = &p.action {
            let flat = |m: &&Moves| m.last().is_some_and(|m| m.compute == Compute::Optimized);
            let taps = source.taps(doc);
            for m in moves.iter().filter(flat) {
                let mut taps = taps.iter().flatten();
                if taps.any(|t| bench.is_tapped(&t.at(m), &p.changed)) {
                    return Err(invalid(tr!("pattern-error-thread-on-itself")));
                }
            }
        }
    }
    bench.keep_threads(&plays)?;
    for p in &plays {
        match &p.action {
            Action::Combine {
                op,
                merge,
                refused,
                tools,
            } => {
                bench.combine((*op, *merge, *refused), tools, &p.changed)?;
            }
            Action::Blend {
                edges,
                art,
                chain,
                moves,
            } => {
                for m in moves {
                    bench.blend(p.step, edges, art, *chain, m)?;
                }
            }
            Action::Shell { spec, moves } => {
                for m in moves {
                    bench.shell(p.step, spec, m)?;
                }
            }
            Action::Paste { source, moves } => bench.paste(source, moves, &p.changed)?,
            Action::Thread { source, moves } => {
                for m in moves {
                    bench.thread(p.step, source, m, &p.changed)?;
                }
            }
        }
    }
    // Nur Gewinde ohne den Schritt mit ihrer Wand: Es geschieht wie in Fusion nichts, der Schritt
    // sagt aber, warum.
    let only_threads = plays
        .iter()
        .all(|p| matches!(p.action, Action::Thread { .. }));
    let idle = !bench.bodies.iter().any(|b| b.touched);
    if idle && bench.kept.iter().any(|(_, w)| w.internal) {
        return Err(invalid(tr!("pattern-error-bore-on-itself")));
    }
    if idle && (only_threads || bench.settled || !bench.kept.is_empty()) {
        let lost = only_threads && !bench.settled && bench.kept.is_empty();
        return Ok(Computed {
            warning: lost.then(|| tr!("pattern-warning-thread-without-wall")),
            ..Computed::default()
        });
    }
    bench.finish()
}
