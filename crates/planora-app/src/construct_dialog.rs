//! Fenster „Konstruktionsgeometrie“ (TP 7, Spec 5.1, Weg A): ein gemeinsames Fenster für
//! Konstruktionsebenen, -achsen und -punkte wie in Autodesk Fusion. Oben stehen „Typ“ (Ebene,
//! Achse, Punkt) und „Methode“; darunter die Felder der Methode ([`PlaneDialog::body_ui`],
//! [`AxisDialog::body_ui`] bzw. [`PointDialog::body_ui`]), unten OK und Abbrechen.
//!
//! Jeder Menüeintrag öffnet das Fenster mit vorgewählter Methode. Ein Wechsel der Methode
//! übernimmt die Auswahlfelder, deren Art ([`SlotKind`]) am gleichen Platz gleich bleibt, und die
//! Zahl, wenn die neue Methode ein Feld derselben Einheit hat; der Rest wird geleert. Beim
//! Bearbeiten ist die Methode änderbar, der Typ nicht (gesperrt, gedämpft): Das Feature behält
//! Platz, Namen und alle Bezüge darauf. „OK“ ist genau ein Rückgängig-Schritt; Abbrechen, ✕,
//! Esc, Rechtsklick und Werkzeugwechsel hinterlassen nichts.

use crate::axis_dialog::AxisDialog;
use crate::axis_info::AxisCommand;
use crate::dialog::{Dialog, DialogSize};
use crate::plane_dialog::{ExtentChoice, PlaneCommand, PlaneDialog, SlotKind, SlotValue};
use crate::point_dialog::PointDialog;
use crate::point_info::PointCommand;
use crate::state::AppState;
use planora_feature::{FeatureId, ParamUnit};
use planora_i18n::tr;

/// Typ der Konstruktionsgeometrie (erste Liste im Fenster).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructType {
    Plane,
    Axis,
    /// Konstruktionspunkt (TP 7 E2).
    Point,
}

impl ConstructType {
    /// Reihenfolge der Liste (wie Fusion).
    pub const ALL: [ConstructType; 3] = [
        ConstructType::Plane,
        ConstructType::Axis,
        ConstructType::Point,
    ];

    /// Name in der Liste.
    pub fn label(self) -> String {
        match self {
            ConstructType::Plane => tr!("construct-type-plane"),
            ConstructType::Axis => tr!("construct-type-axis"),
            ConstructType::Point => tr!("construct-type-point"),
        }
    }

    /// Die Methoden des Typs in der Reihenfolge des Fusion-Menüs.
    pub fn methods(self) -> Vec<ConstructMethod> {
        match self {
            ConstructType::Plane => PlaneCommand::ALL
                .into_iter()
                .map(ConstructMethod::Plane)
                .collect(),
            ConstructType::Axis => AxisCommand::ALL
                .into_iter()
                .map(ConstructMethod::Axis)
                .collect(),
            ConstructType::Point => PointCommand::ALL
                .into_iter()
                .map(ConstructMethod::Point)
                .collect(),
        }
    }
}

/// Methode der Konstruktionsgeometrie (zweite Liste im Fenster).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructMethod {
    Plane(PlaneCommand),
    Axis(AxisCommand),
    Point(PointCommand),
}

impl ConstructMethod {
    /// Der Typ der Methode.
    pub fn kind(self) -> ConstructType {
        match self {
            ConstructMethod::Plane(_) => ConstructType::Plane,
            ConstructMethod::Axis(_) => ConstructType::Axis,
            ConstructMethod::Point(_) => ConstructType::Point,
        }
    }

    /// Name in der Liste (wie im Menü).
    pub fn label(self) -> String {
        match self {
            ConstructMethod::Plane(c) => c.label(),
            ConstructMethod::Axis(c) => c.label(),
            ConstructMethod::Point(c) => c.label(),
        }
    }

    /// Die Auswahlfelder der Methode.
    pub fn slots(self) -> &'static [SlotKind] {
        match self {
            ConstructMethod::Plane(c) => c.slots(),
            ConstructMethod::Axis(c) => c.slots(),
            ConstructMethod::Point(c) => c.slots(),
        }
    }
}

/// Was der Teil einer Methode im Fenster meldet ([`PlaneDialog::body_ui`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyOut {
    /// Alle Felder gültig, die Vorschau steht: OK ist frei.
    pub ready: bool,
    /// Ein Zahlenfeld wurde mit Enter verlassen (übernimmt, wenn `ready`).
    pub enter: bool,
}

