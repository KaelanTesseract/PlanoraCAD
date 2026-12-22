//! Markierungsmenü (Rad) und Rechtsklick-Geste, Fusion „Marking Menu“. Hier nur die Logik:
//! Richtungen, Belegung der Räder und der Zug der Maus. Die Anzeige kommt später darauf auf.

pub mod gesture;
pub mod list;
pub mod wheel;

pub use gesture::{GESTURE_MIN_PX, Gesture, GestureEnd, HOLD_SECS};
pub use wheel::{Dir, Slot, Wheel, dir_of, slot, slot_action};
