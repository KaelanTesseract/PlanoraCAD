//! TP 7 E3, Task 9: „Objektsichtbarkeit“ (Navigationsleiste → Anzeigeeinstellungen, wie Fusion)
//! und die Namen der Ebenen in der Ansicht. Die Schalter sind eine Programmeinstellung: Was sie
//! ausblenden, ist weder gezeichnet noch anklickbar, bleibt aber im Baum wählbar; die Augen im
//! Dokument bleiben, wie sie sind. 1920×1080.

mod common;

use common::{Screen, Seen};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Shape, pos2};
use glam::{Vec2, Vec3};
use planora_app::keymap::Action;
use planora_app::nav_bar::{self, NavButton};
use planora_app::object_visibility::{
    ObjectKind, ObjectVisibility, PlaneLabel, label_shapes, plane_labels,
};
use planora_app::plane_dialog::{PlaneClick, PlanePick};
use planora_app::select_filter::SelectFilter;
use planora_app::sketch_view;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::view_panes::PaneView;
use planora_app::window_select::{self, Region};
use planora_app::workspace::Workspace;
use planora_app::{browser, commands, fonts, theme, viewport};
use planora_feature::AxisDef;
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{
    CameraMode, FeatureId, FeatureKind, Formulas, SketchPlane, SnapRef, UcsFeature, UcsPart,
};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick, PlaneRect};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const XY: UcsPart = UcsPart::Plane(StandardPlane::XY);
/// Ursprung des BKS der Szene.
const AT: DVec3 = DVec3::new(30.0, 20.0, 10.0);

fn look(s: &mut AppState, mode: CameraMode) {
    s.set_camera_mode(mode);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        Vec3::new(20.0, 15.0, 5.0),
        220.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    s.camera_mut()
        .look_along(Vec3::new(0.6, -0.8, 0.9), Vec3::Z);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn add(s: &mut AppState, kind: FeatureKind) -> FeatureId {
    let id = s.add_feature_with(None, kind, Formulas::new()).unwrap();
    s.selected_feature = None;
    id
}

fn offset(s: &mut AppState, base: PlaneBase, distance: f64) -> FeatureId {
    let id = s
        .add_plane(PlaneDef::Offset {
            base,
            distance,
            to: None,
        })
        .unwrap();
    s.selected_feature = None;
    id
}

/// Konstruktionspunkt bei `p` als Schnitt dreier ausgeblendeter Versatzebenen; der Punkt selbst
/// ist eingeblendet.
fn point_at(s: &mut AppState, p: DVec3) -> FeatureId {
    let mut plane = |base, distance| {
        let id = offset(s, PlaneBase::Standard(base), distance);
        s.set_feature_hidden(id, true);
        PlaneBase::Plane(id)
    };
    let planes = [
        plane(StandardPlane::XY, p.z),
        plane(StandardPlane::YZ, p.x),
        plane(StandardPlane::XZ, -p.y),
    ];
    add(
        s,
        FeatureKind::Point(PointFeature {
            def: PointDef::ThreePlanes(planes),
        }),
    )
}

/// BKS bei `at`; sein Fangpunkt ist ausgeblendet, alle Kinder sind eingeblendet und der Baum
/// ist aufgeklappt.
fn ucs_at(s: &mut AppState, at: DVec3) -> FeatureId {
    let p = point_at(s, at);
    s.set_feature_hidden(p, true);
    let u = add(
        s,
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Construction(p)))),
    );
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(u, part, true);
    }
    s.tree_ucs_open.insert(u);
    u
}

fn screen(s: &AppState, p: DVec3) -> Vec2 {
    s.camera().project(p.as_vec3(), VIEW).expect("im Bild")
}

fn pane(s: &AppState) -> PaneView {
    PaneView {
        camera: *s.camera(),
        rect: SCREEN,
    }
}

/// Grundebene XY eingeblendet, Versatzebene 20 über XY, BKS bei [`AT`] mit eingeblendeter
/// Kinderebene XY (die anderen Kinderebenen aus).
fn plane_scene(mode: CameraMode) -> (AppState, FeatureId, FeatureId) {
    let mut s = AppState::new();
    s.set_origin_plane_shown(StandardPlane::XY, true);
    let p = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 20.0);
    let u = ucs_at(&mut s, AT);
    for p in [StandardPlane::XZ, StandardPlane::YZ] {
        s.set_ucs_part_shown(u, UcsPart::Plane(p), false);
    }
    look(&mut s, mode);
    (s, p, u)
}

