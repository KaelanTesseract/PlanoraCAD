//! Entformung Task 8: Befehl „Entformschräge“ (Prüfen → Entformschräge …), sein Fenster mit
//! Richtungswahl, Vorschau und Pfeil. Echte Maus- und Tastenereignisse mit der ganzen App bei
//! 1920 × 1080 (Muster `curvature_map_dialog.rs`); die Wahl in der Ansicht mit Fenster und
//! Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow};
use planora_app::commands;
use planora_app::draft_dialog::{self, DraftDialog};
use planora_app::keymap::{Action, Binding, KeyChord, Keymap, SetResult};
use planora_app::pull_pick::PickField;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::{DirectionRef, DraftDef, FaceRef, PullDirection};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;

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

    fn count(&self, text: &str) -> usize {
        self.seen.iter().filter(|s| s.text == text).count()
    }

    /// Text des Zahlenfelds in der Zeile der `nth` (von oben) Beschriftung `label`: der nächste
    /// Text rechts daneben auf derselben Höhe (ohne das Gradzeichen).
    fn value_after(&self, label: &str, nth: usize) -> String {
        let mut rows: Vec<&Seen> = self.seen.iter().filter(|s| s.text == label).collect();
        rows.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        let l = rows
            .get(nth)
            .unwrap_or_else(|| panic!("{label:?} #{nth} not visible: {:?}", self.all()));
        self.seen
            .iter()
            .filter(|s| {
                s.text != "°"
                    && s.rect.left() > l.rect.right()
                    && (s.rect.center().y - l.rect.center().y).abs() < 4.0
            })
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .map(|s| s.text.clone())
            .unwrap_or_else(|| panic!("no field after {label:?}: {:?}", self.all()))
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
fn lost() -> PullDirection {
    PullDirection {
        reference: DirectionRef::Face(FaceRef {
            origin: 987_654,
            role: "gone".into(),
            hint: DVec3::new(5.0, 5.0, 10.0),
        }),
        flip: false,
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

    fn dialog(&self) -> Option<DraftDialog> {
        self.app.ws().active_tab().draft_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut DraftDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .draft_dialog
            .as_mut()
            .expect("draft window open")
    }

    /// Prüfen → Entformschräge … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-draft"));
        self.settle(2)
    }

    /// Legt über das Menü eine Entformschräge der Körper `bodies` mit Richtung +Z an (OK).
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
            .expect("draft analysis created")
    }
}

#[test]
fn menu_and_action_open_window() {
    let mut a = App::cubes("planora-entform-menue", 1);
    let f = a.open_via_menu(&[0]);
    assert!(f.has(&tr("draft-title")), "{:?}", f.all());
    let d = a.dialog().expect("window open via menu");
    assert_eq!(d.form.bodies, vec![key_of(a.st(), 0)]);
    assert_eq!(d.editing, None);
    assert!(a.st().draft_pick.is_some() && a.st().pull_pick.is_some());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none(), "window closed");
    commands::run_action(a.app.ws_mut(), Action::DraftAnalysis);
    let f = a.settle(3);
    assert!(a.dialog().is_some(), "window open via action");
    assert!(f.has(&tr("draft-title")), "{:?}", f.all());
    // Andere Prüffenster schließen das Fenster (nur eines wählt in der Ansicht).
    commands::run_action(a.app.ws_mut(), Action::CurvatureMap);
    a.settle(3);
    assert!(a.dialog().is_none(), "curvature window replaces it");
    assert!(a.st().draft_pick.is_none() && a.st().pull_pick.is_none());
    assert!(a.st().draft_preview.is_none());
}

