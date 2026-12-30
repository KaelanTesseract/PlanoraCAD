//! „Skizze erstellen“ wie in Fusion: Mit passender Vorauswahl (Grundebene, Konstruktionsebene,
//! ebene Fläche) entsteht die Skizze sofort; sonst startet ein Wahlmodus, in dem ein Klick in der
//! Ansicht oder im Baum die Ebene wählt. Esc und Rechtsklick beenden ohne Rest. Bilder bei
//! 1920×1080.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::browser::{self, Folder};
use planora_app::state::{AppState, PendingPick};
use planora_app::{fonts, viewport};
use planora_exchange::ExchangeMesh;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};
use std::sync::Arc;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEWPORT: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

fn ctx() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    c
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(SCREEN),
        events,
        ..Default::default()
    }
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn click(pos: Pos2, b: PointerButton) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        button(pos, b, true),
        button(pos, b, false),
    ]
}

fn escape() -> Vec<Event> {
    vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }]
}

/// Mitte des ersten Textes, der mit `prefix` beginnt.
fn find_text(out: &egui::FullOutput, prefix: &str) -> Option<Pos2> {
    fn walk(shape: &egui::epaint::Shape, prefix: &str) -> Option<Pos2> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                Some(t.visual_bounding_rect().center())
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, prefix)),
            _ => None,
        }
    }
    out.shapes.iter().find_map(|c| walk(&c.shape, prefix))
}

fn tree_frame(
    c: &egui::Context,
    s: &mut AppState,
    events: Vec<Event>,
    prefix: &str,
) -> Option<Pos2> {
    let out = c.run_ui(raw(events), |ui| browser::show(ui, s));
    let r = find_text(&out, prefix);
    out.drop_without_applying_deltas();
    r
}

/// Klick auf die Zeile `row` des Baums.
fn click_row(s: &mut AppState, row: &str) {
    let c = ctx();
    let pos = tree_frame(&c, s, vec![], row).unwrap_or_else(|| panic!("Zeile {row}"));
    tree_frame(&c, s, click(pos, PointerButton::Primary), "");
    tree_frame(&c, s, vec![], "");
}

fn view_frames(s: &mut AppState, events: Vec<Vec<Event>>) {
    let c = ctx();
    for e in events {
        let out = c.run_ui(raw(e), |ui| viewport::show_in(ui, s, None));
        out.drop_without_applying_deltas();
    }
}

fn view_click(s: &mut AppState, p: Pos2, b: PointerButton) {
    view_frames(
        s,
        vec![
            vec![Event::PointerMoved(p)],
            vec![button(p, b, true)],
            vec![button(p, b, false)],
            vec![],
        ],
    );
}

fn look_from_above(s: &mut AppState, target: glam::Vec3) {
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        target,
        200.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.2,
    );
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
}

fn screen(s: &AppState, p: glam::Vec3) -> Pos2 {
    let v = s.camera().project(p, VIEWPORT).unwrap();
    pos2(v.x, v.y)
}

fn plane_of(s: &AppState, id: FeatureId) -> SketchPlane {
    match &s.document.feature(id).unwrap().kind {
        planora_feature::FeatureKind::Sketch(sk) => sk.plane.clone(),
        k => panic!("keine Skizze: {k:?}"),
    }
}

fn feature_count(s: &AppState) -> usize {
    s.document.features().len()
}

fn top_face(s: &AppState, i: usize) -> Id<Face> {
    let solid = &s.bodies[i].solid;
    let top_z = s.bodies[i].bounds.1.z;
    solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id)
                .is_some_and(|f| f.z.z > 0.5 && (f.origin.z - top_z).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Deckfläche")
}

#[test]
fn create_sketch_on_selected_origin_plane_opens_at_once() {
    let mut s = AppState::new();
    s.select_origin_plane(StandardPlane::XZ);
    let before = feature_count(&s);
    let id = s.start_create_sketch().unwrap().expect("sofort angelegt");
    assert_eq!(s.pending_pick, None);
    assert_eq!(s.open_sketch_id(), Some(id));
    assert_eq!(plane_of(&s, id), SketchPlane::Standard(StandardPlane::XZ));
    assert_eq!(feature_count(&s), before + 1);
}

