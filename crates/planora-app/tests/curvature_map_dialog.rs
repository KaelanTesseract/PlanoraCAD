//! Krümmung Task 10: Befehl „Krümmungskarte“ (Prüfen → Krümmungskarte …), sein Fenster mit
//! Vorschau, die Zeilen im Ordner „Analyse“, die Eigenschaften und die Rückgängig-Texte. Echte
//! Maus- und Tastenereignisse mit der ganzen App bei 1920 × 1080 (Muster `zebra_dialog.rs`); die
//! Wahl in der Ansicht mit Fenster und Ansicht in einem Bild.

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
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::zebra;
use planora_app::zebra_dialog;
use planora_drawing::{BodyKey, Paper, Projection, Sheet};
use planora_feature::{CurvatureDef, CurvatureKind, CurvatureStyle, ZebraDef};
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
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn curvature_name(id: u32) -> String {
    planora_i18n::tr!("analysis-curvature-name", n = id)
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

    fn dialog(&self) -> Option<CurvatureMapDialog> {
        self.app.ws().active_tab().curvature_map_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut CurvatureMapDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .curvature_map_dialog
            .as_mut()
            .expect("curvature window open")
    }

    /// Prüfen → Krümmungskarte … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-curvature"));
        self.settle(2)
    }

    /// Legt über das Menü eine Krümmungskarte der Körper `bodies` an (OK); gibt die Kennung.
    fn make(&mut self, bodies: &[usize]) -> u32 {
        let before: Vec<u32> = self.analyses().iter().map(|a| a.id).collect();
        self.open_via_menu(bodies);
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
            .expect("curvature map created")
    }
}

/// `mode[0]` der Vorschau (Art der Analyse im Shader): Zebra 0, Gauß 1, Minimum 2, Maximum 3.
fn preview_mode(a: &App) -> Option<f32> {
    draw(a.st()).map(|d| d.params[0].mode[0])
}

#[test]
fn menu_opens_window_with_preselected_bodies_and_defaults() {
    let mut a = App::cubes("planora-kruemmung-menue", 2);
    let f = a.open_via_menu(&[0, 1]);
    assert!(f.has(&tr("curvature-title")), "{:?}", f.all());
    for i in 0..2 {
        let name = a.st().bodies[i].name.clone();
        assert!(f.has(&name), "{name:?} in {:?}", f.all());
    }
    for key in [
        "curvature-kind",
        "curvature-gauss",
        "curvature-principal-min",
        "curvature-principal-max",
        "curvature-style",
        "curvature-smooth",
        "curvature-bands",
        "curvature-scale",
        "analysis-opacity",
        "analysis-high-quality",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    assert!(!f.has(&tr("curvature-upper-limit")) && !f.has(&tr("curvature-lower-limit")));
    assert!(f.has("50"), "{:?}", f.all());
    assert!(f.has("100") && f.has(" %"), "{:?}", f.all());
    let d = a.dialog().expect("window open");
    assert_eq!(d.def.bodies, vec![key_of(a.st(), 0), key_of(a.st(), 1)]);
    assert_eq!(d.def.kind, CurvatureKind::Gauss);
    assert_eq!(d.def.style, CurvatureStyle::Smooth);
    assert_eq!(d.def.scale, 50);
    assert_eq!(d.def.opacity_pct, 100);
    assert!(!d.def.high_quality);
    assert_eq!(d.editing, None);
    assert!(a.analyses().is_empty(), "nothing created yet");
}

#[test]
fn fields_follow_the_kind() {
    let mut a = App::cubes("planora-kruemmung-felder", 2);
    a.open_via_menu(&[0]);
    let shown = |f: &Frame| {
        [
            f.has(&tr("curvature-style")),
            f.has(&tr("curvature-scale")),
            f.has(&tr("curvature-upper-limit")),
            f.has(&tr("curvature-lower-limit")),
        ]
    };
    let f = a.settle(2);
    assert_eq!(shown(&f), [true, true, false, false]);
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMin);
    let f = a.settle(2);
    assert_eq!(shown(&f), [false, false, true, false]);
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMax);
    let f = a.settle(2);
    assert_eq!(shown(&f), [false, false, false, true]);
    // Deckkraft und Qualität gibt es bei jeder Art.
    assert!(f.has(&tr("analysis-opacity")) && f.has(&tr("analysis-high-quality")));
    // Ein Klick auf den Knopf wechselt die Art ebenso.
    a.click_text(&tr("curvature-gauss"));
    assert_eq!(a.dialog().unwrap().def.kind, CurvatureKind::Gauss);
    assert!(a.settle(2).has(&tr("curvature-scale")));
}

