//! Felder „Objekttyp“ und „Objekte“ der Fenster „Anordnung“ und „Spiegeln“ (TP 12): Körper aus der
//! Ansicht und dem Browser oder Arbeitsschritte aus der Zeitleiste, dem Browser und der Ansicht oder
//! einzelne Flächen, ein zweiter Klick nimmt sie heraus; oder eine Ebene, eine Achse oder ein Punkt.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::face_edit_step::slot_row;
use crate::face_picks::FaceList;
use crate::history_bar::effective_selection;
use crate::msg::Msg;
use crate::operation_ui::combo;
use crate::plane_dialog::{
    PlaneClick, SlotKind, SlotValue, base_choice, convert_raw, describe, extra_choice,
};
use crate::state::{AppState, IncludePick, PickFilter};
use crate::tool_picks::base_mark;
use planora_feature::pattern::construct::{ConstructionGeom, ConstructionRef};
use planora_feature::pattern::faces::faces_box;
use planora_feature::pattern::features::{Compute, FeatureSet, steps_box, unsupported_reason};
use planora_feature::pattern::step::{PlacedObjects, middle_of};
use planora_feature::planes::{AxisRef, PointRef};
use planora_feature::{BodyRef, FacePick, FeatureId, UcsPart};
use planora_i18n::tr;
use planora_kernel::{Face, FaceTag, Id};
use planora_math::DVec3;
use planora_render::Pick;
use std::cell::RefCell;
use std::mem::{Discriminant, discriminant};

/// Art der Objekte. Ein Schritt nimmt nur eine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectType {
    #[default]
    Bodies,
    /// Ebene, Achse oder Punkt, je Schritt genau ein Objekt wie in Fusion.
    Construction,
    /// Arbeitsschritte.
    Features,
    /// Einzelne Flächen.
    Faces,
}

/// Hülle der Schritte oder Flächen, zu denen sie gerechnet wurde.
type Hull = (Vec<FeatureId>, Vec<FacePick>, Option<(DVec3, DVec3)>);

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ObjectPicks {
    kind: ObjectType,
    list: Vec<BodyRef>,
    construction: Option<ConstructionRef>,
    steps: Vec<FeatureId>,
    faces: FaceList,
    /// Wie der Schritt die Kopien rechnet (nur bei Arbeitsschritten).
    pub(crate) compute: Compute,
    /// Der bearbeitete Schritt: Nur frühere lassen sich wählen.
    pub(crate) before: Option<FeatureId>,
    /// Was beim Öffnen gewählt war (beim Bearbeiten der Schritt selbst), ist keine Wahl.
    started: bool,
    /// Die Griffe fragen in jedem Bild.
    hull: RefCell<Option<Hull>>,
    /// Beim Bearbeiten ausdrücklich neu gewählt (heilt einen verlorenen Bezug).
    pub(crate) repicked: Vec<BodyRef>,
    browser: BrowserBody,
}

impl ObjectPicks {
    /// Nimmt die Auswahl der Ansicht als Vorauswahl; die Ansicht hat danach keine mehr. Ohne
    /// Körper zählt eine gewählte Ebene, Achse oder ein Punkt, dann die in der Zeitleiste gewählten
    /// Schritte. Gibt es im Dokument keinen Körper, steht „Konstruktion“ bereit.
    pub(crate) fn from_selection(state: &mut AppState) -> ObjectPicks {
        let items = state.selection.items().iter();
        let construction = items
            .filter_map(|p| construction_of(state, PlaneClick::View(*p)).ok())
            .next();
        let list = body_picks::from_selection(state);
        let construction = construction.filter(|_| list.is_empty());
        let mut steps = chosen_steps(state);
        steps.retain(|s| check_step(state, *s, None).is_ok());
        if !list.is_empty() || construction.is_some() {
            steps.clear();
        }
        clear_steps(state);
        ObjectPicks {
            kind: match construction {
                Some(_) => ObjectType::Construction,
                None if !steps.is_empty() => ObjectType::Features,
                None if list.is_empty() && state.shell_blocked().is_some() => {
                    ObjectType::Construction
                }
                None => ObjectType::Bodies,
            },
            list,
            construction,
            steps,
            ..ObjectPicks::default()
        }
    }