fn name_of(s: &AppState, id: FeatureId) -> String {
    s.document.feature(id).unwrap().name.clone()
}

fn label<'a>(labels: &'a [PlaneLabel], text: &str) -> Option<&'a PlaneLabel> {
    labels.iter().find(|l| l.text == text)
}

/// Die Ecken von `rect` auf dem Bildschirm (hinter der Kamera fehlen sie).
fn screen_corners(s: &AppState, rect: &PlaneRect) -> Vec<Pos2> {
    rect.corners()
        .iter()
        .filter_map(|c| s.camera().project(c.as_vec3(), VIEW))
        .map(|v| pos2(v.x, v.y))
        .collect()
}

const MODES: [CameraMode; 2] = [CameraMode::Orthographic, CameraMode::Perspective];

// ---- Namen der Ebenen ------------------------------------------------------------------------

#[test]
fn every_shown_plane_has_its_name_at_its_upper_left_corner() {
    for mode in MODES {
        let (s, p, u) = plane_scene(mode);
        let labels = plane_labels(&s, &pane(&s));
        let origin = s.origin_plane_rects()[0].1;
        let plane = s.plane_rect(p).unwrap();
        let child = s.ucs_plane_rect(u, StandardPlane::XY).unwrap();
        let texts: Vec<&str> = labels.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(labels.len(), 3, "{mode:?}: {texts:?}");
        for (text, rect) in [
            (tr!("tree-plane-xy"), origin),
            (name_of(&s, p), plane),
            (tr!("ucs-part-xy"), child),
        ] {
            let l = label(&labels, &text).unwrap_or_else(|| panic!("{mode:?}: „{text}“ fehlt"));
            let corners = screen_corners(&s, &rect);
            assert_eq!(corners.len(), 4, "{mode:?}");
            // Die Ecke oben links im Bild (kleinste Summe x + y).
            let want = corners
                .iter()
                .copied()
                .min_by(|a, b| (a.x + a.y).total_cmp(&(b.x + b.y)))
                .unwrap();
            assert!(
                l.anchor.distance(want) < 0.5,
                "{mode:?} „{text}“: {:?} statt {want:?}",
                l.anchor
            );
        }
        // Die Kinderebene heißt „XY“.
        assert_eq!(tr!("ucs-part-xy"), "XY");
        let _ = u;
    }
}

fn galley_sizes(shapes: &[Shape]) -> Vec<egui::Vec2> {
    let mut out = Vec::new();
    for s in shapes {
        match s {
            Shape::Text(t) => out.push(t.galley.size()),
            Shape::Vec(v) => out.extend(galley_sizes(v)),
            _ => {}
        }
    }
    out
}

#[test]
fn names_keep_their_screen_size_when_zooming() {
    let mut screen = Screen::new(1920.0, 1080.0);
    let mut sizes = |s: &AppState| {
        let mut out = Vec::new();
        screen.frame_ui(vec![], &mut |ui| {
            out = galley_sizes(&label_shapes(ui.ctx(), s, &pane(s)));
        });
        out
    };
    for mode in MODES {
        let (mut s, _, _) = plane_scene(mode);
        let near = sizes(&s);
        assert_eq!(near.len(), 3, "{mode:?}");
        s.camera_mut().distance *= 2.0;
        let far = sizes(&s);
        assert_eq!(near, far, "{mode:?}");
        assert!(near.iter().all(|v| v.y > 5.0 && v.y < 30.0), "{near:?}");
    }
}

#[test]
fn renaming_a_plane_changes_its_name_in_the_view() {
    let (mut s, p, _) = plane_scene(CameraMode::Perspective);
    s.rename_feature(p, "Deckel").unwrap();
    let labels = plane_labels(&s, &pane(&s));
    assert!(label(&labels, "Deckel").is_some());
}

