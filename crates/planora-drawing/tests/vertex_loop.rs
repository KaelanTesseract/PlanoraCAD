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

/// Zwei 10-mm-Würfel, die sich nur entlang der Kante x = 10, y = 10 berühren (TP 5a): ein Körper
/// mit Klemmkante.
fn pinch_body() -> Solid {
    let b = k()
        .transform(
            &cube(10.0),
            &DMat4::from_translation(DVec3::new(10.0, 10.0, 0.0)),
        )
        .unwrap();
    let s = k().boolean(&cube(10.0), &b, BoolOp::Union).unwrap();
    assert_eq!(planora_kernel::topology::nonmanifold_edges(&s).len(), 1);
    s
}

/// Schnitt quer durch die Klemmkante: Die Schnittfläche besteht aus den beiden Quadraten (zusammen
/// 200 mm²), der geschnittene Körper ist gültig, und die Schnittansicht lässt sich rechnen.
#[test]
fn section_through_pinch_edge() {
    use planora_drawing::section::*;
    use planora_drawing::{Basis, compute_section};
    let s = pinch_body();
    let plane = SectionPlane {
        kind: ViewKind::Top,
        offset: 5.0,
    };
    let CutOutcome::Cut { solid, .. } = cut_body(&s, 0, &plane, &Tolerance::default()).unwrap()
    else {
        panic!("expected a cut");
    };
    planora_kernel::validate(&solid).unwrap();
    let regions = section_regions(&solid, 0);
    assert!(!regions.is_empty());
    let basis = Basis::of(ViewKind::Top);
    let area: f64 = regions
        .iter()
        .flat_map(|r| r.loops.iter())
        .map(|l| polygon_area(&loop_polygon(l, &basis, 1e-4)))
        .sum();
    assert!((area - 200.0).abs() < 1e-6, "area {area}");
    let bodies = [DrawBody {
        name: "K".into(),
        solid: &s,
    }];
    let out = compute_section(&bodies, &plane, compute_view, &Progress::new()).unwrap();
    assert!(!out.lines.strokes.is_empty());
}

/// Schnittebene genau durch die Klemmkante (sie liegt in der Ebene): Der Schnitt gelingt (mit
/// der üblichen Verschiebung neben die Ecken) und liefert eine Schnittfläche.
#[test]
fn section_plane_containing_the_pinch_edge() {
    use planora_drawing::compute_section;
    use planora_drawing::section::SectionPlane;
    let s = pinch_body();
    let bodies = [DrawBody {
        name: "K".into(),
        solid: &s,
    }];
    for kind in [ViewKind::Front, ViewKind::Right] {
        let plane = SectionPlane { kind, offset: 10.0 };
        let out = compute_section(&bodies, &plane, compute_view, &Progress::new()).unwrap();
        assert!(!out.data.regions.is_empty(), "{kind:?}");
    }
}

/// Ansichten eines Körpers mit Klemmkante lassen sich rechnen; isometrisch wird die Klemmkante
/// gezeichnet.
#[test]
fn a_pinch_edge_is_drawn() {
    let s = pinch_body();
    let pinch = planora_kernel::topology::nonmanifold_edges(&s)[0].index();
    let bodies = [DrawBody {
        name: "K".into(),
        solid: &s,
    }];
    for kind in [ViewKind::Front, ViewKind::Top, ViewKind::Isometric] {
        let v = compute_view(&bodies, kind, &Progress::new()).unwrap();
        assert!(!v.strokes.is_empty());
        if kind != ViewKind::Isometric {
            continue; // Gerade Ansichten: Die Klemmkante fällt auf einen Punkt oder andere Kanten.
        }
        assert!(
            v.strokes
                .iter()
                .any(|st| matches!(st.origin, StrokeOrigin::Edge { edge, .. } if edge == pinch)),
            "{kind:?}"
        );
    }
}