/// Inhalte der Auswahlfelder nach einem Methodenwechsel: Ein Feld behält seinen Inhalt, wenn
/// die neue Methode am gleichen Platz ein Feld derselben Art hat; sonst ist es leer.
pub(crate) fn keep_slots(
    old: &[SlotKind],
    values: &[Option<SlotValue>],
    new: &[SlotKind],
) -> Vec<Option<SlotValue>> {
    new.iter()
        .enumerate()
        .map(|(i, kind)| {
            (old.get(i) == Some(kind))
                .then(|| values.get(i).cloned().flatten())
                .flatten()
        })
        .collect()
}

/// Was beim Typwechsel zwischen Ebene und Punkt außer den Auswahlfeldern mitgeht (beide haben
/// „Entlang Pfad“): Größe samt Objekt von „Auf Objekt“, die Zahl mit ihrer Einheit und die
/// Tangentenkette. Die neue Methode nimmt davon, was sie hat.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Carry {
    pub extent: Option<ExtentChoice>,
    pub number: Option<(String, ParamUnit)>,
    pub reference: Option<SlotValue>,
    pub tangent_chain: bool,
}

/// Erstes leeres Feld (bekommt den nächsten Klick), sonst das erste.
pub(crate) fn first_empty(slots: &[Option<SlotValue>]) -> usize {
    slots.iter().position(Option::is_none).unwrap_or(0)
}

/// Inhalt des Fensters: die Felder der gewählten Methode.
// Es gibt höchstens ein Fenster je Tab: Die Größe der Varianten spielt keine Rolle.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
enum Body {
    Plane(PlaneDialog),
    Axis(AxisDialog),
    Point(PointDialog),
}

/// Offenes Fenster „Konstruktionsgeometrie“.
#[derive(Clone, Debug)]
pub struct ConstructDialog {
    body: Body,
}

impl From<PlaneDialog> for ConstructDialog {
    fn from(d: PlaneDialog) -> ConstructDialog {
        ConstructDialog {
            body: Body::Plane(d),
        }
    }
}

impl From<AxisDialog> for ConstructDialog {
    fn from(d: AxisDialog) -> ConstructDialog {
        ConstructDialog {
            body: Body::Axis(d),
        }
    }
}

impl From<PointDialog> for ConstructDialog {
    fn from(d: PointDialog) -> ConstructDialog {
        ConstructDialog {
            body: Body::Point(d),
        }
    }
}

impl ConstructDialog {
    /// Neues, leeres Fenster mit vorgewählter Methode (Menüeintrag, Taste).
    pub fn new(method: ConstructMethod) -> ConstructDialog {
        match method {
            ConstructMethod::Plane(c) => PlaneDialog::new(c).into(),
            ConstructMethod::Axis(c) => AxisDialog::new(c).into(),
            ConstructMethod::Point(c) => PointDialog::new(c).into(),
        }
    }

