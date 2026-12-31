//! Berechnung eines einzelnen Features aus seinen Parametern und den sichtbaren Körpern.

use crate::error::FeatureError;
use crate::extrude_options::BodyOp;
use crate::model::{
    BlendArt, BodyRef, CopySource, Document, EdgeCopy, FeatureId, FeatureKind, MAX_MESH_SCALE,
    MIN_MESH_SCALE, ProfileSel, ROTATION_NORM_TOL, SketchFeature, SketchPlane,
};
use crate::plugin_bodies::{NewRecipe, PluginRecipe, RecipeError, build_recipe};
use crate::refs::{FaceRef, first_face, resolve_edge, resolve_face};
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_i18n::tr;
use planora_kernel::blend::{MAX_BLEND_EDGES, MAX_RADIUS_POINTS};
use planora_kernel::boolean::BooleanError;
use planora_kernel::thread_form::is_thread_flank;
use planora_kernel::{
    BlendEdge, BlendError, BlendRequest, Blended, BoolOp, Kernel, Solid, SurfaceKind,
};
use planora_math::{DMat4, DVec3};
use planora_mesh::{
    Discretizer, TessellationOptions, blend_volume_probe, boolean_volume_plausible,
    mass_properties, tessellate, tessellate_with,
};
use planora_sketch::{
    ConstraintId, ExtractedProfiles, PointId, Sketch, SolveStatus, extrude_profile,
    extrude_profile_tapered, plane_of_face,
};
use std::sync::atomic::AtomicBool;

/// Größter Betrag einer Koordinate oder eines Maßes in mm (wie
/// [`planora_sketch::model::MAX_COORD`]): Darüber ist der Abstand benachbarter `f64`-Werte größer
/// als die Toleranz, Toleranzvergleiche würden bedeutungslos und die Tessellierung bricht
/// zusammen. Maße, Lagen, Verschiebungen und alle Ergebniskörper werden dagegen geprüft.
pub const MAX_COORD_MM: f64 = planora_sketch::model::MAX_COORD;

/// Spielraum der Volumenprobe relativ zur Summe der Eingangsvolumen (wie in der App).
pub(crate) const VOLUME_REL_TOL: f64 = 0.02;

/// Nach der Auflösung aktualisierte Verweise einer Skizze (Hinweispunkte).
#[derive(Clone, Debug)]
pub(crate) struct SketchHints {
    pub(crate) plane: SketchPlane,
    pub(crate) copies: Vec<EdgeCopy>,
}

/// Ergebnis der Berechnung eines Features.
#[derive(Clone, Debug, Default)]
pub(crate) struct Computed {
    pub(crate) bodies: Vec<Solid>,
    pub(crate) sketch: Option<Sketch>,
    pub(crate) hints: Option<SketchHints>,
    /// Warnung bei sonst gelungener Berechnung (siehe [`crate::Feature::warning`]).
    pub(crate) warning: Option<String>,
    /// Skizze voll bestimmt und nicht leer: rotes Schloss im Browser (Skizzen 11a, A4).
    pub(crate) locked: bool,
    /// Ziele der Kopien mit verlorenem Bezug (siehe [`crate::Feature::lost_projections`]).
    pub(crate) lost: Vec<crate::model::CopyTarget>,
    /// Koordinatensystem einer Konstruktionsebene.
    pub(crate) plane: Option<planora_math::Frame>,
    /// Rechteck einer Konstruktionsebene.
    pub(crate) extent: Option<crate::plane_extent::PlaneExtent>,
    /// Gerade einer Konstruktionsachse.
    pub(crate) axis: Option<crate::axes::AxisLine>,
    /// Lage eines Konstruktionspunkts.
    pub(crate) point: Option<planora_math::DVec3>,
    /// Kopien von Konstruktionsgeometrie.
    pub(crate) placed: Vec<crate::pattern::construct::ConstructionCopy>,
    /// Koordinatensystem eines Benutzerkoordinatensystems.
    pub(crate) ucs: Option<planora_math::Frame>,
    /// Koordinatensystem des Trägers einer Leinwand.
    pub(crate) canvas: Option<planora_math::Frame>,
    /// Nachgeführter Hinweispunkt der Trägerfläche einer Leinwand.
    pub(crate) canvas_face: Option<FaceRef>,
    /// Beteiligte Körper einer Extrusion mit Operation (siehe `FeatureResult::participants`).
    pub(crate) participants: Vec<BodyRef>,
    /// Beim Verbinden aufgegangene Beteiligte (siehe `FeatureResult::absorbed`).
    pub(crate) absorbed: Vec<BodyRef>,
    /// Platz der Vereinigung (siehe `FeatureResult::joined`).
    pub(crate) joined: Option<usize>,
    /// Siehe `FeatureResult::heirs`.
    pub(crate) heirs: Vec<Option<usize>>,
    /// Kennungen der abgetrennten Stücke (siehe `FeatureResult::piece_keys`).
    pub(crate) piece_keys: Vec<planora_drawing::parts::BodyKey>,
    /// Siehe `FeatureResult::piece_sources`.
    pub(crate) piece_sources: Vec<Option<BodyRef>>,
    /// Gewindestücke des Schritts „Gewinde“ (siehe `FeatureResult::threads`).
    pub(crate) threads: Vec<crate::thread::ThreadMark>,
}

impl Computed {
    fn bodies(bodies: Vec<Solid>) -> Computed {
        Computed {
            bodies,
            ..Computed::default()
        }
    }
}

/// Berechnet das Feature an Position `idx` aus den Körpern `visible` (sichtbar vor ihm).
/// `cancel` beendet den Bau eines Verbund-Körpers mit [`FeatureError::Cancelled`].
pub(crate) fn compute_feature(
    doc: &Document,
    idx: usize,
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    check_parameters(&doc.features[idx].kind)?;
    let computed = without_foreign_ids(|| compute_unchecked(doc, idx, visible, cancel))
        .map_err(|e| crate::placement::name_missing_body(doc, idx, e))?;
    for body in &computed.bodies {
        check_extent(body)?;
    }
    Ok(computed)
}

/// Rechnet einen Schritt. Meint er eine Fläche, Kante oder Ecke, die nicht zu seinem Körper
/// gehört, scheitert nur dieser Schritt mit einer Meldung, nie das Programm.
fn without_foreign_ids<R>(
    step: impl FnOnce() -> Result<R, FeatureError>,
) -> Result<R, FeatureError> {
    planora_kernel::catch_foreign(step).unwrap_or_else(|e| {
        let text = tr!("feature-err-foreign-id", place = e.0.as_str());
        Err(FeatureError::Kernel(text))
    })
}

/// Endlich und betragsmäßig höchstens [`MAX_COORD_MM`]?
pub(crate) fn in_range(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_COORD_MM
}

/// Prüft die Zahlen eines Features gegen [`MAX_COORD_MM`], bevor der Kernel rechnet. Die
/// Ausdehnung eines Grundkörpers (Lage plus Maß) muss ebenfalls im Bereich liegen.
pub(crate) fn check_parameters(kind: &FeatureKind) -> Result<(), FeatureError> {
    let out = |what: String| Err(FeatureError::OutOfRange(what));
    let place = |origin: DVec3, extent: f64| {
        origin
            .to_array()
            .iter()
            .all(|c| in_range(*c) && in_range(c.abs() + extent))
    };
    match kind {
        FeatureKind::Box { size, origin } => {
            if !size.to_array().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-box-size"));
            }
            if !place(*origin, size.abs().max_element()) {
                return out(tr!("feature-what-box"));
            }
        }
        FeatureKind::Cylinder {
            radius,
            height,
            origin,
        }
        | FeatureKind::Cone {
            radius,
            height,
            origin,
        } => {
            if !(in_range(*radius) && in_range(*height)) {
                return out(tr!("feature-what-radius-height"));
            }
            if !place(*origin, radius.abs().max(height.abs())) {
                return out(tr!("feature-what-body"));
            }
        }
        FeatureKind::Sphere { radius, origin } => {
            if !in_range(*radius) {
                return out(tr!("feature-what-radius"));
            }
            if !place(*origin, radius.abs()) {
                return out(tr!("feature-what-sphere"));
            }
        }
        FeatureKind::Extrude {
            height,
            taper,
            options,
            ..
        } => {
            if !in_range(*height) {
                return out(tr!("feature-what-extrude-height"));
            }
            if !in_range(*taper) {
                return out(tr!("feature-what-extrude-taper"));
            }
            if let Some(o) = options {
                if let crate::extrude_options::ExtrudeDirection2::TwoSides(s2) = &o.direction {
                    if !in_range(s2.distance) {
                        return out(tr!("feature-what-extrude-height"));
                    }
                    if !in_range(s2.taper) {
                        return out(tr!("feature-what-extrude-taper"));
                    }
                }
                if let crate::extrude_options::ExtrudeStart::Offset(d) = &o.start
                    && !in_range(*d)
                {
                    return out(tr!("feature-what-extrude-height"));
                }
            }
        }
        FeatureKind::Move { delta, .. } => {
            if !delta.to_array().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-move"));
            }
        }
        FeatureKind::MoveBodies(m) => m.check()?,
        FeatureKind::ScaleBodies(s) => s.check()?,
        FeatureKind::CopyBodies(c) => c.check()?,
        FeatureKind::Pattern(p) => p.check()?,
        FeatureKind::Mirror(m) => m.check()?,
        FeatureKind::Verrunden { edges, art, .. } => {
            if edges.is_empty() {
                return Err(FeatureError::InvalidInput(tr!("feature-no-edge")));
            }
            // Grenzen des Kernels schon hier: Eine feindliche Datei mit sehr vielen Kanten oder
            // Radienpunkten soll nicht erst jede Kante im Körper suchen lassen.
            if edges.len() > MAX_BLEND_EDGES {
                return Err(FeatureError::InvalidInput(tr!(
                    "feature-too-many-edges",
                    max = MAX_BLEND_EDGES.to_string()
                )));
            }
            if let BlendArt::RundungVariabel { punkte } = art
                && punkte.len() > MAX_RADIUS_POINTS
            {
                return Err(FeatureError::InvalidInput(tr!(
                    "feature-radius-points",
                    max = MAX_RADIUS_POINTS.to_string()
                )));
            }
            if !art.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-blend-size"));
            }
        }
        FeatureKind::OffsetFaces(s) => {
            if !in_range(s.distance) {
                return out(tr!("feature-what-offset-distance"));
            }
            s.check()?;
        }
        FeatureKind::MoveFaces(s) => s.check()?,
        FeatureKind::ReplaceFaces(s) => s.check()?,
        FeatureKind::Thread(t) => t.check()?,
        FeatureKind::Combine(s) => s.check()?,
        FeatureKind::SplitBody(s) => s.check()?,
        FeatureKind::SplitFace(s) => s.check()?,
        FeatureKind::Taper(s) => s.check()?,
        FeatureKind::SilhouetteSplit(_) => {}
        FeatureKind::Shell(s) => {
            if !s.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-shell-thickness"));
            }
            s.check()?;
        }
        FeatureKind::Plane(p) => {
            if !p.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-plane"));
            }
        }
        FeatureKind::Axis(a) => {
            if !a.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-axis"));
            }
        }
        FeatureKind::Point(p) => {
            if !p.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-point"));
            }
        }
        FeatureKind::Ucs(u) => {
            if !u.numbers().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-ucs"));
            }
        }
        FeatureKind::MeshBody {
            offset,
            rotation,
            scale,
            ..
        } => {
            if !offset.to_array().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-mesh-position"));
            }
            if !(scale.is_finite() && (MIN_MESH_SCALE..=MAX_MESH_SCALE).contains(scale)) {
                return Err(FeatureError::InvalidInput(tr!("feature-mesh-scale-range")));
            }
            if !(rotation.is_finite() && (rotation.length() - 1.0).abs() <= ROTATION_NORM_TOL) {
                return Err(FeatureError::InvalidInput(tr!("feature-mesh-rotation")));
            }
        }
        FeatureKind::Canvas(c) => {
            if !c.offset.to_array().iter().all(|v| in_range(*v)) {
                return out(tr!("feature-what-canvas-position"));
            }
            if !c.angle.is_finite() {
                return Err(FeatureError::InvalidInput(tr!("feature-canvas-angle")));
            }
            let scale_ok = |v: f64| {
                v.is_finite()
                    && (crate::canvas::MIN_CANVAS_SCALE..=crate::canvas::MAX_CANVAS_SCALE)
                        .contains(&v)
            };
            if !(scale_ok(c.scale.x) && scale_ok(c.scale.y)) {
                return Err(FeatureError::InvalidInput(tr!(
                    "feature-canvas-scale-range"
                )));
            }
            if c.opacity > crate::canvas::MAX_CANVAS_OPACITY {
                return Err(FeatureError::InvalidInput(tr!("feature-canvas-opacity")));
            }
        }
        FeatureKind::PluginBody(b) => {
            // Form, Tiefe und Winkel prüft `build_recipe`; hier nur die Lage der fremden Körper.
            if let PluginRecipe::Step { offset, .. } | PluginRecipe::Mesh { offset, .. } = &b.recipe
                && !offset.to_array().iter().all(|v| in_range(*v))
            {
                return out(tr!("feature-what-mesh-position"));
            }
            // Die Lage des Nutzers (Ruling 20) wie die des Netz-Körpers.
            if let Some(p) = &b.user_pose {
                if !p.offset.to_array().iter().all(|v| in_range(*v)) {
                    return out(tr!("feature-what-mesh-position"));
                }
                if !(p.rotation.is_finite()
                    && (p.rotation.length() - 1.0).abs() <= ROTATION_NORM_TOL)
                {
                    return Err(FeatureError::InvalidInput(tr!("feature-mesh-rotation")));
                }
            }
        }
        FeatureKind::Revolve { options, .. } => {
            if let Some(o) = options {
                crate::revolve_build::check_options(o)?;
            }
        }
        FeatureKind::Hole(h) => h.check()?,
        FeatureKind::Sketch(_)
        | FeatureKind::Boolean { .. }
        | FeatureKind::RemoveBody { .. }
        | FeatureKind::StepBody { .. } => {}
    }
    Ok(())
}