/// Review Focus 3: Wechsel der Art behält alle Eingaben und die Vorschau folgt im selben Bild.
#[test]
fn switching_kind_keeps_values_and_updates_preview() {
    let mut a = App::cubes("planora-kruemmung-wechsel", 2);
    a.open_via_menu(&[0]);
    assert_eq!(preview_mode(&a), Some(1.0), "Gauss");
    a.dialog_mut().set_scale(70);
    a.dialog_mut().set_style(CurvatureStyle::Bands);
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMin);
    a.dialog_mut()
        .set_upper_limit(0.2, planora_i18n::DisplayUnit::Millimeter);
    a.settle(2);
    assert_eq!(preview_mode(&a), Some(2.0), "principal minimum");
    assert!((draw(a.st()).unwrap().params[0].mode[2] - 0.2).abs() < 1e-6);
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMax);
    a.settle(2);
    assert_eq!(preview_mode(&a), Some(3.0), "principal maximum");
    a.dialog_mut().set_kind(CurvatureKind::Gauss);
    a.settle(2);
    assert_eq!(preview_mode(&a), Some(1.0), "Gauss again");
    let d = a.dialog().unwrap();
    assert_eq!(d.def.scale, 70);
    assert_eq!(d.def.style, CurvatureStyle::Bands);
    assert_eq!(d.def.upper_limit, 0.2);
    assert_eq!(draw(a.st()).unwrap().params[0].mode[1], 1.0, "bands");
    a.click_text(&tr("analysis-ok"));
    let saved = a.analyses()[0].curvature().unwrap().clone();
    assert_eq!(saved.kind, CurvatureKind::Gauss);
    assert_eq!(saved.style, CurvatureStyle::Bands);
    assert_eq!(saved.scale, 70);
    assert_eq!(saved.upper_limit, 0.2);
    assert_eq!(saved.lower_limit, 0.1);
}

#[test]
fn ok_creates_entry_with_one_undo_step() {
    let mut a = App::cubes("planora-kruemmung-ok", 2);
    assert!(!a.has_folder());
    let steps = a.steps();
    let id = a.make(&[0, 1]);
    assert!(a.dialog().is_none(), "window closed");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, curvature_name(id));
    assert!(list[0].curvature().is_some());
    assert!(a.has_folder());
    let _ = a.row(&curvature_name(id));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Krümmungskarte anlegen"));
    assert_eq!(a.undo_label(), Some(tr("undo-curvature-add")));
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
    let mut a = App::cubes("planora-kruemmung-abbruch", 2);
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
        assert!(a.st().curvature_preview.is_none());
        assert!(a.st().curvature_pick.is_none());
        assert!(draw(a.st()).is_none());
        assert!(a.analyses().is_empty());
    };
    a.open_via_menu(&[0]);
    a.dialog_mut().set_scale(5);
    a.settle(2);
    assert!(draw(a.st()).is_some(), "preview while open");
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    check(&a);
    a.open_via_menu(&[0, 1]);
    assert!(a.st().curvature_preview.is_some());
    a.frame(vec![escape()]);
    a.settle(3);
    check(&a);
}

