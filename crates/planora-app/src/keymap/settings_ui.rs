//! Abschnitt „Tastenkürzel“ im Fenster Einstellungen: Tabelle aller Aktionen (Aktion, Bereich,
//! Belegungen) mit Suche, je Belegung „Ändern“ und „Entfernen“, je Aktion „Hinzufügen“ und
//! „Zurücksetzen“, oben „Alles zurücksetzen“ und die Hinweise auf beim Laden Übergangenes.
//!
//! **Erfassen.** Nach „Ändern“ oder „Hinzufügen“ steht in der Zeile „Taste drücken …“; die nächste
//! Taste mit den gerade gehaltenen Umschalttasten (Strg, Umschalt, Alt) wird die Belegung. Esc
//! bricht ab und lässt sich deshalb selbst nicht belegen; eine Umschalttaste allein tut nichts.
//! Bei den Mausaktionen wird stattdessen eine Geste erfasst: „Ansicht schwenken“ und „Ansicht
//! drehen“ mit gehaltener Maustaste und mindestens [`DRAG_MIN`] Pixel Ziehen, „Ansicht zoomen“
//! mit dem Rad, jeweils mit den gehaltenen Umschalttasten. Ein bloßer Klick zählt nicht (so
//! bleibt „Abbrechen“ anklickbar). Nur die Gesten, die die Ansichten auch auswerten, werden
//! angenommen (Ziehen schwenkt und dreht, das Rad zoomt). Die Ansichtsbefehle (Einpassen, Start,
//! Kameraart, Stil; [`Action::accepts_double_click`]) nehmen neben einer Taste auch einen
//! Doppelklick mit der mittleren Taste (die linke wählt, die rechte öffnet Menüs); ein
//! einzelner Klick und ein Zug zählen dort nicht.
//!
//! **Sperre.** Solange erfasst wird, meldet [`is_capturing`] das über die Daten des egui-Kontexts;
//! [`crate::viewport::typing`] (die Sperre des Verteilers und der Tasten der Ansichten) und die
//! Mausgesten ([`super::mouse`]) halten dann still. Die Tastenereignisse werden außerdem
//! verbraucht, bevor das Fenster gezeichnet wird ([`capture_input`]), damit kein Knopf und kein
//! Feld sie sieht. Nach einer erfassten Ziehgeste bleibt die Sperre, bis die Maustaste los ist;
//! nach einer erfassten Taste (auch Esc und Doppelbelegung), bis die Taste los ist, und ihre
//! Wiederholungen werden verbraucht: sonst löste das Halten die neue Belegung gleich aus. Ein
//! Klick mit der linken Maustaste außerhalb der Knöpfe der erfassenden Zeile (Suchfeld, andere
//! Zeile, Projektverzeichnis …) beendet das Erfassen.
//!
//! **Doppelbelegung.** Gehört die erfasste Belegung schon einer anderen Aktion, deren Bereich
//! sich mit dem eigenen stört ([`Keymap::conflict_for`], auch „Überall“), erscheint unter der
//! Zeile „<Taste> ist schon für „<Aktion>“ belegt.“ mit „Tauschen“ ([`Keymap::swap`]: die andere
//! Aktion verliert sie) und „Abbrechen“.
//!
//! Jede Änderung gilt sofort und wird mit [`Workspace::set_keymap`] gespeichert; misslingt das,
//! gilt sie für die Sitzung und der Hinweis [`keys_not_saved()`] erscheint (wie bei der
//! Durchsichtigkeit).

use super::{Action, Area, Binding, Gesture, KeyChord, Keymap, MouseButton, Target, search, text};
use crate::settings_window::{Note, RootMessage};
use crate::theme;
use crate::workspace::Workspace;
use planora_i18n::tr;

pub fn section() -> String {
    tr!("keys-section")
}
pub fn search_hint() -> String {
    tr!("keys-search-hint")
}
pub fn help() -> String {
    tr!("keys-help")
}
pub fn column_action() -> String {
    tr!("keys-column-action")
}
pub fn column_area() -> String {
    tr!("keys-column-area")
}
pub fn column_bindings() -> String {
    tr!("keys-column-bindings")
}
pub fn change() -> String {
    tr!("keys-change")
}
pub fn remove() -> String {
    tr!("keys-remove")
}
pub fn add() -> String {
    tr!("keys-add")
}
pub fn reset() -> String {
    tr!("keys-reset")
}
pub fn reset_all() -> String {
    tr!("keys-reset-all")
}
/// Steht in der Zeile, solange eine Taste erfasst wird.
pub fn press_key() -> String {
    tr!("keys-press-key")
}
/// Wie [`press_key()`] für „Ansicht schwenken“ und „Ansicht drehen“.
pub fn drag_now() -> String {
    tr!("keys-drag-now")
}
/// Wie [`press_key()`] für die Ansichtsbefehle, die auch einen Doppelklick nehmen.
pub fn press_key_or_double_click() -> String {
    tr!("keys-press-key-or-double-click")
}
/// Wie [`press_key()`] für „Ansicht zoomen“.
pub fn wheel_now() -> String {
    tr!("keys-wheel-now")
}
pub fn cancel() -> String {
    tr!("keys-cancel")
}
pub fn swap() -> String {
    tr!("keys-swap")
}
/// Statt einer Belegung, wenn die Aktion keine hat.
pub fn unbound() -> String {
    tr!("keys-unbound")
}
pub fn nothing_found() -> String {
    tr!("keys-nothing-found")
}
pub fn notes_heading() -> String {
    tr!("keys-notes-heading")
}
/// Schalter für die Zoomrichtung des Mausrads (Name wie in Fusion).
pub fn zoom_reversed_label() -> String {
    tr!("keys-zoom-reversed")
}
/// Warnung, wenn die Belegung gilt, aber nicht gespeichert werden konnte.
pub fn keys_not_saved() -> String {
    tr!("keys-not-saved")
}
/// Mindestweg einer Ziehgeste beim Erfassen (Pixel); darunter ist es ein Klick.
pub const DRAG_MIN: f32 = 4.0;
/// Kleinste Höhe der Tabelle (in kleinen Fenstern rollt dann das ganze Einstellungsfenster).
pub const TABLE_MIN_H: f32 = 120.0;
/// Größte Höhe der Tabelle; darüber rollt sie im Fenster.
pub const TABLE_MAX_H: f32 = 800.0;
/// Was neben der Tabelle Platz braucht: die übrigen Abschnitte des Einstellungsfensters mit Kopf
/// und Fußzeile (rund 580 Pixel, „Darstellung“ und „Updates“ nebeneinander) und je rund 100
/// Pixel frei darüber und darunter. Das Fenster steht mittig, lässt so die Menüleiste (rund 50
/// Pixel) frei, auch mit zusätzlichen Hinweiszeilen.
pub const TABLE_RESERVED_H: f32 = 780.0;
/// Zusätzlich belegt, wenn „Darstellung“ und „Updates“ untereinander stehen (Programmfenster
/// schmaler als [`crate::settings_window::TWO_COLUMNS_FROM`]): rund 110 Pixel, dazu rund 80 für
/// „Plug-ins“ (dann zuletzt; nebeneinander steht es unter „Darstellung“ neben der höheren Spalte
/// „Updates“).
pub const ONE_COLUMN_EXTRA_H: f32 = 190.0;

