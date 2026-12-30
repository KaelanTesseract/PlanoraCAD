//! Darstellung und Auswahl: Kamera, Picking, Szenendaten. GPU-Anbindung in `gpu`.

pub mod access_map;
pub mod analysis;
mod camera;
mod canvas;
mod cap;
pub mod gpu;
mod grid;
mod moved;
mod overlay;
mod pick;
mod pick_bvh;
pub mod protokoll;
mod scene;
pub mod silhouette;
mod stroke;
mod style;
mod viewcube;
pub mod world_stroke;

pub use camera::{OrbitCamera, Projection};
pub use canvas::{CanvasDraw, CanvasTexture, CanvasVertex, canvas_hit, quad_vertices};
pub use cap::{
    BodyRange, CapCut, CapVertex, HATCH_DARKEN, HATCH_SPACING_PX, SECTION_DARKEN, SLICE_FILL,
    SectionDraw, SectionFill, cap_bodies, cap_quad, cap_vertices, hatch_on,
};
pub use gpu::{ExitMode, analysis_build_running, prepare_exit};
pub use grid::{
    axis_half_length, axis_lines, exact_step, grid_lines, grid_radius, grid_step, line_weight,
};
pub use moved::MovedBodies;
pub use overlay::{OverlayDraw, overlay_edges, overlay_edges_by, overlay_triangles};
pub use pick::{
    EdgeHit, FaceHit, PlaneRect, Ray, edges_near, frontmost, pick_axis, pick_edge, pick_edge_boxed,
    pick_edge_sliced, pick_face, pick_face_indexed, pick_plane, pick_vertex, pick_vertex_boxed,
    pick_vertex_sliced,
};
pub use pick_bvh::{EdgeBoxes, PickBvh};
pub use scene::{
    BodyStyle, EdgeRef, FaceRef, FaceVertex, Highlight, LineVertex, Look, Palette, Pick, SceneData,
    build_scene, build_scene_marked, build_scene_styled, build_scene_view, gloss_value,
};
pub use stroke::{
    Cuts, FACE_SLOPE_SCALE, ORTHO_BIAS_MIN, SLICE_EPS, STROKE_DEPTH_BIAS, STROKE_FEATHER_PX,
    StrokeVertex, StrokeView, ortho_stroke_bias, push_band, push_fill, push_stroke,
    push_stroke_phased, section_plane, slice_cuts, slice_plane, stroke_alpha,
};
pub use style::{HIDDEN_ALPHA, HIDDEN_DASH_PX, HIDDEN_GAP_PX, HiddenEdges, VisualStyle};
pub use viewcube::{
    CubePiece, CubeRegion, INSET, ISO_VIEW, ViewFace, all_regions, cube_pieces_visible,
    current_region, face_text_frame, pieces_hit_test,
};
pub use world_stroke::{
    SEGMENT_CUT_BY_A, SEGMENT_KEEP_CUT, WORLD_CUT_EPS, WorldSegment, WorldStrokeDraw,
    WorldStrokeUniform, WorldStrokes, expand_cpu,
};
