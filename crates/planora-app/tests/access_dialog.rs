//! Entformung Task 9: Befehl „Zugänglichkeit“ (Prüfen → Zugänglichkeit …), sein Fenster mit
//! Richtungswahl, „Richtung ändern“, Vorschau und Pfeil(en). Echte Maus- und Tastenereignisse
//! mit der ganzen App bei 1920 × 1080 (Muster `draft_dialog.rs`).

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::access_dialog::{self, AccessDialog};
use planora_app::access_layers::{self, AccessGpu};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow};
use planora_app::commands;
use planora_app::keymap::{Action, Binding, KeyChord, Keymap, SetResult};
use planora_app::pull_pick::PickField;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::{AccessSides, AccessibilityDef, DirectionRef, FaceRef};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;
use planora_render::access_map::MAX_ACCESS_LAYERS;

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

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// `n` Würfel 10, der zweite bei x = 25.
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

/// Kamera schräg von oben auf die Körper (links im Bild, rechts davon das Fenster).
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

fn up() -> DirectionRef {
    DirectionRef::Axis(StdAxis::Z)
}

/// Richtung über eine Fläche, die es nicht gibt (verlorener Bezug).
fn lost() -> DirectionRef {
    DirectionRef::Face(FaceRef {
        origin: 987_654,
        role: "gone".into(),
        hint: DVec3::new(5.0, 5.0, 10.0),
    })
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

    fn analyses(&self) -> Vec<planora_feature::Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn undo_label(&self) -> Option<String> {
        self.app.ws().active_tab().undo_label()
    }

    fn dialog(&self) -> Option<AccessDialog> {
        self.app.ws().active_tab().access_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut AccessDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .access_dialog
            .as_mut()
            .expect("access window open")
    }

    /// Prüfen → Zugänglichkeit … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-accessibility"));
        self.settle(2)
    }

    /// Legt über das Menü eine Zugänglichkeit der Körper `bodies` mit Richtung +Z an (OK).
    fn make(&mut self, bodies: &[usize]) -> u32 {
        let before: Vec<u32> = self.analyses().iter().map(|a| a.id).collect();
        self.open_via_menu(bodies);
        self.dialog_mut().form.direction = Some(up());
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
            .expect("accessibility analysis created")
    }
}

fn def_of(a: &App, id: u32) -> AccessibilityDef {
    a.st()
        .document
        .analysis(id)
        .and_then(|x| x.accessibility().cloned())
        .expect("accessibility analysis")
}

#[test]
fn menu_and_action_open_window() {
    let mut a = App::cubes("planora-zugang-menue", 1);
    let f = a.open_via_menu(&[0]);
    assert!(f.has(&tr("access-title")), "{:?}", f.all());
    let d = a.dialog().expect("window open via menu");
    assert_eq!(d.form.bodies, vec![key_of(a.st(), 0)]);
    assert_eq!(d.editing, None);
    assert!(a.st().access_pick.is_some() && a.st().pull_pick.is_some());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none(), "window closed");
    commands::run_action(a.app.ws_mut(), Action::AccessibilityAnalysis);
    let f = a.settle(3);
    assert!(a.dialog().is_some(), "window open via action");
    assert!(f.has(&tr("access-title")), "{:?}", f.all());
    // Andere Prüffenster schließen das Fenster (nur eines wählt in der Ansicht).
    commands::run_action(a.app.ws_mut(), Action::DraftAnalysis);
    a.settle(3);
    assert!(a.dialog().is_none(), "draft window replaces it");
    assert!(a.st().access_pick.is_none() && a.st().access_preview.is_none());
    assert!(a.st().draft_pick.is_some(), "the new window owns the pick");
    // Und umgekehrt.
    commands::run_action(a.app.ws_mut(), Action::AccessibilityAnalysis);
    a.settle(3);
    assert!(a.dialog().is_some());
    assert!(a.st().draft_pick.is_none() && a.st().draft_preview.is_none());
}

