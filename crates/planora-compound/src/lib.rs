//! Verbund-Anleitung: Typen, Aufbauprüfung und Bau eines Körpers aus mehreren Formteilen.
//! Hängt nur von Kern, Mathematik und Sprachtexten ab, damit Programm und SDK sie teilen.

mod build;
mod check;
mod types;

pub use build::{
    CancelAfterGuard, StepDelayGuard, build, build_observed, cancel_after_steps_for_tests,
    delay_steps_for_tests, step_delay_for_tests,
};
pub use check::check_structure;
pub use types::{
    BlendStep, CompoundError, CompoundRecipe, Copies, Direction, EdgePick, ErrorKind, FaceKind,
    FacePick, MAX_COPIES, MAX_EDGE_PICKS, MAX_KEY_CHARS, MAX_STEPS, MAX_TAPER_DEG, Shape,
    ShapeStep, Step, StepOp,
};
