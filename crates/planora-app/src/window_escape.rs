//! Esc für die eigenständigen Fenster („Projekte“, „Einstellungen“, die Import-Fenster,
//! „Exportieren“, „Zusatzmodule“, „Protokoll“, „Über“): wie „Abbrechen“ oder das Schließkreuz.
//! Diese Fenster liegen vor der Ansicht und vor einem laufenden Befehl, werden aber nach beiden
//! gezeichnet. [`reserve`] nimmt das Esc darum am Anfang des Bilds aus der Eingabe, [`pressed`]
//! gibt es dem Fenster. Tippt ein Feld, nimmt Esc nur das Feld; eine offene Auswahlliste schließt
//! [`crate::popup_escape`] schon vorher.

use egui::{Context, Id, Key, Modifiers, Order, ViewportId};

fn id() -> Id {
    Id::unique("planora-window-escape")
}

/// Die Fenster, von denen höchstens eins offen ist: Projekte, Einstellungen, Import, Export.
pub(crate) fn main_window() -> Id {
    Id::unique("planora-window-escape-main")
}

/// Wem Esc gilt, wenn mehrere eigenständige Fenster offen sind: dem obersten von `beside`
/// (Fenster, die neben den anderen offen sein können), sonst dem Hauptfenster (`main`), sonst dem
/// ersten von `beside`.
pub(crate) fn owner(ctx: &Context, main: bool, beside: &[Id]) -> Option<Id> {
    let top = ctx.memory(|m| {
        // Auch geschlossene Fenster behalten bei egui ihren Platz in der Reihe.
        m.layer_ids()
            .filter(|l| l.order == Order::Foreground && m.areas().is_visible(l))
            .last()
            .map(|l| l.id)
    });
    beside
        .iter()
        .find(|id| Some(**id) == top)
        .copied()
        .or_else(|| main.then(main_window))
        .or_else(|| beside.first().copied())
}

/// Nimmt ein Esc im Hauptfenster für das Fenster `owner` aus der Eingabe. Vor Ansicht und
/// Befehlen aufrufen. `held`: Davor liegt ein Fenster eines Plug-ins, das Esc selbst liest; dann
/// bleibt es in der Eingabe, und kein Fenster hier nimmt es.
pub(crate) fn reserve(ctx: &Context, owner: Option<Id>, held: bool) {
    let Some(owner) = owner else {
        return;
    };
    let esc = if held {
        ctx.input(|i| i.key_pressed(Key::Escape))
    } else {
        !crate::viewport::typing(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    };
    if esc {
        let entry = (ctx.cumulative_frame_nr(), (!held).then_some(owner));
        ctx.data_mut(|d| d.insert_temp(id(), entry));
    }
}

/// Gilt Esc in diesem Bild dem Hauptfenster ([`main_window`]), in dessen Inhalt `ui` steht?
pub(crate) fn pressed(ui: &egui::Ui) -> bool {
    pressed_for(ui, main_window())
}

/// Gilt Esc in diesem Bild dem Fenster `window`, in dessen Inhalt `ui` steht? Es wird dabei
/// verbraucht. Ein offenes Menü schließt sich selbst und hat Vorrang.
pub(crate) fn pressed_for(ui: &egui::Ui, window: Id) -> bool {
    let ctx = ui.ctx();
    if egui::Popup::is_any_open(ctx) {
        return false;
    }
    let frame = ctx.cumulative_frame_nr_for(ViewportId::ROOT);
    let entry = ctx.data(|d| d.get_temp::<(u64, Option<Id>)>(id()));
    match entry.filter(|(f, _)| *f == frame) {
        Some((_, Some(owner))) if owner == window => {
            ctx.data_mut(|d| d.remove_temp::<(u64, Option<Id>)>(id()));
            true
        }
        // Es gilt einem anderen Fenster.
        Some(_) => false,
        None => crate::dialog::escape_pressed(ui, true),
    }
}