#[test]
fn no_name_on_a_hidden_plane_or_with_the_names_switched_off() {
    let (mut s, p, u) = plane_scene(CameraMode::Perspective);
    let name = name_of(&s, p);
    s.set_feature_hidden(p, true);
    assert!(label(&plane_labels(&s, &pane(&s)), &name).is_none());
    s.set_feature_hidden(p, false);
    s.set_ucs_part_shown(u, XY, false);
    assert!(label(&plane_labels(&s, &pane(&s)), "XY").is_none());
    s.set_ucs_part_shown(u, XY, true);
    s.set_origin_plane_shown(StandardPlane::XY, false);
    assert!(label(&plane_labels(&s, &pane(&s)), &tr!("tree-plane-xy")).is_none());
    s.set_origin_plane_shown(StandardPlane::XY, true);

    // Namen der Konstruktionsebenen aus: die Ebenen bleiben, ihre Namen (auch „XY“ des BKS)
    // nicht.
    s.toggle_object_kind(ObjectKind::ConstructionPlaneNames);
    let labels = plane_labels(&s, &pane(&s));
    assert!(label(&labels, &name).is_none());
    assert!(label(&labels, "XY").is_none());
    assert!(label(&labels, &tr!("tree-plane-xy")).is_some());
    assert_eq!(s.plane_rects().len(), 1);
    assert_eq!(s.ucs_plane_rects().len(), 1);
    // Namen der Ursprungsebenen aus: die Grundebene bleibt.
    s.toggle_object_kind(ObjectKind::OriginPlaneNames);
    assert!(plane_labels(&s, &pane(&s)).is_empty());
    assert_eq!(s.origin_plane_rects().len(), 1);
    // Namen wieder an, aber die Ebenen aus: kein Name.
    s.toggle_object_kind(ObjectKind::ConstructionPlaneNames);
    s.toggle_object_kind(ObjectKind::OriginPlaneNames);
    s.toggle_object_kind(ObjectKind::ConstructionPlanes);
    s.toggle_object_kind(ObjectKind::OriginPlanes);
    assert!(plane_labels(&s, &pane(&s)).is_empty());
}

// ---- Klicks gehen durch die Namen ------------------------------------------------------------

fn press(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Ansicht über den ganzen Bildschirm in einem dauerhaften Kontext.
struct Rig {
    screen: Screen,
    state: AppState,
}

impl Rig {
    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        let state = &mut self.state;
        self.screen.frame_ui(events, &mut |ui| {
            viewport::show_in(ui, state, Some(SCREEN));
        })
    }

    fn settle(&mut self) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = self.frame(vec![]);
        }
        seen
    }

    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![press(p, true)]);
        self.frame(vec![press(p, false)]);
        self.settle();
    }
}

fn rig(names: bool) -> (Rig, FeatureId) {
    let mut s = AppState::new();
    let p = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 0.0);
    look(&mut s, CameraMode::Perspective);
    if !names {
        s.toggle_object_kind(ObjectKind::ConstructionPlaneNames);
    }
    let mut r = Rig {
        screen: Screen::new(1920.0, 1080.0),
        state: s,
    };
    r.settle();
    (r, p)
}

#[test]
fn names_do_not_take_clicks() {
    let (mut on, p) = rig(true);
    let name = name_of(&on.state, p);
    let seen = on.settle();
    let at = common::find(&seen, &name)
        .unwrap_or_else(|| panic!("„{name}“ nicht zu sehen: {}", common::join(&seen)))
        .rect
        .center();
    on.click(at);
    let (mut off, _) = rig(false);
    assert!(common::find(&off.settle(), &name).is_none());
    off.click(at);
    assert_eq!(on.state.primary_pick(), Some(Pick::Plane(p)));
    assert_eq!(on.state.primary_pick(), off.state.primary_pick());
}

// ---- Schalter ---------------------------------------------------------------------------------

#[test]
fn all_work_features_switches_every_entry() {
    let mut s = AppState::new();
    assert_eq!(s.object_visibility, ObjectVisibility::default());
    assert!(s.object_visibility.all_on());
    s.toggle_all_work_features();
    for k in ObjectKind::ALL {
        assert!(!s.object_visibility.get(k), "{k:?}");
    }
    assert!(!s.object_visibility.all_on());
    s.toggle_object_kind(ObjectKind::Sketches);
    assert!(!s.object_visibility.all_on(), "an, wenn alle an sind");
    s.toggle_all_work_features();
    assert!(s.object_visibility.all_on());
    s.toggle_object_kind(ObjectKind::Ucs);
    assert!(!s.object_visibility.all_on());
    // Aus „teilweise“ schaltet „Alle Arbeitselemente“ alles an.
    s.toggle_all_work_features();
    assert!(s.object_visibility.all_on());
}