#[test]
fn defaults_shown() {
    let mut a = App::cubes("planora-entform-vorgaben", 1);
    let f = a.open_via_menu(&[0]);
    for key in [
        "analysis-bodies",
        "draft-direction",
        "draft-pick-direction",
        "draft-flip",
        "draft-angle",
        "draft-start",
        "draft-stop",
        "draft-tolerance",
        "analysis-opacity",
        "analysis-high-quality",
        "analysis-ok",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    assert!(f.has("°"), "{:?}", f.all());
    assert_eq!(f.value_after(&tr("draft-start"), 0), "-2");
    assert_eq!(f.value_after(&tr("draft-stop"), 0), "2");
    // Toleranzzone an wie Fusion (TP 10 Paket 3, Task 11): das zweite Paar zeigt den Versatz
    // zum Winkel, −0,5° und +0,5°.
    assert_eq!(f.count(&tr("draft-start")), 2, "{:?}", f.all());
    assert_eq!(f.value_after(&tr("draft-start"), 1), "-0,5");
    assert_eq!(f.value_after(&tr("draft-stop"), 1), "0,5");
    let d = a.dialog().unwrap();
    assert_eq!(d.form.direction, None);
    assert!(!d.form.flip);
    assert_eq!((d.form.angle_neg, d.form.angle_pos), (-2.0, 2.0));
    assert!(d.form.tolerance);
    assert_eq!((d.form.tolerance_neg, d.form.tolerance_pos), (-2.5, 2.5));
    assert_eq!(d.form.opacity_pct, 100);
    assert!(!d.form.high_quality);
    // Mit Vorauswahl wartet das Feld „Richtung“ auf den Klick.
    assert_eq!(d.pick, PickField::Direction);
    assert_eq!(
        a.st().pull_pick.as_ref().map(|p| p.field),
        Some(PickField::Direction)
    );
    // Toleranzzone aus: nur ein Paar Start/Stopp.
    a.click_text(&tr("draft-tolerance"));
    let f = a.settle(2);
    assert!(!a.dialog().unwrap().form.tolerance);
    assert_eq!(f.count(&tr("draft-start")), 1, "{:?}", f.all());
    assert!(!f.has("-0,5") && !f.has("0,5"), "{:?}", f.all());
    assert!(a.analyses().is_empty(), "nothing created yet");
}

#[test]
fn ok_disabled_without_body_or_direction() {
    let mut a = App::cubes("planora-entform-leer", 1);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    let d = a.dialog().unwrap();
    assert!(d.form.bodies.is_empty() && d.form.direction.is_none());
    assert_eq!(
        d.pick,
        PickField::Bodies,
        "without bodies the body field is first"
    );
    assert!(!d.can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(
        a.analyses().is_empty(),
        "OK without body or direction does nothing"
    );
    assert!(a.dialog().is_some(), "window stays open");
    // Richtung ohne Körper.
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty());
    // Körper ohne Richtung.
    let k = key_of(a.st(), 0);
    a.dialog_mut().form.direction = None;
    a.dialog_mut().form.bodies = vec![k];
    a.settle(2);
    assert!(!a.dialog().unwrap().can_apply());
    assert!(
        a.st().draft_preview.is_none(),
        "no preview without direction"
    );
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty());
    // Beides: OK geht.
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(a.dialog().unwrap().can_apply());
    assert!(
        a.st().draft_preview.is_some(),
        "preview with body and direction"
    );
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.analyses().len(), 1);
}

#[test]
fn ok_disabled_for_bad_angles() {
    let mut a = App::cubes("planora-entform-winkel", 1);
    a.open_via_menu(&[0]);
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    assert!(a.dialog().unwrap().can_apply());
    // Start über 0°.
    a.dialog_mut().form.angle_neg = 1.0;
    let f = a.settle(2);
    assert_eq!(
        f.value_after(&tr("draft-start"), 0),
        "1",
        "the bad value stays visible in the start field"
    );
    assert!(a.dialog().unwrap().form.to_def().is_none());
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "bad start angle creates nothing");
    // Toleranz-Start −1° über Start −2°.
    let form = &mut a.dialog_mut().form;
    form.angle_neg = -2.0;
    form.tolerance = true;
    form.tolerance_neg = -1.0;
    a.settle(2);
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "bad tolerance creates nothing");
    // Die Setter klemmen auf die Grenzen der Eingabe (±15° wie Fusion); die Toleranz folgt
    // mit ihrem Versatz.
    let form = &mut a.dialog_mut().form;
    form.tolerance_neg = -2.5;
    form.set_angle_neg(5.0);
    assert_eq!(form.angle_neg, 0.0);
    assert_eq!(form.tolerance_neg, -0.5, "tolerance start keeps its offset");
    form.set_angle_neg(-120.0);
    assert_eq!(form.angle_neg, -15.0);
    assert_eq!(form.tolerance_neg, -15.5);
    form.set_angle_pos(-1.0);
    assert_eq!(form.angle_pos, 0.0);
    assert_eq!(form.tolerance_pos, 0.5);
    form.set_angle_pos(100.0);
    assert_eq!(form.angle_pos, 15.0);
    assert_eq!(form.tolerance_pos, 15.5, "tolerance stop follows the stop");
    form.set_angle_neg(-2.0);
    form.set_tolerance_neg(1.0);
    assert_eq!(form.tolerance_neg, -2.0, "offset clamped to 0");
    form.set_angle_pos(2.0);
    form.set_tolerance_pos(-1.0);
    assert_eq!(form.tolerance_pos, 2.0, "offset clamped to 0");
    form.set_angle_neg(f64::NAN);
    assert_eq!(form.angle_neg, -2.0, "not a number keeps the value");
    a.settle(2);
    assert!(a.dialog().unwrap().can_apply());
}