/// Alle Eckpunkte des Ergebniskörpers liegen im Bereich ±[`MAX_COORD_MM`] (deckt auch
/// verschobene und aus Skizzen erzeugte Körper ab).
pub(crate) fn check_extent(solid: &Solid) -> Result<(), FeatureError> {
    if solid
        .vertices
        .iter()
        .all(|(_, v)| v.point.to_array().iter().all(|c| in_range(*c)))
    {
        Ok(())
    } else {
        Err(FeatureError::OutOfRange(tr!("feature-what-body")))
    }
}

/// Alle Punkte des Netzes liegen nach der Lage `t` im Bereich ±[`MAX_COORD_MM`].
pub(crate) fn check_mesh_extent(
    mesh: &ExchangeMesh,
    t: &MeshTransform,
) -> Result<(), FeatureError> {
    let inside = (0..mesh.positions.len()).all(|i| {
        t.apply(mesh.point(i))
            .to_array()
            .iter()
            .all(|c| in_range(*c))
    });
    if inside {
        Ok(())
    } else {
        Err(FeatureError::OutOfRange(tr!("feature-what-mesh")))
    }
}

/// Netz-Körper lassen sich nicht weiterverarbeiten (Spec §6, Bearbeitungssperre).
fn ensure_not_mesh(doc: &Document, id: FeatureId) -> Result<(), FeatureError> {
    match doc.feature(id).map(|f| &f.kind) {
        Some(kind) if kind.mesh_ref().is_some() => Err(FeatureError::MeshBodyLocked),
        _ => Ok(()),
    }
}

/// Die Schreibfassung eines gespeicherten Rezepts: STEP-Form und Netz kommen aus den Tabellen
/// des Dokuments (fehlen sie, ist das ein Fehler des Features).
fn new_recipe_of(doc: &Document, recipe: &PluginRecipe) -> Result<NewRecipe, FeatureError> {
    Ok(match recipe {
        PluginRecipe::Extrude {
            frame,
            profile,
            depth,
            direction,
        } => NewRecipe::Extrude {
            frame: *frame,
            profile: profile.clone(),
            depth: *depth,
            direction: *direction,
        },
        PluginRecipe::Revolve {
            frame,
            profile,
            axis,
            angle_deg,
        } => NewRecipe::Revolve {
            frame: *frame,
            profile: profile.clone(),
            axis: *axis,
            angle_deg: *angle_deg,
        },
        PluginRecipe::Step {
            shape,
            rotation,
            offset,
        } => NewRecipe::Step {
            shape: doc
                .step_shapes
                .get(shape)
                .ok_or(FeatureError::StepShapeMissing(shape.0))?
                .clone(),
            rotation: *rotation,
            offset: *offset,
        },
        PluginRecipe::Mesh {
            mesh,
            rotation,
            offset,
        } => NewRecipe::Mesh {
            mesh: doc
                .meshes
                .get(mesh)
                .ok_or(FeatureError::MeshMissing(mesh.0))?
                .clone(),
            rotation: *rotation,
            offset: *offset,
        },
        PluginRecipe::Compound(r) => NewRecipe::Compound(r.clone()),
    })
}

