//! Querschnittanalyse (10c), Bild B, und Slice der offenen Skizze: Füllung der Schnittflächen. Reine Geometrie ohne GPU; die
//! Pipelines `cap_mark` und `cap_fill` in `gpu.rs` zeichnen damit je geschnittenem Körper.
//!
//! Ablauf je Körper aus [`cap_bodies`]: (1) Markieren: alle Dreiecke des Körpers mit demselben
//! Verwerfen wie die Flächen, ohne Tiefentest und ohne Farb- und Tiefenschreiben, Stencil
//! `Invert`; übrig bleibt eine ungerade Zahl dort, wo die Ebene im Körper liegt. (2) Füllen:
//! [`cap_quad`] mit Tiefentest, Stencil `NotEqual 0`, Pass-Operation `Zero` (setzt für den
//! nächsten Körper zurück), unbeleuchtet in der Schnittfarbe samt Schraffur.

use crate::stroke::SLICE_EPS;
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

/// Ein Körper in den Flächenindizes der Szene ([`crate::SceneData::bodies`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyRange {
    /// Index des Körpers in der Körperliste (wie [`crate::FaceRef::body`]), nicht die Position
    /// in `SceneData::bodies`: leere Netze bekommen keinen Eintrag.
    pub body: usize,
    pub first_index: u32,
    pub index_count: u32,
    /// Hüllquader (kleinste, größte Ecke) der Eckpunkte.
    pub bounds: (Vec3, Vec3),
    /// Körperfarbe ohne Auswahl, Vorauswahl und Flächen-Überschreibungen.
    pub color: [f32; 4],
    /// `false`: Körper, der nur ausgeblendet und nie gefüllt wird (offene oder gekürzt angezeigte
    /// Netzkörper; offene Netze füllten falsch).
    pub cap: bool,
    /// Liegt bei bündigen Flächen vor den anderen Körpern ([`crate::BodyStyle::front`]).
    pub front: bool,
}

/// Farbe der Schnittflächen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SectionFill {
    /// Körperfarbe, abgedunkelt um [`SECTION_DARKEN`].
    FromBody,
    /// Eigene Farbe (sRGB).
    Custom([f32; 3]),
}

impl SectionFill {
    /// Füllfarbe (sRGB) eines Körpers der Farbe `body`.
    pub fn rgb(self, body: [f32; 4]) -> [f32; 3] {
        match self {
            SectionFill::FromBody => [
                body[0] * SECTION_DARKEN,
                body[1] * SECTION_DARKEN,
                body[2] * SECTION_DARKEN,
            ],
            SectionFill::Custom(c) => c,
        }
    }
}

/// Was die Querschnittanalyse dem Viewport mitgibt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionDraw {
    /// Ebene ([`crate::section_plane`]); die ausgeblendete Seite ist fest.
    pub plane: [f32; 4],
    /// Ursprung der Ebene (Welt): Mitte, um die [`cap_quad`] rechnet.
    pub origin: DVec3,
    pub fill: SectionFill,
    /// Schraffur zeigen.
    pub hatch: bool,
}

/// Füllung „Aus Körper“ = Körperfarbe · `SECTION_DARKEN`, damit Schnitt und Außenfläche
/// unterscheidbar bleiben.
pub const SECTION_DARKEN: f32 = 0.82;
/// Schraffur = Füllung · `HATCH_DARKEN`. Muss zu `HATCH_DARKEN` in `shader.wgsl` passen (Test).
pub const HATCH_DARKEN: f32 = 0.70;
/// Abstand der Schraffurlinien in Bildpunkten. Muss zu `shader.wgsl` passen (Test).
pub const HATCH_SPACING_PX: f32 = 8.0;

/// Füllfarbe (sRGB) der Schnittflächen von Slice (Skizzen 12): hellgelb wie in Fusion, dazu die
/// Schraffur in Schwarz.
pub const SLICE_FILL: [f32; 3] = [0.98, 0.94, 0.76];

/// Welcher der beiden Schnitte ein Füllrechteck erzeugt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapCut {
    /// Querschnittanalyse: Schraffur in der abgedunkelten Füllfarbe.
    Section,
    /// Slice der offenen Skizze: Schraffur in Schwarz.
    Slice,
}

