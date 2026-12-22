//! Felder der Konstruktionsachsen (TP 5c, Menü „Konstruieren“): Achse durch Zylinder, Kegel oder
//! Torus, lotrecht an einem Punkt, durch zwei Ebenen, durch zwei Punkte, durch eine Kante und
//! lotrecht zur Fläche. Seit TP 7 zeigt sie das gemeinsame Fenster „Konstruktionsgeometrie“
//! ([`crate::construct_dialog`]).
//!
//! Aufbau wie bei den Ebenen ([`crate::plane_dialog`]): Jedes Fenster hat Auswahlfelder; das
//! aktive Feld nimmt den nächsten Klick in der 3D-Ansicht ([`AppState::plane_pick`], mit dem
//! passenden [`crate::state::PickFilter`]) oder im Ordner „Ursprung“ des Browsers. Die Achse hat
//! keine Zahl, also auch kein Formelfeld. Die Vorschau zeigt die Achse in der
//! Hervorhebungsfarbe, berechnet mit [`compute_axis`], ohne das Dokument zu ändern. „OK“ ist
//! genau ein Rückgängig-Schritt, „Abbrechen“, ✕ und Esc hinterlassen nichts. „Bearbeiten“ öffnet
//! dasselbe Fenster mit den Werten einer bestehenden Achse.

use crate::axis_info::AxisCommand;
use crate::browser::error_color;
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, PlanePick, SlotKind, SlotValue, describe, extra_choice, solids,
};
use crate::state::AppState;
use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::{AxisDef, AxisFeature, AxisLine, FeatureId, FeatureKind, compute_axis};
use planora_i18n::tr;

/// Die bearbeitete Achse.
#[derive(Clone, Debug)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
}

/// Offenes Fenster einer Konstruktionsachse.
#[derive(Clone, Debug)]
pub struct AxisDialog {
    command: AxisCommand,
    editing: Option<Editing>,
    slots: Vec<Option<SlotValue>>,
    /// Feld, das den nächsten Klick bekommt.
    active: usize,
    error: Option<Msg>,
    /// Ergebnis der letzten Vorschau ([`AxisDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<(), Msg>>,
    /// Zwischenspeicher der Vorschau: Gleiche Definition am gleichen Stand von Dokument und
    /// Körpern rechnet [`AxisDialog::sync`] nicht in jedem Bild neu (das Triangulieren der Körper
    /// für die Strecke ist teuer).
    cache: Option<(PreviewKey, Result<AxisLine, Msg>)>,
    /// Zahl der gerechneten Vorschauen in [`AxisDialog::sync`] (für Tests des Zwischenspeichers).
    preview_runs: usize,
}

/// Woran sich eine Vorschau erkennen lässt: Definition, Stand des Modells
/// ([`planora_feature::Document::model_edit_count`]), der Körperliste
/// ([`AppState::bodies_revision`]) und Rückrollmarker.
#[derive(Clone, Debug, PartialEq)]
struct PreviewKey {
    def: AxisDef,
    model: u64,
    bodies: u64,
    marker: usize,
}

/// Passt der Inhalt `v` zur Art `kind` des Felds?
fn fits(kind: SlotKind, v: &SlotValue) -> bool {
    matches!(
        (kind, v),
        (SlotKind::Base, SlotValue::Base(_))
            | (SlotKind::Point, SlotValue::Point(_))
            | (SlotKind::Revolved, SlotValue::Face(_))
            | (SlotKind::FacePoint, SlotValue::FacePoint(..))
            | (SlotKind::Edge, SlotValue::Edge(_))
    )
}

/// Inhalte der Auswahlfelder einer Definition.
fn slots_of(def: &AxisDef) -> Vec<SlotValue> {
    match def {
        AxisDef::Revolved(f) => vec![SlotValue::Face(f.clone())],
        AxisDef::PerpAtPoint { face, at } => vec![SlotValue::FacePoint(face.clone(), *at)],
        AxisDef::TwoPlanes(a, b) => vec![SlotValue::Base(a.clone()), SlotValue::Base(b.clone())],
        AxisDef::TwoPoints(a, b) => {
            vec![SlotValue::Point(a.clone()), SlotValue::Point(b.clone())]
        }
        AxisDef::Edge(e) => vec![SlotValue::Edge(e.clone())],
        AxisDef::PerpToFace { plane, point } => {
            vec![
                SlotValue::Base(plane.clone()),
                SlotValue::Point(point.clone()),
            ]
        }
    }
}

