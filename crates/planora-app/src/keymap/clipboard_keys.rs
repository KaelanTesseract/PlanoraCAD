//! Strg+C, Strg+X und Strg+V als Tasten (Skizzen 11b, Task 3).
//!
//! egui-winit macht aus diesen drei Kürzeln keine Tasten, sondern `Event::Copy`, `Event::Cut` und
//! `Event::Paste(text)`; `Paste` kommt nur, wenn die Systemzwischenablage Text hat. Das Loslassen
//! von V kommt als `Event::Key` trotzdem. Damit die Belegung der Tastenkürzel (und ihre
//! Umbelegung in den Einstellungen) für die Zwischenablage der Skizze gilt, werden die drei
//! Ereignisse hier vor dem Verteiler zu gedrückten Tasten Strg+C, Strg+X und Strg+V.
//!
//! - Hat ein Textfeld die Tastatur (`typing`), bleibt alles, wie es ist: Das Feld liest `Copy`,
//!   `Cut` und `Paste` selbst.
//! - Strg+V mit leerer Systemzwischenablage: Es kommt kein `Paste`, nur das Loslassen von V mit
//!   Strg. Ein solches Loslassen ohne `Paste` seit dem letzten Loslassen wird zusätzlich ein
//!   Druck. Der Riegel [`PasteLatch`] merkt, ob zum Loslassen ein `Paste` kam (dann gibt es den
//!   Druck schon), damit Strg+V genau einmal wirkt.
//! - Die Umwandlung ist idempotent: Das Loslassen von V mit Strg wird dabei entfernt (der
//!   Zustand der Tasten steht schon in der Eingabe), ein zweiter Aufruf im selben Bild findet
//!   nichts mehr.

use egui::{Event, Key, Modifiers};

/// Merkt je Fenster, ob seit dem letzten Loslassen von V ein `Event::Paste` kam.
#[derive(Clone, Debug, Default)]
pub struct PasteLatch {
    pub paste_seen: bool,
    /// Der Text des letzten zur Taste umgewandelten `Event::Paste` in diesem Bild (Plug-in-
    /// Flächen lesen ihn mit [`take_paste_text`]); `text_frame` ist das Bild dazu.
    pub text: Option<String>,
    text_frame: u64,
}

/// Strg gehalten (unter Windows und Linux `ctrl` und `command`, in Tests oft nur `command`)?
fn has_ctrl(m: &Modifiers) -> bool {
    m.ctrl || m.command
}

/// Die gedrückte Taste `key` mit den Umschalttasten `modifiers`.
fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Wie [`clipboard_events_as_keys_with`] mit gehaltenem Strg allein.
pub fn clipboard_events_as_keys(events: &mut Vec<Event>, typing: bool, latch: &mut PasteLatch) {
    clipboard_events_as_keys_with(events, typing, latch, Modifiers::COMMAND);
}

/// Macht aus `Copy`, `Cut` und `Paste` gedrückte Tasten C, X, V mit den gehaltenen Umschalttasten
/// `held` (siehe das Modul). Mit Strg, dazu die Windows-Klassiker Umschalt+Entf (Ausschneiden)
/// und Umschalt+Einfg (Einfügen) nur mit Umschalt allein; Strg+Umschalt+C wird die Taste
/// Strg+Umschalt+C (nicht Strg+C).
/// `typing`: Ein Textfeld hat die Tastatur; dann bleibt alles, wie es ist. Nur der Riegel läuft
/// mit: Ein `Paste` im Feld gehört zum Loslassen von V, das nach einem Fokuswechsel kommen kann.
pub fn clipboard_events_as_keys_with(
    events: &mut Vec<Event>,
    typing: bool,
    latch: &mut PasteLatch,
    held: Modifiers,
) {
    if typing {
        for e in events.iter() {
            match e {
                Event::Paste(_) => latch.paste_seen = true,
                Event::Key {
                    key: Key::V,
                    pressed: false,
                    ..
                } => latch.paste_seen = false,
                _ => {}
            }
        }
        return;
    }
    let ctrl = has_ctrl(&held);
    // Windows-Klassiker (egui meldet sie als `Cut`/`Paste` mit nur Umschalt): Umschalt+Entf wie
    // Strg+X, Umschalt+Einfg wie Strg+V (Strg+Einfg kommt als `Copy` mit Strg, also wie Strg+C).
    let classic = !ctrl && held.shift && !held.alt;
    let mut out = Vec::with_capacity(events.len());
    for e in events.drain(..) {
        match e {
            Event::Copy if ctrl => out.push(press(Key::C, held)),
            Event::Cut if ctrl => out.push(press(Key::X, held)),
            Event::Cut if classic => out.push(press(Key::X, Modifiers::COMMAND)),
            Event::Paste(text) if ctrl => {
                latch.paste_seen = true;
                latch.text = Some(text);
                out.push(press(Key::V, held));
            }
            Event::Paste(text) if classic => {
                // Kein Loslassen von V folgt (es ist Einfg): der Riegel bleibt unberührt.
                latch.text = Some(text);
                out.push(press(Key::V, Modifiers::COMMAND));
            }
            Event::Key {
                key: Key::V,
                pressed: false,
                modifiers,
                ..
            } => {
                // Jedes Loslassen von V beendet das Einfügen; mit Strg und ohne `Paste` war die
                // Systemzwischenablage leer: Das Loslassen ist der Druck (mit denselben
                // Umschalttasten, Strg+Umschalt+V bleibt Strg+Umschalt+V).
                if has_ctrl(&modifiers) && !latch.paste_seen {
                    out.push(press(Key::V, modifiers));
                }
                latch.paste_seen = false;
                if !has_ctrl(&modifiers) {
                    out.push(e);
                }
            }
            other => out.push(other),
        }
    }
    *events = out;
}

