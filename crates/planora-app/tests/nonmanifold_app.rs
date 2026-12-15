//! Körper, die sich nur entlang gerader Kanten oder in Punkten berühren (TP 5a), in der App:
//! ein gültiger Körper ohne Hinweis „ungenau“, mit richtigem Volumen; Kollision und Netz.

use planora_app::interference_job::{PairOutcome, check_pair, overlap_threshold};
use planora_app::mass_cache::{MassCache, MassState};
use planora_app::state::*;
use planora_feature::FeatureKind;
use planora_feature::plane_rect::solid_bounds;
use planora_kernel::Solid;
use planora_kernel::boolean::{BoolOp, boolean};
use planora_kernel::primitives::make_box;
use planora_material::Accuracy;
use planora_math::{DMat4, DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

fn box_at(s: &mut AppState, name: &str, origin: DVec3) {
    s.document
        .add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin,
            },
        )
        .unwrap();
    s.refresh();
}

/// App-Zustand mit einem Körper aus zwei 10-mm-Würfeln, die sich in `offset` berühren.
fn united(offset: DVec3) -> AppState {
    let mut s = AppState::new();
    box_at(&mut s, "A", DVec3::ZERO);
    box_at(&mut s, "B", offset);
    s.add_boolean(0, 1, BoolOp::Union).unwrap();
    s
}

fn exact_volume(s: &AppState) -> f64 {
    let key = s.document.body_key(s.bodies[0].source);
    let mut cache = MassCache::default();
    let _ = cache.get(s, key, Accuracy::High);
    cache.settle();
    match cache.get(s, key, Accuracy::High) {
        MassState::Exact(m) => m.volume,
        o => panic!("expected exact mass, got {o:?}"),
    }
}

#[test]
fn nm_body_is_not_inexact() {
    // Kante an Kante und Ecke an Ecke: je ein Körper, Netz dicht, kein Hinweis, Volumen 2000.
    for offset in [DVec3::new(10.0, 10.0, 0.0), DVec3::splat(10.0)] {
        let s = united(offset);
        assert_eq!(s.bodies.len(), 1, "{offset}");
        let b = &s.bodies[0];
        planora_kernel::validate(&b.solid).unwrap();
        assert!(!b.mesh_inexact, "{offset}");
        assert!(s.mesh_note().is_none(), "{:?}", s.mesh_note());
        assert!((b.mass.volume - 2000.0).abs() < 1e-6, "{}", b.mass.volume);
        let v = exact_volume(&s);
        assert!((v - 2000.0).abs() < 1e-6, "{v}");
    }
}

/// Würfel mit der Spitze eines gekippten Würfels in seiner Fläche x = 10 (Eckenschleife).
fn tip_in_face() -> Solid {
    tip_in_face_at(5.0, 5.0)
}

/// Wie [`tip_in_face`], Spitze bei (10, `y`, `z`).
fn tip_in_face_at(y: f64, z: f64) -> Solid {
    use planora_math::DQuat;
    let tol = Tolerance::default();
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let tip = boxed(DVec3::ZERO)
        .transformed(&(DMat4::from_translation(DVec3::new(10.0, y, z)) * DMat4::from_quat(q)))
        .unwrap();
    boolean(&boxed(DVec3::ZERO), &tip, BoolOp::Union, &tol).unwrap()
}

#[test]
fn nm_body_draws_no_zero_length_edge_line() {
    // Die Kante der Länge 0 einer Eckenschleife hat keine Linie, alle Linien sind endlich, und
    // der Körper gilt nicht als ungenau.
    use planora_feature::{NewStepBody, StepShape};
    use std::sync::Arc;
    let solid = tip_in_face();
    assert!(solid.edges.iter().any(|(_, e)| e.is_point()));
    let mut s = AppState::new();
    s.document
        .add_step_bodies(vec![NewStepBody {
            name: "Body".into(),
            shape: Arc::new(StepShape::with_solid("Tip".into(), 1e-6, solid)),
        }])
        .unwrap();
    s.refresh();
    assert_eq!(s.bodies.len(), 1);
    let b = &s.bodies[0];
    assert!(!b.mesh_inexact);
    let mut points = 0;
    for line in &b.mesh.edge_lines {
        assert!(line.points.iter().all(|p| p.is_finite()));
        if b.solid.edges[line.edge].is_point() {
            assert!(line.points.is_empty());
            points += 1;
        }
    }
    assert!(points > 0);
}

/// Kante an Kante: Die Klemmkante hat eine gewöhnliche Linie.
#[test]
fn pinch_edge_has_an_edge_line() {
    let s = united(DVec3::new(10.0, 10.0, 0.0));
    let b = &s.bodies[0];
    let pinch = planora_kernel::topology::nonmanifold_edges(&b.solid);
    assert_eq!(pinch.len(), 1);
    let l = b
        .mesh
        .edge_lines
        .iter()
        .find(|l| l.edge == pinch[0])
        .unwrap();
    assert_eq!(l.points.len(), 2);
}

fn boxed(at: DVec3) -> Solid {
    make_box(DVec3::splat(10.0), &Tolerance::default())
        .unwrap()
        .transformed(&DMat4::from_translation(at))
        .unwrap()
}

fn run(a: &Solid, b: &Solid, contacts: bool) -> PairOutcome {
    let t = overlap_threshold(solid_bounds(a).unwrap(), solid_bounds(b).unwrap());
    check_pair(a, b, contacts, 1e-9, t, &AtomicBool::new(false))
        .expect("not cancelled")
        .outcome
}