#[test]
fn create_sketch_on_selected_construction_plane() {
    let mut s = AppState::new();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 10.0,
            to: None,
        })
        .unwrap();
    s.selected_feature = Some(plane);
    let id = s.start_create_sketch().unwrap().expect("sofort angelegt");
    assert_eq!(plane_of(&s, id), SketchPlane::OnPlane(plane));
    assert_eq!(s.open_sketch_id(), Some(id));
}

#[test]
fn create_sketch_on_selected_planar_face() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let face = top_face(&s, 0);
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face })));
    let id = s.start_create_sketch().unwrap().expect("sofort angelegt");
    assert!(matches!(plane_of(&s, id), SketchPlane::OnFace(_)));
    let frame = *s.document.sketch_of(id).unwrap().frame();
    assert!((frame.origin.z - 20.0).abs() < 1e-9, "{frame:?}");
}

#[test]
fn create_sketch_without_selection_starts_pick() {
    let mut s = AppState::new();
    let before = feature_count(&s);
    assert_eq!(s.start_create_sketch(), Ok(None));
    assert_eq!(s.pending_pick, Some(PendingPick::NewSketch));
    assert_eq!(feature_count(&s), before);
    assert_eq!(s.open_sketch_id(), None);
}

#[test]
fn create_sketch_with_edge_selected_clears_and_picks() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let edge = s.bodies[0].solid.edges.iter().next().unwrap().0;
    s.set_selection(Some(Pick::Edge(planora_render::EdgeRef { body: 0, edge })));
    assert_eq!(s.start_create_sketch(), Ok(None));
    assert_eq!(s.primary_pick(), None);
    assert_eq!(s.pending_pick, Some(PendingPick::NewSketch));
}

#[test]
fn create_sketch_pick_standard_plane_creates_and_opens() {
    let mut s = AppState::new();
    s.start_create_sketch().unwrap();
    s.tree_folders.set_open(Folder::Origin, true);
    click_row(&mut s, "YZ-Ebene");
    assert_eq!(s.pending_pick, None);
    let id = s.open_sketch_id().expect("Skizze offen");
    assert_eq!(plane_of(&s, id), SketchPlane::Standard(StandardPlane::YZ));
}

#[test]
fn create_sketch_pick_construction_plane_in_tree() {
    let mut s = AppState::new();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 10.0,
            to: None,
        })
        .unwrap();
    s.selected_feature = None;
    s.set_selection(None);
    s.start_create_sketch().unwrap();
    s.tree_folders.set_open(Folder::Construction, true);
    click_row(&mut s, "Ebene 1");
    assert_eq!(s.pending_pick, None);
    let id = s.open_sketch_id().expect("Skizze offen");
    assert_eq!(plane_of(&s, id), SketchPlane::OnPlane(plane));
}

#[test]
fn create_sketch_pick_face_in_view() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.set_selection(None);
    s.selected_body = None;
    s.start_create_sketch().unwrap();
    look_from_above(&mut s, glam::Vec3::new(10.0, 10.0, 10.0));
    let top = screen(&s, glam::Vec3::new(10.0, 10.0, 20.0));
    view_click(&mut s, top, PointerButton::Primary);
    assert_eq!(s.pending_pick, None);
    let id = s.open_sketch_id().expect("Skizze offen");
    assert!(matches!(plane_of(&s, id), SketchPlane::OnFace(_)));
}

#[test]
fn create_sketch_pick_curved_face_keeps_mode() {
    let mut s = AppState::new();
    s.create_cylinder(10.0, 20.0).unwrap();
    s.set_selection(None);
    s.selected_body = None;
    // Blick von vorn waagerecht auf die Mantelfläche, neben den Grundebenen (die im Wahlmodus
    // eingeblendet sind und durch den Zylinder gehen): Der Strahl kreuzt keine davon vorher.
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(0.0, 0.0, 10.0),
        200.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        planora_render::OrbitCamera::DEFAULT_PITCH,
    );
    s.camera_mut().look_along(-glam::Vec3::Y, glam::Vec3::Z);
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
    let before = feature_count(&s);
    s.start_create_sketch().unwrap();
    let side = screen(&s, glam::Vec3::new(5.0, -(75.0f32).sqrt(), 7.0));
    view_click(&mut s, side, PointerButton::Primary);
    assert_eq!(
        s.message.as_deref(),
        Some(planora_i18n::t("state-sketch-planar-only").as_str())
    );
    assert_eq!(s.pending_pick, Some(PendingPick::NewSketch));
    assert_eq!(feature_count(&s), before);
}

