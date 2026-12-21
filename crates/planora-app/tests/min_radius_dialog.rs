//! Krümmung Task 11: Befehl „Minimalradius“ (Prüfen → Minimalradius …), sein Fenster mit
//! Vorschau und „Kleinster Radius“, die Zeilen im Ordner „Analyse“, die Eigenschaften und die
//! Rückgängig-Texte. Echte Maus- und Tastenereignisse mit der ganzen App bei 1920 × 1080 (Muster
//! `curvature_map_dialog.rs`); die Wahl in der Ansicht mit Fenster und Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow, Folder};
use planora_app::commands;
use planora_app::curvature_map_dialog::{self, CurvatureMapDialog};
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::Action;
use planora_app::min_radius_cache;
use planora_app::min_radius_dialog::{self, MinRadiusDialog};
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::zebra;
use planora_app::zebra_dialog;
use planora_drawing::{BodyKey, Paper, Projection, Sheet};
use planora_feature::{CurvatureDef, MinRadiusDef, ZebraDef};
use planora_i18n::DisplayUnit;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;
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

    /// Wie [`Frame::at`], aber der oberste Treffer (zwei Felder mit gleichem Wert).
    fn top(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("{text:?} not visible: {:?}", self.all()))
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn min_radius_name(id: u32) -> String {
    planora_i18n::tr!("analysis-min-radius-name", n = id)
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

    fn dialog(&self) -> Option<MinRadiusDialog> {
        self.app.ws().active_tab().min_radius_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut MinRadiusDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .min_radius_dialog
            .as_mut()
            .expect("minimum radius window open")
    }

    /// Prüfen → Minimalradius … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-min-radius"));
        self.settle(2)
    }

    /// Legt über das Menü eine Minimalradius-Analyse der Körper `bodies` an (OK); gibt die
    /// Kennung.
    fn make(&mut self, bodies: &[usize]) -> u32 {
        let before: Vec<u32> = self.analyses().iter().map(|a| a.id).collect();
        self.open_via_menu(bodies);
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
            .expect("minimum radius analysis created")
    }
}

impl App {
    /// Fügt einen Zylinder mit Radius `r` (Höhe 10) hinzu; gibt seinen Index.
    fn cylinder(&mut self, r: f64) -> usize {
        self.state().create_cylinder(r, 10.0).unwrap();
        self.app.ws_mut().active_tab_mut().observe_history(false);
        self.settle(3);
        self.st().bodies.len() - 1
    }

    /// Klickt in das Zahlenfeld bei `at`, ersetzt den Inhalt durch `text` und bestätigt mit
    /// Enter.
    fn type_into(&mut self, at: Pos2, text: &str) {
        self.click(at);
        self.frame(vec![key(
            egui::Key::A,
            Modifiers::COMMAND | Modifiers::CTRL,
        )]);
        self.frame(vec![Event::Text(text.to_string())]);
        self.frame(vec![key(egui::Key::Enter, Modifiers::NONE)]);
        self.settle(3);
    }

    /// Zahl der roten Linienpunkte (scharfe Kanten) der Szene, nachdem der Kantenauftrag fertig
    /// ist.
    fn red_points(&mut self) -> usize {
        self.settle(2);
        planora_app::sharp_edges::settle(self.state());
        self.settle(2);
        self.st()
            .scene
            .line_vertices
            .iter()
            .filter(|v| v.color == planora_render::analysis::SHARP_EDGE_COLOR)
            .count()
    }
}

