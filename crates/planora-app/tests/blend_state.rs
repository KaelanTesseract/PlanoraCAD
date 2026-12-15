//! Rundungen und Fasen in der App (Teilprojekt 8, Task 8).

use planora_app::blend_dialog::{ArtChoice, BlendDialog, no_edge};
use planora_app::state::*;
use planora_feature::{BlendArt, FeatureKind};
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{Edge, Id, Solid};
use planora_math::{DVec3, PI};
use planora_render::{EdgeRef, Pick};

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap()
}

fn with_box() -> (AppState, Id<Edge>) {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s.bodies[0].solid, "Deckel", "Wand 1");
    (s, e)
}

#[test]
fn add_blend_replaces_the_body_and_keeps_its_name() {
    let (mut s, e) = with_box();
    let id = s
        .add_blend(0, &[e], BlendArt::Rundung { radius: 2.0 }, true)
        .unwrap();
    assert_eq!(s.bodies.len(), 1);
    assert_eq!(s.bodies[0].name, "Quader 1");
    assert_eq!(s.document.feature(id).unwrap().name, "Rundung 1");
    assert_eq!(s.selected_body, Some(0));
    let want = 1000.0 - (1.0 - PI / 4.0) * 40.0;
    // Sehnentoleranz der App (0,05): Netzfehler der Rundungsfläche etwa 1 mm³.
    assert!(
        (s.bodies[0].mass.volume - want).abs() / want < 3e-3,
        "{}",
        s.bodies[0].mass.volume
    );
    assert!(matches!(
        s.document.feature(id).unwrap().kind,
        FeatureKind::Verrunden { .. }
    ));
}

#[test]
fn a_failing_blend_leaves_the_document_unchanged() {
    let (mut s, e) = with_box();
    let n = s.document.features().len();
    let r = s.add_blend(0, &[e], BlendArt::Rundung { radius: 20.0 }, true);
    let msg = r.unwrap_err();
    assert!(msg.contains("zu groß"), "{msg}");
    assert_eq!(s.document.features().len(), n);
    assert_eq!(s.message.as_deref(), Some(msg.as_str()));
    assert!(
        s.add_blend(5, &[e], BlendArt::Rundung { radius: 1.0 }, true)
            .is_err()
    );
    assert!(
        s.add_blend(0, &[], BlendArt::Rundung { radius: 1.0 }, true)
            .is_err()
    );
    assert_eq!(s.document.features().len(), n);
}

#[test]
fn the_dialog_needs_a_clicked_edge_and_valid_numbers() {
    let (mut s, e) = with_box();
    let mut d = BlendDialog::fillet();
    assert!(d.execute(&mut s), "ohne Kante bleibt das Fenster offen");
    assert_eq!(d.error(), Some(no_edge().text()));
    s.set_selection(Some(Pick::Edge(EdgeRef { body: 0, edge: e })));
    d.first = "abc".into();
    assert!(d.execute(&mut s));
    assert!(d.error().unwrap().contains("Radius"));
    d.first = "2,5".into();
    assert_eq!(d.art_value(), Ok(BlendArt::Rundung { radius: 2.5 }));
    assert!(!d.execute(&mut s), "nach Erfolg schließt das Fenster");
    assert_eq!(s.document.features().len(), 2);
}

#[test]
fn chamfer_choices_read_their_fields() {
    let mut d = BlendDialog::chamfer();
    assert_eq!(d.title(), "Fase");
    d.art = ArtChoice::FaseWinkel;
    d.first = "1".into();
    d.second = "30".into();
    assert_eq!(
        d.art_value(),
        Ok(BlendArt::FaseWinkel {
            abstand: 1.0,
            winkel: 30.0
        })
    );
    d.second = "180".into();
    assert!(d.art_value().unwrap_err().contains("Winkel"));
    d.art = ArtChoice::FaseZwei;
    d.second = "2".into();
    assert_eq!(
        d.art_value(),
        Ok(BlendArt::FaseZwei {
            abstand1: 1.0,
            abstand2: 2.0
        })
    );
    assert_eq!(
        ArtChoice::FaseZwei.fields(),
        ("Abstand 1".to_string(), Some("Abstand 2".to_string()))
    );
}

