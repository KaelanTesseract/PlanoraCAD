//! Anzeige des Schritts „Schale“ (TP 13 Etappe 1): Eigenschaften, Symbol, Rückgängig-Text.

use planora_app::state::AppState;
use planora_app::{icons, properties, undo_labels};
use planora_feature::{FaceRef, FeatureKind, ShellDirection, ShellKind, ShellSpec, ShellTarget};
use planora_math::{DVec3, Tolerance};

/// Zwei Würfel, der erste mit entfernter erster Fläche.
fn shell(s: &mut AppState, direction: ShellDirection) -> FeatureKind {
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let (a, b) = (s.bodies[0].source, s.bodies[1].source);
    let solid = s.document.body(a).unwrap();
    let id = solid.faces.iter().next().unwrap().0;
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    FeatureKind::Shell(ShellSpec {
        targets: vec![
            ShellTarget {
                body: a,
                faces: vec![face],
            },
            ShellTarget {
                body: b,
                faces: vec![],
            },
        ],
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction,
        inside: 1.5,
        outside: 0.5,
    })
}

#[test]
fn the_properties_show_the_shell_and_only_the_thickness_in_use() {
    let mut s = AppState::new();
    let kind = shell(&mut s, ShellDirection::Inside);
    let rows = properties::parameter_rows(&s, &kind);
    let get = |l: &str| rows.iter().find(|(k, _)| k == l).map(|(_, v)| v.as_str());
    let bodies = format!("{}, {}", s.bodies[0].name, s.bodies[1].name);
    assert_eq!(get("Körper"), Some(bodies.as_str()));
    assert_eq!(get("Flächen"), Some("1"));
    assert_eq!(get("Tangentenkette"), Some("an"));
    assert_eq!(get("Wandungstyp"), Some("Scharfkantige Schale"));
    assert_eq!(get("Innere Dicke"), Some("1,50 mm"));
    assert_eq!(get("Äußere Dicke"), None);
    assert_eq!(get("Richtung"), Some("Innen"));

    let kind = shell(&mut AppState::new(), ShellDirection::Both);
    let rows = properties::parameter_rows(&s, &kind);
    let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Körper",
            "Flächen",
            "Tangentenkette",
            "Wandungstyp",
            "Innere Dicke",
            "Äußere Dicke",
            "Richtung"
        ]
    );
}

#[test]
fn icon_and_undo_text_belong_to_the_shell() {
    let mut s = AppState::new();
    let kind = shell(&mut s, ShellDirection::Inside);
    assert_eq!(icons::FeatureIcon::of(&kind), icons::FeatureIcon::Shell);
    let before = s.document.snapshot();
    s.document.add_feature("Schale 1", kind).unwrap();
    let after = s.document.snapshot();
    assert_eq!(undo_labels::describe_change(&before, &after), "Schale");
}
