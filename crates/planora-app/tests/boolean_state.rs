use planora_app::state::*;
use planora_feature::FeatureKind;
use planora_kernel::boolean::BoolOp;
use planora_math::DVec3;

fn state_with_box_and_cylinder() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_cylinder(2.0, 14.0).unwrap();
    s
}

/// Quader mit eigenem Namen genau an `origin` (ohne Platzieren neben den anderen).
fn box_at(s: &mut AppState, name: &str, size: DVec3, origin: DVec3) {
    s.document
        .add_feature(name, FeatureKind::Box { size, origin })
        .unwrap();
    s.refresh();
}

#[test]
fn translating_a_body_moves_bounds_and_scene() {
    let mut s = state_with_box_and_cylinder();
    let before = s.bodies[1].bounds;
    let v = s.scene_version;
    s.move_body(1, DVec3::new(1.0, 2.0, 3.0)).unwrap();
    let after = s.bodies[1].bounds;
    assert!((after.0 - before.0 - DVec3::new(1.0, 2.0, 3.0)).length() < 1e-6);
    assert!(s.scene_version > v);
    assert!(s.move_body(9, DVec3::ZERO).is_err());
}

#[test]
fn boolean_replaces_both_bodies_with_the_result() {
    let mut s = state_with_box_and_cylinder();
    // Zylinder mittig durch den Quader legen
    let b = s.bodies[0].bounds;
    let c = s.bodies[1].bounds;
    let target = DVec3::new(5.0, 5.0, -2.0) + b.0;
    s.move_body(1, target - c.0 - DVec3::new(2.0, 2.0, 0.0))
        .unwrap();
    let f = s.add_boolean(0, 1, BoolOp::Difference).unwrap();
    assert_eq!(s.bodies.len(), 1);
    assert_eq!(s.bodies[0].source.feature, f);
    assert_eq!(s.selected_body, Some(0));
    let vol = s.bodies[0].mass.volume;
    assert!(
        (vol - (1000.0 - std::f64::consts::PI * 4.0 * 10.0)).abs() / 1000.0 < 0.01,
        "{vol}"
    );
    // Seit Task 9 heißen Boolesche Features nach ihrer Art (Brief-Test des Feature-Baums
    // verlangt „Kombinieren 1“); vorher „Abzug N“.
    assert!(s.bodies[0].name.contains("Kombinieren"));
}

#[test]
fn boolean_errors_are_german_messages_and_keep_the_bodies() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let features = s.document.features().len();
    // die Körper liegen nebeneinander: Schneiden ist leer
    let err = s.add_boolean(0, 1, BoolOp::Intersection).unwrap_err();
    assert!(err.to_lowercase().contains("leer"), "{err}");
    assert_eq!(s.bodies.len(), 2);
    assert_eq!(
        s.document.features().len(),
        features,
        "Feature wieder entfernt"
    );
    assert!(
        s.add_boolean(0, 0, BoolOp::Union).is_err(),
        "A und B müssen verschieden sein"
    );
    assert!(s.add_boolean(0, 7, BoolOp::Union).is_err());
}