/// Höhe der Tabelle im Fenster der Höhe `content_h`: was neben den übrigen Abschnitten frei ist
/// ([`TABLE_RESERVED_H`]), zwischen [`TABLE_MIN_H`] und [`TABLE_MAX_H`]. Bei 1920 × 1080 sind
/// das 300 Pixel; größere Fenster zeigen mehr Zeilen.
pub fn table_max_height(content_h: f32) -> f32 {
    (content_h - TABLE_RESERVED_H).clamp(TABLE_MIN_H, TABLE_MAX_H)
}

/// Wie [`table_max_height`] für ein Programmfenster `content`: stehen „Darstellung“ und
/// „Updates“ untereinander, bleibt [`ONE_COLUMN_EXTRA_H`] weniger.
fn table_height_in(content: egui::Rect) -> f32 {
    let h = if content.width() >= crate::settings_window::TWO_COLUMNS_FROM {
        content.height()
    } else {
        content.height() - ONE_COLUMN_EXTRA_H
    };
    table_max_height(h)
}

const AREA_W: f32 = 92.0;
const RESET_W: f32 = 100.0;

/// Breite der Spalte „Aktion“: ein Viertel der Tabelle, 140 bis 240 Pixel (das Fenster ist bei
/// 800 × 600 nur 720 breit, die Belegungen brauchen dann den Platz).
fn action_width(total: f32) -> f32 {
    (total * 0.25).clamp(140.0, 240.0)
}

/// „Strg+S ist schon für „Speichern“ belegt.“
pub fn conflict_text(b: &Binding, other: Action) -> String {
    conflict_text_named(b, &other.label())
}

/// Wie [`conflict_text`] mit dem Namen des Besitzers (Aktion oder Plug-in-Befehl).
pub fn conflict_text_named(b: &Binding, name: &str) -> String {
    tr!(
        "keys-conflict",
        binding = text::binding_text(b),
        action = name
    )
}

/// Hinweis nach „Zurücksetzen“, wenn eine andere Aktion eine Voreinstellung abgeben musste.
pub fn taken_text(b: &Binding, other: Action) -> String {
    taken_text_named(b, &other.label())
}

/// Wie [`taken_text`] mit dem Namen des Ziels (Aktion oder Plug-in-Befehl).
pub fn taken_text_named(b: &Binding, name: &str) -> String {
    tr!("keys-taken", binding = text::binding_text(b), action = name)
}

/// Hinweis nach „Tauschen“: welche Aktion die Belegung abgeben musste.
pub fn swapped_text(b: &Binding, other: Action) -> String {
    swapped_text_named(b, &other.label())
}

/// Wie [`swapped_text`] mit dem Namen des Ziels (Aktion oder Plug-in-Befehl).
pub fn swapped_text_named(b: &Binding, name: &str) -> String {
    tr!(
        "keys-swapped",
        binding = text::binding_text(b),
        action = name
    )
}

/// Eine offene Doppelbelegung, an der ein Plug-in-Befehl beteiligt ist (als Bewerber oder als
/// Besitzer); die zwischen zwei Aktionen steht in [`CaptureState::pending_conflict`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginConflict {
    /// Wer die Belegung bekommen soll, an welcher Stelle seiner Liste.
    pub who: Target,
    pub index: usize,
    pub binding: Binding,
    /// Wem sie schon gehört, mit Namen für den Hinweis.
    pub owner: Target,
    pub owner_label: String,
}