#[test]
fn cancel_leaves_nothing() {
    let mut a = App::cubes("planora-entform-abbruch", 1);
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
    assert!(a.st().draft_preview.is_some(), "preview while open");
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    assert!(a.dialog().is_none(), "window closed");
    assert_eq!(a.st().document.marker(), marker);
    assert_eq!(a.st().document.edit_count(), edits);
    assert_eq!(a.steps(), steps, "no undo step");
    assert_eq!(a.undo_label(), label);
    assert_eq!(a.app.ws().active_tab().is_dirty(), dirty);
    assert!(a.st().draft_preview.is_none());
    assert!(a.st().draft_pick.is_none());
    assert!(a.st().pull_pick.is_none());
    assert!(a.analyses().is_empty());
}

/// Wie Abbrechen: Esc und ein anderes Prüffenster lassen nichts zurück.
#[test]
fn escape_and_other_window_leave_nothing() {
    let mut a = App::cubes("planora-entform-esc", 1);
    a.settle(3);
    let (edits, steps) = (a.st().document.edit_count(), a.steps());
    let check = |a: &App| {
        assert!(a.dialog().is_none(), "window closed");
        assert!(a.st().draft_preview.is_none());
        assert!(a.st().draft_pick.is_none());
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
    assert!(a.st().draft_preview.is_some());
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
    assert!(a.st().draft_preview.is_some());
    commands::run_action(a.app.ws_mut(), Action::ZebraAnalysis);
    a.settle(3);
    assert!(a.app.ws().active_tab().zebra_dialog.is_some(), "zebra open");
    check(&a);
}

#[test]
fn ok_is_one_undo_step() {
    let mut a = App::cubes("planora-entform-ok", 1);
    let steps = a.steps();
    let id = a.make(&[0]);
    assert!(a.dialog().is_none(), "window closed");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].name,
        planora_i18n::tr!("analysis-draft-name", n = id)
    );
    let def = list[0].draft().expect("draft analysis");
    assert_eq!(def.bodies, vec![key_of(a.st(), 0)]);
    assert_eq!(def.direction.reference, up());
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-draft-add")));
    // Eigene Zeile im Ordner „Analyse“ (nicht mehr die der Krümmungskarte).
    assert_eq!(AnalysisRow::of(&list[0]), AnalysisRow::Draft);
    assert!(
        browser::row_rects(&a.ctx)
            .iter()
            .any(|(n, _)| *n == list[0].name)
    );
    let (warn, hint) = browser::analysis_row_hint(a.st(), id, AnalysisRow::Draft);
    assert!(!warn);
    assert_eq!(hint, tr("tree-draft-hint"));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
    commands::run_action(a.app.ws_mut(), Action::Redo);
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    // Bearbeiten und OK ohne Änderung: kein Rückgängig-Schritt.
    let steps = a.steps();
    a.state().draft_edit_request = Some(id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_none());
    assert_eq!(a.steps(), steps, "unchanged OK adds no step");
    // Bearbeiten (Wunsch aus dem Browser) ändert in einem Schritt.
    a.state().draft_edit_request = Some(id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.dialog_mut().form.flip = true;
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-draft-edit")));
    assert!(a.analyses()[0].draft().unwrap().direction.flip);
}

#[test]
fn edit_lost_direction_opens_empty_and_ok_disabled() {
    let mut a = App::cubes("planora-entform-verloren", 1);
    let k = key_of(a.st(), 0);
    let id = a.state().document.add_draft(DraftDef::new(vec![k], lost()));
    assert_ne!(id, 0);
    a.settle(3);
    let (warn, _) = browser::analysis_row_hint(a.st(), id, AnalysisRow::Draft);
    assert!(warn, "row warns without direction");
    draft_dialog::open_edit(a.app.ws_mut(), id);
    let f = a.settle(3);
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.form.bodies, vec![k]);
    assert_eq!(d.form.direction, None, "lost direction opens empty");
    assert_eq!(d.pick, PickField::Direction);
    assert!(!d.can_apply());
    assert!(f.has(&tr("draft-pick-direction")), "{:?}", f.all());
    assert!(a.st().draft_preview.is_none());
    let before = a.analyses();
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_some(), "OK disabled: window stays open");
    assert_eq!(a.analyses(), before, "nothing changed");
    // Eine neue Richtung macht OK wieder möglich.
    a.dialog_mut().form.direction = Some(up());
    a.settle(2);
    a.click_text(&tr("analysis-ok"));
    assert!(a.dialog().is_none());
    assert_eq!(a.analyses()[0].draft().unwrap().direction.reference, up());
}

