//! Gemeinsamer Teil der Befehlsfenster „Entformschräge“ ([`crate::draft_dialog`]) und
//! „Zugänglichkeit“ ([`crate::access_dialog`]): die Körperliste, das Feld „Richtung“ mit Pfeil,
//! die Deckkraft, die Zeile OK/Abbrechen und der Ablauf je Bild (Wahlfelder, Pfeil, Abschluss).
//!
//! Die Fenster behalten ihre eigenen Eingaben, Titel und Vorschauen; dieses Modul kennt nur, was
//! beide gleich tun.

use crate::dialog::{Dialog, DialogSize};
use crate::inspect_windows;
use crate::mass_cache::body_index;
use crate::plane_dialog::SlotValue;
use crate::pull_pick::{PickField, PullPick};
use crate::state::AppState;
use crate::theme;
use planora_drawing::BodyKey;
use planora_feature::planes::AxisRef;
use planora_feature::{DirectionRef, PullDirection, ZEBRA_OPACITY_MAX};
use planora_i18n::tr;

/// Text des Felds „Richtung“ („X-Achse“, „XY-Ebene“, „Fläche von Quader 1“ …), wie im Fenster
/// der Ebene.
pub fn describe_direction(state: &AppState, d: &DirectionRef) -> String {
    let v = match d {
        DirectionRef::Axis(a) => SlotValue::Axis(AxisRef::Standard(*a)),
        DirectionRef::Plane(b) => SlotValue::Base(b.clone()),
        DirectionRef::Edge(e) => SlotValue::Axis(AxisRef::Edge(e.clone())),
        DirectionRef::Face(f) => SlotValue::Face(f.clone()),
        DirectionRef::ConstructionAxis(id) => SlotValue::Axis(AxisRef::Construction(*id)),
        DirectionRef::UcsAxis(id, a) => SlotValue::Axis(AxisRef::Ucs(*id, *a)),
    };
    crate::plane_dialog::describe(state, &v)
}

/// Namen der Körper für die Liste; ein Körper, den es nicht mehr gibt, heißt „gelöscht“.
pub fn body_names(state: &AppState, bodies: &[BodyKey]) -> Vec<(BodyKey, String)> {
    bodies
        .iter()
        .map(|&k| {
            let name = body_index(state, k)
                .map(|i| state.bodies[i].name.clone())
                .unwrap_or_else(|| tr!("analysis-body-gone"));
            (k, name)
        })
        .collect()
}

/// Was die gemeinsamen Teile eines Bilds an den Eingaben ändern wollen; [`Edits::apply`] schreibt
/// es nach dem Zeichnen zurück.
pub struct Edits {
    /// Das Feld, das die Klicks bekommt.
    pub pick: PickField,
    /// Der Körper, dessen Knopf „Entfernen“ gedrückt wurde.
    pub remove: Option<BodyKey>,
    /// „Entfernen“ beim Feld „Richtung“ gedrückt.
    pub clear_direction: bool,
    /// OK, Abbrechen und Esc dieses Bilds.
    ok: bool,
    cancel: bool,
    esc: bool,
}

impl Edits {
    /// Ausgangszustand mit dem aktuellen Wahlfeld `pick`.
    pub fn new(pick: PickField) -> Edits {
        Edits {
            pick,
            remove: None,
            clear_direction: false,
            ok: false,
            cancel: false,
            esc: false,
        }
    }

    /// Schreibt Körperwahl und Richtung zurück; liefert das Wahlfeld danach (leeren der Richtung
    /// schaltet auf „Richtung“).
    pub fn apply(
        &self,
        bodies: &mut Vec<BodyKey>,
        direction: &mut Option<DirectionRef>,
    ) -> PickField {
        let mut pick = self.pick;
        if let Some(k) = self.remove {
            inspect_windows::toggle_body(bodies, k);
        }
        if self.clear_direction {
            *direction = None;
            pick = PickField::Direction;
        }
        pick
    }

    /// Ausgang des Bilds: `Some(true)` bei OK, `Some(false)` bei Abbrechen, Esc oder geschlossenem
    /// Fenster (`open == false`), sonst `None`.
    pub fn outcome(&self, open: bool) -> Option<bool> {
        if self.ok {
            Some(true)
        } else if self.cancel || self.esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Das Fenster mit Titel `title` und Dock-Schlüssel `dock_key`: `body` zeichnet den Inhalt,
/// darunter steht die Zeile OK/Abbrechen (OK nur bei `can_apply`). Liefert, ob das Fenster noch
/// offen ist; OK, Abbrechen und Esc landen in `edits`.
pub fn show_window(
    ctx: &egui::Context,
    title: String,
    dock_key: &'static str,
    id: egui::Id,
    can_apply: bool,
    edits: &mut Edits,
    mut body: impl FnMut(&mut egui::Ui, &mut Edits),
) -> bool {
    let mut open = true;
    let popup_open = egui::Popup::is_any_open(ctx);
    let (mut ok, mut cancel, mut esc) = (false, false, false);
    {
        let edits = &mut *edits;
        Dialog::new(title, DialogSize::Normal)
            .dock_key(dock_key)
            .id(id)
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    body(ui, edits);
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile wie bei der Krümmungskarte: sonst belegt die Rechts-nach-
                    // links-Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::dialog::ok_pressed(ui, can_apply)
                                | ui.add_enabled(can_apply, egui::Button::new(tr!("analysis-ok")))
                                    .clicked()
                            {
                                ok = true;
                            }
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                },
            );
    }
    edits.ok = ok;
    edits.cancel = cancel;
    edits.esc = esc;
    open
}

