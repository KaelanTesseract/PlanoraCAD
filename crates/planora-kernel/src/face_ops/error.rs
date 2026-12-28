//! Fehler der Flächenbefehle.

use super::offset_fit::OffsetError;
use crate::boolean::BooleanError;
use crate::ids::Id;
use crate::topology::Face;
use planora_i18n::tr;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FaceOpError {
    /// Der Körper hat eine Freiformfläche.
    Freeform(Id<Face>),
    /// „Abgerundet“ an einer Kante, die weder gerade noch ein Kreis ist.
    RoundEdge,
    /// Die Wand lässt keinen Hohlraum.
    TooThick,
    /// Der Körper hat schon einen geschlossenen Hohlraum.
    Cavity,
    /// Von dem Körper bleibt nichts übrig.
    Vanished,
    /// Eine Rundung neben der Fläche hat an der neuen Lage keinen Platz mehr.
    RoundTooBig,
    /// Die Zielfläche schneidet die Nachbarn nicht, oder die Fläche geht glatt in sie über.
    SmoothNeighbour,
    /// Die neue Fläche ragt über die Zielfläche hinaus.
    TargetTooSmall,
    /// Das Trennwerkzeug trifft nicht, oder es berührt nur.
    NoIntersection,
    /// Das Trennwerkzeug endet im Körper, und Verlängern ist aus.
    ToolTooShort,
    /// Silhouette: Der Umriss des Körpers liegt in keiner gemeinsamen Ebene.
    PartingNotPlanar,
    /// Silhouette: „Körper mit Wandung“ an einem Körper ohne geschlossenen Hohlraum.
    NoShell,
    /// Verjüngung: Die Fläche liegt quer zur Zugrichtung.
    AcrossPull,
    /// Verjüngung: weder Ebene noch Zylinder oder Kegel längs der Zugrichtung.
    TaperSurface,
    /// Verjüngung: Die Trennfuge schneidet die Fläche nicht in einer Geraden.
    TaperCut,
    /// „Trennfuge verschieben“: Die Fuge läuft nicht parallel zur Außenkante.
    TaperNotParallel,
    /// Anordnen: Die Flächen bilden weder Tasche noch Zapfen.
    NotPatternable,
    /// Anordnen: Das Werkzeug passt an seiner neuen Lage nicht auf den Körper.
    PasteGap,
    /// Umbau mit Freiform: Eine Kante oder Fläche verschwände, kehrte sich um oder liefe in eine
    /// andere.
    Topology,
    Unsupported(String),
    Boolean(BooleanError),
    Cancelled,
}

impl From<BooleanError> for FaceOpError {
    fn from(e: BooleanError) -> Self {
        match e {
            BooleanError::Cancelled => FaceOpError::Cancelled,
            e => FaceOpError::Boolean(e),
        }
    }
}

impl From<OffsetError> for FaceOpError {
    fn from(e: OffsetError) -> Self {
        match e {
            OffsetError::Cancelled => FaceOpError::Cancelled,
            e => FaceOpError::Unsupported(e.to_string()),
        }
    }
}

impl fmt::Display for FaceOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            FaceOpError::Freeform(_) => tr!("kernel-face-op-freeform"),
            FaceOpError::RoundEdge => tr!("kernel-face-op-round-edge"),
            FaceOpError::TooThick => tr!("kernel-face-op-too-thick"),
            FaceOpError::Cavity => tr!("kernel-face-op-cavity"),
            FaceOpError::Vanished => tr!("kernel-face-op-vanished"),
            FaceOpError::RoundTooBig => tr!("kernel-face-op-round-too-big"),
            FaceOpError::SmoothNeighbour => tr!("kernel-face-op-smooth-neighbour"),
            FaceOpError::TargetTooSmall => tr!("kernel-face-op-target-too-small"),
            FaceOpError::NoIntersection => tr!("kernel-face-op-no-intersection"),
            FaceOpError::ToolTooShort => tr!("kernel-face-op-tool-too-short"),
            FaceOpError::PartingNotPlanar => tr!("kernel-face-op-parting-not-planar"),
            FaceOpError::NoShell => tr!("kernel-face-op-no-shell"),
            FaceOpError::AcrossPull => tr!("kernel-face-op-across-pull"),
            FaceOpError::TaperSurface => tr!("kernel-face-op-taper-surface"),
            FaceOpError::TaperCut => tr!("kernel-face-op-taper-cut"),
            FaceOpError::TaperNotParallel => tr!("kernel-face-op-taper-not-parallel"),
            FaceOpError::NotPatternable => tr!("kernel-face-op-not-patternable"),
            FaceOpError::PasteGap => tr!("kernel-face-op-paste-gap"),
            FaceOpError::Topology => tr!("kernel-face-op-topology"),
            FaceOpError::Unsupported(msg) => msg.clone(),
            FaceOpError::Boolean(e) => e.to_string(),
            FaceOpError::Cancelled => BooleanError::Cancelled.to_string(),
        })
    }
}

impl std::error::Error for FaceOpError {}