#[test]
fn each_switch_is_an_action_without_a_default_key() {
    let mut actions = vec![Action::ObjectVisibilityAll];
    actions.extend(ObjectKind::ALL.map(ObjectKind::action));
    for a in &actions {
        assert!(a.default_bindings().is_empty(), "{a:?}");
        assert!(a.view_command().is_some(), "{a:?}");
    }
    let mut s = AppState::new();
    Action::ObjectVisibilitySketches
        .view_command()
        .unwrap()
        .run(&mut s);
    assert!(!s.object_visibility.sketches);
    Action::ObjectVisibilityAll
        .view_command()
        .unwrap()
        .run(&mut s);
    assert!(s.object_visibility.all_on());
}

// ---- Review Focus 5: ausgeblendet, aber im Baum wählbar --------------------------------------

/// Was ein Klick an `p` trifft (normale Auswahl ohne Filter des Nutzers).
fn click_at(s: &AppState, p: DVec3) -> Option<PlaneClick> {
    s.view_click_at(screen(s, p), VIEW)
}

/// Was eine Kreuzung (von rechts nach links aufgezogen) um `p` fasst.
fn window_at(s: &AppState, p: DVec3) -> Vec<Pick> {
    let c = screen(s, p);
    let region = Region::Rect {
        a: c + Vec2::splat(25.0),
        b: c - Vec2::splat(25.0),
    };
    window_select::find(s, s.camera(), VIEW, &region, &SelectFilter::default())
}

/// Prüft für eine Art: an zu sehen und anklickbar, aus weder noch; die Augen bleiben.
fn check_kind(mut s: AppState, kind: ObjectKind, spot: DVec3, want: PlaneClick) {
    let pick = match want {
        PlaneClick::View(p) => p,
        PlaneClick::Standard(p) => Pick::OriginPlane(p),
    };
    assert_eq!(click_at(&s, spot), Some(want), "{kind:?}: an");
    assert!(window_at(&s, spot).contains(&pick), "{kind:?}: Fenster an");
    let eyes = s.document.visibility().clone();
    let edits = s.document.edit_count();
    s.toggle_object_kind(kind);
    assert_ne!(click_at(&s, spot), Some(want), "{kind:?}: aus");
    assert!(
        !window_at(&s, spot).contains(&pick),
        "{kind:?}: Fenster aus"
    );
    assert_eq!(*s.document.visibility(), eyes, "{kind:?}: Augen");
    assert_eq!(s.document.edit_count(), edits, "{kind:?}: Dokument");
    s.toggle_object_kind(kind);
    assert_eq!(click_at(&s, spot), Some(want), "{kind:?}: wieder an");
}

fn bare() -> AppState {
    let mut s = AppState::new();
    look(&mut s, CameraMode::Perspective);
    s
}

#[test]
fn hidden_kinds_are_neither_drawn_nor_clickable_and_eyes_stay() {
    // Grundebene.
    let mut s = bare();
    s.set_origin_plane_shown(StandardPlane::XY, true);
    check_kind(
        s,
        ObjectKind::OriginPlanes,
        DVec3::new(5.0, 5.0, 0.0),
        PlaneClick::Standard(StandardPlane::XY),
    );
    // Konstruktionsebene.
    let mut s = bare();
    let p = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 20.0);
    look(&mut s, CameraMode::Perspective);
    check_kind(
        s,
        ObjectKind::ConstructionPlanes,
        DVec3::new(5.0, 5.0, 20.0),
        PlaneClick::View(Pick::Plane(p)),
    );
    // Konstruktionsachse (Z-Achse).
    let mut s = bare();
    let a = s
        .add_axis(AxisDef::TwoPlanes(
            PlaneBase::Standard(StandardPlane::XZ),
            PlaneBase::Standard(StandardPlane::YZ),
        ))
        .unwrap();
    s.selected_feature = None;
    look(&mut s, CameraMode::Perspective);
    let spot = DVec3::new(0.0, 0.0, 10.0);
    check_kind(
        s,
        ObjectKind::ConstructionAxes,
        spot,
        PlaneClick::View(Pick::Axis(a)),
    );
    // Konstruktionspunkt.
    let mut s = bare();
    let q = point_at(&mut s, DVec3::new(10.0, 10.0, 10.0));
    look(&mut s, CameraMode::Perspective);
    let spot = DVec3::new(10.0, 10.0, 10.0);
    check_kind(
        s,
        ObjectKind::ConstructionPoints,
        spot,
        PlaneClick::View(Pick::Point(q)),
    );
    // Skizze.
    let mut s = bare();
    let k = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(k).unwrap();
    let sk = s.session_sketch_mut().unwrap().1;
    let a = sk.add_point(0.0, 0.0).unwrap();
    let b = sk.add_point(40.0, 0.0).unwrap();
    sk.add_line(a, b).unwrap();
    s.close_sketch();
    s.selected_feature = None;
    look(&mut s, CameraMode::Perspective);
    let spot = DVec3::new(20.0, 0.0, 0.0);
    let hit = click_at(&s, spot);
    assert!(
        matches!(hit, Some(PlaneClick::View(Pick::SketchCurve { sketch, .. })) if sketch == k),
        "{hit:?}"
    );
    check_kind(s, ObjectKind::Sketches, spot, hit.unwrap());
    // Benutzerkoordinatensystem (Dreibein): aus ist auch kein Kind zu sehen.
    let mut s = bare();
    let u = ucs_at(&mut s, AT);
    look(&mut s, CameraMode::Perspective);
    s.toggle_object_kind(ObjectKind::Ucs);
    assert!(s.ucs_markers().is_empty());
    assert!(s.ucs_plane_rects().is_empty());
    assert!(s.ucs_axis_segments().is_empty());
    assert!(s.ucs_origins().is_empty());
    s.toggle_object_kind(ObjectKind::Ucs);
    // Ohne eingeblendete Kinder trifft der Klick die Mitte des Dreibeins.
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(u, part, false);
    }
    check_kind(s, ObjectKind::Ucs, AT, PlaneClick::View(Pick::Ucs(u)));
}

