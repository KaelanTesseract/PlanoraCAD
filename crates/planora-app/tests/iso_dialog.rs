//! Isokurven Task 8: Befehl „Isokurvenanalyse“ (Prüfen → Isokurvenanalyse …), sein Fenster mit
//! Körper-/Flächenliste, Typ, Anzahl und Krümmungskämmen, die Wahl in Ansicht (Klick: Fläche,
//! Doppelklick: Körper) und Browser, die Vorschau, Rückgängig und das Bearbeiten über die Zeile.
//! Echte Maus- und Tastenereignisse mit der ganzen App bei 1920 × 1080 (Muster
//! `min_radius_dialog.rs`); die Wahl in der Ansicht mit Fenster und Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow};
use planora_app::commands;
use planora_app::drawing_state::WorkArea;
use planora_app::iso_dialog::{self, IsoClick, IsoDialog};
use planora_app::keymap::{Action, Binding, KeyChord, Keymap, SetResult};
use planora_app::shape_targets::visible_iso;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::zebra::Owner;
use planora_drawing::{BodyKey, Paper, Projection, Sheet};
use planora_feature::{FaceRef, IsoUv, IsocurveDef, SurfaceTarget};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;
use planora_sketch::comb::CombSettings;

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

    /// Mitte des untersten Treffers.
    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("{text:?} not visible: {:?}", self.all()))
    }

    /// Mitte des obersten Treffers.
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

