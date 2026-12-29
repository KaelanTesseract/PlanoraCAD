//! Geometrie-Kernel von PlanoraCAD (B-Rep mit analytischen Flächen und Freiformflächen).

mod affine;
pub mod blend;
pub mod boolean;
pub mod bounds;
pub mod curvature;
pub mod curvature_bound;
mod elliptic;
pub mod error;
pub mod extrude;
pub mod extrude_taper;
pub mod face_merge;
pub mod face_ops;
pub mod face_profile;
pub mod foreign;
pub mod geometry;
pub mod ids;
pub mod kernel;
pub mod lumps;
pub mod mesh_curvature;
pub mod nurbs_surface;
pub mod primitives;
pub mod profile;
pub mod protokoll;
pub mod revolve;
pub mod revolve_chain;
pub mod revolve_offset;
pub mod revolve_sweep;
mod rim;
mod scale;
mod scale_fit;
pub mod thread_form;
pub mod topology;
mod transform;
pub mod validate;

pub use blend::topo::{COPY_ROLE_MARK, base_role, copied_from, copy_role, copy_slot};
pub use blend::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended};
pub use boolean::{
    BoolOp, BooleanError, NURBS_NODE_TOL, SectionError, SectionPartial, SectionPiece,
    edge_probe_point, face_probe_point, section_by_plane, section_by_plane_partial, silhouette,
};
pub use curvature::Curvature;
pub use error::KernelError;
pub use extrude::extrude;
pub use extrude_taper::extrude_tapered;
pub use face_merge::{merge_same_faces, merge_same_faces_at, merge_split_faces_at};
pub use face_profile::planar_face_profile;
pub use foreign::{ForeignId, catch_foreign};
pub use geometry::{
    Curve, CurveKind, Surface, SurfaceKind, UvRect, curve_is_freeform, nurbs_divisions,
};
pub use ids::{Arena, Id};
pub use kernel::{AnalyticKernel, Kernel};
pub use lumps::{gather_lumps, needs_manifold_split, split_into_manifold, split_lumps};
pub use nurbs_surface::NurbsSurfaceData;
pub use profile::{MAX_SAMPLES_PER_ARC, Profile, ProfileLoop, SampledLoop, Segment, segment_end};
pub use revolve::revolve;
pub use revolve_chain::revolve_chain;
pub use revolve_offset::revolve_offset_axis;
pub use revolve_sweep::{axis_profile, revolve_about_line, revolve_sweep};
pub use topology::{Edge, Face, FaceTag, HalfEdge, Loop, Shell, Solid, Vertex};
pub use validate::{
    NURBS_EDGE_TOL, ValidationError, ValidationReport, edge_surface_tol, exact_on_quadrics,
    point_surface_tol, validate, validate_with,
};