fn latch_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-paste-latch", viewport))
}

fn sketch_open_id() -> egui::Id {
    egui::Id::unique("planora-clip-sketch-open")
}

/// Merkt für die abgedockten Fenster, ob im aktiven Tab eine Skizze offen ist (die App setzt es
/// je Bild). Nur dann werden `Copy`/`Cut`/`Paste` dort zu Tasten.
pub fn set_sketch_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(sketch_open_id(), open));
}

/// Ist im aktiven Tab eine Skizze offen (siehe [`set_sketch_open`])?
pub fn sketch_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(sketch_open_id()))
        .unwrap_or(false)
}

fn body_clip_id() -> egui::Id {
    egui::Id::unique("planora-clip-bodies")
}

/// Merkt für die abgedockten Fenster, ob Strg+C und Strg+V gerade Körpern gelten (Modell ohne
/// offenes Fenster; die App setzt es je Bild).
pub fn set_body_clip(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(body_clip_id(), on));
}

/// Siehe [`set_body_clip`]; nicht, solange in diesem Fenster Text einer Beschriftung markiert ist
/// ([`label_text_selected`]).
pub fn body_clip(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(body_clip_id()))
        .unwrap_or(false)
        && !label_text_selected(ctx)
}

/// Ist Text einer Beschriftung markiert? Dann gehört Strg+C egui (Text kopieren).
pub fn label_text_selected(ctx: &egui::Context) -> bool {
    ctx.with_plugin(|s: &mut egui::text_selection::LabelSelectionState| s.has_selection())
        .unwrap_or(false)
}

/// Wie [`clipboard_events_as_keys_with`] für die Eingabe des Fensters, in dem gerade gezeichnet
/// wird; der Riegel liegt je Fenster im Kontext (temporär). Ohne `convert` (keine Skizze offen,
/// keine Körper gemeint) bleiben alle Ereignisse unverändert (Strg+C in markiertem Text einer
/// Beschriftung gehört egui).
pub fn convert_input(ctx: &egui::Context, typing: bool, convert: bool) {
    let id = latch_id(ctx.viewport_id());
    let mut latch = ctx
        .data(|d| d.get_temp::<PasteLatch>(id))
        .unwrap_or_default();
    // Ein Text aus einem früheren Bild ist verfallen.
    let frame = ctx.cumulative_frame_nr();
    if latch.text_frame != frame {
        latch.text = None;
    }
    if convert {
        let had = latch.text.is_some();
        ctx.input_mut(|i| {
            let held = i.modifiers;
            clipboard_events_as_keys_with(&mut i.events, typing, &mut latch, held);
        });
        if latch.text.is_some() && !had {
            latch.text_frame = frame;
        }
    } else {
        latch.paste_seen = false;
    }
    ctx.data_mut(|d| d.insert_temp(id, latch));
}