#[test]
fn ucs_children_follow_the_construction_switches() {
    let mut s = bare();
    let u = ucs_at(&mut s, AT);
    look(&mut s, CameraMode::Perspective);
    assert_eq!(s.ucs_plane_rects().len(), 3);
    assert_eq!(s.ucs_axis_segments().len(), 3);
    assert_eq!(s.ucs_origins().len(), 1);
    s.toggle_object_kind(ObjectKind::ConstructionPlanes);
    assert!(s.ucs_plane_rects().is_empty());
    s.toggle_object_kind(ObjectKind::ConstructionAxes);
    assert!(s.ucs_axis_segments().is_empty());
    s.toggle_object_kind(ObjectKind::ConstructionPoints);
    assert!(s.ucs_origins().is_empty());
    // Das Dreibein selbst gehört zu „Benutzerkoordinatensysteme“.
    assert_eq!(s.ucs_markers().len(), 1);
    let _ = u;
}

// ---- Baum -------------------------------------------------------------------------------------

struct TreeUi {
    ctx: egui::Context,
    time: f64,
}

impl TreeUi {
    fn new() -> TreeUi {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        TreeUi { ctx, time: 0.0 }
    }

    fn frame(&mut self, events: Vec<Event>, s: &mut AppState) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| browser::show(ui, s));
        out.drop_without_applying_deltas();
    }
}

/// Klickt im Baum auf die Zeile `name`.
fn tree_click(s: &mut AppState, name: &str) {
    let mut ui = TreeUi::new();
    for _ in 0..3 {
        ui.frame(vec![], s);
    }
    let at = browser::row_rects(&ui.ctx)
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
        .1
        .center();
    ui.time += 1.0;
    for events in [
        vec![Event::PointerMoved(at)],
        vec![Event::PointerMoved(at)],
        vec![press(at, true)],
        vec![press(at, false)],
        vec![],
    ] {
        ui.frame(events, s);
    }
}

fn bare_pick(filter: PickFilter) -> PlanePick {
    PlanePick {
        filter,
        clicked: None,
        hit: None,
        missed: false,
        preview: None,
        axis_preview: None,
        point_preview: None,
        grip: None,
        second: None,
    }
}

#[test]
fn hidden_objects_stay_selectable_in_the_tree_and_fill_dialog_fields() {
    let mut s = bare();
    let p = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 20.0);
    let u = ucs_at(&mut s, AT);
    look(&mut s, CameraMode::Perspective);
    s.toggle_all_work_features();
    // Im Baum wählbar.
    let name = name_of(&s, p);
    tree_click(&mut s, &name);
    assert_eq!(s.selected_feature, Some(p));
    tree_click(&mut s, &browser::ucs_part_name(XY));
    assert_eq!(s.primary_pick(), Some(Pick::UcsPart(u, XY)));
    // Ein offenes Feld nimmt das ausgeblendete Kind aus dem Baum, die Ansicht trifft es nicht.
    s.set_selection(None);
    s.plane_pick = Some(bare_pick(PickFilter::BASES));
    let child = PlaneClick::View(Pick::UcsPart(u, XY));
    let spot = AT + DVec3::new(15.0, 12.0, 0.0);
    assert_ne!(
        s.plane_click_at(screen(&s, spot), VIEW, PickFilter::BASES),
        Some(child)
    );
    tree_click(&mut s, &browser::ucs_part_name(XY));
    assert_eq!(s.plane_pick.unwrap().clicked, Some(child));
}

