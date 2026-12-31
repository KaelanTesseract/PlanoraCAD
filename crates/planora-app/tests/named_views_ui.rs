//! TP 8 E2 Task 17: Benannte Ansichten anwenden, Start des Dokuments (Einpassen / fester
//! Abstand, zurücksetzen), Vorne/Oben aus der aktuellen Ansicht (Würfelrahmen), Würfelmenü,
//! Schreibschutz (Spec §5.5, §5.7, §5.11).

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::named_views::FrontOrTop;
use planora_app::state::AppState;
use planora_app::view_panes::view_cam;
use planora_app::workspace::Workspace;
use planora_app::{fonts, viewport};
use planora_feature::CameraMode;
use planora_math::{DVec3, Frame};
use planora_project::config::Config;
use planora_render::{CubeRegion, OrbitCamera, Projection, ViewFace, current_region};

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn ws() -> Workspace {
    Workspace::new(None, Config::default())
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn observe(w: &mut Workspace) {
    w.observe_history(false);
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn label(w: &mut Workspace) -> Option<String> {
    w.active_tab_mut().undo_label()
}

fn iso() -> CubeRegion {
    CubeRegion::Corner {
        x: ViewFace::Right,
        y: ViewFace::Front,
        z: ViewFace::Top,
    }
}

fn near(a: glam::Vec3, b: glam::Vec3) -> bool {
    (a - b).length() < 1e-4
}

fn dnear(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

/// Gleiche Ausrichtung (Quaternion bis aufs Vorzeichen).
fn same_rotation(a: &OrbitCamera, b: &OrbitCamera) -> bool {
    near(a.right(), b.right()) && near(a.up(), b.up()) && near(a.back(), b.back())
}

/// Blick leicht schräg von der +x-Seite (Ansicht „Rechts“, um 1° um z und 0,5° gekippt).
fn oblique_right(s: &mut AppState) {
    let cam = s.camera_mut();
    cam.set_view(ViewFace::Right);
    let tilt = glam::Quat::from_axis_angle(glam::Vec3::Z, 1f32.to_radians())
        * glam::Quat::from_axis_angle(glam::Vec3::Y, 0.5f32.to_radians());
    let r = cam.rotation();
    cam.set_rotation(tilt * r);
}

/// Legt eine Ansicht an und beendet das Umbenennen in der Zeile, dann ein Bild.
fn create(w: &mut Workspace) -> planora_feature::NamedViewId {
    let s = st(w);
    let id = s.create_named_view().unwrap();
    s.named_view_rename = None;
    observe(w);
    id
}

#[test]
fn create_names_and_is_one_undo_step() {
    let mut w = ws();
    observe(&mut w);
    let steps = undo_len(&w);
    let stem = tr("named-view-name-stem");
    let s = st(&mut w);
    let a = s.create_named_view().unwrap();
    let first = format!("{stem}1");
    assert_eq!(s.document.named_views().get(a).unwrap().name, first);
    // Das Umbenennen in der Zeile ist offen (wie bei den Auswahlsätzen).
    assert_eq!(s.named_view_rename, Some((a, first.clone())));
    s.named_view_rename = None;
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(label(&mut w), Some(tr("undo-named-view-create")));
    let b = create(&mut w);
    assert_eq!(
        st(&mut w).document.named_views().get(b).unwrap().name,
        format!("{stem}2")
    );
    assert_eq!(undo_len(&w), steps + 2);
    // Die Kamera der Ansicht ist die des aktiven Fensters.
    let s = st(&mut w);
    let cam = view_cam(s.panes().active());
    assert_eq!(s.document.named_views().get(b).unwrap().cam, cam);
    w.active_tab_mut().undo().unwrap();
    assert!(st(&mut w).document.named_views().get(b).is_none());
    assert!(st(&mut w).document.named_views().get(a).is_some());
}

#[test]
fn apply_restores_camera_and_mode_in_active_pane() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    s.set_camera_mode(CameraMode::Orthographic);
    oblique_right(s);
    s.camera_mut().target = glam::Vec3::new(1.0, 2.0, 3.0);
    s.camera_mut().distance = 77.0;
    let saved = *s.camera();
    let id = create(&mut w);
    let steps = undo_len(&w);
    let edits = st(&mut w).document.edit_count();
    // Kamera und Kameraart ändern, Drehpunkt setzen.
    let s = st(&mut w);
    s.set_camera_mode(CameraMode::Perspective);
    s.camera_mut().orbit(40.0, 25.0);
    s.camera_mut().target = glam::Vec3::new(-5.0, 0.0, 9.0);
    s.camera_mut().distance = 300.0;
    s.panes_mut().active_mut().pivot = Some(DVec3::new(1.0, 1.0, 1.0));
    assert!(s.apply_named_view(id));
    let got = *s.camera();
    assert!(near(got.target, saved.target), "{:?}", got.target);
    assert!((got.distance - saved.distance).abs() < 1e-4);
    assert!(same_rotation(&got, &saved));
    assert_eq!(s.panes().active().mode, CameraMode::Orthographic);
    assert_eq!(s.camera().projection, Projection::Orthographic);
    assert_eq!(s.panes().active().pivot, None);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps, "Anwenden ist kein Rückgängig-Schritt");
    assert_eq!(st(&mut w).document.edit_count(), edits, "nicht geändert");
    // Eine unbekannte Ansicht tut nichts.
    let s = st(&mut w);
    let before = *s.camera();
    assert!(!s.apply_named_view(planora_feature::NamedViewId(999)));
    assert_eq!(*s.camera(), before);
}

#[test]
fn rename_and_delete_are_one_undo_step_each() {
    let mut w = ws();
    observe(&mut w);
    let id = create(&mut w);
    let steps = undo_len(&w);
    let s = st(&mut w);
    let old = s.document.named_views().get(id).unwrap().name.clone();
    assert!(s.rename_named_view(id, "   ").is_err());
    assert_eq!(
        s.message.as_deref(),
        Some(tr("named-view-name-empty").as_str())
    );
    assert_eq!(s.document.named_views().get(id).unwrap().name, old);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps, "ungültig: nichts geändert");
    st(&mut w).rename_named_view(id, "Detail").unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(label(&mut w), Some(tr("undo-named-view-rename")));
    // Gleicher Name: kein Schritt.
    st(&mut w).rename_named_view(id, "Detail").unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    // Umbenennen über die Zeile.
    st(&mut w).named_view_rename = Some((id, "Seite".into()));
    st(&mut w).commit_named_view_rename().unwrap();
    assert_eq!(st(&mut w).named_view_rename, None);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 2);
    st(&mut w).delete_named_view(id).unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 3);
    assert_eq!(label(&mut w), Some(tr("undo-named-view-delete")));
    assert!(st(&mut w).document.named_views().user.is_empty());
    assert_eq!(
        st(&mut w).delete_named_view(id),
        Err(tr("named-view-unknown"))
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(
        st(&mut w).document.named_views().get(id).unwrap().name,
        "Seite"
    );
}