fn key(key: egui::Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn mm() -> DisplayUnit {
    DisplayUnit::Millimeter
}

#[test]
fn menu_opens_window_with_defaults() {
    let mut a = App::cubes("planora-minradius-menue", 2);
    // Der Auftrag wartet, damit „wird berechnet …“ sicher zu sehen ist.
    a.state().min_radius_cache.delay = std::time::Duration::from_secs(3);
    let f = a.open_via_menu(&[0, 1]);
    assert!(f.has(&tr("min-radius-title")), "{:?}", f.all());
    for i in 0..2 {
        let name = a.st().bodies[i].name.clone();
        assert!(f.has(&name), "{name:?} in {:?}", f.all());
    }
    for key in [
        "analysis-bodies",
        "min-radius-tool",
        "min-radius-min",
        "analysis-opacity",
        "min-radius-sharp",
        "min-radius-smallest",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    // Zahl und Einheit zeichnet egui getrennt.
    assert!(f.has("25") && f.has("1") && f.has(" mm"), "{:?}", f.all());
    assert!(f.has("100") && f.has(" %"), "{:?}", f.all());
    assert!(f.has(&tr("min-radius-computing")), "{:?}", f.all());
    let d = a.dialog().expect("window open");
    assert_eq!(d.def.bodies, vec![key_of(a.st(), 0), key_of(a.st(), 1)]);
    assert_eq!(d.def.tool_radius_mm, 25.0);
    assert_eq!(d.def.min_radius_mm, 1.0);
    assert_eq!(d.def.opacity_pct, 100);
    assert!(!d.def.sharp_edges);
    assert_eq!(d.editing, None);
    assert!(a.analyses().is_empty(), "nothing created yet");
    // Fertig gerechnet: Würfel sind eben.
    min_radius_cache::settle(a.state());
    let f = a.settle(2);
    assert!(!f.has(&tr("min-radius-computing")), "{:?}", f.all());
    assert!(f.has("–"), "{:?}", f.all());
}

#[test]
fn smallest_radius_text() {
    let mut a = App::cubes("planora-minradius-wert", 1);
    let cyl = a.cylinder(5.0);
    let f = a.open_via_menu(&[0]);
    assert!(!f.has(&tr("curvature-vertex-fallback")), "{:?}", f.all());
    min_radius_cache::settle(a.state());
    let f = a.settle(2);
    assert!(f.has("–"), "cube is flat: {:?}", f.all());
    a.click_text(&tr("common-cancel"));
    // Zylinder r 5: der CPU-Wert, auch ohne exakte Krümmung auf der Grafikkarte.
    a.app.ws_mut().analysis_exact = false;
    a.open_via_menu(&[cyl]);
    min_radius_cache::settle(a.state());
    let f = a.settle(2);
    let want = planora_i18n::fmt_len(5.0);
    assert!(f.has(&want), "{want:?} in {:?}", f.all());
    assert!(f.has(&tr("curvature-vertex-fallback")), "{:?}", f.all());
}

#[test]
fn min_not_above_tool() {
    let mut d = MinRadiusDialog::new(Vec::new());
    d.set_min_radius(30.0, mm());
    assert_eq!(d.def.min_radius_mm, 25.0, "clamped to the tool radius");
    d.set_min_radius(1.0, mm());
    d.set_tool_radius(0.5, mm());
    assert_eq!((d.def.tool_radius_mm, d.def.min_radius_mm), (0.5, 0.5));
    // Größerer Werkzeugradius lässt den Minimalradius.
    d.set_tool_radius(25.0, mm());
    assert_eq!((d.def.tool_radius_mm, d.def.min_radius_mm), (25.0, 0.5));
    for bad in [0.0, -1.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        d.set_tool_radius(bad, mm());
        d.set_min_radius(bad, DisplayUnit::Zoll);
        assert_eq!(
            (d.def.tool_radius_mm, d.def.min_radius_mm),
            (25.0, 0.5),
            "{bad}"
        );
    }
    d.set_tool_radius(2e6, mm());
    assert_eq!(d.def.tool_radius_mm, 1e6);
    d.set_min_radius(1e-9, mm());
    assert_eq!(d.def.min_radius_mm, 1e-6);
    assert!(d.def.is_valid());
    for (n, want) in [(-1, 0), (101, 100), (0, 0), (100, 100), (40, 40)] {
        d.set_opacity(n);
        assert_eq!(d.def.opacity_pct, want, "opacity {n}");
    }
    d.set_sharp_edges(true);
    assert!(d.def.sharp_edges);
}

/// Review Focus 5: Radien stehen in der Dokumenteinheit im Feld und werden so gelesen.
#[test]
fn radii_show_and_parse_in_document_unit() {
    use planora_i18n::with_unit;
    let zoll = DisplayUnit::Zoll;
    assert!((min_radius_dialog::length_in_unit(25.0, zoll) - 25.0 / 25.4).abs() < 1e-12);
    assert!((min_radius_dialog::length_in_unit(1.0, zoll) - 1.0 / 25.4).abs() < 1e-12);
    assert!((min_radius_dialog::length_from_unit(1.0, zoll) - 25.4).abs() < 1e-12);
    let mut a = App::cubes("planora-minradius-einheit", 1);
    let cyl = a.cylinder(5.0);
    with_unit(zoll, || {
        let f = a.open_via_menu(&[cyl]);
        // 25 mm = 0,984252 in, 1 mm = 0,03937 in (sechs Nachkommastellen).
        assert!(f.has("0,984252") && f.has("0,03937"), "{:?}", f.all());
        assert!(f.has(" in"), "{:?}", f.all());
        a.dialog_mut().set_tool_radius(1.0, zoll);
        let d = a.dialog().unwrap();
        assert!((d.def.tool_radius_mm - 25.4).abs() < 1e-12);
        assert_eq!(d.def.min_radius_mm, 1.0);
        min_radius_cache::settle(a.state());
        let f = a.settle(2);
        let want = planora_i18n::fmt_len(5.0);
        assert!(want.ends_with(" in"), "{want}");
        assert!(f.has(&want), "{want:?} in {:?}", f.all());
        assert!(f.has("1") && f.has(" in"), "{:?}", f.all());
        a.click_text(&tr("common-cancel"));
    });
    let f = a.open_via_menu(&[cyl]);
    assert!(f.has("25") && f.has(" mm"), "{:?}", f.all());
}

/// Bestätigen ohne Änderung in Zoll: Das Feld zeigt nur sechs Nachkommastellen; Enter darf den
/// gespeicherten Wert nicht auf die gerundete Anzeige setzen (1 mm → 0,999998 mm).
#[test]
fn enter_without_change_in_inches_keeps_the_radii() {
    use planora_i18n::with_unit;
    let mut a = App::cubes("planora-minradius-zoll-enter", 1);
    with_unit(DisplayUnit::Zoll, || {
        let f = a.open_via_menu(&[0]);
        let (tool, min) = (f.at("0,984252"), f.at("0,03937"));
        for at in [tool, min] {
            a.click(at);
            a.frame(vec![key(egui::Key::Enter, Modifiers::NONE)]);
            a.settle(3);
        }
        let d = a.dialog().unwrap();
        assert_eq!(
            d.def.tool_radius_mm.to_bits(),
            25.0f64.to_bits(),
            "{}",
            d.def.tool_radius_mm
        );
        assert_eq!(
            d.def.min_radius_mm.to_bits(),
            1.0f64.to_bits(),
            "{}",
            d.def.min_radius_mm
        );
        // Eine echte Änderung gilt weiter.
        let f = a.settle(2);
        a.type_into(f.at("0,03937"), "0,05");
        assert!((a.dialog().unwrap().def.min_radius_mm - 1.27).abs() < 1e-12);
        a.click_text(&tr("common-cancel"));
    });
}

/// Eingabe über die Tastatur: Feld anklicken, Wert tippen, Enter.
#[test]
fn typing_into_the_radius_fields() {
    let mut a = App::cubes("planora-minradius-tippen", 1);
    let f = a.open_via_menu(&[0]);
    let tool = f.at("25");
    a.type_into(tool, "30");
    assert_eq!(a.dialog().unwrap().def.tool_radius_mm, 30.0);
    // Ein Minimalradius über dem Werkzeugradius wird auf ihn begrenzt.
    let f = a.settle(2);
    let min = f.at("1");
    a.type_into(min, "40");
    let d = a.dialog().unwrap();
    assert_eq!((d.def.tool_radius_mm, d.def.min_radius_mm), (30.0, 30.0));
    // Keine Zahl und 0 lassen das Feld.
    let f = a.settle(2);
    let tool = f.top("30");
    a.type_into(tool, "abc");
    assert_eq!(a.dialog().unwrap().def.tool_radius_mm, 30.0);
    let f = a.settle(2);
    let tool = f.top("30");
    a.type_into(tool, "0");
    let d = a.dialog().unwrap();
    assert_eq!((d.def.tool_radius_mm, d.def.min_radius_mm), (30.0, 30.0));
    // Kleinerer Werkzeugradius nimmt den Minimalradius mit.
    let f = a.settle(2);
    let tool = f.top("30");
    a.type_into(tool, "12,5");
    let d = a.dialog().unwrap();
    assert_eq!((d.def.tool_radius_mm, d.def.min_radius_mm), (12.5, 12.5));
}

#[test]
fn ok_creates_entry_with_one_undo_step() {
    let mut a = App::cubes("planora-minradius-ok", 2);
    assert!(!a.has_folder());
    let steps = a.steps();
    let id = a.make(&[0, 1]);
    assert!(a.dialog().is_none(), "window closed");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, min_radius_name(id));
    assert_eq!(
        list[0].min_radius(),
        Some(&MinRadiusDef::new(vec![
            key_of(a.st(), 0),
            key_of(a.st(), 1)
        ]))
    );
    assert!(a.has_folder());
    let _ = a.row(&min_radius_name(id));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Minimalradius-Analyse anlegen")
    );
    assert_eq!(a.undo_label(), Some(tr("undo-min-radius-add")));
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
    let mut a = App::cubes("planora-minradius-abbruch", 2);
    a.settle(3);
    let (marker, edits, steps) = (
        a.st().document.marker(),
        a.st().document.edit_count(),
        a.steps(),
    );
    let (label, dirty) = (a.undo_label(), a.app.ws().active_tab().is_dirty());
    let check = |a: &mut App| {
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
        assert!(a.st().min_radius_preview.is_none());
        assert!(a.st().min_radius_pick.is_none());
        assert!(draw(a.st()).is_none());
        assert!(a.analyses().is_empty());
        assert_eq!(a.red_points(), 0, "no red edges left");
    };
    a.open_via_menu(&[0]);
    a.dialog_mut().set_sharp_edges(true);
    a.settle(2);
    assert!(draw(a.st()).is_some(), "preview while open");
    assert_eq!(a.red_points(), 24, "sharp edges of the preview");
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    check(&mut a);
    a.open_via_menu(&[0, 1]);
    a.dialog_mut().set_sharp_edges(true);
    assert!(a.red_points() > 0);
    assert!(a.st().min_radius_preview.is_some());
    a.frame(vec![escape()]);
    a.settle(3);
    check(&mut a);
}