fn iso_name(id: u32) -> String {
    planora_i18n::tr!("analysis-isocurve-name", n = id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// `n` Würfel 10, der zweite bei x = 25 (Mittelpunkte (5, 5, 5) und (30, 5, 5)).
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

/// Verweis auf die `n`-te Fläche des Körpers `i`.
fn face_target(s: &AppState, i: usize, n: usize) -> SurfaceTarget {
    let face = s.bodies[i].solid.faces.iter().nth(n).unwrap().0;
    let r = FaceRef::from_face(&s.bodies[i].solid, face, &s.kernel.tolerance).unwrap();
    SurfaceTarget::Face(r)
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

fn mesh() -> planora_exchange::ExchangeMesh {
    planora_exchange::ExchangeMesh {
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

    fn row(&self, name: &str) -> Pos2 {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("row {name:?} missing"))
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

    fn dialog(&self) -> Option<IsoDialog> {
        self.app.ws().active_tab().iso_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut IsoDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .iso_dialog
            .as_mut()
            .expect("isocurve window open")
    }

    fn targets(&self) -> Vec<SurfaceTarget> {
        self.dialog().expect("window open").def.targets
    }

    /// Prüfen → Isokurvenanalyse … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-isocurves"));
        self.settle(2)
    }

    /// Legt über das Menü eine Analyse der Körper `bodies` an (OK); gibt die Kennung.
    fn make(&mut self, bodies: &[usize]) -> u32 {
        let before: Vec<u32> = self.analyses().iter().map(|a| a.id).collect();
        self.open_via_menu(bodies);
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
            .expect("isocurve analysis created")
    }

    /// Fügt einen Kegel hinzu; gibt seinen Index.
    fn cone(&mut self) -> usize {
        self.state().create_cone(5.0, 10.0).unwrap();
        self.app.ws_mut().active_tab_mut().observe_history(false);
        self.settle(3);
        self.st().bodies.len() - 1
    }

    /// Fügt einen Netzkörper hinzu; gibt seinen Index.
    fn mesh_body(&mut self) -> usize {
        self.state()
            .import_mesh("Netz", std::sync::Arc::new(mesh()), 10.0)
            .unwrap();
        self.settle(3);
        let i = self.st().bodies.len() - 1;
        assert!(self.st().is_mesh(i));
        i
    }
}

// ---------------------------------------------------------------------------------------------
// Fenster
// ---------------------------------------------------------------------------------------------

#[test]
fn menu_and_action_open_window() {
    let mut a = App::cubes("planora-iso-menue", 2);
    let f = a.open_via_menu(&[0]);
    assert!(f.has(&tr("iso-title")), "{:?}", f.all());
    let d = a.dialog().expect("window open");
    assert_eq!(d.def.targets, vec![SurfaceTarget::Body(key_of(a.st(), 0))]);
    assert_eq!(d.editing, None);
    assert!(a.st().iso_pick.is_some(), "pick mode on");
    let preview = a.st().iso_preview.clone().expect("preview");
    assert_eq!(preview.def, d.def);
    assert_eq!(preview.editing, None);
    // Ein offenes Fenster bleibt, wie es ist.
    a.dialog_mut().set_count(9);
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    assert_eq!(a.dialog().unwrap().def.count, 9);
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert!(a.st().iso_pick.is_none() && a.st().iso_preview.is_none());
    // Auch die Aktion öffnet es, ohne Vorauswahl leer.
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    a.settle(2);
    assert_eq!(a.dialog().unwrap().def.targets, vec![]);
}

/// Das Fenster schließt die anderen Prüffenster und umgekehrt; die Vorschau der Krümmungskämme
/// bleibt nicht daneben stehen (beide teilen sich einen Platz im Zeichenspeicher).
#[test]
fn opening_closes_other_windows_and_previews() {
    let mut a = App::cubes("planora-iso-andere", 2);
    for other in [
        Action::CenterOfMass,
        Action::SectionAnalysis,
        Action::Interference,
        Action::ZebraAnalysis,
        Action::CurvatureMap,
        Action::MinimumRadius,
        Action::CurvatureCombAnalysis,
        Action::DraftAnalysis,
        Action::AccessibilityAnalysis,
    ] {
        a.open_via_menu(&[0]);
        assert!(a.dialog().is_some());
        commands::run_action(a.app.ws_mut(), other);
        a.settle(3);
        assert!(a.dialog().is_none(), "{other:?} closes the isocurve window");
        assert!(a.st().iso_preview.is_none() && a.st().iso_pick.is_none());
        // Umgekehrt: die Isokurven schließen das andere Fenster.
        commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
        a.settle(3);
        let tab = a.app.ws().active_tab();
        assert!(tab.iso_dialog.is_some(), "opens after {other:?}");
        assert!(tab.com_dialog.is_none() && tab.section_dialog.is_none());
        assert!(tab.interference_dialog.is_none() && tab.zebra_dialog.is_none());
        assert!(tab.curvature_map_dialog.is_none() && tab.min_radius_dialog.is_none());
        assert!(tab.draft_dialog.is_none() && tab.access_dialog.is_none());
        assert!(tab.comb_dialog.is_none());
        iso_dialog::close(a.app.ws_mut().active_tab_mut());
        a.settle(2);
    }
    // Die Vorschau des Krümmungskamm-Fensters weicht beim Öffnen (ein Platz im Zeichenspeicher)
    // und umgekehrt.
    commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
    a.settle(2);
    assert!(a.st().comb_preview.is_some() && a.st().iso_preview.is_none());
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    a.settle(2);
    assert!(a.st().comb_preview.is_none(), "one preview at a time");
    assert!(a.st().iso_preview.is_some());
    commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
    a.settle(2);
    assert!(a.st().iso_preview.is_none(), "one preview at a time");
    assert!(a.st().comb_preview.is_some());
}

#[test]
fn defaults_shown() {
    let mut a = App::cubes("planora-iso-vorgaben", 2);
    let f = a.open_via_menu(&[0]);
    for t in [
        "iso-targets",
        "iso-type",
        "iso-uv",
        "iso-u",
        "iso-v",
        "iso-curves",
        "iso-combs",
        "analysis-ok",
        "common-cancel",
    ] {
        assert!(f.has(&tr(t)), "{t} in {:?}", f.all());
    }
    assert!(f.has(&a.st().bodies[0].name), "{:?}", f.all());
    assert!(f.has("5"), "count 5: {:?}", f.all());
    let d = a.dialog().unwrap();
    assert_eq!((d.def.uv, d.def.count, d.def.comb), (IsoUv::Both, 5, None));
    // Dichte und Maßstab erst mit dem Schalter.
    assert!(!f.has(&tr("sketch-comb-density")) && !f.has(&tr("sketch-comb-scale")));
    let f = a.click_text(&tr("iso-combs"));
    assert!(f.has(&tr("sketch-comb-density")), "{:?}", f.all());
    assert!(f.has(&tr("sketch-comb-scale")));
    // Kamm-Vorgaben nach Fusion (F7): Dichte 50; Maßstab bleibt 1 (eigene Festlegung).
    assert!(f.has("50") && f.has("1.00"), "{:?}", f.all());
    let d = a.dialog().unwrap();
    assert_eq!(
        d.def.comb,
        Some(CombSettings {
            density: 50,
            scale: 1.0
        })
    );
    assert_eq!(d.comb_form, planora_feature::ANALYSIS_COMB_DEFAULT);
}

#[test]
fn edit_keeps_loaded_values() {
    // Geladene Werte bleiben, wie sie sind (keine neuen Vorgaben, kein stilles Klemmen); ohne
    // Kamm stehen für das Einschalten die Vorgaben bereit.
    let mut def = IsocurveDef::new(vec![]);
    def.count = 3;
    def.comb = Some(CombSettings {
        density: 7,
        scale: 0.005,
    });
    let d = IsoDialog::edit(4, def.clone());
    assert_eq!(d.def, def);
    assert_eq!(d.comb_form, def.comb.unwrap());
    def.comb = None;
    let d = IsoDialog::edit(4, def);
    assert_eq!(d.comb_form, planora_feature::ANALYSIS_COMB_DEFAULT);
}

#[test]
fn type_buttons_set_the_direction() {
    let mut a = App::cubes("planora-iso-typ", 1);
    a.open_via_menu(&[0]);
    a.click_text(&tr("iso-u"));
    assert_eq!(a.dialog().unwrap().def.uv, IsoUv::U);
    a.click_text(&tr("iso-v"));
    assert_eq!(a.dialog().unwrap().def.uv, IsoUv::V);
    a.click_text(&tr("iso-uv"));
    assert_eq!(a.dialog().unwrap().def.uv, IsoUv::Both);
}

#[test]
fn count_clamped_1_to_20() {
    let mut a = App::cubes("planora-iso-anzahl", 1);
    a.open_via_menu(&[0]);
    for (input, want) in [
        (0, 1),
        (-4, 1),
        (1, 1),
        (7, 7),
        (20, 20),
        (21, 20),
        (500, 20),
    ] {
        a.dialog_mut().set_count(input);
        assert_eq!(a.dialog().unwrap().def.count, want, "input {input}");
    }
    // Tippen im Feld: über 20 gilt 20, unter 1 gilt 1.
    a.dialog_mut().set_count(5);
    let at = a.settle(2).top("5");
    a.type_into(at, "35");
    assert_eq!(a.dialog().unwrap().def.count, 20);
    let at = a.settle(2).top("20");
    a.type_into(at, "0");
    assert_eq!(a.dialog().unwrap().def.count, 1);
    let at = a.settle(2).top("1");
    a.type_into(at, "12");
    assert_eq!(a.dialog().unwrap().def.count, 12);
}

#[test]
fn density_and_scale_clamped() {
    let mut a = App::cubes("planora-iso-kamm-werte", 1);
    a.open_via_menu(&[0]);
    a.dialog_mut().set_comb_on(true);
    for (input, want) in [(0, 2), (1, 2), (2, 2), (30, 30), (100, 100), (101, 100)] {
        a.dialog_mut().set_density(input);
        let d = a.dialog().unwrap();
        assert_eq!(d.comb_form.density, want, "input {input}");
        assert_eq!(d.def.comb.unwrap().density, want, "def follows");
    }
    for (input, want) in [(0.0, 0.0), (-3.0, 0.0), (2.5, 2.5), (1e9, 100.0)] {
        a.dialog_mut().set_scale(input);
        let d = a.dialog().unwrap();
        assert_eq!(d.comb_form.scale, want, "input {input}");
        assert_eq!(d.def.comb.unwrap().scale, want, "def follows");
    }
    // Keine Zahl lässt den Wert.
    a.dialog_mut().set_scale(f64::NAN);
    assert_eq!(a.dialog().unwrap().comb_form.scale, 100.0);
    // Im Fenster: Dichte tippen.
    a.dialog_mut().set_scale(1.0);
    a.dialog_mut().set_density(20);
    let at = a.settle(2).top("20");
    a.type_into(at, "400");
    assert_eq!(a.dialog().unwrap().def.comb.unwrap().density, 100);
}

#[test]
fn comb_toggle_keeps_values() {
    let mut a = App::cubes("planora-iso-kamm-schalter", 1);
    a.open_via_menu(&[0]);
    a.dialog_mut().set_comb_on(true);
    a.dialog_mut().set_density(33);
    a.dialog_mut().set_scale(2.5);
    a.settle(2);
    let on = CombSettings {
        density: 33,
        scale: 2.5,
    };
    assert_eq!(a.dialog().unwrap().def.comb, Some(on));
    // Aus: kein Kamm in den Eingaben, Dichte und Maßstab bleiben im Fenster.
    let f = a.click_text(&tr("iso-combs"));
    let d = a.dialog().unwrap();
    assert_eq!(d.def.comb, None);
    assert_eq!(d.comb_form, on);
    assert!(!f.has(&tr("sketch-comb-density")), "{:?}", f.all());
    assert_eq!(a.st().iso_preview.as_ref().unwrap().def.comb, None);
    // Wieder an: dieselben Werte.
    let f = a.click_text(&tr("iso-combs"));
    assert_eq!(a.dialog().unwrap().def.comb, Some(on));
    assert!(f.has("33"), "{:?}", f.all());
    assert_eq!(a.st().iso_preview.as_ref().unwrap().def.comb, Some(on));
    // Gespeichert wird, was beim Bestätigen gilt.
    a.click_text(&tr("analysis-ok"));
    let def = a.analyses()[0].isocurve().unwrap().clone();
    assert_eq!(def.comb, Some(on));
}

// ---------------------------------------------------------------------------------------------
// Ziele
// ---------------------------------------------------------------------------------------------

#[test]
fn body_replaces_its_faces_and_face_of_selected_body_ignored() {
    let a = App::cubes("planora-iso-ersetzen", 2);
    let s = a.st();
    let (f00, f01, f10) = (
        face_target(s, 0, 0),
        face_target(s, 0, 1),
        face_target(s, 1, 0),
    );
    let (b0, b1) = (
        SurfaceTarget::Body(key_of(s, 0)),
        SurfaceTarget::Body(key_of(s, 1)),
    );
    let mut def = IsocurveDef::new(vec![]);
    for t in [f00.clone(), f10.clone(), f01.clone(), f00.clone()] {
        iso_dialog::add_target(a.st(), &mut def, t).unwrap();
    }
    assert_eq!(
        def.targets,
        vec![f00.clone(), f10.clone(), f01.clone()],
        "no duplicate"
    );
    // Der ganze Körper ersetzt seine Flächen; die des anderen Körpers bleiben.
    iso_dialog::add_target(a.st(), &mut def, b0.clone()).unwrap();
    assert_eq!(def.targets, vec![f10.clone(), b0.clone()]);
    // Eine Fläche des ganz gewählten Körpers kommt nicht dazu.
    iso_dialog::add_target(a.st(), &mut def, f01.clone()).unwrap();
    assert_eq!(def.targets, vec![f10.clone(), b0.clone()]);
    // Ein zweiter Körper ersetzt wieder nur seine Flächen; ein Körper zweimal steht einmal da.
    iso_dialog::add_target(a.st(), &mut def, b1.clone()).unwrap();
    iso_dialog::add_target(a.st(), &mut def, b1.clone()).unwrap();
    assert_eq!(def.targets, vec![b0, b1]);
}

#[test]
fn too_many_faces_rejected() {
    let a = App::cubes("planora-iso-zuviele", 1);
    let s = a.st();
    let mut def = IsocurveDef::new(vec![]);
    let f = face_target(s, 0, 0);
    def.targets = vec![f; planora_feature::MAX_ANALYSIS_FACES];
    let other = face_target(s, 0, 1);
    let before = def.targets.clone();
    assert_eq!(
        iso_dialog::add_target(s, &mut def, other),
        Err(tr("iso-too-many-faces"))
    );
    assert_eq!(def.targets, before, "nothing added");
    assert_eq!(tr("iso-too-many-faces"), "Höchstens 1000 Flächen");
    // Ein ganzer Körper ist keine Fläche: er geht auch dann.
    iso_dialog::add_target(s, &mut def, SurfaceTarget::Body(key_of(s, 0))).unwrap();
    assert_eq!(def.targets.len(), 1, "the body replaced its faces");
}

#[test]
fn browser_body_click_adds_body() {
    let mut a = App::cubes("planora-iso-browser", 2);
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    assert_eq!(a.targets(), vec![]);
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    let n0 = a.st().bodies[0].name.clone();
    let n1 = a.st().bodies[1].name.clone();
    a.click(a.row(&n0));
    assert_eq!(a.targets(), vec![SurfaceTarget::Body(k0)]);
    a.click(a.row(&n1));
    assert_eq!(
        a.targets(),
        vec![SurfaceTarget::Body(k0), SurfaceTarget::Body(k1)]
    );
    // Nochmals klicken nimmt den Körper wieder heraus.
    a.click(a.row(&n0));
    assert_eq!(a.targets(), vec![SurfaceTarget::Body(k1)]);
    assert!(a.st().selected_body.is_none(), "does not select");
    // Ein Körper ersetzt seine Flächen.
    let face = face_target(a.st(), 0, 2);
    a.dialog_mut().def.targets.push(face);
    a.click(a.row(&n0));
    assert_eq!(
        a.targets(),
        vec![SurfaceTarget::Body(k1), SurfaceTarget::Body(k0)]
    );
}

#[test]
fn mesh_body_rejected_with_status() {
    let mut a = App::cubes("planora-iso-netz", 1);
    let m = a.mesh_body();
    let key = key_of(a.st(), m);
    let mut def = IsocurveDef::new(vec![]);
    assert_eq!(
        iso_dialog::add_target(a.st(), &mut def, SurfaceTarget::Body(key)),
        Err("Nur für Körper mit Flächen".to_string())
    );
    assert!(def.targets.is_empty());
    // Im Fenster: Klick im Browser auf den Netzkörper meldet es in der Statuszeile.
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    a.click(a.row("Netz"));
    assert_eq!(a.targets(), vec![]);
    assert_eq!(a.st().message, Some(tr("iso-mesh-only")));
    // Auch ein Flächenklick auf das Netz wird nicht aufgenommen. Ein Netzkörper hat keine
    // Flächen (Vorbedingung), der Klick trägt darum die Fläche eines anderen Körpers.
    a.state().message = None;
    assert_eq!(
        a.st().bodies[m].solid.faces.iter().count(),
        0,
        "a mesh has no faces"
    );
    let face = a.st().bodies[0]
        .solid
        .faces
        .iter()
        .next()
        .map(|(f, _)| f)
        .expect("the cube has a face");
    a.state()
        .iso_pick
        .as_mut()
        .unwrap()
        .clicked
        .push(IsoClick::Face { body: m, face });
    a.settle(2);
    assert_eq!(a.targets(), vec![]);
    assert_eq!(a.st().message, Some(tr("iso-mesh-only")));
    // Eine Vorauswahl mit Netzkörper nimmt ihn nicht auf.
    a.click_text(&tr("common-cancel"));
    a.open_via_menu(&[0, m]);
    assert_eq!(a.targets(), vec![SurfaceTarget::Body(key_of(a.st(), 0))]);
}

#[test]
fn list_shows_face_of_body_and_remove_works() {
    let mut a = App::cubes("planora-iso-liste", 1);
    let cone = a.cone();
    let name = a.st().bodies[cone].name.clone();
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    let face = face_target(a.st(), cone, 0);
    let body = SurfaceTarget::Body(key_of(a.st(), cone));
    let cube_name = a.st().bodies[0].name.clone();
    // Eine Fläche des Kegels und eine des Würfels.
    let cube_face = face_target(a.st(), 0, 0);
    a.dialog_mut().def.targets = vec![face, cube_face];
    let f = a.settle(3);
    let face_of = |n: &str| planora_i18n::tr!("iso-face-of", body = n);
    assert!(f.has(&face_of(&name)), "{:?}", f.all());
    assert!(f.has(&face_of(&cube_name)), "{:?}", f.all());
    assert_eq!(face_of("Kegel 1"), "Fläche von Kegel 1");
    // Der ganze Körper steht mit seinem Namen da.
    a.dialog_mut().def.targets.push(body);
    let f = a.settle(3);
    assert!(f.has(&name), "{:?}", f.all());
    assert!(!f.has(&tr("iso-pick-targets")), "list is not empty");
    // „Entfernen“ nimmt den jeweiligen Eintrag heraus.
    assert_eq!(a.targets().len(), 3);
    let f = a.settle(2);
    let remove = f
        .seen
        .iter()
        .filter(|s| s.text == tr("analysis-remove"))
        .min_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
        .unwrap()
        .rect
        .center();
    a.click(remove);
    assert_eq!(a.targets().len(), 2);
    let f = a.settle(2);
    assert!(!f.has(&face_of(&name)), "first entry gone: {:?}", f.all());
    // Wieder leer: der Hinweis.
    for _ in 0..2 {
        a.click_text(&tr("analysis-remove"));
    }
    assert_eq!(a.targets(), vec![]);
    assert!(a.settle(2).has(&tr("iso-pick-targets")));
    assert_eq!(
        tr("iso-pick-targets"),
        "Fläche anklicken; Doppelklick oder Klick im Browser wählt den ganzen Körper."
    );
}

#[test]
fn ok_disabled_without_target() {
    let mut a = App::cubes("planora-iso-leer", 2);
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.open_via_menu(&[]);
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "OK without target does nothing");
    assert!(a.dialog().is_some(), "window stays open");
}

// ---------------------------------------------------------------------------------------------
// Vorschau, Rückgängig, Bearbeiten
// ---------------------------------------------------------------------------------------------

#[test]
fn preview_follows_inputs_and_cancel_leaves_nothing() {
    let mut a = App::cubes("planora-iso-vorschau", 2);
    let steps = a.steps();
    a.open_via_menu(&[0]);
    a.dialog_mut().set_count(8);
    a.dialog_mut().set_uv(IsoUv::U);
    a.settle(2);
    let p = a.st().iso_preview.clone().expect("preview");
    assert_eq!((p.def.count, p.def.uv), (8, IsoUv::U));
    let shown: Vec<_> = visible_iso(a.st())
        .into_iter()
        .map(|(o, d)| (o, d.clone()))
        .collect();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, Owner::Preview);
    assert_eq!(shown[0].1, p.def, "the preview draws the inputs");
    // Eine zweite Eingabe ändert die Vorschau im nächsten Bild.
    a.dialog_mut().set_count(3);
    a.settle(2);
    assert_eq!(a.st().iso_preview.as_ref().unwrap().def.count, 3);
    // Abbrechen: keine Analyse, kein Schritt, keine Vorschau.
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    assert!(a.analyses().is_empty());
    assert_eq!(a.steps(), steps, "no undo step");
    assert!(a.st().iso_preview.is_none() && a.st().iso_pick.is_none());
    assert!(visible_iso(a.st()).is_empty(), "nothing drawn");
    // Auch Esc und ✕ lassen nichts zurück.
    a.open_via_menu(&[0]);
    a.frame(vec![key(egui::Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(a.dialog().is_none() && a.analyses().is_empty());
    assert_eq!(a.steps(), steps);
}

#[test]
fn ok_is_one_undo_step() {
    let mut a = App::cubes("planora-iso-ok", 2);
    let steps = a.steps();
    a.open_via_menu(&[0, 1]);
    a.dialog_mut().set_count(4);
    a.dialog_mut().set_uv(IsoUv::V);
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert!(a.dialog().is_none() && a.st().iso_pick.is_none() && a.st().iso_preview.is_none());
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    let def = list[0].isocurve().expect("isocurve analysis");
    assert_eq!(
        def.targets,
        vec![
            SurfaceTarget::Body(key_of(a.st(), 0)),
            SurfaceTarget::Body(key_of(a.st(), 1))
        ]
    );
    assert_eq!((def.count, def.uv), (4, IsoUv::V));
    assert_eq!(list[0].name, iso_name(list[0].id));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-iso-add")));
    assert_eq!(a.undo_label().as_deref(), Some("Isokurvenanalyse anlegen"));
    // Die Analyse zeichnet nun selbst, ohne die Vorschau.
    assert_eq!(visible_iso(a.st())[0].0, Owner::Analysis(list[0].id));
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    assert!(a.analyses().is_empty(), "one undo removes it");
}

#[test]
fn edit_replaces_in_one_step() {
    let mut a = App::cubes("planora-iso-bearbeiten", 2);
    a.open_via_menu(&[0]);
    a.dialog_mut().set_count(6);
    a.dialog_mut().set_comb_on(true);
    a.dialog_mut().set_density(40);
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    let id = a.analyses()[0].id;
    let saved = a.analyses()[0].isocurve().unwrap().clone();
    // Rechtsklick → Bearbeiten und Doppelklick auf die Zeile: die gespeicherten Werte.
    a.double_click(a.row(&iso_name(id)));
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.def, saved);
    assert_eq!(d.comb_form.density, 40);
    // Die Vorschau zeigt die neuen Werte statt der alten, die Analyse nicht doppelt.
    a.dialog_mut().set_count(2);
    a.settle(2);
    let shown = visible_iso(a.st());
    assert_eq!(shown.len(), 1, "only the edited values");
    assert_eq!((shown[0].0, shown[0].1.count), (Owner::Preview, 2));
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "same analysis");
    assert_eq!(a.analyses()[0].isocurve().unwrap().count, 2);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-iso-edit")));
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Isokurvenanalyse bearbeiten")
    );
    // Abbrechen ändert nichts.
    a.double_click(a.row(&iso_name(id)));
    a.dialog_mut().set_count(11);
    a.click_text(&tr("common-cancel"));
    assert_eq!(a.analyses()[0].isocurve().unwrap().count, 2);
    assert_eq!(a.steps(), steps + 1);
}

/// Die bearbeitete Analyse verschwindet, während ihr Fenster offen ist: Das Fenster bleibt mit
/// seinen Eingaben offen, bearbeitet nichts mehr (OK legt neu an) und zeigt eine Hinweiszeile.
#[test]
fn edited_analysis_gone_keeps_the_window() {
    let mut a = App::cubes("planora-iso-weg-rueckgaengig", 2);
    let id = a.make(&[0]);
    iso_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    a.dialog_mut().set_count(9);
    a.settle(1);
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let f = a.settle(2);
    assert!(a.analyses().is_empty());
    let d = a.dialog().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.count, 9, "inputs kept");
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    assert_eq!(
        tr("analysis-gone-recreate"),
        "Die Analyse wurde rückgängig gemacht. OK legt sie neu an."
    );
    assert_eq!(a.st().message, None, "no status message");
    assert_eq!(
        a.st().iso_preview.as_ref().map(|p| p.editing),
        Some(None),
        "preview stays, as a new analysis"
    );
    assert!(!visible_iso(a.st()).is_empty(), "the preview still draws");

    let mut a = App::cubes("planora-iso-weg-geloescht", 2);
    let id = a.make(&[0, 1]);
    iso_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.state().document.delete_analysis(id);
    let f = a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(None));
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.analyses().len(), 1, "OK creates it again");
    // Ein neues Fenster zeigt keinen Hinweis.
    let f = a.open_via_menu(&[0]);
    assert!(a.dialog().is_some());
    assert!(!f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
}

