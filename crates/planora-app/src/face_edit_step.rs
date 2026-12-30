//! Die Schritte „Fläche versetzen“, „Fläche ersetzen“ (TP 13 Etappe 2) und „Gewinde“ (TP 11) am
//! Dokument der App: anlegen, bearbeiten und für die Vorschau auf einer Kopie rechnen; dazu der
//! gemeinsame Ablauf ihrer Fenster ([`FaceWindow`]).

use crate::background;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::ExtrudeForm;
use crate::extrude_preview::PreviewSpec;
use crate::msg::Msg;
use crate::operation_ui;
use crate::profile_pick_ui;
use crate::shell_step::{check_edit, kind_on_copy};
use crate::state::{AppState, EditOutcome, status_message};
use planora_feature::{
    BodyRef, Document, FacePick, Feature, FeatureError, FeatureId, FeatureKind, FeatureStatus,
    Formulas,
};
use planora_i18n::tr;

/// Eingaben eines Schritts samt Formeln. `kind` ist die Art des Fensters, mit `existing` die neue
/// Fassung dieses Schritts.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceStep {
    pub kind: FeatureKind,
    pub formulas: Formulas,
    /// Statt eines neuen Schritts ändert sich dieser vorhandene; dazu die gewählten Flächen für
    /// die Vorschau. Die Zeitleiste bleibt, wo sie ist.
    pub existing: Option<(FeatureId, Vec<FacePick>)>,
    /// Beim Bearbeiten ausdrücklich neu gewählte Körper, nur für die Vorschau: Ohne sie meldete
    /// sie den verlorenen Bezug weiter und sperrte „Übernehmen“.
    pub repicked: Vec<BodyRef>,
}

impl AppState {
    /// Warum sich gerade keine Fläche ändern lässt (`None`: es geht).
    pub fn face_edit_blocked(&self) -> Option<String> {
        self.shell_blocked()
    }

    /// Legt den Schritt an: ein Rückgängig-Schritt, die Körper behalten Platz und Namen. Lässt er
    /// sich nicht rechnen, bleibt das Dokument unverändert.
    pub fn add_face_step(&mut self, step: FaceStep) -> Result<FeatureId, String> {
        self.leave_edit()?;
        if let Some((id, _)) = step.existing {
            // Wie beim Anlegen: Lässt es sich nicht rechnen, bleibt das Dokument unverändert.
            if let Err(e) = face_step_on_copy(&self.document, &step, None, &|| false) {
                return self.fail(e);
            }
            self.end_sketch_for(None)?;
            let before = broken_steps(&self.document);
            self.apply_kind_edit(id, step.kind, step.formulas, &[])?;
            // Der Schritt liegt oft weit zurück: Was danach neu scheitert, soll nicht still bleiben.
            let now = broken_steps(&self.document);
            let n = now.iter().filter(|f| !before.contains(f)).count();
            if n > 0 {
                self.message = Some(tr!("press-pull-later-broken", n = n));
            }
            return Ok(id);
        }
        self.try_close_sketch()?;
        let id = self.add_checked_with(&step.kind.label(), step.kind, step.formulas)?;
        self.set_hover(None);
        self.refresh_with(None, false);
        Ok(id)
    }

    /// Übernimmt den bearbeiteten Schritt `id` (ein Rückgängig-Schritt). Lässt er sich nicht rechnen,
    /// bleibt das Dokument unverändert, auch wenn die Vorschau das noch nicht weiß.
    pub fn apply_face_step_edit(
        &mut self,
        id: FeatureId,
        step: FaceStep,
        repicked: &[BodyRef],
    ) -> Result<EditOutcome, String> {
        // Aus einem alten Schritt mit einem Werkzeug darf „Kombinieren“ werden.
        let same = |a: &FeatureKind| {
            std::mem::discriminant(a) == std::mem::discriminant(&step.kind)
                || matches!(
                    (a, &step.kind),
                    (FeatureKind::Boolean { .. }, FeatureKind::Combine(_))
                )
        };
        if !self.document.feature(id).is_some_and(|f| same(&f.kind)) {
            return self.fail(FeatureError::UnknownFeature.to_string());
        }
        // Im Fenster steht der Marker vor dem Schritt. Ein Schritt, der schon mit einem Fehler
        // dasteht, darf ihn behalten.
        let broken = |f: &Feature| matches!(f.status, FeatureStatus::Error(_));
        if !self.document.feature(id).is_some_and(broken)
            && let Err(e) = self.check_face_step(id, &step, repicked)
        {
            return self.fail(e);
        }
        self.end_sketch_for(None)?;
        self.edit_marker_behind(id);
        self.apply_kind_edit(id, step.kind, step.formulas, repicked)
    }