/// Zustand des Abschnitts zwischen den Bildern.
#[derive(Clone, Debug, Default)]
pub struct CaptureState {
    /// Suchtext über der Tabelle.
    pub filter: String,
    /// Es wird erfasst: Aktion und Stelle der Belegung (ab der Länge der Liste: neu anhängen).
    pub capturing: Option<(Action, usize)>,
    /// Offene Doppelbelegung: Aktion, Stelle, neue Belegung, Aktion, der sie schon gehört.
    pub pending_conflict: Option<(Action, usize, Binding, Action)>,
    /// Es wird die Taste eines Plug-in-Befehls erfasst: volle Id und Stelle (ab der Länge der
    /// Liste: neu anhängen). Nie zugleich mit [`CaptureState::capturing`].
    pub plugin_capturing: Option<(String, usize)>,
    /// Offene Doppelbelegung mit einem Plug-in-Befehl.
    pub plugin_conflict: Option<PluginConflict>,
    /// Speichern fehlgeschlagen ([`keys_not_saved()`]).
    pub message: Option<RootMessage>,
    /// Kurzer Hinweis nach einer Änderung (etwa [`taken_text`]).
    pub info: Option<String>,
    /// Beim Erfassen einer Ziehgeste: gedrückte Taste und wo.
    drag_start: Option<(MouseButton, egui::Pos2)>,
    /// Eine Ziehgeste ist erfasst, die Taste aber noch gedrückt: bis zum Loslassen gesperrt.
    hold_until_release: bool,
    /// Die Rückfrage zur Doppelbelegung ist neu und noch nicht ganz zu sehen: die Tabelle rollt
    /// sie ins Bild (sie steht unter der Zeile, bei der letzten sichtbaren Zeile sonst außerhalb).
    scroll_to_conflict: bool,
    /// Die zuletzt erfasste Taste ist noch gedrückt: bis zum Loslassen gesperrt, ihre
    /// Wiederholungen werden verbraucht.
    held_key: Option<egui::Key>,
    /// Die erfasste Taste war Umschalt+Ziffer: Lässt man Umschalt zuerst los, meldet egui das
    /// Loslassen des Zeichens nie; dann endet die Sperre mit Umschalt.
    held_with_shift: bool,
    /// Durchgang, dessen Ereignisse [`capture_input`] schon gelesen hat (nur einmal je Durchgang).
    read_pass: Option<u64>,
    /// Erkennt „Umschalttaste allein“ beim Erfassen (Fusions Alt für die Triade).
    mod_tap: super::dispatch::ModTap,
}

impl CaptureState {
    /// Erfassen und offene Doppelbelegung beenden (Fenster zu).
    pub fn stop(&mut self) {
        self.capturing = None;
        self.pending_conflict = None;
        self.plugin_capturing = None;
        self.plugin_conflict = None;
        self.drag_start = None;
        self.hold_until_release = false;
        self.held_key = None;
    }
}

fn capturing_id() -> egui::Id {
    egui::Id::unique("planora-keymap-capturing")
}

/// Erfassen die Einstellungen gerade eine Belegung? Dann löst keine Taste und keine Mausgeste
/// etwas aus (siehe Moduldoku).
pub fn is_capturing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(capturing_id()))
        .unwrap_or(false)
}

/// Meldet den Stand für [`is_capturing`] (die Einstellungen in jedem Bild, geschlossen `false`).
pub fn set_capturing(ctx: &egui::Context, on: bool) {
    if is_capturing(ctx) != on {
        ctx.data_mut(|d| d.insert_temp(capturing_id(), on));
    }
}

/// Wird für `a` eine Mausgeste statt einer Taste erfasst?
pub fn is_mouse_action(a: Action) -> bool {
    matches!(a, Action::ViewPan | Action::ViewOrbit | Action::ViewZoom)
}

fn mouse_button(b: egui::PointerButton) -> Option<MouseButton> {
    match b {
        egui::PointerButton::Primary => Some(MouseButton::Left),
        egui::PointerButton::Middle => Some(MouseButton::Middle),
        egui::PointerButton::Secondary => Some(MouseButton::Right),
        _ => None,
    }
}

enum Caught {
    /// Esc.
    Cancel,
    Bound(Binding),
    /// Eine Taste: die Belegung (bei Umschalt+Ziffer mit der Ziffer) und die von egui gemeldete
    /// Taste.
    Key(KeyChord, egui::Key),
}

/// Hält die erfasste Taste bis zum Loslassen gesperrt und liefert ihre Belegung. Gehört das
/// gemeldete Zeichen schon jemandem (eine alte Belegung „Umschalt+/“ auf der deutschen 7), bleibt
/// es dabei: Dann meldet sich die Doppelbelegung wie sonst.
fn key_binding(
    km: &Keymap,
    state: &mut CaptureState,
    who: &Target,
    c: KeyChord,
    raw: egui::Key,
) -> Binding {
    state.held_key = Some(raw);
    state.held_with_shift = raw != c.key;
    let reported = Binding::Key(KeyChord { key: raw, ..c });
    if raw != c.key && km.conflict_target(who, &reported).is_some() {
        reported
    } else {
        Binding::Key(c)
    }
}

