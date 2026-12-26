//! Felder „Objekttyp“ und „Objekte“ der Fenster „Anordnung“ und „Spiegeln“ (TP 12): Körper aus der
//! Ansicht und dem Browser, ein zweiter Klick nimmt einen heraus; oder eine Ebene, eine Achse oder
//! ein Punkt.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::face_edit_step::slot_row;
use crate::msg::Msg;
use crate::operation_ui::combo;
use crate::plane_dialog::{
    PlaneClick, SlotKind, SlotValue, base_choice, convert_raw, describe, extra_choice,
};
use crate::state::{AppState, IncludePick, PickFilter};
use crate::tool_picks::base_mark;
use planora_feature::pattern::construct::{ConstructionGeom, ConstructionRef};
use planora_feature::pattern::step::{PlacedObjects, middle_of};
use planora_feature::planes::{AxisRef, PointRef};
use planora_feature::{BodyRef, UcsPart};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_render::Pick;
use std::mem::{Discriminant, discriminant};

/// Art der Objekte. Ein Schritt nimmt nur eine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectType {
    #[default]
    Bodies,
    /// Ebene, Achse oder Punkt, je Schritt genau ein Objekt wie in Fusion.
    Construction,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ObjectPicks {
    kind: ObjectType,
    list: Vec<BodyRef>,
    construction: Option<ConstructionRef>,
    /// Beim Bearbeiten ausdrücklich neu gewählt (heilt einen verlorenen Bezug).
    pub(crate) repicked: Vec<BodyRef>,
    browser: BrowserBody,
}

impl ObjectPicks {
    /// Nimmt die Auswahl der Ansicht als Vorauswahl; die Ansicht hat danach keine mehr. Ohne
    /// Körper zählt eine gewählte Ebene, Achse oder ein Punkt. Gibt es im Dokument keinen Körper,
    /// steht „Konstruktion“ bereit.
    pub(crate) fn from_selection(state: &mut AppState) -> ObjectPicks {
        let items = state.selection.items().iter();
        let construction = items
            .filter_map(|p| construction_of(state, PlaneClick::View(*p)).ok())
            .next();
        let list = body_picks::from_selection(state);
        let construction = construction.filter(|_| list.is_empty());
        ObjectPicks {
            kind: match construction {
                Some(_) => ObjectType::Construction,
                None if list.is_empty() && state.shell_blocked().is_some() => {
                    ObjectType::Construction
                }
                None => ObjectType::Bodies,
            },
            list,
            construction,
            ..ObjectPicks::default()
        }
    }

    pub(crate) fn of(objects: &PlacedObjects) -> ObjectPicks {
        let (kind, construction) = match objects.construction() {
            Some(c) => (ObjectType::Construction, Some(c.clone())),
            None => (ObjectType::Bodies, None),
        };
        ObjectPicks {
            kind,
            list: objects.bodies().to_vec(),
            construction,
            ..ObjectPicks::default()
        }
    }

    pub(crate) fn list(&self) -> &[BodyRef] {
        &self.list
    }

    pub(crate) fn construction(&self) -> Option<&ConstructionRef> {
        self.construction.as_ref()
    }

    /// Art des Vorbilds: Ebene, Achse oder Punkt; `None` sind Körper. Wechselt sie, passen die
    /// Namen der Kopien nicht mehr.
    pub(crate) fn sort(&self) -> Option<Discriminant<ConstructionRef>> {
        self.construction.as_ref().map(discriminant)
    }

    pub(crate) fn kind(&self) -> ObjectType {
        self.kind
    }

    /// Wechselt den Objekttyp; die Auswahl ist danach leer.
    pub(crate) fn set_kind(&mut self, kind: ObjectType) {
        if self.kind != kind {
            self.kind = kind;
            self.clear();
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty() && self.construction.is_none()
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.construction = None;
    }

    /// Die Objekte des Schritts; ohne Auswahl die Meldung, was fehlt.
    pub(crate) fn placed(&self) -> Result<PlacedObjects, Msg> {
        match &self.construction {
            Some(c) => Ok(PlacedObjects::Construction(c.clone())),
            None if self.kind == ObjectType::Construction => {
                Err(crate::msg!("pattern-pick-construction"))
            }
            None if self.list.is_empty() => Err(crate::msg!("pattern-pick-objects")),
            None => Ok(self.list.clone().into()),
        }
    }

    /// Mitte der gemeinsamen Hülle, wie der Schritt sie rechnet.
    pub(crate) fn middle(&self, state: &AppState) -> Option<DVec3> {
        let tol = &state.kernel.tolerance;
        if let Some(c) = &self.construction {
            return Some(c.resolve(&state.document, tol).ok()?.middle());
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
        let body = state.body_index(*self.list.first()?)?;
        let (lo, hi) = state.bodies.get(body)?.bounds;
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
        match click {
            PlaneClick::View(p) => {
                body_picks::body_of(p).map_or(Ok(()), |body| self.toggle(state, body))
            }
            PlaneClick::Standard(_) => Ok(()),
        }
    }

    /// Der im Browser gewählte Körper seit dem letzten Bild.
    pub(crate) fn take_browser_click(&mut self, state: &mut AppState) -> Option<Result<(), Msg>> {
        let index = self.browser.take(state)?;
        (self.kind == ObjectType::Bodies).then(|| self.toggle(state, index))
    }

    /// Was die Ansicht für das Feld trifft.
    pub(crate) fn filter(&self) -> PickFilter {
        match self.kind {
            ObjectType::Bodies => PickFilter::FACES,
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
            None => bodies_text(state, &self.list),
        }
    }

    pub(crate) fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let bodies = self.list.iter();
        let mut marks: Vec<_> = bodies
            .flat_map(|b| body_picks::marks_of(state, *b))
            .collect();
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
            (ObjectType::Bodies, tr!("pattern-objects-bodies")),
            (
                ObjectType::Construction,
                tr!("pattern-objects-construction"),
            ),
        ];
        let switched = combo(ui, "pattern-object-type", &mut kind, &kinds);
        ui.end_row();
        self.set_kind(kind);

        let construction = self.kind == ObjectType::Construction;
        let tip = if construction {
            tr!("pattern-tip-construction")
        } else {
            tr!("pattern-tip-objects")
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
    let names = objects.bodies().iter().map(|b| state.body_ref_name(*b));
    names.collect::<Vec<_>>().join(", ")
}