    /// Geht die Bearbeitung `step` des Schritts `id`? Ist die Vorschau zu genau diesen Eingaben fertig,
    /// zählt ihr Ergebnis; sonst rechnet [`check_edit`]. Mit neu gewählten Körpern
    /// wird immer frisch gerechnet.
    fn check_face_step(
        &self,
        id: FeatureId,
        step: &FaceStep,
        repicked: &[BodyRef],
    ) -> Result<(), String> {
        let preview = self.extrude_preview.as_ref();
        if let Some(preview) = preview.filter(|_| repicked.is_empty())
            && let Some(known) = preview.verdict(self, &PreviewSpec::Faces(step.clone()), Some(id))
        {
            return known;
        }
        check_edit(&self.document, id, &step.kind, &step.formulas, repicked)
    }
}

/// Was ein Auswahlfeld im Fenster in diesem Bild erlebt hat.
pub struct SlotClicks {
    /// Angeklickt: Es bekommt die nächsten Klicks der Ansicht.
    pub chosen: bool,
    /// „Entfernen“: Die Wahl fällt weg.
    pub cleared: bool,
}

/// Zeile eines Auswahlfelds: Beschriftung mit Erklärung, das Feld und „Entfernen“.
pub fn slot_row(
    ui: &mut egui::Ui,
    (label, tip): (String, String),
    active: bool,
    text: String,
    filled: bool,
) -> SlotClicks {
    ui.label(label).on_hover_text(tip);
    let clicks = ui.horizontal(|ui| {
        let chosen = ui.selectable_label(active, text).clicked();
        let cleared = filled && ui.small_button(tr!("analysis-remove")).clicked();
        SlotClicks {
            chosen: chosen || cleared,
            cleared,
        }
    });
    ui.end_row();
    clicks.inner
}

fn broken_steps(doc: &Document) -> Vec<FeatureId> {
    let broken = |f: &&Feature| matches!(f.status, FeatureStatus::Error(_));
    doc.features().iter().filter(broken).map(|f| f.id).collect()
}

/// Rechnet den Schritt auf einer Kopie des Dokuments wie das Übernehmen; dieselben Meldungen.
pub fn face_step_on_copy(
    doc: &Document,
    step: &FaceStep,
    editing: Option<FeatureId>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    if let Some((id, _)) = step.existing {
        if cancelled() {
            return Err(String::new());
        }
        let mut doc = doc.clone();
        doc.update_with_formulas(id, |k| *k = step.kind.clone(), step.formulas.clone())
            .map_err(|e| tr!("edit-rejected", error = e.to_string()))?;
        return match doc.feature(id).map(|f| f.status.clone()) {
            Some(FeatureStatus::Ok) => Ok((doc, id)),
            status => Err(status_message(status)),
        };
    }
    let new = &step.repicked;
    kind_on_copy(doc, &step.kind, &step.formulas, editing, new, cancelled)
}

/// Der Schritt, den ein Fenster bearbeitet, mit seinem Stand beim Öffnen.
#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub id: FeatureId,
    pub name: String,
    pub version: u64,
}

impl Editing {
    pub fn of(state: &AppState, id: FeatureId) -> Option<Editing> {
        let f = state.document.feature(id)?;
        Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
        })
    }
}

/// Was die Fenster „Gewinde“ und die der Schritte aus TP 13 (Flächen ändern, Kombinieren, Teilen)
/// unterscheidet; Ablauf, Vorschau und Übernehmen sind gleich ([`show`], [`run`]).
pub trait FaceWindow {
    /// Schlüssel zum Andocken, zugleich Kennung des Fensters.
    const KEY: &'static str;

    fn editing(&self) -> Option<&Editing>;
    fn own_title(&self) -> String;
    fn error_slot(&mut self) -> &mut Option<Msg>;
    /// Die Eingaben als Schritt; sonst, was noch fehlt oder nicht stimmt.
    fn step(&self, state: &AppState) -> Result<FaceStep, Msg>;
    /// Beim Bearbeiten ausdrücklich neu gewählte Körper: Ihr Bezug gilt neu, auch wenn er gleich
    /// aussieht (er kann verloren gewesen sein).
    fn repicked(&self) -> Vec<BodyRef> {
        Vec::new()
    }
    /// Holt Klicks und Züge am Griff ab.
    fn take_input(&mut self, state: &mut AppState);
    /// Meldet Wahlmodus, Hervorhebung und Griff bei der Ansicht an.
    fn publish(&mut self, state: &mut AppState);
    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    );
    /// Was unter den Feldern steht, auf `width` umgebrochen.
    fn below(&self, _ui: &mut egui::Ui, _state: &AppState, _width: f32) {}
    /// Nach dem Anlegen bzw. Übernehmen.
    fn done(&self, _state: &AppState) {}
}

pub fn title(f: &impl FaceWindow) -> String {
    match f.editing() {
        Some(e) => tr!("edit-title", name = &e.name),
        None => f.own_title(),
    }
}