/// Berechnung ohne die Bereichsprüfung (siehe [`compute_feature`]).
fn compute_unchecked(
    doc: &Document,
    idx: usize,
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let feature = &doc.features[idx];
    let id = feature.id;
    let kernel = &doc.kernel;
    let split_env = crate::split::Env {
        doc,
        visible,
        id,
        kernel,
        cancel,
    };
    match &feature.kind {
        FeatureKind::Sketch(sf) => {
            // Der letzte berechnete Stand; nach einem vollen Neubau (Rückgängig, Wiederholen)
            // der Stand vor dem Neubau ([`Document::carried_sketches`]).
            let previous = feature
                .result
                .as_ref()
                .and_then(|r| r.sketch.as_ref())
                .or_else(|| doc.carried_sketches.get(&id));
            compute_sketch(doc, idx, sf, visible, previous)
        }
        FeatureKind::Box { size, origin } => primitive(doc, kernel.make_box(*size), *origin, id.0),
        FeatureKind::Cylinder {
            radius,
            height,
            origin,
        } => primitive(doc, kernel.make_cylinder(*radius, *height), *origin, id.0),
        FeatureKind::Sphere { radius, origin } => {
            primitive(doc, kernel.make_sphere(*radius), *origin, id.0)
        }
        FeatureKind::Cone {
            radius,
            height,
            origin,
        } => primitive(doc, kernel.make_cone(*radius, *height), *origin, id.0),
        FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            taper,
            options,
        } => {
            // Ohne Optionen mit positiver Höhe der alte Weg (bitgleich); mit Optionen, mit
            // Flächen bzw. Kurven als Profil (`sketch` ist dann ggf. ein Körper-Feature) oder mit
            // negativer Höhe (umgekehrte Richtung, Spec §4.4) baut `extrude_build` die
            // Werkzeugkörper (Start, Richtung, Abstand und Konus je Seite, Dünn).
            if options.is_some()
                || *height < 0.0
                || matches!(profiles, ProfileSel::Faces(_) | ProfileSel::Curves(_))
            {
                let tools = crate::extrude_build::tools(doc, kernel, id, &feature.kind, visible)?;
                // Neuer Körper: die Werkzeuge selbst; sonst mit den beteiligten Körpern
                // verrechnet (Spec §6).
                let Some(o) = options.as_deref().filter(|o| o.op != BodyOp::NewBody) else {
                    return Ok(Computed::bodies(tools));
                };
                let combined = crate::combine::combine(
                    doc,
                    kernel,
                    id,
                    o.op,
                    tools,
                    &o.participants,
                    visible,
                    crate::combine::Seams::of(o.merge_faces, o.merge_whole),
                )?;
                return Ok(Computed {
                    bodies: combined.bodies,
                    warning: combined.warning,
                    participants: combined.participants,
                    absorbed: combined.absorbed,
                    joined: combined.joined,
                    piece_keys: combined.piece_keys,
                    ..Computed::default()
                });
            }
            let sk = input_sketch(doc, *sketch)?;
            let mut bodies = Vec::new();
            let selected = selected_profiles(sk, profiles)?;
            for p in &selected {
                // Winkel 0 geht den alten Weg (bitgleich, auch für Kernel ohne Verjüngung).
                let solid = if *taper == 0.0 {
                    extrude_profile(kernel, sk, p, *height)
                } else {
                    extrude_profile_tapered(kernel, sk, p, *height, *taper)
                }
                .map_err(sketch_error)?;
                bodies.push(checked(doc, solid, id.0)?);
            }
            // Auch ohne Optionen (so legt die App eine Extrusion nur mit Vorgaben an) werden
            // sich berührende Profile wie in Fusion ein Körper (Handtest 3 K4).
            let bodies = crate::extrude_build::merge_profile_tools(
                doc,
                kernel,
                bodies,
                &selected,
                *taper == 0.0,
            );
            Ok(Computed::bodies(bodies))
        }
        FeatureKind::Revolve { options, .. } => {
            // Auch ohne Optionen (volle Drehung um die Skizzenlinie) baut `revolve_build` die
            // Werkzeuge; der alte Weg des Kernels bleibt dort bitgleich erhalten.
            let tools = crate::revolve_build::tools(doc, kernel, id, &feature.kind, visible)?;
            // Neuer Körper: die Werkzeuge selbst; sonst mit den beteiligten Körpern
            // verrechnet (Spec §6).
            let Some(o) = options.as_ref().filter(|o| o.op != BodyOp::NewBody) else {
                return Ok(Computed::bodies(tools));
            };
            let combined = crate::combine::combine(
                doc,
                kernel,
                id,
                o.op,
                tools,
                &o.participants,
                visible,
                crate::combine::Seams::of(o.merge_faces, o.merge_whole),
            )?;
            Ok(Computed {
                bodies: combined.bodies,
                warning: combined.warning,
                participants: combined.participants,
                absorbed: combined.absorbed,
                joined: combined.joined,
                piece_keys: combined.piece_keys,
                ..Computed::default()
            })
        }
        FeatureKind::Hole(h) => crate::hole_bodies::compute(doc, kernel, id, h, visible, cancel),
        FeatureKind::Boolean { target, tool, op } => {
            let a = visible_body(doc, visible, *target)?;
            let b = visible_body(doc, visible, *tool)?;
            if target == tool {
                return Err(FeatureError::InvalidInput(tr!("feature-target-tool")));
            }
            // Ein Körper, auch wenn sich Stücke nur an Kanten berühren (Fusion).
            let mut result = kernel
                .boolean(a, b, *op)
                .map_err(|e| boolean_error(a, b, &e))?;
            check_volume(doc, *op, a, b, &result)?;
            result.assign_origin(id.0);
            Ok(Computed::bodies(vec![result]))
        }
        FeatureKind::Move { body, delta } => {
            let s = visible_body(doc, visible, *body)?;
            let moved = kernel
                .transform(s, &DMat4::from_translation(*delta))
                .map_err(|e| FeatureError::Kernel(e.to_string()))?;
            Ok(Computed::bodies(vec![moved]))
        }
        FeatureKind::MoveBodies(m) => Ok(Computed::bodies(m.compute(doc, visible)?)),
        FeatureKind::ScaleBodies(s) => Ok(Computed::bodies(s.compute(doc, visible)?)),
        FeatureKind::CopyBodies(c) => Ok(Computed::bodies(c.compute(doc, id, visible)?)),
        FeatureKind::RemoveBody { body } => {
            visible_body(doc, visible, *body)?;
            Ok(Computed::default())
        }
        FeatureKind::Verrunden {
            body,
            edges,
            art,
            tangentenkette,
        } => {
            let s = visible_body(doc, visible, *body)?;
            let tol = kernel.tolerance;
            let mut list = Vec::with_capacity(edges.len());
            for r in edges {
                let found = resolve_edge(&[s], r, &tol)?;
                list.push(BlendEdge {
                    edge: found.edge,
                    first_face: first_face(s, found.edge, &r.a),
                });
            }
            let request = BlendRequest {
                edges: list,
                kind: art.kernel_kind(),
                tangent_chain: *tangentenkette,
            };
            let mut result = blended(doc, kernel, s, &request)?;
            result.assign_origin(id.0);
            Ok(Computed::bodies(vec![result]))
        }
        FeatureKind::OffsetFaces(spec) => {
            crate::face_edit::compute_offset(doc, visible, id, spec, kernel, cancel)
        }
        FeatureKind::MoveFaces(spec) => {
            crate::face_move::compute_move(doc, visible, id, spec, kernel, cancel)
        }
        FeatureKind::ReplaceFaces(spec) => {
            crate::face_edit::compute_replace(doc, visible, id, spec, kernel, cancel)
        }
        FeatureKind::Thread(spec) => crate::thread::compute(doc, visible, id, spec, kernel, cancel),
        FeatureKind::SplitBody(spec) => crate::split::compute_split_body(split_env, spec),
        FeatureKind::SplitFace(spec) => crate::split::compute_split_face(split_env, spec),
        FeatureKind::Taper(spec) => crate::taper::compute_taper(split_env, spec),
        FeatureKind::SilhouetteSplit(spec) => crate::split::compute_silhouette(split_env, spec),
        FeatureKind::Pattern(p) => p.compute(doc, kernel, id, visible, cancel),
        FeatureKind::Mirror(m) => m.compute(doc, kernel, id, visible, cancel),
        FeatureKind::Combine(spec) => {
            crate::combine_step::compute_combine(doc, visible, id, spec, kernel)
        }
        FeatureKind::Shell(spec) => {
            crate::shell::compute_shell(doc, visible, id, spec, kernel, cancel)
        }
        FeatureKind::MeshBody { mesh, .. } => {
            let m = doc
                .meshes
                .get(mesh)
                .ok_or(FeatureError::MeshMissing(mesh.0))?;
            let t = feature.kind.mesh_transform().unwrap_or_default();
            check_mesh_extent(m, &t)?;
            Ok(Computed::default())
        }
        FeatureKind::StepBody { shape } => {
            let s = doc
                .step_shapes
                .get(shape)
                .ok_or(FeatureError::StepShapeMissing(shape.0))?;
            let solid = s
                .solid()
                .map_err(|m| FeatureError::StepShape(m.to_string()))?;
            finish(doc, solid.clone(), id.0)
        }
        FeatureKind::PluginBody(b) => {
            let mut new = new_recipe_of(doc, &b.recipe)?;
            // Ein vom Nutzer verschobenes Netz wird in seiner Lage geprüft (Ruling 20).
            if let (
                NewRecipe::Mesh {
                    rotation, offset, ..
                },
                Some(p),
            ) = (&mut new, b.user_pose)
            {
                (*rotation, *offset) = (p.rotation, p.offset);
            }
            // Der Körper der Probe beim Anlegen oder Ersetzen (gleiche Anleitung, gleiche Version)
            // wird übernommen statt noch einmal gebaut.
            // Danach ein Körper aus dem Vorbau im Hintergrund (nur für dieselbe Anleitung) oder
            // ein dort abgebrochener Bau.
            let built = match &b.recipe {
                PluginRecipe::Compound(r) => doc.compound_builds.prebuilt(id, r),
                _ => None,
            };
            let cancelled = matches!(b.recipe, PluginRecipe::Compound(_))
                && doc.compound_builds.cancelled.contains(&id);
            let solid = match (crate::plugin_bodies::take_probe(id, feature.version), built) {
                (Some(solid), _) => Some(solid),
                (None, Some(Ok(shared))) => {
                    let mut solid = (**shared).clone();
                    solid.assign_origin(id.0);
                    Some(solid)
                }
                (None, Some(Err(m))) => return Err(FeatureError::InvalidInput(m.clone())),
                (None, None) if cancelled => return Err(FeatureError::Cancelled),
                (None, None) => build_recipe(kernel, &new, id.0, cancel).map_err(|e| match e {
                    RecipeError::Cancelled(_) => FeatureError::Cancelled,
                    e => FeatureError::InvalidInput(e.to_string()),
                })?,
            };
            Ok(Computed::bodies(solid.into_iter().collect()))
        }
        FeatureKind::Plane(pf) => {
            for dep in pf.dependencies() {
                ensure_not_mesh(doc, dep)?;
            }
            let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
            let frame = crate::planes::compute_plane(doc, pf, &solids, &kernel.tolerance)?;
            let extent =
                crate::plane_extent::plane_extent(doc, &pf.def, &frame, &solids, &kernel.tolerance);
            Ok(Computed {
                plane: Some(frame),
                extent: Some(extent),
                ..Computed::default()
            })
        }
        FeatureKind::Axis(af) => {
            for dep in af.dependencies() {
                ensure_not_mesh(doc, dep)?;
            }
            let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
            let line = crate::axes::compute_axis(doc, af, &solids, &kernel.tolerance)?;
            Ok(Computed {
                axis: Some(line),
                ..Computed::default()
            })
        }
        FeatureKind::Point(pf) => {
            for dep in pf.dependencies() {
                ensure_not_mesh(doc, dep)?;
            }
            let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
            let pos = crate::points::compute_point(doc, pf, &solids, &kernel.tolerance)?;
            Ok(Computed {
                point: Some(pos),
                ..Computed::default()
            })
        }
        FeatureKind::Ucs(uf) => {
            for dep in uf.dependencies() {
                ensure_not_mesh(doc, dep)?;
            }
            let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
            let frame = crate::ucs::compute_ucs(doc, uf, &solids, &kernel.tolerance)?;
            Ok(Computed {
                ucs: Some(frame),
                ..Computed::default()
            })
        }
        FeatureKind::Canvas(cf) => {
            // Die zuletzt aufgelöste Lage: aus der Definition (übersteht Rückgängig und Laden),
            // sonst aus dem letzten Ergebnis.
            let previous = cf
                .last_base
                .or_else(|| feature.result.as_ref().and_then(|r| r.canvas));
            compute_canvas(doc, cf, visible, previous)
        }
    }
}

/// Träger einer Skizze oder Leinwand (Grundebene, ebene Fläche, Konstruktionsebene oder
/// Kinderebene eines Benutzerkoordinatensystems).
#[derive(Clone, Copy, Debug)]
pub(crate) enum BaseRef<'a> {
    Standard(crate::model::StandardPlane),
    Face(&'a FaceRef),
    Plane(FeatureId),
    Ucs(FeatureId, crate::model::StandardPlane),
}

/// Löst den Träger einer Skizze oder Leinwand zu seinem Koordinatensystem auf. Bei einer Fläche
/// kommt der nachgeführte Verweis (neuer Hinweispunkt) mit; `not_flat` ist die Meldung für eine
/// gekrümmte Fläche.
pub(crate) fn resolve_base_frame(
    doc: &Document,
    base: BaseRef<'_>,
    solids: &[&Solid],
    not_flat: impl FnOnce() -> String,
) -> Result<(planora_math::Frame, Option<FaceRef>), FeatureError> {
    match base {
        BaseRef::Standard(p) => Ok((p.frame(), None)),
        BaseRef::Face(r) => {
            let found = resolve_face(solids, r, &doc.kernel.tolerance)?;
            let frame = plane_of_face(solids[found.body], found.face)
                .ok_or_else(|| FeatureError::InvalidInput(not_flat()))?;
            let updated = FaceRef {
                hint: found.hint,
                ..r.clone()
            };
            Ok((frame, Some(updated)))
        }
        BaseRef::Plane(id) => {
            let frame = doc.plane_frame(id).ok_or_else(|| {
                doc.no_place(id, |name| tr!("feature-plane-not-plane", name = name))
            })?;
            Ok((frame, None))
        }
        BaseRef::Ucs(id, p) => {
            let ucs = crate::ucs::require_ucs_frame(doc, id)?;
            Ok((crate::ucs::child_plane(&ucs, p), None))
        }
    }
}

/// Leinwand: Bild prüfen, Träger auflösen, Ausdehnung prüfen. Lässt sich die Trägerfläche nicht
/// mehr finden oder ist sie nicht mehr eben, bleibt die Leinwand an ihrer letzten Lage
/// `previous` und bekommt eine Warnung (wie eine Projektion), je nach Grund „verloren“ oder
/// „nicht eben“; ohne letzte Lage ist das ein Fehler.
fn compute_canvas(
    doc: &Document,
    cf: &crate::canvas::CanvasFeature,
    visible: &[BodyRef],
    previous: Option<planora_math::Frame>,
) -> Result<Computed, FeatureError> {
    use crate::canvas::CanvasBase;
    let img = doc
        .images
        .get(&cf.image)
        .ok_or_else(|| crate::canvas::image_missing(cf.image))?;
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let base = match &cf.base {
        CanvasBase::Standard(p) => BaseRef::Standard(*p),
        CanvasBase::Face(r) => {
            ensure_not_mesh(doc, FeatureId(r.origin))?;
            BaseRef::Face(r)
        }
        CanvasBase::Plane(id) => BaseRef::Plane(*id),
        CanvasBase::Ucs(id, p) => BaseRef::Ucs(*id, *p),
    };
    let not_flat = || tr!("feature-canvas-face-curved");
    let (frame, canvas_face, warning) = match resolve_base_frame(doc, base, &solids, not_flat) {
        Ok((frame, face)) => (frame, face, None),
        Err(e) => match (&cf.base, previous) {
            (CanvasBase::Face(_), Some(last)) => {
                let why = match e {
                    FeatureError::FaceNotFound { .. } => tr!("feature-canvas-face-lost"),
                    _ => tr!("feature-canvas-face-not-flat"),
                };
                (last, None, Some(why))
            }
            _ => return Err(e),
        },
    };
    let placed = cf.placed_frame(&frame);
    if !cf
        .corners(&placed, img)
        .iter()
        .all(|c| c.to_array().iter().all(|v| in_range(*v)))
    {
        return Err(FeatureError::OutOfRange(tr!("feature-what-canvas")));
    }
    Ok(Computed {
        canvas: Some(frame),
        canvas_face,
        warning,
        ..Computed::default()
    })
}