/// Die Absage zu einer gekrümmten Fläche gilt nur dem Wahlmodus: Wählt der nächste Klick eine Ebene
/// oder endet der Modus mit Esc, verschwindet sie.
#[test]
fn refused_face_message_goes_with_the_pick_mode() {
    use planora_app::plane_dialog::PlaneClick;
    let mut s = AppState::new();
    s.create_cylinder(10.0, 20.0).unwrap();
    let side = {
        let b = &s.bodies[0].solid;
        let curved = |f: &Face| !matches!(f.surface, planora_kernel::Surface::Plane { .. });
        b.faces.iter().find(|(_, f)| curved(f)).unwrap().0
    };
    let refused = PlaneClick::View(Pick::Face(FaceRef {
        body: 0,
        face: side,
    }));
    let planar_only = Some(planora_i18n::t("state-sketch-planar-only"));

    s.start_create_sketch().unwrap();
    s.pick_sketch_plane(refused);
    assert_eq!(s.message, planar_only);
    s.pick_sketch_plane(PlaneClick::Standard(StandardPlane::XZ));
    assert!(s.sketch_session.is_some(), "Skizze offen");
    assert_eq!(s.message, None);
    let sketch = s.sketch_features()[0].0;
    s.try_close_sketch().unwrap();

    s.start_create_sketch().unwrap();
    s.pick_sketch_plane(refused);
    assert_eq!(s.message, planar_only);
    s.cancel_pending_pick();
    assert_eq!(s.message, None, "Esc");

    s.start_redefine_sketch_plane(sketch).unwrap();
    s.pick_sketch_plane(refused);
    assert_eq!(s.message, planar_only);
    s.cancel_pending_pick();
    assert_eq!(s.message, None, "Esc beim Neufestlegen");
    // Ohne Wahlmodus bleibt eine fremde Meldung stehen.
    s.message = Some("andere".into());
    s.cancel_pending_pick();
    assert_eq!(s.message.as_deref(), Some("andere"));
}

#[test]
fn create_sketch_cancel_leaves_nothing() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.set_selection(None);
    s.selected_body = None;
    for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
        s.set_origin_plane_shown(p, false);
    }
    look_from_above(&mut s, glam::Vec3::new(10.0, 10.0, 10.0));
    let top = screen(&s, glam::Vec3::new(10.0, 10.0, 20.0));
    let before = feature_count(&s);
    let edits = s.document.edit_count();
    // Esc.
    s.start_create_sketch().unwrap();
    view_frames(
        &mut s,
        vec![vec![Event::PointerMoved(top)], escape(), vec![]],
    );
    assert_eq!(s.pending_pick, None);
    // Rechtsklick öffnet das Markierungsmenü (TP 8 E3), der Wahlmodus läuft weiter; Esc schließt
    // erst das Menü, dann den Wahlmodus.
    s.start_create_sketch().unwrap();
    view_click(&mut s, top, PointerButton::Secondary);
    assert!(s.marking.is_some(), "Rad offen");
    assert!(s.pending_pick.is_some(), "Wahlmodus läuft weiter");
    view_frames(&mut s, vec![escape(), vec![]]);
    assert!(s.marking.is_none() && s.pending_pick.is_some());
    view_frames(&mut s, vec![escape(), vec![]]);
    assert_eq!(s.pending_pick, None);
    assert_eq!(feature_count(&s), before);
    assert_eq!(s.document.edit_count(), edits);
    assert_eq!(s.primary_pick(), None);
    // Der Zeiger steht nach dem Rechtsklick noch über der Deckfläche: Normale Hervorhebung, keine
    // Grundebene mehr.
    assert_eq!(s.origin_hover, None);
    for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
        assert!(!s.is_origin_plane_shown(p), "{p:?} bleibt ausgeblendet");
    }
}

