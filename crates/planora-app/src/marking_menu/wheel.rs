//! Die acht Richtungen und die Belegung der beiden Räder (Spec §5.1–§5.4).

use super::gesture::GESTURE_MIN_PX;
use crate::keymap::Action;
use egui::Vec2;

/// Eine der acht Hauptrichtungen, im Uhrzeigersinn ab Norden (oben).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Dir {
    /// Alle acht Richtungen im Uhrzeigersinn ab N.
    pub const ALL: [Dir; 8] = [
        Dir::N,
        Dir::NE,
        Dir::E,
        Dir::SE,
        Dir::S,
        Dir::SW,
        Dir::W,
        Dir::NW,
    ];
}

/// Richtung eines Zugs; `None` unter [`GESTURE_MIN_PX`]. Bildschirm-y zeigt nach unten.
/// Jede Richtung deckt 22,5° nach beiden Seiten ab.
pub fn dir_of(v: Vec2) -> Option<Dir> {
    if v.length() < GESTURE_MIN_PX {
        return None;
    }
    // Winkel ab Norden im Uhrzeigersinn (0..360).
    let deg = v.x.atan2(-v.y).to_degrees().rem_euclid(360.0);
    let sector = ((deg + 22.5) / 45.0).floor() as usize % 8;
    Some(Dir::ALL[sector])
}

/// Welches Rad gerade gilt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wheel {
    Main,
    Sketch,
}

/// Ein Feld eines Rads. `Ok` und `Cancel` stehen bei laufendem Befehl an Stelle von
/// Wiederherstellen und Rückgängig.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Repeat,
    PressPull,
    Redo,
    Hole,
    /// Kein Befehl: öffnet das Skizzenrad.
    SketchMenu,
    MoveCopy,
    Undo,
    Delete,
    Ok,
    Cancel,
    FinishSketch,
    Rectangle,
    Spline,
    Project,
    Line,
    Offset,
    Dimension,
    Circle,
}

/// Feld eines Rads in einer Richtung. Bei `running` (ein Befehl läuft) ist E = `Ok` und
/// W = `Cancel`; das gilt nur im Hauptrad.
pub fn slot(wheel: Wheel, d: Dir, running: bool) -> Slot {
    match wheel {
        Wheel::Main => match d {
            Dir::N => Slot::Repeat,
            Dir::NE => Slot::PressPull,
            Dir::E if running => Slot::Ok,
            Dir::E => Slot::Redo,
            Dir::SE => Slot::Hole,
            Dir::S => Slot::SketchMenu,
            Dir::SW => Slot::MoveCopy,
            Dir::W if running => Slot::Cancel,
            Dir::W => Slot::Undo,
            Dir::NW => Slot::Delete,
        },
        Wheel::Sketch => match d {
            Dir::N => Slot::FinishSketch,
            Dir::NE => Slot::Rectangle,
            Dir::E => Slot::Spline,
            Dir::SE => Slot::Project,
            Dir::S => Slot::Line,
            Dir::SW => Slot::Offset,
            Dir::W => Slot::Dimension,
            Dir::NW => Slot::Circle,
        },
    }
}

/// Die Aktion hinter einem Feld; mit `in_sketch` die Skizzenfassung, wo es sie gibt.
/// `None` für `SketchMenu` (kein Befehl) und für `FinishSketch` (es gibt noch keine
/// `Action` dafür, siehe Bericht zu Task 6).
pub fn slot_action(slot: Slot, in_sketch: bool) -> Option<Action> {
    let a = match slot {
        Slot::Repeat if in_sketch => Action::SketchRepeatLast,
        Slot::Repeat => Action::RepeatLast,
        Slot::PressPull => Action::PressPull,
        Slot::Redo => Action::Redo,
        Slot::Hole => Action::Hole,
        Slot::SketchMenu => return None,
        Slot::MoveCopy if in_sketch => Action::SketchMoveCopy,
        Slot::MoveCopy => Action::MoveCopy,
        Slot::Undo => Action::Undo,
        // In der Skizze gibt es keine eigene Löschen-Aktion; es gilt dieselbe.
        Slot::Delete => Action::DeleteSelection,
        Slot::Ok => Action::MarkingOk,
        Slot::Cancel => Action::MarkingCancel,
        Slot::FinishSketch => return None,
        Slot::Rectangle => Action::SketchRectangle,
        Slot::Spline => Action::SketchSplineFit,
        Slot::Project => Action::SketchProjectEdge,
        Slot::Line => Action::SketchLine,
        Slot::Offset => Action::SketchOffset,
        Slot::Dimension => Action::SketchDimension,
        Slot::Circle => Action::SketchCircle,
    };
    Some(a)
}
