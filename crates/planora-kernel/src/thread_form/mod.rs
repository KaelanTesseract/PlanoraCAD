//! Modellierte Gewinde (TP 11 Etappe 3, Entwurf §9.1). Der Umriss quer zur Achse ist überall
//! gleich, nur gedreht. Die Gewindeflächen lassen sich deshalb direkt aufbauen, ohne Schnitt.

mod build;
mod direct;
mod extent;
mod insert;
mod open_side;
mod profile;
mod rejoin;
mod resize;
mod room;
mod seams;
mod trimmed;
mod under;

pub use build::thread_body;
pub use insert::{ThreadCut, insert_thread};
pub use profile::ThreadForm;
pub use resize::{offset_wall_parts, offset_walls};
pub use seams::{is_thread_flank, thread_seams};
pub use trimmed::{WholeWall, whole_wall};

use crate::boolean::budget::cancelled;
use planora_i18n::tr;
use std::fmt;

/// Höchstzahl Gänge je Wand.
pub const MAX_MODELED_TURNS: u32 = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum ThreadFormError {
    /// Die Maße sind nicht endlich, zu klein oder zu groß, oder der Umriss schneidet sich selbst.
    Dimensions,
    /// Mehr als [`MAX_MODELED_TURNS`] Gänge.
    TooManyTurns,
    /// Das Gewinde hat keine oder fast keine Länge.
    TooShort,
    /// Die Wand ist für ein modelliertes Gewinde nicht geeignet.
    Wall,
    /// Eine andere Fläche lässt neben oder am Ende des Gewindes keinen Platz.
    Neighbour,
    /// Vor der Wand steht im Bereich des Gewindes Material vor, etwa eine Nase oder eine
    /// Abflachung im Loch.
    Protrusion,
    /// Die Wand geht im Bereich des Gewindes glatt in eine andere Fläche über, etwa am Langloch.
    Smooth,
    /// Das Gewinde lässt sich nicht auf die Wand zuschneiden (mit Grund).
    Trim(String),
    /// Abbruch durch den Aufrufer.
    Cancelled,
}

impl fmt::Display for ThreadFormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            ThreadFormError::Dimensions => tr!("kernel-thread-dimensions"),
            ThreadFormError::TooManyTurns => {
                tr!("kernel-thread-too-many-turns", max = MAX_MODELED_TURNS)
            }
            ThreadFormError::TooShort => tr!("kernel-thread-too-short"),
            ThreadFormError::Wall => tr!("kernel-thread-wall"),
            ThreadFormError::Neighbour => tr!("kernel-thread-neighbour"),
            ThreadFormError::Protrusion => tr!("kernel-thread-protrusion"),
            ThreadFormError::Smooth => tr!("kernel-thread-smooth"),
            ThreadFormError::Trim(reason) => {
                tr!("kernel-thread-trim", reason = reason.as_str())
            }
            ThreadFormError::Cancelled => cancelled(),
        })
    }
}

impl std::error::Error for ThreadFormError {}
