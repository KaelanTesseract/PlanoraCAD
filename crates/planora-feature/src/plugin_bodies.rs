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
/// Byte-Budget eines Schritts für Körperdaten (Ruling 21): Summe aus `params`, Netz, Profilpunkten
/// (8 Bytes je Koordinate) und STEP-Text aller `insert` und `replace`; mehr lehnt der Plug-in-Host
/// vor dem Kopieren mit `step-too-large` ab.
pub const MAX_STEP_BODY_BYTES: usize = 256 << 20;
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

/// Alle Zahlen der Anleitung liegen höchstens beim Doppelten von `MAX_COORD_MM` (dieselbe
/// Grenze, die das Lesen der Datei anlegt); sonst ließe sich der Körper speichern, aber nicht
/// wieder öffnen.
fn check_recipe_range(recipe: &NewRecipe) -> Result<(), RecipeError> {
    let lim = crate::compute::MAX_COORD_MM * 2.0;
    let ok = |x: f64| x.abs() <= lim;
    let v3 = |v: DVec3| ok(v.x) && ok(v.y) && ok(v.z);
    let v2 = |v: DVec2| ok(v.x) && ok(v.y);
    let frame = |f: &Frame| v3(f.origin) && v3(f.x) && v3(f.y) && v3(f.z);
    let lp = |l: &ProfileLoop| {
        v2(l.start)
            && l.segments.iter().all(|s| match s {
                Segment::Line { to } => v2(*to),
                Segment::Arc { center, sweep } => v2(*center) && ok(*sweep),
                Segment::Nurbs { .. } => true,
            })
    };
    let prof = |p: &Profile| lp(&p.outer) && p.holes.iter().all(lp);
    let good = match recipe {
        NewRecipe::Extrude {
            frame: f,
            profile,
            depth,
            ..
        } => frame(f) && prof(profile) && ok(*depth),
        NewRecipe::Revolve {
            frame: f,
            profile,
            axis,
            angle_deg,
        } => frame(f) && prof(profile) && v2(axis.0) && v2(axis.1) && ok(*angle_deg),
        NewRecipe::Step { offset, .. } | NewRecipe::Mesh { offset, .. } => v3(*offset),
    };
    if good {
        Ok(())
    } else {
        Err(invalid(tr!("feature-plugin-body-range")))
    }
}

/// Baut den Körper (Herkunft `origin` an allen Flächen); dieselbe Funktion prüft beim Schreiben
/// (`origin = 0`) und baut beim Rechnen. Netz: `Ok(None)` nach der Ausdehnungsprüfung.
pub fn build_recipe(
    kernel: &AnalyticKernel,
    recipe: &NewRecipe,
    origin: u64,
) -> Result<Option<Solid>, RecipeError> {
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

/// Der Körper, den ein Plug-in anlegt oder ersetzt (Schreibfassung).
#[derive(Clone, Debug)]
pub struct NewPluginBody {
    pub recipe: NewRecipe,
    pub color: Option<u32>,
    pub folder: Option<String>,
    pub note: Option<String>,
    pub params: Arc<[u8]>,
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
    /// Boolesch (`target`) rückwärts (Festlegung 2).
    pub fn body_creator(&self, body: BodyRef) -> FeatureId {
        let mut current = body.feature;
        // Verweise zeigen nur nach vorn; die Begrenzung schützt trotzdem vor einer Schleife.
        for _ in 0..=self.features.len() {
            match self.feature(current).map(|f| &f.kind) {
                Some(FeatureKind::Move { body, .. } | FeatureKind::Verrunden { body, .. }) => {
                    current = body.feature;
                }
                Some(FeatureKind::Boolean { target, .. }) => current = target.feature,
                _ => break,
            }
        }
        current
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

    /// Prüft Namen, Ordner, Bemerkung, Werte und baut das Rezept zur Probe (Herkunft 0).
    fn check_new_body(&self, name: &str, body: &NewPluginBody) -> Result<(), FeatureError> {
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
        build_recipe(&self.kernel, &body.recipe, 0).map_err(recipe_refusal)?;
        Ok(())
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
        })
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
        if ops.is_empty() {
            return Ok(());
        }
        if ops.len() > MAX_BODY_OPS {
            return Err(refuse(codes::TOO_MANY_BODIES));
        }
        self.check_plugin_ops(owner, &ops)?;
        let backup = (self.snapshot(), self.counters());
        let touched = match self.run_plugin_ops(owner, owner_name, ops) {
            Ok(touched) => touched,
            Err(e) => return Err(self.undo_plugin_ops(backup, e)),
        };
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

    /// Prüfung ohne Änderung (erster Teil von [`Document::apply_plugin_bodies`]).
    fn check_plugin_ops(&self, owner: &str, ops: &[PluginBodyOp]) -> Result<(), FeatureError> {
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
                    self.check_new_body(name, body)?;
                    new_shapes.extend(recipe_shape(&body.recipe));
                }
                PluginBodyOp::Replace { id, name, body } => {
                    if removed.contains(id) {
                        return Err(refuse(codes::UNKNOWN_BODY));
                    }
                    if !inserted.contains(id) {
                        self.owned_plugin_body(*id, owner)?;
                    }
                    self.check_new_body(name, body)?;
                    new_shapes.extend(recipe_shape(&body.recipe));
                }
                PluginBodyOp::Remove { id } => {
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
        Ok(())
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
    ) -> Result<Vec<FeatureId>, FeatureError> {
        let mut touched = Vec::with_capacity(ops.len());
        for op in ops {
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
                    touched.push(self.add_feature(name, kind)?);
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
                    self.recompute();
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