/// Eine Zeile mit `text` links und dem Knopf „Entfernen“ rechts; liefert, ob er gedrückt wurde.
fn removable_row(ui: &mut egui::Ui, text: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(tr!("analysis-remove")).clicked() {
                clicked = true;
            }
        });
    });
    clicked
}

/// Überschrift eines Wahlfelds: ein Klick darauf wählt das Feld `field`.
fn field_heading(ui: &mut egui::Ui, edits: &mut Edits, field: PickField, title: String) {
    let head = egui::RichText::new(title).strong();
    if ui.selectable_label(edits.pick == field, head).clicked() {
        edits.pick = field;
    }
}

/// Feld „Körper“: Überschrift, Hinweis bei leerer Liste und je Körper eine Zeile mit „Entfernen“.
pub fn bodies_field(ui: &mut egui::Ui, edits: &mut Edits, names: &[(BodyKey, String)]) {
    field_heading(ui, edits, PickField::Bodies, tr!("analysis-bodies"));
    if names.is_empty() {
        ui.weak(tr!("analysis-pick-bodies"));
    }
    for (k, name) in names {
        if removable_row(ui, name) {
            edits.remove = Some(*k);
        }
    }
}

/// Feld „Richtung“ unter der Überschrift `title`: leer mit Hinweis oder der Text `text` mit
/// „Entfernen“.
pub fn direction_field(ui: &mut egui::Ui, edits: &mut Edits, title: String, text: Option<&str>) {
    ui.add_space(theme::SPACE_1);
    field_heading(ui, edits, PickField::Direction, title);
    match text {
        None => {
            ui.weak(tr!("draft-pick-direction"));
        }
        Some(text) => {
            if removable_row(ui, text) {
                edits.clear_direction = true;
            }
        }
    }
}

/// Zeile „Deckkraft“ mit Schieberegler in Prozent.
pub fn opacity_row(ui: &mut egui::Ui, opacity: &mut i64) {
    ui.add_space(theme::SPACE_1);
    ui.label(tr!("analysis-opacity"));
    ui.add(egui::Slider::new(opacity, 0..=i64::from(ZEBRA_OPACITY_MAX)).suffix(" %"));
}

/// Der Wahlmodus der Körper gilt nur im Feld „Körper“: Klicks aus Ansicht und Browser fallen
/// im Feld „Richtung“ weg.
pub fn drop_body_clicks(pick: PickField, body_pick: Option<&mut crate::center_of_mass::ComPick>) {
    if pick == PickField::Direction
        && let Some(p) = body_pick
    {
        p.clicked.clear();
    }
}

/// Eine angeklickte Richtung (Ansicht oder Ordner „Ursprung“) in die Eingaben übernehmen.
pub fn take_clicked_direction(state: &mut AppState, direction: &mut Option<DirectionRef>) {
    if let Some(d) = state.pull_pick.as_mut().and_then(|p| p.clicked.take()) {
        *direction = Some(d);
    }
}

/// Gleicht die Richtungswahl nach dem Zeichnen ab: Wahlfeld und Pfeil aus den Eingaben (Körper
/// und Richtung `direction` mit Umkehr `flip`). Liefert die Wahl für weitere Angaben des Fensters.
pub fn sync_pull<'a>(
    state: &'a mut AppState,
    pick: PickField,
    bodies: &[BodyKey],
    direction: Option<&DirectionRef>,
    flip: bool,
) -> &'a mut PullPick {
    let pull = state.pull_pick.get_or_insert_with(|| PullPick::new(pick));
    if pull.field != pick {
        pull.field = pick;
        pull.rejected = false;
    }
    let arrow = direction
        .cloned()
        .map(|reference| (bodies.to_vec(), PullDirection { reference, flip }));
    if pull.arrow != arrow {
        pull.arrow = arrow;
    }
    pull
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_removes_body_and_clearing_direction_selects_direction_field() {
        let mut edits = Edits::new(PickField::Bodies);
        edits.clear_direction = true;
        let mut bodies = Vec::new();
        let mut direction = Some(DirectionRef::Axis(planora_feature::planes::StdAxis::Z));
        let pick = edits.apply(&mut bodies, &mut direction);
        assert_eq!(pick, PickField::Direction);
        assert!(direction.is_none());
    }

    #[test]
    fn outcome_prefers_ok_then_cancel_esc_or_closed() {
        let mut edits = Edits::new(PickField::Bodies);
        assert_eq!(edits.outcome(true), None);
        assert_eq!(edits.outcome(false), Some(false));
        edits.esc = true;
        assert_eq!(edits.outcome(true), Some(false));
        edits.ok = true;
        assert_eq!(edits.outcome(false), Some(true));
    }

    #[test]
    fn drop_body_clicks_only_in_direction_field() {
        let mut pick = crate::center_of_mass::ComPick::default();
        pick.clicked.push(0);
        drop_body_clicks(PickField::Bodies, Some(&mut pick));
        assert_eq!(pick.clicked.len(), 1);
        drop_body_clicks(PickField::Direction, Some(&mut pick));
        assert!(pick.clicked.is_empty());
    }
}
