//! Fenster „Fläche versetzen“ (TP 13 Etappe 2), wie in Fusion: Flächen und Abstand mit einem Pfeil
//! längs der Außennormalen. Es legt an und bearbeitet ([`crate::face_edit_step::show`]).

use crate::extrude_dialog::{FieldUnit, Num, named_number_row};
use crate::extrude_grip::{ExtrudeGripSpec, ExtrudeGrips, GripMove};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::face_picks::FaceList;
use crate::face_source::{FaceSource, common_source, no_source_reason};
use crate::msg::Msg;
use crate::operation_ui;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter};
use planora_feature::{FacePick, FeatureId, FeatureKind, FieldKey, Formulas, OffsetFacesSpec};
use planora_i18n::tr;
use planora_render::Pick;

/// „Versatztyp“, den nur „Drücken/Ziehen“ anbietet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetType {
    /// Den Schritt ändern, aus dem die Flächen stammen.
    Existing,
    New,
    /// Wie „Vorhandenes Element ändern“, wenn es geht, sonst ein neuer Versatz.
    Automatic,
}

/// Der Versatztyp des letzten „Drücken/Ziehen“ (Messung B17: Fusion schlägt ihn wieder vor).
#[derive(Clone, Debug, Default)]
pub struct OffsetTypeMemory(std::sync::Arc<std::sync::Mutex<Option<OffsetType>>>);

impl OffsetTypeMemory {
    pub fn get(&self) -> OffsetType {
        let kept = *self.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.unwrap_or(OffsetType::Automatic)
    }

    fn set(&self, t: OffsetType) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OffsetFaceForm {
    faces: FaceList,
    /// Der neue Versatz oder der Wert des vorhandenen Elements ([`Self::source`]).
    distance: Num,
    unit: FieldUnit,
    /// `None`: aus dem Menü oder beim Bearbeiten, immer ein eigener Schritt.
    offset_type: Option<OffsetType>,
    /// Das vorhandene Element, dessen Wert das Feld zeigt.
    source: Option<FaceSource>,
    /// Wofür [`Self::source`] bestimmt wurde.
    synced: Option<(u64, OffsetType, Vec<FacePick>)>,
    editing: Option<Editing>,
    error: Option<Msg>,
    /// Stand des Felds vor einem laufenden Zug am Griff.
    grip_backup: Option<Num>,
}

impl OffsetFaceForm {
    /// Neues Fenster; gewählte Flächen gehen als Vorauswahl hinein.
    pub fn new_create(state: &mut AppState) -> OffsetFaceForm {
        let scope = state.document.param_scope();
        // Netzkörper haben keine Flächen zum Versetzen: Wer nur solche gewählt hat, bekommt den
        // Grund gesagt statt eines stillen leeren Fensters.
        let mesh_picked = state
            .selection
            .items()
            .iter()
            .any(|p| matches!(p, Pick::Face(at) if state.is_mesh(at.body)));
        let faces = FaceList::from_selection(state, false);
        let error =
            (mesh_picked && faces.is_empty()).then(|| Msg::Raw(crate::state::mesh_locked_hint()));
        OffsetFaceForm {
            faces,
            distance: Num::new(FieldKey::Abstand, 0.0, None, &scope),
            unit: FieldUnit::now(),
            offset_type: None,
            source: None,
            synced: None,
            editing: None,
            error,
            grip_backup: None,
        }
    }

    /// Fenster aus „Drücken/Ziehen“: mit „Versatztyp“, vorgegeben ist „Automatisch“.
    pub fn new_press_pull(state: &mut AppState) -> OffsetFaceForm {
        let mut f = OffsetFaceForm::new_create(state);
        f.offset_type = Some(state.offset_type_memory.get());
        f.sync_source(state);
        f
    }

    pub fn offset_type(&self) -> Option<OffsetType> {
        self.offset_type
    }

    /// Wählt den Versatztyp; das Feld folgt im nächsten Bild.
    pub fn set_offset_type(&mut self, t: OffsetType) {
        self.offset_type = Some(t);
        self.error = None;
    }

