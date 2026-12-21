//! Zebra Task 9: Befehl „Zebra-Analyse“ (Prüfen → Zebra-Analyse …), sein Fenster mit Vorschau,
//! die Zeilen im Ordner „Analyse“ und die Rückgängig-Texte. Echte Maus- und Tastenereignisse mit
//! der ganzen App bei 1920 × 1080 (Muster `center_of_mass.rs`); die Wahl in der Ansicht mit
//! Fenster und Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow, Folder};
use planora_app::commands;
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::zebra::{self, Owner};
use planora_app::zebra_dialog::{self, ZebraDialog};
use planora_drawing::{BodyKey, Paper, Projection, Sheet};
use planora_feature::{ZebraDef, ZebraDirection};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;
use planora_render::analysis::StripeFrame;
use planora_render::gpu::AnalysisDraw;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

struct Seen {
    text: String,
    rect: Rect,
}

fn scan(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &Shape, texts: &mut Vec<Seen>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts)),
            Shape::Text(t) => texts.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut texts);
    }
    texts
}

struct Frame {
    seen: Vec<Seen>,
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn all(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }

    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("{text:?} not visible: {:?}", self.all()))
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn zebra_name(id: u32) -> String {
    planora_i18n::tr!("analysis-zebra-name", n = id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// `n` Würfel 10, der zweite bei x = 25 (Mittelpunkte (5, 5, 5) und (30, 5, 5)), weitere an
/// ihrem Platz.
fn cubes(ws: &mut Workspace, n: usize) {
    let tab = ws.active_tab_mut();
    for i in 0..n {
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        if i == 1 {
            let x = tab.state.bodies[1].bounds.0.x;
            tab.state
                .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
                .unwrap();
            tab.observe_history(false);
        }
    }
}

/// Kamera schräg von oben auf die Würfel.
fn aim(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn draw(s: &AppState) -> Option<AnalysisDraw> {
    zebra::draw(s, s.camera())
}

fn owner_of(s: &AppState, body: usize) -> Option<Owner> {
    zebra::assignment(s)
        .into_iter()
        .find(|&(i, _)| i == body)
        .map(|(_, o)| o)
}

fn escape() -> Event {
    Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

// ---------------------------------------------------------------------------------------------
// Ganze App
// ---------------------------------------------------------------------------------------------

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn cubes(prefix: &str, n: usize) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws, n);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        aim(a.state());
        a.settle(2);
        a
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.app.ws().active_tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        let pause = events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        self.time += if pause { 1.0 } else { 0.05 };
        let mut events = events;
        events.insert(0, Event::ModifiersChanged(Modifiers::NONE));
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let seen = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    fn button(&mut self, at: Pos2, button: PointerButton) -> Frame {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        let f = self.frame(vec![ev(false)]);
        self.settle(3);
        f
    }

    fn click(&mut self, at: Pos2) -> Frame {
        self.button(at, PointerButton::Primary)
    }

    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.settle(2).at(text);
        self.click(at)
    }

    /// Doppelklick bei `at` (zwei Klicks kurz nacheinander).
    fn double_click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        for n in 0..2 {
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            // Die Pause vor jedem Drücken zurücknehmen: zwei Klicks kurz nacheinander.
            if n == 0 {
                self.time -= 0.9;
            }
        }
        self.settle(3);
    }

    /// Rechtsklick bei `at`, dann Klick auf den neu erschienenen Menüeintrag `entry`.
    fn menu(&mut self, at: Pos2, entry: &str) {
        let before = self.settle(2);
        self.button(at, PointerButton::Secondary);
        let after = self.settle(2);
        let item = after
            .seen
            .iter()
            .filter(|s| s.text == entry)
            .find(|s| {
                !before
                    .seen
                    .iter()
                    .any(|b| b.text == entry && b.rect == s.rect)
            })
            .unwrap_or_else(|| panic!("menu entry {entry:?} missing: {:?}", after.all()))
            .rect
            .center();
        self.click(item);
    }

    fn row(&self, name: &str) -> Pos2 {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("row {name:?} missing"))
    }

    fn eye(&self, name: &str) -> Pos2 {
        browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("eye {name:?} missing"))
    }

    fn has_folder(&self) -> bool {
        browser::folder_rects(&self.ctx)
            .iter()
            .any(|(f, _)| *f == Folder::Analysis)
    }

    fn analyses(&self) -> Vec<planora_feature::Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn undo_label(&self) -> Option<String> {
        self.app.ws().active_tab().undo_label()
    }

    fn dialog(&self) -> Option<ZebraDialog> {
        self.app.ws().active_tab().zebra_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut ZebraDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .zebra_dialog
            .as_mut()
            .expect("zebra window open")
    }

    /// Prüfen → Zebra-Analyse … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-zebra"));
        self.settle(2)
    }

    /// Legt über das Menü eine Zebra-Analyse der Körper `bodies` an (OK); gibt die Kennung.
    fn make(&mut self, bodies: &[usize]) -> u32 {
        let before: Vec<u32> = self.analyses().iter().map(|a| a.id).collect();
        self.open_via_menu(bodies);
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
            .expect("zebra analysis created")
    }
}

