//! Markierungsmenü (Rad) und Rechtsklick-Geste, Fusion „Marking Menu“: Richtungen, Belegung der
//! Räder und der Zug der Maus (Logik), die Liste darunter und die Anzeige in der Ansicht
//! ([`view`]).

pub mod gesture;
pub mod list;
pub mod view;
pub mod wheel;

pub use gesture::{GESTURE_MIN_PX, Gesture, GestureEnd, HOLD_SECS};
pub use wheel::{Dir, Slot, Wheel, dir_of, slot, slot_action};