#[test]
fn interference_of_edge_touching_boxes_is_contact_not_overlap() {
    let a = boxed(DVec3::ZERO);
    for at in [DVec3::new(10.0, 10.0, 0.0), DVec3::splat(10.0)] {
        let b = boxed(at);
        assert!(matches!(run(&a, &b, false), PairOutcome::Clear), "{at}");
        // Mit der Option „Berührende Flächen“: Kante an Kante und Ecke an Ecke haben keine
        // gemeinsame Fläche, das Paar bleibt frei.
        let o = run(&a, &b, true);
        assert!(matches!(o, PairOutcome::Clear), "{at}: {o:?}");
    }
}

#[test]
fn interference_with_a_pinch_body_measures_the_overlap() {
    // Ein Körper mit Klemmkante gegen einen Quader, der beide Würfel um 1 mm anschneidet.
    let pinch = boolean(
        &boxed(DVec3::ZERO),
        &boxed(DVec3::new(10.0, 10.0, 0.0)),
        BoolOp::Union,
        &Tolerance::default(),
    )
    .unwrap();
    let slab = make_box(DVec3::new(30.0, 30.0, 1.0), &Tolerance::default())
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(-5.0, -5.0, 9.0)))
        .unwrap();
    match run(&pinch, &slab, false) {
        PairOutcome::Overlap { volume, .. } => {
            assert!((volume - 200.0).abs() < 1e-6, "{volume}")
        }
        o => panic!("expected overlap, got {o:?}"),
    }
}

#[test]
fn face_outline_skips_the_vertex_loop() {
    // Messen/Hervorheben einer Fläche mit Eckenschleife: Der Umriss enthält keinen Linienzug der
    // Länge 0 für die Kante der Eckenschleife.
    use planora_app::measure_overlay::element_paths;
    use planora_measure::Element;
    use std::sync::Arc;
    let solid = Arc::new(tip_in_face());
    let (face, _) = solid
        .faces
        .iter()
        .find(|(_, f)| f.inner.iter().any(|l| solid.is_vertex_loop(l)))
        .expect("face with a vertex loop");
    let paths = element_paths(&Element::Face {
        solid: Arc::clone(&solid),
        face,
    });
    assert_eq!(paths.len(), 4, "{paths:?}");
    for p in &paths {
        assert!(p.iter().all(|q| q.is_finite()));
        assert!(
            p.first().unwrap().distance(*p.last().unwrap()) > 1e-6,
            "{p:?}"
        );
    }
}

#[test]
fn face_centroid_ignores_the_vertex_loop() {
    // Die Spitze außerhalb der Mitte darf den Flächenschwerpunkt (aus dem Rand) nicht verschieben.
    use planora_app::measure_topo::face_centroid;
    let solid = tip_in_face_at(2.0, 3.0);
    let (face, _) = solid
        .faces
        .iter()
        .find(|(_, f)| f.inner.iter().any(|l| solid.is_vertex_loop(l)))
        .expect("face with a vertex loop");
    let c = face_centroid(&solid, face).unwrap();
    assert!(c.distance(DVec3::new(10.0, 5.0, 5.0)) < 1e-9, "{c}");
}

/// Quadratisches Prisma (Seite 5, Höhe 5), um 45° um z gedreht, dessen Kante bei (10, 5, 2 … 7)
/// im Inneren der Fläche x = 10 des Würfels liegt (Schlitz).
fn slit_body() -> Solid {
    let tol = Tolerance::default();
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let corner = r.transform_point3(DVec3::new(0.0, 5.0, 0.0));
    let prism = make_box(DVec3::splat(5.0), &tol)
        .unwrap()
        .transformed(&(DMat4::from_translation(DVec3::new(10.0, 5.0, 2.0) - corner) * r))
        .unwrap();
    boolean(&boxed(DVec3::ZERO), &prism, BoolOp::Union, &tol).unwrap()
}

/// App-Zustand mit dem Körper `solid` (als eingelesener Körper) und einer offenen Skizze auf YZ.
fn with_sketch_on_yz(solid: Solid) -> AppState {
    use planora_feature::{NewStepBody, SketchPlane, StandardPlane, StepShape};
    use std::sync::Arc;
    let mut s = AppState::new();
    s.document
        .add_step_bodies(vec![NewStepBody {
            name: "Body".into(),
            shape: Arc::new(StepShape::with_solid("NM".into(), 1e-6, solid)),
        }])
        .unwrap();
    s.refresh();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::YZ))
        .unwrap();
    s.open_sketch(id).unwrap();
    s
}

/// Die Fläche x = 10 des Würfels (Ebene, alle Ecken bei x = 10, mit innerer Schleife).
fn face_x10(s: &AppState) -> planora_kernel::Id<planora_kernel::Face> {
    let solid = &s.bodies[0].solid;
    solid
        .faces
        .iter()
        .find(|(_, f)| !f.inner.is_empty())
        .map(|(id, _)| id)
        .expect("face with an inner loop")
}

#[test]
fn projecting_a_face_with_a_vertex_loop_skips_the_point_edge() {
    let mut s = with_sketch_on_yz(tip_in_face());
    let face = face_x10(&s);
    let n = s
        .project_into_sketch(ProjectTarget::Face(0, face), true)
        .unwrap();
    assert_eq!(n, 4);
    let msg = s.sketch_session.as_ref().unwrap().message_text();
    assert!(msg.is_none(), "{msg:?}");
}

#[test]
fn projecting_a_face_with_a_slit_includes_the_slit_edge() {
    // Die Schlitzkante ist eine echte Kante der Fläche (wie in Fusion), keine Naht.
    let mut s = with_sketch_on_yz(slit_body());
    let face = face_x10(&s);
    let n = s
        .project_into_sketch(ProjectTarget::Face(0, face), true)
        .unwrap();
    assert_eq!(n, 5);
}
