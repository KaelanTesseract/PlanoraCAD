//! Bauanleitung („Rezept“) für Plug-in-Körper und der Bau des Körpers daraus.
//!
//! Das Rezept ist die Programmseite des Vertrags `planora:plugin@0.6.0` (ohne WIT-Abhängigkeit):
//! Profil und Ebene mit Dicke, Drehen, STEP-Form oder Netz, jeweils mit starrer Lage. Dieselbe
//! Funktion ([`build_recipe`]) prüft beim Schreiben (Herkunft 0) und baut beim Rechnen.

use crate::MeshId;
use crate::compute::{check_extent, check_mesh_extent};
use crate::step_bodies::{StepShape, StepShapeId};
use planora_exchange::{ExchangeMesh, MeshTransform, Progress};
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Segment, Solid};
use planora_math::{DMat3, DMat4, DQuat, DVec2, DVec3, Frame};
use planora_sketch::SketchError;
use planora_sketch::solid::revolve_chain;
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::sync::Arc;

/// Größe von `params` in Bytes (höchstens 1 MiB).
pub const MAX_PARAMS_BYTES: usize = 1 << 20;
/// Zeichen im Namen eines Plug-in-Körpers (Unicode-Zeichen).
pub const MAX_NAME_CHARS: usize = 200;
/// Zeichen im Ordnernamen.
pub const MAX_FOLDER_CHARS: usize = 200;
/// Zeichen der Bemerkung.
pub const MAX_NOTE_CHARS: usize = 1000;
/// Höchstens so viele Körper-Änderungen (Einfügen, Ersetzen, Entfernen) je Schritt.
pub const MAX_BODY_OPS: usize = 1000;
/// Höchstens so viele Punkte je Profil bzw. je Antwort von `model.profiles` (Linie 2, Bogen 1,
/// Polylinie je Punkt, Freiformkurve je Kontrollpunkt); die einzige Quelle dieser Grenze.
pub const MAX_PROFILE_POINTS: usize = 1_000_000;

/// Abweichung (Länge und Skalarprodukte) bei der Prüfung der starren Lage.
const POSE_EPS: f64 = 1e-6;
/// Ab dieser Abweichung vom Vollkreis gilt ein Drehwinkel als Teildrehung (Grad).
const FULL_TURN_EPS_DEG: f64 = 1e-9;

/// Richtung der Dicke beim Extrudieren.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrudeDirection {
    OneSide,
    Symmetric,
    Reverse,
}

/// Gespeicherte Bauanleitung (Lage starr: nur Drehung und Verschiebung).
#[derive(Clone, Debug, PartialEq)]
pub enum PluginRecipe {
    Extrude {
        frame: Frame,
        profile: Profile,
        depth: f64,
        direction: ExtrudeDirection,
    },
    Revolve {
        frame: Frame,
        profile: Profile,
        axis: (DVec2, DVec2),
        angle_deg: f64,
    },
    Step {
        shape: StepShapeId,
        rotation: DQuat,
        offset: DVec3,
    },
    Mesh {
        mesh: MeshId,
        rotation: DQuat,
        offset: DVec3,
    },
}

/// Je Wert: hat der Nutzer ihn nach dem `insert` selbst gesetzt (Festlegung 4)?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserSet {
    pub name: bool,
    pub color: bool,
    pub folder: bool,
}

/// Was ein Plug-in-Körper im Dokument speichert (ohne Namen: der steht am Feature).
#[derive(Clone, Debug, PartialEq)]
pub struct PluginBody {
    /// Plug-in-Kennung des Besitzers.
    pub owner: String,
    /// Name des Plug-ins beim letzten Schreiben (für den Hinweis, wenn es fehlt).
    pub owner_name: String,
    pub recipe: PluginRecipe,
    /// RGBA.
    pub color: Option<u32>,
    pub folder: Option<String>,
    pub note: Option<String>,
    pub user_set: UserSet,
    pub params: Arc<[u8]>,
}

/// Rohfassung beim Schreiben: STEP und Netz noch nicht in den Tabellen.
#[derive(Clone, Debug)]
pub enum NewRecipe {
    Extrude {
        frame: Frame,
        profile: Profile,
        depth: f64,
        direction: ExtrudeDirection,
    },
    Revolve {
        frame: Frame,
        profile: Profile,
        axis: (DVec2, DVec2),
        angle_deg: f64,
    },
    Step {
        shape: Arc<StepShape>,
        rotation: DQuat,
        offset: DVec3,
    },
    Mesh {
        mesh: Arc<ExchangeMesh>,
        rotation: DQuat,
        offset: DVec3,
    },
}

/// Warum ein Rezept abgelehnt wird: `Unsupported` (der Kern kann es noch nicht, Vertrag
/// `unsupported`) oder `Invalid` (die Angaben taugen nicht, Vertrag `invalid-recipe`).
#[derive(Debug, PartialEq)]
pub enum RecipeError {
    Unsupported(String),
    Invalid(String),
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecipeError::Unsupported(m) | RecipeError::Invalid(m) => f.write_str(m),
        }
    }
}

