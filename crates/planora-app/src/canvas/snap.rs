//! Fangen auf der Zeichenfläche (Plug-ins Etappe 3). Hier nur die Schalter; das Fangen selbst
//! (Fangpunkte vor Gitter, Fangmarke) kommt mit Task 11.

/// Was die Fläche fängt; je Tab und Arbeitsbereich ([`super::tool::CanvasViewState::snap`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapSettings {
    /// Auf das Gitter.
    pub grid: bool,
    /// Auf die Fangpunkte der Ebenen.
    pub points: bool,
}

impl Default for SnapSettings {
    /// Wie in der Skizze: beides an.
    fn default() -> Self {
        SnapSettings {
            grid: true,
            points: true,
        }
    }
}