/// Schaltet `kind` aus, während `pick` in der Ansicht gewählt ist: Die Auswahl entfällt, Entf
/// löscht nichts, V schaltet kein Auge.
fn switch_off_selected(w: &mut Workspace, pick: Pick, kind: ObjectKind) {
    let s = &mut w.active_tab_mut().state;
    s.set_selection(Some(pick));
    assert_eq!(s.primary_pick(), Some(pick), "{kind:?}: gewählt");
    s.toggle_object_kind(kind);
    assert_eq!(s.primary_pick(), None, "{kind:?}: Auswahl entfällt");
    let features = s.document.features().len();
    let eyes = s.document.visibility().clone();
    commands::run_action(w, Action::DeleteSelection);
    let s = &w.active_tab().state;
    assert_eq!(s.document.features().len(), features, "{kind:?}: Entf");
    assert!(s.pending_delete.is_none(), "{kind:?}: keine Rückfrage");
    commands::run_action(w, Action::ToggleVisibility);
    let s = &w.active_tab().state;
    assert_eq!(*s.document.visibility(), eyes, "{kind:?}: V");
}

#[test]
fn switching_off_drops_the_hidden_selection() {
    let mut w = Workspace::new(None, Config::default());
    let (p, u) = {
        let s = &mut w.active_tab_mut().state;
        s.set_origin_plane_shown(StandardPlane::XY, true);
        let p = offset(s, PlaneBase::Standard(StandardPlane::XY), 20.0);
        let u = ucs_at(s, AT);
        look(s, CameraMode::Perspective);
        (p, u)
    };
    switch_off_selected(&mut w, Pick::Plane(p), ObjectKind::ConstructionPlanes);
    assert_eq!(w.active_tab().state.selected_feature, None);
    // Im Baum bleibt die Ebene wählbar.
    let name = name_of(&w.active_tab().state, p);
    tree_click(&mut w.active_tab_mut().state, &name);
    assert_eq!(w.active_tab().state.selected_feature, Some(p));
    w.active_tab_mut()
        .state
        .toggle_object_kind(ObjectKind::ConstructionPlanes);
    // Kinderebene eines BKS.
    switch_off_selected(&mut w, Pick::UcsPart(u, XY), ObjectKind::ConstructionPlanes);
    tree_click(&mut w.active_tab_mut().state, &browser::ucs_part_name(XY));
    assert_eq!(
        w.active_tab().state.primary_pick(),
        Some(Pick::UcsPart(u, XY))
    );
    w.active_tab_mut()
        .state
        .toggle_object_kind(ObjectKind::ConstructionPlanes);
    // Das Kind fällt auch mit dem Dreibein weg.
    switch_off_selected(&mut w, Pick::UcsPart(u, XY), ObjectKind::Ucs);
    w.active_tab_mut().state.toggle_object_kind(ObjectKind::Ucs);
    // Grundebene.
    switch_off_selected(
        &mut w,
        Pick::OriginPlane(StandardPlane::XY),
        ObjectKind::OriginPlanes,
    );
    // Ein anderer Schalter lässt die Auswahl stehen.
    let s = &mut w.active_tab_mut().state;
    s.set_selection(Some(Pick::Plane(p)));
    s.toggle_object_kind(ObjectKind::Sketches);
    assert_eq!(s.primary_pick(), Some(Pick::Plane(p)));
}

// ---- Offene Skizze ----------------------------------------------------------------------------