#[test]
fn row_edit_uses_the_isocurve_window_and_own_glyph() {
    let mut a = App::cubes("planora-iso-zeile", 2);
    let id = a.make(&[0]);
    let hint = browser::analysis_row_hint(a.st(), id, AnalysisRow::Isocurve);
    assert_eq!(hint, (false, tr("tree-iso-hint")));
    // Rechtsklick → Bearbeiten öffnet dasselbe Fenster wie der Doppelklick.
    let at = a.row(&iso_name(id));
    a.frame(vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        a.frame(vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    let f = a.settle(2);
    let item = f.at(&tr("tree-edit"));
    a.click(item);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    assert!(a.app.ws().active_tab().min_radius_dialog.is_none());
}

#[test]
fn deleting_a_body_while_the_window_is_open() {
    let mut a = App::cubes("planora-iso-loeschen-offen", 2);
    a.open_via_menu(&[0, 1]);
    a.state().delete_body(0).unwrap();
    let f = a.settle(3);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
    assert!(a.dialog().is_some(), "window stays open");
}

// ---------------------------------------------------------------------------------------------
// Taste, Menü, Andocken
// ---------------------------------------------------------------------------------------------

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = Keymap::defaults();
    assert!(planora_app::keymap::shortcut_hint(&km, Action::IsocurveAnalysis).is_empty());
    assert_eq!(Action::IsocurveAnalysis.id(), "pruefen.isokurven");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"isocurves"));
}