#[test]
fn input_bounds_are_clamped() {
    use planora_i18n::DisplayUnit::{Millimeter, Zoll};
    let mut d = CurvatureMapDialog::new(Vec::new());
    for (n, want) in [(-1, 0), (101, 100), (0, 0), (100, 100), (40, 40)] {
        d.set_scale(n);
        assert_eq!(d.def.scale, want, "scale {n}");
    }
    for (n, want) in [(-1, 0), (101, 100), (0, 0), (100, 100), (40, 40)] {
        d.set_opacity(n);
        assert_eq!(d.def.opacity_pct, want, "opacity {n}");
    }
    // Grenzen: Werte bis 0 und ungültige Eingaben lassen das Feld, große werden geklemmt.
    d.set_upper_limit(0.3, Millimeter);
    d.set_lower_limit(0.4, Millimeter);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0] {
        d.set_upper_limit(bad, Millimeter);
        d.set_lower_limit(bad, Zoll);
        assert_eq!(d.def.upper_limit, 0.3, "upper {bad}");
        assert_eq!(d.def.lower_limit, 0.4, "lower {bad}");
    }
    d.set_upper_limit(2e6, Millimeter);
    d.set_lower_limit(2e6, Millimeter);
    assert_eq!((d.def.upper_limit, d.def.lower_limit), (1e6, 1e6));
    d.set_upper_limit(1e-9, Millimeter);
    d.set_lower_limit(1e-9, Zoll);
    assert_eq!((d.def.upper_limit, d.def.lower_limit), (1e-6, 1e-6));
    assert!(d.def.is_valid());
    d.set_upper_limit(1e-6, Millimeter);
    assert_eq!(d.def.upper_limit, 1e-6);
}

/// Review Focus 5: Grenzen stehen in der Dokumenteinheit im Feld und werden so gelesen.
#[test]
fn limits_show_and_parse_in_document_unit() {
    use planora_i18n::{DisplayUnit, with_unit};
    assert_eq!(
        curvature_map_dialog::curvature_symbol(DisplayUnit::Millimeter),
        "1/mm"
    );
    assert_eq!(
        curvature_map_dialog::curvature_symbol(DisplayUnit::Zoll),
        "1/in"
    );
    let mut a = App::cubes("planora-kruemmung-einheit", 1);
    with_unit(DisplayUnit::Zoll, || {
        a.open_via_menu(&[0]);
        a.dialog_mut().set_kind(CurvatureKind::PrincipalMin);
        let f = a.settle(2);
        assert!(f.has("2,54") && f.has(" 1/in"), "{:?}", f.all());
        a.dialog_mut().set_upper_limit(5.08, DisplayUnit::Zoll);
        assert!((a.dialog().unwrap().def.upper_limit - 0.2).abs() < 1e-12);
        let f = a.settle(2);
        assert!(f.has("5,08") && f.has(" 1/in"), "{:?}", f.all());
        a.click_text(&tr("common-cancel"));
    });
    a.open_via_menu(&[0]);
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMax);
    let f = a.settle(2);
    assert!(f.has("0,1") && f.has(" 1/mm"), "{:?}", f.all());
}

