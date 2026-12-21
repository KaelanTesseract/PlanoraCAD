//! Kollision Task 5: Befehl „Interferenz“ (Prüfen → Interferenz …) mit Eingabefenster, Körperwahl
//! in Ansicht und Browser und dem Hintergrundauftrag. Echte Maus- und Tastenereignisse mit der
//! ganzen App bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser;
use planora_app::commands;
use planora_app::drawing_state::WorkArea;
use planora_app::interference::Stage;
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::{BodyKey, Paper, Projection, Sheet};
use planora_exchange::ExchangeMesh;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use std::sync::Arc;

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
            .unwrap_or_else(|| panic!("„{text}“ nicht sichtbar: {:?}", self.all()))
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Zwei Würfel 10: der zweite bei x = `x2` (verschoben).
fn cubes(ws: &mut Workspace, x2: f64) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(x2 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
}

/// Quader und ein Netzkörper (Einheitswürfel als Netz).
fn box_and_mesh(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let mesh = ExchangeMesh {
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
    };
    tab.state.import_mesh("Netz", Arc::new(mesh), 10.0).unwrap();
    tab.observe_history(false);
}

/// Kamera schräg von oben; die Würfel liegen links vom mittigen Fenster.
fn aim(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    /// Zwei Würfel bei x = 0 und x = `x2`.
    fn cubes(prefix: &str, x2: f64) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws, x2);
        App::with(ws)
    }

    fn with(ws: Workspace) -> App {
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
        self.settle(3);
        f
    }

    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.settle(2).at(text);
        self.click(at)
    }

    fn row(&self, name: &str) -> Pos2 {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
    }

    fn screen(&self, p: DVec3) -> Pos2 {
        let v = self
            .st()
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("im Bild");
        pos2(v.x, v.y)
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn dialog_bodies(&self) -> Option<Vec<BodyKey>> {
        self.app
            .ws()
            .active_tab()
            .interference_dialog
            .as_ref()
            .map(|d| d.bodies.clone())
    }

    fn stage(&self) -> Option<&Stage> {
        self.app
            .ws()
            .active_tab()
            .interference_dialog
            .as_ref()
            .map(|d| &d.stage)
    }

    /// Prüfen → Interferenz … mit den Körpern `bodies` vorgewählt.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-interference"));
        self.settle(2)
    }

    /// Bilder, bis die Rechnung fertig ist (Auftrag im Hintergrund).
    fn wait_done(&mut self) {
        for _ in 0..600 {
            self.frame(vec![]);
            if !matches!(self.stage(), Some(Stage::Running(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("Rechnung wird nicht fertig");
    }
}

#[test]
fn menu_entry_opens_dialog_with_preselection() {
    let mut a = App::cubes("planora-interferenz-menue", 25.0);
    let f = a.open_via_menu(&[0, 1]);
    let names: Vec<String> = a.st().bodies.iter().map(|b| b.name.clone()).collect();
    assert!(f.has(&tr("interference-title")), "{:?}", f.all());
    for n in &names {
        assert!(f.has(n), "„{n}“ fehlt: {:?}", f.all());
    }
    let keys = vec![key_of(a.st(), 0), key_of(a.st(), 1)];
    assert_eq!(a.dialog_bodies(), Some(keys));
    assert!(a.st().interference_pick.is_some(), "Wahlmodus an");
    let d = a
        .app
        .ws()
        .active_tab()
        .interference_dialog
        .as_ref()
        .unwrap();
    assert!(!d.include_contacts, "Kästchen am Anfang aus");
    assert!(f.has(&tr("interference-contacts")));
}

#[test]
fn clicking_bodies_adds_and_removes() {
    let mut a = App::cubes("planora-interferenz-klick", 25.0);
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.click_text(&tr("menu-inspect"));
    a.click_text(&tr("menu-inspect-interference"));
    assert_eq!(a.dialog_bodies(), Some(vec![]));
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    // Ansicht: Klick fügt hinzu, zweiter Klick nimmt heraus.
    let on0 = a.screen(DVec3::new(5.0, 5.0, 10.0));
    let on1 = a.screen(DVec3::new(30.0, 5.0, 10.0));
    a.click(on0);
    assert_eq!(a.dialog_bodies(), Some(vec![k0]));
    a.click(on1);
    assert_eq!(a.dialog_bodies(), Some(vec![k0, k1]));
    a.click(on0);
    assert_eq!(a.dialog_bodies(), Some(vec![k1]));
    assert!(a.st().selected_body.is_none(), "wählt nicht");
    // Browser: ebenso.
    let name0 = a.st().bodies[0].name.clone();
    a.click(a.row(&name0));
    assert_eq!(a.dialog_bodies(), Some(vec![k1, k0]));
    a.click(a.row(&name0));
    assert_eq!(a.dialog_bodies(), Some(vec![k1]));
}

#[test]
fn compute_disabled_below_two_bodies() {
    let mut ws = workspace("planora-interferenz-netz");
    box_and_mesh(&mut ws);
    let mut a = App::with(ws);
    let f = a.open_via_menu(&[0]);
    assert_eq!(a.dialog_bodies().map(|b| b.len()), Some(1));
    assert!(f.has(&tr("interference-too-few")), "{:?}", f.all());
    a.click_text(&tr("interference-compute"));
    assert!(
        matches!(a.stage(), Some(Stage::Input)),
        "compute must stay disabled: {:?}",
        a.stage()
    );
}

#[test]
fn mesh_body_overlap_is_listed_without_volume() {
    let mut ws = workspace("planora-interferenz-netz-treffer");
    box_and_mesh(&mut ws);
    // Der Netzkörper (Würfel 10 mm) wird gegen den Quader versetzt: die Flächen kreuzen sich.
    ws.active_tab_mut()
        .state
        .set_mesh_transform(
            1,
            planora_exchange::MeshTransform {
                offset: DVec3::splat(5.0),
                scale: 10.0,
                ..planora_exchange::MeshTransform::default()
            },
        )
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let mut a = App::with(ws);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    let f = a.settle(3);
    let Some(Stage::Results(r)) = a.stage() else {
        panic!("no results: {:?}", a.stage());
    };
    assert_eq!(r.groups.len(), 1);
    assert!(
        matches!(
            r.groups[0].outcome,
            planora_app::interference_job::PairOutcome::MeshOverlap
        ),
        "{:?}",
        r.groups[0].outcome
    );
    assert!(f.has(&tr("interference-mesh-overlap")), "{:?}", f.all());
    assert!(
        !f.has(&planora_i18n::fmt_volume(0.0)),
        "mesh rows show no volume: {:?}",
        f.all()
    );
}

/// Gesperrt-Zustand des Eintrags „Interferenz“ im Menü „Prüfen“ (über AccessKit).
fn menu_entry_disabled(ws: &mut Workspace) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let label = tr("menu-inspect-interference");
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
    found.expect("Eintrag Interferenz")
}

#[test]
fn disabled_in_drawing_area_and_read_only() {
    // Alte Version: Befehl ohne Wirkung, Eintrag gesperrt.
    let mut a = App::cubes("planora-interferenz-alt", 25.0);
    assert!(!menu_entry_disabled(a.app.ws_mut()));
    a.app.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::Interference);
    assert!(a.dialog_bodies().is_none());
    a.app.ws_mut().active_tab_mut().read_only = false;
    // Zeichnungsbereich: ebenso.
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
    commands::run_action(a.app.ws_mut(), Action::Interference);
    assert!(a.dialog_bodies().is_none());
}

#[test]
fn cancel_closes_and_leaves_document_unchanged() {
    let mut a = App::cubes("planora-interferenz-abbruch", 25.0);
    a.settle(3);
    let (marker, steps) = (a.st().document.marker(), a.steps());
    let dirty = a.app.ws().active_tab().is_dirty();
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog_bodies().is_none(), "Fenster zu");
    assert!(a.st().interference_pick.is_none(), "Wahlmodus beendet");
    assert_eq!(a.st().document.marker(), marker);
    assert_eq!(a.steps(), steps);
    assert_eq!(a.app.ws().active_tab().is_dirty(), dirty, "kein neues „•“");
    // Auch nach einer Rechnung bleibt das Dokument, wie es war.
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    assert_eq!(a.st().document.marker(), marker);
    assert_eq!(a.steps(), steps);
    assert_eq!(a.app.ws().active_tab().is_dirty(), dirty);
}

