//! Winkelgriffe am Fenster „Drehen“ (TP 5b, Spec §7): ein Pfeil am Bogenende je Seite für den
//! Drehwinkel. In diesem Stand nur die Datentypen, die das Fenster
//! ([`RevolveForm::grip`](crate::revolve_dialog::RevolveForm::grip)) meldet; Zeichnen, Zug und
//! Rasten folgen mit den Griffen (Task 9).

use planora_math::DVec3;

/// Lage der Winkelgriffe: Achse, Nullrichtung des Winkels, Radius des Bogens und die Winkel der
/// Seiten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevolveGripSpec {
    /// Ein Punkt der Drehachse im Raum.
    pub axis_origin: DVec3,
    /// Einheitsvektor der Drehachse.
    pub axis_dir: DVec3,
    /// Einheitsvektor senkrecht zur Achse in der Profilebene: die Richtung des Winkels 0.
    pub zero_dir: DVec3,
    /// Radius, in dem der Griff am Bogen sitzt.
    pub radius: f64,
    /// Winkel der Seite 1 in Grad (mit Vorzeichen).
    pub angle1: f64,
    /// Winkel der Seite 2 bei „Zwei Seiten“ in Grad.
    pub angle2: Option<f64>,
}

/// Welcher Winkel gezogen wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolveGripMove {
    Angle1,
    Angle2,
}