/// Bestätigen ohne Änderung in Zoll: Die Anzeige rundet auf sechs Nachkommastellen; Enter darf
/// die gespeicherte Grenze nicht auf den gerundeten Wert setzen.
#[test]
fn enter_without_change_in_inches_keeps_the_limits() {
    use planora_i18n::{DisplayUnit, with_unit};
    let mut a = App::cubes("planora-kruemmung-zoll-enter", 1);
    // 0,123456789 1/mm = 3,135802… 1/in, sichtbar „3,135802“.
    let (upper, lower) = (0.123456789, 0.0987654321);
    with_unit(DisplayUnit::Zoll, || {
        a.open_via_menu(&[0]);
        for kind in [CurvatureKind::PrincipalMin, CurvatureKind::PrincipalMax] {
            a.dialog_mut().set_kind(kind);
            a.dialog_mut().def.upper_limit = upper;
            a.dialog_mut().def.lower_limit = lower;
            let f = a.settle(2);
            let shown = if kind == CurvatureKind::PrincipalMin {
                "3,135802"
            } else {
                "2,508642"
            };
            a.click(f.at(shown));
            a.frame(vec![Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            a.settle(3);
            let d = a.dialog().unwrap();
            assert_eq!(
                d.def.upper_limit.to_bits(),
                upper.to_bits(),
                "{}",
                d.def.upper_limit
            );
            assert_eq!(
                d.def.lower_limit.to_bits(),
                lower.to_bits(),
                "{}",
                d.def.lower_limit
            );
        }
        a.click_text(&tr("common-cancel"));
    });
}

#[test]
fn vertex_fallback_hint_only_without_fragment_storage() {
    // TP 10 Paket 3 Task 5: Der Rückfall färbt die Krümmung aus den Netzecken; der Hinweis sagt
    // „vereinfacht“, nicht mehr „nicht unterstützt“.
    let mut a = App::cubes("planora-kruemmung-ohne-gpu", 1);
    a.app.ws_mut().analysis_exact = false;
    let f = a.open_via_menu(&[0]);
    assert!(f.has(&tr("curvature-vertex-fallback")), "{:?}", f.all());
    assert!(!f.has("This graphics card does not support the curvature analysis."));
    assert!(!f.has("Diese Grafikkarte unterstützt die Krümmungsanalyse nicht."));
    a.app.ws_mut().analysis_exact = true;
    let f = a.settle(2);
    assert!(!f.has(&tr("curvature-vertex-fallback")));
    assert!(f.has(&tr("curvature-title")));
}

#[test]
fn mesh_hint_for_mesh_bodies() {
    use planora_exchange::ExchangeMesh;
    let mut a = App::cubes("planora-kruemmung-netz", 1);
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
}

#[test]
fn clicking_bodies_in_the_browser_and_remove_toggle_them() {
    let mut a = App::cubes("planora-kruemmung-browser", 2);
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
    let mut a = App::cubes("planora-kruemmung-leer", 2);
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
    let mut a = App::cubes("planora-kruemmung-bearbeiten", 2);
    a.open_via_menu(&[0, 1]);
    a.dialog_mut().set_scale(30);
    a.dialog_mut().set_style(CurvatureStyle::Bands);
    a.dialog_mut().set_high_quality(true);
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    let id = a.analyses()[0].id;
    let saved = a.analyses()[0].curvature().unwrap().clone();
    assert_eq!(saved.scale, 30);
    // Rechtsklick → Bearbeiten: die gespeicherten Werte.
    let row = a.row(&curvature_name(id));
    a.menu(row, &tr("tree-edit"));
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.def, saved);
    // Die Vorschau zeigt die neuen Werte statt der alten.
    a.dialog_mut().set_kind(CurvatureKind::PrincipalMax);
    a.dialog_mut()
        .set_lower_limit(0.5, planora_i18n::DisplayUnit::Millimeter);
    a.settle(2);
    let draw_now = draw(a.st()).unwrap();
    let modes: Vec<f32> = draw_now.params.iter().map(|p| p.mode[0]).collect();
    assert_eq!(modes, vec![3.0], "only the new values");
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "same analysis");
    let now = a.analyses()[0].curvature().unwrap().clone();
    assert_eq!(now.kind, CurvatureKind::PrincipalMax);
    assert_eq!(now.lower_limit, 0.5);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Krümmungskarte bearbeiten"));
    assert_eq!(a.undo_label(), Some(tr("undo-curvature-edit")));
    // Doppelklick auf die Zeile bearbeitet ebenfalls.
    let row = a.row(&curvature_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert_eq!(
        a.analyses()[0].curvature().unwrap().kind,
        CurvatureKind::PrincipalMax
    );
}

#[test]
fn rename_delete_and_eye_from_browser() {
    let mut a = App::cubes("planora-kruemmung-browser-zeile", 2);
    let first = a.make(&[0]);
    let second = a.make(&[1]);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1], "both visible at once");
    // Auge der ersten: die zweite bleibt sichtbar.
    let steps = a.steps();
    let eye = a.eye(&curvature_name(first));
    a.click(eye);
    assert!(!a.analyses()[0].visible);
    assert!(a.analyses()[1].visible);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![1]);
    // Umbenennen.
    let row = a.row(&curvature_name(second));
    a.menu(row, &tr("tree-rename"));
    assert!(a.st().analysis_rename_draft.is_some(), "rename window");
    a.state().analysis_rename_draft = Some((second, "Verlauf".into()));
    let steps = a.steps();
    a.click_text(&tr("tree-apply"));
    assert_eq!(a.analyses()[1].name, "Verlauf");
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-rename")));
    // Löschen.
    let row = a.row("Verlauf");
    let steps = a.steps();
    a.menu(row, &tr("tree-delete"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-delete")));
    assert!(draw(a.st()).is_none(), "the remaining one is hidden");
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert_eq!(a.analyses()[1].name, "Verlauf");
}

#[test]
fn row_warns_when_no_body_is_left() {
    let mut a = App::cubes("planora-kruemmung-warnung", 2);
    let id = a.make(&[0]);
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::Curvature),
        (false, tr("tree-curvature-hint"))
    );
    a.state().delete_body(0).unwrap();
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "entry stays");
    assert_eq!(
        browser::analysis_row_hint(a.st(), id, AnalysisRow::Curvature),
        (true, tr("analysis-no-bodies"))
    );
    assert!(draw(a.st()).is_none());
    // Doppelklick öffnet das Fenster ohne Absturz.
    let row = a.row(&curvature_name(id));
    a.double_click(row);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    let f = a.settle(2);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
}

