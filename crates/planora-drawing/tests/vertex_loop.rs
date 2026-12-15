//! Eckenschleifen (TP 5a): Die Kante der Länge 0 einer Eckenschleife ergibt keinen Strich, und
//! die Ansicht lässt sich wie gewohnt berechnen.

use planora_drawing::stroke::StrokeOrigin;
use planora_drawing::{DrawBody, ViewKind, compute_view};
use planora_exchange::Progress;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

#[test]
fn a_vertex_loop_draws_no_stroke() {
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let tip = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    let tip = k()
        .transform(&tip, &DMat4::from_translation(DVec3::new(10.0, 5.0, 5.0)))
        .unwrap();
    let s = k().boolean(&cube(10.0), &tip, BoolOp::Union).unwrap();
    let point = s
        .edges
        .iter()
        .find(|(_, e)| e.is_point())
        .map(|(id, _)| id.index())
        .unwrap();
    let bodies = [DrawBody {
        name: "K".into(),
        solid: &s,
    }];
    for kind in [ViewKind::Front, ViewKind::Right, ViewKind::Isometric] {
        let v = compute_view(&bodies, kind, &Progress::new()).unwrap();
        assert!(!v.strokes.is_empty());
        assert!(
            v.strokes
                .iter()
                .all(|st| !matches!(st.origin, StrokeOrigin::Edge { edge, .. } if edge == point))
        );
    }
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

/// Schlitz (TP 5a): Die Berührkante (4 Benutzungen in 3 Flächen) wird gezeichnet; die Ansichten
/// lassen sich berechnen.
#[test]
fn a_slit_edge_is_drawn() {
    for (h, z) in [(5.0, 2.0), (10.0, 5.0)] {
        let s = k()
            .boolean(&cube(10.0), &prism(h, z), BoolOp::Union)
            .unwrap();
        let bodies = [DrawBody {
            name: "K".into(),
            solid: &s,
        }];
        for kind in [ViewKind::Front, ViewKind::Right, ViewKind::Isometric] {
            let v = compute_view(&bodies, kind, &Progress::new()).unwrap();
            assert!(!v.strokes.is_empty());
        }
    }
}