    pub(crate) fn of(objects: &PlacedObjects) -> ObjectPicks {
        let mut picks = ObjectPicks::default();
        match objects {
            PlacedObjects::Bodies(b) => picks.list = b.clone(),
            PlacedObjects::Construction(c) => {
                picks.kind = ObjectType::Construction;
                picks.construction = Some(c.clone());
            }
            PlacedObjects::Features(set) => {
                picks.kind = ObjectType::Features;
                picks.steps = set.steps.clone();
                picks.compute = set.compute;
            }
            PlacedObjects::Faces(f) => {
                picks.kind = ObjectType::Faces;
                picks.faces = FaceList::of(f);
            }
        }
        picks
    }

    pub(crate) fn list(&self) -> &[BodyRef] {
        &self.list
    }

    pub(crate) fn construction(&self) -> Option<&ConstructionRef> {
        self.construction.as_ref()
    }

    pub(crate) fn steps(&self) -> &[FeatureId] {
        &self.steps
    }

    pub(crate) fn faces(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    /// Art des Vorbilds, bei Konstruktion auch Ebene, Achse oder Punkt. Wechselt sie, passen die
    /// Namen der Kopien nicht mehr.
    pub(crate) fn sort(&self) -> ObjectSort {
        (self.kind, self.construction.as_ref().map(discriminant))
    }

    pub(crate) fn kind(&self) -> ObjectType {
        self.kind
    }

    /// Wechselt den Objekttyp; die Auswahl ist danach leer.
    pub(crate) fn set_kind(&mut self, kind: ObjectType) {
        if self.kind != kind {
            self.kind = kind;
            // Was schon vorher gewählt war, ist auch jetzt keine Wahl.
            self.started = false;
            self.clear();
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
            && self.construction.is_none()
            && self.steps.is_empty()
            && self.faces.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.steps.clear();
        self.faces.clear();
        self.construction = None;
    }

    /// Die Objekte des Schritts; ohne Auswahl die Meldung, was fehlt.
    pub(crate) fn placed(&self) -> Result<PlacedObjects, Msg> {
        match self.kind {
            ObjectType::Construction => {
                let source = self.construction.clone();
                let source = source.ok_or_else(|| crate::msg!("pattern-pick-construction"))?;
                Ok(PlacedObjects::Construction(source))
            }
            ObjectType::Bodies if self.list.is_empty() => Err(crate::msg!("pattern-pick-objects")),
            ObjectType::Bodies => Ok(self.list.clone().into()),
            ObjectType::Faces if self.faces.is_empty() => Err(crate::msg!("pattern-pick-faces")),
            ObjectType::Faces => Ok(PlacedObjects::Faces(self.faces.picks())),
            ObjectType::Features if self.steps.is_empty() => {
                Err(crate::msg!("pattern-pick-features"))
            }
            ObjectType::Features => Ok(PlacedObjects::Features(FeatureSet {
                steps: self.steps.clone(),
                compute: self.compute,
            })),
        }
    }

    /// Hülle der gewählten Schritte oder Flächen; bei anderen Arten keine.
    fn steps_hull(&self, state: &AppState) -> Option<(DVec3, DVec3)> {
        let picks = self.faces.picks();
        let mut hull = self.hull.borrow_mut();
        match &*hull {
            Some((steps, faces, found)) if *steps == self.steps && *faces == picks => *found,
            _ => {
                let found = match self.kind {
                    ObjectType::Faces => faces_box(&state.document, &picks),
                    _ => steps_box(&state.document, &self.steps),
                };
                *hull = Some((self.steps.clone(), picks, found));
                found
            }
        }
    }

    /// Gehört die Hülle zu Schritten oder Flächen statt zu Körpern?
    fn has_hull(&self) -> bool {
        matches!(self.kind, ObjectType::Features | ObjectType::Faces)
    }

    /// Mitte der gemeinsamen Hülle, wie der Schritt sie rechnet.
    pub(crate) fn middle(&self, state: &AppState) -> Option<DVec3> {
        let tol = &state.kernel.tolerance;
        if let Some(c) = &self.construction {
            return Some(c.resolve(&state.document, tol).ok()?.middle());
        }
        if self.has_hull() {
            return self.steps_hull(state).map(|(lo, hi)| (lo + hi) * 0.5);
        }
        let index = |b: &BodyRef| state.body_index(*b);
        let bodies = self.list.iter().filter_map(index);
        let solids: Vec<_> = bodies.map(|i| &*state.bodies[i].solid).collect();
        (!solids.is_empty()).then(|| middle_of(&solids, tol))
    }

    /// Mitte und Größe des ersten Objekts; dort sitzen Griffe und Kästchen.
    pub(crate) fn anchor(&self, state: &AppState) -> Option<(DVec3, f64)> {
        if let Some(c) = &self.construction {
            let tol = &state.kernel.tolerance;
            let geom: ConstructionGeom = c.resolve(&state.document, tol).ok()?;
            return Some((geom.middle(), 0.0));
        }
        let (lo, hi) = if self.has_hull() {
            self.steps_hull(state)?
        } else {
            let body = state.body_index(*self.list.first()?)?;
            state.bodies.get(body)?.bounds
        };
        Some(((lo + hi) * 0.5, (hi - lo).length()))
    }

    /// Wählt den Körper `index` der Ansicht oder nimmt ihn heraus.
    fn toggle(&mut self, state: &AppState, index: usize) -> Result<(), Msg> {
        let body = body_picks::source_of(state, index)?;
        let before = self.list.len();
        self.list.retain(|b| *b != body);
        if self.list.len() == before {
            self.list.push(body);
            self.repicked.push(body);
        }
        Ok(())
    }

    /// Wählt den Schritt `step` oder nimmt ihn heraus.
    pub(crate) fn toggle_step(&mut self, state: &AppState, step: FeatureId) -> Result<(), Msg> {
        if let Some(n) = self.steps.iter().position(|s| *s == step) {
            self.steps.remove(n);
            return Ok(());
        }
        check_step(state, step, self.before)?;
        self.steps.push(step);
        Ok(())
    }

    fn take_construction(&mut self, new: ConstructionRef) {
        self.construction = (self.construction.as_ref() != Some(&new)).then_some(new);
    }

    /// Klick in die Ansicht oder eine Zeile der Konstruktion im Browser; Unpassendes zählt nicht.
    pub(crate) fn click(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        if self.kind == ObjectType::Construction {
            let new = construction_of(state, click)?;
            self.take_construction(new);
            return Ok(());
        }
        if self.kind == ObjectType::Features {
            return match click {
                PlaneClick::View(Pick::Face(at)) => {
                    let step = maker_of(state, at.body, at.face);
                    let step = step.ok_or_else(|| crate::msg!("pattern-pick-features"))?;
                    self.toggle_step(state, step)
                }
                _ => Ok(()),
            };
        }
        if self.kind == ObjectType::Faces {
            return match click {
                PlaneClick::View(Pick::Face(at)) => {
                    let before = self.faces.len();
                    self.faces.click(state, at, false)?;
                    let body = state.bodies.get(at.body).map(|b| b.source);
                    self.repicked
                        .extend(body.filter(|_| self.faces.len() > before));
                    Ok(())
                }
                _ => Ok(()),
            };
        }
        match click {
            PlaneClick::View(p) => {
                body_picks::body_of(p).map_or(Ok(()), |body| self.toggle(state, body))
            }
            PlaneClick::Standard(_) => Ok(()),
        }
    }

    /// Der im Browser oder in der Zeitleiste gewählte Körper oder Schritt seit dem letzten Bild.
    pub(crate) fn take_browser_click(&mut self, state: &mut AppState) -> Option<Result<(), Msg>> {
        let first = !std::mem::replace(&mut self.started, true);
        self.faces.refresh(state, false);
        if self.kind == ObjectType::Features {
            let chosen = chosen_steps(state);
            clear_steps(state);
            let done = chosen.into_iter().filter(|_| !first);
            let done = done.map(|s| self.toggle_step(state, s));
            if let Some(done) = done.reduce(|a, b| a.and(b)) {
                return Some(done);
            }
        }
        let index = self.browser.take(state)?;
        (self.kind == ObjectType::Bodies).then(|| self.toggle(state, index))
    }

    /// Was die Ansicht für das Feld trifft.
    pub(crate) fn filter(&self) -> PickFilter {
        match self.kind {
            ObjectType::Bodies | ObjectType::Features | ObjectType::Faces => PickFilter::FACES,
            ObjectType::Construction => PickFilter {
                faces: false,
                planes: true,
                axes: true,
                points: true,
                ..PickFilter::FACES
            },
        }
    }

    pub(crate) fn text(&self, state: &AppState) -> String {
        match &self.construction {
            Some(c) => construction_text(state, c),
            None if self.kind == ObjectType::Features => steps_text(state, &self.steps),
            None if self.kind == ObjectType::Faces => faces_text(self.faces.len()),
            None => bodies_text(state, &self.list),
        }
    }

    pub(crate) fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let bodies = self.list.iter();
        let mut marks: Vec<_> = bodies
            .flat_map(|b| body_picks::marks_of(state, *b))
            .collect();
        marks.extend(step_marks(state, &self.steps));
        marks.extend(self.faces.marks());
        marks.extend(self.construction.as_ref().and_then(|c| match c {
            ConstructionRef::Plane(b) => base_mark(state, b),
            ConstructionRef::Axis(AxisRef::Standard(a)) => Some(IncludePick::Axis(*a)),
            ConstructionRef::Axis(AxisRef::Construction(id)) => {
                Some(IncludePick::ConstructionAxis(*id))
            }
            ConstructionRef::Axis(AxisRef::Ucs(id, a)) => Some(IncludePick::UcsAxis(*id, *a)),
            ConstructionRef::Point(PointRef::Origin) => Some(IncludePick::Origin),
            ConstructionRef::Point(PointRef::Construction(id)) => {
                Some(IncludePick::ConstructionPoint(*id))
            }
            ConstructionRef::Point(PointRef::Ucs(id)) => Some(IncludePick::UcsOrigin(*id)),
            ConstructionRef::Axis(_) | ConstructionRef::Point(_) => None,
        }));
        marks
    }

    /// Die Zeilen „Objekttyp“ und „Objekte“. `on`: Das Feld nimmt gerade die Klicks.
    pub(crate) fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        on: bool,
    ) -> Option<RowClick> {
        ui.label(tr!("pattern-field-object-type"));
        let mut kind = self.kind;
        let kinds = [
            (ObjectType::Faces, tr!("pattern-objects-faces")),
            (ObjectType::Bodies, tr!("pattern-objects-bodies")),
            (ObjectType::Features, tr!("pattern-objects-features")),
            (
                ObjectType::Construction,
                tr!("pattern-objects-construction"),
            ),
        ];
        let switched = combo(ui, "pattern-object-type", &mut kind, &kinds);
        ui.end_row();
        self.set_kind(kind);

        let construction = self.kind == ObjectType::Construction;
        let tip = match self.kind {
            ObjectType::Construction => tr!("pattern-tip-construction"),
            ObjectType::Bodies => tr!("pattern-tip-objects"),
            ObjectType::Features => tr!("pattern-tip-features"),
            ObjectType::Faces => tr!("pattern-tip-faces"),
        };
        let label = (tr!("pattern-field-objects"), tip);
        let clicks = slot_row(ui, label, on, self.text(state), !self.is_empty());
        if clicks.cleared {
            self.clear();
        }
        if construction {
            ui.label("");
            // „Ebene“ statt „Ursprung“: So heißt hier schon der Knopf für den Punkt.
            let origin = ui.horizontal(|ui| {
                [
                    base_choice(ui, tr!("plane-slot-plane")),
                    extra_choice(ui, SlotKind::Axis),
                    extra_choice(ui, SlotKind::Point),
                ]
            });
            ui.end_row();
            let new = origin
                .inner
                .into_iter()
                .flatten()
                .find_map(construction_from);
            if let Some(new) = new {
                self.construction = Some(new);
                return Some(RowClick::Picked);
            }
        }
        (clicks.chosen || switched).then_some(RowClick::Field)
    }

