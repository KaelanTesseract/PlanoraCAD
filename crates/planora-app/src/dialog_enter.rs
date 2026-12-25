//! Enter in einem Befehlsfenster mit Fokus auf einem Bedienelement (Handtest TP 9, H2): Wie in
//! Fusion bestätigt Enter das Fenster, auch wenn ein Kästchen, Symbol oder Auswahlfeld den Fokus
//! hat; schalten tut die Leertaste. Ausnahmen: Auf einem Knopf der Fußzeile oder der Kopfzeile
//! drückt Enter diesen Knopf, und bei offener Klappliste wählt es darin.
//!
//! Gebraucht wird es paarweise: [`begin`] vor dem ersten Element des Inhalts (egui macht aus Enter
//! sonst einen Klick auf das Element mit Fokus), [`EnterKey::finish`] nach der Fußzeile.

use egui::{Event, Id, Key, Popup, Response, Ui};

/// Was Enter in diesem Durchgang tut.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Nichts Besonderes: Es gilt [`crate::surface_project_dialog::keys`].
    Plain,
    /// Bestätigt das Fenster.
    Confirm,
    /// Gehört dem Element mit Fokus oder der offenen Klappliste.
    Element,
}

pub(crate) struct EnterKey {
    role: Role,
    footer: Vec<Id>,
}

/// Merkt sich je Fenster ([`header_focus`]), ob ein Knopf seiner Kopfzeile den Fokus hat.
fn header_id() -> Id {
    Id::unique("dialog_kopf_fokus")
}

/// Die Kopfzeile des Dialogs, dessen Inhalt gleich folgt, hat den Fokus (`focused`) oder nicht.
pub(crate) fn header_focus(ctx: &egui::Context, focused: bool) {
    ctx.data_mut(|d| d.insert_temp(header_id(), focused));
}

fn footer_id(ui: &Ui) -> Id {
    ui.scope_id().with("dialog_fussknoepfe")
}

/// Entscheidet, was Enter in diesem Durchgang tut, und nimmt es dem Element mit Fokus weg, wenn es
/// das Fenster bestätigt.
pub(crate) fn begin(ui: &Ui) -> EnterKey {
    let role = role(ui);
    if role == Role::Confirm {
        consume(ui);
    }
    EnterKey {
        role,
        footer: Vec::new(),
    }
}

/// Auch mit Zusatztaste: egui klickt mit Strg+Enter ebenso auf das Element mit Fokus, und das
/// Fenster hört darauf. Eine vom Nutzer belegte Taste mit Enter hat die Keymap schon genommen.
fn consume(ui: &Ui) {
    let enter = |e: &Event| {
        matches!(
            e,
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            }
        )
    };
    ui.ctx().input_mut(|i| i.events.retain(|e| !enter(e)));
}

fn role(ui: &Ui) -> Role {
    let ctx = ui.ctx();
    if !ctx.input(|i| i.key_pressed(Key::Enter)) {
        return Role::Plain;
    }
    // Im Zahlenfeld übernimmt Enter die Eingabe; das Fenster hört selbst darauf.
    if ctx.text_edit_focused() || crate::keymap::settings_ui::is_capturing(ctx) {
        return Role::Plain;
    }
    if Popup::is_any_open(ctx) {
        return Role::Element;
    }
    let Some(focus) = ctx.memory(|m| m.focused()) else {
        return Role::Plain;
    };
    let id = footer_id(ui);
    let footer = ctx.data(|d| d.get_temp::<Vec<Id>>(id)).unwrap_or_default();
    let header = ctx
        .data(|d| d.get_temp::<bool>(header_id()))
        .unwrap_or(false);
    if header || footer.contains(&focus) {
        return Role::Element;
    }
    let here = ctx
        .read_response(focus)
        .is_some_and(|r| r.layer_id == ui.layer_id());
    if here { Role::Confirm } else { Role::Plain }
}

impl EnterKey {
    /// `button` ist ein Knopf der Fußzeile: Mit Fokus drückt Enter ihn.
    pub(crate) fn footer(&mut self, button: &Response) {
        self.footer.push(button.id);
    }

    /// (bestätigen, abbrechen) wie [`crate::surface_project_dialog::keys`].
    pub(crate) fn finish(self, ui: &Ui, ready: bool) -> (bool, bool) {
        let id = footer_id(ui);
        ui.ctx().data_mut(|d| d.insert_temp(id, self.footer));
        if self.role == Role::Element {
            consume(ui);
        }
        let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
        (enter || (ready && self.role == Role::Confirm), esc)
    }
}
