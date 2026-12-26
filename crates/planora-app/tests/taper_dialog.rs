//! Fenster „Verjüngung“ (TP 13 Etappe 4): Felder wie in Fusion, Wahl, Griffe, Vorschau, ein
//! Rückgängig-Schritt, Bearbeiten. Sollwerte: Messung in Fusion vom 2026-12-26.

mod common;

use common::window_rig::*;
use egui::{Key, Pos2, Rect};
use planora_app::command_box::search;
use planora_app::command_catalog::availability;
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_grip::Pointer;
use planora_app::face_edit_step::FaceWindow;
use planora_app::keymap::{Action, Area, SetResult, text::parse_binding};
use planora_app::plane_dialog::PlaneClick;
use planora_app::taper_dialog::{TaperForm, TaperSlot};
use planora_app::taper_grip::{self, ANGLE, ANGLE_2, PULL};
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::face_ops::MovingSide;
use planora_kernel::{Edge, Id};
use planora_math::{DVec3, Tolerance};
use planora_render::{EdgeRef as ViewEdge, OrbitCamera, Pick};
use planora_sketch::{CurveId, Sketch};

const TITLE: &str = "Verjüngung";
const W: FieldKey = FieldKey::Winkel;
const W2: FieldKey = FieldKey::Winkel2;
const XY: PlaneClick = PlaneClick::Standard(StandardPlane::XY);

trait TaperRig {
    fn form(&mut self) -> &mut TaperForm;
    fn hit(&mut self, click: PlaneClick);
    fn slot(&mut self, title: &str, label: &str);
    fn volumes(&mut self) -> Vec<f64>;
    fn preview_error(&mut self) -> Option<String>;
    fn last(&mut self) -> FeatureId;
    fn add(&mut self, name: &str, kind: FeatureKind) -> FeatureId;
    fn spec(&mut self) -> TaperSpec;
}

