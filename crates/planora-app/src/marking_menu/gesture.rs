//! Der Zug mit der rechten Maustaste: Klick, Halten (Rad erscheint) oder Wischen.

use super::wheel::{Dir, Wheel, dir_of};
use egui::{Pos2, Vec2};

/// Mindestweg in Pixeln, ab dem ein Zug eine Richtung hat.
pub const GESTURE_MIN_PX: f32 = 24.0;
/// So lange (Sekunden) muss die Taste gehalten sein, bis das Rad erscheint.
pub const HOLD_SECS: f64 = 0.25;

/// Ergebnis beim Loslassen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureEnd {
    /// Kurzer Rechtsklick ohne Zug: das gewohnte Kontextmenü.
    Click,
    /// Ein Feld gewählt (Rad und Richtung).
    Chose(Wheel, Dir),
    /// Skizzenrad geöffnet, aber nichts gewählt.
    Nothing,
}

/// Ein laufender Zug. Die Wahl kommt von der Endposition beim Loslassen, gemessen vom
/// Ursprung des gerade geltenden Rads.
#[derive(Clone, Debug)]
pub struct Gesture {
    origin: Pos2,
    start_t: f64,
    wheel: Wheel,
    pos: Pos2,
}

impl Gesture {
    pub fn new(start: Pos2, t: f64) -> Gesture {
        Gesture {
            origin: start,
            start_t: t,
            wheel: Wheel::Main,
            pos: start,
        }
    }

    fn delta(&self) -> Vec2 {
        self.pos - self.origin
    }

    /// Mausbewegung. Erreicht der Zug im Hauptrad S, wechselt er ins Skizzenrad, mit dem
    /// Ursprung an dieser Stelle.
    pub fn update(&mut self, p: Pos2, _t: f64) {
        self.pos = p;
        if self.wheel == Wheel::Main && dir_of(self.delta()) == Some(Dir::S) {
            self.wheel = Wheel::Sketch;
            self.origin = p;
        }
    }

    /// Taste losgelassen.
    pub fn release(&mut self, p: Pos2, t: f64) -> GestureEnd {
        self.update(p, t);
        match (dir_of(self.delta()), self.wheel) {
            (Some(d), w) => GestureEnd::Chose(w, d),
            (None, Wheel::Main) => GestureEnd::Click,
            (None, Wheel::Sketch) => GestureEnd::Nothing,
        }
    }

    /// Das Rad wird erst nach [`HOLD_SECS`] gezeigt; im Skizzenrad immer.
    pub fn wheel_visible(&self, t: f64) -> bool {
        self.wheel == Wheel::Sketch || t - self.start_t >= HOLD_SECS
    }

    pub fn wheel(&self) -> Wheel {
        self.wheel
    }

    /// Ursprung des geltenden Rads (für die Anzeige).
    pub fn origin(&self) -> Pos2 {
        self.origin
    }
}