    /// Fenster „Bearbeiten“ für die Ebene, Achse oder den Punkt `id`; `None` für andere
    /// Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ConstructDialog> {
        PlaneDialog::edit(state, id)
            .map(ConstructDialog::from)
            .or_else(|| AxisDialog::edit(state, id).map(ConstructDialog::from))
            .or_else(|| PointDialog::edit(state, id).map(ConstructDialog::from))
    }

    /// Die gewählte Methode.
    pub fn method(&self) -> ConstructMethod {
        match &self.body {
            Body::Plane(d) => ConstructMethod::Plane(d.command()),
            Body::Axis(d) => ConstructMethod::Axis(d.command()),
            Body::Point(d) => ConstructMethod::Point(d.command()),
        }
    }

    /// Der gewählte Typ.
    pub fn kind(&self) -> ConstructType {
        self.method().kind()
    }

    /// Das bearbeitete Feature (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        match &self.body {
            Body::Plane(d) => d.editing(),
            Body::Axis(d) => d.editing(),
            Body::Point(d) => d.editing(),
        }
    }

    /// Ist die Typ-Liste gesperrt? Beim Bearbeiten (Spec 5.1): Eine Ebene bleibt eine Ebene.
    pub fn type_locked(&self) -> bool {
        self.editing().is_some()
    }

    /// Titel des Fensters: „Konstruktionsgeometrie“, beim Bearbeiten „<Name> bearbeiten“.
    pub fn title(&self) -> String {
        if self.editing().is_some() {
            match &self.body {
                Body::Plane(d) => d.title(),
                Body::Axis(d) => d.title(),
                Body::Point(d) => d.title(),
            }
        } else {
            tr!("construct-title")
        }
    }

    /// Die Felder einer Ebene (`None` bei einer Achse).
    pub fn plane(&self) -> Option<&PlaneDialog> {
        match &self.body {
            Body::Plane(d) => Some(d),
            _ => None,
        }
    }

    /// Wie [`ConstructDialog::plane`], änderbar.
    pub fn plane_mut(&mut self) -> Option<&mut PlaneDialog> {
        match &mut self.body {
            Body::Plane(d) => Some(d),
            _ => None,
        }
    }

    /// Die Felder einer Achse (`None` bei einer Ebene).
    pub fn axis(&self) -> Option<&AxisDialog> {
        match &self.body {
            Body::Axis(d) => Some(d),
            _ => None,
        }
    }

    /// Wie [`ConstructDialog::axis`], änderbar.
    pub fn axis_mut(&mut self) -> Option<&mut AxisDialog> {
        match &mut self.body {
            Body::Axis(d) => Some(d),
            _ => None,
        }
    }

    /// Die Felder einer Ebene, das Fenster aufgelöst (`None` bei einer Achse).
    pub fn into_plane(self) -> Option<PlaneDialog> {
        match self.body {
            Body::Plane(d) => Some(d),
            _ => None,
        }
    }

    /// Die Felder einer Achse, das Fenster aufgelöst (`None` bei einer Ebene).
    pub fn into_axis(self) -> Option<AxisDialog> {
        match self.body {
            Body::Axis(d) => Some(d),
            _ => None,
        }
    }

    /// Die Felder eines Punkts (`None` bei Ebene und Achse).
    pub fn point(&self) -> Option<&PointDialog> {
        match &self.body {
            Body::Point(d) => Some(d),
            _ => None,
        }
    }

    /// Wie [`ConstructDialog::point`], änderbar.
    pub fn point_mut(&mut self) -> Option<&mut PointDialog> {
        match &mut self.body {
            Body::Point(d) => Some(d),
            _ => None,
        }
    }

    /// Die Felder eines Punkts, das Fenster aufgelöst (`None` bei Ebene und Achse).
    pub fn into_point(self) -> Option<PointDialog> {
        match self.body {
            Body::Point(d) => Some(d),
            _ => None,
        }
    }

    /// Wechselt die Methode. Passende Auswahlfelder und eine Zahl gleicher Einheit bleiben
    /// (siehe Moduldoku). Beim Bearbeiten nur innerhalb des Typs: Ein anderer Typ wird dann
    /// nicht übernommen.
    pub fn set_method(&mut self, method: ConstructMethod) {
        if method == self.method() || (self.type_locked() && method.kind() != self.kind()) {
            return;
        }
        let old_kinds = self.method().slots();
        let body = match (&mut self.body, method) {
            (Body::Plane(d), ConstructMethod::Plane(c)) => {
                d.set_command(c);
                return;
            }
            (Body::Axis(d), ConstructMethod::Axis(c)) => {
                d.set_command(c);
                return;
            }
            (Body::Point(d), ConstructMethod::Point(c)) => {
                d.set_command(c);
                return;
            }
            // Typwechsel (nur beim Anlegen): neue Felder, passende Inhalte übernommen. Achsen
            // haben keine Zahl, also bleibt dort auch keine; zwischen Ebene und Punkt gehen
            // Größe, Objekt und Zahl gleicher Einheit mit ([`Carry`]).
            (body, ConstructMethod::Axis(c)) => {
                let mut a = AxisDialog::new(c);
                a.put_slots(keep_slots(old_kinds, body_slots(body), c.slots()));
                Body::Axis(a)
            }
            (body, ConstructMethod::Plane(c)) => {
                let mut p = PlaneDialog::new(c);
                p.put_slots(keep_slots(old_kinds, body_slots(body), c.slots()));
                if let Some(carry) = body_carry(body) {
                    p.take_carry(carry);
                }
                Body::Plane(p)
            }
            (body, ConstructMethod::Point(c)) => {
                let mut q = PointDialog::new(c);
                q.put_slots(keep_slots(old_kinds, body_slots(body), c.slots()));
                if let Some(carry) = body_carry(body) {
                    q.take_carry(carry);
                }
                Body::Point(q)
            }
        };
        self.body = body;
    }

    /// „OK“: legt die Ebene, Achse bzw. den Punkt an oder ändert sie (ein Schritt).
    pub fn ok(&mut self, state: &mut AppState) -> Result<FeatureId, String> {
        match &mut self.body {
            Body::Plane(d) => d.ok(state),
            Body::Axis(d) => d.ok(state),
            Body::Point(d) => d.ok(state),
        }
    }

    /// Beendet die Auswahl (Fenster geschlossen): Ansicht und Browser wählen wieder normal.
    pub fn finish(state: &mut AppState) {
        PlaneDialog::finish(state);
        state.construct_editing = None;
    }

    /// Holt einen Klick ab und gibt Filter und Vorschau an Ansicht und Browser. Beim Bearbeiten
    /// blendet die Ansicht das alte Feature aus, bis das Fenster schließt (wie Fusion).
    pub fn sync(&mut self, state: &mut AppState) {
        state.construct_editing = self.editing();
        match &mut self.body {
            Body::Plane(d) => {
                let _ = d.sync(state);
            }
            Body::Axis(d) => {
                let _ = d.sync(state);
            }
            Body::Point(d) => {
                let _ = d.sync(state);
            }
        }
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state
            .plane_pick
            .and_then(|p| p.grip)
            .is_some_and(|g| g.esc_taken);
        self.sync(state);
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        let mut switch: Option<ConstructMethod> = None;
        let editing = self.editing();
        let locked = self.type_locked();
        let method = self.method();
        // Eine Kennung für Anlegen und Bearbeiten: Das Fenster öffnet dort, wo es zuletzt stand.
        let id = egui::Id::unique("construct_dialog");
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("construct")
            .id(id)
            .open(&mut open)
            .show(ctx, |ui| {
                // Abgedockt kann die Closure mehrmals je Bild laufen: Ergebnisse neu sammeln.
                switch = None;
                ok = false;
                cancel = false;
                egui::Grid::new(("construct_head", editing))
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(tr!("construct-type"));
                        // Beim Bearbeiten gesperrt (gedämpft, ohne Wirkung).
                        ui.add_enabled_ui(!locked, |ui| {
                            egui::ComboBox::from_id_salt(("construct_type", editing))
                                .selected_text(method.kind().label())
                                .show_ui(ui, |ui| {
                                    for t in ConstructType::ALL {
                                        if ui
                                            .selectable_label(t == method.kind(), t.label())
                                            .clicked()
                                            && t != method.kind()
                                        {
                                            switch = t.methods().first().copied();
                                        }
                                    }
                                });
                        });
                        ui.end_row();
                        ui.label(tr!("construct-method"));
                        // Wie Fusion: die Liste zeigt alle Methoden ohne Rollen.
                        egui::ComboBox::from_id_salt(("construct_method", editing))
                            .height(f32::INFINITY)
                            .selected_text(method.label())
                            .show_ui(ui, |ui| {
                                for m in method.kind().methods() {
                                    if ui.selectable_label(m == method, m.label()).clicked()
                                        && m != method
                                    {
                                        switch = Some(m);
                                    }
                                }
                            });
                        ui.end_row();
                    });
                ui.add_space(6.0);
                let body = match &mut self.body {
                    Body::Plane(d) => d.body_ui(ui, state),
                    Body::Axis(d) => d.body_ui(ui, state),
                    Body::Point(d) => d.body_ui(ui, state),
                };
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    if ui
                        .add_enabled(body.ready, egui::Button::new(tr!("common-ok")))
                        .clicked()
                    {
                        ok = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                });
                // Esc bricht ab (wie „Abbrechen“), Enter übernimmt (wie Fusion, auch direkt im
                // Feld), solange kein Feld tippt; im Fenster des Dialogs gelesen (abgedockt auch
                // Esc im Hauptfenster).
                let (enter, esc) = crate::surface_project_dialog::keys(ui, body.ready);
                ok |= enter || body.enter;
                if !esc_taken && esc {
                    cancel = true;
                }
            });
        if let Some(m) = switch
            && open
            && !cancel
        {
            // Methodenwechsel: Das Fenster bleibt offen, die Vorschau folgt im nächsten Bild.
            self.set_method(m);
            return true;
        }
        let keep = if ok {
            self.ok(state).is_err()
        } else {
            open && !cancel && editing.is_none_or(|id| state.document.feature(id).is_some())
        };
        if !keep {
            ConstructDialog::finish(state);
        }
        keep
    }
}

/// Inhalte der Auswahlfelder eines Fensterteils.
fn body_slots(body: &Body) -> &[Option<SlotValue>] {
    match body {
        Body::Plane(d) => d.slot_values(),
        Body::Axis(d) => d.slot_values(),
        Body::Point(d) => d.slot_values(),
    }
}

/// Was ein Fensterteil beim Typwechsel außer den Feldern mitgibt (Achsen: nichts).
fn body_carry(body: &Body) -> Option<Carry> {
    match body {
        Body::Plane(d) => Some(d.carry()),
        Body::Point(d) => Some(d.carry()),
        Body::Axis(_) => None,
    }
}