#[test]
fn set_home_fit_and_fixed_distance() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(100.0)).unwrap();
    observe(&mut w);
    let steps = undo_len(&w);
    // Einpassen: Start blickt von oben und passt nach dem Anspringen ein.
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Top);
    s.camera_mut().distance *= 5.0;
    s.set_home_from_view(true).unwrap();
    let home = s.document.named_views().home.unwrap();
    assert!(home.fit);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(label(&mut w), Some(tr("undo-home-set")));
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Left);
    s.camera_mut().distance = 3000.0;
    s.go_home();
    let got = *s.camera();
    assert_eq!(
        current_region(&got, 2.0),
        Some(CubeRegion::Face(ViewFace::Top))
    );
    s.frame_all();
    assert!(
        (got.distance - s.camera().distance).abs() < 1e-3,
        "eingepasst: {} statt {}",
        got.distance,
        s.camera().distance
    );
    assert!(near(got.target, s.camera().target));
    // Fester Abstand: Ziel und Abstand wie gespeichert.
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Front);
    s.camera_mut().target = glam::Vec3::new(5.0, 6.0, 7.0);
    s.camera_mut().distance = 500.0;
    s.set_home_from_view(false).unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 2);
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Left);
    s.camera_mut().distance = 30.0;
    s.go_home();
    assert!((s.camera().distance - 500.0).abs() < 1e-3);
    assert!(near(s.camera().target, glam::Vec3::new(5.0, 6.0, 7.0)));
    assert_eq!(
        current_region(s.camera(), 2.0),
        Some(CubeRegion::Face(ViewFace::Front))
    );
    assert!(!s.document.named_views().home.unwrap().fit);
    // Eine ungültige Kamera wird abgewiesen, nichts geändert.
    let edits = s.document.edit_count();
    s.camera_mut().distance = f32::NAN;
    assert_eq!(
        s.set_home_from_view(true),
        Err(tr("named-view-camera-invalid"))
    );
    assert_eq!(s.document.edit_count(), edits);
}