#[test]
fn shortcut_assignable_in_settings() {
    let mut km = Keymap::defaults();
    let b = Binding::Key(KeyChord {
        key: egui::Key::F9,
        ctrl: false,
        shift: false,
        alt: false,
    });
    assert_eq!(km.set(Action::IsocurveAnalysis, 0, b), SetResult::Ok);
    assert_eq!(km.bindings(Action::IsocurveAnalysis), &[b]);
    // Und die Taste öffnet das Fenster.
    let mut a = App::cubes("planora-iso-taste", 1);
    a.app.ws_mut().keymap.set(Action::IsocurveAnalysis, 0, b);
    a.settle(2);
    a.frame(vec![key(egui::Key::F9, Modifiers::NONE)]);
    a.settle(2);
    assert!(a.dialog().is_some(), "the assigned key opens the window");
}

/// Gesperrt-Zustand des Eintrags „Isokurvenanalyse …“ im Menü „Prüfen“ (über AccessKit).
fn menu_entry_disabled(ws: &mut Workspace) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let label = tr("menu-inspect-isocurves");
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
    found.expect("isocurve menu entry")
}

#[test]
fn menu_entry_follows_minimum_radius_and_is_disabled_in_drawing_and_old_versions() {
    let mut a = App::cubes("planora-iso-gesperrt", 1);
    assert!(!menu_entry_disabled(a.app.ws_mut()));
    a.app.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_entry_disabled(a.app.ws_mut()));
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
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
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    assert!(a.dialog().is_none());
}