/// Fehlermeldung einer gescheiterten Booleschen Operation. Ist ein Eingangskörper mit
/// Freiformflächen im Spiel und stammt die Ursache aus einem Freiform-Weg des Kernels
/// ([`BooleanError::is_freeform_limit`]: Schnittrechner, Einordnen gegen Freiformflächen, dünne
/// Gebilde, Arbeitsgrenze), beginnt die Meldung mit „Bei Körpern mit Freiformflächen:“ und
/// schlägt eine kleine Änderung vor. `AmbiguousContact` und `AmbiguousClassification` entstehen
/// in der gemeinsamen Pipeline; mit Freiformbeteiligung bekommen sie den Hinweis ebenfalls (die
/// Pipeline rechnet dann mit der weiteren Freiform-Toleranz, die Ursache lässt sich nicht
/// trennen). Ein ungültiges Ergebnis (`ResultInvalid`) nennt nur Kernel-Interna (Kantennummern,
/// Zahl der Benutzungen; Handtest 2 Drehen, Befund 2): Es wird zu einer verständlichen Meldung
/// mit Vorschlag. Alle übrigen Fehler (etwa Ebene gegen Kegel, leeres Ergebnis) behalten ihren
/// Text, ebenso alles bei rein analytischen Körpern. Der Vorschlag folgt der Form der übrigen
/// Meldungen („…; bitte …“) und entfällt, wenn die Ursache schon einen enthält.
pub(crate) fn boolean_error(a: &Solid, b: &Solid, e: &BooleanError) -> FeatureError {
    if matches!(e, BooleanError::ResultInvalid(_)) {
        return FeatureError::Kernel(tr!("feature-boolean-result-invalid"));
    }
    let freeform_body = is_freeform(a) || is_freeform(b);
    let hinted = e.is_freeform_limit()
        || matches!(
            e,
            BooleanError::AmbiguousContact | BooleanError::AmbiguousClassification
        );
    if !(freeform_body && hinted) {
        return FeatureError::Kernel(e.to_string());
    }
    let cause = e.to_string();
    if e.has_user_hint() {
        FeatureError::Kernel(tr!("feature-freeform-prefix", cause = cause.to_string()))
    } else {
        FeatureError::Kernel(tr!("feature-freeform-hint", cause = cause.to_string()))
    }
}

/// Hat der Körper eine Freiformfläche?
pub(crate) fn is_freeform(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| f.surface.kind() == SurfaceKind::Nurbs)
}

/// Rundet oder fast `s` und prüft das Ergebnis; neue Flächen haben noch keine Herkunft.
pub(crate) fn blended(
    doc: &Document,
    kernel: &planora_kernel::AnalyticKernel,
    s: &Solid,
    request: &BlendRequest,
) -> Result<Solid, FeatureError> {
    let blended = kernel.blend(s, request).map_err(|e| blend_error(s, &e))?;
    check_blend_volume(doc, s, &blended)?;
    Ok(blended.solid)
}

/// Hat der Körper Gänge eines modellierten Gewindes?
fn has_turns(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| is_thread_flank(&f.surface, f.tag.as_ref()))
}

/// Meldung einer gescheiterten Verrundung (P11): bei Freiformkörpern und Ursachen aus der Bahn
/// mit dem bekannten Vorsatz, bei modellierten Gewinden mit dem Rat zur Reihenfolge.
fn blend_error(input: &Solid, e: &BlendError) -> FeatureError {
    let limit = matches!(
        e,
        BlendError::SpineLost | BlendError::Unsupported(_) | BlendError::TooExpensive
    );
    if has_turns(input) && limit {
        FeatureError::Kernel(tr!("feature-blend-at-thread", cause = e.to_string()))
    } else if is_freeform(input) && limit {
        FeatureError::Kernel(tr!("feature-freeform-prefix", cause = e.to_string()))
    } else {
        FeatureError::Kernel(e.to_string())
    }
}

/// Volumenprobe einer Verrundung (Spec §4.5, P2) mit der Sehnentoleranz des Dokuments
/// ([`blend_volume_probe`] aus `planora-mesh`; dieselbe Probe gilt für Verbund-Körper der
/// Plug-ins, siehe [`crate::plugin_bodies`]).
pub(crate) fn check_blend_volume(
    doc: &Document,
    input: &Solid,
    blended: &Blended,
) -> Result<(), FeatureError> {
    check_blend_volume_with(doc.chord_tolerance, input, blended)
}

/// Wie [`check_blend_volume`] mit der Sehnentoleranz `chord_tolerance`.
pub(crate) fn check_blend_volume_with(
    chord_tolerance: f64,
    input: &Solid,
    blended: &Blended,
) -> Result<(), FeatureError> {
    match blend_volume_probe(input, blended, chord_tolerance) {
        Ok(true) => Ok(()),
        Ok(false) => Err(FeatureError::ImplausibleBlend),
        Err(e) => Err(FeatureError::Kernel(e.to_string())),
    }
}

/// Grundkörper: Kernel-Ergebnis, verschoben um `origin`, geprüft und markiert.
fn primitive(
    doc: &Document,
    made: Result<Solid, planora_kernel::KernelError>,
    origin: DVec3,
    id: u64,
) -> Result<Computed, FeatureError> {
    let mut solid = made.map_err(|e| FeatureError::Kernel(e.to_string()))?;
    if origin != DVec3::ZERO {
        solid = doc
            .kernel
            .transform(&solid, &DMat4::from_translation(origin))
            .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    }
    finish(doc, solid, id)
}

/// Prüft den Körper mit dem Validator und weist den noch freien Marken die Herkunft zu.
fn finish(doc: &Document, solid: Solid, id: u64) -> Result<Computed, FeatureError> {
    Ok(Computed::bodies(vec![checked(doc, solid, id)?]))
}

/// Wie [`finish`], liefert den einzelnen Körper.
pub(crate) fn checked(doc: &Document, mut solid: Solid, id: u64) -> Result<Solid, FeatureError> {
    doc.kernel
        .validate(&solid)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    solid.assign_origin(id);
    Ok(solid)
}

fn sketch_error(e: planora_sketch::SketchError) -> FeatureError {
    FeatureError::Sketch(e.to_string())
}

/// Berechnete Skizze des Eingangsfeatures einer Extrusion oder Rotation.
pub(crate) fn input_sketch(
    doc: &Document,
    id: crate::model::FeatureId,
) -> Result<&Sketch, FeatureError> {
    doc.sketch_of(id).ok_or_else(|| {
        let name = doc.feature(id).map_or_else(String::new, |f| f.name.clone());
        FeatureError::InvalidInput(tr!("feature-not-sketch", name = name.to_string()))
    })
}

/// Die gewählten Profile der Skizze, zusammengefasst ([`ExtractedProfiles::merged`]): je
/// Gruppe nebeneinanderliegender Flächen ein Profil, geordnet nach der kleinsten Profilnummer.
///
/// `Index(n)` (alte Profilnummer) wird über [`Sketch::migrate_profile_index`] umgerechnet; geht
/// das nicht, gilt das alte Profil selbst (derselbe Körper wie früher). Gibt es auch das nicht,
/// nennt die Meldung die Gründe der abgelehnten Kurvenzüge (etwa eine zu kleine Ellipse), damit
/// die Ursache sichtbar bleibt. Ist ein Verweis verloren, meldet das `feature-profile-lost`.
pub(crate) fn selected_profiles(
    sk: &Sketch,
    sel: &ProfileSel,
) -> Result<Vec<planora_kernel::Profile>, FeatureError> {
    let extracted = sk.profiles();
    match sel {
        ProfileSel::Refs(refs) => match extracted.resolve(refs) {
            Ok(idx) if !idx.is_empty() => Ok(extracted.merged(&idx)),
            _ => Err(FeatureError::InvalidInput(tr!("feature-profile-lost"))),
        },
        ProfileSel::Index(n) => {
            if let Some(idx) = sk
                .migrate_profile_index(*n)
                .and_then(|refs| extracted.resolve(&refs).ok())
                .filter(|idx| !idx.is_empty())
            {
                return Ok(extracted.merged(&idx));
            }
            if let Some(p) = sk.legacy_profiles().profiles.into_iter().nth(*n) {
                return Ok(vec![p]);
            }
            Err(no_profile(&extracted, *n))
        }
        // Flächen rechnen `extrude_build` und `revolve_build` selbst, Kurven nur die dünne
        // Extrusion; hierher kommt nichts davon (Kurven einer Drehung: benannte Ablehnung).
        ProfileSel::Faces(_) => Err(FeatureError::InvalidInput(tr!("feature-profile-lost"))),
        ProfileSel::Curves(_) => Err(FeatureError::InvalidInput(tr!(
            "revolve-profile-curves-unsupported"
        ))),
    }
}

/// Meldung „Profil `n` gibt es nicht“ mit den Gründen der abgelehnten Kurvenzüge.
fn no_profile(extracted: &ExtractedProfiles, n: usize) -> FeatureError {
    let mut reasons: Vec<String> = Vec::new();
    for r in &extracted.rejected {
        let text = r.reason.to_string();
        if !reasons.contains(&text) {
            reasons.push(text);
        }
    }
    FeatureError::InvalidInput(if reasons.is_empty() {
        tr!("feature-no-profile", n = n.to_string())
    } else {
        tr!(
            "feature-no-profile-rejected",
            n = n.to_string(),
            reasons = (reasons.join("; ")).to_string()
        )
    })
}

/// Der Körper `r`, sofern er vor dem Feature sichtbar ist.
pub(crate) fn visible_body<'a>(
    doc: &'a Document,
    visible: &[BodyRef],
    r: BodyRef,
) -> Result<&'a Solid, FeatureError> {
    ensure_not_mesh(doc, r.feature)?;
    let not_found = FeatureError::BodyNotFound {
        feature: r.feature.0,
        index: r.index,
    };
    if !visible.contains(&r) {
        return Err(not_found);
    }
    doc.body(r).ok_or(not_found)
}

/// Volumen über die Tessellierung bei der Sehnentoleranz des Dokuments.
pub(crate) fn volume(doc: &Document, s: &Solid) -> Result<f64, FeatureError> {
    let options = TessellationOptions {
        chord_tolerance: doc.chord_tolerance,
    };
    let mesh = tessellate(s, &options).map_err(|e| FeatureError::Kernel(e.to_string()))?;
    Ok(mass_properties(&mesh).volume)
}