/// Ein neues Dokument beginnt mit genau dem Blick, den der Haus-Knopf ergibt (wie Fusion); auch ein
/// geöffnetes, samt eigenem Start und festgelegter Vorderseite.
#[test]
fn documents_open_with_the_home_view() {
    let same = |a: glam::Quat, b: glam::Quat| a.dot(b).abs() > 1.0 - 1e-6;
    let mut w = ws();
    w.new_tab();
    let s = st(&mut w);
    let start = s.camera().rotation();
    s.go_home();
    assert!(same(start, s.camera().rotation()), "neues Dokument");

    let reopen = |s: &AppState| AppState::from_snapshot(s.document.snapshot()).unwrap();
    s.set_view(ViewFace::Right);
    s.set_front_from_view(FrontOrTop::Front).unwrap();
    let mut opened = reopen(s);
    let start = opened.camera().rotation();
    opened.go_home();
    assert!(same(start, opened.camera().rotation()), "Vorderseite");

    let s = st(&mut w);
    s.set_view(ViewFace::Top);
    s.camera_mut().distance = 777.0;
    s.set_home_from_view(false).unwrap();
    let mut opened = reopen(s);
    let (start, distance) = (opened.camera().rotation(), opened.camera().distance);
    assert!(!opened.fit_pending, "fester Start wird nicht eingepasst");
    opened.go_home();
    assert!(same(start, opened.camera().rotation()), "eigener Start");
    assert_eq!((distance, opened.camera().distance), (777.0, 777.0));
}

#[test]
fn reset_home_is_factory_iso() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(100.0)).unwrap();
    observe(&mut w);
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Top);
    s.set_home_from_view(false).unwrap();
    observe(&mut w);
    let steps = undo_len(&w);
    st(&mut w).reset_home().unwrap();
    assert_eq!(st(&mut w).document.named_views().home, None);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(label(&mut w), Some(tr("undo-home-reset")));
    // Ohne Start: nichts zurückzusetzen, kein Schritt.
    st(&mut w).reset_home().unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Left);
    s.camera_mut().distance = 3000.0;
    s.go_home();
    let got = *s.camera();
    assert_eq!(current_region(&got, 2.0), Some(iso()));
    s.frame_all();
    assert!((got.distance - s.camera().distance).abs() < 1e-3);
}