fn invalid(m: String) -> RecipeError {
    RecipeError::Invalid(m)
}

/// Starre Lage aus einer 3×4-Matrix (Zeilen: drei Zeilen aus 3×3-Drehanteil und Verschiebung);
/// Fehler `Invalid` bei Maßstab, Spiegelung, Scherung oder nicht endlichen Zahlen.
pub fn rigid_pose(rows: [[f64; 4]; 3]) -> Result<(DQuat, DVec3), RecipeError> {
    if !rows.iter().flatten().all(|v| v.is_finite()) {
        return Err(invalid(tr!("feature-plugin-body-pose-nan")));
    }
    let col = |j: usize| DVec3::new(rows[0][j], rows[1][j], rows[2][j]);
    let (x, y, z) = (col(0), col(1), col(2));
    let unit = |v: DVec3| (v.length() - 1.0).abs() <= POSE_EPS;
    if !(unit(x) && unit(y) && unit(z)) {
        return Err(invalid(tr!("feature-plugin-body-pose-scale")));
    }
    if x.dot(y).abs() > POSE_EPS || x.dot(z).abs() > POSE_EPS || y.dot(z).abs() > POSE_EPS {
        return Err(invalid(tr!("feature-plugin-body-pose-shear")));
    }
    if x.cross(y).dot(z) < 0.0 {
        return Err(invalid(tr!("feature-plugin-body-pose-mirror")));
    }
    let q = DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize();
    Ok((q, DVec3::new(rows[0][3], rows[1][3], rows[2][3])))
}

/// Ein Drehanteil muss eine Einheitsdrehung und die Verschiebung endlich sein.
fn check_pose(rotation: DQuat, offset: DVec3) -> Result<(), RecipeError> {
    let ok =
        rotation.is_finite() && offset.is_finite() && (rotation.length() - 1.0).abs() <= POSE_EPS;
    if ok {
        Ok(())
    } else {
        Err(invalid(tr!("feature-plugin-body-pose-nan")))
    }
}

/// Punkte eines Profils nach [`MAX_PROFILE_POINTS`].
pub fn profile_points(profile: &Profile) -> usize {
    std::iter::once(&profile.outer)
        .chain(&profile.holes)
        .flat_map(|l| &l.segments)
        .map(|s| match s {
            Segment::Line { .. } => 2,
            Segment::Arc { .. } => 1,
            Segment::Nurbs { curve } => curve.control_points().len(),
        })
        .fold(0usize, usize::saturating_add)
}

/// Prüft Ebene, Profil und Schließung der Kontur (gemeinsam für Extrudieren und Drehen).
fn check_profile(
    kernel: &AnalyticKernel,
    frame: &Frame,
    profile: &Profile,
) -> Result<(), RecipeError> {
    let tol = &kernel.tolerance;
    if !frame.is_orthonormal(tol.linear.max(POSE_EPS)) {
        return Err(invalid(tr!("feature-plugin-body-frame")));
    }
    if profile_points(profile) > MAX_PROFILE_POINTS {
        return Err(invalid(tr!(
            "feature-plugin-body-profile-points",
            max = MAX_PROFILE_POINTS.to_string()
        )));
    }
    let all_closed = std::iter::once(&profile.outer)
        .chain(&profile.holes)
        .all(|l| !l.segments.is_empty() && l.is_closed(tol));
    if all_closed {
        Ok(())
    } else {
        Err(invalid(tr!("feature-plugin-body-open")))
    }
}

/// Baut den Körper (Herkunft `origin` an allen Flächen); dieselbe Funktion prüft beim Schreiben
/// (`origin = 0`) und baut beim Rechnen. Netz: `Ok(None)` nach der Ausdehnungsprüfung.
pub fn build_recipe(
    kernel: &AnalyticKernel,
    recipe: &NewRecipe,
    origin: u64,
) -> Result<Option<Solid>, RecipeError> {
    let solid = match recipe {
        NewRecipe::Extrude {
            frame,
            profile,
            depth,
            direction,
        } => build_extrude(kernel, frame, profile, *depth, *direction)?,
        NewRecipe::Revolve {
            frame,
            profile,
            axis,
            angle_deg,
        } => build_revolve(kernel, frame, profile, *axis, *angle_deg)?,
        NewRecipe::Step {
            shape,
            rotation,
            offset,
        } => {
            check_pose(*rotation, *offset)?;
            let base = shape.solid().map_err(|m| invalid(m.to_string()))?;
            let m = DMat4::from_rotation_translation(*rotation, *offset);
            kernel
                .transform(base, &m)
                .map_err(|e| invalid(e.to_string()))?
        }
        NewRecipe::Mesh {
            mesh,
            rotation,
            offset,
        } => {
            check_pose(*rotation, *offset)?;
            mesh.validate().map_err(|e| invalid(e.to_string()))?;
            let t = MeshTransform {
                offset: *offset,
                rotation: *rotation,
                scale: 1.0,
            };
            check_mesh_extent(mesh, &t).map_err(|e| invalid(e.to_string()))?;
            return Ok(None);
        }
    };
    check_extent(&solid).map_err(|e| invalid(e.to_string()))?;
    kernel
        .validate(&solid)
        .map_err(|e| invalid(e.to_string()))?;
    let mut solid = solid;
    solid.assign_origin(origin);
    Ok(Some(solid))
}

