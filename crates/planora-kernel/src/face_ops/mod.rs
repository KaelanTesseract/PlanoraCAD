//! Flächen direkt ändern (Teilprojekt 13): Schale, Fläche versetzen, später ersetzen,
//! verschieben und Verjüngung. Gemeinsam sind die versetzten Träger ([`carrier`]).

pub mod arrange;
pub mod bar_round;
mod carrier;
pub mod cutter;
pub(crate) mod detail;
pub mod edit;
pub mod error;
mod free_outline;
mod free_split;
mod hull;
mod motion;
pub mod offset_fit;
pub mod parting;
pub mod paste;
mod reblend;
mod rebuild;
mod round_out;
pub mod sheet_trim;
pub mod shell;
pub mod skin;
pub mod split_body;
pub mod split_faces;
pub mod taper;
mod unround;

pub use arrange::{Carrier, arrange};
pub use carrier::{offset_surface, tangent_faces};
pub use cutter::Cutter;
pub use edit::{FaceChange, FaceEdit, ReplaceTarget, edit_faces, replace_faces};
pub use error::FaceOpError;
pub use offset_fit::{OffsetError, OffsetFit, extended, least_radius, offset_fitted};
pub use parting::{Parting, SilhouetteKind, parting, silhouette_split};
pub use paste::{Fitted, PasteTool, face_groups, paste_tool, upright};
pub use sheet_trim::trim_by_sheet;
pub use shell::{ShellRequest, ShellWall};
pub use skin::{Corner, Side, SkinRule};
pub use split_body::{BodySplit, split_body};
pub use split_faces::{FaceCutter, FacesSplit, split_faces};
pub use taper::{MovingSide, TaperKind, TaperMode, TaperRequest, TaperSides, taper_faces};