    /// Bestimmt das vorhandene Element neu, wenn sich Wahl, Versatztyp oder Modell geändert haben.
    /// Wechselt es, zeigt das Feld dessen Wert, beim neuen Versatz 0.
    fn sync_source(&mut self, state: &AppState) {
        let Some(t) = self.offset_type else {
            return;
        };
        let now = (state.document.model_edit_count(), t, self.faces.picks());
        if self.synced.as_ref() == Some(&now) {
            return;
        }
        self.synced = Some(now);
        let source = match t {
            OffsetType::New => None,
            _ => common_source(state, &self.faces.faces(state)),
        };
        if source == self.source {
            return;
        }
        let scope = state.document.param_scope();
        self.distance = match &source {
            Some(s) => {
                let key = match s.key {
                    FieldKey::Radius => FieldKey::Radius,
                    _ => FieldKey::Abstand,
                };
                Num::new(key, s.value, s.formula.clone(), &scope)
            }
            None => Num::new(FieldKey::Abstand, 0.0, None, &scope),
        };
        self.source = source;
        self.grip_backup = None;
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<OffsetFaceForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::OffsetFaces(s) = &feature.kind else {
            return None;
        };
        let formula = feature.formulas().get(&FieldKey::Abstand).cloned();
        let scope = state.document.param_scope();
        Some(OffsetFaceForm {
            faces: FaceList::of(&s.picks),
            distance: Num::new(FieldKey::Abstand, s.distance, formula, &scope),
            unit: FieldUnit::now(),
            offset_type: None,
            source: None,
            synced: None,
            editing: Editing::of(state, id),
            error: None,
            grip_backup: None,
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn pick_count(&self) -> usize {
        self.faces.len()
    }

    pub fn picks(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    /// Setzt den Text des Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        let known = key == self.distance.key;
        if known {
            self.distance.text = text.to_string();
        }
        known
    }

    /// Der zuletzt gesetzte Wert (mm), ohne den Text auszuwerten.
    pub fn value(&self, key: FieldKey) -> f64 {
        if key == self.distance.key {
            self.distance.value
        } else {
            0.0
        }
    }

    /// Übernimmt einen Zug am Griff ins Feld (die Zahl ersetzt eine Formel); Esc stellt das Feld
    /// samt Formel zurück.
    fn take_grip(&mut self, state: &mut AppState) {
        let Some(g) = state.extrude_grip.as_mut() else {
            return;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        if cancelled && let Some(old) = self.grip_backup.take() {
            self.distance = old;
        } else if let Some(GripMove::Side1(v)) = moved {
            let old = self.distance.clone();
            self.distance.set_value(v, &state.document.param_scope());
            self.grip_backup.get_or_insert(old);
            self.error = None;
        }
        if !dragging {
            self.grip_backup = None;
        }
    }
}

impl FaceWindow for OffsetFaceForm {
    const KEY: &'static str = "offset_face";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("offset-face-title")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("offset-face-pick-first"));
        }
        let (distance, formula) = self.distance.read(&state.document.param_scope())?;
        if let Some(s) = &self.source {
            let (kind, formulas) = s
                .with_value(state, distance, formula)
                .ok_or_else(|| crate::msg!("press-pull-no-existing"))?;
            return Ok(FaceStep {
                repicked: Vec::new(),
                kind,
                formulas,
                existing: Some((s.feature, self.faces.picks())),
            });
        }
        if self.offset_type == Some(OffsetType::Existing) {
            return Err(no_source_reason(state, &self.faces.faces(state)));
        }
        if distance == 0.0 {
            return Err(crate::msg!("kernel-face-op-distance"));
        }
        let formulas: Formulas = formula
            .map(|text| (FieldKey::Abstand, text))
            .into_iter()
            .collect();
        let picks = self.faces.picks();
        let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
        Ok(FaceStep {
            repicked: Vec::new(),
            kind,
            formulas,
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        let scope = state.document.param_scope();
        self.unit.sync([&mut self.distance], &scope);
        if let Some(PlaneClick::View(Pick::Face(at))) = profile_pick_ui::take_view_click(state) {
            self.error = self.faces.click(state, at, false).err();
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        self.sync_source(state);
        self.take_grip(state);
    }

    fn publish(&mut self, state: &mut AppState) {
        self.faces.refresh(state, false);
        profile_pick_ui::publish_filter(state, PickFilter::FACES);
        state.set_dialog_marks(self.faces.marks_beside_preview(state));
        let value = self.distance.read(&state.document.param_scope());
        // Ein vorhandenes Maß misst ab der Skizze: Der Pfeil sitzt mit ihm auf der Fläche.
        let anchor = self.faces.anchor().and_then(|(at, n)| match &self.source {
            None => Some((at, n)),
            Some(s) => {
                let against = s.against.or(self.faces.anchor_sinks())?;
                let dir = if against { -n } else { n };
                Some((at - dir * s.value, dir))
            }
        });
        let spec = anchor.zip(value.ok());
        let blend = |s: &FaceSource| {
            let step = state.document.feature(s.feature);
            step.is_some_and(|f| matches!(f.kind, planora_feature::FeatureKind::Verrunden { .. }))
        };
        let catch = !self.source.as_ref().is_some_and(blend);
        let spec = spec.map(|((origin, dir), (side1, _))| ExtrudeGripSpec {
            origin,
            dir,
            side1,
            side2: None,
            taper_handle: false,
            taper: 0.0,
            catch,
        });
        state.extrude_grip = spec.map(|s| ExtrudeGrips::follow(state.extrude_grip, s));
    }

    fn done(&self, state: &AppState) {
        if let Some(t) = self.offset_type {
            state.offset_type_memory.set(t);
        }
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("props-faces"))
            .on_hover_text(tr!("offset-face-tip-picks"));
        ui.horizontal(|ui| {
            ui.label(faces_text(self.faces.len()));
            if !self.faces.is_empty() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.faces.clear();
                self.error = None;
            }
        });
        ui.end_row();
        if let Some(mut t) = self.offset_type {
            ui.label(tr!("offset-face-type"))
                .on_hover_text(tr!("offset-face-tip-type"));
            let choices = [
                (OffsetType::Existing, tr!("offset-face-type-existing")),
                (OffsetType::New, tr!("offset-face-type-new")),
                (OffsetType::Automatic, tr!("offset-face-type-automatic")),
            ];
            if operation_ui::combo(ui, "offset-face-type", &mut t, &choices) {
                self.set_offset_type(t);
            }
            ui.end_row();
        }
        let scope = state.document.param_scope();
        let name = named_number_row(ui, &mut self.distance, &scope, errors, field_enter);
        if self.source.is_none() {
            name.on_hover_text(tr!("offset-face-tip-distance"));
        }
    }
}

/// „2 Flächen“ bzw. die Aufforderung bei leerer Wahl.
pub(crate) fn faces_text(n: usize) -> String {
    if n == 0 {
        tr!("extrude-slot-empty")
    } else {
        tr!("shell-picked-faces", n = n)
    }
}