#[test]
fn preview_params_follow_inputs() {
    let mut a = App::cubes("planora-minradius-vorschau", 1);
    a.open_via_menu(&[0]);
    let d = draw(a.st()).expect("preview");
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode, [4.0, 1.0, 1.0 / 25.0, 1.0]);
    a.dialog_mut().set_tool_radius(20.0, mm());
    a.dialog_mut().set_min_radius(2.0, mm());
    a.dialog_mut().set_opacity(50);
    a.settle(2);
    let d = draw(a.st()).expect("preview");
    assert_eq!(d.params[0].mode, [4.0, 1.0 / 2.0, 1.0 / 20.0, 0.5]);
    assert_eq!(d.data.bodies, vec![0]);
}

#[test]
fn mesh_hint_for_mesh_bodies() {
    use planora_exchange::ExchangeMesh;
    let mut a = App::cubes("planora-minradius-netz", 1);
    let f = a.open_via_menu(&[0]);
    assert!(!f.has(&tr("curvature-mesh-bodies")), "{:?}", f.all());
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
    a.state()
        .import_mesh("Netz", std::sync::Arc::new(mesh), 10.0)
        .unwrap();
    a.settle(3);
    let mesh_index = a.st().bodies.len() - 1;
    assert!(a.st().is_mesh(mesh_index));
    a.click_text(&tr("common-cancel"));
    let f = a.open_via_menu(&[mesh_index]);
    assert!(f.has(&tr("curvature-mesh-bodies")), "{:?}", f.all());
    // Netzkörper zählen als eben.
    min_radius_cache::settle(a.state());
    assert!(a.settle(2).has("–"));
}

