//! Schmale, lange Streifen (Rillen einer fremden STEP-Datei, 0,5 × 66 mm): Mit fast quadratischen
//! Rasterzellen bekam jeder über hunderttausend Dreiecke, das ganze Netz 36 Millionen.

use planora_kernel::blend::{BlendEdge, BlendKind, BlendRequest};
use planora_kernel::boolean::BoolOp;
use planora_kernel::{AnalyticKernel, Kernel};
use planora_math::{DMat4, DVec3};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};

/// Leiste 100 × 10 × 10 mit einer Kante R 0,3, an einem Ende schräg geschnitten: Die
/// Verrundung ist ein beschnittener Zylinderstreifen.
#[test]
fn a_narrow_cylinder_strip_stays_coarse_along_its_lines() {
    let k = AnalyticKernel::default();
    let bar = k.make_box(DVec3::new(100.0, 10.0, 10.0)).unwrap();
    let edge = bar
        .edges
        .iter()
        .find(|(_, e)| {
            let (a, b) = (bar.vertices[e.start].point, bar.vertices[e.end].point);
            (a.x - b.x).abs() > 50.0 && a.y > 9.0 && a.z > 9.0
        })
        .map(|(id, _)| id)
        .unwrap();
    let request = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 0.3 },
        tangent_chain: false,
    };
    let round = k.blend(&bar, &request).unwrap().solid;
    let knife = k
        .transform(
            &k.make_box(DVec3::splat(60.0)).unwrap(),
            &(DMat4::from_translation(DVec3::new(90.0, -10.0, -20.0))
                * DMat4::from_rotation_z(-0.4)),
        )
        .unwrap();
    let body = k.boolean(&round, &knife, BoolOp::Difference).unwrap();
    let mesh = |chord_tolerance| {
        let m = tessellate(&body, &TessellationOptions { chord_tolerance }).unwrap();
        (m.indices.len() / 3, mass_properties(&m).volume)
    };
    let (count, volume) = mesh(1e-3);
    // Auch sehr fein bleiben die schrägen Enden genau (die fehlenden Punkte kommen einzeln).
    let (_, fine) = mesh(1e-5);
    assert!(count < 6_000, "{count} Dreiecke");
    // Sehne 0,001 auf 0,47 × 100 mm Streifen: höchstens 0,05 mm³.
    assert!((volume - fine).abs() < 0.05, "{volume} statt {fine}");
}