#[test]
fn the_open_sketch_stays_visible_with_sketches_off() {
    let mut s = bare();
    let line = |s: &mut AppState, y: f64| {
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(id).unwrap();
        let sk = s.session_sketch_mut().unwrap().1;
        let a = sk.add_point(0.0, y).unwrap();
        let b = sk.add_point(40.0, y).unwrap();
        sk.add_line(a, b).unwrap();
        s.close_sketch();
        id
    };
    let first = line(&mut s, 0.0);
    let second = line(&mut s, 20.0);
    s.toggle_object_kind(ObjectKind::Sketches);
    assert!(s.feature_hidden_in_view(first));
    assert!(s.feature_hidden_in_view(second));
    s.open_sketch(first).unwrap();
    assert!(
        !s.feature_hidden_in_view(first),
        "die bearbeitete Skizze bleibt"
    );
    assert!(s.feature_hidden_in_view(second));
    let shown: Vec<FeatureId> = sketch_view::finished_sketches(&s)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(!shown.contains(&second), "{shown:?}");
    // Das Auge bleibt, wie es war.
    assert!(!s.is_feature_hidden(second));
    s.close_sketch();
    assert!(s.feature_hidden_in_view(first));
}

// ---- Einstellung ------------------------------------------------------------------------------

fn ws(root: &std::path::Path) -> Workspace {
    let config = Config::read_from(&root.join("config.json")).unwrap_or_default();
    let mut w = Workspace::new(Some(Library::open(root).unwrap()), config);
    w.config_path = root.join("config.json");
    w
}

#[test]
fn switches_survive_a_restart_and_do_not_change_the_document() {
    let root = common::temp_root("planora-object-visibility");
    let mut w = ws(&root);
    commands::observe(&mut w);
    let undo = w.active_tab().history().undo_len();
    w.active_tab_mut()
        .state
        .toggle_object_kind(ObjectKind::Sketches);
    w.active_tab_mut()
        .state
        .toggle_object_kind(ObjectKind::OriginPlaneNames);
    commands::observe(&mut w);
    w.observe_history(false);
    assert!(!w.active_tab().is_dirty());
    assert_eq!(w.active_tab().history().undo_len(), undo);
    let c = Config::read_from(&w.config_path).unwrap();
    assert_eq!(c.hidden_objects, ["origin_plane_names", "sketches"]);
    // Ein neuer Tab bekommt den Stand.
    w.new_tab();
    commands::observe(&mut w);
    assert!(!w.active_tab().state.object_visibility.sketches);
    // Neustart.
    let mut w = ws(&root);
    commands::observe(&mut w);
    let v = w.active_tab().state.object_visibility;
    assert!(!v.sketches && !v.origin_plane_names);
    assert!(v.origin_planes && v.ucs && v.construction_plane_names && v.cosmetic_threads);
    // Alles wieder an: nichts mehr in der Datei.
    w.active_tab_mut().state.toggle_all_work_features();
    commands::observe(&mut w);
    let text = std::fs::read_to_string(&w.config_path).unwrap();
    assert!(!text.contains("hidden_objects"), "{text}");
}

// ---- Navigationsleiste ------------------------------------------------------------------------

struct BarRig {
    screen: Screen,
    state: AppState,
}

impl BarRig {
    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        let state = &mut self.state;
        self.screen.frame_ui(events, &mut |ui| {
            viewport::show_in(ui, state, Some(SCREEN));
        })
    }

    fn settle(&mut self) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = self.frame(vec![]);
        }
        seen
    }

    fn click(&mut self, p: Pos2) -> Vec<Seen> {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![press(p, true)]);
        self.frame(vec![press(p, false)]);
        self.settle()
    }

    fn click_text(&mut self, seen: &[Seen], text: &str) -> Vec<Seen> {
        let at = common::find(seen, text)
            .unwrap_or_else(|| panic!("„{text}“ nicht zu sehen: {}", common::join(seen)))
            .rect
            .center();
        self.click(at)
    }

    fn open_menu(&mut self) -> Vec<Seen> {
        let display = nav_bar::button_rect(&self.screen.ctx, NavButton::Display).unwrap();
        let seen = self.click(display.center());
        // Drittes Untermenü nach „Darstellungsstil“ und „Kamera“.
        let y = |t: String| common::find(&seen, &t).map(|s| s.rect.center().y);
        let (style, camera, objects) = (
            y(tr!("menu-view-visual-style")).unwrap(),
            y(tr!("menu-view-camera")).unwrap(),
            y(tr!("menu-view-object-visibility")).expect("Objektsichtbarkeit fehlt"),
        );
        assert!(style < camera && camera < objects);
        self.click_text(&seen, &tr!("menu-view-object-visibility"))
    }
}