#[test]
fn menu_opens_window_with_preselected_bodies_and_defaults() {
    let mut a = App::cubes("planora-zebra-menue", 2);
    let f = a.open_via_menu(&[0, 1]);
    assert!(f.has(&tr("zebra-title")), "{:?}", f.all());
    for i in 0..2 {
        let name = a.st().bodies[i].name.clone();
        assert!(f.has(&name), "{name:?} in {:?}", f.all());
    }
    assert!(f.has(&tr("zebra-vertical")));
    assert!(f.has(&tr("zebra-horizontal")));
    assert!(f.has(&tr("zebra-fix")));
    assert!(f.has(&tr("zebra-high-quality")));
    assert!(f.has("20"), "{:?}", f.all());
    assert!(f.has("100") && f.has(" %"), "{:?}", f.all());
    let d = a.dialog().expect("window open");
    assert_eq!(d.def.bodies, vec![key_of(a.st(), 0), key_of(a.st(), 1)]);
    assert_eq!(d.def.direction, ZebraDirection::Vertical);
    assert_eq!(d.def.repetitions, 20);
    assert_eq!(d.def.opacity_pct, 100);
    assert!(d.def.fixed.is_none());
    assert!(!d.def.high_quality);
    assert_eq!(d.editing, None);
    assert!(a.analyses().is_empty(), "nothing created yet");
}

#[test]
fn ok_creates_entry_with_one_undo_step() {
    let mut a = App::cubes("planora-zebra-ok", 2);
    assert!(!a.has_folder());
    let steps = a.steps();
    let id = a.make(&[0, 1]);
    assert!(a.dialog().is_none(), "window closed");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, zebra_name(id));
    assert!(list[0].zebra().is_some());
    assert!(a.has_folder());
    let _ = a.row(&zebra_name(id));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Zebra-Analyse anlegen"));
    assert_eq!(a.undo_label(), Some(tr("undo-zebra-add")));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
    assert!(!a.has_folder());
    commands::run_action(a.app.ws_mut(), Action::Redo);
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    assert!(a.has_folder());
}

#[test]
fn cancel_and_escape_change_nothing() {
    let mut a = App::cubes("planora-zebra-abbruch", 2);
    a.settle(3);
    let (marker, edits, steps) = (
        a.st().document.marker(),
        a.st().document.edit_count(),
        a.steps(),
    );
    let (label, dirty) = (a.undo_label(), a.app.ws().active_tab().is_dirty());
    let check = |a: &App| {
        assert!(a.dialog().is_none(), "window closed");
        assert_eq!(a.st().document.marker(), marker);
        assert_eq!(a.st().document.edit_count(), edits);
        assert_eq!(a.steps(), steps);
        assert_eq!(a.undo_label(), label);
        assert_eq!(
            a.app.ws().active_tab().is_dirty(),
            dirty,
            "no new dirty mark"
        );
        assert!(a.st().zebra_preview.is_none());
        assert!(a.st().zebra_pick.is_none());
        assert!(draw(a.st()).is_none());
        assert!(a.analyses().is_empty());
    };
    a.open_via_menu(&[0]);
    a.dialog_mut().set_repetitions(5);
    a.settle(2);
    assert!(draw(a.st()).is_some(), "preview while open");
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    check(&a);
    a.open_via_menu(&[0, 1]);
    assert!(a.st().zebra_preview.is_some());
    a.frame(vec![escape()]);
    a.settle(3);
    check(&a);
}

#[test]
fn preview_shows_while_open() {
    let mut a = App::cubes("planora-zebra-vorschau", 2);
    a.open_via_menu(&[0]);
    let d = draw(a.st()).expect("preview drawn");
    assert_eq!(d.data.bodies, vec![0]);
    assert_eq!(d.params[0].mode[2], 20.0);
    a.dialog_mut().set_repetitions(7);
    a.settle(2);
    let d = draw(a.st()).expect("preview drawn");
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode[2], 7.0);
    assert!(a.analyses().is_empty(), "preview only");
}