impl AxisDialog {
    /// Neues, leeres Fenster für `command`.
    pub fn new(command: AxisCommand) -> AxisDialog {
        AxisDialog {
            command,
            editing: None,
            slots: vec![None; command.slots().len()],
            active: 0,
            error: None,
            previewed: None,
            cache: None,
            preview_runs: 0,
        }
    }

    /// Fenster „Bearbeiten“ für die Konstruktionsachse `id`, gefüllt mit ihren Werten; `None`
    /// für andere Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<AxisDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::Axis(af) = &f.kind else {
            return None;
        };
        Some(AxisDialog {
            command: AxisCommand::of(&af.def),
            editing: Some(Editing {
                id,
                name: f.name.clone(),
                version: f.version(),
            }),
            slots: slots_of(&af.def).into_iter().map(Some).collect(),
            active: 0,
            error: None,
            previewed: None,
            cache: None,
            preview_runs: 0,
        })
    }

    /// Wechselt die Methode (Fenster „Konstruktionsgeometrie“): Auswahlfelder gleicher Art am
    /// gleichen Platz bleiben, die übrigen werden geleert; die bearbeitete Achse bleibt.
    pub fn set_command(&mut self, command: AxisCommand) {
        if command == self.command {
            return;
        }
        let slots =
            crate::construct_dialog::keep_slots(self.command.slots(), &self.slots, command.slots());
        self.command = command;
        self.active = crate::construct_dialog::first_empty(&slots);
        self.slots = slots;
        self.error = None;
        self.previewed = None;
    }

    /// Inhalte aller Auswahlfelder (leer: `None`).
    pub fn slot_values(&self) -> &[Option<SlotValue>] {
        &self.slots
    }

    /// Setzt die Inhalte der Auswahlfelder (Typwechsel); das erste leere wird aktiv.
    pub(crate) fn put_slots(&mut self, slots: Vec<Option<SlotValue>>) {
        debug_assert_eq!(slots.len(), self.command.slots().len());
        self.active = crate::construct_dialog::first_empty(&slots);
        self.slots = slots;
    }

    /// Der Befehl des Fensters.
    pub fn command(&self) -> AxisCommand {
        self.command
    }

    /// Die bearbeitete Achse (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => self.command.label(),
        }
    }

    /// Das aktive Auswahlfeld.
    pub fn active_slot(&self) -> usize {
        self.active
    }

    /// Macht das Feld `i` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, i: usize) {
        if i < self.slots.len() {
            self.active = i;
        }
    }

    /// Inhalt des Felds `i`.
    pub fn slot(&self, i: usize) -> Option<&SlotValue> {
        self.slots.get(i)?.as_ref()
    }

    /// Füllt das aktive Feld mit `v` und macht das nächste leere Feld aktiv.
    pub fn fill(&mut self, v: SlotValue) {
        self.slots[self.active] = Some(v);
        self.error = None;
        let n = self.slots.len();
        if let Some(next) = (1..n)
            .map(|k| (self.active + k) % n)
            .find(|k| self.slots[*k].is_none())
        {
            self.active = next;
        }
    }

    /// Aktuelle Meldung des Fensters in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Nimmt einen Klick für das aktive Feld; ein unpassender Klick lässt das Feld, wie es ist,
    /// und hinterlässt eine Meldung. `true`, wenn das Feld gefüllt wurde. Ein Klick auf eine
    /// Fläche bringt seinen Weltpunkt über `state.plane_pick.hit` mit („Lotrecht an Punkt“).
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        match self.convert(state, click) {
            Ok(v) => {
                self.fill(v);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Wandelt einen Klick in den Inhalt des aktiven Felds.
    fn convert(&self, state: &AppState, click: PlaneClick) -> Result<SlotValue, Msg> {
        let kind = self.command.slots()[self.active];
        let editing = self.editing();
        let value = crate::plane_dialog::convert_raw(state, kind, click, &|id| {
            if crate::plane_dialog::is_later(state, editing, id) {
                Err(crate::msg!("axis-later-plane"))
            } else {
                Ok(())
            }
        })?;
        // Beim Bearbeiten: Geometrie aus späteren Features gibt es an der Stelle der Achse im
        // Verlauf noch nicht.
        if crate::plane_dialog::uses_later_geometry(state, editing, &value) {
            return Err(crate::msg!("axis-later-geometry"));
        }
        Ok(value)
    }

    /// Definition aus den Feldern; ein leeres Feld ergibt eine Meldung.
    pub fn definition(&self, _state: &AppState) -> Result<AxisDef, Msg> {
        if let Some(i) = self.slots.iter().position(Option::is_none) {
            return Err(crate::msg!(
                "plane-slot-empty",
                slot = self.command.slot_label(i)
            ));
        }
        let s: Vec<&SlotValue> = self.slots.iter().flatten().collect();
        let base = |v: &SlotValue| match v {
            SlotValue::Base(b) => Some(b.clone()),
            _ => None,
        };
        let point = |v: &SlotValue| match v {
            SlotValue::Point(p) => Some(p.clone()),
            _ => None,
        };
        let def = match (self.command, s.as_slice()) {
            (AxisCommand::Revolved, [SlotValue::Face(f)]) => Some(AxisDef::Revolved(f.clone())),
            (AxisCommand::PerpAtPoint, [SlotValue::FacePoint(face, at)]) => {
                Some(AxisDef::PerpAtPoint {
                    face: face.clone(),
                    at: *at,
                })
            }
            (AxisCommand::TwoPlanes, [a, b]) => base(a)
                .zip(base(b))
                .map(|(a, b): (PlaneBase, PlaneBase)| AxisDef::TwoPlanes(a, b)),
            (AxisCommand::TwoPoints, [a, b]) => point(a)
                .zip(point(b))
                .map(|(a, b): (PointRef, PointRef)| AxisDef::TwoPoints(a, b)),
            (AxisCommand::Edge, [SlotValue::Edge(e)]) => Some(AxisDef::Edge(e.clone())),
            (AxisCommand::PerpToFace, [a, b]) => base(a)
                .zip(point(b))
                .map(|(plane, point)| AxisDef::PerpToFace { plane, point }),
            _ => None,
        };
        // Passt ein Inhalt nicht zur Art seines Felds (über die Klicks nicht möglich), meldet das
        // Feld mit dem unpassenden Inhalt, dass es nicht gefüllt ist.
        def.ok_or_else(|| {
            let bad = self
                .slots
                .iter()
                .zip(self.command.slots())
                .position(|(v, kind)| !v.as_ref().is_some_and(|v| fits(*kind, v)))
                .unwrap_or(0);
            crate::msg!("plane-slot-empty", slot = self.command.slot_label(bad))
        })
    }

    /// Gerade der Achse aus den Feldern, rein berechnet (das Dokument bleibt unverändert); zum
    /// Beispiel „Der Punkt liegt nicht auf der Fläche“, wenn der gespeicherte Punkt neben der
    /// Fläche liegt.
    pub fn preview(&self, state: &AppState) -> Result<AxisLine, Msg> {
        let def = self.definition(state)?;
        compute_axis(
            &state.document,
            &AxisFeature { def },
            &solids(state),
            &state.kernel.tolerance,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }

    /// Wie [`AxisDialog::preview`], aber aus dem Zwischenspeicher, solange Definition, Modell,
    /// Körperliste und Marker gleich sind.
    fn cached_preview(&mut self, state: &AppState) -> Result<AxisLine, Msg> {
        let def = self.definition(state)?;
        let key = PreviewKey {
            def,
            model: state.document.model_edit_count(),
            bodies: state.bodies_revision,
            marker: state.document.marker(),
        };
        if let Some((k, r)) = &self.cache
            && *k == key
        {
            return r.clone();
        }
        self.preview_runs += 1;
        let r = compute_axis(
            &state.document,
            &AxisFeature {
                def: key.def.clone(),
            },
            &solids(state),
            &state.kernel.tolerance,
        )
        .map_err(|e| Msg::Raw(e.to_string()));
        self.cache = Some((key, r.clone()));
        r
    }

    /// Zahl der in [`AxisDialog::sync`] gerechneten Vorschauen (Zwischenspeicher, Tests).
    pub fn preview_runs(&self) -> usize {
        self.preview_runs
    }

    /// „OK“: legt die Achse an bzw. ändert sie (ein Schritt). Lässt sie sich nicht berechnen,
    /// bleibt das Dokument unverändert und die Meldung steht im Fenster.
    pub fn ok(&mut self, state: &mut AppState) -> Result<FeatureId, String> {
        let result = self.ok_msg(state);
        match &result {
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e.clone());
            }
            // Übernommen: Der Marker der Bearbeitung kehrt zurück (Spec §4.10).
            Ok(id) => state.end_edit_of(*id),
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&self, state: &mut AppState) -> Result<FeatureId, Msg> {
        let def = self.definition(state)?;
        self.preview(state)?;
        match &self.editing {
            None => state.add_axis(def).map_err(Msg::Raw),
            Some(e) => {
                let current = state.document.feature(e.id).map(|f| f.version());
                if current != Some(e.version) {
                    return Err(crate::feature_dialog::stale_message());
                }
                state
                    .update_axis(e.id, def)
                    .map(|()| e.id)
                    .map_err(Msg::Raw)
            }
        }
    }

    /// Beendet die Auswahl (Fenster geschlossen): Ansicht und Browser wählen wieder normal.
    pub fn finish(state: &mut AppState) {
        state.plane_pick = None;
        state.set_hover(None);
    }

    /// Holt einen Klick ab und gibt Filter und Vorschau an Ansicht und Browser; liefert die
    /// Vorschau (oder warum es keine gibt).
    pub fn sync(&mut self, state: &mut AppState) -> Result<AxisLine, Msg> {
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        let result = self.cached_preview(state);
        let axis_preview = result.as_ref().ok().and_then(|l| state.axis_display(l));
        state.plane_pick = Some(PlanePick {
            filter: self.command.slots()[self.active].filter(),
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview,
            point_preview: None,
            grip: None,
            second: None,
        });
        self.previewed = Some(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result
    }

    /// Felder der Methode im Fenster „Konstruktionsgeometrie“ (Auswahlfelder, Meldungen);
    /// Rahmen, OK und Abbrechen zeichnet [`crate::construct_dialog::ConstructDialog::show`].
    /// Die Vorschau kommt aus dem letzten [`AxisDialog::sync`].
    pub fn body_ui(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
    ) -> crate::construct_dialog::BodyOut {
        egui::Grid::new(("axis_slots", self.editing()))
            .num_columns(2)
            .show(ui, |ui| {
                for (i, kind) in self.command.slots().iter().enumerate() {
                    ui.label(self.command.slot_label(i));
                    ui.horizontal(|ui| {
                        let text = self.slots[i]
                            .as_ref()
                            .map_or_else(|| kind.prompt(), |v| describe(state, v));
                        if ui.selectable_label(self.active == i, text).clicked() {
                            self.active = i;
                        }
                        if let Some(v) = extra_choice(ui, *kind) {
                            self.active = i;
                            self.fill(v);
                        }
                    });
                    ui.end_row();
                }
            });
        let dark = ui.visuals().dark_mode;
        // Warum die Vorschau fehlt (nur wenn alle Felder gefüllt sind).
        let reason = match (&self.previewed, self.slots.iter().all(Option::is_some)) {
            (Some(Err(e)), true) => Some(e.text()),
            _ => None,
        };
        for e in self.error().iter().chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        crate::construct_dialog::BodyOut {
            ready: matches!(self.previewed, Some(Ok(()))),
            enter: false,
        }
    }
}
