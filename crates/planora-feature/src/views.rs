//! Ansichts-Zustand des Dokuments (TP 8 E2). Vorerst nur die Kameraart je Fenster.

/// Kameraart eines Ansichtsfensters (wie in Fusion unter „Ansicht → Kamera“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraMode {
    /// Orthografisch: Parallelprojektion.
    Orthographic,
    /// Perspektivisch (Vorgabe).
    #[default]
    Perspective,
    /// Perspektivisch, aber parallel, solange der Würfel genau auf eine Fläche zeigt.
    PerspectiveOrthoFaces,
}
