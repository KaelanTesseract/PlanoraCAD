//! Verbund-Anleitung: Typen, Aufbauprüfung und (später) Bau eines Körpers aus mehreren
//! Formteilen. Hängt nur von Kern und Mathematik ab, damit Programm und SDK sie teilen.

mod check;
mod types;

pub use check::check_structure;
pub use types::{
    BlendStep, CompoundError, CompoundRecipe, Copies, Direction, EdgePick, ErrorKind, FaceKind,
    FacePick, MAX_COPIES, MAX_EDGE_PICKS, MAX_KEY_CHARS, MAX_STEPS, MAX_TAPER_DEG, Shape,
    ShapeStep, Step, StepOp,
};