#[test]
fn cylinder_and_parallel_cone_now_union_exactly() {
    // Ein Kegel, dessen Achse parallel neben der des Zylinders liegt, ergibt ein Flächenpaar
    // mit Raumkurve. Früher kam hier „nicht unterstützt“; seit TP 6 Etappe 2 rechnet der Kernel
    // den Schnitt exakt (wie Fusion, das diese Vereinigung ebenfalls bildet).
    let mut s = AppState::new();
    s.document
        .add_feature(
            "A",
            FeatureKind::Cylinder {
                radius: 2.0,
                height: 10.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.document
        .add_feature(
            "B",
            FeatureKind::Cone {
                radius: 2.0,
                height: 4.0,
                origin: DVec3::new(2.0, 0.0, 3.0),
            },
        )
        .unwrap();
    s.refresh();
    assert_eq!(s.bodies.len(), 2);
    s.add_boolean(0, 1, BoolOp::Union).unwrap();
    assert_eq!(
        s.bodies.len(),
        1,
        "A und B sind zu einem Körper verschmolzen"
    );
    let solid = &s.bodies[0].solid;
    planora_kernel::validate(solid).expect("union must be a valid solid");
    assert!(
        solid
            .faces
            .iter()
            .all(|(_, f)| f.surface.kind() != planora_kernel::SurfaceKind::Nurbs),
        "no freeform face expected"
    );
    assert!(
        solid
            .edges
            .iter()
            .all(|(_, e)| !planora_kernel::curve_is_freeform(&e.curve)),
        "no freeform edge expected"
    );
    // Das Volumen liegt zwischen dem des Zylinders (40 π) und der Summe beider Körper
    // (Zylinder 40 π plus Kegel 16/3 π), weil der Kegel nur zum Teil herausragt.
    let v = planora_mesh::mass_properties(
        &planora_mesh::tessellate(
            solid,
            &planora_mesh::TessellationOptions {
                chord_tolerance: 1e-3,
            },
        )
        .unwrap(),
    )
    .volume;
    let (lo, hi) = (
        40.0 * std::f64::consts::PI,
        (40.0 + 16.0 / 3.0) * std::f64::consts::PI,
    );
    assert!(
        v > lo + 0.5 && v < hi - 0.5,
        "volume {v} not in ({lo}, {hi})"
    );
}

#[test]
fn unsupported_pairs_report_a_clear_message() {
    // Mit den Grundkörpern des Programms lässt sich kein Flächenpaar mehr bauen, das der
    // Kernel als nicht unterstützt ablehnt: Zylinder, Kegel, Kugel und Torus schneidet er in
    // jeder Lage (geprüft mit versetzten Paaren). Der Rest der Kette bleibt hier abgedeckt: Für
    // rein analytische Körper reicht `AppState::add_boolean` den Text des Kernels unverändert
    // weiter (`planora_feature::compute::boolean_error`), also muss dieser Text die Ablehnung
    // klar benennen.
    let err = planora_kernel::BooleanError::UnsupportedIntersection {
        a: "Torus",
        b: "Kegel",
    };
    let text = err.to_string();
    assert!(text.contains("nicht unterstützt"), "{text}");
    assert!(text.contains("Torus") && text.contains("Kegel"), "{text}");
}

// Zusätzliche Tests (über den Brief hinaus): Reihenfolge, Auswahl, unveränderter Zustand bei
// Fehlern, Platzierung „in place“ und Voreinstellungen des Dialogs.

#[test]
fn a_feature_with_an_explicit_origin_keeps_the_position() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let id = s
        .add_feature(
            None,
            FeatureKind::Box {
                size: DVec3::splat(4.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let i = s
        .body_index(planora_feature::BodyRef {
            feature: id,
            index: 0,
        })
        .unwrap();
    assert_eq!(i, 1);
    assert!(
        s.bodies[1].bounds.0.length() < 1e-9,
        "{:?}",
        s.bodies[1].bounds
    );
    assert!((s.bodies[1].bounds.1 - DVec3::splat(4.0)).length() < 1e-9);
}

#[test]
fn boolean_result_takes_the_lower_index_and_is_selected() {
    let mut s = AppState::new();
    box_at(&mut s, "Erster", DVec3::splat(10.0), DVec3::ZERO);
    box_at(&mut s, "Zweiter", DVec3::splat(10.0), DVec3::ZERO);
    box_at(&mut s, "Dritter", DVec3::new(10.0, 10.0, 4.0), DVec3::ZERO);
    // „Dritter“ (Index 2) liegt im unteren Teil von „Zweiter“ (Index 1); A = 2, B = 1.
    s.move_body(2, DVec3::new(0.0, 0.0, -2.0)).unwrap();
    let f = s.add_boolean(2, 1, BoolOp::Intersection).unwrap();
    assert_eq!(s.bodies[1].source.feature, f);
    assert_eq!(s.bodies.len(), 2);
    assert_eq!(s.bodies[0].name, "Erster");
    // Seit Task 9 heißen Boolesche Features nach ihrer Art (Brief-Test des Feature-Baums).
    assert_eq!(s.bodies[1].name, "Kombinieren 1");
    assert_eq!(s.bodies[1].kind, BodyKind::Combined);
    assert_eq!(s.selected_body, Some(1));
    assert!(s.primary_pick().is_none() && s.hover.is_none());
    assert!(
        (s.bodies[1].mass.volume - 200.0).abs() < 1e-6,
        "{}",
        s.bodies[1].mass.volume
    );
    // das Ergebnis bleibt an der Stelle der Eingangskörper
    assert!(
        s.bodies[1].bounds.0.length() < 1e-9,
        "{:?}",
        s.bodies[1].bounds
    );
}

#[test]
fn a_failed_boolean_leaves_the_document_unchanged() {
    let mut s = state_with_box_and_cylinder();
    s.selected_body = Some(1);
    let version = s.scene_version;
    let names: Vec<String> = s.bodies.iter().map(|b| b.name.clone()).collect();
    let features = s.document.features().len();
    assert!(s.add_boolean(0, 1, BoolOp::Intersection).is_err());
    assert_eq!(s.document.features().len(), features);
    assert_eq!(
        s.bodies.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
        names
    );
    assert_eq!(s.selected_body, Some(1));
    assert_eq!(s.scene_version, version);
}

#[test]
fn translate_rejects_non_finite_offsets() {
    let mut s = state_with_box_and_cylinder();
    let before = s.bodies[0].bounds;
    assert!(s.move_body(0, DVec3::new(f64::NAN, 0.0, 0.0)).is_err());
    assert_eq!(s.bodies[0].bounds, before);
}