    /// Die Zeile „Berechnen“, nur bei Arbeitsschritten.
    pub(crate) fn compute_row(&mut self, ui: &mut egui::Ui) {
        if self.kind != ObjectType::Features {
            return;
        }
        ui.label(tr!("pattern-field-compute"))
            .on_hover_text(tr!("pattern-tip-compute"));
        let modes = [Compute::Optimized, Compute::Identical, Compute::Adjusted];
        let modes = modes.map(|c| (c, compute_name(c)));
        combo(ui, "pattern-compute", &mut self.compute, &modes);
        ui.end_row();
    }
}

/// Art des Vorbilds, zu dem die Namen der Kopien gehören ([`ObjectPicks::sort`]).
pub(crate) type ObjectSort = (ObjectType, Option<Discriminant<ConstructionRef>>);

pub(crate) fn compute_name(c: Compute) -> String {
    match c {
        Compute::Optimized => tr!("pattern-compute-optimized"),
        Compute::Identical => tr!("pattern-compute-identical"),
        Compute::Adjusted => tr!("pattern-compute-adjusted"),
    }
}

/// Die in der Zeitleiste oder im Browser gewählten Schritte.
fn chosen_steps(state: &AppState) -> Vec<FeatureId> {
    let many = effective_selection(state);
    if many.is_empty() {
        state.selected_feature.into_iter().collect()
    } else {
        many
    }
}

