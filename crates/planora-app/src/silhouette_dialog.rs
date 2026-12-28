//! Fenster „Silhouette geteilt“ (TP 13 Etappe 3), wie in Fusion: Ansichtsrichtung, Zielkörper und
//! Vorgang.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow, slot_row};
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::pull_dialog::describe_direction;
use crate::pull_pick::{self, PickField};
use crate::split_info::silhouette_name;
use crate::state::{AppState, PickFilter};
use planora_feature::{BodyRef, DirectionRef, FeatureId, FeatureKind, Formulas, SilhouetteSpec};
use planora_i18n::tr;
use planora_kernel::face_ops::SilhouetteKind;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SilhouetteSlot {
    View,
    Body,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SilhouetteForm {
    view: Option<DirectionRef>,
    body: Option<BodyRef>,
    pub kind: SilhouetteKind,
    active: SilhouetteSlot,
    editing: Option<Editing>,
    repicked: Vec<BodyRef>,
    browser: BrowserBody,
    error: Option<Msg>,
}

impl SilhouetteForm {
    /// Neues Fenster; ein gewählter Körper wird der Zielkörper.
    pub fn new_create(state: &mut AppState) -> SilhouetteForm {
        SilhouetteForm {
            view: None,
            body: body_picks::from_selection(state).first().copied(),
            kind: SilhouetteKind::Shell,
            active: SilhouetteSlot::View,
            editing: None,
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        }
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<SilhouetteForm> {
        let FeatureKind::SilhouetteSplit(s) = &state.document.feature(id)?.kind else {
            return None;
        };
        Some(SilhouetteForm {
            view: Some(s.view.clone()),
            body: Some(s.body),
            kind: s.kind,
            active: SilhouetteSlot::View,
            editing: Editing::of(state, id),
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn view(&self) -> Option<&DirectionRef> {
        self.view.as_ref()
    }

    pub fn body(&self) -> Option<BodyRef> {
        self.body
    }

    pub fn active(&self) -> SilhouetteSlot {
        self.active
    }

    fn set_view(&mut self, view: DirectionRef) {
        self.view = Some(view);
        self.error = None;
        // Ein Feld für einen Wert: Es springt zum leeren Zielkörper weiter.
        if self.body.is_none() {
            self.active = SilhouetteSlot::Body;
        }
    }

    fn click_body(&mut self, state: &AppState, index: usize) {
        match body_picks::source_of(state, index) {
            Ok(b) => {
                self.body = (self.body != Some(b)).then_some(b);
                self.repicked.extend(self.body);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn click(&mut self, state: &mut AppState, click: PlaneClick) {
        match self.active {
            SilhouetteSlot::View => match pull_pick::direction_from_click(state, click) {
                Some(d) => self.set_view(d),
                None => self.error = Some(crate::msg!("pull-direction-bad")),
            },
            SilhouetteSlot::Body => {
                if let PlaneClick::View(p) = click
                    && let Some(b) = body_picks::body_of(p)
                {
                    self.click_body(state, b);
                }
            }
        }
    }
}

impl FaceWindow for SilhouetteForm {
    const KEY: &'static str = "silhouette_split";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-silhouette-split")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.repicked.clone()
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        let view = self
            .view
            .clone()
            .ok_or_else(|| crate::msg!("silhouette-pick-view"))?;
        let body = self
            .body
            .ok_or_else(|| crate::msg!("combine-pick-target"))?;
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::SilhouetteSplit(SilhouetteSpec {
                body,
                view,
                kind: self.kind,
            }),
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
        if let Some(d) = pull_pick::take_step_direction(state) {
            self.set_view(d);
        }
        if let Some(body) = self.browser.take(state) {
            self.click_body(state, body);
        }
    }

    fn publish(&mut self, state: &mut AppState) {
        let picking = self.active == SilhouetteSlot::View;
        let filter = if picking {
            pull_pick::filter_for(PickField::Direction)
        } else {
            PickFilter::FACES
        };
        profile_pick_ui::publish_filter(state, filter);
        pull_pick::publish_step(state, picking);
        let shown = state.extrude_preview.as_ref();
        let marks = match self.body {
            Some(b) if shown.is_none_or(|p| p.result_count() == 0) => {
                body_picks::marks_of(state, b)
            }
            _ => Vec::new(),
        };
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
        let text = self.view.as_ref();
        let text = text.map_or_else(
            || tr!("extrude-slot-empty"),
            |d| describe_direction(state, d),
        );
        let view = slot_row(
            ui,
            (tr!("silhouette-field-view"), tr!("silhouette-tip-view")),
            self.active == SilhouetteSlot::View,
            text,
            self.view.is_some(),
        );
        let body = slot_row(
            ui,
            (tr!("combine-field-target"), tr!("silhouette-tip-body")),
            self.active == SilhouetteSlot::Body,
            bodies_text(state, self.body.as_slice()),
            self.body.is_some(),
        );
        if view.chosen {
            self.active = SilhouetteSlot::View;
        }
        if body.chosen {
            self.active = SilhouetteSlot::Body;
        }
        if view.cleared {
            self.view = None;
        }
        if body.cleared {
            self.body = None;
        }
        if view.cleared || body.cleared {
            self.error = None;
        }

        ui.label(tr!("combine-field-op"));
        egui::ComboBox::from_id_salt("silhouette-kind")
            .selected_text(silhouette_name(self.kind))
            .show_ui(ui, |ui| {
                for k in [
                    SilhouetteKind::Faces,
                    SilhouetteKind::Shell,
                    SilhouetteKind::Solid,
                ] {
                    ui.selectable_value(&mut self.kind, k, silhouette_name(k));
                }
            });
        ui.end_row();
    }
}
