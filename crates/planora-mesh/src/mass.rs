use crate::check::is_watertight;
use crate::mesh::Mesh;
use planora_math::{DMat3, DVec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassProperties {
    /// Vorzeichenbehaftetes Volumen; positiv, wenn alle Dreiecke nach außen zeigen.
    pub volume: f64,
    pub surface_area: f64,
    pub centroid: DVec3,
    /// Volumen-Trägheitstensor (Dichte 1) am Schwerpunkt, Deviationsmomente `Ixy = −∫xy dV`.
    pub inertia_cm: DMat3,
    /// Achsparalleler Begrenzungsrahmen der Netzpunkte `(min, max)` (leer: Ursprung).
    pub bbox: (DVec3, DVec3),
    /// Netz geschlossen (jede Kante genau zweimal, gegenläufig): Nur dann bedeuten Volumen,
    /// Schwerpunkt und Trägheit etwas.
    pub closed: bool,
}

/// Abstand, bis zu dem zwei Netzpunkte als derselbe gelten (wie in der App, Millimeter).
const CLOSED_EPS: f64 = 1e-6;

/// Begrenzungsrahmen der Punkte (Ursprung, wenn leer).
fn bounds(points: &[DVec3]) -> (DVec3, DVec3) {
    let Some(first) = points.first() else {
        return (DVec3::ZERO, DVec3::ZERO);
    };
    points
        .iter()
        .fold((*first, *first), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// Volumen, Oberfläche, Schwerpunkt, Trägheitstensor und Rahmen (Divergenzsatz über die
/// Dreiecke: je Dreieck ein Tetraeder mit der Spitze im Bezugspunkt).
///
/// Die Spatprodukte werden relativ zur Mitte des Hüllquaders gebildet, nicht zum Ursprung: Bei
/// kleinen Teilen weit vom Ursprung löschen sich sonst große Summanden gegenseitig aus (ein Teil
/// von 0,05 mm bei 50 000 mm Abstand ergab ein negatives Volumen). Für geschlossene Netze ist das
/// Ergebnis mathematisch dasselbe.
///
/// Zweite Momente je Tetraeder `(0, a, b, c)`: `∫ xᵢ xⱼ dV = V/20 · (aᵢaⱼ + bᵢbⱼ + cᵢcⱼ + sᵢsⱼ)`
/// mit `s = a + b + c`.
pub fn mass_properties(mesh: &Mesh) -> MassProperties {
    let bbox = bounds(&mesh.positions);
    let mid = 0.5 * (bbox.0 + bbox.1);
    let o = if mid.is_finite() { mid } else { DVec3::ZERO };
    let mut volume = 0.0;
    let mut area = 0.0;
    let mut weighted = DVec3::ZERO;
    // ∫ r rᵀ dV relativ zu `o`
    let mut second = DMat3::ZERO;
    for t in mesh.indices.as_chunks::<3>().0 {
        let a = mesh.positions[t[0] as usize] - o;
        let b = mesh.positions[t[1] as usize] - o;
        let c = mesh.positions[t[2] as usize] - o;
        let v = a.dot(b.cross(c)) / 6.0;
        volume += v;
        let s = a + b + c;
        weighted += v * s / 4.0;
        second += (outer(a) + outer(b) + outer(c) + outer(s)) * (v / 20.0);
        area += 0.5 * (b - a).cross(c - a).length();
    }
    let (centroid, inertia_cm) = if volume.abs() > 1e-12 {
        let c = weighted / volume;
        let central = second - outer(c) * volume;
        let tr = central.x_axis.x + central.y_axis.y + central.z_axis.z;
        (o + c, DMat3::IDENTITY * tr - central)
    } else {
        (DVec3::ZERO, DMat3::ZERO)
    };
    MassProperties {
        volume,
        surface_area: area,
        centroid,
        inertia_cm,
        bbox,
        closed: !mesh.indices.is_empty() && is_watertight(mesh, CLOSED_EPS),
    }
}

/// `v vᵀ`.
fn outer(v: DVec3) -> DMat3 {
    DMat3::from_cols(v * v.x, v * v.y, v * v.z)
}