#[test]
fn defaults_shown() {
    let mut a = App::cubes("planora-zugang-vorgaben", 1);
    let f = a.open_via_menu(&[0]);
    for key in [
        "analysis-bodies",
        "access-direction",
        "draft-pick-direction",
        "access-sides",
        "access-one",
        "access-flipped",
        "access-both",
        "analysis-opacity",
        "analysis-ok",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    assert!(
        !f.has(&tr("draft-flip")),
        "no flip toggle: the sides replace it"
    );
    let d = a.dialog().unwrap();
    assert_eq!(d.form.direction, None);
    assert_eq!(d.form.sides, AccessSides::One, "Richtung 1");
    assert_eq!(d.form.opacity_pct, 100);
    // Mit Vorauswahl wartet das Feld „Richtung“ auf den Klick.
    assert_eq!(d.pick, PickField::Direction);
    assert_eq!(
        a.st().pull_pick.as_ref().map(|p| p.field),
        Some(PickField::Direction)
    );
    // Im Feld „Richtung“ sind alle drei Grundebenen wählbar (auch ausgeblendete).
    assert_eq!(a.st().origin_plane_rects().len(), 3);
    // Ohne Richtung ist OK gesperrt, nichts angelegt.
    assert!(!d.can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_some(), "OK disabled");
    assert!(a.analyses().is_empty(), "nothing created yet");
    // Ohne Körper beginnt das Feld „Körper“.
    a.click_text(&tr("common-cancel"));
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    assert_eq!(a.dialog().unwrap().pick, PickField::Bodies);
}

#[test]
fn both_shows_two_arrows() {
    let mut a = App::cubes("planora-zugang-pfeile", 1);
    a.open_via_menu(&[0]);
    assert!(
        planora_app::pull_arrow::arrow_of(a.st()).is_none(),
        "no arrow without direction"
    );
    a.dialog_mut().form.direction = Some(up());
    a.settle(3);
    let z = DVec3::Z;
    let dirs = |a: &App| planora_app::pull_arrow::arrow_of(a.st()).expect("arrow").1;
    // Richtung 1: +d.
    assert_eq!(dirs(&a), vec![z]);
    // Richtung 2 (umgekehrt) per Klick: −d.
    a.click_text(&tr("access-flipped"));
    assert_eq!(a.dialog().unwrap().form.sides, AccessSides::Flipped);
    assert_eq!(dirs(&a), vec![-z]);
    // Beide: beide Pfeile.
    a.click_text(&tr("access-both"));
    assert_eq!(a.dialog().unwrap().form.sides, AccessSides::Both);
    assert_eq!(dirs(&a), vec![z, -z]);
    // Wieder Richtung 1.
    a.click_text(&tr("access-one"));
    assert_eq!(dirs(&a), vec![z]);
    // Beide Pfeile sind 70 px lang und zeigen auseinander.
    a.dialog_mut().form.sides = AccessSides::Both;
    a.settle(3);
    let (origin, both) = planora_app::pull_arrow::arrow_of(a.st()).unwrap();
    let ends: Vec<_> = both
        .iter()
        .map(|&v| planora_app::pull_arrow::arrow_ends(a.st(), SCREEN, origin, v).expect("visible"))
        .collect();
    for (from, to) in &ends {
        assert!((from.distance(*to) - 70.0).abs() < 0.5, "70 px arrow");
    }
    assert!((ends[0].1 - ends[0].0).dot(ends[1].1 - ends[1].0) < 0.0);
    // Der Pfeil geht mit dem Fenster.
    a.click_text(&tr("common-cancel"));
    assert!(planora_app::pull_arrow::arrow_of(a.st()).is_none());
}

#[test]
fn ok_is_one_undo_step() {
    let mut a = App::cubes("planora-zugang-ok", 1);
    let steps = a.steps();
    let id = a.make(&[0]);
    assert!(a.dialog().is_none(), "window closed");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].name,
        planora_i18n::tr!("analysis-access-name", n = id)
    );
    let def = def_of(&a, id);
    assert_eq!(def.bodies, vec![key_of(a.st(), 0)]);
    assert_eq!(def.direction, up());
    assert_eq!(def.sides, AccessSides::One);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-access-add")));
    // Eigene Zeile im Ordner „Analyse“ mit eigenem Symbol.
    assert_eq!(AnalysisRow::of(&list[0]), AnalysisRow::Accessibility);
    assert!(
        browser::row_rects(&a.ctx)
            .iter()
            .any(|(n, _)| *n == list[0].name)
    );
    let (warn, hint) = browser::analysis_row_hint(a.st(), id, AnalysisRow::Accessibility);
    assert!(!warn);
    assert_eq!(hint, tr("tree-access-hint"));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
    commands::run_action(a.app.ws_mut(), Action::Redo);
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    // Bearbeiten und OK ohne Änderung: kein Rückgängig-Schritt.
    let steps = a.steps();
    a.state().access_edit_request = Some(id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_none());
    assert_eq!(a.steps(), steps, "unchanged OK adds no step");
    // Bearbeiten (Wunsch aus dem Browser) ändert in einem Schritt.
    a.state().access_edit_request = Some(id);
    a.settle(2);
    a.click_text(&tr("access-both"));
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-access-edit")));
    assert_eq!(def_of(&a, id).sides, AccessSides::Both);
}