#[test]
fn clicking_bodies_in_the_browser_and_remove_toggle_them() {
    let mut a = App::cubes("planora-minradius-browser", 2);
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
    let mut a = App::cubes("planora-minradius-leer", 2);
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
    let mut a = App::cubes("planora-minradius-bearbeiten", 2);
    a.open_via_menu(&[0, 1]);
    a.dialog_mut().set_tool_radius(10.0, mm());
    a.dialog_mut().set_min_radius(3.0, mm());
    a.dialog_mut().set_sharp_edges(true);
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    let id = a.analyses()[0].id;
    let saved = a.analyses()[0].min_radius().unwrap().clone();
    assert_eq!((saved.tool_radius_mm, saved.min_radius_mm), (10.0, 3.0));
    assert!(saved.sharp_edges);
    // Rechtsklick → Bearbeiten: die gespeicherten Werte.
    let row = a.row(&min_radius_name(id));
    a.menu(row, &tr("tree-edit"));
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.def, saved);
    // Die Vorschau zeigt die neuen Werte statt der alten.
    a.dialog_mut().set_min_radius(5.0, mm());
    a.settle(2);
    let draw_now = draw(a.st()).unwrap();
    let mins: Vec<f32> = draw_now.params.iter().map(|p| p.mode[1]).collect();
    assert_eq!(mins, vec![1.0 / 5.0], "only the new values");
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "same analysis");
    assert_eq!(a.analyses()[0].min_radius().unwrap().min_radius_mm, 5.0);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Minimalradius-Analyse bearbeiten")
    );
    assert_eq!(a.undo_label(), Some(tr("undo-min-radius-edit")));
    // Doppelklick auf die Zeile bearbeitet ebenfalls.
    let row = a.row(&min_radius_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert_eq!(a.analyses()[0].min_radius().unwrap().min_radius_mm, 5.0);
}