#[test]
fn action_has_no_default_key_and_is_bindable() {
    let km = planora_app::keymap::Keymap::defaults();
    assert!(
        planora_app::keymap::shortcut_hint(&km, Action::Interference).is_empty(),
        "ohne Standardtaste"
    );
    assert_eq!(Action::Interference.id(), "pruefen.interferenz");
    assert!(
        Action::ALL.contains(&Action::Interference),
        "in der Belegung"
    );
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"interference"));
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"interference_results"));
}

#[test]
fn separate_bodies_end_with_nothing_found_in_the_input_window() {
    let mut a = App::cubes("planora-interferenz-leer", 25.0);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    let f = a.settle(3);
    assert!(
        matches!(a.stage(), Some(Stage::NothingFound)),
        "{:?}",
        a.stage()
    );
    assert!(f.has(&tr("interference-none-found")), "{:?}", f.all());
    assert!(a.dialog_bodies().is_some(), "Eingabefenster bleibt offen");
}

#[test]
fn overlapping_bodies_end_with_numbered_results() {
    let mut a = App::cubes("planora-interferenz-treffer", 5.0);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    a.settle(3);
    let Some(Stage::Results(r)) = a.stage() else {
        panic!("keine Ergebnisse: {:?}", a.stage());
    };
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.groups[0].number, 1);
    assert!(r.show_all && r.selected.is_none());
    assert_eq!(r.key.bodies.len(), 2);
}

