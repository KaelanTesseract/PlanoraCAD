//! Feature-Baum von PlanoraCAD: Datenmodell, stabile Verweise auf Flächen und Kanten,
//! Berechnung und Neuberechnung mit Zwischenspeicher, Änderungsoperationen, Netz-Körper und STEP-Körper.

pub mod ahead;
pub mod align;
mod analyses;
mod appearances;
pub mod axes;
pub mod body_copy;
mod body_ends;
mod body_extent;
pub mod body_scale;
pub mod canvas;
pub mod clearance;
pub mod clipboard;
mod combine;
mod combine_step;
mod compute;
mod cosmetic_thread;
mod dimensions;
mod drawings;
mod edge_comb;
pub mod error;
pub mod expr;
mod extent;
mod extrude_build;
pub mod extrude_options;
mod extrude_thin;
pub mod face_edit;
mod face_move;
mod face_refs;
pub mod formulas;
pub mod georef;
pub mod hole;
mod hole_bodies;
mod hole_build;
pub mod hole_profile;
mod hole_target;
mod hole_thread;
mod hole_wall;
mod include;
pub mod isocurves;
pub mod isoparametric;
mod materials;
mod meshes;
pub mod model;
mod modeled_thread;
mod motion_refs;
mod move_edit;
mod ops;
pub mod params;
mod parts;
mod parts_sheets;
pub mod pattern;
pub mod placement;
pub mod plane_extent;
pub mod plane_rect;
pub mod planes;
pub mod plugin_bodies;
pub mod plugin_codes;
mod plugin_sections;
pub mod points;
mod pull_direction;
pub mod recompute;
pub mod refs;
mod revolve_build;
pub mod revolve_options;
pub mod selection_sets;
pub mod shell;
mod sketch_display;
pub mod sketch_dxf;
pub mod sketch_groups;
mod snapshot;
pub mod split;
pub mod spun_profile;
mod step_bodies;
mod surface_exact;
pub mod surface_project;
mod taper;
pub mod text_refs;
mod thread;
pub mod thread_library;
mod timeline;
pub mod timeline_groups;
pub mod ucs;
mod views;
mod visibility;