pub(crate) fn check_volume(
    doc: &Document,
    op: BoolOp,
    a: &Solid,
    b: &Solid,
    result: &Solid,
) -> Result<(), FeatureError> {
    // Mit Freiformflächen werden alle drei Körper mit derselben Teilung vernetzt: Der
    // Winkelschritt hängt vom größten Radius des Körpers ab, und die Diagonale einer
    // Freiformfläche macht ihn im Ergebnis feiner als bei einem kleinen Eingangskörper (eine
    // Kugel allein grob, im Ergebnis fein vernetzt: Ergebnis größer als die Summe). Rein
    // analytische Körper: unverändert je Körper.
    if is_freeform(a) || is_freeform(b) {
        let disc = Discretizer::for_solids(&[a, b, result], doc.chord_tolerance);
        let vol = |s: &Solid| -> Result<f64, FeatureError> {
            let mesh =
                tessellate_with(s, &disc).map_err(|e| FeatureError::Kernel(e.to_string()))?;
            Ok(mass_properties(&mesh).volume)
        };
        let (va, vb, v) = (vol(a)?, vol(b)?, vol(result)?);
        return if boolean_volume_plausible(op, va, vb, v, VOLUME_REL_TOL) {
            Ok(())
        } else {
            Err(FeatureError::ImplausibleFreeformResult)
        };
    }
    let (va, vb, v) = (volume(doc, a)?, volume(doc, b)?, volume(doc, result)?);
    if boolean_volume_plausible(op, va, vb, v, VOLUME_REL_TOL) {
        Ok(())
    } else {
        Err(FeatureError::ImplausibleResult)
    }
}

/// Löst eine Skizze mit Formeln; `true`: Ein Versatzmaß ging nur auf, indem die Vorlage mitwanderte.
///
/// Treibt eine Formel ein Versatzmaß, bleibt die Vorlage stehen wie beim Ändern von Hand: Zuerst
/// lösen die übrigen Maße mit dem alten Abstand, sie dürfen die Vorlage bewegen, danach geht jeder
/// Abstand mit festgehaltener Vorlage auf seinen Wert.
fn solve_formulas(sketch: &mut Sketch, sf: &SketchFeature) -> (SolveStatus, bool) {
    let tol = sketch.tolerance().linear;
    let offsets: Vec<(ConstraintId, f64, f64)> = sf
        .formulas
        .keys()
        .filter_map(|&id| {
            let kind = &sketch.constraint(id)?.kind;
            let (from, to) = (sketch.measure(kind)?, kind.length_value()?);
            sketch.offset_hold_points(id)?;
            ((from - to).abs() > tol).then_some((id, from, to))
        })
        .collect();
    if offsets.is_empty() {
        return (solve_formula_values(sketch, sf), false);
    }
    if let Some(held) = solve_offsets_holding(sketch, sf, &offsets) {
        *sketch = held;
        return (SolveStatus::Solved, false);
    }
    let status = solve_formula_values(sketch, sf);
    (status, status == SolveStatus::Solved)
}

/// Die Skizze mit den Versatzmaßen `offsets` (Maß, alter und neuer Wert) und stehender Vorlage.
fn solve_offsets_holding(
    sketch: &Sketch,
    sf: &SketchFeature,
    offsets: &[(ConstraintId, f64, f64)],
) -> Option<Sketch> {
    use planora_sketch::shapes::{folded_over, sweep_crossed_half_turn};
    let tol = sketch.tolerance().linear;
    let mut trial = sketch.clone();
    for &(id, from, _) in offsets {
        trial.set_constraint_value(id, from).ok()?;
    }
    if solve_formula_values(&mut trial, sf) != SolveStatus::Solved {
        return None;
    }
    for &(id, from, to) in offsets {
        let before = trial.clone();
        let hold = trial.offset_hold_points(id)?;
        if before.offset_problem_at(id, to).is_some() {
            return None;
        }
        trial.set_constraint_value(id, to).ok()?;
        trial.prepare_dimension_change(id, to);
        if !trial.solve_holding_in_steps(id, &hold, from, to)
            || trial.solve().status != SolveStatus::Solved
        {
            return None;
        }
        let moved = |p: &PointId| match (before.point_xy(*p), trial.point_xy(*p)) {
            (Ok(a), Ok(b)) => a.distance(b) > tol,
            _ => true,
        };
        if hold.iter().any(moved)
            || folded_over(&before, &trial)
            || sweep_crossed_half_turn(&before, &trial)
        {
            return None;
        }
    }
    Some(trial)
}

/// Löst eine Skizze mit Formeln. Scheitert das direkte Lösen, weil ein neuer Formelwert ein großer
/// Sprung ist, geht es von den bisherigen Werten in Schritten dorthin; gelingt das auch nicht, bleibt
/// es beim Status des direkten Lösens. Gelingt das direkte Lösen, entsteht keine Mehrarbeit.
///
/// Ändert eine Formel einen Radius, geht das wie beim Maß in der Oberfläche: tangentiale Bögen neu
/// legen, wenn es geht, und jedes Ergebnis auf Falten und Bögen über 180° prüfen, gegen den Stand
/// davor. Von diesem Stand gehen auch die Schritte aus. Ohne geänderten Radius gibt es all das nicht.
fn solve_formula_values(sketch: &mut Sketch, sf: &SketchFeature) -> SolveStatus {
    use planora_sketch::shapes::{folded_over, sweep_crossed_half_turn};
    let tol = sketch.tolerance().linear;
    let radius_changes = sf.formulas.keys().any(|&id| {
        sketch.constraint(id).is_some_and(|c| {
            c.kind.is_radius()
                && match (sketch.measure(&c.kind), c.kind.length_value()) {
                    (Some(now), Some(to)) => (now - to).abs() > tol,
                    _ => true,
                }
        })
    });
    let unsolved = radius_changes.then(|| sketch.clone());
    if radius_changes {
        refit_formula_arcs(sketch, sf);
    }
    let folds = |after: &Sketch| {
        unsolved
            .as_ref()
            .is_some_and(|u| folded_over(u, after) || sweep_crossed_half_turn(u, after))
    };
    let mut direct = sketch.solve().status;
    if direct == SolveStatus::Solved {
        if !folds(sketch) {
            return direct;
        }
        // Wie beim Falt-Wächter: In Schritten bleibt die Lage vielleicht.
        direct = SolveStatus::NotConverged;
    }
    if let Some(unsolved) = &unsolved {
        *sketch = unsolved.clone();
    }
    let targets: Vec<_> = sf
        .formulas
        .keys()
        .filter_map(|&id| {
            let kind = &sketch.constraint(id)?.kind;
            let (from, to) = (sketch.measure(kind)?, kind.length_value()?);
            (from != to).then_some((id, from, to))
        })
        .collect();
    if targets.is_empty() {
        return direct;
    }
    let accept = |trial: &Sketch, report: &planora_sketch::SolveReport| {
        report.status == SolveStatus::Solved && !folds(trial)
    };
    match sketch.solve_in_steps(&targets, accept) {
        Some((done, report)) => {
            *sketch = done;
            report.status
        }
        None => direct,
    }
}

/// Setzt tangentiale Bögen vor dem Lösen auf die Lage für ihren neuen Formelradius (siehe
/// [`Sketch::prepare_dimension_change`]). Passt ein Radius nicht zwischen die Nachbarn, kann ein
/// anderes Formelmaß erst Platz schaffen: Dann gehen zuerst die anderen Maße durch den Löser, mit
/// dem alten Radius. Passt er auch dann nicht, bleibt die Skizze, und es entscheidet das normale
/// Lösen.
fn refit_formula_arcs(sketch: &mut Sketch, sf: &SketchFeature) {
    use planora_sketch::DimensionChange;
    let targets: Vec<(ConstraintId, f64)> = sf
        .formulas
        .keys()
        .filter_map(|&id| Some((id, sketch.constraint(id)?.kind.length_value()?)))
        .collect();
    let refused: Vec<(ConstraintId, f64)> = targets
        .into_iter()
        .filter(|&(id, value)| {
            sketch.prepare_dimension_change(id, value) == DimensionChange::DoesNotFit
        })
        .collect();
    if refused.is_empty() {
        return;
    }
    let mut trial = sketch.clone();
    for &(id, _) in &refused {
        let measured = trial.measure_constraint(id);
        if measured.is_none_or(|old| trial.set_constraint_value(id, old).is_err()) {
            return;
        }
    }
    if trial.solve().status != SolveStatus::Solved {
        return;
    }
    for &(id, value) in &refused {
        if trial.set_constraint_value(id, value).is_err()
            || trial.prepare_dimension_change(id, value) == DimensionChange::DoesNotFit
        {
            return;
        }
    }
    *sketch = trial;
}

/// Skizze: Ebene auflösen, Projektionen nachführen, lösen. Eine Projektion, deren Bezug sich
/// nicht mehr auflösen oder nachführen lässt, bleibt wie gespeichert und zählt zur Warnung; nur
/// eine nicht auffindbare Skizzenebene ist ein Fehler. Eine verlorene Kurve behält die Lage aus
/// `previous` (dem letzten berechneten Stand dieses Features), sonst die der Definition.
fn compute_sketch(
    doc: &Document,
    idx: usize,
    sf: &SketchFeature,
    visible: &[BodyRef],
    previous: Option<&Sketch>,
) -> Result<Computed, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = doc.kernel.tolerance;
    if let SketchPlane::OnFace(r) = &sf.plane {
        ensure_not_mesh(doc, FeatureId(r.origin))?;
    }
    for c in &sf.copies {
        for origin in c.source.origins() {
            ensure_not_mesh(doc, origin)?;
        }
    }
    let mut sketch = sf.sketch.clone();
    let base = match &sf.plane {
        SketchPlane::Standard(p) => BaseRef::Standard(*p),
        SketchPlane::OnFace(r) => BaseRef::Face(r),
        SketchPlane::OnPlane(id) => BaseRef::Plane(*id),
        SketchPlane::OnUcs(id, p) => BaseRef::Ucs(*id, *p),
    };
    let (frame, face) = resolve_base_frame(doc, base, &solids, || tr!("feature-face-not-flat"))?;
    let plane = face.map_or_else(|| sf.plane.clone(), SketchPlane::OnFace);
    sketch.set_frame(frame).map_err(sketch_error)?;
    let ctx = crate::include::IncludeCtx {
        doc,
        idx,
        solids: &solids,
        frame: &frame,
        tol: &tol,
    };
    let followed = follow_copies(&mut sketch, sf, &ctx, previous);
    let copies = followed.copies;
    let mut template_moved = false;
    let report = if sf.formulas.is_empty() {
        // Ohne Formeln wird der Lösungsstatus bewusst nicht ausgewertet (wie bisher): eine
        // unterbestimmte oder vom Nutzer ungelöst gelassene Skizze ist gültig.
        sketch.solve()
    } else {
        // Mit Formeln (Plan P12) ist jedes andere Ergebnis als „gelöst“ ein Fehler, auch wenn die
        // Skizze schon vorher ungelöst war: Ein Parameter kann sie still in eine andere Lage
        // kippen lassen, das Modell darf dann nicht still falsch werden. Eine unterbestimmte
        // Skizze gilt als gelöst.
        let (status, moved) = solve_formulas(&mut sketch, sf);
        template_moved = moved;
        match status {
            SolveStatus::Solved => {}
            SolveStatus::Conflicting => {
                return Err(FeatureError::Sketch(tr!("sketch-formula-conflict")));
            }
            SolveStatus::NotConverged => {
                return Err(FeatureError::Sketch(tr!("sketch-formula-unsolvable")));
            }
        }
        // Der Bericht für das Schloss: Das zweite Lösen kommt aus dem Zwischenspeicher.
        sketch.solve()
    };
    let locked = sketch.is_locked(&report);
    let mut warning = sketch_warning(&followed.counts, &sketch);
    if template_moved {
        let line = tr!("feature-sketch-offset-moved");
        warning = Some(warning.map_or_else(|| line.clone(), |w| format!("{w}\n{line}")));
    }
    // Parameter im Text (Skizzen 11b): Unbekannte Namen bleiben wörtlich stehen und warnen, der
    // Status bleibt Ok. Ersetzt wird in `Document::reshape_texts`.
    // Den `ParamScope` nur für Skizzen mit Text bauen (Skizzen 12, Task 12).
    let unknown = if sketch.texts().next().is_some() {
        crate::text_refs::unknown_names(&sketch, &doc.param_scope())
    } else {
        Vec::new()
    };
    if !unknown.is_empty() {
        let line = tr!(
            "feature-sketch-text-param-unknown",
            names = unknown.join(", ")
        );
        warning = Some(match warning {
            Some(w) => format!("{w}\n{line}"),
            None => line,
        });
    }
    Ok(Computed {
        locked,
        lost: followed.lost,
        bodies: Vec::new(),
        sketch: Some(sketch),
        hints: Some(SketchHints { plane, copies }),
        warning,
        ..Computed::default()
    })
}