fn build_extrude(
    kernel: &AnalyticKernel,
    frame: &Frame,
    profile: &Profile,
    depth: f64,
    direction: ExtrudeDirection,
) -> Result<Solid, RecipeError> {
    if !(depth.is_finite() && depth > kernel.tolerance.linear) {
        return Err(invalid(tr!(
            "feature-plugin-body-depth",
            depth = depth.to_string()
        )));
    }
    check_profile(kernel, frame, profile)?;
    let mut f = *frame;
    match direction {
        ExtrudeDirection::OneSide => {}
        ExtrudeDirection::Symmetric => f.origin -= frame.z * (depth / 2.0),
        ExtrudeDirection::Reverse => f.origin -= frame.z * depth,
    }
    kernel
        .extrude(profile, &f, depth)
        .map_err(|e| invalid(e.to_string()))
}

fn build_revolve(
    kernel: &AnalyticKernel,
    frame: &Frame,
    profile: &Profile,
    axis: (DVec2, DVec2),
    angle_deg: f64,
) -> Result<Solid, RecipeError> {
    if !(angle_deg.is_finite() && angle_deg > 0.0 && angle_deg <= 360.0) {
        return Err(invalid(tr!(
            "feature-plugin-body-angle",
            angle = angle_deg.to_string()
        )));
    }
    let tol = kernel.tolerance.linear;
    if !(axis.0.is_finite() && axis.1.is_finite()) || axis.0.distance(axis.1) <= tol {
        return Err(invalid(tr!("feature-plugin-body-axis")));
    }
    check_profile(kernel, frame, profile)?;
    // Was der Kern noch nicht kann, lehnt das Rezept mit klarer Meldung ab (Festlegung 1).
    if !profile.holes.is_empty() {
        return Err(RecipeError::Unsupported(tr!("sketch-err-hole")));
    }
    if 360.0 - angle_deg > FULL_TURN_EPS_DEG {
        return Err(RecipeError::Unsupported(tr!(
            "feature-plugin-body-angle-partial"
        )));
    }
    let (chain, axis_frame): (ProfileLoop, Frame) =
        revolve_chain(profile, axis.0, axis.1, frame, tol).map_err(|e| match e {
            SketchError::Kernel(_) | SketchError::WrongType(_) => invalid(e.to_string()),
            other => RecipeError::Unsupported(other.to_string()),
        })?;
    kernel
        .revolve(&chain, &axis_frame)
        .map_err(|e| RecipeError::Unsupported(e.to_string()))
}

/// STEP-Bytes eines Plug-ins in eine Form (genau ein Körper, sonst `Invalid`).
pub fn step_shape_from_bytes(bytes: &[u8]) -> Result<Arc<StepShape>, RecipeError> {
    let file = StepFile::parse(bytes.to_vec(), &ReadLimits::DEFAULT, &Progress::new())
        .map_err(|e| invalid(e.to_string()))?;
    let import = import_bodies(&file, &ImportOptions::default(), &Progress::new())
        .map_err(|e| invalid(e.to_string()))?;
    let [body] = import.bodies.as_slice() else {
        return Err(invalid(tr!(
            "feature-plugin-body-step-count",
            count = import.bodies.len().to_string()
        )));
    };
    let normal = body.outcome.as_ref().map_err(|m| invalid(m.clone()))?;
    let shape = StepShape::with_solid(normal.text.clone(), body.tolerance_mm, normal.solid.clone());
    Ok(Arc::new(if body.tolerance_known {
        shape
    } else {
        shape.accuracy_unknown()
    }))
}

/// Prüft Name, Ordner, Bemerkung und `params` (Grenzen oben); `params` ist die Byte-Zahl.
pub fn check_props(
    name: &str,
    folder: Option<&str>,
    note: Option<&str>,
    params: usize,
) -> Result<(), RecipeError> {
    let too_long = |what: String, max: usize| {
        invalid(tr!(
            "feature-plugin-body-too-long",
            what = what,
            max = max.to_string()
        ))
    };
    if name.trim().is_empty() {
        return Err(invalid(tr!("feature-plugin-body-name-empty")));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(too_long(
            tr!("feature-plugin-body-what-name"),
            MAX_NAME_CHARS,
        ));
    }
    if folder.is_some_and(|f| f.chars().count() > MAX_FOLDER_CHARS) {
        return Err(too_long(
            tr!("feature-plugin-body-what-folder"),
            MAX_FOLDER_CHARS,
        ));
    }
    if note.is_some_and(|n| n.chars().count() > MAX_NOTE_CHARS) {
        return Err(too_long(
            tr!("feature-plugin-body-what-note"),
            MAX_NOTE_CHARS,
        ));
    }
    if params > MAX_PARAMS_BYTES {
        return Err(invalid(tr!(
            "feature-plugin-body-params-big",
            max = MAX_PARAMS_BYTES.to_string()
        )));
    }
    Ok(())
}