#[test]
fn mesh_cube_inside_brep_box_is_a_mesh_overlap() {
    let mut ws = workspace("planora-interferenz-netz-innen");
    box_and_mesh(&mut ws);
    // Netzwürfel 2 mm mittig im Quader 10 mm: keine Fläche kreuzt sich, nur Enthaltensein.
    ws.active_tab_mut()
        .state
        .set_mesh_transform(
            1,
            planora_exchange::MeshTransform {
                offset: DVec3::splat(4.0),
                scale: 2.0,
                ..planora_exchange::MeshTransform::default()
            },
        )
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let mut a = App::with(ws);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    a.settle(3);
    let Some(Stage::Results(r)) = a.stage() else {
        panic!("no results: {:?}", a.stage());
    };
    assert_eq!(r.groups.len(), 1);
    assert!(
        matches!(
            r.groups[0].outcome,
            planora_app::interference_job::PairOutcome::MeshOverlap
        ),
        "{:?}",
        r.groups[0].outcome
    );
}

#[test]
fn hidden_bodies_are_checked() {
    let mut a = App::cubes("kollision-t6-hidden", 5.0);
    a.state().set_body_hidden(1, true);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    let f = a.settle(3);
    let Some(Stage::Results(r)) = a.stage() else {
        panic!("no results: {:?}", a.stage());
    };
    assert_eq!(r.groups.len(), 1);
    assert!(
        matches!(
            r.groups[0].outcome,
            planora_app::interference_job::PairOutcome::Overlap { volume, .. }
                if (volume - 500.0).abs() < 1e-6
        ),
        "{:?}",
        r.groups[0].outcome
    );
    assert!(f.has(&planora_i18n::fmt_volume(500.0)), "{:?}", f.all());
}

#[test]
fn changing_contacts_checkbox_clears_nothing_found() {
    let mut a = App::cubes("kollision-t6-checkbox", 50.0);
    a.open_via_menu(&[0, 1]);
    a.click_text(&tr("interference-compute"));
    a.wait_done();
    let f = a.settle(3);
    assert!(f.has(&tr("interference-none-found")), "{:?}", f.all());
    a.click_text(&tr("interference-contacts"));
    let f = a.settle(2);
    assert!(matches!(a.stage(), Some(Stage::Input)), "{:?}", a.stage());
    assert!(!f.has(&tr("interference-none-found")), "{:?}", f.all());
}

/// `n` Kugeln mit Radius 10, je 4 mm versetzt auf der x-Achse: viele Paare mit gekrümmter
/// Überschneidung, die Rechnung dauert so lange, dass „Abbrechen“ sie sicher mitten drin trifft.
fn overlapping_spheres(ws: &mut Workspace, n: usize) {
    let tab = ws.active_tab_mut();
    for i in 0..n {
        tab.state.create_sphere(10.0).unwrap();
        tab.observe_history(false);
        let (lo, hi) = tab.state.bodies[i].bounds;
        let center = (lo + hi) * 0.5;
        tab.state
            .move_body(i, DVec3::new(4.0 * i as f64, 0.0, 0.0) - center)
            .unwrap();
        tab.observe_history(false);
    }
}

#[test]
fn cancel_button_during_run_returns_to_input_without_results() {
    // 16 Kugeln: 120 Paare, im Testbau einige Sekunden; die Klicks brauchen Millisekunden.
    const N: usize = 16;
    let mut ws = workspace("kollision-abbruch-laeuft");
    overlapping_spheres(&mut ws, N);
    let mut a = App::with(ws);
    let all: Vec<usize> = (0..N).collect();
    a.open_via_menu(&all);
    let bodies = a.dialog_bodies().unwrap();
    assert_eq!(bodies.len(), N);
    a.click_text(&tr("interference-compute"));
    assert!(
        matches!(a.stage(), Some(Stage::Running(_))),
        "die Rechnung muss noch laufen: {:?}",
        a.stage()
    );
    // Der echte Knopf „Abbrechen“ (im Lauf: `Event::StopRun`).
    a.click_text(&tr("common-cancel"));
    assert!(matches!(a.stage(), Some(Stage::Input)), "{:?}", a.stage());
    assert_eq!(a.dialog_bodies().unwrap(), bodies, "die Körperwahl bleibt");
    assert!(a.st().interference_view.is_none(), "keine Ergebnisse");
    // Auch später kommt kein Teilergebnis mehr an.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let f = a.settle(3);
    assert!(matches!(a.stage(), Some(Stage::Input)), "{:?}", a.stage());
    assert!(a.st().interference_view.is_none());
    assert!(f.has(&tr("interference-title")), "{:?}", f.all());
    assert!(!f.has(&tr("interference-none-found")), "{:?}", f.all());
}
