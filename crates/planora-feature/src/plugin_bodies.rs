//! Bauanleitung („Rezept“) für Plug-in-Körper und der Bau des Körpers daraus.
//!
//! Das Rezept ist die Programmseite des Vertrags `planora:plugin@1.0.0` (ohne WIT-Abhängigkeit):
//! Profil und Ebene mit Dicke, Drehen, STEP-Form oder Netz, jeweils mit starrer Lage. Dieselbe
//! Funktion ([`build_recipe`]) prüft beim Schreiben (Herkunft 0) und baut beim Rechnen.

use crate::MeshId;
use crate::compute::{check_extent, check_mesh_extent};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::plugin_codes as codes;
use crate::step_bodies::{
    StepShape, StepShapeId, step_text_megabytes, step_text_sum, step_text_sum_limit,
};
use planora_compound::{CompoundError, CompoundRecipe, Copies, ErrorKind, Shape, Step};
use planora_exchange::{ExchangeMesh, MeshTransform, Progress};
use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, Kernel, KernelError, Profile, ProfileLoop, Segment, Solid, revolve_about_line,
};
use planora_math::{DMat3, DMat4, DQuat, DVec2, DVec3, Frame};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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
/// Byte-Budget eines Schritts für Körperdaten (Ruling 21): Summe aus `params`, Netz, Profilpunkten
/// (8 Bytes je Koordinate) und STEP-Text aller `insert` und `replace`; mehr lehnt der Plug-in-Host
/// vor dem Kopieren mit `step-too-large` ab.
pub const MAX_STEP_BODY_BYTES: usize = 256 << 20;
/// Höchstens so viele Punkte je Profil bzw. je Antwort von `model.profiles` (Linie 2, Bogen 1,
/// Polylinie je Punkt, Freiformkurve je Kontrollpunkt); die einzige Quelle dieser Grenze.
pub const MAX_PROFILE_POINTS: usize = 1_000_000;

/// Summengrenze der Netzbytes (12 Bytes je Punkt, 4 je Index) aller Plug-in-Körper eines
/// Dokuments (1 GiB, wie `MAX_IMAGES_TOTAL_BYTES` der Bilder). `insert` und `replace` lehnen mit
/// `step-too-large` ab, wenn die Summe über die Grenze wüchse; ein Dokument, das schon darüber
/// liegt (etwa aus einer Datei), lädt weiter, nur Wachsen ist verboten.
pub const MAX_DOCUMENT_PLUGIN_MESH_BYTES: usize = 1 << 30;

thread_local! {
    static MESH_SUM_LIMIT: Cell<usize> = const { Cell::new(MAX_DOCUMENT_PLUGIN_MESH_BYTES) };
    static RECIPE_BUILDS: Cell<u64> = const { Cell::new(0) };
    /// Bei der Prüfung gebaute Körper, die die Neuberechnung desselben Schritts übernimmt
    /// (Schlüssel: Feature-Kennung und Feature-Version); gilt nur während
    /// [`Document::apply_plugin_bodies`].
    static PROBES: RefCell<HashMap<(u64, u64), Arc<Solid>>> = RefCell::new(HashMap::new());
}

/// Die geltende Summengrenze der Plug-in-Netze: [`MAX_DOCUMENT_PLUGIN_MESH_BYTES`], außer ein
/// Test hat sie in diesem Thread herabgesetzt.
#[doc(hidden)]
pub fn document_mesh_limit() -> usize {
    MESH_SUM_LIMIT.with(Cell::get)
}

/// Setzt die Summengrenze im aufrufenden Thread, bis der Wächter fällt (nur für Tests, damit die
/// Grenze ohne Hunderte MiB Netz prüfbar ist).
#[doc(hidden)]
#[must_use]
pub fn limit_document_mesh_for_tests(limit: usize) -> DocumentMeshLimitGuard {
    DocumentMeshLimitGuard {
        previous: MESH_SUM_LIMIT.with(|c| c.replace(limit)),
    }
}

/// Stellt beim Fallen die vorige Summengrenze wieder her.
#[doc(hidden)]
pub struct DocumentMeshLimitGuard {
    previous: usize,
}

impl Drop for DocumentMeshLimitGuard {
    fn drop(&mut self) {
        MESH_SUM_LIMIT.with(|c| c.set(self.previous));
    }
}

/// Wie oft [`build_recipe`] in diesem Thread gebaut hat (für Prüfungen: Eine Bauanleitung soll je
/// Schritt einmal gebaut werden, nicht bei Prüfung, Probe und Neuberechnung je einmal).
#[doc(hidden)]
pub fn recipe_builds() -> u64 {
    RECIPE_BUILDS.with(Cell::get)
}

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
    /// Verbund-Körper aus mehreren Schritten (Schnittstelle 1.1).
    Compound(CompoundRecipe),
}

/// Je Wert: hat der Nutzer ihn nach dem `insert` selbst gesetzt (Festlegung 4)?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserSet {
    pub name: bool,
    pub color: bool,
    pub folder: bool,
    pub note: bool,
}

/// Lage, die der Nutzer einem Plug-in-Netzkörper gegeben hat (Ruling 20): gilt statt der Lage
/// der Bauanleitung, Darstellung wie beim Netz-Körper (Maßstab bleibt 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UserPose {
    pub offset: DVec3,
    pub rotation: DQuat,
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
    /// Vom Nutzer verschoben (nur bei [`PluginRecipe::Mesh`]); `replace` lässt sie stehen.
    pub user_pose: Option<UserPose>,
}

impl PluginBody {
    /// Wirksame Lage eines Netzkörpers (Nutzerlage vor der Lage der Bauanleitung); `None` für
    /// alle anderen Bauanleitungen.
    pub fn mesh_pose(&self) -> Option<UserPose> {
        match &self.recipe {
            PluginRecipe::Mesh {
                rotation, offset, ..
            } => Some(self.user_pose.unwrap_or(UserPose {
                offset: *offset,
                rotation: *rotation,
            })),
            _ => None,
        }
    }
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
    /// Verbund-Körper aus mehreren Schritten (Schnittstelle 1.1).
    Compound(CompoundRecipe),
}