#[test]
fn create_sketch_closes_open_sketch_first() {
    let mut s = AppState::new();
    let a = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(a).unwrap();
    let before = feature_count(&s);
    assert_eq!(s.start_create_sketch(), Ok(None));
    assert_eq!(s.open_sketch_id(), None, "A geschlossen");
    assert_eq!(s.pending_pick, Some(PendingPick::NewSketch));
    s.cancel_pending_pick();
    assert_eq!(s.open_sketch_id(), None, "A bleibt geschlossen");
    assert_eq!(feature_count(&s), before);
}

#[test]
fn create_sketch_on_a_face_of_a_body_before_the_marker_is_allowed() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    // Marker vor das Verschieben: der Quader bleibt, der verschobene Körper ist nicht berechnet.
    s.document.set_marker(1).unwrap();
    s.refresh();
    let face = top_face(&s, 0);
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face })));
    let before = feature_count(&s);
    assert!(matches!(s.start_create_sketch(), Ok(Some(_))));
    assert_eq!(s.message, None, "keine Sperre");
    assert_eq!(s.pending_pick, None);
    assert_eq!(feature_count(&s), before + 1);
}

#[test]
fn create_sketch_mode_ends_on_restore() {
    let mut s = AppState::new();
    let snap = s.document.snapshot();
    s.start_create_sketch().unwrap();
    s.restore_document(snap).unwrap();
    assert_eq!(s.pending_pick, None);
}

/// Richtung von der Mitte zur Kamera und Bild-oben in Weltkoordinaten.
fn view_axes(s: &AppState) -> (glam::Vec3, glam::Vec3) {
    let to_cam = (s.camera().eye() - s.camera().target).normalize();
    let v = s.camera().view();
    let up = glam::Vec3::new(v.x_axis.y, v.y_axis.y, v.z_axis.y).normalize();
    (to_cam, up)
}

#[test]
fn create_sketch_view_direction_like_fusion() {
    use glam::Vec3;
    for (plane, to_cam, up) in [
        (StandardPlane::XY, Vec3::Z, Vec3::Y),
        (StandardPlane::XZ, -Vec3::Y, Vec3::Z),
        (StandardPlane::YZ, Vec3::X, Vec3::Z),
    ] {
        let mut s = AppState::new();
        s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
        s.select_origin_plane(plane);
        s.start_create_sketch().unwrap().expect("angelegt");
        let (c, u) = view_axes(&s);
        assert!((c - to_cam).length() < 0.02, "{plane:?}: Blick {c:?}");
        assert!((u - up).length() < 0.02, "{plane:?}: oben {u:?}");
    }
}

// ---- Ausgeblendete Grundebenen im Wahlmodus (Task 2) -------------------------------------------

fn hide_origin(s: &mut AppState) {
    for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
        s.set_origin_plane_shown(p, false);
    }
}

fn origin_shown(s: &AppState) -> Vec<bool> {
    [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ]
        .into_iter()
        .map(|p| s.is_origin_plane_shown(p))
        .collect()
}

#[test]
fn hidden_origin_planes_show_while_picking() {
    let mut s = AppState::new();
    hide_origin(&mut s);
    assert_eq!(s.origin_plane_rects().len(), 0);
    s.start_create_sketch().unwrap();
    assert_eq!(s.origin_plane_rects().len(), 3);
    assert_eq!(origin_shown(&s), vec![false; 3], "Sichtbarkeit unverändert");
    s.cancel_pending_pick();
    assert_eq!(s.origin_plane_rects().len(), 0);
}

#[test]
fn hidden_origin_plane_is_hit_while_picking() {
    use planora_app::plane_dialog::PlaneClick;
    use planora_app::state::PickFilter;
    let mut s = AppState::new();
    hide_origin(&mut s);
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
    s.camera_mut().look_along(glam::Vec3::Z, glam::Vec3::Y);
    s.camera_mut().distance = 200.0;
    let p = screen(&s, glam::Vec3::new(10.0, 10.0, 0.0));
    let cursor = glam::Vec2::new(p.x, p.y);
    assert_eq!(s.plane_click_at(cursor, VIEWPORT, PickFilter::BASES), None);
    s.start_create_sketch().unwrap();
    assert_eq!(
        s.plane_click_at(cursor, VIEWPORT, PickFilter::BASES),
        Some(PlaneClick::Standard(StandardPlane::XY))
    );
    // Ein Klick in der Ansicht legt die Skizze auf die ausgeblendete Ebene.
    view_click(&mut s, p, PointerButton::Primary);
    let id = s.open_sketch_id().expect("Skizze offen");
    assert_eq!(plane_of(&s, id), SketchPlane::Standard(StandardPlane::XY));
    assert_eq!(origin_shown(&s), vec![false; 3]);
    s.close_sketch();
    assert_eq!(s.plane_click_at(cursor, VIEWPORT, PickFilter::BASES), None);
}

