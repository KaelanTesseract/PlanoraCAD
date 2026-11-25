//! Ziehen der Auswahl auf der Zeichenfläche (Plug-ins Etappe 3). Hier nur der Zustand; das
//! Verhalten (Beginn, Fangen des Versatzes, Zeichnen, `drag-finished`) kommt mit Task 11.

/// Ein laufendes Ziehen in Weltmaß (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    /// Die gezogenen Elemente.
    pub ids: Vec<u64>,
    /// Der Druckpunkt.
    pub start: [f64; 2],
    /// Der Versatz seit dem Druck.
    pub offset: [f64; 2],
    /// Der Punkt der gezogenen Elemente, der fängt.
    pub anchor: [f64; 2],
}
