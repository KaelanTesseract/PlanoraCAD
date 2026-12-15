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

/// Quadratisches Prisma (Seite 5, Höhe `h`), um 45° um z gedreht, Kante bei (10, 5, `z`).
fn prism(h: f64, z: f64) -> Solid {
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let b = k().make_box(DVec3::new(5.0, 5.0, h)).unwrap();
    let c = k().transform(&b, &r).unwrap();
    let corner = r.transform_point3(DVec3::new(0.0, 5.0, 0.0));
    k().transform(
        &c,
        &DMat4::from_translation(DVec3::new(10.0, 5.0, z) - corner),
    )
    .unwrap()
}

/// Schlitze (TP 5a): Die Berührkante liegt im Inneren der Fläche x = 10 (Schlitzschleife) oder
/// läuft vom Rand hinein (Abstecher in der äußeren Schleife). Der Schlitz trägt keine Dreiecke
/// bei; das Netz ist dicht.
#[test]
fn a_slit_adds_nothing_to_the_mesh() {
    for (h, z, vol, area) in [
        (5.0, 2.0, 1125.0, 600.0 + 150.0),
        (10.0, 5.0, 1250.0, 600.0 + 250.0),
    ] {
        let s = k()
            .boolean(&cube(10.0), &prism(h, z), BoolOp::Union)
            .unwrap();
        let m = tessellate(
            &s,
            &TessellationOptions {
                chord_tolerance: 0.001,
            },
        )
        .unwrap();
        assert!(is_watertight(&m, 1e-6));
        check_face_boundaries(&s, &m).unwrap();
        let p = mass_properties(&m);
        assert!((p.volume - vol).abs() < 1e-6, "{}", p.volume);
        assert!((p.surface_area - area).abs() < 1e-6, "{}", p.surface_area);
    }
}

/// Ein Ring aus zwei verschiedenen geraden Kanten zwischen denselben zwei Ecken ist kein Schlitz
/// und umschließt nichts: ein Fehler, kein stilles Weglassen.
#[test]
fn a_two_point_ring_that_is_not_a_slit_is_an_error() {
    let mut s = cube(10.0);
    let fid = s
        .faces
        .iter()
        .find(|(_, f)| matches!(&f.surface, Surface::Plane { frame } if frame.z.x.abs() > 0.99 && (frame.origin.x - 10.0).abs() < 1e-9))
        .unwrap()
        .0;
    let (p, q) = (DVec3::new(10.0, 3.0, 3.0), DVec3::new(10.0, 3.0, 7.0));
    let a = s.add_vertex(p);
    let b = s.add_vertex(q);
    let line = || Curve::Line {
        origin: p,
        dir: DVec3::Z,
    };
    let up = s.add_edge(line(), 0.0, 4.0, a, b);
    let down = s.add_edge(line(), 4.0, 0.0, b, a);
    s.faces[fid].inner.push(Loop {
        half_edges: vec![
            HalfEdge {
                edge: up,
                forward: true,
            },
            HalfEdge {
                edge: down,
                forward: true,
            },
        ],
    });
    assert!(
        tessellate(
            &s,
            &TessellationOptions {
                chord_tolerance: 0.001
            }
        )
        .is_err()
    );
}