/// Liest die Ereignisse dieses Bilds, solange erfasst wird, und übernimmt eine erfasste Belegung.
/// Vor dem Zeichnen des Fensters aufrufen (das Fenster tut das, [`show`] auch): die
/// Tastenereignisse werden verbraucht, Knöpfe und Felder sehen sie nicht. Bei offener Rückfrage
/// (`locked`) wird nicht erfasst, ein laufendes Erfassen endet.
pub fn capture_input(
    ctx: &egui::Context,
    ws: &mut Workspace,
    state: &mut CaptureState,
    locked: bool,
) {
    let pass = ctx.cumulative_pass_nr();
    if state.read_pass == Some(pass) {
        return;
    }
    state.read_pass = Some(pass);
    if state.hold_until_release && !ctx.input(|i| i.pointer.any_down()) {
        state.hold_until_release = false;
    }
    if let Some(k) = state.held_key {
        let down = ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Key { key, .. } if *key == k));
            i.keys_down.contains(&k) && (i.modifiers.shift || !state.held_with_shift)
        });
        if !down {
            state.held_key = None;
            state.held_with_shift = false;
        }
    }
    if locked {
        state.capturing = None;
        state.plugin_capturing = None;
        state.drag_start = None;
    }
    // Jedes Bild beobachten, damit ein Tipp beim Loslassen erkannt wird.
    let tap = ctx.input(|i| state.mod_tap.step(i));
    if let Some((a, index)) = state.capturing {
        let mut caught = ctx.input_mut(|i| catch(i, Some(a), &mut state.drag_start));
        if caught.is_none()
            && !is_mouse_action(a)
            // Erfasst wird nur Alt allein (Fusion); ein Tipp auf Strg oder Umschalt bleibt wie
            // bisher ohne Wirkung (die Belegung und die Konfiguration kennen alle drei).
            && let Some(m @ super::ModKey::Alt) = tap
        {
            caught = Some(Caught::Bound(Binding::Modifier(m)));
        }
        match caught {
            Some(Caught::Cancel) => {
                state.capturing = None;
                state.drag_start = None;
                state.held_key = Some(egui::Key::Escape);
            }
            Some(Caught::Bound(b)) => {
                match b {
                    // Ziehen: gesperrt bis zum Loslassen. Den Doppelklick meldet egui erst beim
                    // Loslassen; die Sperre gilt dann noch für den Rest dieses Bilds (das nächste
                    // hebt sie auf, weil keine Taste mehr gedrückt ist). Die Ansicht sah ihn vorher
                    // im Bild schon gesperrt (Erfassen lief), danach über diese Sperre: Sie führt
                    // den erfassten Doppelklick also nie zusätzlich aus.
                    Binding::Mouse(Gesture::Drag { .. } | Gesture::DoubleClick { .. }) => {
                        state.hold_until_release = true
                    }
                    Binding::Key(_)
                    | Binding::Mouse(Gesture::Wheel { .. })
                    | Binding::Modifier(_) => {}
                }
                state.drag_start = None;
                take(ws, state, a, index, b);
            }
            Some(Caught::Key(c, raw)) => {
                let b = key_binding(&ws.keymap, state, &Target::Builtin(a), c, raw);
                state.drag_start = None;
                take(ws, state, a, index, b);
            }
            None => {}
        }
    }
    // Die Taste eines Plug-in-Befehls: nur Tasten, keine Gesten, keine Umschalttaste allein.
    if let Some((id, index)) = state.plugin_capturing.clone() {
        match ctx.input_mut(|i| catch(i, None, &mut state.drag_start)) {
            Some(Caught::Cancel) => {
                state.plugin_capturing = None;
                state.drag_start = None;
                state.held_key = Some(egui::Key::Escape);
            }
            Some(Caught::Key(c, raw)) => {
                let b = key_binding(&ws.keymap, state, &Target::Plugin(id.clone()), c, raw);
                state.drag_start = None;
                take_plugin(ws, state, &id, index, b);
            }
            // Gesten und Umschalttasten allein liefert `catch` hier nicht.
            Some(Caught::Bound(_)) | None => {}
        }
    }
    publish(ctx, state);
}

fn publish(ctx: &egui::Context, state: &CaptureState) {
    set_capturing(
        ctx,
        state.capturing.is_some()
            || state.plugin_capturing.is_some()
            || state.hold_until_release
            || state.held_key.is_some(),
    );
}

/// Sucht in den Ereignissen eine Belegung für `a` und verbraucht alle Tastenereignisse.
fn catch(
    i: &mut egui::InputState,
    a: Option<Action>,
    drag_start: &mut Option<(MouseButton, egui::Pos2)>,
) -> Option<Caught> {
    // Plug-in-Befehle (`None`) nehmen nur Tasten.
    let mouse = a.is_some_and(is_mouse_action);
    let zoom = a == Some(Action::ViewZoom);
    let held = i.modifiers;
    let mut caught = None;
    // Doppelklick (nur Ansichtsbefehle): egui meldet ihn beim zweiten Loslassen.
    if a.is_some_and(Action::accepts_double_click)
        && i.pointer.button_double_clicked(egui::PointerButton::Middle)
    {
        caught = Some(Caught::Bound(Binding::Mouse(Gesture::DoubleClick {
            button: MouseButton::Middle,
            ctrl: held.ctrl || held.command,
            shift: held.shift,
            alt: held.alt,
        })));
    }
    // Strg+C/X/V sind für egui `Copy`/`Cut`/`Paste`; hier zählen sie als die Tasten (Skizzen 11b).
    super::clipboard_keys::clipboard_events_as_keys_with(
        &mut i.events,
        false,
        &mut super::clipboard_keys::PasteLatch::default(),
        held,
    );
    for e in &i.events {
        if caught.is_some() {
            break;
        }
        match e {
            egui::Event::Key {
                key: egui::Key::Escape,
                pressed: true,
                ..
            } => caught = Some(Caught::Cancel),
            egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } if !mouse && !text::is_modifier_key(*key) => {
                let chord = KeyChord {
                    key: text::digit_key(*key, *physical_key, modifiers.shift),
                    ctrl: modifiers.ctrl || modifiers.command,
                    shift: modifiers.shift,
                    alt: modifiers.alt,
                };
                caught = Some(Caught::Key(chord, *key));
            }
            egui::Event::PointerButton {
                button,
                pressed,
                pos,
                ..
            } if mouse && !zoom => {
                if let Some(b) = mouse_button(*button) {
                    if *pressed {
                        *drag_start = Some((b, *pos));
                    } else if drag_start.is_some_and(|(s, _)| s == b) {
                        // Losgelassen, ohne weit genug zu ziehen: ein Klick, keine Geste.
                        *drag_start = None;
                    }
                }
            }
            egui::Event::PointerMoved(p) if !zoom => {
                if let Some((button, start)) = *drag_start
                    && mouse
                    && start.distance(*p) >= DRAG_MIN
                {
                    caught = Some(Caught::Bound(Binding::Mouse(Gesture::Drag {
                        button,
                        ctrl: held.ctrl || held.command,
                        shift: held.shift,
                        alt: held.alt,
                    })));
                }
            }
            egui::Event::MouseWheel {
                delta, modifiers, ..
            } if zoom && *delta != egui::Vec2::ZERO => {
                caught = Some(Caught::Bound(Binding::Mouse(Gesture::Wheel {
                    ctrl: modifiers.ctrl || modifiers.command,
                    shift: modifiers.shift,
                    alt: modifiers.alt,
                })));
            }
            _ => {}
        }
    }
    // Keine Taste und kein getippter Text erreicht beim Erfassen etwas anderes.
    i.events.retain(|e| {
        !matches!(
            e,
            egui::Event::Key { .. }
                | egui::Event::Text(_)
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_)
        )
    });
    if zoom {
        // Das Rad gehört dem Erfassen, nicht dem Rollen des Fensters.
        i.smooth_scroll_delta = egui::Vec2::ZERO;
    }
    caught
}