impl TaperRig for Rig {
    fn form(&mut self) -> &mut TaperForm {
        let tab = self.tab();
        if let Some(CreateDialog::Taper(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.taper_form_mut().expect("Verjüngung")
    }

    fn hit(&mut self, click: PlaneClick) {
        let pick = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        pick.clicked = Some(click);
        self.settle();
    }

    fn slot(&mut self, title: &str, label: &str) {
        let l = self.in_window(title, label).expect("Beschriftung");
        let seen = self.settle();
        let right = seen
            .iter()
            .filter(|s| s.rect.left() > l.right() && (s.rect.center().y - l.center().y).abs() < 6.0)
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .expect("Feld")
            .rect;
        Rig::click(self, right.center());
        self.settle();
    }

    fn volumes(&mut self) -> Vec<f64> {
        let options = planora_mesh::TessellationOptions {
            chord_tolerance: 0.1,
        };
        let bodies = self.st().bodies.iter();
        bodies
            .map(|b| planora_mesh::tessellate(&b.solid, &options).unwrap())
            .map(|m| planora_mesh::mass_properties(&m).volume)
            .collect()
    }

    fn preview_error(&mut self) -> Option<String> {
        wait_ready(self);
        let p = self.st().extrude_preview.as_ref().expect("Vorschau");
        p.error().map(str::to_string)
    }

    fn last(&mut self) -> FeatureId {
        let f = self.st().document.features().last().unwrap();
        assert_eq!(f.status, FeatureStatus::Ok);
        f.id
    }

    fn add(&mut self, name: &str, kind: FeatureKind) -> FeatureId {
        let s = self.st();
        let id = s.document.add_feature(name, kind).unwrap();
        s.refresh();
        s.set_selection(None);
        s.selected_body = None;
        self.settle();
        id
    }

    fn spec(&mut self) -> TaperSpec {
        let id = self.last();
        match &self.st().document.feature(id).unwrap().kind {
            FeatureKind::Taper(s) => s.clone(),
            k => panic!("{k:?}"),
        }
    }
}

fn open_rig() -> (Rig, BodyRef) {
    let (mut rig, b) = box_rig();
    run_action(&mut rig, Action::Taper);
    (rig, b)
}

fn click_right(rig: &mut Rig) {
    let right = face(rig.st(), 0, DVec3::X);
    rig.pick(0, right);
}

/// Zugrichtung XY und die rechte Seite gewählt.
fn ready_rig() -> Rig {
    let (mut rig, _) = open_rig();
    rig.hit(XY);
    click_right(&mut rig);
    rig
}

fn assert_volume(rig: &mut Rig, want: f64) {
    let got = rig.volumes();
    let close = got.len() == 1 && (got[0] - want).abs() < 1e-6 * want;
    assert!(close, "{got:?}, erwartet {want}");
}

/// Linie quer durch den Quader in Höhe 8, vor dem Öffnen des Fensters.
fn line_rig() -> (Rig, PlaneClick) {
    let (mut rig, _) = box_rig();
    let plane = StandardPlane::XZ;
    let mut sketch = Sketch::new(plane.frame(), "Skizze", Tolerance::default());
    let mut at = |x: f64| {
        let p = plane.frame().to_local(DVec3::new(x, 0.0, 8.0));
        sketch.add_point(p.x, p.y).unwrap()
    };
    let (a, b) = (at(0.0), at(40.0));
    let curve: CurveId = sketch.add_line(a, b).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(plane),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = rig.add("Skizze 1", kind);
    run_action(&mut rig, Action::Taper);
    (rig, PlaneClick::View(Pick::SketchCurve { sketch, curve }))
}

/// Kante des Quaders bei x = 40 in Höhe `z`.
fn right_edge(rig: &mut Rig, z: f64) -> Id<Edge> {
    let s = &rig.st().bodies[0].solid;
    let on = |v| {
        let p: DVec3 = s.vertices[v].point;
        (p.x - 40.0).abs() < 1e-9 && (p.z - z).abs() < 1e-9
    };
    let mut edges = s.edges.iter();
    edges
        .find(|(_, e)| on(e.start) && on(e.end))
        .expect("Kante")
        .0
}

fn edge_click(rig: &mut Rig, z: f64) -> PlaneClick {
    let edge = right_edge(rig, z);
    PlaneClick::View(Pick::Edge(ViewEdge { body: 0, edge }))
}

fn edit_last(rig: &mut Rig) -> FeatureId {
    let id = rig.last();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    id
}

fn view(rig: &mut Rig) -> Rect {
    let c = rig.st().camera_mut();
    *c = OrbitCamera::from_yaw_pitch(glam::Vec3::new(40.0, 15.0, 10.0), 200.0, 0.6, 0.5);
    c.set_viewport(SIZE.x, SIZE.y);
    Rect::from_min_size(Pos2::ZERO, SIZE)
}

fn pointer(at: Pos2, down: bool, pressed: bool) -> Pointer {
    Pointer {
        down,
        pressed,
        pos: Some(at),
        ..Pointer::default()
    }
}

/// Zieht den Drehpfeil `i` auf `v` Grad; ohne `end` bleibt die Taste gedrückt.
fn drag(rig: &mut Rig, i: usize, v: f64, end: bool) {
    let rect = view(rig);
    let s = rig.st();
    let from = taper_grip::grip_point(s, rect, i).expect("Griff im Bild");
    taper_grip::grip_input(s, rect, Some(from), pointer(from, true, true));
    let to = taper_grip::screen_for(s, rect, i, from, v).expect("Ziel im Bild");
    taper_grip::grip_input(s, rect, Some(to), pointer(to, true, false));
    if end {
        taper_grip::grip_input(s, rect, Some(to), pointer(to, false, false));
    }
}

#[test]
fn fields_follow_the_type() {
    let (mut rig, _) = open_rig();
    let check = |rig: &mut Rig, shown: &[&str], gone: &[&str]| {
        let seen = rig.settle();
        let tops: Vec<f32> = shown.iter().map(|t| label_of(&seen, t).top()).collect();
        assert!(tops.is_sorted(), "{shown:?}: {tops:?}");
        for t in gone {
            assert!(!has(&seen, t), "„{t}“ ist da: {}", all(&seen));
        }
    };
    let plane = [
        "Typ",
        "Zugrichtung",
        "Winkelmodus",
        "Flächen",
        "Tangentenkette",
        "Verjüngungsseiten",
        "Winkel",
    ];
    let gone = [
        "Trennwerkzeug",
        "Trennfugentyp",
        "Richtung",
        "Feste Kanten",
        "Winkel 2",
    ];
    check(&mut rig, &plane, &gone);
    assert_eq!(rig.form().active(), TaperSlot::Pull);
    assert!(rig.form().tangent_chain && !rig.form().flip && !rig.form().absolute);
    assert_eq!(
        (rig.form().value(W), rig.form().sides),
        (0.0, TaperExtent::One)
    );
    rig.choose(TITLE, "Eine Seite", "Zwei Seiten");
    check(
        &mut rig,
        &["Verjüngungsseiten", "Winkel 1", "Winkel 2"],
        &["Winkel"],
    );
    rig.choose(TITLE, "Feste Ebene", "Trennfuge");
    let fixed = [
        "Typ",
        "Zugrichtung",
        "Trennwerkzeug",
        "Flächen",
        "Trennfugentyp",
        "Verjüngungsseiten",
        "Winkel 1",
        "Winkel 2",
    ];
    check(
        &mut rig,
        &fixed,
        &["Winkelmodus", "Richtung", "Feste Kanten"],
    );
    rig.choose(TITLE, "Trennfuge fixieren", "Trennfuge verschieben");
    let moving = [
        "Trennwerkzeug",
        "Flächen",
        "Trennfugentyp",
        "Richtung",
        "Feste Kanten",
        "Winkel",
    ];
    let gone = ["Winkelmodus", "Verjüngungsseiten", "Winkel 1", "Winkel 2"];
    check(&mut rig, &moving, &gone);
    // Ein verschwundenes Feld gibt die Wahl an die Flächen ab.
    rig.slot(TITLE, "Feste Kanten");
    assert_eq!(rig.form().active(), TaperSlot::Fixed);
    rig.choose(TITLE, "Trennfuge", "Feste Ebene");
    assert_eq!(rig.form().active(), TaperSlot::Faces);
}

#[test]
fn pull_then_faces_then_angle() {
    let mut rig = ready_rig();
    assert_eq!(rig.form().active(), TaperSlot::Faces);
    assert_eq!(rig.form().picks()[0].faces.len(), 1);
    let steps = rig.tab().history().undo_len();
    rig.type_beside(TITLE, "Winkel", "5");
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_volume(&mut rig, 23475.0680);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(TITLE));
    run_action(&mut rig, Action::Undo);
    assert_volume(&mut rig, 24000.0);
}

#[test]
fn preselected_faces_are_taken_and_escape_leaves_nothing() {
    let (mut rig, _) = box_rig();
    let right = face(rig.st(), 0, DVec3::X);
    let hit = planora_render::FaceRef {
        body: 0,
        face: right,
    };
    rig.st().set_selection(Some(Pick::Face(hit)));
    run_action(&mut rig, Action::Taper);
    assert_eq!(rig.form().picks().len(), 1);
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.hit(XY);
    rig.form().set_text(W, "5");
    rig.settle();
    assert!(rig.st().taper_grip.is_some());
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert!(rig.st().taper_grip.is_none());
}

#[test]
fn flip_button_and_arrow_do_the_same() {
    for arrow in [false, true] {
        let mut rig = ready_rig();
        rig.form().set_text(W, "5");
        rig.settle();
        if arrow {
            let rect = view(&mut rig);
            let s = rig.st();
            let at = taper_grip::grip_point(s, rect, PULL).expect("Pfeil im Bild");
            taper_grip::grip_input(s, rect, Some(at), pointer(at, true, true));
            taper_grip::grip_input(s, rect, Some(at), pointer(at, false, false));
            rig.settle();
        } else {
            rig.form().flip = true;
        }
        assert!(rig.form().flip);
        rig.press(Key::Enter);
        assert_volume(&mut rig, 24524.9320);
        assert_eq!(rig.spec().angle, 5.0);
    }
}

#[test]
fn dragging_the_arc_sets_the_angle() {
    let mut rig = ready_rig();
    rig.form().sides = TaperExtent::Two;
    rig.settle();
    drag(&mut rig, ANGLE, 7.0, true);
    rig.settle();
    assert_eq!(rig.form().value(W), 7.0);
    drag(&mut rig, ANGLE_2, -4.0, true);
    rig.settle();
    assert_eq!((rig.form().value(W), rig.form().value(W2)), (7.0, -4.0));
    // Esc im Zug stellt nur das Feld zurück.
    drag(&mut rig, ANGLE, 20.0, false);
    let rect = view(&mut rig);
    let mut form = rig.form().clone();
    form.take_input(rig.st());
    assert_eq!(form.value(W), 20.0);
    let esc = Pointer {
        down: true,
        esc: true,
        ..Pointer::default()
    };
    taper_grip::grip_input(rig.st(), rect, None, esc);
    form.take_input(rig.st());
    assert_eq!(form.value(W), 7.0);
}

/// Der Arm liegt dort, wo die Fläche nach dem Schritt liegt: „Absolut“ zählt ab der Zugrichtung,
/// „Winkel unterhalb“ neigt den unteren Teil.
#[test]
fn the_arc_starts_where_the_angle_counts_from() {
    let mut rig = ready_rig();
    rig.form().set_text(W, "10");
    rig.press(Key::Enter);
    run_action(&mut rig, Action::Taper);
    rig.hit(XY);
    let leaned = {
        let s = &rig.st().bodies[0].solid;
        let out = |f: &planora_kernel::Face| {
            f.surface.frame().z.x * if f.same_sense { 1.0 } else { -1.0 }
        };
        s.faces.iter().find(|(_, f)| out(f) > 0.9).unwrap().0
    };
    rig.pick(0, leaned);
    let up = |rig: &mut Rig| {
        rig.settle();
        rig.st().taper_grip.unwrap().spec.lean.unwrap().up
    };
    let slope = DVec3::new(-(10f64.to_radians().sin()), 0.0, 10f64.to_radians().cos());
    assert!((up(&mut rig) - slope).length() < 1e-9);
    rig.form().absolute = true;
    assert!((up(&mut rig) - DVec3::Z).length() < 1e-9);
    rig.form().set_parting(true);
    rig.form().set_moving(true);
    assert!((up(&mut rig) - slope).length() < 1e-9);
    rig.form().side = MovingSide::Below;
    assert!((up(&mut rig) + slope).length() < 1e-9);
}

#[test]
fn parting_line_from_a_sketch() {
    for (moving, want) in [(false, 23811.0245), (true, 24314.9592)] {
        let (mut rig, line) = line_rig();
        rig.form().set_parting(true);
        rig.form().set_moving(moving);
        rig.hit(XY);
        click_right(&mut rig);
        rig.slot(TITLE, "Trennwerkzeug");
        rig.hit(line);
        rig.form().set_text(W, "5");
        assert_eq!(rig.preview_error(), None);
        rig.press(Key::Enter);
        assert_volume(&mut rig, want);
    }
}

#[test]
fn an_edge_is_a_parting_tool_and_a_whole_body_is_not() {
    let (mut rig, _) = open_rig();
    rig.form().set_parting(true);
    rig.hit(XY);
    click_right(&mut rig);
    rig.slot(TITLE, "Trennwerkzeug");
    rig.hit(PlaneClick::View(Pick::Body(0)));
    assert!(rig.form().error().unwrap().contains("Körper"));
    let low = edge_click(&mut rig, 0.0);
    rig.hit(low);
    assert_eq!(rig.form().error(), None);
    rig.form().set_text(W, "5");
    rig.press(Key::Enter);
    assert_volume(&mut rig, 23475.0680);
}

#[test]
fn edit_keeps_every_field() {
    let (mut rig, line) = line_rig();
    let low = edge_click(&mut rig, 0.0);
    {
        let f = rig.form();
        f.set_parting(true);
        f.set_moving(true);
        f.side = MovingSide::Both;
        f.tangent_chain = false;
        f.flip = true;
    }
    rig.hit(XY);
    click_right(&mut rig);
    rig.slot(TITLE, "Trennwerkzeug");
    rig.hit(line);
    rig.slot(TITLE, "Feste Kanten");
    rig.hit(low);
    rig.form().set_text(W, "2 * 2,5");
    rig.press(Key::Enter);
    let first = rig.spec();
    assert!(matches!(&first.kind, TaperType::Moving { fixed, .. } if fixed.len() == 1));
    let id = edit_last(&mut rig);
    assert_eq!(rig.form().active(), TaperSlot::Faces);
    assert_eq!(rig.form().value(W), 5.0);
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    assert_eq!((rig.last(), rig.spec()), (id, first));
    let doc = &rig.st().document;
    let formula = doc.feature(id).unwrap().formulas().get(&W).cloned();
    assert_eq!(formula.as_deref(), Some("2 * 2,5"));
}

/// Der Deckel liegt quer zur Zugrichtung: Auch schnelles Enter legt nichts an und ändert nichts.
#[test]
fn quick_enter_refuses_the_impossible() {
    let mut rig = ready_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(W, "5");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 1);
    rig.pick(0, top);
    rig.press(Key::Enter);
    let before = rig.spec();
    edit_last(&mut rig);
    rig.pick(0, top);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_some());
    let id = rig.st().document.features().last().unwrap().id;
    let kind = rig.st().document.feature(id).unwrap().kind.clone();
    assert_eq!(kind, FeatureKind::Taper(before));
}