#[test]
fn input_bounds_are_clamped() {
    let mut d = ZebraDialog::new(Vec::new());
    for (n, want) in [(0, 1), (101, 100), (-5, 1), (55, 55), (1, 1), (100, 100)] {
        d.set_repetitions(n);
        assert_eq!(d.def.repetitions, want, "repetitions {n}");
    }
    for (n, want) in [(-1, 0), (101, 100), (0, 0), (100, 100), (40, 40)] {
        d.set_opacity(n);
        assert_eq!(d.def.opacity_pct, want, "opacity {n}");
    }
}

#[test]
fn clicking_bodies_in_the_browser_and_remove_toggle_them() {
    let mut a = App::cubes("planora-zebra-browser", 2);
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    assert_eq!(a.dialog().unwrap().def.bodies, vec![]);
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    let n0 = a.st().bodies[0].name.clone();
    let n1 = a.st().bodies[1].name.clone();
    let row = a.row(&n0);
    a.click(row);
    assert_eq!(a.dialog().unwrap().def.bodies, vec![k0]);
    let row = a.row(&n1);
    a.click(row);
    assert_eq!(a.dialog().unwrap().def.bodies, vec![k0, k1]);
    let row = a.row(&n0);
    a.click(row);
    assert_eq!(a.dialog().unwrap().def.bodies, vec![k1]);
    assert!(a.st().selected_body.is_none(), "does not select");
    // „Entfernen“ in der Zeile nimmt den Körper heraus.
    a.click_text(&tr("analysis-remove"));
    assert_eq!(a.dialog().unwrap().def.bodies, vec![]);
}

#[test]
fn ok_disabled_without_bodies() {
    let mut a = App::cubes("planora-zebra-leer", 2);
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "OK without bodies does nothing");
    assert!(a.dialog().is_some(), "window stays open");
}

#[test]
fn edit_reopens_with_saved_values_and_replaces_in_one_step() {
    let mut a = App::cubes("planora-zebra-bearbeiten", 2);
    a.open_via_menu(&[0, 1]);
    a.dialog_mut().set_repetitions(30);
    a.dialog_mut().def.direction = ZebraDirection::Horizontal;
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    let id = a.analyses()[0].id;
    let saved = a.analyses()[0].zebra().unwrap().clone();
    assert_eq!(saved.repetitions, 30);
    // Rechtsklick → Bearbeiten: die gespeicherten Werte.
    let row = a.row(&zebra_name(id));
    a.menu(row, &tr("tree-edit"));
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.def, saved);
    // Die Vorschau zeigt die neuen Werte statt der alten.
    a.dialog_mut().set_repetitions(9);
    a.settle(2);
    let draw_now = draw(a.st()).unwrap();
    let reps: Vec<f32> = draw_now.params.iter().map(|p| p.mode[2]).collect();
    assert_eq!(reps, vec![9.0], "only the new values");
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "same analysis");
    assert_eq!(a.analyses()[0].zebra().unwrap().repetitions, 9);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Zebra-Analyse bearbeiten"));
    assert_eq!(a.undo_label(), Some(tr("undo-zebra-edit")));
    // Doppelklick auf die Zeile bearbeitet ebenfalls.
    let row = a.row(&zebra_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert_eq!(a.analyses()[0].zebra().unwrap().repetitions, 9);
}

fn near3(a: DVec3, b: glam::Vec3) -> bool {
    a.distance(b.as_dvec3()) < 1e-5
}

#[test]
fn fix_stores_camera_eye_and_basis() {
    let mut a = App::cubes("planora-zebra-fix", 2);
    let cam = *a.st().camera();
    let mut d = ZebraDialog::new(vec![key_of(a.st(), 0)]);
    d.set_fixed(true, &cam);
    let v = d.def.fixed.expect("fixed view");
    let f = StripeFrame::from_camera(&cam);
    assert!(
        near3(v.eye, f.eye) && near3(v.right, f.right),
        "{v:?} {f:?}"
    );
    assert!(near3(v.up, f.up) && near3(v.back, f.back), "{v:?} {f:?}");
    assert!(d.def.is_valid());
    // Im Fenster: fixiert bleibt die Darstellung beim Drehen gleich.
    a.open_via_menu(&[0]);
    a.dialog_mut().set_fixed(true, &cam);
    a.settle(2);
    let before = draw(a.st()).unwrap().params;
    let (yaw, pitch) = (a.state().camera().yaw(), a.state().camera().pitch());
    a.state().camera_mut().set_yaw(yaw + 0.6);
    a.state().camera_mut().set_pitch(pitch - 0.3);
    a.settle(2);
    assert_eq!(
        draw(a.st()).unwrap().params,
        before,
        "fixed ignores the camera"
    );
    // Aus: folgt der Kamera.
    let cam = *a.st().camera();
    a.dialog_mut().set_fixed(false, &cam);
    a.settle(2);
    let free = draw(a.st()).unwrap().params;
    assert_ne!(free, before);
    let now = StripeFrame::from_camera(a.st().camera());
    assert_eq!(free[0].right[..3], now.right.to_array());
}