#[test]
fn menu_entry_sits_between_minimum_radius_and_accessibility() {
    // Reihenfolge der Einträge im Menü „Prüfen“ nach ihrer Höhe im Bild.
    let mut a = App::cubes("planora-iso-reihenfolge", 1);
    a.click_text(&tr("menu-inspect"));
    let f = a.settle(2);
    let y = |id: &str| f.at(&tr(id)).y;
    assert!(y("menu-inspect-min-radius") < y("menu-inspect-isocurves"));
    assert!(y("menu-inspect-isocurves") < y("menu-inspect-accessibility"));
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Körper/Flächen“)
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
            iso_dialog::show_in_ws(ui.ctx(), ws);
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
        });
        let seen = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn press(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn click(&mut self, at: Pos2) {
        // Abstand zum letzten Klick: sonst gilt es als Doppelklick.
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(at)]);
        self.press(at, true);
        self.press(at, false);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    /// Zwei Klicks kurz nacheinander (die Zeit läuft je Bild 0,05 s).
    fn double_click(&mut self, at: Pos2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(at)]);
        self.press(at, true);
        self.press(at, false);
        self.press(at, true);
        self.press(at, false);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn targets(&self) -> Vec<SurfaceTarget> {
        self.ws
            .active_tab()
            .iso_dialog
            .as_ref()
            .unwrap()
            .def
            .targets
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

    /// Öffnet das Fenster ohne Vorauswahl.
    fn open(&mut self) {
        self.state().set_body_selection(vec![]);
        self.state().set_selection(None);
        commands::run_action(&mut self.ws, Action::IsocurveAnalysis);
        self.frame(vec![]);
        self.frame(vec![]);
        assert_eq!(self.targets(), vec![]);
    }
}