#[test]
fn redefine_sketch_plane_shows_hidden_origin_planes() {
    let mut s = AppState::new();
    let sketch = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    hide_origin(&mut s);
    s.start_redefine_sketch_plane(sketch).unwrap();
    assert_eq!(s.origin_plane_rects().len(), 3);
}

// ---- Abschlussprüfung ---------------------------------------------------------------------------

#[test]
fn other_commands_end_the_create_sketch_pick() {
    use planora_app::app::{self, CreateKind};
    use planora_app::workspace::Workspace;
    use planora_kernel::BoolOp;
    use planora_project::config::Config;
    let mut w = Workspace::new(None, Config::default());
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(4.0))
        .unwrap();
    for kind in [
        CreateKind::Box,
        CreateKind::Cylinder,
        CreateKind::Sphere,
        CreateKind::Cone,
    ] {
        let s = &mut w.active_tab_mut().state;
        s.set_selection(None);
        s.selected_body = None;
        s.start_create_sketch().unwrap();
        app::do_create(&mut w, kind);
        assert_eq!(w.active_tab().state.pending_pick, None, "{kind:?}");
        w.active_tab_mut().dialog = None;
    }
    let s = &mut w.active_tab_mut().state;
    s.start_create_sketch().unwrap();
    app::open_boolean(&mut w, BoolOp::Union);
    assert_eq!(w.active_tab().state.pending_pick, None, "Vereinigen");
}

#[test]
fn blocked_preselection_keeps_other_pick_state() {
    // Der gewählte Körper ist ein Netz-Körper (Netze haben keine ebenen Flächen, sie lassen
    // keine Skizze zu): abgelehnt mit Hinweis, nichts weiter geändert.
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.import_mesh("Würfel", Arc::new(cube_mesh()), 10.0)
        .unwrap();
    let mesh = (0..s.bodies.len())
        .find(|&i| s.is_mesh(i))
        .expect("Netz-Körper");
    let face = top_face(&s, 0);
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face })));
    s.selected_body = Some(mesh);
    assert!(s.selected_is_mesh());
    s.edge_picking = true;
    let before = s.document.features().len();
    assert_eq!(
        s.start_create_sketch(),
        Err(planora_app::state::mesh_locked_hint())
    );
    assert!(s.edge_picking, "abgelehnt: nichts weiter geändert");
    assert_eq!(s.pending_pick, None);
    assert_eq!(s.document.features().len(), before);
}

#[test]
fn tree_hint_names_create_sketch() {
    assert!(planora_i18n::t("tree-plane-hint").contains("Skizze erstellen"));
    assert!(planora_i18n::t("tree-no-sketches").contains("Skizze erstellen"));
    assert!(!planora_i18n::t("tree-plane-new-sketch-hint").is_empty());
}

/// Handtest: Nach „Skizze fertig stellen“ ist die Vorauswahl nicht mehr gewählt, der nächste Aufruf
/// wählt neu (wie Fusion).
#[test]
fn preselection_is_consumed() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let face = top_face(&s, 0);
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face })));
    s.start_create_sketch().unwrap().expect("sofort angelegt");
    s.close_sketch();
    assert_eq!(s.primary_pick(), None);
    assert_eq!(
        s.start_create_sketch(),
        Ok(None),
        "zweiter Aufruf wählt neu"
    );

    let mut s = AppState::new();
    s.select_origin_plane(StandardPlane::XY);
    s.start_create_sketch().unwrap().expect("sofort angelegt");
    s.close_sketch();
    assert_eq!(s.selected_origin_plane(), None);
}