#[test]
fn fix_works_for_oblique_cameras() {
    let mut a = App::cubes("planora-zebra-schraeg", 2);
    let k0 = key_of(a.st(), 0);
    for (yaw, pitch) in [
        (0.7, 0.3),
        (-2.1, std::f32::consts::FRAC_PI_2 - 0.01),
        (-2.1, -(std::f32::consts::FRAC_PI_2 - 0.01)),
    ] {
        let mut cam =
            OrbitCamera::from_yaw_pitch(glam::Vec3::new(5.0, 5.0, 5.0), 160.0, yaw, pitch);
        cam.set_viewport(VIEW.x, VIEW.y);
        let mut d = ZebraDialog::new(vec![k0]);
        d.set_fixed(true, &cam);
        assert!(d.def.is_valid(), "yaw {yaw} pitch {pitch}");
        let v = d.def.fixed.unwrap();
        assert!(
            (v.right.cross(v.up) - v.back).length() <= 1e-12,
            "right-handed at yaw {yaw} pitch {pitch}"
        );
        let id = d.apply(a.state());
        assert_ne!(id, 0, "created at yaw {yaw} pitch {pitch}");
    }
    assert_eq!(a.analyses().len(), 3);
}

#[test]
fn rename_delete_and_eye_from_browser() {
    let mut a = App::cubes("planora-zebra-browser-zeile", 2);
    let first = a.make(&[0]);
    let second = a.make(&[1]);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1], "both visible at once");
    // Auge der ersten: die zweite bleibt sichtbar.
    let steps = a.steps();
    let eye = a.eye(&zebra_name(first));
    a.click(eye);
    assert!(!a.analyses()[0].visible);
    assert!(a.analyses()[1].visible);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Analyse ein- oder ausblenden")
    );
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![1]);
    // Umbenennen.
    let row = a.row(&zebra_name(second));
    a.menu(row, &tr("tree-rename"));
    assert!(a.st().analysis_rename_draft.is_some(), "rename window");
    a.state().analysis_rename_draft = Some((second, "Glanz".into()));
    let steps = a.steps();
    a.click_text(&tr("tree-apply"));
    assert_eq!(a.analyses()[1].name, "Glanz");
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Analyse umbenennen"));
    // Löschen.
    let row = a.row("Glanz");
    let steps = a.steps();
    a.menu(row, &tr("tree-delete"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Analyse löschen"));
    assert!(draw(a.st()).is_none(), "the remaining one is hidden");
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert_eq!(a.analyses()[1].name, "Glanz");
}

#[test]
fn row_warns_when_no_body_is_left() {
    let mut a = App::cubes("planora-zebra-warnung", 2);
    let id = a.make(&[0]);
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::Zebra),
        (false, tr("tree-zebra-hint"))
    );
    a.state().delete_body(0).unwrap();
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "entry stays");
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::Zebra),
        (true, tr("analysis-no-bodies"))
    );
    assert!(draw(a.st()).is_none());
    // Doppelklick öffnet das Fenster ohne Absturz.
    let row = a.row(&zebra_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    let f = a.settle(2);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
}

/// Die bearbeitete Analyse verschwindet, während ihr Fenster offen ist (Rückgängig ihres
/// Anlegens oder Löschen): Das Fenster bleibt mit seinen Eingaben offen, bearbeitet nichts mehr
/// (OK legt neu an) und sagt es in einer Hinweiszeile; die Vorschau zeichnet weiter.
#[test]
fn edited_analysis_gone_keeps_the_window() {
    // Rückgängig nimmt das Anlegen zurück.
    let mut a = App::cubes("planora-zebra-weg-rueckgaengig", 2);
    let id = a.make(&[0]);
    zebra_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    a.dialog_mut().set_repetitions(7);
    a.settle(1);
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let f = a.settle(2);
    assert!(a.analyses().is_empty());
    let d = a.dialog().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.repetitions, 7, "inputs kept");
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    assert_eq!(a.st().message, None, "no status message");
    let p = a.st().zebra_preview.as_ref().expect("preview stays");
    assert_eq!(p.editing, None);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Preview));
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0]);

    // Löschen aus dem Dokument, während das Fenster offen ist.
    let mut a = App::cubes("planora-zebra-weg-geloescht", 2);
    let id = a.make(&[0, 1]);
    zebra_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.state().document.delete_analysis(id);
    let f = a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(None));
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.analyses().len(), 1, "OK creates it again");

    // Ein neues Fenster (keine bearbeitete Analyse) zeigt keinen Hinweis.
    let f = a.open_via_menu(&[0]);
    assert!(a.dialog().is_some());
    assert!(!f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
}

