//! Vorauswahl mit mehreren Elementen: Was vor dem Öffnen gewählt war, übernimmt jedes Fenster ganz,
//! nicht nur das zuletzt Angeklickte (wie Fusion).

mod common;

use common::window_rig::*;
use planora_app::blend_dialog::BlendDialog;
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_dialog::ProfileInput;
use planora_app::keymap::Action;
use planora_app::selection::SelectMode;
use planora_feature::{FeatureKind, SketchFeature, SketchPlane, StandardPlane};
use planora_math::{DVec3, Tolerance};
use planora_render::{EdgeRef, FaceRef, Pick};
use planora_sketch::model::Sketch;

/// Die Kanten des Körpers `body` als Auswahl.
fn edges(rig: &mut Rig, body: usize) -> Vec<Pick> {
    let solid = &rig.st().bodies[body].solid;
    let all = solid.edges.iter();
    all.map(|(edge, _)| Pick::Edge(EdgeRef { body, edge }))
        .collect()
}

fn faces(rig: &mut Rig, normals: &[DVec3]) -> Vec<Pick> {
    let s = rig.st();
    let at = |n: &DVec3| FaceRef {
        body: 0,
        face: face(s, 0, *n),
    };
    normals.iter().map(at).map(Pick::Face).collect()
}

fn choose(rig: &mut Rig, picks: &[Pick]) {
    rig.st().apply_selection(picks, SelectMode::Replace);
    assert_eq!(rig.st().selection.items().len(), picks.len());
}

fn blend(rig: &mut Rig) -> BlendDialog {
    rig.tab().blend_dialog.clone().expect("Fenster offen")
}

fn count_text(n: usize) -> String {
    planora_i18n::tr!("blend-chosen-edges", n = n)
}

#[test]
fn fillet_and_chamfer_take_every_preselected_edge() {
    for action in [Action::Fillet, Action::Chamfer] {
        let (mut rig, _) = box_rig();
        let four = edges(&mut rig, 0)[..4].to_vec();
        choose(&mut rig, &four);
        run_action(&mut rig, action);
        let seen = rig.settle();
        assert_eq!(rig.st().marked_edges.len(), 4, "{action:?}");
        assert!(has(&seen, &count_text(4)), "{}", all(&seen));
        // Ab jetzt gilt die Wahl des Fensters: Alles Herausgenommene ist auch nicht mehr gewählt.
        assert!(rig.st().selection.is_empty());
        for p in &four {
            let Pick::Edge(e) = *p else { unreachable!() };
            rig.st().toggle_edge_mark(e);
        }
        let d = blend(&mut rig);
        assert_eq!(d.chosen_edges(rig.st()), None, "alle abgewählt");
        for p in &four {
            let Pick::Edge(e) = *p else { unreachable!() };
            rig.st().toggle_edge_mark(e);
        }
        let mut d = blend(&mut rig);
        assert!(!d.execute(rig.st()), "{:?}", d.error());
        let last = rig.st().document.features().last().unwrap().kind.clone();
        let FeatureKind::Verrunden { edges, .. } = last else {
            panic!("{last:?}");
        };
        assert_eq!(edges.len(), 4);
    }
}

/// Gemessen in Fusion 2707.1.38 (2026-12-30): Eine vorab gewählte Fläche steht als „1 Fläche“ im
/// Fenster und rundet ihre Kanten; einzelne Kanten zählen daneben.
#[test]
fn fillet_and_chamfer_take_a_preselected_face() {
    for action in [Action::Fillet, Action::Chamfer] {
        let (mut rig, _) = box_rig();
        let top = faces(&mut rig, &[DVec3::Z]);
        choose(&mut rig, &top);
        run_action(&mut rig, action);
        let seen = rig.settle();
        let one = planora_i18n::tr!("blend-chosen-faces", n = 1);
        assert!(has(&seen, &one), "{}", all(&seen));
        let marks = rig.st().marked_edges.clone();
        assert_eq!(marks.len(), 4, "{action:?}");
        assert!(rig.st().selection.is_empty());
        // Eine weitere Kante kommt dazu.
        let other = edges(&mut rig, 0)
            .into_iter()
            .find_map(|p| match p {
                Pick::Edge(e) if !marks.contains(&e) => Some(e),
                _ => None,
            })
            .unwrap();
        rig.st().toggle_edge_mark(other);
        let seen = rig.settle();
        let both = planora_i18n::tr!("blend-chosen-faces-edges", faces = one, n = 1);
        assert!(has(&seen, &both), "{}", all(&seen));
        // Fehlt der Fläche eine Kante, zählen die übrigen einzeln.
        rig.st().toggle_edge_mark(marks[0]);
        let seen = rig.settle();
        assert!(has(&seen, &count_text(4)), "{}", all(&seen));
        rig.st().toggle_edge_mark(marks[0]);
        rig.st().toggle_edge_mark(other);
        let mut d = blend(&mut rig);
        assert!(!d.execute(rig.st()), "{:?}", d.error());
        let FeatureKind::Verrunden { edges, .. } =
            rig.st().document.features().last().unwrap().kind.clone()
        else {
            panic!("Verrunden erwartet");
        };
        assert_eq!(edges.len(), 4);
    }
}