/// Positionen in `bodies` der Körper, die einen Füll-Durchgang kosten: `cap == true` und der
/// Hüllquader liegt auf beiden Seiten der Ebene. Eine Berührung innerhalb [`SLICE_EPS`] zählt
/// nicht (dort bleibt der Körper ganz sichtbar oder ist ganz ausgeblendet).
pub fn cap_bodies(bodies: &[BodyRange], plane: [f32; 4]) -> Vec<usize> {
    let n = Vec3::new(plane[0], plane[1], plane[2]);
    bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            if !b.cap {
                return false;
            }
            let (lo, hi) = b.bounds;
            // Kleinster und größter Abstand der Ecken: je Achse die Ecke in bzw. gegen `n`.
            let near = Vec3::select(n.cmpge(Vec3::ZERO), lo, hi);
            let far = Vec3::select(n.cmpge(Vec3::ZERO), hi, lo);
            let min = n.dot(near) + plane[3];
            let max = n.dot(far) + plane[3];
            min < -SLICE_EPS && max > SLICE_EPS
        })
        .map(|(i, _)| i)
        .collect()
}

/// Rechteck (zwei Dreiecke) in der Ebene, das die Projektion des Hüllquaders `bounds` ganz
/// abdeckt. Gerechnet wird um den auf die Ebene gelegten `origin`, in `f64`, damit große
/// Koordinaten die Ecken nicht aus der Ebene runden.
pub fn cap_quad(plane: [f32; 4], origin: DVec3, bounds: (Vec3, Vec3)) -> [[f32; 3]; 6] {
    let n = DVec3::new(plane[0].into(), plane[1].into(), plane[2].into()).normalize();
    let d = f64::from(plane[3]);
    let center = origin - (n.dot(origin) + d) * n;
    let (u, v) = n.any_orthonormal_pair();
    let (lo, hi) = (bounds.0.as_dvec3(), bounds.1.as_dvec3());
    let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for i in 0..8 {
        let c = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        ) - center;
        (u0, u1) = (u0.min(c.dot(u)), u1.max(c.dot(u)));
        (v0, v1) = (v0.min(c.dot(v)), v1.max(c.dot(v)));
    }
    // Etwas Rand, damit Rundung an den Ecken nichts abschneidet.
    let margin = 1e-3 * ((u1 - u0).max(v1 - v0)).max(1.0);
    let (u0, u1, v0, v1) = (u0 - margin, u1 + margin, v0 - margin, v1 + margin);
    let corner = |a: f64, b: f64| {
        let p = center + a * u + b * v;
        [p.x as f32, p.y as f32, p.z as f32]
    };
    let (a, b, c, e) = (
        corner(u0, v0),
        corner(u1, v0),
        corner(u1, v1),
        corner(u0, v1),
    );
    [a, b, c, a, c, e]
}

/// Liegt der Bildpunkt (Mitte bei `x_px`, `y_px`, wie `@builtin(position)`) auf einer
/// Schraffurlinie? Linien unter 45°, Abstand [`HATCH_SPACING_PX`], 1 px breit. `hatch_on` in
/// `shader.wgsl` rechnet dieselbe Formel (Test vergleicht Stichproben).
pub fn hatch_on(x_px: f32, y_px: f32) -> bool {
    let s = (x_px + y_px).floor();
    s - HATCH_SPACING_PX * (s / HATCH_SPACING_PX).floor() < 1.0
}

/// Ecke eines Füllrechtecks für die Pipeline `cap_fill` (`vs_cap` in `shader.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct CapVertex {
    pub position: [f32; 3],
    /// Füllfarbe (sRGB), deckend.
    pub color: [f32; 4],
    /// 1,0 = Schraffur zeigen.
    pub hatch: f32,
    /// 0,0 = [`CapCut::Section`], 1,0 = [`CapCut::Slice`]: Der andere Schnitt verwirft Teile des
    /// Rechtecks, der eigene nie.
    pub slice: f32,
}

/// Füllrechtecke aller Körper aus [`cap_bodies`] (je sechs Ecken, in dieser Reihenfolge) und
/// deren Positionen in `bodies`.
pub fn cap_vertices(
    bodies: &[BodyRange],
    section: &SectionDraw,
    cut: CapCut,
) -> (Vec<CapVertex>, Vec<usize>) {
    let hit = cap_bodies(bodies, section.plane);
    let slice = if cut == CapCut::Slice { 1.0 } else { 0.0 };
    let hatch = if section.hatch { 1.0 } else { 0.0 };
    let mut vertices = Vec::with_capacity(hit.len() * 6);
    for &i in &hit {
        let body = &bodies[i];
        let [r, g, b] = section.fill.rgb(body.color);
        vertices.extend(
            cap_quad(section.plane, section.origin, body.bounds)
                .iter()
                .map(|&position| CapVertex {
                    position,
                    color: [r, g, b, 1.0],
                    hatch,
                    slice,
                }),
        );
    }
    (vertices, hit)
}