/// Review Focus 1: ein Körper des offenen Fensters wird gelöscht.
#[test]
fn deleting_a_body_while_the_window_is_open() {
    let mut a = App::cubes("planora-zebra-loeschen-offen", 2);
    a.open_via_menu(&[0, 1]);
    let k1 = key_of(a.st(), 1);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1]);
    a.state().delete_body(0).unwrap();
    let f = a.settle(3);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
    assert!(a.dialog().is_some(), "window stays open");
    let left = planora_app::mass_cache::body_index(a.st(), k1).unwrap();
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![left]);
}

#[test]
fn approx_hint_only_without_fragment_storage() {
    let mut a = App::cubes("planora-zebra-genaehert", 1);
    a.app.ws_mut().analysis_exact = false;
    let f = a.open_via_menu(&[0]);
    assert!(f.has(&tr("zebra-approx")), "{:?}", f.all());
    a.app.ws_mut().analysis_exact = true;
    let f = a.settle(2);
    assert!(!f.has(&tr("zebra-approx")));
    assert!(f.has(&tr("zebra-title")));
}

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = planora_app::keymap::Keymap::defaults();
    assert!(planora_app::keymap::shortcut_hint(&km, Action::ZebraAnalysis).is_empty());
    assert_eq!(Action::ZebraAnalysis.id(), "pruefen.zebra");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"zebra"));
}

/// Gesperrt-Zustand des Eintrags „Zebra-Analyse …“ im Menü „Prüfen“ (über AccessKit).
fn menu_entry_disabled(ws: &mut Workspace) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let label = tr("menu-inspect-zebra");
    let mut found = None;
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| planora_app::app::inspect_menu(ui, ws));
        if let Some(u) = out.platform_output.accesskit_update.take() {
            for (_, n) in &u.nodes {
                if n.label().is_some_and(|l| l.contains(label.as_str())) {
                    found = Some(n.is_disabled());
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    found.expect("zebra menu entry")
}

#[test]
fn disabled_in_drawing_and_old_versions() {
    let mut a = App::cubes("planora-zebra-gesperrt", 1);
    assert!(!menu_entry_disabled(a.app.ws_mut()));
    a.app.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::ZebraAnalysis);
    assert!(a.dialog().is_none());
    a.app.ws_mut().active_tab_mut().read_only = false;
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let d = a
        .state()
        .document
        .add_drawing("Blatt 1", sheet, Projection::First)
        .unwrap();
    a.state().drawing_ui.area = WorkArea::Drawing(d);
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::ZebraAnalysis);
    assert!(a.dialog().is_none());
}

#[test]
fn other_inspect_windows_close_the_zebra_window() {
    let mut a = App::cubes("planora-zebra-andere", 2);
    for other in [
        Action::CenterOfMass,
        Action::SectionAnalysis,
        Action::Interference,
        Action::CurvatureMap,
        Action::MinimumRadius,
    ] {
        a.open_via_menu(&[0]);
        assert!(a.st().zebra_preview.is_some());
        commands::run_action(a.app.ws_mut(), other);
        a.settle(3);
        assert!(a.dialog().is_none(), "{other:?} closes the zebra window");
        assert!(a.st().zebra_preview.is_none(), "{other:?}: preview gone");
        assert!(a.st().zebra_pick.is_none(), "{other:?}: pick mode gone");
        // Krümmungskarte und Minimalradius zeichnen ihre eigene Vorschau, keine Zebra (Art 0).
        assert!(
            draw(a.st()).is_none_or(|d| d.params.iter().all(|p| p.mode[0] != 0.0)),
            "{other:?}: no zebra drawn"
        );
        // Umgekehrt: Zebra schließt das andere Fenster.
        commands::run_action(a.app.ws_mut(), Action::ZebraAnalysis);
        a.settle(3);
        let tab = a.app.ws().active_tab();
        assert!(tab.zebra_dialog.is_some(), "zebra opens after {other:?}");
        assert!(tab.com_dialog.is_none());
        assert!(tab.section_dialog.is_none());
        assert!(tab.interference_dialog.is_none());
        assert!(tab.state.com_pick.is_none() && tab.state.interference_pick.is_none());
        assert!(tab.curvature_map_dialog.is_none());
        assert!(tab.state.curvature_pick.is_none() && tab.state.curvature_preview.is_none());
        assert!(tab.min_radius_dialog.is_none());
        assert!(tab.state.min_radius_pick.is_none() && tab.state.min_radius_preview.is_none());
        zebra_dialog::close(a.app.ws_mut().active_tab_mut());
        a.settle(2);
    }
}

