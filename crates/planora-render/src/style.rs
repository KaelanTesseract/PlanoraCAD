//! Darstellungsstile der Ansicht wie in Fusion (TP 8 Etappe 2, Spec §5.6): Flächen, sichtbare
//! und verdeckte Kanten je Stil. Gezeichnet wird auf der GPU ([`crate::gpu`]); Skizzen, Ebenen,
//! Achsen, Raster und andere CPU-Striche bleiben in jedem Stil, wie sie sind.

use planora_i18n::tr;

/// Strichlänge der gestrichelten verdeckten Kanten in Bildschirmpixeln (Linien bleiben 1 px).
/// Muss zu `HIDDEN_DASH_PX` in `shader.wgsl` passen (Test in `gpu.rs`).
pub const HIDDEN_DASH_PX: f32 = 6.0;
/// Lücke zwischen zwei Strichen der verdeckten Kanten in Bildschirmpixeln.
pub const HIDDEN_GAP_PX: f32 = 4.0;
/// Dämpfung der verdeckten Kanten: Deckkraft, mit der sie über Fläche bzw. Hintergrund liegen.
pub const HIDDEN_ALPHA: f32 = 0.5;

/// Die sechs Darstellungsstile von Fusion; Vorgabe „Schattiert mit nur sichtbaren Kanten“.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VisualStyle {
    /// Schattiert: Flächen ohne Kanten.
    Shaded,
    /// Schattiert mit verdeckten Kanten: verdeckte Kanten gestrichelt und gedämpft.
    ShadedHiddenEdges,
    /// Schattiert mit nur sichtbaren Kanten (wie bisher).
    #[default]
    ShadedVisibleEdges,
    /// Drahtkörper: alle Kanten durchgezogen, keine Flächen.
    Wireframe,
    /// Drahtkörper mit verdeckten Kanten: Flächen verdecken nur (Tiefe), verdeckte gestrichelt.
    WireframeHiddenEdges,
    /// Drahtkörper mit nur sichtbaren Kanten: Flächen verdecken nur (Tiefe).
    WireframeVisibleEdges,
}

/// Wie verdeckte Kanten erscheinen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiddenEdges {
    /// Gar nicht.
    None,
    /// Gestrichelt und gedämpft ([`HIDDEN_DASH_PX`], [`HIDDEN_GAP_PX`], [`HIDDEN_ALPHA`]).
    Dashed,
    /// Durchgezogen wie die sichtbaren (Drahtkörper).
    Solid,
}

impl VisualStyle {
    /// Alle Stile in der Reihenfolge des Fusion-Menüs.
    pub const ALL: [VisualStyle; 6] = [
        VisualStyle::Shaded,
        VisualStyle::ShadedHiddenEdges,
        VisualStyle::ShadedVisibleEdges,
        VisualStyle::Wireframe,
        VisualStyle::WireframeHiddenEdges,
        VisualStyle::WireframeVisibleEdges,
    ];

    /// Name des Stils in der aktuellen Sprache (wie im Menü von Fusion).
    pub fn label(self) -> String {
        match self {
            VisualStyle::Shaded => tr!("style-shaded"),
            VisualStyle::ShadedHiddenEdges => tr!("style-shaded-hidden"),
            VisualStyle::ShadedVisibleEdges => tr!("style-shaded-visible"),
            VisualStyle::Wireframe => tr!("style-wireframe"),
            VisualStyle::WireframeHiddenEdges => tr!("style-wireframe-hidden"),
            VisualStyle::WireframeVisibleEdges => tr!("style-wireframe-visible"),
        }
    }

    /// Werden die Flächen farbig gezeichnet? Sonst schreiben sie nur die Tiefe (Drahtkörper).
    pub fn faces_colored(self) -> bool {
        matches!(
            self,
            VisualStyle::Shaded | VisualStyle::ShadedHiddenEdges | VisualStyle::ShadedVisibleEdges
        )
    }

    /// Werden die sichtbaren Kanten gezeichnet?
    pub fn visible_edges(self) -> bool {
        self != VisualStyle::Shaded
    }

    /// Wie erscheinen die verdeckten Kanten?
    pub fn hidden_edges(self) -> HiddenEdges {
        match self {
            VisualStyle::ShadedHiddenEdges | VisualStyle::WireframeHiddenEdges => {
                HiddenEdges::Dashed
            }
            VisualStyle::Wireframe => HiddenEdges::Solid,
            VisualStyle::Shaded
            | VisualStyle::ShadedVisibleEdges
            | VisualStyle::WireframeVisibleEdges => HiddenEdges::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HiddenEdges, VisualStyle};

    /// Tabelle aus Spec §5.6.
    #[test]
    fn styles_follow_the_spec_table() {
        use HiddenEdges::{Dashed, None, Solid};
        use VisualStyle::*;
        let table = [
            (Shaded, true, false, None),
            (ShadedHiddenEdges, true, true, Dashed),
            (ShadedVisibleEdges, true, true, None),
            (Wireframe, false, true, Solid),
            (WireframeHiddenEdges, false, true, Dashed),
            (WireframeVisibleEdges, false, true, None),
        ];
        assert_eq!(table.map(|t| t.0), VisualStyle::ALL);
        for (style, faces, visible, hidden) in table {
            assert_eq!(style.faces_colored(), faces, "{style:?}");
            assert_eq!(style.visible_edges(), visible, "{style:?}");
            assert_eq!(style.hidden_edges(), hidden, "{style:?}");
        }
    }
}
