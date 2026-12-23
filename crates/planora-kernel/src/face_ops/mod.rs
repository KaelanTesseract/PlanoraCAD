//! Flächen direkt ändern (Teilprojekt 13): Schale, später Fläche versetzen, ersetzen,
//! verschieben und Verjüngung. Gemeinsam sind die versetzten Träger ([`carrier`]).

pub mod carrier;
pub mod skin;

pub use carrier::{offset_surface, tangent_faces};
pub use skin::{Corner, Side, SkinRule};