#[test]
fn cancel_leaves_nothing() {
    let mut a = App::cubes("planora-zugang-abbruch", 1);
    a.settle(3);
    let (marker, edits, steps) = (
        a.st().document.marker(),
        a.st().document.edit_count(),
        a.steps(),
    );
    let (label, dirty) = (a.undo_label(), a.app.ws().active_tab().is_dirty());
    a.open_via_menu(&[0]);
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(a.st().access_preview.is_some(), "preview while open");
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    assert!(a.dialog().is_none(), "window closed");
    assert_eq!(a.st().document.marker(), marker);
    assert_eq!(a.st().document.edit_count(), edits);
    assert_eq!(a.steps(), steps, "no undo step");
    assert_eq!(a.undo_label(), label);
    assert_eq!(a.app.ws().active_tab().is_dirty(), dirty);
    assert!(a.st().access_preview.is_none());
    assert!(a.st().access_pick.is_none());
    assert!(a.st().pull_pick.is_none());
    assert!(a.analyses().is_empty());
}

#[test]
fn too_many_hint_in_browser_row() {
    let mut a = App::cubes("planora-zugang-zuviele", 9);
    let ids: Vec<u32> = (0..9)
        .map(|i| {
            let def = AccessibilityDef::new(vec![key_of(a.st(), i)], up());
            let id = a.state().document.add_accessibility(def);
            assert_ne!(id, 0);
            id
        })
        .collect();
    a.settle(3);
    let first = a.analyses().into_iter().find(|x| x.id == ids[0]).unwrap();
    let (warn, hint) = browser::analysis_row_hint(a.st(), ids[0], AnalysisRow::of(&first));
    assert_eq!(AnalysisRow::of(&first), AnalysisRow::Accessibility);
    assert!(!warn, "no red warning, only the hint");
    assert_eq!(hint, tr("access-too-many"));
    // Die Zeile steht im Browser; die neueren haben ihre Ebene und den normalen Hinweis.
    assert!(
        browser::row_rects(&a.ctx)
            .iter()
            .any(|(n, _)| *n == first.name)
    );
    let newest = a.analyses().into_iter().find(|x| x.id == ids[8]).unwrap();
    let (warn, hint) = browser::analysis_row_hint(a.st(), ids[8], AnalysisRow::of(&newest));
    assert!(!warn);
    assert_eq!(hint, tr("tree-access-hint"));
}

// TP 10 Paket 3 Task 11 (P3-18): Scheitert auch der automatische neue Versuch der Kartentextur,
// zeigen Fenster und Browserzeile „Erneut versuchen“; ein Klick versucht genau einmal neu.
#[test]
fn retry_button_tries_exactly_once() {
    let mut a = App::cubes("planora-zugang-neuversuch", 1);
    let id = a.make(&[0]);
    a.state().access_edit_request = Some(id);
    let f = a.settle(3);
    assert!(a.dialog().is_some(), "edit window open");
    assert!(!f.has(&tr("analysis-retry")), "no failure, no button");
    let row = |a: &App| {
        let x = a.analyses().into_iter().find(|x| x.id == id).unwrap();
        browser::analysis_row_hint(a.st(), id, AnalysisRow::of(&x))
    };
    assert_eq!(row(&a).1, tr("tree-access-hint"));

    // Die Grafikkarte meldet: auch der neue Versuch für diese Karten ist gescheitert.
    let key = access_layers::access_maps(a.st()).expect("maps").key;
    access_layers::set_gpu_status(
        a.st(),
        AccessGpu {
            layer_limit: MAX_ACCESS_LAYERS,
            needs_retry: Some(key),
        },
    );
    let f = a.settle(2);
    assert!(f.has(&tr("analysis-retry")), "{:?}", f.all());
    assert!(access_layers::needs_retry(a.st()));
    let (warn, hint) = row(&a);
    assert!(!warn, "a hint, not a warning");
    assert_eq!(hint, tr("access-out-of-memory"));

    a.click_text(&tr("analysis-retry"));
    assert!(access_layers::take_retry_request(a.st()), "one retry");
    assert!(!access_layers::take_retry_request(a.st()), "exactly once");
    let f = a.settle(3);
    assert!(
        !f.has(&tr("analysis-retry")),
        "button gone until the GPU fails again: {:?}",
        f.all()
    );
    assert!(!access_layers::needs_retry(a.st()));
    assert!(!access_layers::take_retry_request(a.st()));
}