/// Gibt die Wahl wieder frei: Ein zweiter Klick auf denselben Schritt zählt auch.
fn clear_steps(state: &mut AppState) {
    if state.selected_feature.is_some() {
        state.selected_feature = None;
        state.timeline_selection.clear();
        state.timeline_anchor = None;
    }
}

/// Lässt sich `step` anordnen, und liegt er vor dem bearbeiteten Schritt `before`?
fn check_step(state: &AppState, step: FeatureId, before: Option<FeatureId>) -> Result<(), Msg> {
    let doc = &state.document;
    let feature = doc
        .feature(step)
        .ok_or_else(|| crate::msg!("pattern-pick-features"))?;
    if let Some(reason) = unsupported_reason(&feature.kind) {
        return Err(Msg::Raw(reason));
    }
    if before.is_some_and(|b| doc.index_of(step) >= doc.index_of(b)) {
        return Err(crate::msg!("pattern-pick-earlier"));
    }
    Ok(())
}

/// Der Schritt, der die Fläche erzeugt hat.
fn maker_of(state: &AppState, body: usize, face: Id<Face>) -> Option<FeatureId> {
    let solid = &state.bodies.get(body)?.solid;
    let tag = solid.faces.get(face)?.tag.as_ref()?;
    Some(FeatureId(tag.origin))
}