#[test]
fn rename_delete_and_eye_from_browser() {
    let mut a = App::cubes("planora-minradius-browser-zeile", 2);
    let first = a.make(&[0]);
    let second = a.make(&[1]);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1], "both visible at once");
    // Auge der ersten: die zweite bleibt sichtbar.
    let steps = a.steps();
    let eye = a.eye(&min_radius_name(first));
    a.click(eye);
    assert!(!a.analyses()[0].visible);
    assert!(a.analyses()[1].visible);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![1]);
    // Umbenennen.
    let row = a.row(&min_radius_name(second));
    a.menu(row, &tr("tree-rename"));
    assert!(a.st().analysis_rename_draft.is_some(), "rename window");
    a.state().analysis_rename_draft = Some((second, "Fräser".into()));
    let steps = a.steps();
    a.click_text(&tr("tree-apply"));
    assert_eq!(a.analyses()[1].name, "Fräser");
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-rename")));
    // Löschen.
    let row = a.row("Fräser");
    let steps = a.steps();
    a.menu(row, &tr("tree-delete"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-delete")));
    assert!(draw(a.st()).is_none(), "the remaining one is hidden");
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert_eq!(a.analyses()[1].name, "Fräser");
}

#[test]
fn row_warns_when_no_body_is_left() {
    let mut a = App::cubes("planora-minradius-warnung", 2);
    let id = a.make(&[0]);
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::MinRadius),
        (false, tr("tree-min-radius-hint"))
    );
    a.state().delete_body(0).unwrap();
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "entry stays");
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::MinRadius),
        (true, tr("analysis-no-bodies"))
    );
    assert!(draw(a.st()).is_none());
    // Doppelklick öffnet das Fenster ohne Absturz.
    let row = a.row(&min_radius_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    let f = a.settle(2);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
    assert!(f.has("–"), "no bodies: {:?}", f.all());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
}