#[test]
fn set_front_from_oblique_view_rounds_to_axes() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    observe(&mut w);
    let steps = undo_len(&w);
    let s = st(&mut w);
    let bounds = s.bodies[0].bounds;
    let features = s.document.features().len();
    oblique_right(s);
    let cam = *s.camera();
    s.set_front_from_view(FrontOrTop::Front).unwrap();
    let f = s.document.named_views().front_frame.unwrap();
    // Vorne (−y des Würfels) schaut nun auf +x, oben bleibt +z.
    assert!(dnear(-f.y, DVec3::X), "{f:?}");
    assert!(dnear(f.z, DVec3::Z), "{f:?}");
    assert!(dnear(f.x, DVec3::Y), "{f:?}");
    assert!(f.is_orthonormal(1e-12));
    assert_eq!(
        current_region(&s.camera().in_frame(s.cube_frame()), 2.0),
        Some(CubeRegion::Face(ViewFace::Front))
    );
    // Welt und Modell unverändert, die Kamera bleibt stehen.
    assert_eq!(*s.camera(), cam);
    assert_eq!(s.bodies[0].bounds, bounds);
    assert_eq!(s.document.features().len(), features);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    assert_eq!(label(&mut w), Some(tr("undo-front-set")));

    // Oben aus einem Blick leicht schräg von +y: Oben des Würfels schaut auf +y, im Bild oben
    // (+y der Oben-Ansicht) liegt +z.
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Back);
    let r = s.camera().rotation();
    s.camera_mut()
        .set_rotation(glam::Quat::from_axis_angle(glam::Vec3::Z, 0.7f32.to_radians()) * r);
    s.set_front_from_view(FrontOrTop::Top).unwrap();
    let f = s.document.named_views().front_frame.unwrap();
    assert!(dnear(f.z, DVec3::Y), "{f:?}");
    assert!(dnear(f.y, DVec3::Z), "{f:?}");
    // Rechtshändig: x = y × z = z × y = −x (im Bild rechts, von +y aus gesehen).
    assert!(dnear(f.x, -DVec3::X), "{f:?}");
    assert_eq!(
        current_region(&s.camera().in_frame(s.cube_frame()), 2.0),
        Some(CubeRegion::Face(ViewFace::Top))
    );
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 2);

    // Vorne zurücksetzen: Weltachsen, ein Schritt; zweimal ändert nichts.
    st(&mut w).reset_front().unwrap();
    assert_eq!(st(&mut w).document.named_views().front_frame, None);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 3);
    assert_eq!(label(&mut w), Some(tr("undo-front-reset")));
    st(&mut w).reset_front().unwrap();
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 3);

    // Vorne aus der Ansicht „Vorne“ der Weltachsen: Einheitsrahmen → kein Rahmen, kein Schritt.
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Front);
    s.set_front_from_view(FrontOrTop::Front).unwrap();
    assert_eq!(s.document.named_views().front_frame, None);
    observe(&mut w);
    assert_eq!(undo_len(&w), steps + 3);
}

/// Spec §5.2 / Entscheidung P6: „Perspektivisch mit orthogonalen Flächen“ prüft die Flächen des
/// Würfels in dessen Ausrichtung.
#[test]
fn after_set_front_the_new_front_view_is_parallel_in_ortho_faces_mode() {
    let mut s = AppState::new();
    s.set_camera_mode(CameraMode::PerspectiveOrthoFaces);
    oblique_right(&mut s);
    s.set_front_from_view(FrontOrTop::Front).unwrap();
    s.set_view(ViewFace::Front);
    assert!(near(s.camera().back(), glam::Vec3::X));
    s.set_camera_mode(CameraMode::PerspectiveOrthoFaces);
    assert_eq!(s.camera().projection, Projection::Orthographic);
    // Ein schräger Rahmen (aus einer Datei): Die Vorderansicht des Würfels liegt nicht auf einer
    // Weltachse und ist trotzdem parallel; die Welt-Vorderansicht ist es nicht.
    let (sn, cs) = 30f64.to_radians().sin_cos();
    let frame = Frame {
        origin: DVec3::ZERO,
        x: DVec3::new(cs, sn, 0.0),
        y: DVec3::new(-sn, cs, 0.0),
        z: DVec3::Z,
    };
    assert!(s.document.set_front_frame(Some(frame)).unwrap());
    s.set_view(ViewFace::Front);
    s.set_camera_mode(CameraMode::PerspectiveOrthoFaces);
    assert_eq!(s.camera().projection, Projection::Orthographic);
    s.camera_mut().set_view(ViewFace::Front);
    s.set_camera_mode(CameraMode::PerspectiveOrthoFaces);
    assert_eq!(s.camera().projection, Projection::Perspective);
}

// Würfel in der Ansicht -------------------------------------------------------------------------

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

const FREE: Rect = Rect {
    min: pos2(300.0, 90.0),
    max: pos2(1600.0, 1000.0),
};

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    ctx
}

fn frame(ctx: &egui::Context, s: &mut AppState, events: Vec<Event>) -> Vec<ClippedShape> {
    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        },
        |ui| {
            viewport::show_in(ui, s, Some(FREE));
            viewport::remember_keyboard_focus(ui.ctx());
        },
    );
    let shapes = out.shapes.clone();
    out.drop_without_applying_deltas();
    shapes
}