/// Alle sichtbaren Flächen, die von den Schritten stammen.
fn step_marks(state: &AppState, steps: &[FeatureId]) -> Vec<IncludePick> {
    if steps.is_empty() {
        return Vec::new();
    }
    let bodies = state.bodies.iter().enumerate();
    let own = |tag: &FaceTag| steps.contains(&FeatureId(tag.origin));
    bodies
        .flat_map(|(n, b)| {
            let faces = b.solid.faces.iter();
            faces
                .filter(|(_, f)| f.tag.as_ref().is_some_and(own))
                .map(move |(f, _)| IncludePick::Face(n, f))
        })
        .collect()
}

/// Name des einen Schritts, sonst die Anzahl.
fn steps_text(state: &AppState, steps: &[FeatureId]) -> String {
    match steps {
        [] => tr!("extrude-slot-empty"),
        [one] => step_name(state, *one),
        more => tr!("pattern-picked-features", n = more.len()),
    }
}

/// Anzahl der gewählten Flächen.
fn faces_text(count: usize) -> String {
    match count {
        0 => tr!("extrude-slot-empty"),
        n => tr!("shell-picked-faces", n = n),
    }
}

fn step_name(state: &AppState, step: FeatureId) -> String {
    let f = state.document.feature(step);
    f.map(|f| f.name.clone()).unwrap_or_default()
}