/// Zählstände der Nachführung für die Warnung (siehe [`follow_copies`]).
#[derive(Clone, Copy, Debug, Default)]
struct CopyCounts {
    /// Kopien mit verlorenem Bezug.
    lost: usize,
    /// Kopien einer Quelle, die eine andere Stückzahl ergab („Bezug passt nicht mehr“).
    mismatch: usize,
    /// Beim Nachführen einbezogener Geometrie entfallene Abhängigkeiten des Benutzers.
    removed: usize,
    /// Kopien, deren Neuberechnung die Zeitgrenze überschritt (Lage bleibt, Spec 10).
    too_slow: usize,
}

/// Nachgeführte Kopien (in der Reihenfolge der Definition), die Zählstände und die Ziele der
/// Kopien mit verlorenem Bezug (in der Reihenfolge der Kopien, eins je `counts.lost`).
struct Followed {
    copies: Vec<EdgeCopy>,
    counts: CopyCounts,
    lost: Vec<crate::model::CopyTarget>,
    /// Ziele, die nicht gefolgt sind, ohne verloren zu sein: andere Stückzahl der Quelle oder
    /// Zeitgrenze (Skizzen 11b, Task 16: „Neu verknüpfen“ lehnt auch das ab).
    unfollowed: Vec<crate::model::CopyTarget>,
}

/// Führt alle Kopien der Skizze nach. Die alten Arten (Kante, Schnitt, Silhouette) einzeln wie
/// bisher; die Arten aus Skizzen 10 als Gruppen gleicher Herkunft: Die Stücke einer Quelle
/// werden zusammen neu gerechnet und folgen der Reihe nach ([`EdgeCopy::piece`]); vom Benutzer
/// gelöschte Stücke bleiben gelöscht. Ergibt die Quelle eine andere Stückzahl als gespeichert
/// ([`EdgeCopy::of`]), bleiben alle Kopien der Gruppe stehen (Abhängigkeiten und Maße
/// bleiben erhalten) und zählen zu „Bezug passt nicht mehr“ (Spec 10). Eine Kopie mit verlorenem
/// Bezug behält die Lage aus `previous`; ihr Verweis bleibt wie gespeichert. Überschreitet die
/// Rechnung („Auf Fläche projizieren“, „Schnittkurve“) die Zeitgrenze, bleibt die Lage ebenso,
/// und die Skizze warnt (Spec 10, im selben Weg ohne eigenen Hintergrundfaden).
fn follow_copies(
    sketch: &mut Sketch,
    sf: &SketchFeature,
    ctx: &crate::include::IncludeCtx<'_>,
    previous: Option<&Sketch>,
) -> Followed {
    let n = sf.copies.len();
    let mut out: Vec<EdgeCopy> = sf.copies.clone();
    let mut done = vec![false; n];
    // Kopien mit verlorenem Bezug; die Ziele folgen am Ende in der Reihenfolge der Kopien.
    let mut lost = vec![false; n];
    let mut unfollowed = vec![false; n];
    let mut counts = CopyCounts::default();
    for i in 0..n {
        if done[i] {
            continue;
        }
        let c = &sf.copies[i];
        if !c.source.is_3d_kind() {
            done[i] = true;
            match follow_copy(sketch, c, ctx.solids, ctx.frame, ctx.tol) {
                Some(updated) => out[i] = updated,
                None => {
                    // Bezug verloren: Die Kurve bleibt an ihrer zuletzt nachgeführten Lage (gibt
                    // es die Kurve im letzten Stand nicht in derselben Art, an der Lage der
                    // Definition).
                    restore_copy(sketch, c, previous);
                    counts.lost += 1;
                    lost[i] = true;
                }
            }
            continue;
        }
        // Eine Gruppe: gleiche Herkunft. Nur eine Skizzenkurve teilt sie nach der Art des Ziels
        // (sie kann in derselben Skizze projiziert und geschnitten sein); Projektion und
        // Schnittkurve liefern Kurven und Punkte aus Ecken in einer Rechnung, die nur einmal
        // laufen soll (Gesamtprüfung).
        let by_target = matches!(c.source, CopySource::SketchCurve { .. });
        let group: Vec<usize> = (i..n)
            .filter(|&j| {
                let other = &sf.copies[j];
                !done[j]
                    && other.source == c.source
                    && (!by_target || other.point().is_some() == c.point().is_some())
            })
            .collect();
        for &j in &group {
            done[j] = true;
        }
        let points = c.point().is_some();
        // Gespeicherte Stückzahl der Gruppe (gelöschte Stücke zählen mit); ein Stückindex
        // darüber (beschädigt) hebt sie an, damit jedes Stück einen Platz hat.
        let expected = group
            .iter()
            .map(|&j| (sf.copies[j].piece as usize + 1).max(sf.copies[j].of as usize))
            .max()
            .unwrap_or(0);
        let mut got = crate::include::source_pieces(ctx, &c.source, points, Some(&*sketch));
        // Schnittkurven aus älteren Dateien haben nur einen Schnittast: Sie folgen ihm weiter.
        // Passen beide Rechnungen, gilt die, deren Stücke näher an den gespeicherten liegen.
        if let CopySource::Intersection(spec) = &c.source {
            let group: Vec<&EdgeCopy> = group.iter().map(|&j| &sf.copies[j]).collect();
            let off = |got: &Result<(CopySource, Vec<crate::include::Piece>), _>| match got {
                Ok((_, p)) if p.len() == expected => stored_distance(sketch, ctx.frame, &group, p),
                _ => None,
            };
            let all = off(&got);
            if all.is_none_or(|d| d > SAME_BRANCH_MM)
                && !matches!(got, Err(crate::include::Unfollowed::Lost))
            {
                let nearest = crate::include::nearest_pieces(ctx, spec);
                if off(&nearest).is_some_and(|d| all.is_none_or(|a| d < a)) {
                    got = nearest;
                }
            }
        }
        match got {
            Err(why) => {
                for &j in &group {
                    restore_copy(sketch, &sf.copies[j], previous);
                }
                match why {
                    crate::include::Unfollowed::Lost => {
                        counts.lost += group.len();
                        for &j in &group {
                            lost[j] = true;
                        }
                    }
                    crate::include::Unfollowed::TooSlow => {
                        counts.too_slow += group.len();
                        for &j in &group {
                            unfollowed[j] = true;
                        }
                    }
                }
            }
            Ok((_, pieces)) if pieces.len() != expected => {
                for &j in &group {
                    restore_copy(sketch, &sf.copies[j], previous);
                }
                counts.mismatch += group.len();
                for &j in &group {
                    unfollowed[j] = true;
                }
            }
            Ok((source, pieces)) => {
                for &j in &group {
                    let copy = &sf.copies[j];
                    match apply_piece(sketch, copy, &pieces[copy.piece as usize]) {
                        Some(removed) => {
                            counts.removed += removed;
                            out[j] = EdgeCopy {
                                source: source.clone(),
                                ..copy.clone()
                            };
                        }
                        None => {
                            restore_copy(sketch, copy, previous);
                            counts.lost += 1;
                            lost[j] = true;
                        }
                    }
                }
            }
        }
    }
    let lost = sf
        .copies
        .iter()
        .zip(&lost)
        .filter(|(_, l)| **l)
        .map(|(c, _)| c.target)
        .collect();
    let unfollowed = sf
        .copies
        .iter()
        .zip(&unfollowed)
        .filter(|(_, u)| **u)
        .map(|(c, _)| c.target)
        .collect();
    Followed {
        copies: out,
        counts,
        lost,
        unfollowed,
    }
}

impl Document {
    /// Führt in einem Entwurf `draft` der Skizze `sketch` (offene Skizze der App) die Kopien mit
    /// den Zielen `targets` nach, genau wie die Neuberechnung (Körper, die vor der Skizze
    /// sichtbar sind; Ebene des Entwurfs). Für „Neu verknüpfen“ in der offenen Skizze
    /// (Skizzen 11a). Die übrigen Kopien bleiben unberührt. Liefert die Ziele, die dabei nicht
    /// gefolgt sind (ihre Lage bleibt die des Entwurfs): Bezug verloren, und seit Skizzen 11b
    /// (Task 16) auch eine andere Stückzahl der Quelle (etwa eine Isokurve ohne Treffer auf der
    /// neuen Fläche) oder die Zeitgrenze.
    pub fn follow_draft_copies(
        &self,
        sketch: FeatureId,
        draft: &mut SketchFeature,
        targets: &[crate::model::CopyTarget],
    ) -> Result<Vec<crate::model::CopyTarget>, FeatureError> {
        let idx = self.index_of(sketch).ok_or(FeatureError::UnknownFeature)?;
        let visible = self.visible_at(idx);
        let solids: Vec<&Solid> = visible.iter().filter_map(|r| self.body(*r)).collect();
        let tol = self.kernel.tolerance;
        let frame = *draft.sketch.frame();
        let ctx = crate::include::IncludeCtx {
            doc: self,
            idx,
            solids: &solids,
            frame: &frame,
            tol: &tol,
        };
        let part = SketchFeature {
            copies: draft
                .copies
                .iter()
                .filter(|c| targets.contains(&c.target))
                .cloned()
                .collect(),
            ..draft.clone()
        };
        let previous = draft.sketch.clone();
        let followed = follow_copies(&mut draft.sketch, &part, &ctx, Some(&previous));
        for updated in followed.copies {
            if let Some(c) = draft.copies.iter_mut().find(|c| c.target == updated.target) {
                *c = updated;
            }
        }
        let mut out = followed.lost;
        out.extend(followed.unfollowed);
        Ok(out)
    }
}

