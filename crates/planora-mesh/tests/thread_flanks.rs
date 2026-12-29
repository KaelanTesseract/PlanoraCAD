//! Netze von Gewindeflanken (TP 11 Etappe 3): Kein Dreieck steht gegen seine Flächennormale. STL
//! berechnet die Normale aus dem Umlauf, ein verkehrtes Dreieck ist dort also wirklich verkehrt.

use super::coarse_outline::{
    M3, M3_INNER, M10, M10_INNER, M24, M64, M64_INNER, bolts_with_cutouts, chamfered_bolt,
    cross_drilled, drilled_after_the_thread, mesh, nut, partly_threaded_bolt,
};
use planora_kernel::{Solid, Surface};
use planora_mesh::{Mesh, is_watertight};

const CHORDS: [f64; 4] = [0.5, 0.1, 0.05, 0.01];

/// Fläche (mm²) der Dreiecke, die gegen die Normale ihrer Fläche stehen: auf Freiformflächen und auf
/// den übrigen.
fn inverted(s: &Solid, m: &Mesh) -> [f64; 2] {
    let mut area = [0.0; 2];
    for range in &m.face_ranges {
        let face = &s.faces[range.face];
        let sign = if face.same_sense { 1.0 } else { -1.0 };
        let kind = usize::from(!matches!(face.surface, Surface::Nurbs(_)));
        let first = range.first_index as usize;
        let indices = &m.indices[first..first + range.index_count as usize];
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let uv = t
                .iter()
                .map(|i| m.uvs[*i as usize])
                .sum::<planora_math::DVec2>()
                / 3.0;
            let normal = (b - a).cross(c - a);
            if normal.dot(face.surface.normal(uv.x, uv.y) * sign) < 0.0 {
                area[kind] += 0.5 * normal.length();
            }
        }
    }
    area
}

fn assert_faces_outward(s: &Solid, what: &str) {
    for chord in CHORDS {
        let m = mesh(s, chord).unwrap();
        assert!(is_watertight(&m, 1e-6), "{what}, Sehne {chord}: offen");
        let [flanks, others] = inverted(s, &m);
        assert!(
            flanks <= 1e-6 && others <= 1e-6,
            "{what}, Sehne {chord}: verkehrt {flanks} mm² auf Flanken, {others} mm² sonst"
        );
    }
}

#[test]
fn bolt_triangles_face_outward() {
    for (name, size) in [("M3", M3), ("M10", M10), ("M64", M64)] {
        assert_faces_outward(&chamfered_bolt(size, 3.3, true), &format!("Bolzen {name}"));
        assert_faces_outward(
            &partly_threaded_bolt(size, false),
            &format!("Teil {name} links"),
        );
    }
}

#[test]
fn nut_triangles_face_outward() {
    for (name, size) in [("M3", M3_INNER), ("M10", M10_INNER), ("M64", M64_INNER)] {
        for right in [true, false] {
            assert_faces_outward(&nut(size, right), &format!("Mutter {name}, rechts {right}"));
        }
    }
}

/// Auch an Querloch und Nut; auf den Zylinderstücken dazwischen bleiben an spitzen Ecken höchstens
/// winzige verkehrte Dreiecke.
#[test]
fn cut_flanks_face_outward() {
    for (what, bolt) in bolts_with_cutouts() {
        for chord in CHORDS {
            let [flanks, _] = inverted(&bolt, &mesh(&bolt, chord).unwrap());
            assert!(
                flanks <= 1e-6,
                "{what}, Sehne {chord}: verkehrt {flanks} mm²"
            );
        }
    }
}

/// Der Vernetzer läuft in jeder Ansicht. Vor der Scherung waren es bei Sehne 0,05 81 068 (M10) und
/// 108 112 (M64) Dreiecke, jetzt 30 348 und 24 824.
#[test]
fn view_meshes_stay_small() {
    for (name, size, turns) in [("M10", M10, 8.3), ("M64", M64, 5.3)] {
        let m = mesh(&chamfered_bolt(size, turns, true), 0.05).unwrap();
        let count = m.indices.len() / 3;
        assert!(count <= 40_000, "{name}: {count} Dreiecke");
        assert!(m.inexact_faces.is_empty(), "{name}");
    }
}

/// T-B15: Querlöcher verschiedener Lage und Größe, auf Flanken und auf den Flächen daneben.
#[test]
fn cross_drilled_bolts_face_outward() {
    let mut bad = Vec::new();
    for (name, size) in [("M3", M3), ("M10", M10), ("M24", M24)] {
        for i in 0..4 {
            let bolt = cross_drilled(size, i);
            for chord in CHORDS {
                let m = mesh(&bolt, chord).unwrap();
                assert!(is_watertight(&m, 1e-6), "{name} {i}, Sehne {chord}: offen");
                let [flanks, others] = inverted(&bolt, &m);
                if flanks > 1e-6 || others > 1e-6 {
                    bad.push(format!(
                        "{name} {i}, Sehne {chord}: {flanks:.6} / {others:.6} mm²"
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T-B15, bekannte Grenze: Das Loch streift den Rand einer Flanke, dazwischen bleibt ein Streifen unter
/// 0,001 mm. Die Sehnen seiner beiden Ränder kreuzen sich im Raum, das lässt sich innerhalb der Fläche
/// nicht lösen. Das Netz bleibt geschlossen, und verkehrt steht nur ein Hauch.
#[test]
fn a_hole_grazing_a_flank_leaves_a_trace() {
    let s = drilled_after_the_thread();
    for chord in CHORDS {
        let m = mesh(&s, chord).unwrap();
        assert!(is_watertight(&m, 1e-6), "Sehne {chord}: offen");
        let [flanks, others] = inverted(&s, &m);
        assert!(
            flanks < 3e-4 && others <= 1e-6,
            "Sehne {chord}: {flanks} / {others}"
        );
    }
}