// ---------------------------------------------------------------------------------------------
// Vorschau gegen Analysen des Dokuments (Carry Task 8)
// ---------------------------------------------------------------------------------------------

fn def_on(s: &AppState, bodies: &[usize], repetitions: u32) -> ZebraDef {
    let mut def = ZebraDef::new(bodies.iter().map(|&i| key_of(s, i)).collect());
    def.repetitions = repetitions;
    def
}

/// Offenes Fenster mit den Eingaben `def` (neu oder Bearbeiten von `editing`); es schreibt die
/// Vorschau im nächsten Bild.
fn window(a: &mut App, editing: Option<u32>, def: ZebraDef) {
    a.app.ws_mut().active_tab_mut().zebra_dialog = Some(ZebraDialog {
        def,
        editing,
        gone_message: None,
        gone_id: None,
    });
}

#[test]
fn preview_without_editing_beats_a_newer_analysis() {
    let mut a = App::cubes("planora-zebra-vorschau-neu", 2);
    let old = def_on(a.st(), &[0], 30);
    a.state().document.add_zebra(old);
    let preview = def_on(a.st(), &[0], 7);
    window(&mut a, None, preview);
    // Eine Analyse, die nach dem Öffnen entsteht, ist neuer als jede andere: die Vorschau gilt
    // trotzdem als neueste.
    let newer = def_on(a.st(), &[0], 40);
    let id = a.state().document.add_zebra(newer);
    assert_ne!(id, 0);
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Preview));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode[2], 7.0);
}

#[test]
fn editing_preview_replaces_its_analysis_even_when_hidden() {
    let mut a = App::cubes("planora-zebra-vorschau-bearbeiten", 2);
    let def = def_on(a.st(), &[0], 30);
    let id = a.state().document.add_zebra(def);
    a.state().document.set_analysis_visible(id, false);
    a.settle(2);
    assert!(draw(a.st()).is_none(), "hidden analysis draws nothing");
    let edited = def_on(a.st(), &[0], 9);
    window(&mut a, Some(id), edited);
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Preview));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 1, "the old values are gone");
    assert_eq!(d.params[0].mode[2], 9.0);
    // Solange das Fenster offen ist, gewinnt die Vorschau auch gegen eine neuere Analyse am
    // selben Körper (P3-10).
    let newer = def_on(a.st(), &[0], 40);
    let newer = a.state().document.add_zebra(newer);
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Preview));
    assert_ne!(owner_of(a.st(), 0), Some(Owner::Analysis(newer)));
}

#[test]
fn editing_an_older_analysis_previews_over_a_newer_one() {
    let mut a = App::cubes("planora-zebra-aeltere-bearbeiten", 2);
    let first = def_on(a.st(), &[0], 30);
    let first = a.state().document.add_zebra(first);
    let second = def_on(a.st(), &[0], 40);
    let second = a.state().document.add_zebra(second);
    assert!(first < second);
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Analysis(second)));
    // Analyse 1 bearbeiten und die Werte ändern: der Körper zeigt die Vorschau.
    let edited = def_on(a.st(), &[0], 9);
    window(&mut a, Some(first), edited);
    a.settle(2);
    a.dialog_mut().set_repetitions(11);
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Preview));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 1, "only the preview draws");
    assert_eq!(d.params[0].mode[2], 11.0);
    // Abbrechen: wieder die neuere Analyse 2 mit ihren Werten.
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    a.settle(2);
    assert_eq!(owner_of(a.st(), 0), Some(Owner::Analysis(second)));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode[2], 40.0);
    assert_eq!(
        a.analyses()
            .iter()
            .find(|x| x.id == first)
            .and_then(|x| x.zebra())
            .map(|z| z.repetitions),
        Some(30),
        "cancel keeps the saved values"
    );
}