/// Der Text des in diesem Bild zur Taste Strg+V umgewandelten `Event::Paste` (einmal; `None`
/// ohne Text, etwa bei leerer Systemzwischenablage). Für das Einfügen in eine Plug-in-Fläche
/// ([`Action::CanvasPaste`](super::Action::CanvasPaste)).
pub fn take_paste_text(ctx: &egui::Context) -> Option<String> {
    let id = latch_id(ctx.viewport_id());
    let frame = ctx.cumulative_frame_nr();
    let mut latch = ctx.data(|d| d.get_temp::<PasteLatch>(id))?;
    if latch.text_frame != frame {
        return None;
    }
    let text = latch.text.take();
    ctx.data_mut(|d| d.insert_temp(id, latch));
    text
}

fn canvas_focus_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-clip-canvas-focus", viewport))
}

fn dialog_focus_id() -> egui::Id {
    egui::Id::unique("planora-clip-dialog-focus")
}

/// Merkt, ob ein Plug-in-Dialog im Hauptfenster den Fokus für Kopieren, Ausschneiden und
/// Einfügen hat (die App setzt es je Bild, [`crate::plugins::Plugins`]); dann bleiben die
/// Ereignisse unverändert für ihn ([`convert_input`] der Verteiler wandelt sie nicht).
pub fn set_dialog_focus(ctx: &egui::Context, focus: bool) {
    ctx.data_mut(|d| d.insert_temp(dialog_focus_id(), focus));
}

/// Hat ein Plug-in-Dialog den Fokus für die Zwischenablage ([`set_dialog_focus`])?
pub fn dialog_focus(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(dialog_focus_id()))
        .unwrap_or(false)
}

/// Merkt, dass eine Plug-in-Fläche in diesem Bild den Tastaturfokus hat (die Fläche meldet es beim
/// Zeichnen); dann gehört Strg+C/X/V ihr und keinem Plug-in-Dialog ([`canvas_focus`]).
///
/// Je Fenster: die Bildnummer zählt je Fenster.
pub fn note_canvas_focus(ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    let id = canvas_focus_id(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(id, frame));
}

/// Hatte eine Plug-in-Fläche im Fenster, in dem gerade gezeichnet wird, im letzten oder diesem
/// Bild den Tastaturfokus?
pub fn canvas_focus(ctx: &egui::Context) -> bool {
    let frame = ctx.cumulative_frame_nr();
    let id = canvas_focus_id(ctx.viewport_id());
    ctx.data(|d| d.get_temp::<u64>(id))
        .is_some_and(|f| f + 1 >= frame)
}

fn canvas_clip_id() -> egui::Id {
    egui::Id::unique("planora-clip-canvas-shown")
}

fn canvas_widget_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-clip-canvas-widget", viewport))
}

/// Merkt, ob der aktive Tab im Hauptfenster eine Fläche zeigt, deren Plug-in die Zwischenablage
/// kennt ([`crate::plugin_canvas::clip_target`]; die App setzt es je Bild).
pub fn set_canvas_clip(ctx: &egui::Context, shown: bool) {
    ctx.data_mut(|d| d.insert_temp(canvas_clip_id(), shown));
}

/// Merkt die Kennung der Fläche, die in diesem Fenster gezeichnet wird (für
/// [`canvas_clip_free`]: ihr eigener Fokus zählt nicht als fremder).
pub fn note_canvas_widget(ctx: &egui::Context, id: egui::Id) {
    let key = canvas_widget_id(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(key, id));
}

/// Gehört Strg+C/X/V der gezeigten Fläche, auch ohne ihren egui-Fokus? Ja, wenn sie die
/// Zwischenablage kennt ([`set_canvas_clip`]), niemand tippt und kein anderes Element den
/// Fokus hat. Esc oder ein Klick auf ein Menü nehmen der Fläche den Fokus (Handtest F6); die
/// Tasten sollen danach trotzdem wirken, wie in Fusion.
pub fn canvas_clip_free(ctx: &egui::Context) -> bool {
    let shown = ctx
        .data(|d| d.get_temp::<bool>(canvas_clip_id()))
        .unwrap_or(false);
    if !shown || crate::viewport::typing(ctx) {
        return false;
    }
    let canvas = ctx.data(|d| d.get_temp::<egui::Id>(canvas_widget_id(ctx.viewport_id())));
    ctx.memory(|m| m.focused())
        .is_none_or(|f| Some(f) == canvas)
}
