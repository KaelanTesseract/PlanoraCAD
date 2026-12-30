//! Esc für „Projekte“, „Einstellungen“, „Netz importieren“ und „STEP importieren“: wie
//! „Abbrechen“ oder das Schließkreuz. Diese Fenster liegen vor der Ansicht und vor einem laufenden
//! Befehl, werden aber nach beiden gezeichnet. [`reserve`] nimmt das Esc darum am Anfang des Bilds
//! aus der Eingabe, [`pressed`] gibt es dem Fenster. Tippt ein Feld, nimmt Esc nur das Feld; eine
//! offene Auswahlliste schließt [`crate::popup_escape`] schon vorher.

use egui::{Context, Id, Key, Modifiers};

fn id() -> Id {
    Id::unique("planora-window-escape")
}

/// Nimmt ein Esc im Hauptfenster für das offene Fenster aus der Eingabe (`open`: eines ist offen).
/// Vor Ansicht und Befehlen aufrufen.
pub(crate) fn reserve(ctx: &Context, open: bool) {
    if open
        && !crate::viewport::typing(ctx)
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|d| d.insert_temp(id(), frame));
    }
}

/// Gilt Esc in diesem Bild dem Fenster, in dessen Inhalt `ui` steht? Es wird dabei verbraucht. Ein
/// offenes Menü schließt sich selbst und hat Vorrang.
pub(crate) fn pressed(ui: &egui::Ui) -> bool {
    let ctx = ui.ctx();
    if egui::Popup::is_any_open(ctx) {
        return false;
    }
    let frame = ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT);
    let reserved = ctx.data_mut(|d| d.remove_temp::<u64>(id())) == Some(frame);
    reserved || crate::dialog::escape_pressed(ui, true)
}