#[test]
fn lost_pull_plane_can_be_repicked() {
    let (mut rig, _) = box_rig();
    let other = quader(rig.st(), "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    rig.st().refresh();
    run_action(&mut rig, Action::Taper);
    let top = face(rig.st(), 1, DVec3::Z);
    rig.pick(1, top);
    click_right(&mut rig);
    rig.form().set_text(W, "5");
    rig.press(Key::Enter);
    let id = rig.last();
    // Der zweite Quader wird unterdrückt: Sein Deckel ist weg.
    let s = rig.st();
    s.document.set_suppressed(other.feature, true).unwrap();
    s.refresh();
    let lost = &rig.st().document.feature(id).unwrap().status;
    assert_ne!(*lost, FeatureStatus::Ok);
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    let name = rig.st().document.feature(id).unwrap().name.clone();
    let title = planora_i18n::tr!("edit-title", name = name);
    rig.slot(&title, "Zugrichtung");
    rig.hit(XY);
    rig.press(Key::Enter);
    assert_eq!(rig.spec().pull, PlaneBase::Standard(StandardPlane::XY));
}

#[test]
fn command_is_found_and_can_get_a_key() {
    let mut w = ws();
    quader(&mut w.active_tab_mut().state, "Quader", DVec3::ZERO);
    let ws = &mut w;
    assert_eq!(availability(ws, Action::Taper), Ok(()));
    let hits = search("verjüng", Area::Model, ws);
    assert_eq!(hits[0].label, TITLE);
    assert!(ws.keymap.bindings(Action::Taper).is_empty());
    let key = parse_binding("Strg+Umschalt+Alt+J").unwrap();
    assert_eq!(ws.keymap.set(Action::Taper, 0, key), SetResult::Ok);
}