/// Bis zu dieser Summe (mm) gelten die Stücke einer Schnittkurve als die gespeicherten.
const SAME_BRANCH_MM: f64 = 1e-2;

/// Wie weit Anfang, Mitte und Ende der Stücke einer Schnittkurve von den gespeicherten Kurven der
/// Gruppe entfernt sind (Summe). `None`, wenn eine geschlossene Kurve offen würde oder umgekehrt.
fn stored_distance(
    sketch: &Sketch,
    frame: &planora_math::Frame,
    group: &[&EdgeCopy],
    pieces: &[crate::include::Piece],
) -> Option<f64> {
    use crate::include::Piece;
    use planora_sketch::helpers::Included;
    /// Enden näher als das gelten als eines (mm).
    const CLOSED_MM: f64 = 1e-3;
    let mut sum = 0.0;
    for copy in group {
        let (crate::model::CopyTarget::Curve(c), Some(Piece::Include(Included::Spline { curve }))) =
            (copy.target, pieces.get(copy.piece as usize))
        else {
            continue;
        };
        let Some((old, t0, t1)) = sketch.curve_world(c) else {
            continue;
        };
        let (a, b) = curve.domain();
        let old = [t0, 0.5 * (t0 + t1), t1].map(|t| frame.to_local(old.point(t)));
        let new = [a, 0.5 * (a + b), b].map(|t| curve.point(t));
        let closed = |p: &[planora_math::DVec3; 3]| p[0].distance(p[2]) <= CLOSED_MM;
        if closed(&old) != closed(&new) {
            return None;
        }
        sum += old
            .iter()
            .zip(&new)
            .map(|(o, n)| o.distance(*n))
            .sum::<f64>();
    }
    Some(sum)
}

/// Gibt der Kopie ihr neu gerechnetes Stück; geliefert wird die Zahl der dabei entfallenen
/// Abhängigkeiten des Benutzers, `None`, wenn Ziel und Stück nicht zusammenpassen (Art
/// geändert) oder die Skizze das Stück ablehnt (dann bleibt sie unverändert).
fn apply_piece(
    sketch: &mut Sketch,
    copy: &EdgeCopy,
    piece: &crate::include::Piece,
) -> Option<usize> {
    use crate::include::Piece;
    use crate::model::CopyTarget;
    use planora_sketch::helpers::Included;
    match (copy.target, piece) {
        (CopyTarget::Point(p), Piece::Include(Included::Point(at))) => {
            sketch.update_included_point(p, *at).ok()
        }
        (CopyTarget::Curve(c), Piece::Include(g)) if !matches!(g, Included::Point(_)) => {
            sketch.update_included(c, g).ok()
        }
        (CopyTarget::Curve(c), Piece::Project(curve, t0, t1)) => {
            sketch.reproject_curve(c, curve, *t0, *t1).ok().map(|()| 0)
        }
        _ => None,
    }
}

/// Bezug verloren oder Stückzahl abweichend: Das Ziel bekommt die Lage aus `previous` (dem
/// letzten berechneten Stand), sonst bleibt die der Definition. 3D-Kurven gehen über die
/// einbezogene Geometrie ihres letzten Stands, ebene Kurven über
/// [`Sketch::restore_projected_curve`], Punkte über [`Sketch::update_included_point`].
fn restore_copy(sketch: &mut Sketch, copy: &EdgeCopy, previous: Option<&Sketch>) {
    use crate::model::CopyTarget;
    let Some(prev) = previous else {
        return;
    };
    match copy.target {
        CopyTarget::Curve(c) => {
            if prev.is_3d_curve(c) || sketch.is_3d_curve(c) {
                let restored = prev.curve_world(c).and_then(|(curve, t0, t1)| {
                    planora_sketch::helpers::include_curve(prev.frame(), &curve, t0, t1).ok()
                });
                if let Some(g) = restored {
                    let _ = sketch.update_included(c, &g);
                }
            } else {
                let _ = sketch.restore_projected_curve(c, prev);
            }
        }
        CopyTarget::Point(p) => {
            if let Ok(at) = prev.point_xyz(p) {
                let _ = sketch.update_included_point(p, at);
            }
        }
    }
}

/// Die Warnung einer Skizze: verlorene Bezüge von Projektionen, Quellen mit anderer Stückzahl,
/// beim Nachführen entfallene Abhängigkeiten, zu lange Rechnungen, fehlende Schriften und Texte,
/// die sich nicht setzen ließen, je eine Zeile; `None` ohne all das.
fn sketch_warning(counts: &CopyCounts, sketch: &Sketch) -> Option<String> {
    let mut lines = Vec::new();
    if counts.lost > 0 {
        lines.push(tr!("feature-sketch-projection-lost", count = counts.lost));
    }
    if counts.mismatch > 0 {
        lines.push(tr!(
            "feature-sketch-reference-mismatch",
            count = counts.mismatch
        ));
    }
    if counts.removed > 0 {
        lines.push(tr!(
            "feature-sketch-include-constraints-removed",
            count = counts.removed
        ));
    }
    if counts.too_slow > 0 {
        lines.push(tr!(
            "feature-sketch-too-slow",
            count = counts.too_slow,
            seconds = crate::SURFACE_PROJECT_BUDGET.as_secs()
        ));
    }
    lines.extend(text_warning_lines(sketch));
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Die Zeilen der Warnung zu den Texten einer Skizze (Spec C10): je fehlende Schrift eine, dazu
/// eine für Texte, die sich nicht setzen ließen und darum ihre gespeicherten Kurven behalten
/// ([`planora_sketch::text::TextData::is_unset`]). Ein noch nicht gesetzter Text zählt nicht.
pub(crate) fn text_warning_lines(sketch: &Sketch) -> Vec<String> {
    let mut lines: Vec<String> = missing_fonts(sketch)
        .into_iter()
        .map(|(font, count)| tr!("feature-sketch-font-missing", font = font, count = count))
        .collect();
    let unset = sketch.texts().filter(|(_, d)| d.is_unset()).count();
    if unset > 0 {
        lines.push(tr!("feature-sketch-text-unset", count = unset));
    }
    lines
}

/// Die fehlenden Schriften der gesetzten Texte (Spec C10) mit der Anzahl der Texte je Familie, in
/// der Reihenfolge der Texte. Ein noch nicht gesetzter Text zählt nicht (Spec G4: nach dem Laden
/// noch kein Hinweis und keine Warnung).
fn missing_fonts(sketch: &Sketch) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (_, d) in sketch.texts() {
        let Some(name) = d.shape().and_then(|s| s.substituted.as_deref()) else {
            continue;
        };
        match out.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += 1,
            None => out.push((name.to_string(), 1)),
        }
    }
    out
}