/// Hält die Vorschau zu den Eingaben; ohne gültige Eingaben gibt es keine.
pub fn sync_preview(f: &impl FaceWindow, state: &mut AppState) {
    let mut pv = state.extrude_preview.take().unwrap_or_default();
    match f.step(state) {
        Ok(mut step) => {
            step.repicked = f.repicked();
            pv.request(state, step, f.editing().map(|e| e.id));
        }
        Err(_) => pv.clear(),
    }
    let dragging = state.extrude_grip.as_ref().is_some_and(|g| g.dragging())
        || state.taper_grip.as_ref().is_some_and(|g| g.dragging())
        || state.pattern_grip.as_ref().is_some_and(|g| g.dragging());
    pv.tick(state, dragging);
    state.extrude_preview = Some(pv);
}

/// Legt an bzw. übernimmt; `true` bei Erfolg, sonst steht der Grund im Fenster.
pub fn run(f: &mut impl FaceWindow, state: &mut AppState) -> bool {
    state.message = None;
    let step = match f.step(state) {
        Ok(s) => s,
        Err(e) => {
            state.message = Some(e.text());
            *f.error_slot() = Some(e);
            return false;
        }
    };
    let editing = f.editing().map(|e| (e.id, e.version));
    let repicked = f.repicked();
    let done = profile_pick_ui::finish_run(
        state,
        step,
        f.error_slot(),
        editing,
        repicked,
        |st, step| st.add_face_step(step).map(|_| ()),
        |st, step, id, new| st.apply_face_step_edit(id, step, new).map(|_| ()),
    );
    if done {
        f.done(state);
    }
    done
}

/// Zeigt das Fenster; `true`, solange es offen bleiben soll.
pub fn show<F: FaceWindow>(f: &mut F, ctx: &egui::Context, state: &mut AppState) -> bool {
    let editing = f.editing().map(|e| e.id);
    if editing.is_some_and(|id| state.document.feature(id).is_none()) {
        ExtrudeForm::finish(state);
        return false;
    }
    if background::window_done(state, f.error_slot()) {
        f.done(state);
        ExtrudeForm::finish(state);
        return false;
    }
    // Rechnet der Befehl noch, ist das Fenster gesperrt ([`background`]).
    let busy = background::running(state);
    // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
    let esc_taken = state.extrude_grip.as_ref().is_some_and(|g| g.esc_taken())
        || state.taper_grip.as_ref().is_some_and(|g| g.esc_taken())
        || state.pattern_grip.as_ref().is_some_and(|g| g.esc_taken());
    if !busy {
        f.take_input(state);
    }
    let mut open = true;
    let (mut run_now, mut cancel, mut ready) = (false, false, false);
    let mut errors: Vec<String> = Vec::new();
    let mut field_enter = false;
    let st: &AppState = state;
    Dialog::new(title(f), DialogSize::Normal)
        .dock_key(F::KEY)
        .id(egui::Id::unique(F::KEY))
        .open(&mut open)
        .show(ctx, |ui| {
            if busy {
                ui.disable();
            }
            // Abgedockt läuft der Inhalt mehrmals je Bild: neu sammeln.
            errors.clear();
            field_enter = false;
            egui::Grid::new((F::KEY, "grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| f.rows(ui, st, &mut errors, &mut field_enter));
            let width = ui.available_width();
            f.below(ui, st, width);
            let check = f.step(st);
            ready = operation_ui::notes(
                ui,
                width,
                operation_ui::Notes {
                    field_errors: &errors,
                    inputs: check.as_ref().map(|_| ()),
                    problem: None,
                    own: f.error_slot().as_ref(),
                    preview: st.extrude_preview.as_ref().and_then(|p| p.error()),
                },
            );
            if let Some(text) = st.extrude_preview.as_ref().and_then(|p| p.warning()) {
                let color = crate::mesh_body::warning_color(ui.visuals().dark_mode);
                ui.colored_label(color, text);
            }
            ui.add_space(6.0);
            crate::dialog::button_row(ui, |ui| {
                let label = if editing.is_some() {
                    tr!("tree-apply")
                } else {
                    tr!("create-create")
                };
                run_now |= ui.add_enabled(ready, egui::Button::new(label)).clicked();
                cancel |= ui.button(tr!("common-cancel")).clicked();
            });
            let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
            run_now |= enter || (field_enter && ready);
            cancel |= esc && !esc_taken;
        });
    f.publish(state);
    let was_busy = crate::extrude_preview::busy(state);
    sync_preview(f, state);
    crate::extrude_preview::request_frames(ctx, state, was_busy);
    if busy && open {
        if cancel {
            background::cancel(state);
        }
        return true;
    }
    if run_now {
        let done = run(f, state);
        if done {
            ExtrudeForm::finish(state);
        }
        return !done;
    }
    let stays = open && !cancel;
    if !stays {
        ExtrudeForm::finish(state);
        // Abbrechen beim Bearbeiten: Der Marker kehrt zurück.
        if let Some(id) = editing {
            state.end_edit_of(id);
        }
    }
    stays
}