#[test]
fn click_face_adds_face_double_click_adds_body() {
    let mut r = Rig::new("planora-iso-ansicht");
    r.open();
    let top0 = r.screen(DVec3::new(5.0, 5.0, 10.0));
    let top1 = r.screen(DVec3::new(30.0, 5.0, 10.0));
    let (b0, b1) = (key_of(r.state(), 0), key_of(r.state(), 1));
    // Ein Klick wählt die Fläche, nicht den Körper.
    r.click(top0);
    let t = r.targets();
    assert_eq!(t.len(), 1);
    assert!(matches!(t[0], SurfaceTarget::Face(_)), "{t:?}");
    assert!(r.state().selected_body.is_none(), "does not select");
    // Derselbe Klick nochmals nimmt sie wieder heraus.
    r.click(top0);
    assert_eq!(r.targets(), vec![]);
    // Doppelklick auf eine Fläche wählt den ganzen Körper (und keine Einzelfläche).
    r.double_click(top1);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b1)]);
    // Eine Fläche des zweiten Körpers ist damit schon dabei: ein Klick ändert nichts.
    r.click(top1);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b1)]);
    // Fläche des ersten Körpers, dann dessen Körper: die Fläche geht auf im Körper.
    r.click(top0);
    assert_eq!(r.targets().len(), 2);
    r.double_click(top0);
    assert_eq!(
        r.targets(),
        vec![SurfaceTarget::Body(b1), SurfaceTarget::Body(b0)]
    );
    // Der Umriss der gewählten Körper steht in der Ansicht, die Wahl endet mit OK.
    let f = r.frame(vec![]);
    let ok = f.at(&tr("analysis-ok"));
    r.click(ok);
    let list = r.state().document.materials().analyses.clone();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].isocurve().unwrap().targets.len(), 2);
    assert!(r.ws.active_tab().iso_dialog.is_none());
    assert!(r.state().iso_pick.is_none(), "pick mode ended");
}