#[test]
fn preview_survives_more_than_32_analyses_and_drops_are_logged_once() {
    const LINE: &str = "analyses exceed the 32 slots";
    let count = |n: usize| {
        planora_app::diag::recent_lines(100_000)
            .iter()
            .filter(|l| l.contains(LINE) && l.contains(&format!("analysis: {n} analyses")))
            .count()
    };
    let mut a = App::cubes("planora-zebra-33", 34);
    assert_eq!(a.st().bodies.len(), 34);
    let mut ids = Vec::new();
    for i in 0..33 {
        let def = def_on(a.st(), &[i], 20);
        ids.push(a.state().document.add_zebra(def));
    }
    // Neue Vorschau am 34. Körper: 34 Besitzer, die zwei ältesten Analysen fallen weg.
    let preview = def_on(a.st(), &[33], 11);
    window(&mut a, None, preview);
    a.settle(4);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 32);
    assert!(d.data.bodies.contains(&33), "preview body drawn");
    assert!(
        d.params.iter().any(|p| p.mode[2] == 11.0),
        "preview slot kept"
    );
    assert!(!d.data.bodies.contains(&0) && !d.data.bodies.contains(&1));
    assert_eq!(count(2), 1, "logged once");
    // Bearbeitungs-Vorschau der ältesten Analyse: nie verworfen (33 Besitzer, eine fällt weg).
    let edited = def_on(a.st(), &[0], 13);
    window(&mut a, Some(ids[0]), edited);
    a.settle(4);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 32);
    assert!(d.data.bodies.contains(&0), "edited body drawn");
    assert!(
        d.params.iter().any(|p| p.mode[2] == 13.0),
        "editing preview kept"
    );
    assert!(
        !d.data.bodies.contains(&1),
        "the oldest other analysis drops"
    );
    // Weitere Bilder: keine neuen Einträge.
    a.settle(5);
    assert_eq!(count(2), 1, "logged once");
    assert_eq!(count(1), 1, "logged once");
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Körper“)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl Rig {
    fn new(prefix: &str) -> Rig {
        let mut ws = workspace(prefix);
        cubes(&mut ws, 2);
        aim(&mut ws.active_tab_mut().state);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig { ctx, ws, time: 0.0 }
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        let out = self.ctx.run_ui(raw, |ui| {
            zebra_dialog::show_in_ws(ui.ctx(), ws);
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
        });
        let seen = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn click(&mut self, at: Pos2) -> Frame {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        let f = self.frame(vec![ev(false)]);
        self.frame(vec![]);
        f
    }

    fn bodies(&self) -> Vec<BodyKey> {
        self.ws
            .active_tab()
            .zebra_dialog
            .as_ref()
            .unwrap()
            .def
            .bodies
            .clone()
    }

    fn screen(&self, p: DVec3) -> Pos2 {
        let s = &self.ws.active_tab().state;
        let v = s
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("in view");
        pos2(v.x, v.y)
    }
}

#[test]
fn clicking_bodies_in_the_view_toggles_them() {
    let mut r = Rig::new("planora-zebra-ansicht");
    r.state().set_body_selection(vec![]);
    r.state().set_selection(None);
    commands::run_action(&mut r.ws, Action::ZebraAnalysis);
    assert_eq!(r.bodies(), vec![]);
    let (k0, k1) = (key_of(r.state(), 0), key_of(r.state(), 1));
    let on0 = r.screen(DVec3::new(5.0, 5.0, 10.0));
    let on1 = r.screen(DVec3::new(30.0, 5.0, 10.0));
    r.click(on0);
    assert_eq!(r.bodies(), [k0]);
    r.click(on1);
    assert_eq!(r.bodies(), [k0, k1]);
    r.click(on0);
    assert_eq!(r.bodies(), [k1]);
    assert!(r.state().selected_body.is_none(), "does not select");
    // OK legt die Analyse für den verbliebenen Körper an.
    let ok = {
        r.frame(vec![]);
        r.frame(vec![]).at(&tr("analysis-ok"))
    };
    r.click(ok);
    let list = r.state().document.materials().analyses.clone();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].zebra().unwrap().bodies, vec![k1]);
    assert!(r.ws.active_tab().zebra_dialog.is_none());
    assert!(r.state().zebra_pick.is_none(), "pick mode ended");
}

// ---------------------------------------------------------------------------------------------
// Jede Art ausdrücklich (Carry Task 2: nicht „kein Querschnitt = Schwerpunkt“)
// ---------------------------------------------------------------------------------------------

