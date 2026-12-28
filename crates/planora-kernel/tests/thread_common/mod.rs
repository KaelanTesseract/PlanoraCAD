//! Körper und Vergleich für die Tests der modellierten Gewinde an einer Wand.
#![allow(dead_code)]

use super::face_common::{circle_at, cylinder_r};
use super::shell_common::{extrude_at, minus, rect, volume};
use planora_kernel::thread_form::ThreadForm;
use planora_kernel::*;
use planora_math::{DVec2, Frame, PI, Tolerance};

/// Größen: Spitze, Grund, Flanke, Steigung.
pub const M10: [f64; 4] = [4.925, 4.0705, 4.464, 1.5];
pub const M10_INNER: [f64; 4] = [4.263, 5.099, 4.558, 1.5];
pub const M20: [f64; 4] = [9.86, 8.344, 9.104, 2.5];

pub fn form([crest, root, flank, pitch]: [f64; 4]) -> ThreadForm {
    ThreadForm {
        crest,
        root,
        flank,
        pitch,
        half_angle: 30f64.to_radians(),
        right_handed: true,
    }
}

/// Querschnitt des Gewindekörpers, innen des Kerns.
pub fn area(f: &ThreadForm) -> f64 {
    let (crest, root) = (f.half_width(f.crest), f.half_width(f.root));
    let flanks = (root - crest) * (f.crest.powi(2) + f.crest * f.root + f.root.powi(2)) / 3.0;
    f.crest.powi(2) * crest + f.root.powi(2) * (PI - root) + flanks
}

pub fn disc(r: f64) -> f64 {
    PI * r * r
}

/// Drehkörper um Z durch die Punkte (Radius, Höhe), die Wand trägt eine eigene Marke.
pub fn turned(points: &[(f64, f64)]) -> Solid {
    let p = |&(r, z): &(f64, f64)| DVec2::new(r, z);
    let chain = ProfileLoop {
        start: p(&points[0]),
        segments: points[1..]
            .iter()
            .map(|q| Segment::Line { to: p(q) })
            .collect(),
    };
    revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap()
}

pub fn cylinder(r: f64, z: f64, h: f64) -> Solid {
    circle_at(0.0, 0.0, r, z, h)
}

/// Bolzen M10, Wand auf dem Maß der Spitze.
pub fn bolt(length: f64) -> Solid {
    cylinder(M10[0], 0.0, length)
}

/// Platte 20 × 20 × `h` mit Loch für M10.
pub fn plate(h: f64) -> Solid {
    let block = extrude_at(rect(-10.0, -10.0, 10.0, 10.0), 0.0, h);
    minus(&block, &cylinder(M10_INNER[0], -1.0, h + 2.0))
}

/// Die einzige Zylinderfläche mit dem Radius der Spitze.
pub fn wall(s: &Solid, f: &ThreadForm) -> Id<Face> {
    let walls = cylinder_r(s, f.crest);
    assert_eq!(walls.len(), 1, "Wände {walls:?}");
    walls[0]
}

pub fn assert_sound(s: &Solid, what: &str) {
    validate(s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.01,
    };
    let mesh = planora_mesh::tessellate(s, &options).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        planora_mesh::is_watertight(&mesh, 1e-6),
        "{what}: nicht dicht"
    );
    let (exact, meshed) = (volume(s), mesh_volume(&mesh));
    assert!(
        (exact - meshed).abs() < 0.02 * exact,
        "{what}: Volumen {exact}, Netz {meshed}"
    );
}

pub fn mesh_volume(mesh: &planora_mesh::Mesh) -> f64 {
    let p = |i: u32| mesh.positions[i as usize];
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0)
        .sum()
}

pub fn assert_volume(s: &Solid, want: f64, relative: f64) {
    let got = volume(s);
    assert!(
        (got - want).abs() <= relative * want,
        "Volumen {got}, erwartet {want}"
    );
}

pub fn faces_with_role<'a>(s: &'a Solid, role: &str) -> Vec<&'a Face> {
    s.faces
        .iter()
        .map(|(_, f)| f)
        .filter(|f| f.tag.as_ref().is_some_and(|t| t.role == role))
        .collect()
}

/// Höhe und Richtung (Z der Außennormale) der Flächen `gewinde:ende`, von unten nach oben.
pub fn flat_ends(s: &Solid) -> Vec<(f64, f64)> {
    let mut ends: Vec<_> = faces_with_role(s, "gewinde:ende")
        .into_iter()
        .map(|f| {
            let Surface::Plane { frame } = &f.surface else {
                panic!("Ende nicht eben: {:?}", f.surface);
            };
            let sense = if f.same_sense { 1.0 } else { -1.0 };
            (frame.origin.z, frame.z.z * sense)
        })
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    ends
}

pub fn assert_ends(s: &Solid, want: &[(f64, f64)]) {
    let got = flat_ends(s);
    let same = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| (g.0 - w.0).abs() < 1e-9 && (g.1 - w.1).abs() < 1e-9);
    assert!(same, "Enden {got:?}, erwartet {want:?}");
}