/// Was der Nutzer in den Zeilen von [`ObjectPicks::rows`] getan hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowClick {
    /// Das Feld angeklickt oder den Objekttyp gewechselt: Es nimmt jetzt die Klicks.
    Field,
    /// Ein Objekt über einen Knopf gewählt: Weiter ins nächste Feld, wie nach einem Klick in der
    /// Ansicht.
    Picked,
}

fn construction_from(value: SlotValue) -> Option<ConstructionRef> {
    match value {
        SlotValue::Base(b) => Some(ConstructionRef::Plane(b)),
        SlotValue::Axis(a) => Some(ConstructionRef::Axis(a)),
        SlotValue::Point(p) => Some(ConstructionRef::Point(p)),
        _ => None,
    }
}

/// Ebene, Achse oder Punkt zu einem Klick; anderes ergibt die Meldung, was das Feld braucht.
fn construction_of(state: &AppState, click: PlaneClick) -> Result<ConstructionRef, Msg> {
    let kind = match click {
        PlaneClick::Standard(_)
        | PlaneClick::View(Pick::Plane(_) | Pick::UcsPart(_, UcsPart::Plane(_))) => SlotKind::Base,
        PlaneClick::View(Pick::Axis(_) | Pick::UcsPart(_, UcsPart::Axis(_))) => SlotKind::Axis,
        PlaneClick::View(Pick::Point(_) | Pick::UcsPart(_, UcsPart::Origin)) => SlotKind::Point,
        PlaneClick::View(_) => return Err(crate::msg!("pattern-pick-construction")),
    };
    let value = convert_raw(state, kind, click, &|_| Ok(()))?;
    let found = construction_from(value).ok_or_else(|| crate::msg!("pattern-pick-construction"))?;
    let tol = &state.kernel.tolerance;
    let placed = found.resolve(&state.document, tol);
    placed.map(|_| found).map_err(|e| Msg::Raw(e.to_string()))
}

pub(crate) fn construction_text(state: &AppState, c: &ConstructionRef) -> String {
    let value = match c.clone() {
        ConstructionRef::Plane(b) => SlotValue::Base(b),
        ConstructionRef::Axis(a) => SlotValue::Axis(a),
        ConstructionRef::Point(p) => SlotValue::Point(p),
    };
    describe(state, &value)
}

/// Die Objekte eines Schritts für das Eigenschaftenfeld.
pub(crate) fn placed_text(state: &AppState, objects: &PlacedObjects) -> String {
    if let Some(c) = objects.construction() {
        return construction_text(state, c);
    }
    if let Some(set) = objects.features() {
        let names = set.steps.iter().map(|s| step_name(state, *s));
        return names.collect::<Vec<_>>().join(", ");
    }
    let faces = objects.faces();
    if !faces.is_empty() {
        return faces_text(faces.iter().map(|p| p.faces.len()).sum());
    }
    let names = objects.bodies().iter().map(|b| state.body_ref_name(*b));
    names.collect::<Vec<_>>().join(", ")
}