#[test]
fn the_chamfer_angle_range_is_one_to_179_degrees() {
    // Wie im Kernel (Entscheidung P4, Ruling R-9): 1° bis 179°, Grenzen eingeschlossen.
    let mut d = BlendDialog::chamfer();
    d.art = ArtChoice::FaseWinkel;
    d.first = "1".into();
    for (text, ok) in [
        ("0", false),
        ("0,5", false),
        ("1", true),
        ("45", true),
        ("179", true),
        ("179,5", false),
        ("180", false),
        ("-30", false),
        ("nan", false),
        ("inf", false),
        ("", false),
    ] {
        d.second = text.into();
        let r = d.art_value();
        assert_eq!(r.is_ok(), ok, "{text}: {r:?}");
        if let Err(e) = r {
            assert!(e.contains("zwischen 1° und 179°"), "{e}");
        }
    }
    // Maße: größer als null und im darstellbaren Bereich.
    d.art = ArtChoice::FaseGleich;
    for text in ["0", "-1", "1e300", "inf", "nan", "x"] {
        d.first = text.into();
        assert!(d.art_value().is_err(), "{text}");
    }
}

#[test]
fn a_failing_dialog_keeps_the_window_open_and_shows_the_message() {
    let (mut s, e) = with_box();
    s.set_selection(Some(Pick::Edge(EdgeRef { body: 0, edge: e })));
    let mut d = BlendDialog::fillet();
    d.first = "20".into();
    assert!(d.execute(&mut s));
    assert!(d.error().unwrap().contains("zu groß"));
    assert_eq!(s.document.features().len(), 1);
    assert!(s.message.as_deref().unwrap().contains("zu groß"));
}

/// Handtest 3 K8: Zwei Quader mit Kantenberührung vereinigt, dann scheitert das Verrunden der
/// Klemmkante, danach wird eine ferne Kante verrundet. Der gescheiterte Versuch hinterlässt
/// keinen Rückgängig-Schritt: das zweite Rückgängig nimmt das Vereinigen zurück, kein leeres
/// „Ändern“.
#[test]
fn a_failed_blend_leaves_no_undo_step() {
    use planora_feature::{BodyRef, FeatureId};
    let mut ws =
        planora_app::workspace::Workspace::new(None, planora_project::config::Config::default());
    let tab = ws.active_tab_mut();
    let s = &mut tab.state;
    let quader = |s: &mut AppState, name: &str, origin: DVec3| -> FeatureId {
        let id = s
            .document
            .add_feature(
                name,
                FeatureKind::Box {
                    size: DVec3::new(20.0, 20.0, 10.0),
                    origin,
                },
            )
            .unwrap();
        s.refresh();
        id
    };
    let a = quader(s, "Quader 1", DVec3::ZERO);
    tab.observe_history(false);
    let s = &mut tab.state;
    let b = quader(s, "Quader 2", DVec3::new(20.0, 20.0, 0.0));
    tab.observe_history(false);
    let s = &mut tab.state;
    let body = |f: FeatureId| BodyRef {
        feature: f,
        index: 0,
    };
    let ia = s.body_index(body(a)).unwrap();
    let ib = s.body_index(body(b)).unwrap();
    s.add_boolean(ia, ib, planora_kernel::boolean::BoolOp::Union)
        .unwrap();
    tab.observe_history(false);
    let joined = tab.state.document.features().len();
    let after_join = tab.undo_label();

    let s = &mut tab.state;
    assert_eq!(s.bodies.len(), 1);
    let solid = s.bodies[0].solid.clone();
    let pinch = planora_kernel::topology::nonmanifold_edges(&solid)[0];
    assert!(
        s.add_blend(0, &[pinch], BlendArt::Rundung { radius: 1.0 }, true)
            .is_err()
    );
    tab.observe_history(false);
    assert_eq!(tab.state.document.features().len(), joined);
    assert_eq!(
        tab.undo_label(),
        after_join,
        "kein Schritt durch den Fehlschlag"
    );

    // Ferne Kante: Oberkante von Quader 1 bei y = 0.
    let far = solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let e = &solid.edges[id];
            let (p, q) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            p.y.abs() < 1e-9
                && q.y.abs() < 1e-9
                && (p.z - 10.0).abs() < 1e-9
                && (q.z - 10.0).abs() < 1e-9
        })
        .unwrap();
    tab.state
        .add_blend(0, &[far], BlendArt::Rundung { radius: 1.0 }, true)
        .unwrap();
    tab.observe_history(false);
    tab.undo().unwrap();
    assert_eq!(
        tab.state.document.features().len(),
        joined,
        "Rundung zurück"
    );
    tab.undo().unwrap();
    assert_eq!(
        tab.state.document.features().len(),
        joined - 1,
        "das zweite Rückgängig nimmt das Vereinigen zurück"
    );
}