#[test]
fn tolerance_toggle_keeps_values() {
    let mut a = App::cubes("planora-entform-toleranz", 1);
    a.open_via_menu(&[0]);
    a.dialog_mut().form.direction = Some(up());
    let form = &mut a.dialog_mut().form;
    assert!(form.tolerance, "on by default");
    // Versatz −4° und +3° zum Winkel ±2°.
    form.set_tolerance_neg(-4.0);
    form.set_tolerance_pos(3.0);
    let f = a.settle(2);
    assert!(f.has("-4") && f.has("3"), "{:?}", f.all());
    // Aus: Felder weg, Werte bleiben.
    a.click_text(&tr("draft-tolerance"));
    let f = a.settle(2);
    let d = a.dialog().unwrap();
    assert!(!d.form.tolerance);
    assert_eq!((d.form.tolerance_neg, d.form.tolerance_pos), (-6.0, 5.0));
    assert!(!f.has("-4") && !f.has("3"), "{:?}", f.all());
    let p = a.st().draft_preview.clone().expect("preview");
    assert!(!p.def.tolerance);
    assert_eq!((p.def.tolerance_neg, p.def.tolerance_pos), (-6.0, 5.0));
    // Wieder an: dieselben Werte.
    a.click_text(&tr("draft-tolerance"));
    let f = a.settle(2);
    assert!(f.has("-4") && f.has("3"), "{:?}", f.all());
    // Gespeichert werden sie auch ausgeschaltet.
    a.click_text(&tr("draft-tolerance"));
    a.click_text(&tr("analysis-ok"));
    let def = a.analyses()[0].draft().unwrap().clone();
    assert!(!def.tolerance);
    assert_eq!((def.tolerance_neg, def.tolerance_pos), (-6.0, 5.0));
}

#[test]
fn shortcut_assignable_in_settings() {
    let mut km = Keymap::defaults();
    assert!(
        planora_app::keymap::shortcut_hint(&km, Action::DraftAnalysis).is_empty(),
        "no default key, as in Fusion"
    );
    assert_eq!(Action::DraftAnalysis.id(), "pruefen.entformschraege");
    let b = Binding::Key(KeyChord {
        key: egui::Key::F9,
        ctrl: false,
        shift: false,
        alt: false,
    });
    assert_eq!(km.set(Action::DraftAnalysis, 0, b), SetResult::Ok);
    assert_eq!(km.bindings(Action::DraftAnalysis), &[b]);
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"draft"));
}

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
            draft_dialog::show_in_ws(ui.ctx(), ws);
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

    fn dialog(&self) -> &DraftDialog {
        self.ws.active_tab().draft_dialog.as_ref().expect("open")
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
        commands::run_action(&mut self.ws, Action::DraftAnalysis);
        self.frame(vec![]);
        self.frame(vec![]);
        assert_eq!(self.dialog().pick, PickField::Direction);
    }
}