/// Führt die projizierte Kurve `c` ihrer Herkunft nach und liefert den Verweis mit neuem
/// Hinweispunkt; `None`, wenn der Bezug verloren ist (nicht gefunden, Art geändert, Stück
/// fehlt, Kurve gelöscht). Dann bleibt die Skizze unverändert.
fn follow_copy(
    sketch: &mut Sketch,
    c: &EdgeCopy,
    solids: &[&Solid],
    frame: &planora_math::Frame,
    tol: &planora_math::Tolerance,
) -> Option<EdgeCopy> {
    let curve = c.curve()?;
    let source = match &c.source {
        CopySource::Edge(e) => {
            let found = resolve_edge(solids, e, tol).ok()?;
            // Wie beim Anlegen (`add_projected_curve`): Schräge Kreisbögen und Ellipsenbögen
            // werden Ellipsenbögen (Skizzen 6). Alte Kantenkopien kennen diese Arten nicht, für
            // sie ist das Ergebnis dasselbe wie mit `reproject_edge`.
            let edge = solids[found.body].edges.get(found.edge)?;
            sketch
                .reproject_curve(curve, &edge.curve, edge.t0, edge.t1)
                .ok()?;
            CopySource::Edge(crate::refs::EdgeRef {
                hint: found.hint,
                ..e.clone()
            })
        }
        CopySource::Section { face, index } | CopySource::Silhouette { face, index } => {
            let section = matches!(c.source, CopySource::Section { .. });
            let found = resolve_face(solids, face, tol).ok()?;
            let solid = solids[found.body];
            let pieces = if section {
                planora_kernel::section_by_plane(solid, frame, Some(&[found.face]), tol)
            } else {
                planora_kernel::silhouette(solid, found.face, frame.z, tol)
            }
            .ok()?;
            let piece = pieces.get(*index)?;
            sketch
                .reproject_curve(curve, &piece.curve, piece.t0, piece.t1)
                .ok()?;
            let face = FaceRef {
                hint: found.hint,
                ..face.clone()
            };
            let index = *index;
            if section {
                CopySource::Section { face, index }
            } else {
                CopySource::Silhouette { face, index }
            }
        }
        // Die Arten aus Skizzen 10 laufen über `follow_copies` in Gruppen.
        _ => return None,
    };
    Some(EdgeCopy {
        source,
        ..c.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Restpunkt 18: Eine Kennung aus einem anderen Körper lässt den Schritt mit Meldung scheitern.
    #[test]
    fn a_foreign_id_fails_the_step_with_a_message() {
        use planora_kernel::Kernel;
        let k = planora_kernel::AnalyticKernel::default();
        let [a, b] = [1.0, 2.0].map(|x| k.make_box(DVec3::splat(x)).unwrap());
        let face = a.faces.iter().next().unwrap().0;
        assert!(without_foreign_ids(|| Ok(a.faces[face].same_sense)).is_ok());
        match without_foreign_ids(|| Ok(b.faces[face].same_sense)) {
            Err(FeatureError::Kernel(text)) => assert!(text.contains("compute.rs"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    /// Nur die Grenzen des Rechners bekommen den Freiform-Hinweis; andere Kernfehler behalten
    /// ihren Text, auch wenn ein Freiformkörper beteiligt ist.
    #[test]
    fn only_limit_errors_get_the_freeform_hint() {
        use planora_kernel::{Profile, ProfileLoop};
        use planora_math::nurbs::NurbsCurve;
        use planora_math::{Frame, Tolerance};
        let tol = Tolerance::default();
        let ellipse = NurbsCurve::elliptic_arc(
            DVec3::ZERO,
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(0.0, 3.0, 0.0),
            0.0,
            std::f64::consts::TAU,
        )
        .unwrap();
        let profile = Profile {
            outer: ProfileLoop::nurbs_loop(ellipse).unwrap(),
            holes: vec![],
        };
        let frame = Frame::from_origin_normal(DVec3::ZERO, DVec3::Z);
        let freeform = planora_kernel::extrude(&profile, &frame, 4.0, &tol).unwrap();
        let plain = planora_kernel::primitives::make_box(DVec3::ONE, &tol).unwrap();
        let text = |a: &Solid, b: &Solid, e: BooleanError| match boolean_error(a, b, &e) {
            FeatureError::Kernel(m) => m,
            other => panic!("{other:?}"),
        };
        let hinted = [
            BooleanError::TooExpensive,
            BooleanError::FreeformLimit(
                "Der Schnitt von Freiformfläche mit Zylinder wird nicht unterstützt: x".into(),
            ),
            BooleanError::AmbiguousContact,
            BooleanError::AmbiguousClassification,
            BooleanError::UnsupportedIntersection {
                a: "Freiformfläche",
                b: "Ebene",
            },
            BooleanError::IntersectionGap {
                a: "Freiformfläche",
                b: "Zylinder",
            },
        ];
        for e in hinted {
            let m = text(&freeform, &plain, e.clone());
            assert!(m.starts_with("Bei Körpern mit Freiformflächen: "), "{m}");
            assert!(m.contains(&e.to_string()), "{m}");
            assert_eq!(m.matches("; bitte ").count(), 1, "genau ein Vorschlag: {m}");
            // Andere Reihenfolge: auch mit Hinweis; rein analytisch: ohne.
            assert!(text(&plain, &freeform, e.clone()).contains("Freiformflächen"));
            assert_eq!(text(&plain, &plain, e.clone()), e.to_string());
        }
        // Grenzen analytischer Wege und Fehler, die keine Grenzen sind: alter Text, auch mit
        // Freiformkörper.
        let plain_kinds = [
            BooleanError::EmptyResult,
            BooleanError::NotClosed,
            BooleanError::InvalidInput("y".into()),
            BooleanError::UnsupportedIntersection {
                a: "Ebene",
                b: "Kegel",
            },
            BooleanError::Unsupported(
                "Der Schnitt von Ebene mit Torus wird nicht unterstützt".into(),
            ),
        ];
        for e in plain_kinds {
            assert_eq!(text(&freeform, &plain, e.clone()), e.to_string());
        }
        // Ein ungültiges Ergebnis nennt keine Kernel-Interna (Handtest 2 Drehen, Befund 2).
        let invalid = BooleanError::ResultInvalid("Kante 14 wird 2-mal verwendet".into());
        for (a, b) in [(&plain, &plain), (&freeform, &plain)] {
            assert_eq!(
                text(a, b, invalid.clone()),
                tr!("feature-boolean-result-invalid")
            );
        }
    }

    #[test]
    fn the_freeform_hint_follows_the_error_kind_in_both_languages() {
        use planora_i18n::{english, german, with_lang};
        use planora_kernel::{Profile, ProfileLoop};
        use planora_math::nurbs::NurbsCurve;
        use planora_math::{Frame, Tolerance};
        let tol = Tolerance::default();
        let ellipse = NurbsCurve::elliptic_arc(
            DVec3::ZERO,
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(0.0, 3.0, 0.0),
            0.0,
            std::f64::consts::TAU,
        )
        .unwrap();
        let profile = Profile {
            outer: ProfileLoop::nurbs_loop(ellipse).unwrap(),
            holes: vec![],
        };
        let frame = Frame::from_origin_normal(DVec3::ZERO, DVec3::Z);
        let freeform = planora_kernel::extrude(&profile, &frame, 4.0, &tol).unwrap();
        let plain = planora_kernel::primitives::make_box(DVec3::ONE, &tol).unwrap();
        let text = |e: &BooleanError| match boolean_error(&freeform, &plain, e) {
            FeatureError::Kernel(m) => m,
            other => panic!("{other:?}"),
        };
        // Mit eigenem Vorschlag in der Ursache: nur der Vorsatz, in jeder Sprache.
        let own = BooleanError::TooExpensive;
        // Ohne Vorschlag: der Vorsatz und der Vorschlag der Bibliothek.
        let bare = BooleanError::AmbiguousContact;
        let de = with_lang(&german(), || (text(&own), text(&bare)));
        let own_de = with_lang(&german(), || own.to_string());
        assert_eq!(de.0, format!("Bei Körpern mit Freiformflächen: {own_de}"));
        assert!(de.1.ends_with("; bitte Lage oder Maße eines Körpers leicht ändern"));
        let en = with_lang(&english(), || (text(&own), text(&bare)));
        let own_en = with_lang(&english(), || own.to_string());
        assert_eq!(en.0, format!("For bodies with freeform faces: {own_en}"));
        assert!(en.1.starts_with("For bodies with freeform faces: "));
        assert!(en.1.ends_with("; please change the position or size of a body slightly"));
    }

    #[test]
    fn huge_numbers_become_an_error_status_instead_of_a_body() {
        use crate::model::FeatureStatus;
        let mut doc = Document::new();
        let a = doc
            .add_feature(
                "A",
                FeatureKind::Box {
                    size: DVec3::splat(1e300),
                    origin: DVec3::new(1e300, 0.0, 0.0),
                },
            )
            .unwrap();
        match &doc.feature(a).unwrap().status {
            FeatureStatus::Error(e) => assert!(e.contains("außerhalb"), "{e}"),
            s => panic!("{s:?}"),
        }
        assert!(doc.visible_bodies().is_empty());
        // Lage allein zu groß, Maß klein
        let b = doc
            .add_feature(
                "B",
                FeatureKind::Sphere {
                    radius: 1.0,
                    origin: DVec3::new(0.0, 2e9, 0.0),
                },
            )
            .unwrap();
        assert!(matches!(
            doc.feature(b).unwrap().status,
            FeatureStatus::Error(_)
        ));
        // Verschieben über die Grenze
        let c = doc
            .add_feature(
                "C",
                FeatureKind::Box {
                    size: DVec3::ONE,
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        let body = BodyRef {
            feature: c,
            index: 0,
        };
        let m = doc
            .add_feature(
                "M",
                FeatureKind::Move {
                    body,
                    delta: DVec3::new(MAX_COORD_MM, 0.0, 0.0),
                },
            )
            .unwrap();
        assert!(
            matches!(doc.feature(m).unwrap().status, FeatureStatus::Error(_)),
            "Ecke bei 1e9 + 1"
        );
        doc.update(m, |k| {
            if let FeatureKind::Move { delta, .. } = k {
                *delta = DVec3::new(f64::MAX, 0.0, 0.0);
            }
        })
        .unwrap();
        assert!(matches!(
            doc.feature(m).unwrap().status,
            FeatureStatus::Error(_)
        ));
        doc.update(m, |k| {
            if let FeatureKind::Move { delta, .. } = k {
                *delta = DVec3::new(5.0, 0.0, 0.0);
            }
        })
        .unwrap();
        assert_eq!(doc.feature(m).unwrap().status, FeatureStatus::Ok);
        doc.check_invariants().unwrap();
    }

    #[test]
    fn an_implausible_boolean_volume_is_reported() {
        let doc = Document::new();
        let big = doc.kernel.make_box(DVec3::splat(4.0)).unwrap();
        let tiny = doc.kernel.make_box(DVec3::splat(1.0)).unwrap();
        // Vereinigung kleiner als jeder Eingangskörper: unplausibel
        let r = check_volume(&doc, BoolOp::Union, &big, &big, &tiny);
        assert_eq!(r, Err(FeatureError::ImplausibleResult));
        assert!(
            FeatureError::ImplausibleResult
                .to_string()
                .contains("unplausibel")
        );
        assert_eq!(check_volume(&doc, BoolOp::Union, &big, &tiny, &big), Ok(()));
    }

    #[test]
    fn the_blend_volume_probe_rejects_a_wrong_estimate() {
        use planora_kernel::blend::topo::{edge_uses, face_name};
        let doc = Document::new();
        let s = doc.kernel.make_box(DVec3::splat(10.0)).unwrap();
        let e = s
            .edges
            .iter()
            .map(|(id, _)| id)
            .find(|&id| {
                let n: Vec<String> = edge_uses(&s, id)
                    .iter()
                    .map(|u| face_name(&s, u.face))
                    .collect();
                n.contains(&"Deckel".to_string()) && n.contains(&"Wand 1".to_string())
            })
            .unwrap();
        let request = BlendRequest {
            edges: vec![BlendEdge {
                edge: e,
                first_face: None,
            }],
            kind: planora_kernel::BlendKind::Fillet { radius: 2.0 },
            tangent_chain: false,
        };
        let mut b = doc.kernel.blend(&s, &request).unwrap();
        assert_eq!(check_blend_volume(&doc, &s, &b), Ok(()));
        b.volume_change = 500.0;
        assert_eq!(
            check_blend_volume(&doc, &s, &b),
            Err(FeatureError::ImplausibleBlend)
        );
    }

    /// Konvexe und konkave Kante zusammen (Review Stufe 2, I1): Abtrag und Zugabe heben sich
    /// auf, die Probe misst ihren Spielraum an der Summe der Beträge. Ein Ergebnis, das um mehr
    /// als `BLEND_REL` mal diese Summe danebenliegt, bleibt unplausibel.
    #[test]
    fn the_blend_volume_probe_uses_the_gross_estimate_for_mixed_edges() {
        use planora_kernel::{Profile, ProfileLoop};
        use planora_math::{DVec2, Frame};
        let doc = Document::new();
        let pts = [
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (4.0, 4.0),
            (4.0, 10.0),
            (0.0, 10.0),
        ]
        .map(|(x, y)| DVec2::new(x, y));
        let profile = Profile {
            outer: ProfileLoop::polygon(&pts).unwrap(),
            holes: vec![],
        };
        let s = doc.kernel.extrude(&profile, &Frame::WORLD, 5.0).unwrap();
        let vertical = |x: f64, y: f64| {
            s.edges
                .iter()
                .find(|(_, e)| {
                    let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
                    let at = |p: DVec3| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9;
                    at(a) && at(b)
                })
                .map(|(id, _)| id)
                .unwrap()
        };
        let request =
            |edges: &[planora_kernel::Id<planora_kernel::Edge>], d1: f64, d2: f64| BlendRequest {
                edges: edges
                    .iter()
                    .map(|&edge| BlendEdge {
                        edge,
                        first_face: None,
                    })
                    .collect(),
                kind: planora_kernel::BlendKind::ChamferTwo {
                    distance1: d1,
                    distance2: d2,
                },
                tangent_chain: false,
            };
        let (concave, convex) = (vertical(4.0, 4.0), vertical(10.0, 0.0));
        let mut b = doc
            .kernel
            .blend(&s, &request(&[concave, convex], 0.5, 0.8))
            .unwrap();
        // Je Kante 0,5 · 0,5 · 0,8 · 5 = 1: netto 0, brutto 2.
        assert!(b.volume_change.abs() < 1e-9, "{}", b.volume_change);
        assert!((b.volume_scale - 2.0).abs() < 1e-9, "{}", b.volume_scale);
        assert_eq!(check_blend_volume(&doc, &s, &b), Ok(()));
        // Falscher Körper: nur die konvexe Kante, größer gefast (ΔV = −4).
        b.solid = doc
            .kernel
            .blend(&s, &request(&[convex], 1.0, 1.6))
            .unwrap()
            .solid;
        assert_eq!(
            check_blend_volume(&doc, &s, &b),
            Err(FeatureError::ImplausibleBlend)
        );
    }
}