#[test]
fn face_of_selected_body_ignored_in_view() {
    let mut r = Rig::new("planora-iso-ansicht-ignoriert");
    r.open();
    let top0 = r.screen(DVec3::new(5.0, 5.0, 10.0));
    let b0 = key_of(r.state(), 0);
    r.double_click(top0);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b0)]);
    // Ein einzelner Klick auf eine Fläche des gewählten Körpers ändert nichts, auch nicht die
    // Hervorhebung des Zeigers nach dem Verlassen.
    r.click(top0);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b0)]);
    // Die Hervorhebung unter dem Zeiger gehört dem Wahlmodus und endet mit ihm.
    r.frame(vec![Event::PointerMoved(top0)]);
    assert!(r.state().hover.is_some(), "hover face");
    iso_dialog::close(r.ws.active_tab_mut());
    assert!(r.state().hover.is_none(), "hover cleared with the window");
}

/// Ein Doppelklick auf eine Fläche eines schon ganz gewählten Körpers nimmt ihn nie heraus
/// (nur der Klick im Browser schaltet einen Körper um).
#[test]
fn double_click_on_face_of_selected_body_keeps_it() {
    let mut r = Rig::new("planora-iso-doppelklick-bleibt");
    r.open();
    let top0 = r.screen(DVec3::new(5.0, 5.0, 10.0));
    let b0 = key_of(r.state(), 0);
    r.double_click(top0);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b0)]);
    r.double_click(top0);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b0)], "stays selected");
    r.double_click(top0);
    assert_eq!(r.targets(), vec![SurfaceTarget::Body(b0)]);
    // Der Browser schaltet weiter um.
    let mut d = r.ws.active_tab().iso_dialog.clone().unwrap();
    d.click(r.state(), IsoClick::Body(0)).unwrap();
    assert_eq!(d.def.targets, vec![]);
    d.click(r.state(), IsoClick::BodyOfFace(0)).unwrap();
    d.click(r.state(), IsoClick::BodyOfFace(0)).unwrap();
    assert_eq!(d.def.targets, vec![SurfaceTarget::Body(b0)]);
}

