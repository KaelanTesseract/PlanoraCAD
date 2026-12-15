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