/// Übernimmt die erfasste Belegung `b` an Stelle `index` von `a`: unverändert → nichts;
/// Doppelbelegung → Rückfrage; sonst gesetzt und gespeichert.
fn take(ws: &mut Workspace, state: &mut CaptureState, a: Action, index: usize, b: Binding) {
    state.capturing = None;
    state.info = None;
    if ws.keymap.bindings(a).get(index) == Some(&b) {
        return;
    }
    if let Some(text) = Keymap::unsupported_text(a, &b).or_else(|| Keymap::fixed_key_text(a, &b)) {
        state.info = Some(text);
        return;
    }
    match ws.keymap.conflict_target(&Target::Builtin(a), &b) {
        Some(Target::Builtin(other)) => {
            state.pending_conflict = Some((a, index, b, other));
            state.scroll_to_conflict = true;
            return;
        }
        Some(owner @ Target::Plugin(_)) => {
            ask_plugin_conflict(ws, state, Target::Builtin(a), index, b, owner);
            return;
        }
        None => {}
    }
    let mut km = ws.keymap.clone();
    km.set(a, index, b);
    commit(ws, state, km);
}

/// Merkt sich die Doppelbelegung mit einem Plug-in-Befehl für die Rückfrage.
fn ask_plugin_conflict(
    ws: &Workspace,
    state: &mut CaptureState,
    who: Target,
    index: usize,
    binding: Binding,
    owner: Target,
) {
    state.plugin_conflict = Some(PluginConflict {
        who,
        index,
        binding,
        owner_label: target_label(ws, &owner),
        owner,
    });
    state.scroll_to_conflict = true;
}

/// Wie [`take`] für die Taste des Plug-in-Befehls `id`.
fn take_plugin(ws: &mut Workspace, state: &mut CaptureState, id: &str, index: usize, b: Binding) {
    state.plugin_capturing = None;
    state.info = None;
    if ws.keymap.plugin_bindings(id).get(index) == Some(&b) {
        return;
    }
    let scoped = ws.keymap.plugin_scope(id).is_some();
    if let Some(text) = Keymap::plugin_fixed_text(&b, scoped) {
        state.info = Some(text);
        return;
    }
    let who = Target::Plugin(id.to_string());
    if let Some(owner) = ws.keymap.conflict_target(&who, &b) {
        ask_plugin_conflict(ws, state, who, index, b, owner);
        return;
    }
    let mut km = ws.keymap.clone();
    // Eben geprüft: kein Besitzer, `set_plugin` gelingt.
    let _ = km.set_plugin(id, index, b);
    commit(ws, state, km);
}

/// Übernimmt `km` und speichert sie; misslingt das Speichern, der Hinweis [`keys_not_saved()`].
fn commit(ws: &mut Workspace, state: &mut CaptureState, km: Keymap) {
    state.message = (!ws.set_keymap(km)).then_some(RootMessage::Warning(Note::KeysNotSaved));
}

/// Was ein Klick im Abschnitt auslöst (nach dem Zeichnen ausgeführt).
enum Click {
    Change(Target, usize),
    Remove(Target, usize),
    Reset(Target),
    ResetAll,
    Swap,
    CancelConflict,
    CancelCapture,
}

