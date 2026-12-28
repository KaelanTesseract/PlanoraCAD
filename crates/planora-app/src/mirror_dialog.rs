//! Fenster „Spiegeln“ (TP 12), wie in Fusion: Objekte, Spiegelebene und Operation.

use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::msg::Msg;
use crate::operation_ui::combo;
use crate::pattern_dialog::ObjectType;
use crate::pattern_dialog::objects::{
    ObjectPicks, ObjectSort, RowClick, compute_name, placed_text,
};
use crate::plane_dialog::{PlaneClick, SlotKind, SlotValue, convert_raw, describe, extra_choice};
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter};
use crate::tool_picks::base_mark;
use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::pattern::features::Compute;
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::CopyNames;
use planora_feature::planes::PlaneBase;
use planora_feature::{BodyRef, FacePick, FeatureId, FeatureKind, Formulas};
use planora_i18n::tr;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorSlot {
    Objects,
    Plane,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MirrorForm {
    objects: ObjectPicks,
    plane: Option<PlaneBase>,
    /// Operation „Verbinden“ statt „Neuer Körper“.
    pub join: bool,
    names: CopyNames,
    /// Art des Vorbilds, zu dem `names` gehören.
    named: ObjectSort,
    active: MirrorSlot,
    editing: Option<Editing>,
    error: Option<Msg>,
}

impl MirrorForm {
    fn blank(objects: ObjectPicks) -> MirrorForm {
        MirrorForm {
            objects,
            plane: None,
            join: false,
            names: CopyNames::new(),
            named: ObjectSort::default(),
            active: MirrorSlot::Objects,
            editing: None,
            error: None,
        }
    }

    /// Neues Fenster; gewählte Körper werden übernommen, dann wartet die Spiegelebene.
    pub fn new_create(state: &mut AppState) -> MirrorForm {
        let mut f = MirrorForm::blank(ObjectPicks::from_selection(state));
        if !f.objects.is_empty() {
            f.active = MirrorSlot::Plane;
        }
        f
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<MirrorForm> {
        let FeatureKind::Mirror(m) = &state.document.feature(id)?.kind else {
            return None;
        };
        let mut objects = ObjectPicks::of(&m.objects);
        objects.before = Some(id);
        Some(MirrorForm {
            plane: Some(m.plane.clone()),
            join: m.join,
            names: m.names.clone(),
            named: objects.sort(),
            editing: Editing::of(state, id),
            ..MirrorForm::blank(objects)
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn objects(&self) -> &[BodyRef] {
        self.objects.list()
    }

    pub fn object_type(&self) -> ObjectType {
        self.objects.kind()
    }

    pub fn construction(&self) -> Option<&ConstructionRef> {
        self.objects.construction()
    }

    pub fn steps(&self) -> &[FeatureId] {
        self.objects.steps()
    }

    pub fn faces(&self) -> Vec<FacePick> {
        self.objects.faces()
    }

    pub fn compute(&self) -> Compute {
        self.objects.compute
    }

    pub fn set_compute(&mut self, compute: Compute) {
        self.objects.compute = compute;
    }

    pub fn set_object_type(&mut self, kind: ObjectType) {
        self.objects.set_kind(kind);
        self.active = MirrorSlot::Objects;
        self.error = None;
    }

    pub fn plane(&self) -> Option<&PlaneBase> {
        self.plane.as_ref()
    }

    pub fn active(&self) -> MirrorSlot {
        self.active
    }

    pub fn activate(&mut self, slot: MirrorSlot) {
        self.active = slot;
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) {
        let done = match self.active {
            // Eine Ebene, Achse oder ein Punkt füllt das Feld; der nächste Klick ist die Ebene.
            MirrorSlot::Objects => self.objects.click(state, click).map(|()| {
                if self.objects.construction().is_some() {
                    self.active = MirrorSlot::Plane;
                }
            }),
            MirrorSlot::Plane => {
                let value = convert_raw(state, SlotKind::Base, click, &|_| Ok(()));
                value.map(|v| self.take_plane(v))
            }
        };
        self.error = done.err();
    }

    fn take_plane(&mut self, value: SlotValue) {
        if let SlotValue::Base(b) = value {
            self.plane = Some(b);
            self.error = None;
        }
    }
}

pub fn operation_name(join: bool) -> String {
    if join {
        tr!("extrude-op-join")
    } else {
        tr!("extrude-op-new-body")
    }
}

impl FaceWindow for MirrorForm {
    const KEY: &'static str = "mirror_bodies";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-mirror")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.objects.repicked.clone()
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        let objects = self.objects.placed()?;
        // „Operation“ gibt es nur bei Körpern.
        let join = self.join && self.objects.kind() == ObjectType::Bodies;
        let plane = self.plane.clone();
        let plane = plane.ok_or_else(|| crate::msg!("mirror-pick-plane"))?;
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::Mirror(Box::new(MirrorStep {
                objects,
                plane,
                join,
                names: if self.objects.sort() == self.named {
                    self.names.clone()
                } else {
                    CopyNames::new()
                },
            })),
            formulas: Formulas::new(),
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.click(state, click);
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(done) = self.objects.take_browser_click(state) {
            self.error = done.err();
        }
    }

    fn publish(&mut self, state: &mut AppState) {
        let filter = match self.active {
            MirrorSlot::Objects => self.objects.filter(),
            MirrorSlot::Plane => PickFilter::BASES,
        };
        profile_pick_ui::publish_filter(state, filter);
        let mut marks = self.objects.marks(state);
        marks.extend(self.plane.as_ref().and_then(|b| base_mark(state, b)));
        state.set_dialog_marks(marks);
        state.extrude_grip = None;
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        _errors: &mut Vec<String>,
        _field_enter: &mut bool,
    ) {
        let on = self.active == MirrorSlot::Objects;
        if let Some(click) = self.objects.rows(ui, state, on) {
            self.active = match click {
                RowClick::Field => MirrorSlot::Objects,
                RowClick::Picked => MirrorSlot::Plane,
            };
            self.error = None;
        }

        ui.label(tr!("mirror-field-plane"))
            .on_hover_text(tr!("mirror-tip-plane"));
        let text = self.plane.as_ref().map_or_else(
            || tr!("extrude-slot-empty"),
            |b| describe(state, &SlotValue::Base(b.clone())),
        );
        ui.horizontal(|ui| {
            let on = self.active == MirrorSlot::Plane;
            if ui.selectable_label(on, text).clicked() {
                self.active = MirrorSlot::Plane;
            }
            if self.plane.is_some() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.active = MirrorSlot::Plane;
                self.plane = None;
                self.error = None;
            }
            if let Some(v) = extra_choice(ui, SlotKind::Base) {
                self.active = MirrorSlot::Plane;
                self.take_plane(v);
            }
        });
        ui.end_row();

        self.objects.compute_row(ui);
        if self.objects.kind() != ObjectType::Bodies {
            return;
        }
        ui.label(tr!("props-operation"))
            .on_hover_text(tr!("mirror-tip-operation"));
        let ops = [false, true].map(|j| (j, operation_name(j)));
        combo(ui, "mirror-op", &mut self.join, &ops);
        ui.end_row();
    }
}

/// Zeilen im Eigenschaftenfeld.
pub fn property_rows(state: &AppState, m: &MirrorStep) -> Vec<(String, String)> {
    let mut rows = vec![
        (tr!("pattern-field-objects"), placed_text(state, &m.objects)),
        (
            tr!("mirror-field-plane"),
            describe(state, &SlotValue::Base(m.plane.clone())),
        ),
    ];
    if let Some(set) = m.objects.features() {
        rows.push((tr!("pattern-field-compute"), compute_name(set.compute)));
    } else if !m.objects.bodies().is_empty() {
        rows.push((tr!("props-operation"), operation_name(m.join)));
    }
    rows
}