#[test]
fn pick_top_face_sets_direction() {
    let mut r = Rig::new("planora-entform-flaeche", |ws| cubes(ws, 2));
    r.open();
    let k0 = key_of(r.st(), 0);
    let selected = r.st().selected_body;
    let top = r.screen(DVec3::new(5.0, 5.0, 10.0));
    r.click(top);
    let d = r.dialog().form.direction.clone().expect("direction picked");
    assert!(matches!(d, DirectionRef::Face(_)), "{d:?}");
    let v = planora_app::direction_cache::resolved_direction(r.st(), &d).unwrap();
    assert!((v - DVec3::Z).length() < 1e-9, "top face pulls up: {v:?}");
    assert_eq!(r.dialog().form.bodies, vec![k0], "body field unchanged");
    assert_eq!(r.st().selected_body, selected, "does not select");
    assert!(!r.st().pull_pick.as_ref().unwrap().rejected);
    // Vorschau mit dieser Richtung; der Pfeil steht an der Mitte des Körpers.
    let p = r.st().draft_preview.clone().expect("preview");
    assert_eq!(p.def.direction.reference, d);
    let center = planora_app::pull_arrow::bodies_center(r.st(), &[k0]).unwrap();
    assert!((center - DVec3::splat(5.0)).length() < 1e-9);
    let (foot, tip) = planora_app::pull_arrow::arrow_ends(r.st(), SCREEN, center, v).unwrap();
    let len = (tip - foot).length();
    assert!((len - 70.0).abs() < 0.5, "70 px arrow: {len}");
    assert!(tip.y < foot.y, "points up on screen");
    // Im Feld „Richtung“ zählt ein Klick auf einen Körper nicht für das Feld „Körper“.
    let other = r.screen(DVec3::new(30.0, 5.0, 10.0));
    r.click(other);
    assert_eq!(r.dialog().form.bodies, vec![k0]);
    // Zurück ins Feld „Körper“: derselbe Klick nimmt den Körper auf, die Richtung bleibt.
    r.ws.active_tab_mut().draft_dialog.as_mut().unwrap().pick = PickField::Bodies;
    r.frame(vec![]);
    r.click(other);
    let k1 = key_of(r.st(), 1);
    assert_eq!(r.dialog().form.bodies, vec![k0, k1]);
    assert!(matches!(
        r.dialog().form.direction,
        Some(DirectionRef::Face(_))
    ));
    // Ungültige Winkel: keine Vorschau, der Pfeil bleibt (er kommt aus den Eingaben).
    r.ws.active_tab_mut()
        .draft_dialog
        .as_mut()
        .unwrap()
        .form
        .angle_neg = 1.0;
    r.frame(vec![]);
    assert!(r.st().draft_preview.is_none());
    let (_, dirs) = planora_app::pull_arrow::arrow_of(r.st()).expect("arrow stays");
    assert!((dirs[0] - DVec3::Z).length() < 1e-9);
    // Umkehren dreht den Pfeil.
    r.ws.active_tab_mut()
        .draft_dialog
        .as_mut()
        .unwrap()
        .form
        .flip = true;
    r.frame(vec![]);
    let (_, dirs) = planora_app::pull_arrow::arrow_of(r.st()).unwrap();
    assert!((dirs[0] + DVec3::Z).length() < 1e-9);
}

#[test]
fn pick_origin_plane_in_the_view() {
    let mut r = Rig::new("planora-entform-grundebene", |ws| cubes(ws, 1));
    // Im Baum ausgeblendet: beim Wählen der Richtung stehen trotzdem alle drei bereit.
    assert!(r.st().origin_plane_rects().is_empty());
    r.open();
    assert_eq!(
        r.st().origin_plane_rects().len(),
        3,
        "all three while picking"
    );
    // Neben dem Würfel auf der XY-Ebene: dort liegt nur eine Grundebene.
    let at = r.screen(DVec3::new(-6.0, 20.0, 0.0));
    r.frame(vec![Event::PointerMoved(at)]);
    assert!(
        r.st().origin_hover.is_some(),
        "origin plane lit under the pointer"
    );
    r.click(at);
    let d = r.dialog().form.direction.clone();
    assert!(
        matches!(
            d,
            Some(DirectionRef::Plane(
                planora_feature::planes::PlaneBase::Standard(_)
            ))
        ),
        "{d:?}"
    );
    assert!(!r.st().pull_pick.as_ref().unwrap().rejected);
    assert_eq!(r.st().message, None);
    // Im Feld „Körper“ nur noch die sichtbaren (keine).
    r.ws.active_tab_mut().draft_dialog.as_mut().unwrap().pick = PickField::Bodies;
    r.frame(vec![]);
    assert!(r.st().origin_plane_rects().is_empty());
}

#[test]
fn pick_sphere_is_rejected_with_status() {
    let mut r = Rig::new("planora-entform-kugel", |ws| {
        let tab = ws.active_tab_mut();
        tab.state.create_sphere(10.0).unwrap();
        tab.observe_history(false);
    });
    r.open();
    let top = r.screen(DVec3::new(0.0, 0.0, 10.0));
    r.click(top);
    assert_eq!(r.dialog().form.direction, None, "sphere is no direction");
    assert_eq!(r.st().message, Some(tr("pull-direction-bad")));
    assert_eq!(r.st().pull_pick.as_ref().map(|p| p.rejected), Some(true));
    assert!(r.st().draft_preview.is_none());
}