/// Die bearbeitete Analyse verschwindet, während ihr Fenster offen ist: Das Fenster bleibt mit
/// seinen Eingaben offen, bearbeitet nichts mehr (OK legt neu an) und zeigt eine Hinweiszeile.
#[test]
fn edited_analysis_gone_keeps_the_window() {
    let mut a = App::cubes("planora-minradius-weg-rueckgaengig", 2);
    let id = a.make(&[0]);
    min_radius_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    a.dialog_mut().set_opacity(7);
    a.settle(1);
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let f = a.settle(2);
    assert!(a.analyses().is_empty());
    let d = a.dialog().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.opacity_pct, 7, "inputs kept");
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    assert_eq!(a.st().message, None, "no status message");
    assert_eq!(
        a.st().min_radius_preview.as_ref().map(|p| p.editing),
        Some(None),
        "preview stays, as a new analysis"
    );
    assert!(draw(a.st()).is_some(), "the preview still draws");

    let mut a = App::cubes("planora-minradius-weg-geloescht", 2);
    let id = a.make(&[0, 1]);
    min_radius_dialog::open_edit(a.app.ws_mut(), id);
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

#[test]
fn deleting_a_body_while_the_window_is_open() {
    let mut a = App::cubes("planora-minradius-loeschen-offen", 2);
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

/// TP 10 Paket 3 Task 10 (Z-10f-1): Ein gescheiterter Auftrag (Panik im Thread, Test-Schalter
/// `fail`) zeigt im Fenster und in der Zeile der Eigenschaften „Erneut versuchen“; ein Klick
/// startet genau einen neuen Auftrag, ohne neuen Stand der Körper.
#[test]
fn failed_job_offers_retry_and_retry_starts_a_job() {
    use planora_i18n::fmt_len;
    let mut a = App::cubes("planora-minradius-erneut", 1);
    let cyl = a.cylinder(5.0);
    a.state().min_radius_cache.fail = true;
    a.open_via_menu(&[cyl]);
    min_radius_cache::settle(a.state());
    let f = a.settle(2);
    assert!(f.has(&tr("min-radius-failed")), "{:?}", f.all());
    assert!(f.has(&tr("analysis-retry")), "{:?}", f.all());
    // Ohne Klick kein Neustart je Bild.
    let started = a.st().min_radius_cache.started;
    a.settle(3);
    assert_eq!(a.st().min_radius_cache.started, started);

    // Fenster: Klick startet genau einen Auftrag, der diesmal klappt.
    a.state().min_radius_cache.fail = false;
    let revision = a.st().bodies_revision;
    a.click_text(&tr("analysis-retry"));
    assert_eq!(a.st().min_radius_cache.started, started + 1);
    assert_eq!(a.st().bodies_revision, revision, "no new body state");
    min_radius_cache::settle(a.state());
    let f = a.settle(2);
    assert!(f.has(&fmt_len(5.0)), "{:?}", f.all());
    assert!(!f.has(&tr("analysis-retry")), "{:?}", f.all());
    assert_eq!(a.st().min_radius_cache.started, started + 1);

    // Zeile in den Eigenschaften: Analyse anlegen, ihr Auftrag scheitert nach einer Änderung.
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    let id = a.analyses()[0].id;
    a.state().min_radius_cache.fail = true;
    let cyl2 = a.cylinder(4.0);
    assert_ne!(cyl2, cyl);
    min_radius_cache::settle(a.state());
    a.click(a.row(&min_radius_name(id)));
    assert_eq!(a.st().selected_analysis_id(), Some(id));
    let f = a.settle(3);
    assert!(f.has(&tr("min-radius-failed")), "{:?}", f.all());
    assert!(f.has(&tr("analysis-retry")), "{:?}", f.all());
    let started = a.st().min_radius_cache.started;
    a.state().min_radius_cache.fail = false;
    a.click_text(&tr("analysis-retry"));
    assert_eq!(a.st().min_radius_cache.started, started + 1);
    min_radius_cache::settle(a.state());
    let f = a.settle(3);
    assert!(f.has(&fmt_len(5.0)), "{:?}", f.all());
    assert!(!f.has(&tr("analysis-retry")), "{:?}", f.all());
}

#[test]
fn properties_show_smallest_radius() {
    use planora_i18n::{fmt_len, with_unit};
    let mut a = App::cubes("planora-minradius-eigenschaften", 1);
    let cyl = a.cylinder(5.0);
    let id = a.make(&[cyl]);
    min_radius_cache::settle(a.state());
    a.click(a.row(&min_radius_name(id)));
    assert_eq!(a.st().selected_analysis_id(), Some(id));
    let f = a.settle(3);
    for key in [
        "min-radius-tool",
        "min-radius-min",
        "analysis-opacity",
        "min-radius-sharp",
        "min-radius-smallest",
        "props-no",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    for text in [fmt_len(25.0), fmt_len(1.0), "100 %".into(), fmt_len(5.0)] {
        assert!(f.has(&text), "{text:?} in {:?}", f.all());
    }
    assert!(!f.has(&tr("props-analysis-coords")), "{:?}", f.all());
    assert!(!f.has(&tr("curvature-kind")), "{:?}", f.all());
    // In Zoll.
    let f = with_unit(DisplayUnit::Zoll, || a.settle(3));
    let want = with_unit(DisplayUnit::Zoll, || fmt_len(5.0));
    assert!(f.has(&want), "{want:?} in {:?}", f.all());
    // Ausgeblendet: der Wert steht weiter da.
    let eye = a.eye(&min_radius_name(id));
    a.click(eye);
    assert!(!a.analyses()[0].visible);
    min_radius_cache::settle(a.state());
    a.click(a.row(&min_radius_name(id)));
    let f = a.settle(3);
    assert!(f.has(&fmt_len(5.0)), "hidden: {:?}", f.all());
}

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = planora_app::keymap::Keymap::defaults();
    assert!(planora_app::keymap::shortcut_hint(&km, Action::MinimumRadius).is_empty());
    assert_eq!(Action::MinimumRadius.id(), "pruefen.minimalradius");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"min_radius"));
}