/// Warum ein Rezept abgelehnt wird: `Unsupported` (der Kern kann es noch nicht, Vertrag
/// `unsupported`) oder `Invalid` (die Angaben taugen nicht, Vertrag `invalid-recipe`).
#[derive(Debug, PartialEq)]
pub enum RecipeError {
    Unsupported(String),
    Invalid(String),
    /// Der Bau wurde über die Abbruchmarke beendet (Vertrag `cancelled`).
    Cancelled(String),
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecipeError::Unsupported(m) | RecipeError::Invalid(m) | RecipeError::Cancelled(m) => {
                f.write_str(m)
            }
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

/// Liegt die Zahl im erlaubten Bereich (höchstens das Doppelte von `MAX_COORD_MM`)?
fn in_range(x: f64) -> bool {
    x.abs() <= crate::compute::MAX_COORD_MM * 2.0
}

fn v2_in_range(v: DVec2) -> bool {
    in_range(v.x) && in_range(v.y)
}

fn v3_in_range(v: DVec3) -> bool {
    in_range(v.x) && in_range(v.y) && in_range(v.z)
}

fn frame_in_range(f: &Frame) -> bool {
    v3_in_range(f.origin) && v3_in_range(f.x) && v3_in_range(f.y) && v3_in_range(f.z)
}

fn loop_in_range(l: &ProfileLoop) -> bool {
    v2_in_range(l.start)
        && l.segments.iter().all(|s| match s {
            Segment::Line { to } => v2_in_range(*to),
            Segment::Arc { center, sweep } => v2_in_range(*center) && in_range(*sweep),
            Segment::Nurbs { .. } => true,
        })
}

fn profile_in_range(p: &Profile) -> bool {
    loop_in_range(&p.outer) && p.holes.iter().all(loop_in_range)
}

/// Alle Zahlen der Anleitung liegen höchstens beim Doppelten von `MAX_COORD_MM` (dieselbe
/// Grenze, die das Lesen der Datei anlegt); sonst ließe sich der Körper speichern, aber nicht
/// wieder öffnen. Beim Verbund nennt der Fehler den ersten Schritt außerhalb des Bereichs.
fn check_recipe_range(recipe: &NewRecipe) -> Result<(), RecipeError> {
    let good = match recipe {
        NewRecipe::Extrude {
            frame,
            profile,
            depth,
            ..
        } => frame_in_range(frame) && profile_in_range(profile) && in_range(*depth),
        NewRecipe::Revolve {
            frame,
            profile,
            axis,
            angle_deg,
        } => {
            frame_in_range(frame)
                && profile_in_range(profile)
                && v2_in_range(axis.0)
                && v2_in_range(axis.1)
                && in_range(*angle_deg)
        }
        NewRecipe::Step { offset, .. } | NewRecipe::Mesh { offset, .. } => v3_in_range(*offset),
        NewRecipe::Compound(r) => return check_compound_range(r),
    };
    if good {
        Ok(())
    } else {
        Err(invalid(tr!("feature-plugin-body-range")))
    }
}

/// Bereichsprüfung eines Verbunds; der Fehler nennt den ersten Schritt außerhalb des Bereichs.
fn check_compound_range(r: &CompoundRecipe) -> Result<(), RecipeError> {
    match r.steps.iter().position(|s| !step_in_range(s)) {
        None => Ok(()),
        Some(i) => Err(invalid(step_text(
            i + 1,
            step_key(&r.steps[i]),
            tr!("feature-plugin-body-range"),
        ))),
    }
}

/// Bereichsprüfung eines Verbund-Schritts: Ebene, Profil, Maße, Achse, Kopien und Größe.
fn step_in_range(step: &Step) -> bool {
    match step {
        Step::Shape(s) => {
            let shape = match &s.shape {
                Shape::Extrude {
                    frame,
                    profile,
                    depth,
                    taper_deg,
                    ..
                } => {
                    frame_in_range(frame)
                        && profile_in_range(profile)
                        && in_range(*depth)
                        && in_range(*taper_deg)
                }
                Shape::Revolve {
                    frame,
                    profile,
                    axis,
                    angle_deg,
                } => {
                    frame_in_range(frame)
                        && profile_in_range(profile)
                        && v2_in_range(axis.0)
                        && v2_in_range(axis.1)
                        && in_range(*angle_deg)
                }
            };
            let copies = match &s.copies {
                Copies::Once => true,
                Copies::Grid { step1, step2, .. } => in_range(*step1) && in_range(*step2),
                Copies::At(list) => list.iter().all(|p| v3_in_range(*p)),
            };
            shape && copies
        }
        Step::Fillet(b) | Step::Chamfer(b) => in_range(b.size),
    }
}

/// Schlüssel eines Verbund-Schritts.
fn step_key(step: &Step) -> &str {
    match step {
        Step::Shape(s) => &s.key,
        Step::Fillet(b) | Step::Chamfer(b) => &b.key,
    }
}

/// „Schritt n (key): Grund“; `n == 0` steht für die ganze Anleitung und bleibt ohne Vorsatz.
fn step_text(step: usize, key: &str, reason: String) -> String {
    if step == 0 {
        reason
    } else {
        tr!(
            "feature-plugin-compound-step",
            step = step,
            key = key,
            reason = reason
        )
    }
}

/// Grund eines Verbund-Fehlers in der aktuellen Sprache.
fn compound_reason(kind: &ErrorKind) -> String {
    use planora_compound::{MAX_COPIES, MAX_EDGE_PICKS, MAX_KEY_CHARS, MAX_STEPS, MAX_TAPER_DEG};
    match kind {
        ErrorKind::FirstNotNew => tr!("feature-plugin-compound-first-not-new"),
        ErrorKind::LaterNew => tr!("feature-plugin-compound-later-new"),
        ErrorKind::FirstIsBlend => tr!("feature-plugin-compound-first-is-blend"),
        ErrorKind::BadKey => tr!("feature-plugin-compound-bad-key", max = MAX_KEY_CHARS),
        ErrorKind::DuplicateKey => tr!("feature-plugin-compound-duplicate-key"),
        ErrorKind::TooManySteps => tr!("feature-plugin-compound-too-many-steps", max = MAX_STEPS),
        ErrorKind::TooManyCopies => {
            tr!("feature-plugin-compound-too-many-copies", max = MAX_COPIES)
        }
        ErrorKind::TooManyEdgePicks => {
            tr!(
                "feature-plugin-compound-too-many-edge-picks",
                max = MAX_EDGE_PICKS
            )
        }
        ErrorKind::BadTaper(a) => tr!(
            "feature-plugin-compound-bad-taper",
            angle = a.to_string(),
            max = MAX_TAPER_DEG.to_string()
        ),
        ErrorKind::BadSize(v) => tr!("feature-plugin-compound-bad-size", size = v.to_string()),
        ErrorKind::BadDepth(v) => {
            tr!("feature-plugin-compound-bad-depth", depth = v.to_string())
        }
        ErrorKind::BadGrid => tr!("feature-plugin-compound-bad-grid"),
        ErrorKind::BadAxis => tr!("feature-plugin-compound-bad-axis"),
        ErrorKind::Empty => tr!("feature-plugin-compound-empty"),
        ErrorKind::NoEdge => tr!("feature-plugin-compound-no-edge"),
        ErrorKind::Splits => tr!("feature-plugin-compound-splits"),
        ErrorKind::Vanished => tr!("feature-plugin-compound-vanished"),
        ErrorKind::Kernel(m) => tr!("feature-plugin-compound-kernel", reason = m),
        ErrorKind::Boolean(m) => tr!("feature-plugin-compound-boolean", reason = m),
        ErrorKind::Blend(m) => tr!("feature-plugin-compound-blend", reason = m),
        ErrorKind::TaperTooLarge => tr!("feature-plugin-compound-taper-too-large"),
        ErrorKind::Cancelled => tr!("feature-plugin-compound-cancelled"),
    }
}

/// Fehler des Verbund-Baus als Ablehnung: „Schritt n (key): Grund“ mit der Einstufung, die
/// `planora-compound` mitgibt (`unsupported` oder `invalid-recipe`); ein Abbruch ist `cancelled`.
fn compound_error(e: CompoundError) -> RecipeError {
    let text = step_text(e.step, &e.key, compound_reason(&e.kind));
    if e.kind == ErrorKind::Cancelled {
        RecipeError::Cancelled(text)
    } else if e.unsupported {
        RecipeError::Unsupported(text)
    } else {
        RecipeError::Invalid(text)
    }
}

/// Grenzen des Programms vor dem Bau eines Verbunds, wie bei den einfachen Anleitungen:
/// Aufbau, Punktegrenze über alle Schritte und geschlossene Konturen je Formteil.
fn check_compound(kernel: &AnalyticKernel, r: &CompoundRecipe) -> Result<(), RecipeError> {
    planora_compound::check_structure(r).map_err(compound_error)?;
    if r.point_count() > MAX_PROFILE_POINTS {
        return Err(invalid(tr!(
            "feature-plugin-body-profile-points",
            max = MAX_PROFILE_POINTS.to_string()
        )));
    }
    let tol = &kernel.tolerance;
    for (i, step) in r.steps.iter().enumerate() {
        let Step::Shape(s) = step else { continue };
        let (Shape::Extrude { profile, .. } | Shape::Revolve { profile, .. }) = &s.shape;
        let closed = std::iter::once(&profile.outer)
            .chain(&profile.holes)
            .all(|l| !l.segments.is_empty() && l.is_closed(tol));
        if !closed {
            return Err(invalid(step_text(
                i + 1,
                &s.key,
                tr!("feature-plugin-body-open"),
            )));
        }
    }
    Ok(())
}

/// Die Grenzen, die [`build_recipe`] vor dem Bau eines Verbunds prüft (Zahlenbereich, Aufbau,
/// Punkte über alle Schritte, geschlossene Konturen), ohne zu bauen. Das Lesen einer Datei
/// nutzt sie, damit eine manipulierte Anleitung nicht erst den Kern erreicht.
pub fn check_compound_recipe(r: &CompoundRecipe) -> Result<(), RecipeError> {
    check_compound_range(r)?;
    check_compound(&AnalyticKernel::default(), r)
}

/// Baut den Körper (Herkunft `origin` an allen Flächen); dieselbe Funktion prüft beim Schreiben
/// (`origin = 0`) und baut beim Rechnen. Netz: `Ok(None)` nach der Ausdehnungsprüfung.
/// `cancel` beendet den Bau eines Verbunds zwischen den Schritten und in den Booleschen Schritten
/// mit [`RecipeError::Cancelled`] (Verrunden und Fase laufen zu Ende); wer keine Marke hat,
/// übergibt `None`. Die einfachen Anleitungen sind kurz und prüfen die Marke nicht.
pub fn build_recipe(
    kernel: &AnalyticKernel,
    recipe: &NewRecipe,
    origin: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Solid>, RecipeError> {
    build_recipe_observed(kernel, recipe, origin, cancel, &mut || {})
}

/// Wie [`build_recipe`]; `step_done` läuft nach jedem fertigen Schritt eines Verbunds.
fn build_recipe_observed(
    kernel: &AnalyticKernel,
    recipe: &NewRecipe,
    origin: u64,
    cancel: Option<&AtomicBool>,
    step_done: &mut dyn FnMut(),
) -> Result<Option<Solid>, RecipeError> {
    RECIPE_BUILDS.with(|c| c.set(c.get() + 1));
    check_recipe_range(recipe)?;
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
        NewRecipe::Compound(r) => {
            check_compound(kernel, r)?;
            // Dieselbe Volumenprobe wie beim Verrunden im Verlauf (`check_blend_volume`).
            planora_compound::build_observed(
                kernel,
                r,
                cancel,
                Some(&planora_compound::blend_volume_check),
                step_done,
            )
            .map_err(compound_error)?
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
    // Teilwinkel (Anfang 0°), Löcher und Profile ohne Achskante gehen; was der Kern ablehnt, ist
    // eine Grenze des Programms, eine nicht umrechenbare Freiformkurve ungültig.
    let sweep = if 360.0 - angle_deg <= FULL_TURN_EPS_DEG {
        std::f64::consts::TAU
    } else {
        angle_deg.to_radians()
    };
    revolve_about_line(
        profile,
        axis.0,
        axis.1,
        frame,
        0.0,
        sweep,
        &kernel.tolerance,
    )
    .map_err(|e| match e {
        KernelError::InvalidCurve(_) => invalid(e.to_string()),
        other => RecipeError::Unsupported(other.to_string()),
    })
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

/// Der Körper, den ein Plug-in anlegt oder ersetzt (Schreibfassung).
#[derive(Clone, Debug)]
pub struct NewPluginBody {
    pub recipe: NewRecipe,
    pub color: Option<u32>,
    pub folder: Option<String>,
    pub note: Option<String>,
    pub params: Arc<[u8]>,
    /// Ergebnis der Probe, wenn der Schreiber die Anleitung schon gebaut hat ([`probe_recipe`],
    /// [`NewPluginBody::probed`]): Prüfung und Neuberechnung bauen sie dann nicht noch einmal.
    /// Wer `recipe` danach ändert, setzt sie auf `None`.
    pub probe: Option<Probe>,
}

/// Der bei der Probe (Herkunft 0) gebaute Körper einer Anleitung; `None` beim Netz (es gibt
/// keinen exakten Körper). Nur [`probe_recipe`] stellt eine her.
#[derive(Clone, Debug)]
pub struct Probe(Option<Arc<Solid>>);

/// Baut die Anleitung zur Probe (Herkunft 0) und hält das Ergebnis für [`NewPluginBody::probed`].
/// `cancel` wie bei [`build_recipe`].
pub fn probe_recipe(recipe: &NewRecipe, cancel: Option<&AtomicBool>) -> Result<Probe, RecipeError> {
    build_recipe(&AnalyticKernel::default(), recipe, 0, cancel).map(|s| Probe(s.map(Arc::new)))
}

impl NewPluginBody {
    /// Hängt die Probe an, die [`probe_recipe`] für genau diese Anleitung geliefert hat.
    #[must_use]
    pub fn probed(mut self, probe: Probe) -> Self {
        self.probe = Some(probe);
        self
    }
}

/// Netzbytes einer Anleitung (12 je Punkt, 4 je Index); 0 für alle anderen Arten.
fn recipe_mesh_bytes(recipe: &NewRecipe) -> usize {
    match recipe {
        NewRecipe::Mesh { mesh, .. } => mesh_bytes(mesh),
        _ => 0,
    }
}

/// Bytes eines Netzes für die Summengrenze: 12 je Punkt, 4 je Index.
pub fn mesh_bytes(mesh: &ExchangeMesh) -> usize {
    mesh.positions
        .len()
        .saturating_mul(12)
        .saturating_add(mesh.indices.len().saturating_mul(4))
}

/// Netzbytes je Plug-in-Körper mit Netz ([`Document::plugin_mesh_table`]).
pub type MeshTable = BTreeMap<FeatureId, usize>;

/// Wirkung der Änderungen `ops` auf die Netzbytes: ein `insert` oder `replace` setzt den Wert
/// des Körpers (ohne Netz entfällt er), ein `remove` löscht ihn.
pub fn apply_mesh_effects<'a>(
    table: &mut MeshTable,
    ops: impl IntoIterator<Item = &'a PluginBodyOp>,
) {
    for op in ops {
        match op {
            PluginBodyOp::Insert { id, body, .. } | PluginBodyOp::Replace { id, body, .. } => {
                match recipe_mesh_bytes(&body.recipe) {
                    0 => table.remove(id),
                    n => table.insert(*id, n),
                };
            }
            PluginBodyOp::Remove { id } => {
                table.remove(id);
            }
        }
    }
}

/// Summengrenze der Plug-in-Netze ([`document_mesh_limit`]): `table` ist der Stand vor den
/// Änderungen `ops`. Abgelehnt wird nur, was die Summe über die Grenze brächte und sie dabei
/// wachsen ließe; ein Dokument, das schon darüber liegt, darf kleiner werden (Ersetzen mit
/// kleinerem Netz, Entfernen) und bleibt sonst, wie es ist. Der Fehler beginnt mit
/// `step-too-large: `.
pub fn check_mesh_total<'a>(
    table: &MeshTable,
    ops: impl IntoIterator<Item = &'a PluginBodyOp>,
) -> Result<(), String> {
    let total = |t: &MeshTable| t.values().fold(0usize, |a, b| a.saturating_add(*b));
    let before = total(table);
    let mut after_table = table.clone();
    apply_mesh_effects(&mut after_table, ops);
    let after = total(&after_table);
    let limit = document_mesh_limit();
    if after > limit && after > before {
        return Err(format!(
            "{}: {}",
            codes::STEP_TOO_LARGE,
            tr!(
                "feature-plugin-mesh-total",
                size = crate::expr::display_number(&step_text_megabytes(after)),
                limit = crate::expr::display_number(&step_text_megabytes(limit))
            )
        ));
    }
    Ok(())
}

/// Merkt den bei der Prüfung gebauten Körper für die Neuberechnung des Features `id` in
/// der Version `version`.
fn put_probe(id: FeatureId, version: u64, solid: Arc<Solid>) {
    PROBES.with(|p| p.borrow_mut().insert((id.0, version), solid));
}

/// Der bei der Prüfung gebaute Körper des Features `id` in der Version `version`, mit der
/// Herkunft `id` an allen Flächen (wie nach [`build_recipe`] mit dieser Herkunft); nur einmal
/// abholbar und nur innerhalb von [`Document::apply_plugin_bodies`].
pub(crate) fn take_probe(id: FeatureId, version: u64) -> Option<Solid> {
    let shared = PROBES.with(|p| p.borrow_mut().remove(&(id.0, version)))?;
    let mut solid = Arc::try_unwrap(shared).unwrap_or_else(|a| (*a).clone());
    solid.assign_origin(id.0);
    Some(solid)
}

/// Liegt für das Feature `id` in der Version `version` ein Körper der Probe bereit?
pub(crate) fn has_probe(id: FeatureId, version: u64) -> bool {
    PROBES.with(|p| p.borrow().contains_key(&(id.0, version)))
}

/// Ein Verbund-Körper, den das Neuberechnen bauen müsste, solange das Dokument das Bauen
/// zurückstellt ([`Document::set_defer_compound_builds`]): die Aufgabe eines Vorbaus im
/// Hintergrund.
#[derive(Clone, Debug, PartialEq)]
pub struct CompoundBuild {
    pub id: FeatureId,
    pub recipe: CompoundRecipe,
}

/// Zustand der zurückgestellten Verbund-Bauten eines Dokuments.
#[derive(Clone, Debug, Default)]
pub(crate) struct CompoundBuilds {
    /// Stellt das Neuberechnen den Bau von Verbund-Körpern zurück?
    pub(crate) defer: bool,
    /// Die Features, deren Bau das letzte Neuberechnen zurückgestellt hat.
    pub(crate) pending: Vec<FeatureId>,
    /// Fertige Körper (Herkunft der Feature-Kennung) oder Fehlertexte, mit der Anleitung, aus
    /// der sie stammen; gelten nur für genau diese Anleitung.
    pub(crate) prebuilt: HashMap<FeatureId, (CompoundRecipe, Result<Arc<Solid>, String>)>,
    /// Features, deren Bau abgebrochen wurde: Status „Berechnung abgebrochen“ beim nächsten
    /// Neuberechnen.
    pub(crate) cancelled: std::collections::HashSet<FeatureId>,
}

impl CompoundBuilds {
    /// Der vorgebaute Körper bzw. Fehler für das Feature `id` mit der Anleitung `recipe`.
    pub(crate) fn prebuilt(
        &self,
        id: FeatureId,
        recipe: &CompoundRecipe,
    ) -> Option<&Result<Arc<Solid>, String>> {
        self.prebuilt
            .get(&id)
            .filter(|(r, _)| r == recipe)
            .map(|(_, s)| s)
    }
}

/// Ergebnis eines Vorbaus ([`prebuild_compounds`]) für [`Document::finish_compound_builds`]:
/// je Feature der Körper (Herkunft der Feature-Kennung) oder der Fehlertext, dazu die
/// abgebrochenen Features.
#[derive(Clone, Debug, Default)]
pub struct PrebuiltBodies {
    pub(crate) built: Vec<(FeatureId, CompoundRecipe, Result<Arc<Solid>, String>)>,
    pub(crate) cancelled: Vec<FeatureId>,
}

impl PrebuiltBodies {
    /// Alle `builds` gelten als abgebrochen (Status „Berechnung abgebrochen“).
    pub fn cancelled(builds: &[CompoundBuild]) -> PrebuiltBodies {
        PrebuiltBodies {
            built: Vec::new(),
            cancelled: builds.iter().map(|b| b.id).collect(),
        }
    }

    /// Die abgebrochenen Features.
    pub fn cancelled_ids(&self) -> &[FeatureId] {
        &self.cancelled
    }
}

/// Baut die Verbund-Körper `builds` (im Hintergrund-Thread des Programms): `cancel` beendet den
/// laufenden Bau in einem Booleschen Schritt oder zwischen den Schritten, alle übrigen gelten
/// dann ebenfalls als abgebrochen; `step_done` läuft nach jedem fertigen Schritt.
pub fn prebuild_compounds(
    builds: Vec<CompoundBuild>,
    cancel: &AtomicBool,
    step_done: &mut dyn FnMut(),
) -> PrebuiltBodies {
    let kernel = AnalyticKernel::default();
    let mut out = PrebuiltBodies::default();
    for b in builds {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            out.cancelled.push(b.id);
            continue;
        }
        let recipe = NewRecipe::Compound(b.recipe);
        let built = build_recipe_observed(&kernel, &recipe, b.id.0, Some(cancel), step_done);
        let NewRecipe::Compound(r) = recipe else {
            unreachable!("oben gebaut")
        };
        match built {
            Ok(solid) => {
                let solid = solid
                    .map(Arc::new)
                    .ok_or_else(|| FeatureError::ImplausibleResult.to_string());
                out.built.push((b.id, r, solid));
            }
            Err(RecipeError::Cancelled(_)) => out.cancelled.push(b.id),
            Err(e) => out.built.push((b.id, r, Err(e.to_string()))),
        }
    }
    out
}

/// Räumt die gemerkten Körper am Ende eines Schritts (auch bei Fehlern) weg.
struct ProbeScope;

impl Drop for ProbeScope {
    fn drop(&mut self) {
        PROBES.with(|p| p.borrow_mut().clear());
    }
}

/// Eine Änderung eines Schritts ([`Document::apply_plugin_bodies`]).
#[derive(Clone, Debug)]
pub enum PluginBodyOp {
    /// `id` muss die nächste freie Feature-Kennung sein (vorher reserviert, siehe Task 6).
    Insert {
        id: FeatureId,
        name: String,
        body: NewPluginBody,
    },
    Replace {
        id: FeatureId,
        name: String,
        body: NewPluginBody,
    },
    Remove {
        id: FeatureId,
    },
}

/// Zähler eines Dokuments vor einem Schritt ([`Document::apply_plugin_bodies`]).
#[derive(Clone, Copy)]
struct PluginCounters {
    edits: u64,
    drawing_edits: u64,
    next_id: u64,
    next_mesh: u64,
    next_step_shape: u64,
    next_drawing: u64,
    marker: usize,
}

/// Feste Fehlerkennungen des Vertrags (ohne Text).
fn refuse(key: &str) -> FeatureError {
    FeatureError::PluginBody(key.to_string())
}

/// Wie [`refuse`], mit Text nach „: “.
fn refuse_with(key: &str, text: impl std::fmt::Display) -> FeatureError {
    FeatureError::PluginBody(format!("{key}: {text}"))
}

fn recipe_refusal(e: RecipeError) -> FeatureError {
    match e {
        RecipeError::Unsupported(m) => refuse_with(codes::UNSUPPORTED, m),
        RecipeError::Invalid(m) => refuse_with(codes::INVALID_RECIPE, m),
        RecipeError::Cancelled(m) => refuse_with(codes::CANCELLED, m),
    }
}

/// Die STEP-Form einer Anleitung (`None` für andere Arten).
pub fn recipe_shape(recipe: &NewRecipe) -> Option<Arc<StepShape>> {
    match recipe {
        NewRecipe::Step { shape, .. } => Some(Arc::clone(shape)),
        _ => None,
    }
}

/// Summengrenze der STEP-Texte ([`step_text_sum_limit`]): die Formen der Tabelle `known` und die
/// neuen `new`; eine neue Form, die es schon gibt (gleicher Text und gleiche Genauigkeit), zählt
/// nicht noch einmal. Dieselbe Prüfung wie beim Anlegen ([`Document::apply_plugin_bodies`]).
pub fn check_step_total(
    known: &[Arc<StepShape>],
    new: &[Arc<StepShape>],
) -> Result<(), RecipeError> {
    let mut pending: Vec<&Arc<StepShape>> = Vec::new();
    for shape in new {
        let seen = known.iter().any(|s| same_shape(s, shape))
            || pending.iter().any(|s| same_shape(s, shape));
        if !seen {
            pending.push(shape);
        }
    }
    let total = step_text_sum(known.iter().chain(pending));
    let limit = step_text_sum_limit();
    if total > limit {
        return Err(invalid(tr!(
            "feature-step-total-size",
            size = crate::expr::display_number(&step_text_megabytes(total)),
            limit = crate::expr::display_number(&step_text_megabytes(limit))
        )));
    }
    Ok(())
}

/// Nimmt die Formen `new` in `known` auf, jede höchstens einmal (eine schon bekannte Form zählt
/// wie in [`check_step_total`] nicht noch einmal).
pub fn merge_step_shapes(known: &mut Vec<Arc<StepShape>>, new: Vec<Arc<StepShape>>) {
    for shape in new {
        if !known.iter().any(|s| same_shape(s, &shape)) {
            known.push(shape);
        }
    }
}

/// Dieselbe Form (Text und Genauigkeit)? Dann teilen sich die Körper eine Kennung der Tabelle.
fn same_shape(a: &StepShape, b: &StepShape) -> bool {
    a.text() == b.text()
        && a.tolerance_known() == b.tolerance_known()
        && a.tolerance_mm().to_bits() == b.tolerance_mm().to_bits()
}

impl Document {
    /// Der Plug-in-Körper `id` (auch unterdrückt oder fehlerhaft); `None` für andere Arten.
    pub fn plugin_body(&self, id: FeatureId) -> Option<&PluginBody> {
        match &self.feature(id)?.kind {
            FeatureKind::PluginBody(b) => Some(b),
            _ => None,
        }
    }