#[test]
fn origin_plane_and_axis_from_the_browser() {
    let mut a = App::cubes("planora-entform-ursprung", 1);
    a.open_via_menu(&[0]);
    // Ordner „Ursprung“ aufklappen: dann stehen Achsen und Grundebenen darin.
    let axis_x = browser::ucs_part_name(planora_feature::UcsPart::Axis(StdAxis::X));
    a.state().tree_folders.toggle(browser::Folder::Origin);
    a.settle(3);
    let row = |a: &App, name: &str| {
        browser::row_rects(&a.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("row {name:?} missing"))
    };
    let at = row(&a, &axis_x);
    a.click(at);
    assert_eq!(
        a.dialog().unwrap().form.direction,
        Some(DirectionRef::Axis(StdAxis::X))
    );
    let at = row(&a, &tr("tree-plane-xy"));
    a.click(at);
    assert_eq!(
        a.dialog().unwrap().form.direction,
        Some(DirectionRef::Plane(
            planora_feature::planes::PlaneBase::Standard(planora_feature::StandardPlane::XY)
        ))
    );
    // Die Achsen stehen seit dem Handtest dev.10 immer im Ordner, wie in Fusion. Im Feld „Körper“
    // ändert ein Klick darauf nichts an der Richtung.
    a.dialog_mut().pick = PickField::Bodies;
    a.settle(3);
    let before = a.dialog().unwrap().form.direction;
    let at = row(&a, &axis_x);
    a.click(at);
    assert_eq!(a.dialog().unwrap().form.direction, before);
}

// TP 10 Paket 3 Task 11: Die Toleranzfelder zeigen den Versatz zum Winkel wie Fusion, 0 bis 5°;
// er bleibt, wenn sich der Winkel ändert.
#[test]
fn tolerance_offset_follows_angle_and_is_limited() {
    let mut a = App::cubes("planora-entform-versatz", 1);
    a.open_via_menu(&[0]);
    let form = &mut a.dialog_mut().form;
    assert_eq!(
        (form.tolerance_offset_neg(), form.tolerance_offset_pos()),
        (-0.5, 0.5)
    );
    form.set_angle_neg(-4.0);
    form.set_angle_pos(6.0);
    assert_eq!((form.tolerance_neg, form.tolerance_pos), (-4.5, 6.5));
    form.set_tolerance_neg(-8.0);
    form.set_tolerance_pos(7.0);
    assert_eq!(
        (form.tolerance_offset_neg(), form.tolerance_offset_pos()),
        (-5.0, 5.0),
        "offset at most 5°"
    );
    assert_eq!((form.tolerance_neg, form.tolerance_pos), (-9.0, 11.0));
    form.set_tolerance_neg(2.0);
    form.set_tolerance_pos(-2.0);
    assert_eq!((form.tolerance_neg, form.tolerance_pos), (-4.0, 6.0));
    let f = a.settle(2);
    assert_eq!(f.value_after(&tr("draft-start"), 1), "0");
    assert_eq!(f.value_after(&tr("draft-stop"), 1), "0");
}

// TP 10 Paket 3 Task 11: Eine ältere Analyse mit Stopp 20° (über der Eingabegrenze 15°) und
// Toleranz 3° darüber öffnet unverändert; erst eine Eingabe klemmt.
#[test]
fn old_wide_draft_opens_unchanged() {
    let mut a = App::cubes("planora-entform-alt", 1);
    let k = key_of(a.st(), 0);
    let mut def = DraftDef::new(
        vec![k],
        PullDirection {
            reference: up(),
            flip: false,
        },
    );
    def.angle_pos = 20.0;
    def.tolerance = false;
    def.tolerance_neg = -5.0;
    def.tolerance_pos = 23.0;
    assert!(def.is_valid());
    let id = a.state().document.add_draft(def.clone());
    a.settle(3);
    draft_dialog::open_edit(a.app.ws_mut(), id);
    let f = a.settle(3);
    assert_eq!(f.value_after(&tr("draft-stop"), 0), "20");
    let d = a.dialog().expect("edit window open");
    assert_eq!(
        d.form.to_def(),
        Some(def.clone()),
        "opening changes nothing"
    );
    a.click_text(&tr("analysis-ok"));
    assert_eq!(
        a.analyses()[0].draft(),
        Some(&def),
        "OK keeps the old values"
    );
    // Eine neue Eingabe klemmt auf ±15°.
    draft_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    let form = &mut a.dialog_mut().form;
    form.set_angle_pos(30.0);
    assert_eq!(form.angle_pos, 15.0);
    assert_eq!(form.tolerance_pos, 18.0, "offset 3° kept");
}