/// Eine Rundung gehört zu einem Körper: Die Kanten des zuletzt gewählten gehen hinein, und das
/// Fenster nennt den Grund, statt den Rest still wegzulassen.
#[test]
fn preselected_edges_of_two_bodies_keep_one_body_and_say_so() {
    let (mut rig, _) = box_rig();
    quader(rig.st(), "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    let mut picks = edges(&mut rig, 0)[..2].to_vec();
    picks.extend_from_slice(&edges(&mut rig, 1)[..3]);
    choose(&mut rig, &picks);
    run_action(&mut rig, Action::Fillet);
    let marks = rig.st().marked_edges.clone();
    assert_eq!(marks.len(), 3);
    assert!(marks.iter().all(|m| m.body == 1), "{marks:?}");
    let error = blend(&mut rig).error().expect("Meldung");
    assert!(
        error.contains("Quader 1") && error.contains("Quader 2"),
        "{error}"
    );
    // Der nächste Kantenklick räumt die Meldung weg.
    rig.st().toggle_edge_mark(marks[0]);
    rig.settle();
    assert_eq!(blend(&mut rig).error(), None);
}

#[test]
fn face_windows_take_every_preselected_face() {
    let sides = [DVec3::X, DVec3::Y, DVec3::Z];
    for action in [Action::Shell, Action::Taper, Action::OffsetFace] {
        let (mut rig, _) = box_rig();
        let picks = faces(&mut rig, &sides);
        choose(&mut rig, &picks);
        run_action(&mut rig, action);
        let n: usize = match rig.tab().dialog.as_ref().expect("Fenster offen") {
            CreateDialog::Shell(f) => f.targets().iter().map(|t| t.faces.len()).sum(),
            CreateDialog::Taper(f) => f.picks().iter().map(|p| p.faces.len()).sum(),
            CreateDialog::OffsetFace(f) => f.picks().iter().map(|p| p.faces.len()).sum(),
            _ => panic!("falsches Fenster"),
        };
        assert_eq!(n, 3, "{action:?}");
    }
}

#[test]
fn extrude_and_revolve_take_every_preselected_face() {
    for action in [Action::ExtrudeSketch, Action::RevolveSketch] {
        let (mut rig, _) = box_rig();
        let picks = faces(&mut rig, &[DVec3::X, DVec3::Y, DVec3::Z]);
        choose(&mut rig, &picks);
        run_action(&mut rig, action);
        let profiles = match rig.tab().dialog.as_ref().expect("Fenster offen") {
            CreateDialog::Extrude(f) => f.profiles().clone(),
            CreateDialog::Revolve(f) => f.profiles().clone(),
            _ => panic!("falsches Fenster"),
        };
        let ProfileInput::Faces(v) = profiles else {
            panic!("{action:?}: keine Flächen");
        };
        assert_eq!(v.len(), 3, "{action:?}");
    }
}

#[test]
fn extrude_takes_every_preselected_curve_of_the_sketch() {
    let (mut rig, _) = box_rig();
    let mut sketch = Sketch::new(StandardPlane::XY.frame(), "Skizze", Tolerance::default());
    let mut curves = Vec::new();
    for y in [50.0, 60.0, 70.0] {
        let a = sketch.add_point(0.0, y).unwrap();
        let b = sketch.add_point(20.0, y).unwrap();
        curves.push(sketch.add_line(a, b).unwrap());
    }
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let id = rig.st().document.add_feature("Skizze 1", kind).unwrap();
    rig.st().refresh();
    let picks: Vec<Pick> = curves
        .iter()
        .map(|&curve| Pick::SketchCurve { sketch: id, curve })
        .collect();
    choose(&mut rig, &picks);
    run_action(&mut rig, Action::ExtrudeSketch);
    let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_ref() else {
        panic!("Fenster offen");
    };
    let ProfileInput::Curves(v) = f.profiles() else {
        panic!("keine Kurven");
    };
    let mut got = v.clone();
    got.sort();
    curves.sort();
    assert_eq!(got, curves);
}

#[test]
fn curvature_comb_takes_every_preselected_edge() {
    let (mut rig, _) = box_rig();
    let three = edges(&mut rig, 0)[..3].to_vec();
    choose(&mut rig, &three);
    run_action(&mut rig, Action::CurvatureCombAnalysis);
    let d = rig.tab().comb_dialog.as_ref().expect("Fenster offen");
    assert_eq!(d.def.edges.len(), 3);
}
