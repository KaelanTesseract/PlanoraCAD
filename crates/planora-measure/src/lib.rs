//! Messen (Fusion: Prüfen → Messen): Elemente und genaue Abstände auf der echten Geometrie.

mod angle;
mod closest;
mod coarse;
mod element;
mod elliptic;
mod exact;
mod face_bounds;
mod freeform_extent;
mod mass;
mod recognize;
mod region;
mod rings;
mod section;
mod trim;
mod values;

pub use angle::{
    Center, CirclePair, Direction, angle, center, circle_pair, direction, full_turn, has_direction,
};
pub use closest::{closest, warm};
pub use element::{Cancel, Closest, Element, MeasureError};
pub use mass::{BodyMass, MassError, mass_properties};
pub use section::{
    ContourError, PartialContour, SectionContour, SectionRegion, Seg, contour_from_pieces,
    rings_contain, section_contour, section_contour_partial, section_polylines_for_tests,
};
pub use values::{
    Circle, curve_length, edge_circle, edge_length, face_area, face_circle, face_radius,
    loop_length, mesh_area, profile_area, profile_is_planar, profile_length,
};

/// Gibt den Zwischenspeicher der Grobstücke frei (beim Schließen von Messen), damit die zuletzt
/// gemessenen Körper nicht im Speicher bleiben. Laufende und spätere Messungen bauen sie neu.
pub fn release_cache() {
    coarse::release();
}

/// Nur für Tests: wie oft Grobstücke einer Fläche gebaut wurden, über alle Threads (Treffer im
/// Zwischenspeicher zählen nicht). Zähler und Zwischenspeicher gelten prozessweit: Tests, die den
/// Zuwachs prüfen, brauchen eine eigene Testdatei ohne parallel laufende Messungen.
#[doc(hidden)]
pub fn built_faces_for_tests() -> usize {
    coarse::built_faces()
}

/// Nur für Tests: wie oft eine Fläche für das Grobnetz einzeln vernetzt wurde
/// (`tessellate_face`), über alle Threads. Prozessweit wie [`built_faces_for_tests`].
#[doc(hidden)]
pub fn meshed_faces_for_tests() -> usize {
    coarse::meshed_faces()
}

/// Nur für Tests: `(gerechnete, wiederverwendete)` Lote der genauen Stufe des Abstands, über
/// alle Threads. Prozessweit wie [`built_faces_for_tests`].
#[doc(hidden)]
pub fn foot_stats_for_tests() -> (u64, u64) {
    closest::foot_stats()
}

/// Nur für die Tests: Durchläufe über alle Flächen und gerechnete Stufen gekrümmter Flächen in
/// `mass_properties`, seit Beginn dieses Threads (thread-lokal, andere Tests zählen nicht mit).
#[doc(hidden)]
pub fn mass_counters_for_tests() -> (u64, u64) {
    mass::counters()
}

/// Nur für die Tests: die genauen Punkt-Abstände einzeln aufrufbar.
#[doc(hidden)]
pub mod testing {
    use crate::Closest;
    use planora_kernel::{Curve, Face, Id, Solid};
    use planora_math::DVec3;

    pub fn point_to_face(solid: &Solid, face: Id<Face>, p: DVec3) -> Closest {
        crate::exact::point_to_face(solid, face, p)
    }

    pub fn point_to_curve(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> Closest {
        crate::exact::point_to_curve(curve, t0, t1, p)
    }

    pub fn point_to_triangle(p: DVec3, tri: [DVec3; 3]) -> Closest {
        crate::exact::point_to_triangle(p, tri)
    }
}