pub use align::{
    AlignFrame, AlignKind, AlignRef, align_frame, align_matrix, angle_allowed, check_align_sides,
};
pub use analyses::{
    ANALYSIS_COMB_DEFAULT, ANALYSIS_COMB_SCALE_MIN, ANALYSIS_VALUE_MAX, ANALYSIS_VALUE_MIN,
    AccessSides, AccessibilityDef, Analysis, AnalysisKind, CURVATURE_LIMIT_DEFAULT,
    CURVATURE_SCALE_DEFAULT, CURVATURE_SCALE_MAX, CombAnalysisDef, CombDef, CurvatureDef,
    CurvatureKind, CurvatureStyle, DRAFT_ANGLE_DEFAULT, DRAFT_ANGLE_INPUT_MAX, DRAFT_ANGLE_MAX,
    DRAFT_TOLERANCE_DEFAULT, DRAFT_TOLERANCE_OFFSET_MAX, DraftDef, ISO_COUNT_DEFAULT,
    ISO_COUNT_MAX, ISO_COUNT_MIN, IsocurveDef, MAX_ANALYSES, MAX_ANALYSIS_BODIES,
    MAX_ANALYSIS_EDGES, MAX_ANALYSIS_FACES, MIN_RADIUS_DEFAULT_MM, MinRadiusDef,
    SECTION_DEFAULT_GRAY, SectionColor, SectionDef, SurfaceRef, SurfaceTarget,
    TOOL_RADIUS_DEFAULT_MM, ZEBRA_OPACITY_DEFAULT, ZEBRA_OPACITY_MAX, ZEBRA_REPETITIONS_DEFAULT,
    ZEBRA_REPETITIONS_MAX, ZEBRA_REPETITIONS_MIN, ZebraDef, ZebraDirection, ZebraView,
    analysis_comb_valid, section_axis, section_base_frame, section_face_anchor, section_pivot,
    section_plane,
};
pub use appearances::{
    DocAppearances, FaceAppearance, MAX_DESIGN_APPEARANCES, MAX_FACE_APPEARANCES,
    is_custom_appearance,
};
pub use axes::{
    AxisDef, AxisEdgeRef, AxisFeature, AxisLine, EDGE_AXIS_OVERHANG, ORIGIN_AXIS_SPAN_MM,
    PERP_AT_POINT_AXIS_OVERHANG, PERP_TO_FACE_AXIS_OVERHANG, REVOLVED_AXIS_OVERHANG,
    TWO_FACES_MIN_PER_BOX_EDGE, TWO_PLANES_AXIS_OVERHANG, TWO_POINTS_AXIS_OVERHANG,
    UCS_AXIS_SPAN_MM, compute_axis, construction_axis_before, display_segment, origin_axis_segment,
    ucs_axis_segment,
};
pub use body_copy::{BodyCopy, CopyItem};
pub use body_ends::BodyEnds;
pub use body_extent::{BodyExtent, extent_of};
pub use body_scale::{BodyScale, ScaleFactors};
pub use canvas::{
    CanvasBase, CanvasFeature, CanvasImage, ImageId, MAX_CANVAS_OPACITY, MAX_CANVAS_SCALE,
    MIN_CANVAS_SCALE, image_hash,
};
pub use clipboard::{ClipFormula, ClipSlot, FeatureClip, PasteReport, copy_selection, paste_clip};
#[doc(hidden)]
pub use combine::{combine_runs, one_by_one_for_tests};
pub use combine::{extrude_tool_bounds, extrude_touched_bodies, revolve_axis_geometry, step_tools};
pub use combine_step::{CombineSpec, MAX_COMBINE_TOOLS};
pub use compute::MAX_COORD_MM;
pub use cosmetic_thread::{
    CosmeticThread, LineWall, WallTrim, cosmetic_thread_walls, cosmetic_threads,
};
pub use dimensions::{
    MAX_DECIMALS, MAX_DIM_TEXT_CHARS, MAX_FIT_CHARS, MAX_HINT_MM, MAX_ROLE_CHARS, MAX_TOL_MM,
    resolve_drawing_dimensions, resolve_drawing_dimensions_keyed, resolve_drawing_dimensions_views,
    rest_hidden_dimensions, rest_hidden_section_dimensions,
};
pub use drawings::{
    MAX_DRAWINGS, MAX_NAME_CHARS, MAX_POS_MM, MAX_VIEWS, too_many_balloons, validate_drawing,
};
pub use edge_comb::{curve_comb_piece, edge_comb_piece};
pub use error::{FeatureError, HoleFault};
pub use expr::{
    MAX_COMMENT_CHARS, MAX_FORMULA_CHARS, MAX_FORMULA_DEPTH, MAX_PARAM_NAME_CHARS, MAX_PARAMETERS,
    ParamUnit,
};
pub use extrude_options::{
    BodyOp, ExtendMode, Extent, ExtentTarget, ExtrudeDirection2, ExtrudeOptions, ExtrudeStart,
    Participants, Side2, Thin, WallLocation,
};
pub use extrude_thin::{sketch_path_chain, sketch_tangent_chain};
pub use face_edit::{FacePick, MAX_FACE_PICKS, OffsetFacesSpec, ReplaceFacesSpec, ReplaceWith};
pub use face_move::MoveFacesSpec;
pub use formulas::{
    FieldKey, Formulas, constraint_unit, field_keys, field_label, field_unit, field_value,
    set_field_value,
};
pub use georef::{
    from_edge_ref, from_face_ref, geo_ref_for_edge, geo_ref_for_edge_cached, geo_ref_for_face,
    geo_ref_for_face_cached, resolve_geo, resolve_geo_cached, to_edge_ref, to_face_ref,
};
pub use hole::{
    HoleEdge, HoleExtent, HoleFeature, HoleKey, HolePlacement, HolePoint, HoleTap, HoleTarget,
    KeptPoint, ThreadRange, ThreadSpec,
};
pub use hole_bodies::{checked_participants, default_participants, hole_touched};
pub use hole_build::{HoleAxis, hole_axes, hole_edge_at, hole_edge_feet, hole_tools};
pub use hole_profile::{
    HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile, profile_volume,
};
pub use hole_wall::wall_visits;
pub use include::{axis_piece, included_pieces, projected_point, sketch_curve_points};
pub use isocurves::{
    FaceIso, FaceOutline, IsoError, IsoParams, IsoPiece, IsoUv, face_isocurves, face_outline,
    iso_fractions,
};
pub use isoparametric::IsoDirection;
pub use materials::{
    DocMaterials, MAX_ASSIGNED, MAX_DENSITY, MAX_DESIGN_MATERIALS, MAX_MATERIAL_TEXT_CHARS,
    group_of as material_group_of,
};
pub use meshes::VisibleMesh;
pub use model::{
    AxisId, BlendArt, BodyRef, CopySource, CopyTarget, Document, EdgeCopy, Feature, FeatureId,
    FeatureKind, FeatureStatus, IncludeRef, MAX_CHAMFER_ANGLE_DEG, MAX_MESH_SCALE,
    MIN_CHAMFER_ANGLE_DEG, MIN_MESH_SCALE, MeshId, PlaneId, PointRefId, ProfileSel,
    ROTATION_NORM_TOL, SketchFeature, SketchFormulas, SketchPlane, StandardPlane, TextFormulas,
    VertexRef, include_plane_half, mesh_locked, sketch_source_allowed,
};
pub use move_edit::BodyStep;
pub use ops::{delete_lost_targets, relink_copies};
pub use params::{ParamEdit, ParamId, ParamScope, Parameter};
pub use parts_sheets::{
    follow_page_delete, parts_name_taken, parts_page_name_taken, parts_sheet_exists,
    parts_sheet_rename,
};
pub use placement::{BodyMove, LineRef, Motion, Space};
pub use planora_kernel::blend::topo::role_label;
pub use plugin_bodies::{
    CompoundBuild, DocumentMeshLimitGuard, ExtrudeDirection, MAX_BODY_OPS,
    MAX_DOCUMENT_PLUGIN_MESH_BYTES, MAX_FOLDER_CHARS, MAX_NOTE_CHARS, MAX_PARAMS_BYTES,
    MAX_PROFILE_POINTS, MAX_STEP_BODY_BYTES, MeshTable, NewPluginBody, NewRecipe, PluginBody,
    PluginBodyOp, PluginRecipe, PrebuiltBodies, Probe, RecipeError, UserPose, UserSet,
    apply_mesh_effects, build_recipe, check_compound_recipe, check_mesh_total, check_props,
    check_step_total, document_mesh_limit, limit_document_mesh_for_tests, merge_step_shapes,
    mesh_bytes, prebuild_compounds, probe_recipe, recipe_builds, recipe_shape, rigid_pose,
    step_shape_from_bytes,
};
pub use plugin_sections::{
    MAX_SECTION_BYTES, MAX_SECTIONS_TOTAL_BYTES, PluginSection, SectionData,
};
pub use points::{CenterRef, PointDef, PointFeature, compute_point, curve_center};
pub use pull_direction::{DirectionRef, PullDirection, direction_kind_ok, resolve_direction};
pub use recompute::{RecomputeReport, VisibleBody, recompute_runs};
pub use refs::{
    EdgeRef, FaceRef, RefCache, ResolvedEdge, ResolvedFace, face_probe_calls, first_face,
    resolve_edge, resolve_face,
};
pub use revolve_build::{ROTATION_SIGN, RevolveAxisGeometry};
pub use revolve_options::{
    RevolveAxisRef, RevolveDirection, RevolveExtent, RevolveOptions, RevolveSide2,
};
pub use selection_sets::{
    MAX_SELECTION_SET_NAME_CHARS, SelectionSet, SelectionSetId, SelectionSets, SetItem,
};
pub use shell::{MAX_SHELL_PICKS, ShellDirection, ShellKind, ShellSpec, ShellTarget};
pub use sketch_display::SketchDisplay;
pub use sketch_dxf::{SketchDxfError, SketchDxfOptions, sketch_dxf};
pub use sketch_groups::{GroupItem, SketchGroup, SketchGroupId, SketchGroups};
pub use snapshot::{RestoreKind, Snapshot, SnapshotFeature, mesh_validations};
pub use split::{
    FaceSplitKind, MAX_SPLIT_PICKS, SilhouetteSpec, SplitBodySpec, SplitFaceSpec, SplitTool,
};
pub use spun_profile::{SpunAxis, SpunError, SpunSelection, SpunSpec, spun_profile};
pub use step_bodies::{
    MAX_STEP_TEXT_SUM_BYTES, NewStepBody, StepShape, StepShapeId, StepTextSumLimitGuard,
    limit_step_text_sum_for_tests, step_builds, step_text_megabytes, step_text_sum,
    step_text_sum_limit,
};
pub use taper::{MAX_TAPER_ANGLE_DEG, PartingTool, TaperExtent, TaperSpec, TaperType, taper_chain};
pub use ucs::{
    CurveAt, DirRef, FaceAt, SnapRef, UcsFeature, UcsPart, compute_ucs, face_point_frame, hint_dir,
    snap_frame, snap_frame_cached, ucs_stages,
};
// `ProjectError` bleibt im Modul (`surface_project::ProjectError`), damit es nicht mit
// `planora_project::ProjectError` in Glob-Imports zusammenstößt.
pub use surface_project::{
    CurveSource, DocView, FaceTarget, IntersectTarget, IntersectionSpec, MAX_SURFACE_SAMPLES,
    ProjectType, SURFACE_PROJECT_BUDGET, SurfaceProjection, intersection_curve, project_to_surface,
};
pub use text_refs::has_param_ref;
pub use thread::{ThreadEnd, ThreadFeature, ThreadPart, ThreadWall, thread_end_near, thread_wall};
pub use timeline::{DropGroup, DropTarget, MoveCheck, MoveRefusal, Violation};
pub use timeline_groups::{
    MAX_TIMELINE_GROUP_NAME_CHARS, MAX_TIMELINE_GROUPS, TimelineGroup, TimelineGroupId,
    TimelineGroups,
};
pub use views::{
    CameraMode, HomeView, MAX_NAMED_VIEW_NAME_CHARS, NamedView, NamedViewId, NamedViews, ViewCam,
};
pub use visibility::{HiddenFolders, Isolation, LockedSet, Visibility, origin_part_index};