/// Gesperrt-Zustand des Eintrags „Minimalradius …“ im Menü „Prüfen“ (über AccessKit).
fn menu_entry_disabled(ws: &mut Workspace) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let label = tr("menu-inspect-min-radius");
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
    found.expect("minimum radius menu entry")
}

#[test]
fn disabled_in_drawing_and_old_versions() {
    let mut a = App::cubes("planora-minradius-gesperrt", 1);
    assert!(!menu_entry_disabled(a.app.ws_mut()));
    a.app.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::MinimumRadius);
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
    commands::run_action(a.app.ws_mut(), Action::MinimumRadius);
    assert!(a.dialog().is_none());
}

#[test]
fn other_inspect_windows_close_the_min_radius_window() {
    let mut a = App::cubes("planora-minradius-andere", 2);
    for other in [
        Action::CenterOfMass,
        Action::SectionAnalysis,
        Action::Interference,
        Action::ZebraAnalysis,
        Action::CurvatureMap,
    ] {
        a.open_via_menu(&[0]);
        assert!(a.st().min_radius_preview.is_some());
        commands::run_action(a.app.ws_mut(), other);
        a.settle(3);
        assert!(
            a.dialog().is_none(),
            "{other:?} closes the minimum radius window"
        );
        assert!(
            a.st().min_radius_preview.is_none(),
            "{other:?}: preview gone"
        );
        assert!(
            a.st().min_radius_pick.is_none(),
            "{other:?}: pick mode gone"
        );
        // Umgekehrt: der Minimalradius schließt das andere Fenster.
        commands::run_action(a.app.ws_mut(), Action::MinimumRadius);
        a.settle(3);
        let tab = a.app.ws().active_tab();
        assert!(tab.min_radius_dialog.is_some(), "opens after {other:?}");
        assert!(tab.com_dialog.is_none());
        assert!(tab.section_dialog.is_none());
        assert!(tab.interference_dialog.is_none());
        assert!(tab.zebra_dialog.is_none());
        assert!(tab.curvature_map_dialog.is_none());
        assert!(tab.state.com_pick.is_none() && tab.state.interference_pick.is_none());
        assert!(tab.state.zebra_pick.is_none() && tab.state.zebra_preview.is_none());
        assert!(tab.state.curvature_pick.is_none() && tab.state.curvature_preview.is_none());
        min_radius_dialog::close(a.app.ws_mut().active_tab_mut());
        zebra_dialog::close(a.app.ws_mut().active_tab_mut());
        curvature_map_dialog::close(a.app.ws_mut().active_tab_mut());
        a.settle(2);
    }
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
            min_radius_dialog::show_in_ws(ui.ctx(), ws);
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
            .min_radius_dialog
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
    let mut r = Rig::new("planora-minradius-ansicht");
    r.state().set_body_selection(vec![]);
    r.state().set_selection(None);
    commands::run_action(&mut r.ws, Action::MinimumRadius);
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
    assert_eq!(list[0].min_radius().unwrap().bodies, vec![k1]);
    assert!(r.ws.active_tab().min_radius_dialog.is_none());
    assert!(r.state().min_radius_pick.is_none(), "pick mode ended");
}

