//! Tessellierung: Körper (B-Rep) → Dreiecksnetz, plus Masseneigenschaften und Netzprüfung.

mod check;
mod discretize;
mod inside;
mod mass;
mod mesh;
mod separate;
mod tessellate;
mod trimmed;
mod volume;

pub use check::{check_face_boundaries, is_watertight};
pub use discretize::{Discretizer, MAX_NURBS_DIVISIONS};
pub use inside::{BoundShape, Inside, classify, classify_counted, closest_on_triangle};
pub use mass::{MassProperties, mass_properties};
pub use mesh::{EdgeLine, FaceRange, Mesh, TessellationOptions};
pub use tessellate::{MeshError, tessellate, tessellate_face, tessellate_with};
pub use volume::{
    BLEND_ABS_SLACK, BLEND_REL, BLEND_REL_MIXED, BLEND_SLACK_FACTOR, blend_volume_plausible,
    blend_volume_probe, boolean_volume_plausible, curved_area,
};
