//! Von der Skizze zum Körper: Extrusion und Rotation.

use crate::error::SketchError;
use crate::model::{CurveId, CurveKind, Sketch};
use planora_i18n::tr;
use planora_kernel::{Kernel, KernelError, Profile, ProfileLoop, Solid};
use planora_math::{DVec2, Frame};

fn kernel_error(e: impl std::fmt::Display) -> SketchError {
    SketchError::Kernel(e.to_string())
}

/// Extrudiert ein Skizzenprofil um `height` entlang der Skizzennormalen (`frame.z`).
pub fn extrude_profile<K: Kernel>(
    kernel: &K,
    sketch: &Sketch,
    profile: &Profile,
    height: f64,
) -> Result<Solid, SketchError> {
    kernel
        .extrude(profile, sketch.frame(), height)
        .map_err(kernel_error)
}

/// Wie [`extrude_profile`], aber mit Verjüngungswinkel `taper_deg` in Grad (positiv: der
/// Querschnitt wächst entlang der Skizzennormalen). Winkel 0 ist genau `extrude_profile`.
pub fn extrude_profile_tapered<K: Kernel>(
    kernel: &K,
    sketch: &Sketch,
    profile: &Profile,
    height: f64,
    taper_deg: f64,
) -> Result<Solid, SketchError> {
    kernel
        .extrude_tapered(profile, sketch.frame(), height, taper_deg)
        .map_err(kernel_error)
}

/// Dreht ein Skizzenprofil um die Linie `axis` der Skizze (360°).
pub fn revolve_profile<K: Kernel>(
    kernel: &K,
    sketch: &Sketch,
    profile: &Profile,
    axis: CurveId,
) -> Result<Solid, SketchError> {
    let (chain, frame) = sketch.revolve_input(profile, axis)?;
    kernel.revolve(&chain, &frame).map_err(kernel_error)
}

impl Sketch {
    /// Bereitet ein Profil für die Rotation um die Linie `axis` vor: offene Kette in der
    /// (r, z)-Halbebene und das räumliche Achssystem (z = Drehachse, x = Seite des Profils).
    ///
    /// Das Profil darf keine Löcher haben und muss genau ein Linienstück auf der Achse
    /// besitzen; es muss ganz auf einer Seite der Achse liegen.
    pub fn revolve_input(
        &self,
        profile: &Profile,
        axis: CurveId,
    ) -> Result<(ProfileLoop, Frame), SketchError> {
        let tol = self.tolerance().linear;
        if !profile.holes.is_empty() {
            return Err(SketchError::UnsupportedForSolid(tr!("sketch-err-hole")));
        }
        self.check_curve(axis)?;
        let CurveKind::Line { a, b } = self.curves[axis].kind else {
            return Err(SketchError::WrongType(tr!("sketch-err-axis-line")));
        };
        let (pa, pb) = (self.pos(a), self.pos(b));
        revolve_chain(profile, pa, pb, self.frame(), tol)
    }
}

/// Kette in der (r, z)-Halbebene und Achssystem für das Drehen eines Profils um die Strecke
/// `pa`–`pb` der Ebene `frame` (dieselben Regeln wie [`Sketch::revolve_input`]): keine Löcher,
/// Achse länger als `tol`, genau ein Linienstück auf der Achse, Profil ganz auf einer Seite.
/// Die Umrechnung liegt im Kern (`planora_kernel::revolve_chain`); hier nur die Fehler der Skizze.
pub fn revolve_chain(
    profile: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    tol: f64,
) -> Result<(ProfileLoop, Frame), SketchError> {
    planora_kernel::revolve_chain(profile, pa, pb, frame, tol).map_err(|e| match e {
        KernelError::RevolveHole => SketchError::UnsupportedForSolid(tr!("sketch-err-hole")),
        KernelError::RevolveAxisZero => SketchError::Degenerate(tr!("sketch-err-axis-zero")),
        KernelError::RevolveNoAxisEdge => {
            SketchError::Degenerate(tr!("sketch-err-profile-no-axis-edge"))
        }
        KernelError::RevolveBothSides => {
            SketchError::Degenerate(tr!("sketch-err-profile-both-sides"))
        }
        // Text der Freiform-Rechnung unverändert, wie vor dem Umzug in den Kern.
        KernelError::InvalidCurve(m) => SketchError::Kernel(m),
        other => kernel_error(other),
    })
}