#[test]
fn edit_lost_direction_opens_empty() {
    let mut a = App::cubes("planora-zugang-verloren", 1);
    let k = key_of(a.st(), 0);
    let id = a
        .state()
        .document
        .add_accessibility(AccessibilityDef::new(vec![k], lost()));
    assert_ne!(id, 0);
    a.settle(3);
    let (warn, _) = browser::analysis_row_hint(a.st(), id, AnalysisRow::Accessibility);
    assert!(warn, "row warns without direction");
    access_dialog::open_edit(a.app.ws_mut(), id);
    let f = a.settle(3);
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.form.bodies, vec![k]);
    assert_eq!(d.form.direction, None, "lost direction opens empty");
    assert_eq!(d.pick, PickField::Direction);
    assert!(!d.can_apply());
    assert!(f.has(&tr("draft-pick-direction")), "{:?}", f.all());
    assert!(a.st().access_preview.is_none());
    let before = a.analyses();
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_some(), "OK disabled: window stays open");
    assert_eq!(a.analyses(), before, "nothing changed");
    // Eine neue Richtung macht OK wieder möglich.
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_none());
    assert_eq!(def_of(&a, id).direction, up());
}

#[test]
fn shortcut_assignable_in_settings() {
    let mut km = Keymap::defaults();
    assert!(
        planora_app::keymap::shortcut_hint(&km, Action::AccessibilityAnalysis).is_empty(),
        "no default key, as in Fusion"
    );
    assert_eq!(
        Action::AccessibilityAnalysis.id(),
        "pruefen.zugaenglichkeit"
    );
    let b = Binding::Key(KeyChord {
        key: egui::Key::F8,
        ctrl: false,
        shift: false,
        alt: false,
    });
    assert_eq!(km.set(Action::AccessibilityAnalysis, 0, b), SetResult::Ok);
    assert_eq!(km.bindings(Action::AccessibilityAnalysis), &[b]);
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"accessibility"));
}

/// Wie Abbrechen: Esc und ein anderes Prüffenster lassen nichts zurück.
#[test]
fn escape_and_other_window_leave_nothing() {
    let mut a = App::cubes("planora-zugang-esc", 1);
    a.settle(3);
    let (edits, steps) = (a.st().document.edit_count(), a.steps());
    let check = |a: &App| {
        assert!(a.dialog().is_none(), "window closed");
        assert!(a.st().access_preview.is_none());
        assert!(a.st().access_pick.is_none());
        assert!(a.st().pull_pick.is_none());
        assert!(
            planora_app::pull_arrow::arrow_of(a.st()).is_none(),
            "no arrow"
        );
        assert_eq!(a.st().document.edit_count(), edits);
        assert_eq!(a.steps(), steps);
        assert!(a.analyses().is_empty());
    };
    a.open_via_menu(&[0]);
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(a.st().access_preview.is_some());
    a.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(3);
    check(&a);
    a.open_via_menu(&[0]);
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(a.st().access_preview.is_some());
    commands::run_action(a.app.ws_mut(), Action::ZebraAnalysis);
    a.settle(3);
    assert!(a.app.ws().active_tab().zebra_dialog.is_some(), "zebra open");
    check(&a);
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Richtung“)
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Richtung“)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl Rig {
    fn new(prefix: &str, setup: impl FnOnce(&mut Workspace)) -> Rig {
        let mut ws = workspace(prefix);
        setup(&mut ws);
        aim(&mut ws.active_tab_mut().state);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig { ctx, ws, time: 0.0 }
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.ws.active_tab().state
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
            access_dialog::show_in_ws(ui.ctx(), ws);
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

    fn dialog(&self) -> &AccessDialog {
        self.ws.active_tab().access_dialog.as_ref().expect("open")
    }

    fn screen(&self, p: DVec3) -> Pos2 {
        let v = self
            .st()
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("in view");
        pos2(v.x, v.y)
    }

    /// Öffnet das Fenster mit dem Körper 0 vorgewählt (Feld „Richtung“ aktiv).
    fn open(&mut self) {
        self.state().set_body_selection(vec![0]);
        commands::run_action(&mut self.ws, Action::AccessibilityAnalysis);
        self.frame(vec![]);
        self.frame(vec![]);
        assert_eq!(self.dialog().pick, PickField::Direction);
    }
}

#[test]
fn pick_top_face_sets_direction() {
    let mut r = Rig::new("planora-zugang-flaeche", |ws| cubes(ws, 2));
    r.open();
    let k0 = key_of(r.st(), 0);
    let top = r.screen(DVec3::new(5.0, 5.0, 10.0));
    r.click(top);
    let d = r.dialog().form.direction.clone().expect("direction picked");
    assert!(matches!(d, DirectionRef::Face(_)), "{d:?}");
    let v = planora_app::direction_cache::resolved_direction(r.st(), &d).unwrap();
    assert!((v - DVec3::Z).length() < 1e-9, "top face pulls up: {v:?}");
    assert_eq!(r.dialog().form.bodies, vec![k0], "body field unchanged");
    assert!(!r.st().pull_pick.as_ref().unwrap().rejected);
    assert_eq!(r.st().access_preview.as_ref().unwrap().def.direction, d);
}
