//! Bohrung mit Gewinde und Schritt „Gewinde“ in den Fenstern „Anordnung“ und „Spiegeln“ (TP 12 E5):
//! Wahl, Gewindelinien in der Vorschau und nach dem Übernehmen.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::create_dialog::CreateDialog;
use planora_app::history_bar::{SelectMods, click_step};
use planora_app::keymap::Action;
use planora_app::pattern_dialog::{ObjectType, PatternForm, PatternSlot};
use planora_app::plane_dialog::PlaneClick;
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_render::{EdgeRef, Pick};
use planora_sketch::Sketch;

fn m6() -> ThreadSpec {
    let library = ThreadLibrary::default();
    ThreadSpec::from_library(
        &library,
        ThreadStandard::IsoMetric,
        "M6x1",
        "6H",
        true,
        true,
    )
    .unwrap()
}

/// Quader 40×30×20 mit einer Bohrung bei (10|15) durch alles.
fn with_hole(tap: HoleTap) -> (Rig, FeatureId) {
    let (mut rig, _) = box_rig();
    let s = rig.st();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = sk.add_point(10.0, 15.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = s.document.add_feature("Skizze 1", kind).unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::FromSketch(vec![(sketch, p)]),
        shape: HoleShape::Simple,
        tap,
        diameter: 5.0,
        tip_angle: None,
        extent: HoleExtent::All,
        flip: true,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    let kind = FeatureKind::Hole(Box::new(hole));
    let id = s.document.add_feature("Bohrung 1", kind).unwrap();
    let f = s.document.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    s.refresh();
    rig.settle();
    (rig, id)
}

fn tapped() -> HoleTap {
    HoleTap::Tapped {
        thread: m6(),
        range: None,
        modeled: false,
    }
}

fn pattern(rig: &mut Rig) -> &mut PatternForm {
    match rig.tab().dialog.as_mut() {
        Some(CreateDialog::Pattern(f)) => f,
        _ => panic!("Anordnung nicht offen"),
    }
}

/// Fenster mit den gewählten Schritten, zwei Exemplare im Abstand 20 längs x.
fn open(rig: &mut Rig, steps: &[FeatureId]) {
    run_action(rig, Action::PatternRect);
    pattern(rig).set_object_type(ObjectType::Features);
    rig.settle();
    for step in steps {
        click_step(rig.st(), *step, SelectMods::default());
        rig.settle();
    }
    assert_eq!(pattern(rig).steps(), steps);
    pattern(rig).activate(PatternSlot::Axes);
    let solid = &rig.st().bodies[0].solid;
    let found = solid.edges.iter().find(|(_, e)| {
        let ends = [e.start, e.end].map(|v| solid.vertices.get(v).unwrap().point);
        let way = ends[1] - ends[0];
        way.length() > 1.0 && way.normalize().dot(DVec3::X) > 0.999
    });
    let edge = found.expect("Kante").0;
    let pick = Pick::Edge(EdgeRef { body: 0, edge });
    rig.st().plane_pick.as_mut().expect("wählt").clicked = Some(PlaneClick::View(pick));
    rig.settle();
    pattern(rig).set_text(FieldKey::Anzahl1, "2");
    pattern(rig).set_text(FieldKey::Abstand1, "20");
    rig.settle();
    wait_ready(rig);
}

/// Mitte (x) der Linien in der Vorschau und nach dem Übernehmen.
#[track_caller]
fn lines_stay(rig: &mut Rig) {
    let sorted = |all: Vec<CosmeticThread>| {
        let mut out: Vec<f64> = all
            .iter()
            .map(|t| t.placed.transform_point3(t.origin).x.round())
            .collect();
        out.sort_by(f64::total_cmp);
        out
    };
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(preview.error(), None);
    let shown = preview.threads().expect("Gewindelinien").lines.clone();
    assert_eq!(
        sorted(shown.into_iter().map(|l| l.thread).collect()),
        [10.0, 30.0]
    );
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    let doc = &rig.st().document;
    assert_eq!(doc.features().last().unwrap().status, FeatureStatus::Ok);
    assert_eq!(sorted(cosmetic_threads(doc)), [10.0, 30.0]);
}

#[test]
fn a_tapped_hole_shows_its_lines_in_the_preview() {
    let (mut rig, hole) = with_hole(tapped());
    open(&mut rig, &[hole]);
    lines_stay(&mut rig);
}

#[test]
fn a_hole_and_its_thread_step_are_chosen_in_the_timeline() {
    let (mut rig, hole) = with_hole(HoleTap::None);
    let s = rig.st();
    let body = s.document.visible_bodies()[0].body;
    let solid = s.document.body(body).unwrap();
    let own = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.origin == hole.0);
    let wall = solid.faces.iter().find(|(_, f)| own(f)).unwrap().0;
    let face = FaceRef::from_face(solid, wall, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick {
            body,
            faces: vec![face],
        }],
        thread: m6(),
        internal: true,
        part: None,
        modeled: false,
    }));
    let thread = s.document.add_feature("Gewinde 1", kind).unwrap();
    let f = s.document.feature(thread).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    s.refresh();
    rig.settle();
    open(&mut rig, &[hole, thread]);
    lines_stay(&mut rig);
}

/// Eine Kopie neben dem Körper meldet schon die Vorschau.
#[test]
fn the_preview_names_a_missing_copy() {
    let (mut rig, hole) = with_hole(tapped());
    open(&mut rig, &[hole]);
    pattern(&mut rig).set_text(FieldKey::Abstand1, "200");
    for _ in 0..50 {
        rig.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert!(preview.error().is_some(), "keine Kopie trifft");
}
