//! Flächen direkt ändern (Teilprojekt 13): Schale, Fläche versetzen, später ersetzen,
//! verschieben und Verjüngung. Gemeinsam sind die versetzten Träger ([`carrier`]).

pub mod arrange;
pub mod carrier;
mod detail;
pub mod edit;
pub mod error;
mod hull;
pub mod shell;
pub mod skin;

pub use arrange::{Carrier, arrange};
pub use carrier::{offset_surface, tangent_faces};
pub use edit::{FaceChange, FaceEdit, edit_faces};
pub use error::FaceOpError;
pub use shell::{ShellRequest, ShellWall};
pub use skin::{Corner, Side, SkinRule};
