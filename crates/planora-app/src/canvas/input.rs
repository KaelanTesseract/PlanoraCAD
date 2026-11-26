//! Die Eingaben eines Bildes auf der Zeichenfläche als Ereignisse fürs Plug-in (Plug-ins
//! Etappe 3, Task 9). Mehrere Bewegungen eines Bildes werden zur letzten zusammengefasst;
//! Drücken, Loslassen, Esc und Rechtsklick werden nie zusammengefasst und gehen in ihrer
//! Reihenfolge vor der zusammengefassten Bewegung hinaus (Spec „Aufrufe je Bild“).
//!
//! Was davon das Plug-in bekommt und was die Auswahl des Programms, entscheidet
//! [`super::tool`]. Andere Tasten als Esc gehen als `key` ans Plug-in; welche Tasten das sind,
//! bestimmt der Aufrufer: er reicht nur Ereignisse durch, die kein Befehl und keine Aktion der
//! Tastenbelegung verbraucht hat und die die Fläche mit Tastaturfokus bekam (Task 10).

use super::xform::CanvasXform;
use egui::{Event, Key, Pos2, Rect};
use planora_plugin_host::runtime::{
    CanvasEvent, KeyEvent, Modifiers, MouseButton, Pointer, SnapKind, ViewInfo,
};

/// Die Eingaben eines Bildes: die nie zusammengefassten in Reihenfolge, dazu die letzte
/// Bewegung.
#[derive(Debug, Default)]
pub struct FrameEvents {
    pub discrete: Vec<CanvasEvent>,
    pub last_move: Option<Pointer>,
}

/// Das Fangen eines Weltpunkts: gefangener Punkt und Art.
pub type SnapFn<'a> = &'a dyn Fn([f64; 2]) -> ([f64; 2], SnapKind);

/// Die Eingaben eines Bildes (siehe [`collect_from`]); ein Druck aus einem früheren Bild zählt
/// hier nicht.
pub fn collect(events: &[Event], rect: Rect, x: &CanvasXform, snap: SnapFn<'_>) -> FrameEvents {
    let mut pressed = false;
    collect_from(events, rect, x, snap, &mut pressed)
}

/// Die Eingaben eines Bildes. Zeiger außerhalb von `rect` zählen nur, solange ein linker Druck
/// in der Fläche begann; `pressed` hält das über die Bilder hinweg (der Aufrufer bewahrt es je
/// Fläche auf). Eine Bewegung vor einem Druck, Loslassen oder Rechtsklick entfällt: dessen
/// Zeiger ist neuer.
pub fn collect_from(
    events: &[Event],
    rect: Rect,
    x: &CanvasXform,
    snap: SnapFn<'_>,
    pressed: &mut bool,
) -> FrameEvents {
    let mut fe = FrameEvents::default();
    // Egui meldet Umschalttasten nur an Tasten und Knöpfen; eine Bewegung erbt die letzten.
    let mut mods = Modifiers::empty();
    let zeiger = |p: Pos2, button: MouseButton, mods: Modifiers| {
        let raw = x.to_world(rect, p);
        let (pos, kind) = snap(raw);
        Pointer {
            pos: (pos[0], pos[1]),
            raw: (raw[0], raw[1]),
            snap: kind,
            button,
            mods,
        }
    };
    for e in events {
        match e {
            Event::PointerMoved(p) => {
                if *pressed || rect.contains(*p) {
                    let button = if *pressed {
                        MouseButton::Left
                    } else {
                        MouseButton::None
                    };
                    fe.last_move = Some(zeiger(*p, button, mods));
                }
            }
            Event::PointerButton {
                pos,
                button,
                pressed: down,
                modifiers,
            } => {
                mods = modifiers_of(*modifiers);
                let inside = rect.contains(*pos);
                let ereignis = match (button, *down) {
                    (egui::PointerButton::Primary, true) if inside => {
                        *pressed = true;
                        CanvasEvent::PointerDown(zeiger(*pos, MouseButton::Left, mods))
                    }
                    (egui::PointerButton::Primary, false) if *pressed => {
                        *pressed = false;
                        CanvasEvent::PointerUp(zeiger(*pos, MouseButton::Left, mods))
                    }
                    (egui::PointerButton::Secondary, true) if inside => {
                        CanvasEvent::Context(zeiger(*pos, MouseButton::Right, mods))
                    }
                    _ => continue,
                };
                fe.discrete.push(ereignis);
                fe.last_move = None;
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => {
                mods = modifiers_of(*modifiers);
                fe.discrete.push(CanvasEvent::Escape);
            }
            // Jede andere gedrückte Taste (auch wiederholt) geht als `key` hinaus; die Namen sind
            // die von egui (`Key::name`, z. B. „Q“, „F6“, „ArrowUp“).
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if *key != Key::Escape => {
                mods = modifiers_of(*modifiers);
                fe.discrete.push(CanvasEvent::Key(KeyEvent {
                    key: key.name().into(),
                    mods,
                }));
            }
            _ => {}
        }
    }
    fe
}

/// Die Umschalttasten fürs Plug-in; Strg ist auf dem Mac die Befehlstaste.
fn modifiers_of(m: egui::Modifiers) -> Modifiers {
    let mut out = Modifiers::empty();
    if m.shift {
        out |= Modifiers::SHIFT;
    }
    if m.command || m.ctrl {
        out |= Modifiers::CTRL;
    }
    if m.alt {
        out |= Modifiers::ALT;
    }
    out
}

/// Was hinausgeht: die nie zusammengefassten in Reihenfolge, danach höchstens eine Bewegung –
/// nur wenn `wants_moves` (ein Werkzeug läuft oder das Plug-in verlangt `want-hover`).
pub fn outgoing(fe: FrameEvents, wants_moves: bool) -> Vec<CanvasEvent> {
    let mut out = fe.discrete;
    if wants_moves && let Some(m) = fe.last_move {
        out.push(CanvasEvent::PointerMove(m));
    }
    out
}

/// Sichtbarer Ausschnitt und Maßstab, wie zuletzt gemeldet.
pub type ViewKey = ([[f64; 2]; 2], f32);

/// `view-changed`, wenn sich Ausschnitt oder Maßstab gegen `last` geändert haben (höchstens
/// einmal je Bild: der Aufrufer fragt einmal je Bild); merkt den neuen Stand in `last`.
pub fn view_changed(
    last: &mut Option<ViewKey>,
    rect: Rect,
    x: &CanvasXform,
) -> Option<CanvasEvent> {
    let now = (x.visible(rect), x.px_per_mm);
    if *last == Some(now) {
        return None;
    }
    *last = Some(now);
    let [min, max] = now.0;
    Some(CanvasEvent::ViewChanged(ViewInfo {
        min: (min[0], min[1]),
        max: (max[0], max[1]),
        px_per_mm: f64::from(now.1),
    }))
}
