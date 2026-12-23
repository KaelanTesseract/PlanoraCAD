//! Flächen direkt ändern (Teilprojekt 13): Schale, später Fläche versetzen, ersetzen,
//! verschieben und Verjüngung. Gemeinsam sind die versetzten Träger ([`carrier`]).

pub mod arrange;
pub mod carrier;
pub mod error;
pub mod skin;

pub use arrange::{Carrier, arrange};
pub use carrier::{offset_surface, tangent_faces};
pub use error::FaceOpError;
pub use skin::{Corner, Side, SkinRule};