    /// Netzbytes je Plug-in-Körper mit Netz (Grundlage von [`check_mesh_total`]); auch
    /// unterdrückte und fehlerhafte Körper zählen, denn ihr Netz steht in der Datei.
    pub fn plugin_mesh_table(&self) -> MeshTable {
        self.features
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::PluginBody(b) => match &b.recipe {
                    PluginRecipe::Mesh { mesh, .. } => {
                        Some((f.id, mesh_bytes(self.meshes.get(mesh)?)))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Die Plug-in-Körper (Kennung, Besitzer) in Listenordnung.
    pub fn plugin_bodies(&self) -> Vec<(FeatureId, &PluginBody)> {
        self.features
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::PluginBody(b) => Some((f.id, &**b)),
                _ => None,
            })
            .collect()
    }

    /// Das Feature, das den Körper `body` angelegt hat: folgt Verschieben/Verrunden (`body`) und
    /// Boolesch (`target`) rückwärts (Festlegung 2), bei einer Extrusion oder Drehung mit
    /// Operation dem Beteiligten des Platzes; ein abgetrenntes Stück ist ein neuer Körper, sein
    /// Anleger ist die Extrusion selbst (Spec TP 5c §6).
    pub fn body_creator(&self, body: BodyRef) -> FeatureId {
        let mut current = body;
        // Verweise zeigen nur nach vorn; die Begrenzung schützt trotzdem vor einer Schleife.
        for _ in 0..=self.features.len() {
            let kind = self.feature(current.feature).map(|f| &f.kind);
            if let Some(body) = kind.and_then(|k| k.carried_body(current.index)) {
                current = body;
                continue;
            }
            match kind {
                Some(FeatureKind::Boolean { target, .. }) => current = *target,
                Some(
                    FeatureKind::Extrude { .. }
                    | FeatureKind::Revolve { .. }
                    | FeatureKind::Hole(_)
                    | FeatureKind::Shell(_)
                    | FeatureKind::OffsetFaces(_)
                    | FeatureKind::Thread(_)
                    | FeatureKind::MoveFaces(_)
                    | FeatureKind::ReplaceFaces(_)
                    | FeatureKind::Taper(_)
                    | FeatureKind::Combine(_)
                    | FeatureKind::Pattern(_)
                    | FeatureKind::Mirror(_)
                    | FeatureKind::SplitBody(_)
                    | FeatureKind::SplitFace(_)
                    | FeatureKind::SilhouetteSplit(_),
                ) => {
                    match self.owner_of(current) {
                        Some(crate::combine::Owner::Participant(p)) => current = p,
                        // Abgetrenntes Stück oder „Neuer Körper“: Anleger ist das Feature selbst.
                        Some(crate::combine::Owner::Piece(_)) | None => break,
                    }
                }
                _ => break,
            }
        }
        current.feature
    }

    /// Die sichtbaren Körper, die `creator` angelegt hat (leer, wenn verrechnet oder gelöscht).
    pub fn bodies_of_creator(&self, creator: FeatureId) -> Vec<BodyRef> {
        self.visible_at(self.features.len())
            .into_iter()
            .filter(|r| self.body_creator(*r) == creator)
            .collect()
    }

    /// Setzt Farbe, Ordner und Bemerkung eines Plug-in-Körpers (der Nutzer ändert sie im
    /// Browser). Ändert sich Farbe oder Ordner, gilt der Wert danach als vom Nutzer gesetzt und
    /// ein späteres `Replace` übernimmt ihn nicht mehr. Rechnet nichts neu; ohne Änderung bleibt
    /// alles unverändert.
    pub fn set_plugin_body_look(
        &mut self,
        id: FeatureId,
        color: Option<u32>,
        folder: Option<String>,
        note: Option<String>,
    ) -> Result<(), FeatureError> {
        let idx = self.index_of(id).ok_or(FeatureError::UnknownFeature)?;
        let name = self.features[idx].name.clone();
        let FeatureKind::PluginBody(b) = &mut self.features[idx].kind else {
            return Err(FeatureError::UnknownFeature);
        };
        // Dieselben Grenzen wie beim Anlegen; bei einer Ablehnung ändert sich nichts.
        check_props(&name, folder.as_deref(), note.as_deref(), b.params.len())
            .map_err(|e| FeatureError::InvalidInput(e.to_string()))?;
        let mut changed = false;
        if b.color != color {
            b.color = color;
            // „Vorgabe“ (`None`) heißt: wieder der Wert des Plug-ins, das nächste `replace` bringt
            // dessen Farbe zurück; nur eine gewählte Farbe gilt als vom Nutzer gesetzt.
            b.user_set.color = color.is_some();
            changed = true;
        }
        if b.folder != folder {
            b.folder = folder;
            b.user_set.folder = true;
            changed = true;
        }
        if b.note != note {
            b.note = note;
            b.user_set.note = true;
            changed = true;
        }
        if changed {
            self.edits += 1;
        }
        Ok(())
    }

    /// Prüft, dass `id` ein Plug-in-Körper von `owner` ist, der noch als eigener Körper besteht
    /// (nicht in einen anderen Körper verrechnet).
    fn owned_plugin_body(&self, id: FeatureId, owner: &str) -> Result<&PluginBody, FeatureError> {
        let f = self
            .feature(id)
            .ok_or_else(|| refuse(codes::UNKNOWN_BODY))?;
        let FeatureKind::PluginBody(b) = &f.kind else {
            return Err(refuse(codes::UNKNOWN_BODY));
        };
        if b.owner != owner {
            return Err(refuse(codes::NOT_OWNER));
        }
        if !self.plugin_body_stands(id) {
            return Err(refuse(codes::UNKNOWN_BODY));
        }
        Ok(b)
    }

    /// Besteht der Plug-in-Körper `id` noch als eigener Körper (nicht in einen anderen Körper
    /// verrechnet)? Ein Netz-Körper hat keinen Kernel-Körper; ein fehlerhafter, unterdrückter oder
    /// zurückgerollter Körper gehört dem Plug-in weiter, es darf ihn reparieren (Ruling 11).
    /// `false` für fehlende Features und andere Arten.
    pub fn plugin_body_stands(&self, id: FeatureId) -> bool {
        let Some(f) = self.feature(id) else {
            return false;
        };
        let FeatureKind::PluginBody(b) = &f.kind else {
            return false;
        };
        let has_solid = !matches!(b.recipe, PluginRecipe::Mesh { .. });
        !(has_solid && f.status == FeatureStatus::Ok && self.bodies_of_creator(id).is_empty())
    }

    /// Prüft Namen, Ordner, Bemerkung, Werte und baut das Rezept zur Probe (Herkunft 0), wenn der
    /// Schreiber das nicht schon getan hat; liefert den Körper der Probe (`None` beim Netz).
    fn check_new_body(
        &self,
        name: &str,
        body: &NewPluginBody,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Arc<Solid>>, FeatureError> {
        if body.params.len() > MAX_PARAMS_BYTES {
            return Err(refuse(codes::PARAMS_TOO_LARGE));
        }
        check_props(
            name,
            body.folder.as_deref(),
            body.note.as_deref(),
            body.params.len(),
        )
        .map_err(recipe_refusal)?;
        match &body.probe {
            Some(Probe(solid)) => Ok(solid.clone()),
            None => Ok(build_recipe(&self.kernel, &body.recipe, 0, cancel)
                .map_err(recipe_refusal)?
                .map(Arc::new)),
        }
    }

    /// Trägt die Form oder das Netz des Rezepts in die Tabellen ein (gleiche STEP-Formen teilen
    /// sich eine Kennung) und liefert das gespeicherte Rezept.
    fn store_recipe(&mut self, recipe: NewRecipe) -> Result<PluginRecipe, FeatureError> {
        Ok(match recipe {
            NewRecipe::Extrude {
                frame,
                profile,
                depth,
                direction,
            } => PluginRecipe::Extrude {
                frame,
                profile,
                depth,
                direction,
            },
            NewRecipe::Revolve {
                frame,
                profile,
                axis,
                angle_deg,
            } => PluginRecipe::Revolve {
                frame,
                profile,
                axis,
                angle_deg,
            },
            NewRecipe::Step {
                shape,
                rotation,
                offset,
            } => {
                let known = self
                    .step_shapes
                    .iter()
                    .find(|(_, s)| same_shape(s, &shape))
                    .map(|(id, _)| *id);
                let id = match known {
                    Some(id) => id,
                    None => {
                        let id = StepShapeId(self.next_step_shape);
                        self.next_step_shape =
                            self.next_step_shape.checked_add(1).ok_or_else(|| {
                                FeatureError::InvalidInput(tr!("feature-step-ids-used"))
                            })?;
                        self.step_shapes.insert(id, shape);
                        id
                    }
                };
                PluginRecipe::Step {
                    shape: id,
                    rotation,
                    offset,
                }
            }
            NewRecipe::Mesh {
                mesh,
                rotation,
                offset,
            } => PluginRecipe::Mesh {
                mesh: self.add_mesh(mesh)?,
                rotation,
                offset,
            },
            NewRecipe::Compound(r) => PluginRecipe::Compound(r),
        })
    }

    /// Stellt das Neuberechnen den Bau von Verbund-Körpern zurück? Dann endet jedes Neuberechnen
    /// vor dem ersten Verbund, der gebaut werden müsste (ohne Körper der Probe, ohne Vorbau);
    /// er und alle Features dahinter bleiben ungerechnet ([`FeatureStatus::NotComputed`]), bis
    /// das Programm sie im Hintergrund gebaut hat ([`Document::pending_compound_builds`],
    /// [`prebuild_compounds`], [`Document::finish_compound_builds`]). So friert die Oberfläche
    /// bei einem langen Bau nicht ein. Gehört nicht zum Zustand; Rückgängig übernimmt es.
    pub fn set_defer_compound_builds(&mut self, defer: bool) {
        self.compound_builds.defer = defer;
    }

    /// Siehe [`Document::set_defer_compound_builds`].
    pub fn defers_compound_builds(&self) -> bool {
        self.compound_builds.defer
    }

    /// Die Verbund-Körper, deren Bau das letzte Neuberechnen zurückgestellt hat (leer: alles
    /// gerechnet).
    pub fn pending_compound_builds(&self) -> Vec<CompoundBuild> {
        self.compound_builds
            .pending
            .iter()
            .filter_map(|id| {
                let FeatureKind::PluginBody(b) = &self.feature(*id)?.kind else {
                    return None;
                };
                let PluginRecipe::Compound(r) = &b.recipe else {
                    return None;
                };
                Some(CompoundBuild {
                    id: *id,
                    recipe: r.clone(),
                })
            })
            .collect()
    }

    /// Übernimmt einen Vorbau und rechnet neu: Gebaute Körper gelten für ihre Anleitung,
    /// abgebrochene Features bekommen den Status „Berechnung abgebrochen“ (nicht als
    /// Fehlschlag gemerkt: ein späteres Neuberechnen baut sie wieder).
    pub fn finish_compound_builds(&mut self, p: PrebuiltBodies) -> crate::RecomputeReport {
        for (id, recipe, solid) in p.built {
            self.compound_builds.prebuilt.insert(id, (recipe, solid));
        }
        self.compound_builds.cancelled.extend(p.cancelled);
        self.recompute()
    }

    /// Muss das Feature an `idx` einen Verbund bauen (keine Probe, kein Vorbau, kein Abbruch)?
    pub(crate) fn needs_compound_build(&self, idx: usize) -> bool {
        let f = &self.features[idx];
        let FeatureKind::PluginBody(b) = &f.kind else {
            return false;
        };
        let PluginRecipe::Compound(r) = &b.recipe else {
            return false;
        };
        !has_probe(f.id, f.version)
            && self.compound_builds.prebuilt(f.id, r).is_none()
            && !self.compound_builds.cancelled.contains(&f.id)
    }

    /// Die fertigen Verbund-Körper dieses Dokuments für einen Neubau aus einem Bild
    /// ([`Document::restore`]), mit dem Schalter zum Zurückstellen. Dazu zählt auch ein Verbund
    /// hinter einem wartenden Bau: Sein Status ist dann „ungerechnet“, sein Ergebnis aber noch
    /// das seiner aktuellen Anleitung (Task 13, I3). Ebenso ein noch nicht übernommener Vorbau.
    pub(crate) fn carried_compounds(&self) -> CompoundBuilds {
        let mut out = CompoundBuilds {
            defer: self.compound_builds.defer,
            prebuilt: self.compound_builds.prebuilt.clone(),
            ..Default::default()
        };
        for (idx, f) in self.features.iter().enumerate() {
            let (FeatureKind::PluginBody(b), Some(res)) = (&f.kind, &f.result) else {
                continue;
            };
            let current = f.status == FeatureStatus::Ok
                || (f.status == FeatureStatus::NotComputed && res.key == self.cache_key(idx, &[]));
            if !current {
                continue;
            }
            if let (PluginRecipe::Compound(r), [body]) = (&b.recipe, res.bodies.as_slice()) {
                out.prebuilt
                    .insert(f.id, (r.clone(), Ok(Arc::new(body.clone()))));
            }
        }
        out
    }

    /// Wendet alle Änderungen eines Schritts an (alles oder nichts, wie `add_step_bodies`):
    /// STEP-Formen mit gleichem Text und gleicher Genauigkeit teilen sich eine Kennung der
    /// Formtabelle, Netze kommen in die Netztabelle; `Replace` übernimmt Name, Farbe und Ordner
    /// nur, wo `user_set` falsch ist; `Remove` lehnt mit `in-use` ab, wenn andere Features davon
    /// abhängen. Fehlertexte beginnen mit den festen Kennungen (`unknown-body`, `not-owner`,
    /// `document-changed`, `in-use`).
    ///
    /// Alles wird zuerst geprüft (Besitzer, Werte, Rezept zur Probe); erst danach ändert sich das
    /// Dokument. Wird dabei ein angelegter oder ersetzter Körper nicht berechnet, nimmt der
    /// Aufruf alles zurück.
    pub fn apply_plugin_bodies(
        &mut self,
        owner: &str,
        owner_name: &str,
        ops: Vec<PluginBodyOp>,
    ) -> Result<(), FeatureError> {
        self.apply_plugin_bodies_cancellable(owner, owner_name, ops, None)
    }

    /// Wie [`Document::apply_plugin_bodies`], mit Abbruchmarke für das Bauen (Probe und
    /// Neuberechnung). Ein Abbruch ist ein Abbruch des ganzen Befehls: Das Dokument bleibt, wie es
    /// war, und der Fehler trägt die Kennung `cancelled`.
    pub fn apply_plugin_bodies_cancellable(
        &mut self,
        owner: &str,
        owner_name: &str,
        ops: Vec<PluginBodyOp>,
        cancel: Option<&AtomicBool>,
    ) -> Result<(), FeatureError> {
        if ops.is_empty() {
            return Ok(());
        }
        if ops.len() > MAX_BODY_OPS {
            return Err(refuse(codes::TOO_MANY_BODIES));
        }
        let probes = self.check_plugin_ops(owner, &ops, cancel)?;
        let backup = (self.snapshot(), self.counters());
        // Die Probekörper gelten nur für diesen Schritt; das Dokument rechnet erst nach allen
        // Änderungen einmal neu (nicht nach jedem `insert`).
        let _scope = ProbeScope;
        self.defer_recompute = true;
        let ran = self.run_plugin_ops(owner, owner_name, ops, probes);
        self.defer_recompute = false;
        let touched = match ran {
            Ok(touched) => touched,
            Err(e) => return Err(self.undo_plugin_ops(backup, e)),
        };
        let report = self.recompute_cancellable(cancel);
        if !report.cancelled.is_empty() {
            let e = refuse_with(codes::CANCELLED, FeatureError::Cancelled);
            return Err(self.undo_plugin_ops(backup, e));
        }
        let refused = touched.iter().find_map(|id| {
            let f = self.feature(*id)?;
            match &f.status {
                FeatureStatus::Error(m) | FeatureStatus::Skipped(m) => {
                    Some(refuse_with(codes::INVALID_RECIPE, m))
                }
                _ => None,
            }
        });
        if let Some(e) = refused {
            return Err(self.undo_plugin_ops(backup, e));
        }
        Ok(())
    }

    /// Zähler, die eine Rücknahme wiederherstellen muss (wie `add_step_bodies`).
    fn counters(&self) -> PluginCounters {
        PluginCounters {
            edits: self.edits,
            drawing_edits: self.drawing_edits,
            next_id: self.next_id,
            next_mesh: self.next_mesh,
            next_step_shape: self.next_step_shape,
            next_drawing: self.next_drawing,
            marker: self.marker,
        }
    }

    /// Nimmt einen Schritt zurück und liefert `refusal`; schlägt das Zurückholen selbst fehl,
    /// dessen Fehler. `restore` zählt Änderungen und Kennungen weiter; hier kommen sie auf den
    /// alten Stand zurück, damit ein abgelehnter Schritt nichts hinterlässt.
    fn undo_plugin_ops(
        &mut self,
        (image, counters): (crate::Snapshot, PluginCounters),
        refusal: FeatureError,
    ) -> FeatureError {
        if let Err(e) = self.restore(image) {
            return e;
        }
        self.edits = counters.edits;
        self.drawing_edits = counters.drawing_edits;
        self.next_id = counters.next_id;
        self.next_mesh = counters.next_mesh;
        self.next_step_shape = counters.next_step_shape;
        self.next_drawing = counters.next_drawing;
        self.marker = counters.marker;
        self.hidden_by_group.clear();
        refusal
    }

    /// Prüfung ohne Änderung (erster Teil von [`Document::apply_plugin_bodies`]); liefert je
    /// Änderung den Körper der Probe (für `insert` und `replace` ohne Netz), den die
    /// Neuberechnung übernimmt.
    fn check_plugin_ops(
        &self,
        owner: &str,
        ops: &[PluginBodyOp],
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Option<Arc<Solid>>>, FeatureError> {
        let mut probes: Vec<Option<Arc<Solid>>> = Vec::with_capacity(ops.len());
        let mut next = self.next_id;
        let mut removed: Vec<FeatureId> = Vec::new();
        // In diesem Schritt eingefügt: gehört `owner`, das Plug-in darf es im selben Schritt
        // ersetzen oder entfernen (es gibt noch keine Nutzer).
        let mut inserted: Vec<FeatureId> = Vec::new();
        let mut new_shapes: Vec<Arc<StepShape>> = Vec::new();
        for op in ops {
            match op {
                PluginBodyOp::Insert { id, name, body } => {
                    if id.0 != next {
                        return Err(refuse(codes::DOCUMENT_CHANGED));
                    }
                    next = next.saturating_add(1);
                    inserted.push(*id);
                    probes.push(self.check_new_body(name, body, cancel)?);
                    new_shapes.extend(recipe_shape(&body.recipe));
                }
                PluginBodyOp::Replace { id, name, body } => {
                    if removed.contains(id) {
                        return Err(refuse(codes::UNKNOWN_BODY));
                    }
                    if !inserted.contains(id) {
                        self.owned_plugin_body(*id, owner)?;
                    }
                    probes.push(self.check_new_body(name, body, cancel)?);
                    new_shapes.extend(recipe_shape(&body.recipe));
                }
                PluginBodyOp::Remove { id } => {
                    probes.push(None);
                    if removed.contains(id) {
                        return Err(refuse(codes::UNKNOWN_BODY));
                    }
                    if inserted.contains(id) {
                        removed.push(*id);
                        continue;
                    }
                    self.owned_plugin_body(*id, owner)?;
                    if let Some(e) = self.plugin_body_in_use(*id) {
                        return Err(FeatureError::PluginBody(e));
                    }
                    removed.push(*id);
                }
            }
        }
        // Nie mehr STEP-Text halten, als sich speichern lässt.
        let known: Vec<Arc<StepShape>> = self.step_shapes.values().cloned().collect();
        check_step_total(&known, &new_shapes).map_err(recipe_refusal)?;
        // Nie mehr Netz halten, als die Summengrenze erlaubt (nur Wachsen wird verhindert).
        check_mesh_total(&self.plugin_mesh_table(), ops).map_err(FeatureError::PluginBody)?;
        Ok(probes)
    }

    /// `in-use: <Namen>`, wenn Features des Nutzers am Plug-in-Körper `id` hängen (dann lässt er
    /// sich nicht entfernen); sonst `None`. Der Text ist der feste Fehler des Vertrags.
    pub fn plugin_body_in_use(&self, id: FeatureId) -> Option<String> {
        let users: Vec<String> = self
            .dependents(id)
            .into_iter()
            .filter_map(|d| self.feature(d).map(|f| f.name.clone()))
            .collect();
        (!users.is_empty()).then(|| {
            format!(
                "{}: {}",
                codes::IN_USE,
                tr!("feature-plugin-body-in-use", users = users.join(", "))
            )
        })
    }

    /// Die Formen der STEP-Tabelle (für [`check_step_total`] außerhalb des Dokuments).
    pub fn step_shape_table(&self) -> Vec<Arc<StepShape>> {
        self.step_shapes.values().cloned().collect()
    }

    /// Zweiter Teil von [`Document::apply_plugin_bodies`]: ändert das Dokument; liefert die
    /// Kennungen der angelegten und ersetzten Körper.
    fn run_plugin_ops(
        &mut self,
        owner: &str,
        owner_name: &str,
        ops: Vec<PluginBodyOp>,
        probes: Vec<Option<Arc<Solid>>>,
    ) -> Result<Vec<FeatureId>, FeatureError> {
        let mut touched = Vec::with_capacity(ops.len());
        for (op, probe) in ops.into_iter().zip(probes) {
            match op {
                PluginBodyOp::Insert { name, body, .. } => {
                    let recipe = self.store_recipe(body.recipe)?;
                    let kind = FeatureKind::PluginBody(Box::new(PluginBody {
                        owner: owner.to_string(),
                        owner_name: owner_name.to_string(),
                        recipe,
                        color: body.color,
                        folder: body.folder,
                        note: body.note,
                        user_set: UserSet::default(),
                        params: body.params,
                        user_pose: None,
                    }));
                    let id = self.add_feature(name, kind)?;
                    if let (Some(solid), Some(f)) = (probe, self.feature(id)) {
                        put_probe(id, f.version, solid);
                    }
                    touched.push(id);
                }
                PluginBodyOp::Replace { id, name, body } => {
                    let idx = self
                        .index_of(id)
                        .ok_or_else(|| refuse(codes::UNKNOWN_BODY))?;
                    let old = self.owned_plugin_body(id, owner)?.clone();
                    let recipe = self.store_recipe(body.recipe)?;
                    // Die Lage des Nutzers bleibt (Ruling 20), solange es ein Netz bleibt.
                    let user_pose = old
                        .user_pose
                        .filter(|_| matches!(recipe, PluginRecipe::Mesh { .. }));
                    let kind = FeatureKind::PluginBody(Box::new(PluginBody {
                        owner: owner.to_string(),
                        owner_name: owner_name.to_string(),
                        recipe,
                        // Was der Nutzer gesetzt hat, gewinnt.
                        color: if old.user_set.color {
                            old.color
                        } else {
                            body.color
                        },
                        folder: if old.user_set.folder {
                            old.folder
                        } else {
                            body.folder
                        },
                        note: if old.user_set.note {
                            old.note
                        } else {
                            body.note
                        },
                        user_set: old.user_set,
                        params: body.params,
                        user_pose,
                    }));
                    self.check_references(&kind, idx)?;
                    let version = self.bump();
                    let f = &mut self.features[idx];
                    if !old.user_set.name {
                        f.name = name;
                    }
                    f.kind = kind;
                    f.version = version;
                    self.edits += 1;
                    if let Some(solid) = probe {
                        put_probe(id, version, solid);
                    }
                    touched.push(id);
                }
                PluginBodyOp::Remove { id } => {
                    self.delete(id)?;
                    touched.retain(|t| *t != id);
                }
            }
        }
        self.prune_step_shapes();
        self.prune_meshes();
        Ok(touched)
    }
}
