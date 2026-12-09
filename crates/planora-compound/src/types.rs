//! Typen der Verbund-Anleitung. Die Fehlertexte bildet der Aufrufer (kein i18n hier).

use planora_kernel::Profile;
use planora_math::{DVec2, DVec3, Frame};

/// Höchstens so viele Schritte je Körper.
pub const MAX_STEPS: usize = 10_000;
/// Höchstens so viele Kopien je Körper, über alle Schritte zusammen.
pub const MAX_COPIES: usize = 10_000;
/// Höchstens so viele Kantenwahlen je Verrunden- oder Fase-Schritt.
pub const MAX_EDGE_PICKS: usize = 1_000;
/// Höchstens so viele Zeichen im Schlüssel eines Schritts.
pub const MAX_KEY_CHARS: usize = 64;
/// Verjüngungswinkel müssen betragsmäßig kleiner sein (Grad).
pub const MAX_TAPER_DEG: f64 = 89.0;

/// Eine Verbund-Anleitung: Schritte in der Reihenfolge, in der sie gebaut werden.
#[derive(Clone, Debug, PartialEq)]
pub struct CompoundRecipe {
    pub steps: Vec<Step>,
}

/// Ein Schritt der Anleitung.
#[derive(Clone, Debug, PartialEq)]
// Schnittstelle fest vorgegeben (ShapeStep unverpackt); Schritte liegen ohnehin im Vec.
#[allow(clippy::large_enum_variant)]
pub enum Step {
    Shape(ShapeStep),
    Fillet(BlendStep),
    Chamfer(BlendStep),
}

/// Formteil-Schritt: ein Formteil, verknüpft mit dem bisherigen Körper.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeStep {
    pub key: String,
    pub op: StepOp,
    pub shape: Shape,
    pub copies: Copies,
}

/// Wie das Formteil mit dem bisherigen Körper verknüpft wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOp {
    New,
    Join,
    Cut,
    Intersect,
}

/// Formteil: Extrusion oder Drehung eines Profils.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Extrude {
        frame: Frame,
        profile: Profile,
        depth: f64,
        direction: Direction,
        taper_deg: f64,
    },
    Revolve {
        frame: Frame,
        profile: Profile,
        axis: (DVec2, DVec2),
        angle_deg: f64,
    },
}

/// Richtung der Extrusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    OneSide,
    Symmetric,
    Reverse,
}

/// Lagen eines Formteils.
#[derive(Clone, Debug, PartialEq)]
pub enum Copies {
    Once,
    Grid {
        count1: u32,
        count2: u32,
        step1: f64,
        step2: f64,
    },
    At(Vec<DVec3>),
}

/// Art einer Fläche eines Formteils (wird auf Kernrollen abgebildet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceKind {
    Top,
    Bottom,
    Side(u32),
    HoleSide(u32, u32),
    AllSides,
    Any,
}

/// Fläche eines früheren Formteils (und ggf. seiner Kopie).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FacePick {
    pub key: String,
    pub instance: Option<u32>,
    pub face: FaceKind,
}

/// Kante als Schnitt zweier Flächen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgePick {
    pub a: FacePick,
    pub b: FacePick,
}

/// Verrunden oder Fase.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendStep {
    pub key: String,
    pub edges: Vec<EdgePick>,
    pub size: f64,
}

/// Grund eines Fehlers.
#[derive(Clone, Debug, PartialEq)]
pub enum ErrorKind {
    FirstNotNew,
    LaterNew,
    FirstIsBlend,
    BadKey,
    DuplicateKey,
    TooManySteps,
    TooManyCopies,
    TooManyEdgePicks,
    BadTaper(f64),
    BadSize(f64),
    BadDepth(f64),
    BadGrid,
    /// Drehachse nicht endlich oder kürzer als die Toleranz.
    BadAxis,
    Empty,
    NoEdge,
    Splits,
    /// Der Schritt hat den ganzen Körper entfernt (keine Schale mehr).
    Vanished,
    Kernel(String),
    Boolean(String),
    Blend(String),
    TaperTooLarge,
    Cancelled,
}

/// Fehler der Anleitung. `step` zählt ab 1, 0 steht für die ganze Anleitung.
#[derive(Clone, Debug, PartialEq)]
pub struct CompoundError {
    pub step: usize,
    pub key: String,
    pub kind: ErrorKind,
    pub unsupported: bool,
}

impl CompoundError {
    pub(crate) fn new(step: usize, key: &str, kind: ErrorKind) -> Self {
        CompoundError {
            step,
            key: key.to_string(),
            kind,
            unsupported: false,
        }
    }
}

impl CompoundRecipe {
    /// Punkte aller Profile (Linie 2, Bogen 1, Freiformkurve je Kontrollpunkt) für die
    /// Punktegrenze; jedes Formteil zählt einmal, unabhängig von seinen Kopien.
    pub fn point_count(&self) -> usize {
        use planora_kernel::{ProfileLoop, Segment};
        fn lp(l: &ProfileLoop) -> usize {
            l.segments.iter().fold(0usize, |n, s| {
                n.saturating_add(match s {
                    Segment::Line { .. } => 2,
                    Segment::Arc { .. } => 1,
                    Segment::Nurbs { curve } => curve.control_points().len(),
                })
            })
        }
        self.steps.iter().fold(0usize, |n, s| match s {
            Step::Shape(ShapeStep {
                shape: Shape::Extrude { profile, .. } | Shape::Revolve { profile, .. },
                ..
            }) => profile
                .holes
                .iter()
                .fold(n.saturating_add(lp(&profile.outer)), |n, h| {
                    n.saturating_add(lp(h))
                }),
            _ => n,
        })
    }
}
