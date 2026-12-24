//! Esc bei offener Auswahlliste: Es schließt nur die Liste (oder das Menü, den Farbwähler). Dialoge
//! und Werkzeuge lesen Esc an vielen Stellen; darum nimmt es [`PopupEscape`] am Anfang jedes Bilds
//! aus der Eingabe, bevor eine davon läuft. Gilt in jedem Fenster der App, auch wenn die Liste in
//! einem abgedockten Fenster offen ist und Esc im Hauptfenster ankommt oder umgekehrt: Ein
//! abgedockter Befehl liest Esc beider Fenster ([`crate::dialog::escape_pressed`]).

use egui::{Context, Id, Key, Popup, ViewportId};

/// Aufsatz auf egui, angemeldet in [`crate::app::PlanoraApp::setup_context`].
pub(crate) struct PopupEscape;

fn open_id() -> Id {
    Id::unique("planora-open-popups")
}

/// Fenster mit offener Liste und das Bild des Hauptfensters, in dem das zuletzt galt. egui sagt es nur
/// für das laufende Fenster.
type Open = Vec<(ViewportId, u64)>;

/// Ist in einem anderen Fenster eine Liste offen? Ein geschlossenes Fenster meldet sich nicht mehr
/// und zählt nach einem Bild nicht mehr mit.
fn open_elsewhere(ctx: &Context) -> bool {
    let (here, frame) = (ctx.viewport_id(), root_frame(ctx));
    ctx.data(|d| {
        d.get_temp::<Open>(open_id())
            .is_some_and(|l| l.iter().any(|(v, f)| *v != here && f + 1 >= frame))
    })
}

fn root_frame(ctx: &Context) -> u64 {
    ctx.cumulative_frame_nr_for(ViewportId::ROOT)
}

impl egui::Plugin for PopupEscape {
    fn debug_name(&self) -> &'static str {
        "popup_escape"
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        if !ctx.input(|i| i.key_pressed(Key::Escape))
            || !(Popup::is_any_open(ctx) || open_elsewhere(ctx))
        {
            return;
        }
        ctx.input_mut(|i| {
            let m = i.modifiers;
            i.consume_key(m, Key::Escape)
        });
        // Ohne die Taste schließt egui die Liste nicht selbst.
        Popup::close_all(ctx);
        let open = ctx.data_mut(|d| d.remove_temp::<Open>(open_id()));
        for (v, _) in open.unwrap_or_default() {
            ctx.request_repaint_of(v);
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        let (here, frame) = (ctx.viewport_id(), root_frame(ctx));
        let open = Popup::is_any_open(ctx);
        ctx.data_mut(|d| {
            let list = d.get_temp_mut_or_default::<Open>(open_id());
            list.retain(|(v, _)| *v != here);
            if open {
                list.push((here, frame));
            }
        });
    }
}