/// Zeichnet den Abschnitt (Überschrift, Hinweise, Suche, Tabelle) und führt Klicks aus. Liest
/// vorher die Ereignisse des Erfassens ([`capture_input`]; das Fenster hat das meist schon
/// getan, dann ist nichts mehr da).
pub fn show(ui: &mut egui::Ui, ws: &mut Workspace, state: &mut CaptureState) {
    let locked = !ui.is_enabled();
    capture_input(ui.ctx(), ws, state, locked);
    // Erfassen seit dem vorigen Bild (nicht gerade erst mit diesem Klick begonnen).
    let was_capturing = state.capturing;
    let was_plugin_capturing = state.plugin_capturing.clone();
    let dark = ui.visuals().dark_mode;
    let warning = theme::palette(dark).warning;
    let muted = theme::palette(dark).text_secondary;
    let mut click = None;
    theme::section_header(ui, &section(), theme::SUB_HEADER_H);
    ui.add_space(theme::SPACE_2);
    // Hinweise vom Laden, dann ruhende Belegungen von Plug-in-Befehlen (Doppelbelegung bei der
    // Anmeldung; sie bleiben gespeichert und gelten wieder, sobald die Taste frei ist).
    for (heading, notes) in [
        (notes_heading(), ws.key_notes.clone()),
        (
            tr!("keys-notes-plugin-heading"),
            ws.keymap.parked_notes_with(|id| plugin_label(ws, id)),
        ),
    ] {
        if notes.is_empty() {
            continue;
        }
        ui.colored_label(warning, heading);
        for n in &notes {
            ui.add(egui::Label::new(egui::RichText::new(n).color(warning)).wrap());
        }
        ui.add_space(theme::SPACE_2);
    }
    ui.horizontal(|ui| {
        theme::text_field(
            ui,
            egui::TextEdit::singleline(&mut state.filter)
                .hint_text(search_hint())
                .desired_width(320.0),
        );
        let changed =
            Action::ALL.iter().any(|&a| !ws.keymap.is_default(a)) || ws.keymap.plugin_any_changed();
        if ui
            .add_enabled(changed, egui::Button::new(reset_all()))
            .clicked()
        {
            click = Some(Click::ResetAll);
        }
        // Zoomrichtung des Mausrads (wie die Einstellung in Fusion).
        let mut reversed = ws.zoom_reversed();
        if ui
            .checkbox(&mut reversed, zoom_reversed_label())
            .on_hover_text(tr!("keys-zoom-reversed-hint"))
            .changed()
            && !ws.set_zoom_reversed(reversed)
        {
            state.message = Some(RootMessage::Warning(Note::KeysNotSaved));
        }
    });
    ui.label(egui::RichText::new(help()).color(muted));
    if let Some(m) = &state.message {
        ui.colored_label(m.color(dark), m.text());
    }
    if let Some(info) = &state.info {
        ui.label(info.as_str());
    }
    ui.add_space(theme::SPACE_1);
    // Alle Breiten aus der Breite des Abschnitts, nicht aus dem Platz in der Zeile: der wächst
    // in der rollenden Tabelle mit ihrem Inhalt mit, das Fenster würde Bild für Bild breiter.
    let table_w = ui.available_width();
    let action_w = action_width(table_w);
    ui.horizontal(|ui| {
        column(ui, action_w, |ui| {
            ui.strong(column_action());
        });
        column(ui, AREA_W, |ui| {
            ui.strong(column_area());
        });
        ui.strong(column_bindings());
    });
    ui.separator();
    // Nach einer erfassten Ziehgeste ist die Taste noch unten: ihr Loslassen soll keinen Knopf
    // drücken.
    let hold = state.hold_until_release;
    let shown: Vec<RowSpec> = Action::ALL
        .iter()
        .copied()
        .filter(|&a| search::matches(a, &ws.keymap, &state.filter))
        .map(|a| RowSpec::action(&ws.keymap, a))
        .collect();
    let groups = plugin_groups(ws, &state.filter);
    // Ist die Rückfrage zur Doppelbelegung ganz zu sehen (dann muss nicht mehr gerollt werden)?
    let mut visible_conflict = false;
    theme::scroll_area(
        ui,
        egui::ScrollArea::vertical()
            .id_salt("tastenkuerzel_tabelle")
            .auto_shrink([false, true])
            .max_height(table_height_in(ui.ctx().content_rect())),
        |ui| {
            ui.set_max_width(table_w);
            ui.add_enabled_ui(!hold, |ui| {
                if shown.is_empty() && groups.is_empty() {
                    ui.label(nothing_found());
                }
                let mut conflict_seen = false;
                for spec in &shown {
                    conflict_seen |= row(ui, state, spec, table_w, action_w, &mut click);
                }
                // Eine Gruppe je Plug-in (Name als Überschrift), dahinter die Befehle von
                // Plug-ins, die gerade nicht laufen.
                for (name, missing, rows) in &groups {
                    ui.add_space(theme::SPACE_2);
                    ui.strong(name.as_str());
                    if *missing {
                        ui.label(egui::RichText::new(tr!("keys-plugin-missing-help")).color(muted));
                    }
                    for spec in rows {
                        conflict_seen |= row(ui, state, spec, table_w, action_w, &mut click);
                    }
                }
                visible_conflict = conflict_seen;
            });
        },
    );
    if visible_conflict {
        state.scroll_to_conflict = false;
    }
    match click {
        Some(Click::Change(t, i)) => {
            state.capturing = None;
            state.plugin_capturing = None;
            match t {
                Target::Builtin(a) => state.capturing = Some((a, i)),
                Target::Plugin(id) => state.plugin_capturing = Some((id, i)),
            }
            state.pending_conflict = None;
            state.plugin_conflict = None;
            state.drag_start = None;
            state.info = None;
        }
        Some(Click::Remove(t, i)) => {
            let mut km = ws.keymap.clone();
            match t {
                Target::Builtin(a) => km.remove(a, i),
                Target::Plugin(id) => km.remove_plugin(&id, i),
            }
            state.stop();
            state.info = None;
            commit(ws, state, km);
        }
        Some(Click::Reset(t)) => {
            let mut km = ws.keymap.clone();
            // (Belegung, Name dessen, der sie abgeben muss)
            let mut taken: Vec<(Binding, String)> = Vec::new();
            match &t {
                Target::Builtin(a) => {
                    for b in a.default_bindings() {
                        for p in ws.keymap.plugin_owners(b, None) {
                            taken.push((*b, plugin_label(ws, &p)));
                        }
                    }
                    taken.extend(km.reset(*a).into_iter().map(|(b, o)| (b, o.label())));
                }
                Target::Plugin(id) => {
                    let lost = km.reset_plugin(id);
                    taken.extend(lost.into_iter().map(|(b, o)| (b, target_label(ws, &o))));
                }
            }
            state.stop();
            state.info = (!taken.is_empty()).then(|| {
                taken
                    .iter()
                    .map(|(b, o)| taken_text_named(b, o))
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            commit(ws, state, km);
        }
        Some(Click::ResetAll) => {
            let mut km = ws.keymap.clone();
            km.reset_all();
            state.stop();
            state.info = None;
            commit(ws, state, km);
        }
        Some(Click::Swap) => {
            if let Some((a, i, b, _)) = state.pending_conflict.take() {
                let mut km = ws.keymap.clone();
                // Alle, die sie verlieren (mit „Überall“ können es mehrere sein), auch Befehle
                // von Plug-ins, soweit sie sich stören.
                let names: Vec<String> = km
                    .conflicts(&Target::Builtin(a), &b)
                    .iter()
                    .map(|o| target_label(ws, o))
                    .collect();
                km.swap(a, i, b);
                state.info = Some(
                    names
                        .iter()
                        .map(|n| swapped_text_named(&b, n))
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                commit(ws, state, km);
            } else if let Some(c) = state.plugin_conflict.take() {
                let mut km = ws.keymap.clone();
                // Alle, die sie verlieren: jede Aktion und jeder andere Befehl mit dieser Taste.
                let names: Vec<String> = km
                    .conflicts(&c.who, &c.binding)
                    .iter()
                    .map(|o| target_label(ws, o))
                    .collect();
                km.swap_target(&c.who, c.index, c.binding);
                state.info = Some(
                    names
                        .iter()
                        .map(|n| swapped_text_named(&c.binding, n))
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                commit(ws, state, km);
            }
        }
        Some(Click::CancelConflict) => {
            state.pending_conflict = None;
            state.plugin_conflict = None;
        }
        Some(Click::CancelCapture) => {
            state.capturing = None;
            state.plugin_capturing = None;
            state.drag_start = None;
        }
        None => {
            // Ein Klick woanders (Suchfeld, Projektverzeichnis, außerhalb des Fensters) beendet
            // das Erfassen: sonst landete die nächste Taste für das Feld in der Belegung.
            let elsewhere = ui.input(|i| i.pointer.primary_clicked());
            if elsewhere && was_capturing.is_some() && state.capturing == was_capturing {
                state.capturing = None;
                state.drag_start = None;
            }
            if elsewhere
                && was_plugin_capturing.is_some()
                && state.plugin_capturing == was_plugin_capturing
            {
                state.plugin_capturing = None;
                state.drag_start = None;
            }
        }
    }
    publish(ui.ctx(), state);
}

/// Spalte fester Breite (auch in der Übersicht, [`super::overview`]).
pub(super) fn column(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, theme::ROW_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            add(ui);
        },
    );
}

/// Eine Belegung als Chip (vertiefte Fläche, nicht anklickbar). Als Widget mit bekannter Größe,
/// damit die umbrechende Zeile vor ihm umbricht statt ihn hinauszuschieben. Auch in der
/// Übersicht ([`super::overview`]).
pub(super) fn chip(ui: &mut egui::Ui, text: &str, color: Option<egui::Color32>) {
    let dark = ui.visuals().dark_mode;
    let t = egui::RichText::new(text);
    ui.add(
        egui::Button::new(match color {
            Some(c) => t.color(c),
            None => t,
        })
        .fill(theme::palette(dark).bg_inset)
        .stroke(egui::Stroke::NONE)
        .sense(egui::Sense::hover()),
    );
}

fn capture_prompt(a: Action) -> String {
    match a {
        Action::ViewZoom => wheel_now(),
        a if is_mouse_action(a) => drag_now(),
        a if a.accepts_double_click() => press_key_or_double_click(),
        _ => press_key(),
    }
}

/// Was eine Zeile der Tabelle zeigt: eine Aktion oder ein Plug-in-Befehl.
struct RowSpec {
    target: Target,
    label: String,
    area: String,
    list: Vec<Binding>,
    is_default: bool,
    /// Gedämpft und ohne Wirkung (Plug-in läuft nicht; nur die gespeicherten Belegungen).
    enabled: bool,
}

impl RowSpec {
    fn action(km: &Keymap, a: Action) -> RowSpec {
        RowSpec {
            target: Target::Builtin(a),
            label: a.label(),
            area: a.area().label(),
            list: km.bindings(a).to_vec(),
            is_default: km.is_default(a),
            enabled: true,
        }
    }
}

/// Die Gruppen der Plug-in-Befehle: je Plug-in (Anzeigename) die Zeilen seiner Befehle, dahinter
/// eine Gruppe für Befehle, deren Plug-in nicht bekannt ist. Zeilen nicht laufender Plug-ins
/// (nur gespeicherte Belegungen) tragen die volle Id statt der Beschriftung und sind gedämpft.
/// Nur Zeilen, die zu `filter` passen.
fn plugin_groups(ws: &Workspace, filter: &str) -> Vec<(String, bool, Vec<RowSpec>)> {
    let km = &ws.keymap;
    let running = ws.plugins.host.commands();
    let workspaces = ws.plugins.host.workspaces();
    let known: Vec<String> = ws
        .plugins
        .host
        .entries()
        .iter()
        .map(|e| e.id.clone())
        .collect();
    // (Fehlt-Gruppe zuletzt, Name) → Zeilen.
    let mut groups: std::collections::BTreeMap<(bool, String), Vec<RowSpec>> = Default::default();
    for id in km.plugin_ids() {
        let live = running.iter().find(|c| c.full_id == id);
        let owner = match live {
            Some(c) => Some(c.plugin.clone()),
            None => known
                .iter()
                .find(|p| {
                    id.strip_prefix(p.as_str())
                        .is_some_and(|r| r.starts_with('.'))
                })
                .cloned(),
        };
        let (group, missing) = match &owner {
            Some(p) => (ws.plugins.plugin_name(p), false),
            None => (tr!("keys-plugin-missing"), true),
        };
        let label = live.map_or_else(|| id.clone(), |c| c.label.clone());
        if !search::matches_plugin(&id, &label, &group, km, filter) {
            continue;
        }
        // Der Bereich eines Befehls mit Arbeitsbereich ist dessen Name, sonst „Überall“.
        let area = live
            .and_then(|c| c.workspace.as_deref().map(|w| (c.plugin.as_str(), w)))
            .map_or_else(
                || Area::All.label(),
                |(plugin, w)| {
                    workspaces
                        .iter()
                        .find(|x| x.plugin == plugin && x.id == w)
                        .map_or_else(|| w.to_string(), |x| x.label.clone())
                },
            );
        groups.entry((missing, group)).or_default().push(RowSpec {
            target: Target::Plugin(id.clone()),
            area,
            list: km.plugin_bindings(&id).to_vec(),
            is_default: km.plugin_is_default(&id),
            enabled: live.is_some(),
            label,
        });
    }
    groups
        .into_iter()
        .map(|((missing, name), rows)| (name, missing, rows))
        .collect()
}

/// Ein Befehl in der Tastenübersicht: volle Id, Beschriftung, Belegungen.
pub(super) type OverviewCommand = (String, String, Vec<Binding>);

/// Die Befehle laufender Plug-ins für die Tastenübersicht: je Plug-in (Anzeigename) die Befehle
/// mit voller Id, Beschriftung und Belegungen, nur solche, die zu `filter` passen. Befehle von
/// Plug-ins, die nicht laufen, fehlen (sie lösen nichts aus).
pub(super) fn plugin_overview_groups(
    ws: &Workspace,
    filter: &str,
) -> Vec<(String, Vec<OverviewCommand>)> {
    plugin_groups(ws, filter)
        .into_iter()
        .filter_map(|(name, _, rows)| {
            let rows: Vec<_> = rows
                .into_iter()
                .filter(|r| r.enabled)
                .filter_map(|r| match r.target {
                    Target::Plugin(id) => Some((id, r.label, r.list)),
                    Target::Builtin(_) => None,
                })
                .collect();
            (!rows.is_empty()).then_some((name, rows))
        })
        .collect()
}

/// Beschriftung des Befehls `id` (laufendes Plug-in), sonst die volle Id.
fn plugin_label(ws: &Workspace, id: &str) -> String {
    ws.plugins
        .host
        .commands()
        .into_iter()
        .find(|c| c.full_id == id)
        .map_or_else(|| id.to_string(), |c| c.label)
}

/// Name eines Ziels für Hinweise: Beschriftung der Aktion oder des Befehls.
fn target_label(ws: &Workspace, t: &Target) -> String {
    match t {
        Target::Builtin(a) => a.label(),
        Target::Plugin(id) => plugin_label(ws, id),
    }
}

/// Eine Zeile der Tabelle, darunter gegebenenfalls die Doppelbelegung. Ist diese neu
/// (`scroll_to_conflict`), wird sie ins Bild gerollt, bis sie ganz zu sehen ist; `true`, wenn sie
/// ganz zu sehen ist.
fn row(
    ui: &mut egui::Ui,
    state: &CaptureState,
    spec: &RowSpec,
    table_w: f32,
    action_w: f32,
    click: &mut Option<Click>,
) -> bool {
    let dark = ui.visuals().dark_mode;
    let accent = theme::accent(dark);
    let muted = theme::palette(dark).text_secondary;
    let list = &spec.list;
    let target = &spec.target;
    let capturing = match target {
        Target::Builtin(a) => state.capturing.filter(|(x, _)| x == a).map(|(_, i)| i),
        Target::Plugin(id) => state
            .plugin_capturing
            .as_ref()
            .filter(|(x, _)| x == id)
            .map(|(_, i)| *i),
    };
    let prompt = match target {
        Target::Builtin(a) => capture_prompt(*a),
        Target::Plugin(_) => press_key(),
    };
    // Offene Doppelbelegung dieser Zeile: Belegung und Name des Besitzers.
    let conflict: Option<(Binding, String)> = match target {
        Target::Builtin(a) => state
            .pending_conflict
            .as_ref()
            .filter(|(ca, _, _, _)| ca == a)
            .map(|(_, _, b, o)| (*b, o.label())),
        Target::Plugin(_) => None,
    }
    .or_else(|| {
        state
            .plugin_conflict
            .as_ref()
            .filter(|c| c.who == *target)
            .map(|c| (c.binding, c.owner_label.clone()))
    });
    let mut visible = false;
    let id = match target {
        Target::Builtin(a) => a.id().to_string(),
        Target::Plugin(id) => id.clone(),
    };
    ui.push_id(id, |ui| {
        let mut body = |ui: &mut egui::Ui| {
            ui.horizontal_top(|ui| {
                column(ui, action_w, |ui| {
                    ui.add(egui::Label::new(spec.label.as_str()).wrap());
                });
                column(ui, AREA_W, |ui| {
                    ui.label(spec.area.as_str());
                });
                let gaps = 3.0 * ui.spacing().item_spacing.x;
                let width = (table_w - action_w - AREA_W - RESET_W - gaps).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, theme::ROW_H),
                    egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                    |ui| {
                        ui.set_min_width(width);
                        if list.is_empty() && capturing.is_none() {
                            chip(ui, &unbound(), Some(muted));
                        }
                        // Chip und Knöpfe einzeln in die umbrechende Zeile (nicht als Block): so
                        // rutschen bei wenig Platz die Knöpfe in die nächste Zeile.
                        for (i, b) in list.iter().enumerate() {
                            if capturing == Some(i) {
                                chip(ui, &prompt, Some(accent));
                                if ui.small_button(cancel()).clicked() {
                                    *click = Some(Click::CancelCapture);
                                }
                            } else {
                                chip(ui, &text::binding_text(b), None);
                                if ui.small_button(change()).clicked() {
                                    *click = Some(Click::Change(target.clone(), i));
                                }
                                if ui.small_button(remove()).clicked() {
                                    *click = Some(Click::Remove(target.clone(), i));
                                }
                            }
                        }
                        if capturing.is_some_and(|i| i >= list.len()) {
                            chip(ui, &prompt, Some(accent));
                            if ui.small_button(cancel()).clicked() {
                                *click = Some(Click::CancelCapture);
                            }
                        } else if ui.small_button(add()).clicked() {
                            *click = Some(Click::Change(target.clone(), list.len()));
                        }
                    },
                );
                column(ui, RESET_W, |ui| {
                    if ui
                        .add_enabled(!spec.is_default, egui::Button::new(reset()))
                        .clicked()
                    {
                        *click = Some(Click::Reset(target.clone()));
                    }
                });
            });
        };
        if spec.enabled {
            body(ui);
        } else {
            ui.add_enabled_ui(false, body);
        }
        if let Some((b, other)) = &conflict {
            let r = ui.horizontal_wrapped(|ui| {
                ui.add_space(action_w + AREA_W);
                ui.colored_label(theme::palette(dark).warning, conflict_text_named(b, other));
                if ui.button(swap()).clicked() {
                    *click = Some(Click::Swap);
                }
                if ui.button(cancel()).clicked() {
                    *click = Some(Click::CancelConflict);
                }
            });
            visible = ui.clip_rect().contains_rect(r.response.rect);
            if state.scroll_to_conflict && !visible {
                r.response.scroll_to_me(Some(egui::Align::Center));
            }
        }
    });
    visible
}