/// Handtest: Die Ebene unter dem Zeiger hebt sich deutlich ab (Fläche fast doppelt so deckend
/// wie die übrigen, in beiden Farbschemen).
#[test]
fn hovered_plane_stands_out_clearly() {
    for dark in [true, false] {
        let col = planora_app::theme::sketch_colors(dark);
        let (a, b) = (col.plane_fill.a() as u32, col.plane_fill_active.a() as u32);
        assert!(b * 10 >= a * 25, "dark={dark}: Deckkraft {a} → {b}");
    }
}

#[test]
fn a_shown_origin_plane_behind_a_pick_only_one_wins() {
    // Rest aus dem Teilprojekt: XZ ist im Baum ausgeblendet und nur für die Wahl eingeblendet, XY
    // ist sichtbar. Der Strahl trifft erst XZ, dann XY: Die sichtbare Ebene gewinnt, die nur
    // eingeblendete steht wie hinter Flächen zurück.
    use planora_app::plane_dialog::PlaneClick;
    use planora_app::state::PickFilter;
    let mut s = AppState::new();
    // Ab Werk ist „Ursprung“ ausgeblendet: nur XY einblenden.
    s.set_origin_plane_shown(StandardPlane::XY, true);
    s.set_origin_plane_shown(StandardPlane::XZ, false);
    s.set_origin_plane_shown(StandardPlane::YZ, false);
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
    s.camera_mut()
        .look_along(glam::Vec3::new(0.0, -1.0, 1.0), glam::Vec3::Z);
    s.camera_mut().distance = 200.0;
    s.start_create_sketch().unwrap();
    let p = screen(&s, glam::Vec3::new(10.0, 10.0, 0.0));
    let cursor = glam::Vec2::new(p.x, p.y);
    assert_eq!(
        s.plane_click_at(cursor, VIEWPORT, PickFilter::BASES),
        Some(PlaneClick::Standard(StandardPlane::XY))
    );
    // Ohne sichtbare Ebene dahinter trifft die nur eingeblendete.
    s.set_origin_plane_shown(StandardPlane::XY, false);
    assert_eq!(
        s.plane_click_at(cursor, VIEWPORT, PickFilter::BASES),
        Some(PlaneClick::Standard(StandardPlane::XZ))
    );
}

fn cube_mesh() -> ExchangeMesh {
    ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    }
}

/// Handtest dev.10, Teil 5: Beim Wählen der Skizzenebene gewinnt eine Grundebene, die vor einem
/// Körper liegt; dahinter und in seiner Fläche gewinnt der Körper.
#[test]
fn an_origin_plane_in_front_of_a_body_is_picked_for_the_sketch() {
    use planora_app::plane_dialog::PlaneClick;
    use planora_app::state::PickFilter;
    let mut s = AppState::new();
    s.create_cylinder(15.0, 10.0).unwrap();
    hide_origin(&mut s);
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
    s.camera_mut()
        .look_along(glam::Vec3::new(0.0, 1.0, 0.0), glam::Vec3::Z);
    s.camera_mut().distance = 200.0;
    s.start_create_sketch().unwrap();
    // XZ geht durch die Zylinderachse: Von schräg oben liegt sein Rand über dem Deckel vorn.
    s.camera_mut()
        .look_along(glam::Vec3::new(0.0, -1.0, 1.0), glam::Vec3::Z);
    let rects = s.origin_plane_rects();
    let xz = rects
        .iter()
        .find(|(p, _)| *p == StandardPlane::XZ)
        .unwrap()
        .1;
    let top = xz.corners().into_iter().map(|c| c.z).fold(0.0, f64::max);
    assert!(top > 14.0, "XZ ragt über den Zylinder: {top}");
    let at = |s: &AppState, p: glam::Vec3| {
        let p = screen(s, p);
        s.plane_click_at(glam::Vec2::new(p.x, p.y), VIEWPORT, PickFilter::BASES)
    };
    // Dieser Punkt der Ebene liegt vor der hinteren Hälfte des Deckels.
    let front = glam::Vec3::new(5.0, 0.0, 13.0);
    assert_eq!(at(&s, front), Some(PlaneClick::Standard(StandardPlane::XZ)));
    // Auf der vorderen Hälfte des Deckels liegt die Ebene dahinter.
    let lid = at(&s, glam::Vec3::new(5.0, -8.0, 10.0));
    assert!(
        matches!(lid, Some(PlaneClick::View(Pick::Face(_)))),
        "{lid:?}"
    );
}