/// Die bearbeitete Analyse verschwindet, während ihr Fenster offen ist: Das Fenster bleibt mit
/// seinen Eingaben offen, bearbeitet nichts mehr (OK legt neu an) und zeigt eine Hinweiszeile.
#[test]
fn edited_analysis_gone_keeps_the_window() {
    let mut a = App::cubes("planora-kruemmung-weg-rueckgaengig", 2);
    let id = a.make(&[0]);
    curvature_map_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    a.dialog_mut().set_scale(7);
    a.settle(1);
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let f = a.settle(2);
    assert!(a.analyses().is_empty());
    let d = a.dialog().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.scale, 7, "inputs kept");
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    assert_eq!(a.st().message, None, "no status message");
    assert_eq!(
        a.st().curvature_preview.as_ref().map(|p| p.editing),
        Some(None),
        "preview stays, as a new analysis"
    );
    assert!(draw(a.st()).is_some(), "the preview still draws");

    let mut a = App::cubes("planora-kruemmung-weg-geloescht", 2);
    let id = a.make(&[0, 1]);
    curvature_map_dialog::open_edit(a.app.ws_mut(), id);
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
    let mut a = App::cubes("planora-kruemmung-loeschen-offen", 2);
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
fn properties_show_inputs() {
    use planora_i18n::{DisplayUnit, with_unit};
    let mut a = App::cubes("planora-kruemmung-eigenschaften", 2);
    let id = a.make(&[0]);
    a.click(a.row(&curvature_name(id)));
    assert_eq!(a.st().selected_analysis_id(), Some(id));
    let f = a.settle(3);
    for key in [
        "curvature-kind",
        "curvature-gauss",
        "curvature-style",
        "curvature-smooth",
        "curvature-scale",
        "analysis-opacity",
        "analysis-high-quality",
    ] {
        assert!(f.has(&tr(key)), "{key}: {:?}", f.all());
    }
    assert!(!f.has(&tr("curvature-upper-limit")) && !f.has(&tr("curvature-lower-limit")));
    assert!(!f.has(&tr("props-analysis-coords")), "{:?}", f.all());
    // Hauptkrümmung Minimum: die Höchstgrenze in der Dokumenteinheit.
    let mut def = a.analyses()[0].curvature().unwrap().clone();
    def.kind = CurvatureKind::PrincipalMin;
    a.state().document.edit_curvature(id, def.clone());
    let f = a.settle(3);
    assert!(f.has(&tr("curvature-principal-min")), "{:?}", f.all());
    assert!(f.has(&tr("curvature-upper-limit")) && !f.has(&tr("curvature-scale")));
    assert!(f.has("0,1 1/mm"), "{:?}", f.all());
    let f = with_unit(DisplayUnit::Zoll, || a.settle(3));
    assert!(f.has("2,54 1/in"), "{:?}", f.all());
    def.kind = CurvatureKind::PrincipalMax;
    a.state().document.edit_curvature(id, def);
    let f = a.settle(3);
    assert!(f.has(&tr("curvature-lower-limit")) && !f.has(&tr("curvature-upper-limit")));
}

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = planora_app::keymap::Keymap::defaults();
    assert!(planora_app::keymap::shortcut_hint(&km, Action::CurvatureMap).is_empty());
    assert_eq!(Action::CurvatureMap.id(), "pruefen.kruemmung");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"curvature_map"));
}