fn press(p: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn click_with(ctx: &egui::Context, s: &mut AppState, p: Pos2, button: PointerButton) {
    for events in [
        vec![Event::PointerMoved(p)],
        vec![Event::PointerMoved(p), press(p, button, true)],
        vec![press(p, button, false)],
        vec![],
        vec![],
    ] {
        frame(ctx, s, events);
    }
}

fn texts(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
            Shape::Text(t) => out.push((
                t.galley.text().to_string(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn text_center(ctx: &egui::Context, s: &mut AppState, text: &str) -> Option<Pos2> {
    texts(&frame(ctx, s, vec![]))
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| r.center())
}

fn cube() -> Rect {
    viewport::cube_rect(FREE)
}

#[test]
fn standard_views_follow_front_frame() {
    let ctx = context();
    let mut s = AppState::new();
    frame(&ctx, &mut s, vec![]);
    oblique_right(&mut s);
    s.set_front_from_view(FrontOrTop::Front).unwrap();
    s.go_home();
    frame(&ctx, &mut s, vec![]);
    // Würfelklick auf „Oben“ (Klickpunkt aus dem Würfel in seiner Ausrichtung).
    let framed = s.camera().in_frame(s.cube_frame());
    let at = viewport::region_point(&framed, cube(), CubeRegion::Face(ViewFace::Top))
        .expect("Oben klickbar");
    click_with(&ctx, &mut s, at, PointerButton::Primary);
    let clicked = *s.camera();
    // Oben bleibt +z; im Bild oben liegt die Rückseite des Würfels (−x der Welt).
    assert!(near(clicked.back(), glam::Vec3::Z), "{:?}", clicked.back());
    assert!(near(clicked.up(), glam::Vec3::NEG_X), "{:?}", clicked.up());
    s.camera_mut().set_view(ViewFace::Left);
    s.apply_standard_named(ViewFace::Top);
    assert!(same_rotation(s.camera(), &clicked));
    // Vorne und Rechts ebenso.
    s.apply_standard_named(ViewFace::Front);
    assert!(near(s.camera().back(), glam::Vec3::X));
    assert!(near(s.camera().up(), glam::Vec3::Z));
    s.apply_standard_named(ViewFace::Right);
    assert!(near(s.camera().back(), glam::Vec3::Y));
    // Das Menü „Ansicht“ (gleicher Weg) folgt ebenso.
    s.set_view(ViewFace::Top);
    assert!(same_rotation(s.camera(), &clicked));
}

#[test]
fn read_only_blocks_view_edits() {
    let mut w = ws();
    observe(&mut w);
    let id = create(&mut w);
    let s = st(&mut w);
    s.camera_mut().set_view(ViewFace::Top);
    s.set_home_from_view(true).unwrap();
    s.camera_mut().set_view(ViewFace::Left);
    observe(&mut w);
    let edits = st(&mut w).document.edit_count();
    let steps = undo_len(&w);
    let locked = tr("shell-old-version-readonly");
    let s = st(&mut w);
    s.read_only_view = true;
    assert_eq!(s.create_named_view(), Err(locked.clone()));
    assert_eq!(s.rename_named_view(id, "X"), Err(locked.clone()));
    assert_eq!(s.delete_named_view(id), Err(locked.clone()));
    assert_eq!(s.set_home_from_view(false), Err(locked.clone()));
    assert_eq!(s.reset_home(), Err(locked.clone()));
    oblique_right(s);
    assert_eq!(
        s.set_front_from_view(FrontOrTop::Front),
        Err(locked.clone())
    );
    assert_eq!(s.set_front_from_view(FrontOrTop::Top), Err(locked.clone()));
    assert_eq!(s.reset_front(), Err(locked.clone()));
    assert_eq!(s.message.as_deref(), Some(locked.as_str()));
    assert_eq!(s.document.edit_count(), edits, "nichts geändert");
    // Anwenden und Start gehen.
    s.camera_mut().set_view(ViewFace::Left);
    assert!(s.apply_named_view(id));
    s.go_home();
    assert_eq!(
        current_region(s.camera(), 2.0),
        Some(CubeRegion::Face(ViewFace::Top))
    );
    observe(&mut w);
    assert_eq!(undo_len(&w), steps);
}

#[test]
fn cube_menu_set_home_entries_exist() {
    let ctx = context();
    let mut s = AppState::new();
    s.create_box(DVec3::splat(50.0)).unwrap();
    frame(&ctx, &mut s, vec![]);
    s.camera_mut().set_view(ViewFace::Top);
    frame(&ctx, &mut s, vec![]);
    click_with(&ctx, &mut s, cube().center(), PointerButton::Secondary);
    let shown: Vec<String> = texts(&frame(&ctx, &mut s, vec![]))
        .into_iter()
        .map(|t| t.0)
        .collect();
    for key in [
        "cube-menu-set-home",
        "cube-menu-reset-home",
        "cube-menu-set-front",
        "cube-menu-set-top",
        "cube-menu-reset-front",
    ] {
        assert!(
            shown.iter().any(|t| t.starts_with(&tr(key))),
            "{key} fehlt in {shown:?}"
        );
    }
    // Untermenü „Aktuelle Ansicht als Start festlegen ▸ Fester Abstand“.
    let at = texts(&frame(&ctx, &mut s, vec![]))
        .into_iter()
        .find(|(t, _)| t.starts_with(&tr("cube-menu-set-home")))
        .map(|(_, r)| r.center())
        .unwrap();
    for _ in 0..3 {
        frame(&ctx, &mut s, vec![Event::PointerMoved(at)]);
    }
    let fixed = text_center(&ctx, &mut s, &tr("cube-menu-home-fixed")).expect("Untermenü offen");
    assert!(text_center(&ctx, &mut s, &tr("cube-menu-home-fit")).is_some());
    click_with(&ctx, &mut s, fixed, PointerButton::Primary);
    let home = s.document.named_views().home.expect("Start gesetzt");
    assert!(!home.fit);
    assert!(dnear_eps(home.cam.rotation * DVec3::Z, DVec3::Z, 1e-6));
}

fn dnear_eps(a: DVec3, b: DVec3, eps: f64) -> bool {
    (a - b).length() < eps
}

// ---- Browser-Ordner „Benannte Ansichten“ (Task 18) --------------------------------------------

mod browser_folder {
    use super::*;
    use planora_app::browser::{self, Folder};

    /// Ein Browserfenster: zeichnet `browser::show_with` und merkt sich Texte und Zeilen.
    struct Win {
        ctx: egui::Context,
        time: f64,
        read_only: bool,
        seen: Vec<(String, Rect)>,
    }

    impl Win {
        fn new() -> Win {
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts::definitions());
            planora_app::theme::apply(&ctx, true);
            Win {
                ctx,
                time: 0.0,
                read_only: false,
                seen: Vec::new(),
            }
        }

        fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let read_only = self.read_only;
            let out = self.ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 900.0))),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |ui| browser::show_with(ui, s, read_only),
            );
            self.seen = texts(&out.shapes);
            out.drop_without_applying_deltas();
        }

        fn settle(&mut self, s: &mut AppState) {
            for _ in 0..3 {
                self.frame(s, vec![]);
            }
        }

        fn buttons(&mut self, s: &mut AppState, p: Pos2, button: PointerButton, clicks: usize) {
            let ev = |pressed| Event::PointerButton {
                pos: p,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            // Zeit vergeht, damit frühere Klicks nicht zum Doppelklick zählen.
            self.time += 1.0;
            self.frame(s, vec![Event::PointerMoved(p)]);
            for _ in 0..clicks {
                self.frame(s, vec![ev(true)]);
                self.frame(s, vec![ev(false)]);
            }
            self.settle(s);
        }

        fn click(&mut self, s: &mut AppState, p: Pos2) {
            self.buttons(s, p, PointerButton::Primary, 1);
        }

        fn secondary(&mut self, s: &mut AppState, p: Pos2) {
            self.buttons(s, p, PointerButton::Secondary, 1);
        }

        fn double_click(&mut self, s: &mut AppState, p: Pos2) {
            self.buttons(s, p, PointerButton::Primary, 2);
        }

        fn row(&self, name: &str) -> Pos2 {
            browser::row_rects(&self.ctx)
                .into_iter()
                .find(|(n, _)| n == name)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("Zeile {name:?} fehlt"))
        }

        fn folder(&self, f: Folder) -> Pos2 {
            browser::folder_rects(&self.ctx)
                .into_iter()
                .find(|(g, _)| *g == f)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("Ordner {f:?} fehlt"))
        }

        fn has(&self, text: &str) -> bool {
            self.seen.iter().any(|(t, _)| t == text)
        }

        fn click_text(&mut self, s: &mut AppState, text: &str) {
            let p = self
                .seen
                .iter()
                .find(|(t, _)| t == text)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{text:?} fehlt in {:?}", self.seen));
            self.click(s, p);
        }
    }

    fn open(w: &mut Win, s: &mut AppState) {
        s.tree_folders.set_open(Folder::NamedViews, true);
        w.settle(s);
    }

    fn region(s: &AppState) -> Option<CubeRegion> {
        current_region(s.camera(), 2.0)
    }

    #[test]
    fn folder_before_origin_with_fixed_rows() {
        let mut w = Win::new();
        let mut s = AppState::new();
        open(&mut w, &mut s);
        // Der Ordner steht auch ohne eigene Ansichten da, direkt vor „Ursprung“.
        let order: Vec<Folder> = browser::folder_rects(&w.ctx)
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        let at = order
            .iter()
            .position(|f| *f == Folder::NamedViews)
            .expect("Ordner da");
        assert_eq!(order.get(at + 1), Some(&Folder::Origin), "{order:?}");
        assert!(w.has(&tr("tree-folder-named-views")));
        let fixed = [
            tr("render-face-top"),
            tr("render-face-front"),
            tr("render-face-right"),
            tr("action-view-home"),
        ];
        let rows = browser::row_rects(&w.ctx);
        let names: Vec<&str> = rows
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| fixed.iter().any(|f| f == n))
            .collect();
        assert_eq!(names, fixed.iter().map(String::as_str).collect::<Vec<_>>());
        let ys: Vec<f32> = fixed.iter().map(|n| w.row(n).y).collect();
        assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    }

    #[test]
    fn folder_menu_creates_named_view() {
        let mut w = Win::new();
        let mut s = AppState::new();
        w.settle(&mut s);
        w.secondary(&mut s, w.folder(Folder::NamedViews));
        w.click_text(&mut s, &tr("named-view-new"));
        let stem = tr("named-view-name-stem");
        let views = &s.document.named_views().user;
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].name, format!("{stem}1"));
        // Der Ordner geht auf und die Zeile zeigt das Namensfeld.
        assert!(s.tree_folders.is_open(Folder::NamedViews));
        assert_eq!(s.named_view_rename.as_ref().map(|r| r.0), Some(views[0].id));
        w.settle(&mut s);
        // Neuen Namen tippen, Enter übernimmt.
        w.frame(
            &mut s,
            vec![
                Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                },
                Event::Text("Seite".into()),
            ],
        );
        w.frame(
            &mut s,
            vec![Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        w.settle(&mut s);
        assert!(s.named_view_rename.is_none());
        assert_eq!(s.document.named_views().user[0].name, "Seite");
        assert!(w.has("Seite"));
    }

    #[test]
    fn double_click_applies_view() {
        let mut w = Win::new();
        let mut s = AppState::new();
        s.camera_mut().set_view(ViewFace::Top);
        let id = s.create_named_view().unwrap();
        s.named_view_rename = None;
        let name = s.document.named_views().get(id).unwrap().name.clone();
        open(&mut w, &mut s);
        s.camera_mut().set_view(ViewFace::Left);
        w.double_click(&mut s, w.row(&name));
        assert_eq!(region(&s), Some(CubeRegion::Face(ViewFace::Top)));
        // Feste Zeilen: Doppelklick auf „Rechts“ und auf „Start“.
        w.double_click(&mut s, w.row(&tr("render-face-right")));
        assert_eq!(region(&s), Some(CubeRegion::Face(ViewFace::Right)));
        w.double_click(&mut s, w.row(&tr("action-view-home")));
        assert_eq!(region(&s), Some(iso()));
        // Ein Einzelklick ändert nichts.
        s.camera_mut().set_view(ViewFace::Left);
        w.click(&mut s, w.row(&name));
        assert_eq!(region(&s), Some(CubeRegion::Face(ViewFace::Left)));
    }

    #[test]
    fn fixed_rows_have_no_rename_or_delete() {
        let mut w = Win::new();
        let mut s = AppState::new();
        let id = s.create_named_view().unwrap();
        s.named_view_rename = None;
        let name = s.document.named_views().get(id).unwrap().name.clone();
        open(&mut w, &mut s);
        for fixed in ["render-face-top", "render-face-front", "render-face-right"] {
            w.secondary(&mut s, w.row(&tr(fixed)));
            assert!(w.has(&tr("named-view-apply")), "{fixed}");
            assert!(!w.has(&tr("named-view-rename")), "{fixed}");
            assert!(!w.has(&tr("named-view-delete")), "{fixed}");
            w.frame(
                &mut s,
                vec![Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            w.settle(&mut s);
        }
        // Eine eigene Ansicht hat beides.
        w.secondary(&mut s, w.row(&name));
        assert!(w.has(&tr("named-view-apply")));
        assert!(w.has(&tr("named-view-rename")));
        assert!(w.has(&tr("named-view-delete")));
        w.click_text(&mut s, &tr("named-view-delete"));
        assert!(s.document.named_views().user.is_empty());
    }

    #[test]
    fn start_row_menu_has_set_home() {
        let mut w = Win::new();
        let mut s = AppState::new();
        open(&mut w, &mut s);
        s.camera_mut().set_view(ViewFace::Top);
        w.secondary(&mut s, w.row(&tr("action-view-home")));
        assert!(w.has(&tr("named-view-apply")));
        assert!(w.has(&tr("named-view-set-home")));
        assert!(w.has(&tr("cube-menu-reset-home")));
        assert!(!w.has(&tr("named-view-rename")));
        assert!(!w.has(&tr("named-view-delete")));
        // „Zurücksetzen“ ist ohne gesetzten Start gesperrt (ohne Wirkung).
        assert!(s.document.named_views().home.is_none());
        w.click_text(&mut s, &tr("named-view-set-home"));
        w.click_text(&mut s, &tr("cube-menu-home-fixed"));
        let home = s.document.named_views().home.expect("Start gesetzt");
        assert!(!home.fit);
        // Jetzt lässt er sich zurücksetzen.
        w.secondary(&mut s, w.row(&tr("action-view-home")));
        w.click_text(&mut s, &tr("cube-menu-reset-home"));
        assert!(s.document.named_views().home.is_none());
    }

    #[test]
    fn read_only_disables_changing_entries() {
        let mut w = Win::new();
        let mut s = AppState::new();
        s.camera_mut().set_view(ViewFace::Top);
        let id = s.create_named_view().unwrap();
        s.named_view_rename = None;
        let name = s.document.named_views().get(id).unwrap().name.clone();
        s.set_home_from_view(true).unwrap();
        w.read_only = true;
        open(&mut w, &mut s);
        let edits = s.document.edit_count();
        // Ordnermenü: „Neue benannte Ansicht“ gesperrt.
        w.secondary(&mut s, w.folder(Folder::NamedViews));
        w.click_text(&mut s, &tr("named-view-new"));
        assert_eq!(s.document.named_views().user.len(), 1);
        // Eigene Ansicht: Umbenennen und Löschen gesperrt, Anwenden frei.
        for key in ["named-view-rename", "named-view-delete"] {
            w.secondary(&mut s, w.row(&name));
            w.click_text(&mut s, &tr(key));
            assert_eq!(s.document.named_views().user.len(), 1, "{key}");
            assert!(s.named_view_rename.is_none(), "{key}");
        }
        // Start: Festlegen und Zurücksetzen gesperrt.
        w.secondary(&mut s, w.row(&tr("action-view-home")));
        w.click_text(&mut s, &tr("cube-menu-reset-home"));
        assert!(s.document.named_views().home.is_some());
        assert_eq!(s.document.edit_count(), edits, "nichts geändert");
        // Anwenden geht.
        s.camera_mut().set_view(ViewFace::Left);
        w.secondary(&mut s, w.row(&name));
        w.click_text(&mut s, &tr("named-view-apply"));
        assert_eq!(region(&s), Some(CubeRegion::Face(ViewFace::Top)));
    }
}
