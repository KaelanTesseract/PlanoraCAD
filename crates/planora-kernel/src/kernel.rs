use crate::blend::{BlendError, BlendRequest, Blended};
use crate::boolean::{BoolOp, BooleanError};
use crate::error::KernelError;
use crate::extrude::extrude;
use crate::extrude_taper::extrude_tapered;
use crate::face_ops::{FaceOpError, ShellRequest};
use crate::geometry::{CurveKind, SurfaceKind};
use crate::ids::Id;
use crate::primitives;
use crate::profile::{Profile, ProfileLoop};
use crate::revolve::revolve;
use crate::revolve_sweep::revolve_sweep;
use crate::topology::{Edge, Face, Solid, edge_uses};
use crate::validate::{ValidationError, ValidationReport, validate_with};
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use std::sync::atomic::AtomicBool;

/// Die kleine Schnittstelle, über die Oberfläche und andere Crates mit dem Kernel sprechen.
pub trait Kernel {
    fn make_box(&self, size: DVec3) -> Result<Solid, KernelError>;
    fn make_cylinder(&self, radius: f64, height: f64) -> Result<Solid, KernelError>;
    fn extrude(&self, profile: &Profile, frame: &Frame, height: f64) -> Result<Solid, KernelError>;
    /// Wie `extrude`, aber mit Verjüngungswinkel in Grad (positiv: Querschnitt wächst entlang
    /// `frame.z`, Löcher schrumpfen).
    fn extrude_tapered(
        &self,
        profile: &Profile,
        frame: &Frame,
        height: f64,
        taper_deg: f64,
    ) -> Result<Solid, KernelError>;
    fn make_sphere(&self, radius: f64) -> Result<Solid, KernelError>;
    fn make_cone(&self, radius: f64, height: f64) -> Result<Solid, KernelError>;
    fn revolve(&self, chain: &ProfileLoop, frame: &Frame) -> Result<Solid, KernelError>;
    /// Dreht ein (r, z)-Profil um die z-Achse von `frame` von `start` um `sweep` ∈ (0, TAU]
    /// (siehe [`crate::revolve_sweep::revolve_sweep`]).
    fn revolve_sweep(
        &self,
        profile: &Profile,
        frame: &Frame,
        start: f64,
        sweep: f64,
    ) -> Result<Solid, KernelError>;
    fn transform(&self, solid: &Solid, matrix: &DMat4) -> Result<Solid, KernelError>;
    fn validate(&self, solid: &Solid) -> Result<ValidationReport, ValidationError>;
    fn boolean(&self, a: &Solid, b: &Solid, op: BoolOp) -> Result<Solid, BooleanError>;
    /// Rundet bzw. fast Kanten (Teilprojekt 8); der Eingangskörper bleibt unverändert.
    fn blend(&self, solid: &Solid, request: &BlendRequest) -> Result<Blended, BlendError>;
    /// Schale (Teilprojekt 13): aushöhlen mit gleichmäßiger Wand. Zerfällt der Körper dabei,
    /// kommen mehrere zurück.
    fn shell(
        &self,
        solid: &Solid,
        request: &ShellRequest,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Solid>, FaceOpError>;
    /// Art der Trägerfläche einer Fläche; `None` für eine Id außerhalb des Körpers.
    fn face_kind(&self, solid: &Solid, face: Id<Face>) -> Option<SurfaceKind>;
    /// Art der Trägerkurve einer Kante; `None` für eine Id außerhalb des Körpers.
    fn edge_kind(&self, solid: &Solid, edge: Id<Edge>) -> Option<CurveKind>;
    /// Anzahl der Flächen und Kanten.
    fn counts(&self, solid: &Solid) -> (usize, usize);
}

/// Kernel mit analytischen Flächen (Ebene, Zylinder, Kegel, Kugel, Torus).
#[derive(Clone, Copy, Debug, Default)]
pub struct AnalyticKernel {
    pub tolerance: Tolerance,
}

impl Kernel for AnalyticKernel {
    fn make_box(&self, size: DVec3) -> Result<Solid, KernelError> {
        primitives::make_box(size, &self.tolerance)
    }

    fn make_cylinder(&self, radius: f64, height: f64) -> Result<Solid, KernelError> {
        primitives::make_cylinder(radius, height, &self.tolerance)
    }

    fn extrude(&self, profile: &Profile, frame: &Frame, height: f64) -> Result<Solid, KernelError> {
        extrude(profile, frame, height, &self.tolerance)
    }

    fn extrude_tapered(
        &self,
        profile: &Profile,
        frame: &Frame,
        height: f64,
        taper_deg: f64,
    ) -> Result<Solid, KernelError> {
        extrude_tapered(profile, frame, height, taper_deg, &self.tolerance)
    }

    fn make_sphere(&self, radius: f64) -> Result<Solid, KernelError> {
        primitives::make_sphere(radius, &self.tolerance)
    }

    fn make_cone(&self, radius: f64, height: f64) -> Result<Solid, KernelError> {
        primitives::make_cone(radius, height, &self.tolerance)
    }

    fn revolve(&self, chain: &ProfileLoop, frame: &Frame) -> Result<Solid, KernelError> {
        revolve(chain, frame, &self.tolerance)
    }

    fn revolve_sweep(
        &self,
        profile: &Profile,
        frame: &Frame,
        start: f64,
        sweep: f64,
    ) -> Result<Solid, KernelError> {
        revolve_sweep(profile, frame, start, sweep, &self.tolerance)
    }

    fn transform(&self, solid: &Solid, matrix: &DMat4) -> Result<Solid, KernelError> {
        solid.transformed(matrix)
    }

    fn validate(&self, solid: &Solid) -> Result<ValidationReport, ValidationError> {
        validate_with(solid, &self.tolerance)
    }

    fn boolean(&self, a: &Solid, b: &Solid, op: BoolOp) -> Result<Solid, BooleanError> {
        crate::boolean::boolean(a, b, op, &self.tolerance)
    }

    fn blend(&self, solid: &Solid, request: &BlendRequest) -> Result<Blended, BlendError> {
        crate::blend::blend(solid, request, &self.tolerance)
    }

    fn shell(
        &self,
        solid: &Solid,
        request: &ShellRequest,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Solid>, FaceOpError> {
        crate::face_ops::shell::shell(solid, request, &self.tolerance, cancel)
    }

    fn face_kind(&self, solid: &Solid, face: Id<Face>) -> Option<SurfaceKind> {
        solid.faces.get(face).map(|f| f.surface.kind())
    }

    fn edge_kind(&self, solid: &Solid, edge: Id<Edge>) -> Option<CurveKind> {
        solid.edges.get(edge).map(|e| e.curve.kind())
    }

    fn counts(&self, solid: &Solid) -> (usize, usize) {
        // Eine Naht (eine Kante, die eine gekrümmte Fläche zweimal durchläuft, etwa beim vollen
        // Zylinder) ist wie in Fusion keine Kante.
        let seams = edge_uses(solid)
            .iter()
            .filter(|u| {
                matches!(u[..], [a, b] if a.0 == b.0) && solid.faces[u[0].0].patch.is_some()
            })
            .count();
        (solid.faces.len(), solid.edges.len() - seams)
    }
}