/// Gesperrt-Zustand des Eintrags „Krümmungskarte …“ im Menü „Prüfen“ (über AccessKit).
fn menu_entry_disabled(ws: &mut Workspace) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let label = tr("menu-inspect-curvature");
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
    found.expect("curvature menu entry")
}

#[test]
fn disabled_in_drawing_and_old_versions() {
    let mut a = App::cubes("planora-kruemmung-gesperrt", 1);
    assert!(!menu_entry_disabled(a.app.ws_mut()));
    a.app.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::CurvatureMap);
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
    commands::run_action(a.app.ws_mut(), Action::CurvatureMap);
    assert!(a.dialog().is_none());
}

#[test]
fn other_inspect_windows_close_the_curvature_window() {
    let mut a = App::cubes("planora-kruemmung-andere", 2);
    for other in [
        Action::CenterOfMass,
        Action::SectionAnalysis,
        Action::Interference,
        Action::ZebraAnalysis,
        Action::MinimumRadius,
    ] {
        a.open_via_menu(&[0]);
        assert!(a.st().curvature_preview.is_some());
        commands::run_action(a.app.ws_mut(), other);
        a.settle(3);
        assert!(
            a.dialog().is_none(),
            "{other:?} closes the curvature window"
        );
        assert!(
            a.st().curvature_preview.is_none(),
            "{other:?}: preview gone"
        );
        assert!(a.st().curvature_pick.is_none(), "{other:?}: pick mode gone");
        // Umgekehrt: die Krümmungskarte schließt das andere Fenster.
        commands::run_action(a.app.ws_mut(), Action::CurvatureMap);
        a.settle(3);
        let tab = a.app.ws().active_tab();
        assert!(tab.curvature_map_dialog.is_some(), "opens after {other:?}");
        assert!(tab.com_dialog.is_none());
        assert!(tab.section_dialog.is_none());
        assert!(tab.interference_dialog.is_none());
        assert!(tab.zebra_dialog.is_none());
        assert!(tab.state.com_pick.is_none() && tab.state.interference_pick.is_none());
        assert!(tab.state.zebra_pick.is_none() && tab.state.zebra_preview.is_none());
        assert!(tab.min_radius_dialog.is_none());
        assert!(tab.state.min_radius_pick.is_none() && tab.state.min_radius_preview.is_none());
        curvature_map_dialog::close(a.app.ws_mut().active_tab_mut());
        zebra_dialog::close(a.app.ws_mut().active_tab_mut());
        planora_app::min_radius_dialog::close(a.app.ws_mut().active_tab_mut());
        a.settle(2);
    }
}

