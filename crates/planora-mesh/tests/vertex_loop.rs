//! Eckenschleifen (TP 5a): Die Ecke eines Körpers berührt das Innere einer Fläche des anderen.
//! Die Kante der Länge 0 trägt nichts zum Netz bei; das Netz bleibt geschlossen.

use planora_kernel::*;
use planora_math::*;
use planora_mesh::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

/// Würfel 10 mit Raumdiagonale entlang +x, Ecke (0, 0, 0) bei `p`.
fn corner_first(p: DVec3) -> Solid {
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let c = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    k().transform(&c, &DMat4::from_translation(p)).unwrap()
}

#[test]
fn a_vertex_loop_adds_nothing_to_the_mesh() {
    let s = k()
        .boolean(
            &cube(10.0),
            &corner_first(DVec3::new(10.0, 5.0, 5.0)),
            BoolOp::Union,
        )
        .unwrap();
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| f.inner.iter().any(|l| s.is_vertex_loop(l)))
    );
    let m = tessellate(
        &s,
        &TessellationOptions {
            chord_tolerance: 0.001,
        },
    )
    .unwrap();
    assert!(is_watertight(&m, 1e-6));
    check_face_boundaries(&s, &m).unwrap();
    // Keine Linie für die Kante der Länge 0 (nicht zu sehen, nicht zu fangen).
    let point = s.edges.iter().find(|(_, e)| e.is_point()).unwrap().0;
    assert!(m.edge_lines[point.index()].points.is_empty());
    let p = mass_properties(&m);
    assert!((p.volume - 2000.0).abs() < 1e-6, "{}", p.volume);
    assert!((p.surface_area - 1200.0).abs() < 1e-6, "{}", p.surface_area);
}
