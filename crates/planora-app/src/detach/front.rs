//! Hauptfenster nach vorn holen, wenn ein abgedockter Dialog dort einen weiteren Dialog öffnet.
//!
//! Der neue Dialog steht mittig im Hauptfenster, oft genau hinter dem abgedockten. Ohne diesen
//! Schritt sähe es aus, als geschähe nichts (Handtest dev.10: „Eigene Farbe …“ im abgedockten
//! „Erscheinungsbild“). Schließt der neue Dialog, kommt das abgedockte Fenster wieder nach vorn.

use super::*;

/// So viele Bilder des Hauptfensters nach einer Eingabe im abgedockten Dialog gilt ein neuer
/// Dialog als von dort geöffnet.
const OPENED_WITHIN: u64 = 3;

/// Letzte Eingabe in einem abgedockten Dialog.
#[derive(Clone, Copy)]
struct ChildInput {
    viewport: egui::ViewportId,
    frame: u64,
}

/// Dialog im Hauptfenster, für den es nach vorn geholt wurde.
#[derive(Clone, Copy)]
struct Raised {
    dialog: egui::Id,
    opener: egui::ViewportId,
    /// Letztes Bild, in dem der Dialog zu sehen war.
    frame: u64,
}

fn input_id() -> egui::Id {
    egui::Id::unique("detach_dialog_eingabe")
}

fn raised_id() -> egui::Id {
    egui::Id::unique("detach_hauptfenster_vorn")
}

fn root_frame(ctx: &egui::Context) -> u64 {
    ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT)
}

fn window_seen_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("detach_dialog_gezeigt", viewport))
}

/// Merkt, dass der gerade gezeichnete abgedockte Dialog offen ist, und eine Eingabe
/// (Maustaste oder Taste) darin.
pub(super) fn note_dialog_input(ctx: &egui::Context) {
    let frame = root_frame(ctx);
    let seen_id = window_seen_id(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(seen_id, frame));
    let hit = ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key { .. } | egui::Event::PointerButton { .. }
            )
        })
    });
    if hit {
        let input = ChildInput {
            viewport: ctx.viewport_id(),
            frame,
        };
        ctx.data_mut(|d| d.insert_temp(input_id(), input));
    }
}

/// Der Dialog `id` steht in diesem Bild im Hauptfenster. Ist er neu und kam die Eingabe eben aus
/// einem abgedockten Dialog, kommt das Hauptfenster nach vorn.
pub fn shown_in_main(ctx: &egui::Context, id: egui::Id) {
    if !can_detach(ctx) || ctx.viewport_id() != egui::ViewportId::ROOT {
        return;
    }
    let frame = root_frame(ctx);
    let seen_id = id.with("dialog_im_hauptfenster");
    let before = ctx.data_mut(|d| {
        let before = d.get_temp::<u64>(seen_id);
        d.insert_temp(seen_id, frame);
        if let Some(mut r) = d.get_temp::<Raised>(raised_id())
            && r.dialog == id
        {
            r.frame = frame;
            d.insert_temp(raised_id(), r);
        }
        before
    });
    if before.is_some_and(|b| b + 1 >= frame) {
        return;
    }
    let Some(input) = ctx
        .data(|d| d.get_temp::<ChildInput>(input_id()))
        .filter(|i| i.frame + OPENED_WITHIN >= frame)
    else {
        return;
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    let raised = Raised {
        dialog: id,
        opener: input.viewport,
        frame,
    };
    ctx.data_mut(|d| d.insert_temp(raised_id(), raised));
}

/// Ist der nach vorn geholte Dialog zu, kommt das abgedockte Fenster zurück, das ihn geöffnet
/// hat (wenn es noch offen ist und PlanoraCAD vorn steht). Am Anfang jedes Bilds.
pub(super) fn return_to_opener(ctx: &egui::Context) {
    let Some(r) = ctx.data(|d| d.get_temp::<Raised>(raised_id())) else {
        return;
    };
    if r.frame + 1 >= root_frame(ctx) {
        return;
    }
    ctx.data_mut(|d| d.remove::<Raised>(raised_id()));
    let open = ctx
        .data(|d| d.get_temp::<u64>(window_seen_id(r.opener)))
        .is_some_and(|f| f + 1 >= root_frame(ctx));
    let away = ctx.input(|i| i.viewport().focused == Some(false));
    if open && !away {
        ctx.send_viewport_cmd_to(r.opener, egui::ViewportCommand::Focus);
    }
}