/// Task 3 ließ die Rückgängig-Texte der neuen Arten ungeprüft: Anlegen, Bearbeiten, Auge und
/// Löschen der Krümmungskarte und der Minimalradius-Analyse.
#[test]
fn undo_labels_of_the_new_analysis_kinds() {
    use planora_feature::MinRadiusDef;
    let mut a = App::cubes("planora-kruemmung-undo-texte", 1);
    let k0 = key_of(a.st(), 0);
    let curv = a
        .state()
        .document
        .add_curvature(CurvatureDef::new(vec![k0]));
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-curvature-add")));
    let mut def = CurvatureDef::new(vec![k0]);
    def.scale = 10;
    a.state().document.edit_curvature(curv, def);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-curvature-edit")));
    a.state().document.set_analysis_visible(curv, false);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    a.state().document.delete_analysis(curv);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-delete")));

    let min = a
        .state()
        .document
        .add_min_radius(MinRadiusDef::new(vec![k0]));
    assert_ne!(min, 0);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-min-radius-add")));
    let mut def = MinRadiusDef::new(vec![k0]);
    def.min_radius_mm = 2.0;
    a.state().document.edit_min_radius(min, def);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-min-radius-edit")));
    a.state().document.set_analysis_visible(min, false);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-visible")));
    a.state().document.delete_analysis(min);
    a.settle(3);
    assert_eq!(a.undo_label(), Some(tr("undo-analysis-delete")));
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
            curvature_map_dialog::show_in_ws(ui.ctx(), ws);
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
            .curvature_map_dialog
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
    let mut r = Rig::new("planora-kruemmung-ansicht");
    r.state().set_body_selection(vec![]);
    r.state().set_selection(None);
    commands::run_action(&mut r.ws, Action::CurvatureMap);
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
    assert_eq!(list[0].curvature().unwrap().bodies, vec![k1]);
    assert!(r.ws.active_tab().curvature_map_dialog.is_none());
    assert!(r.state().curvature_pick.is_none(), "pick mode ended");
}

/// Zebra, Schwerpunkt, Querschnitt und Krümmungskarte nebeneinander: Hinweis, Bearbeiten
/// (Doppelklick) und Eigenschaften folgen der Art.
#[test]
fn each_kind_keeps_its_own_row_edit_and_undo_text() {
    use planora_feature::planes::PlaneBase;
    use planora_feature::{SectionDef, StandardPlane};
    let mut a = App::cubes("planora-kruemmung-arten", 2);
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
    assert!(com != 0 && section != 0 && zebra != 0 && curvature != 0);
    a.settle(3);
    let kinds: Vec<AnalysisRow> = a.analyses().iter().map(AnalysisRow::of).collect();
    assert_eq!(
        kinds,
        [
            AnalysisRow::CenterOfMass,
            AnalysisRow::Section,
            AnalysisRow::Zebra,
            AnalysisRow::Curvature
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
    // Doppelklick öffnet das Fenster der jeweiligen Art.
    let names: Vec<String> = a.analyses().iter().map(|x| x.name.clone()).collect();
    a.double_click(a.row(&names[3]));
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(curvature)));
    assert!(a.app.ws().active_tab().zebra_dialog.is_none());
    a.double_click(a.row(&names[2]));
    assert!(
        a.app.ws().active_tab().zebra_dialog.is_some(),
        "zebra edits"
    );
    assert!(a.dialog().is_none(), "the curvature window closed");
    assert!(a.st().curvature_preview.is_none());
    a.click_text(&tr("common-cancel"));
    a.double_click(a.row(&names[3]));
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(curvature)));
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    // Eigenschaften der gewählten Krümmungskarte: ihre Eingaben, keine Zebra-Felder.
    a.click(a.row(&names[3]));
    assert_eq!(a.st().selected_analysis_id(), Some(curvature));
    let f = a.settle(3);
    assert!(f.has(&tr("curvature-kind")), "{:?}", f.all());
    assert!(!f.has(&tr("zebra-direction")) && !f.has(&tr("props-analysis-coords")));
}