/// Schwerpunkt, Querschnitt und Zebra nebeneinander: Hinweis, Bearbeiten (Doppelklick), Name des
/// Schritts und Eigenschaften folgen der Art; das Auge am Ordner über gemischte Arten heißt
/// allgemein.
#[test]
fn each_kind_keeps_its_own_row_edit_and_undo_text() {
    use planora_feature::planes::PlaneBase;
    use planora_feature::{SectionDef, StandardPlane};
    let mut a = App::cubes("planora-zebra-arten", 2);
    let k0 = key_of(a.st(), 0);
    let com = a.state().document.add_center_of_mass(vec![k0]);
    let section = a
        .state()
        .document
        .add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let zebra = a.state().document.add_zebra(ZebraDef::new(vec![k0]));
    assert!(com != 0 && section != 0 && zebra != 0);
    a.settle(3);
    let kinds: Vec<AnalysisRow> = a.analyses().iter().map(AnalysisRow::of).collect();
    assert_eq!(
        kinds,
        [
            AnalysisRow::CenterOfMass,
            AnalysisRow::Section,
            AnalysisRow::Zebra
        ]
    );
    let hint = |a: &App, id, kind| browser::analysis_row_hint(a.st(), id, kind);
    assert!(
        hint(&a, com, AnalysisRow::CenterOfMass)
            .1
            .ends_with(&tr("tree-analysis-hint"))
    );
    assert!(
        hint(&a, section, AnalysisRow::Section)
            .1
            .ends_with(&tr("tree-section-hint"))
    );
    assert_eq!(
        hint(&a, zebra, AnalysisRow::Zebra),
        (false, tr("tree-zebra-hint"))
    );
    // Kein Ort für Querschnitt und Zebra im Schwerpunkt-Speicher.
    assert!(a.st().com_view.contains_key(&com));
    assert!(!a.st().com_view.contains_key(&section) && !a.st().com_view.contains_key(&zebra));
    // Doppelklick öffnet das Fenster der jeweiligen Art.
    let names: Vec<String> = a.analyses().iter().map(|x| x.name.clone()).collect();
    a.double_click(a.row(&names[2]));
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(zebra)));
    assert!(a.app.ws().active_tab().com_dialog.is_none());
    a.double_click(a.row(&names[0]));
    assert!(
        a.app.ws().active_tab().com_dialog.is_some(),
        "center of mass edits"
    );
    assert!(a.dialog().is_none());
    a.click_text(&tr("common-cancel"));
    a.double_click(a.row(&names[1]));
    assert!(
        a.app.ws().active_tab().section_dialog.is_some(),
        "section edits"
    );
    assert!(a.dialog().is_none() && a.app.ws().active_tab().com_dialog.is_none());
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    // Eigenschaften der gewählten Zebra-Analyse: ihre Eingaben, keine Koordinaten.
    a.click(a.row(&names[2]));
    assert_eq!(a.st().selected_analysis_id(), Some(zebra));
    let f = a.settle(3);
    assert!(f.has(&tr("zebra-direction")), "{:?}", f.all());
    assert!(f.has(&tr("zebra-vertical")), "{:?}", f.all());
    assert!(!f.has(&tr("props-analysis-coords")), "{:?}", f.all());
    // Auge am Ordner über drei Arten: allgemeiner Text; nur Zebra: allgemeiner Text.
    let folder_eye = a.eye(&tr("tree-folder-analysis"));
    a.click(folder_eye);
    assert!(a.analyses().iter().all(|x| !x.visible));
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    a.click(a.eye(&names[2]));
    assert!(a.analyses()[2].visible);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    a.click(a.eye(&names[1]));
    assert_eq!(a.undo_label(), Some(tr("undo-section-visible")));
}

/// Schlussreview A1/A4: Hinweis zur Analyse-Pipeline in Statuszeile und Analysefenster;
/// „nicht verfügbar“ geht vor „wird vorbereitet“, sonst keiner.
#[test]
fn pipeline_hint_reports_waiting_and_failed() {
    assert_eq!(zebra::pipeline_hint(false, false), None);
    assert_eq!(
        zebra::pipeline_hint(true, false),
        Some(tr("status-analysis-preparing"))
    );
    assert_eq!(
        zebra::pipeline_hint(false, true),
        Some(tr("status-analysis-unavailable"))
    );
    assert_eq!(
        zebra::pipeline_hint(true, true),
        Some(tr("status-analysis-unavailable"))
    );
    assert_ne!(
        tr("status-analysis-unavailable"),
        "status-analysis-unavailable",
        "the key exists"
    );
}