#[test]
fn clicks_on_nothing_and_on_edges_add_nothing() {
    let mut r = Rig::new("planora-iso-nichts");
    r.open();
    r.click(pos2(40.0, 600.0));
    assert_eq!(r.targets(), vec![]);
    assert!(r.state().message.is_none());
}

#[test]
fn clicks_reuse_the_resolved_targets_of_the_list() {
    // Ein Klick löst die Ziele der Liste nicht je Eintrag neu auf: Sie liegen in `iso_pick.spots`,
    // und nach dem Entfernen oder Anhängen eines Ziels kommt nur das Neue dazu.
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let mut targets = Vec::new();
    for body in 0..2 {
        for n in 0..6 {
            targets.push(face_target(&s, body, n));
        }
    }
    let n_targets = targets.len();
    let mut dialog = IsoDialog::new(targets);
    s.iso_pick = Some(iso_dialog::IsoPick::default());
    let before = iso_dialog::face_resolutions();
    iso_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        iso_dialog::face_resolutions() - before,
        n_targets,
        "first pass resolves each target once"
    );
    let face_of =
        |s: &AppState, body: usize, n: usize| s.bodies[body].solid.faces.iter().nth(n).unwrap().0;
    // Klick auf ein Ziel der Liste: nimmt es heraus, mit einer einzigen Auflösung (des Klicks).
    let before = iso_dialog::face_resolutions();
    let face = face_of(&s, 0, 2);
    dialog.click(&s, IsoClick::Face { body: 0, face }).unwrap();
    assert_eq!(dialog.def.targets.len(), n_targets - 1, "toggled off");
    assert_eq!(
        iso_dialog::face_resolutions() - before,
        1,
        "click resolves only its own face"
    );
    // Die Liste ist um ein Ziel kürzer: das Auffrischen kostet nichts.
    let before = iso_dialog::face_resolutions();
    iso_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        iso_dialog::face_resolutions() - before,
        0,
        "removal re-resolves nothing"
    );
    // Klick auf ein Ziel, das nicht in der Liste steht: nimmt es auf, zwei Auflösungen (Klick
    // und Aufnahme), nicht je Listenziel.
    let before = iso_dialog::face_resolutions();
    dialog.click(&s, IsoClick::Face { body: 0, face }).unwrap();
    assert_eq!(dialog.def.targets.len(), n_targets, "toggled on");
    assert!(
        iso_dialog::face_resolutions() - before <= 2,
        "click resolved {} faces for a list of {n_targets}",
        iso_dialog::face_resolutions() - before
    );
    let before = iso_dialog::face_resolutions();
    iso_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        iso_dialog::face_resolutions() - before,
        1,
        "only the appended target is new"
    );
    // Die gemerkten Ziele stimmen mit denen einer frischen Auflösung überein.
    let spots = s.iso_pick.as_ref().unwrap().spots.clone();
    s.iso_pick = Some(iso_dialog::IsoPick::default());
    iso_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(s.iso_pick.as_ref().unwrap().spots, spots);
    assert_eq!(spots.len(), n_targets);
    assert!(spots.iter().all(Option::is_some));
}