/// Alle fünf Arten nebeneinander: Hinweis, Bearbeiten (Doppelklick) und Eigenschaften folgen
/// der Art.
#[test]
fn each_kind_keeps_its_own_row_edit_and_undo_text() {
    use planora_feature::planes::PlaneBase;
    use planora_feature::{SectionDef, StandardPlane};
    let mut a = App::cubes("planora-minradius-arten", 2);
    let k0 = key_of(a.st(), 0);
    let com = a.state().document.add_center_of_mass(vec![k0]);
    let section = a
        .state()
        .document
        .add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let zebra = a.state().document.add_zebra(ZebraDef::new(vec![k0]));
    let curvature = a
        .state()
        .document
        .add_curvature(CurvatureDef::new(vec![k0]));
    let min = a
        .state()
        .document
        .add_min_radius(MinRadiusDef::new(vec![k0]));
    assert!(com != 0 && section != 0 && zebra != 0 && curvature != 0 && min != 0);
    a.settle(3);
    let kinds: Vec<AnalysisRow> = a.analyses().iter().map(AnalysisRow::of).collect();
    assert_eq!(
        kinds,
        [
            AnalysisRow::CenterOfMass,
            AnalysisRow::Section,
            AnalysisRow::Zebra,
            AnalysisRow::Curvature,
            AnalysisRow::MinRadius,
        ]
    );
    let hint = |a: &App, id, kind| browser::analysis_row_hint(a.st(), id, kind);
    assert_eq!(
        hint(&a, zebra, AnalysisRow::Zebra),
        (false, tr("tree-zebra-hint"))
    );
    assert_eq!(
        hint(&a, curvature, AnalysisRow::Curvature),
        (false, tr("tree-curvature-hint"))
    );
    assert_eq!(
        hint(&a, min, AnalysisRow::MinRadius),
        (false, tr("tree-min-radius-hint"))
    );
    // Doppelklick öffnet das Fenster der jeweiligen Art.
    let names: Vec<String> = a.analyses().iter().map(|x| x.name.clone()).collect();
    a.double_click(a.row(&names[4]));
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(min)));
    assert!(a.app.ws().active_tab().curvature_map_dialog.is_none());
    a.double_click(a.row(&names[3]));
    let editing: Option<CurvatureMapDialog> = a.app.ws().active_tab().curvature_map_dialog.clone();
    assert_eq!(
        editing.map(|d| d.editing),
        Some(Some(curvature)),
        "curvature edits"
    );
    assert!(a.dialog().is_none(), "the minimum radius window closed");
    assert!(a.st().min_radius_preview.is_none());
    a.click_text(&tr("common-cancel"));
    a.double_click(a.row(&names[2]));
    assert!(
        a.app.ws().active_tab().zebra_dialog.is_some(),
        "zebra edits"
    );
    a.click_text(&tr("common-cancel"));
    a.double_click(a.row(&names[4]));
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(min)));
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    // Eigenschaften der gewählten Minimalradius-Analyse: ihre Eingaben, keine fremden Felder.
    a.click(a.row(&names[4]));
    assert_eq!(a.st().selected_analysis_id(), Some(min));
    let f = a.settle(3);
    assert!(f.has(&tr("min-radius-smallest")), "{:?}", f.all());
    assert!(!f.has(&tr("curvature-kind")) && !f.has(&tr("zebra-direction")));
    assert!(!f.has(&tr("props-analysis-coords")));
}