#[test]
fn display_settings_list_object_visibility_in_fusions_order() {
    let mut r = BarRig {
        screen: Screen::new(1920.0, 1080.0),
        state: AppState::new(),
    };
    r.settle();
    let seen = r.open_menu();
    let mut texts = vec![tr!("object-visibility-all")];
    texts.extend(ObjectKind::ALL.map(ObjectKind::label));
    let ys: Vec<f32> = texts
        .iter()
        .map(|t| {
            common::find(&seen, t)
                .unwrap_or_else(|| panic!("„{t}“ fehlt: {}", common::join(&seen)))
                .rect
                .center()
                .y
        })
        .collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{texts:?} {ys:?}");
    // Ein Klick schaltet den Eintrag und lässt das Dokument unverändert.
    let edits = r.state.document.edit_count();
    r.click_text(&seen, &ObjectKind::Sketches.label());
    assert!(!r.state.object_visibility.sketches);
    assert_eq!(r.state.document.edit_count(), edits);
    let seen = r.open_menu();
    r.click_text(&seen, &tr!("object-visibility-all"));
    assert!(r.state.object_visibility.all_on());
}

#[test]
fn entry_names_follow_fusion() {
    let de = [
        "Ursprungsebenen",
        "Namen der Ursprungsebenen",
        "Konstruktionsebenen",
        "Namen der Konstruktionsebenen",
        "Konstruktionsachsen",
        "Konstruktionspunkte",
        "Skizzen",
        "Benutzerkoordinatensysteme",
        "Kosmetische Gewinde",
    ];
    let en = [
        "Origin Planes",
        "Origin Plane Names",
        "Construction Planes",
        "Construction Plane Names",
        "Construction Axes",
        "Construction Points",
        "Sketches",
        "User Coordinate Systems",
        "Cosmetic Threads",
    ];
    for (lang, names, all, menu) in [
        (
            planora_i18n::german(),
            de,
            "Alle Arbeitselemente",
            "Objektsichtbarkeit",
        ),
        (
            planora_i18n::english(),
            en,
            "All Work Features",
            "Object Visibility",
        ),
    ] {
        planora_i18n::with_lang(&lang, || {
            let got: Vec<String> = ObjectKind::ALL.map(ObjectKind::label).to_vec();
            assert_eq!(got, names, "{}", lang.id());
            assert_eq!(tr!("object-visibility-all"), all);
            assert_eq!(tr!("menu-view-object-visibility"), menu);
            // In den Tasteneinstellungen steht der Menüname davor.
            let actions: Vec<String> = ObjectKind::ALL.map(|k| k.action().label()).to_vec();
            let want: Vec<String> = names.iter().map(|n| format!("{menu}: {n}")).collect();
            assert_eq!(actions, want, "{}", lang.id());
            assert_eq!(
                Action::ObjectVisibilityAll.label(),
                format!("{menu}: {all}")
            );
        });
    }
}

/// Die Einträge der „Objektsichtbarkeit“ sind Kästchen mit Haken wie in Fusion (über AccessKit):
/// an mit Haken, aus ohne; „Alle Arbeitselemente“ hat den Haken nur, wenn alle an sind.
#[test]
fn object_visibility_entries_are_check_boxes() {
    use egui::accesskit::{Role, Toggled};
    let mut current = ObjectVisibility::default();
    current.set(ObjectKind::ALL[0], false);
    let km = planora_app::keymap::Keymap::defaults();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    ctx.enable_accesskit();
    let mut seen: Vec<(String, Role, Option<Toggled>)> = Vec::new();
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = nav_bar::object_visibility_entries(ui, &km, current);
        });
        if let Some(u) = out.platform_output.accesskit_update.take() {
            seen = u
                .nodes
                .iter()
                .filter_map(|(_, n)| Some((n.label()?.to_string(), n.role(), n.toggled())))
                .collect();
        }
        out.drop_without_applying_deltas();
    }
    let state_of = |label: &str| {
        let (_, role, toggled) = seen
            .iter()
            .find(|(l, ..)| l.contains(label))
            .unwrap_or_else(|| panic!("Eintrag {label} fehlt: {seen:?}"));
        assert_eq!(*role, Role::CheckBox, "{label}");
        *toggled
    };
    assert_eq!(
        state_of(&tr!("object-visibility-all")),
        Some(Toggled::False)
    );
    for (i, kind) in ObjectKind::ALL.into_iter().enumerate() {
        let want = if i == 0 {
            Toggled::False
        } else {
            Toggled::True
        };
        assert_eq!(state_of(&kind.label()), Some(want), "{kind:?}");
    }
}
