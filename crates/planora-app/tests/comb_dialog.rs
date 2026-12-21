//! Isokurven Task 9: Befehl „Krümmungskammanalyse“ (Prüfen → Krümmungskammanalyse …), sein
//! Fenster mit Kanten, Dichte und Maßstab, die Wahl der Kanten in der Ansicht (Klick schaltet
//! um), Vorschau, Rückgängig, Bearbeiten über die Browserzeile und ein verlorenes Ziel nach dem
//! Zurückrollen. Echte Maus- und Tastenereignisse mit der ganzen App bei 1920 × 1080 (Muster
//! `iso_dialog.rs`); die Wahl in der Ansicht mit Fenster und Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, AnalysisRow};
use planora_app::comb_dialog::{self, CombDialog};
use planora_app::commands;
use planora_app::keymap::{Action, Keymap};
use planora_app::shape_targets::{visible_comb, visible_iso};
use planora_app::shape_view;
use planora_app::state::{AppState, PickFilter};
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::zebra::Owner;
use planora_feature::{EdgeRef, MAX_ANALYSIS_EDGES, edge_comb_piece};
use planora_kernel::{Edge, Id};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick};
use planora_sketch::comb::CombSettings;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

/// Nur Kanten, wie im Wahlmodus des Fensters.
const EDGES: PickFilter = PickFilter {
    planes: false,
    vertices: false,
    edges: true,
    faces: false,
    sketch_points: false,
    sketch_curves: false,
    axes: false,
    points: false,
    ucs: false,
    ucs_axes: false,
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
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn comb_name(id: u32) -> String {
    planora_i18n::tr!("analysis-comb-name", n = id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Zwei Würfel 10, der zweite bei x = 25.
fn cubes(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    for i in 0..2 {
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

/// Zwei Zylinder (Radius 5 und 2, Höhe 10), je ein eigenes Feature.
fn cylinders(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    for r in [5.0, 2.0] {
        tab.state.create_cylinder(r, 10.0).unwrap();
        tab.observe_history(false);
    }
}

/// Kamera schräg von oben auf die Körper; sie liegen links im Bild, frei vom Fenster.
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

/// Verweis auf die Kante `edge` des Körpers `body`.
fn edge_ref(s: &AppState, body: usize, edge: Id<Edge>) -> EdgeRef {
    EdgeRef::from_edge(&s.bodies[body].solid, edge, &s.kernel.tolerance).expect("edge ref")
}

/// Die `n`-te Kante des Körpers `body`.
fn nth_edge(s: &AppState, body: usize, n: usize) -> Id<Edge> {
    s.bodies[body].solid.edges.iter().nth(n).unwrap().0
}

/// Eine Kreiskante des Körpers `body`.
fn circle_edge(s: &AppState, body: usize) -> Id<Edge> {
    let solid = &s.bodies[body].solid;
    solid
        .edges
        .iter()
        .map(|(e, _)| e)
        .find(|&e| edge_comb_piece(solid, e, 20).is_some_and(|p| p.closed))
        .expect("a circular edge")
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
    fn with(prefix: &str, build: fn(&mut Workspace)) -> App {
        let mut ws = workspace(prefix);
        build(&mut ws);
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

    fn cubes(prefix: &str) -> App {
        App::with(prefix, cubes)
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

    fn dialog(&self) -> Option<CombDialog> {
        self.app.ws().active_tab().comb_dialog.clone()
    }

    fn dialog_mut(&mut self) -> &mut CombDialog {
        self.app
            .ws_mut()
            .active_tab_mut()
            .comb_dialog
            .as_mut()
            .expect("comb window open")
    }

    /// Klickt (über das Fenster) die Kante `edge` des Körpers `body`.
    fn pick(&mut self, body: usize, edge: Id<Edge>) -> Result<(), String> {
        let tab = self.app.ws_mut().active_tab_mut();
        let mut d = tab.comb_dialog.take().expect("comb window open");
        let r = d.click(&tab.state, body, edge);
        tab.comb_dialog = Some(d);
        r
    }

    /// Prüfen → Krümmungskammanalyse … ohne Vorauswahl; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self) -> Frame {
        self.state().set_body_selection(vec![]);
        self.state().set_selection(None);
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-comb"));
        self.settle(2)
    }

    /// Legt über das Menü eine Analyse der Kanten `edges` an (OK); gibt die Kennung.
    fn make(&mut self, edges: &[(usize, Id<Edge>)]) -> u32 {
        self.open_via_menu();
        for &(b, e) in edges {
            self.pick(b, e).unwrap();
        }
        self.click_text(&tr("analysis-ok"));
        self.settle(3);
        self.analyses()
            .iter()
            .rev()
            .find(|a| a.curvature_comb().is_some())
            .map(|a| a.id)
            .expect("comb analysis created")
    }
}

// ---------------------------------------------------------------------------------------------
// Fenster
// ---------------------------------------------------------------------------------------------

#[test]
fn menu_and_action_open_window() {
    let mut a = App::cubes("planora-kamm-menue");
    let f = a.open_via_menu();
    assert!(f.has(&tr("comb-title")), "{:?}", f.all());
    let d = a.dialog().expect("window open");
    assert_eq!(d.def.edges, vec![]);
    assert_eq!(d.editing, None);
    assert!(a.st().comb_pick.is_some(), "pick mode on");
    let preview = a.st().comb_preview.clone().expect("preview");
    assert_eq!((preview.def, preview.editing), (d.def, None));
    // Ein offenes Fenster bleibt, wie es ist.
    a.dialog_mut().set_density(33);
    commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
    assert_eq!(a.dialog().unwrap().def.comb.density, 33);
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert!(a.st().comb_pick.is_none() && a.st().comb_preview.is_none());
    // Auch die Aktion öffnet es; eine gewählte Kante ist vorbelegt.
    let e = nth_edge(a.st(), 0, 0);
    a.state()
        .set_selection(Some(Pick::Edge(planora_render::EdgeRef {
            body: 0,
            edge: e,
        })));
    commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
    a.settle(2);
    assert_eq!(a.dialog().unwrap().def.edges, vec![edge_ref(a.st(), 0, e)]);
}

/// Krümmungskamm- und Isokurvenfenster schließen sich gegenseitig, samt Vorschau (beide teilen
/// sich einen Platz im Zeichenspeicher), in beiden Richtungen.
#[test]
fn comb_and_isocurve_windows_close_each_other() {
    let mut a = App::cubes("planora-kamm-iso");
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    a.settle(2);
    assert!(a.st().iso_preview.is_some());
    commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
    a.settle(2);
    let tab = a.app.ws().active_tab();
    assert!(tab.comb_dialog.is_some() && tab.iso_dialog.is_none());
    assert!(tab.state.iso_preview.is_none() && tab.state.iso_pick.is_none());
    assert!(tab.state.comb_preview.is_some());
    assert!(visible_iso(a.st()).is_empty(), "no isocurve preview left");
    commands::run_action(a.app.ws_mut(), Action::IsocurveAnalysis);
    a.settle(2);
    let tab = a.app.ws().active_tab();
    assert!(tab.iso_dialog.is_some() && tab.comb_dialog.is_none());
    assert!(tab.state.comb_preview.is_none() && tab.state.comb_pick.is_none());
    assert!(tab.state.iso_preview.is_some());
    assert!(visible_comb(a.st()).is_empty(), "no comb preview left");
    // Die übrigen Prüffenster schließen es ebenso.
    for other in [
        Action::CenterOfMass,
        Action::SectionAnalysis,
        Action::Interference,
        Action::ZebraAnalysis,
        Action::CurvatureMap,
        Action::MinimumRadius,
        Action::DraftAnalysis,
        Action::AccessibilityAnalysis,
    ] {
        commands::run_action(a.app.ws_mut(), Action::CurvatureCombAnalysis);
        a.settle(2);
        assert!(a.dialog().is_some(), "opens after {other:?}");
        commands::run_action(a.app.ws_mut(), other);
        a.settle(3);
        assert!(a.dialog().is_none(), "{other:?} closes the comb window");
        assert!(a.st().comb_preview.is_none() && a.st().comb_pick.is_none());
    }
}

#[test]
fn defaults_shown() {
    let mut a = App::cubes("planora-kamm-vorgaben");
    let f = a.open_via_menu();
    for t in [
        "comb-edges",
        "comb-pick-edges",
        "sketch-comb-density",
        "sketch-comb-scale",
        "analysis-ok",
        "common-cancel",
    ] {
        assert!(f.has(&tr(t)), "{t} in {:?}", f.all());
    }
    // Vorgaben wie die Isokurven (Fusion, F7): Dichte 50; Maßstab bleibt 1 (eigene Festlegung).
    assert!(f.has("50") && f.has("1.00"), "{:?}", f.all());
    assert_eq!(
        a.dialog().unwrap().def.comb,
        CombSettings {
            density: 50,
            scale: 1.0
        }
    );
    // Geklemmt: Dichte 2 bis 100, Maßstab 0 bis 100.
    for (input, want) in [(0, 2), (101, 100), (30, 30)] {
        a.dialog_mut().set_density(input);
        assert_eq!(a.dialog().unwrap().def.comb.density, want);
    }
    for (input, want) in [(0.0, 0.0), (-1.0, 0.0), (1e9, 100.0), (2.5, 2.5)] {
        a.dialog_mut().set_scale(input);
        assert_eq!(a.dialog().unwrap().def.comb.scale, want);
    }
    a.dialog_mut().set_scale(f64::NAN);
    assert_eq!(a.dialog().unwrap().def.comb.scale, 2.5);
    // Mit Kanten steht ihre Zahl statt des Hinweises.
    let (e0, e1) = (nth_edge(a.st(), 0, 0), nth_edge(a.st(), 0, 1));
    a.pick(0, e0).unwrap();
    a.pick(0, e1).unwrap();
    let f = a.settle(2);
    assert!(!f.has(&tr("comb-pick-edges")));
    let count = planora_i18n::tr!("comb-edges-count", count = 2);
    assert!(f.has(&count), "{:?}", f.all());
}

#[test]
fn ok_disabled_without_edge() {
    let mut a = App::cubes("planora-kamm-leer");
    a.open_via_menu();
    assert!(!a.dialog().unwrap().can_apply());
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "OK without edge does nothing");
    assert!(a.dialog().is_some(), "window stays open");
}

#[test]
fn edge_limit_1000() {
    let mut a = App::cubes("planora-kamm-grenze");
    a.open_via_menu();
    // 1000 verschiedene Verweise (gleiche Flächen, anderer Hinweispunkt) auf Kanten des ersten
    // Würfels.
    let base = edge_ref(a.st(), 0, nth_edge(a.st(), 0, 0));
    let many: Vec<EdgeRef> = (0..MAX_ANALYSIS_EDGES)
        .map(|i| EdgeRef {
            hint: base.hint + DVec3::new(0.0, 0.0, i as f64 * 1e-3),
            ..base.clone()
        })
        .collect();
    a.dialog_mut().def.edges = many;
    let e = nth_edge(a.st(), 1, 0);
    let err = a.pick(1, e).expect_err("1001st edge rejected");
    assert_eq!(err, tr("comb-too-many-edges"));
    assert_eq!(tr("comb-too-many-edges"), "Höchstens 1000 Kanten");
    assert_eq!(a.dialog().unwrap().def.edges.len(), MAX_ANALYSIS_EDGES);
    // Herausnehmen geht auch an der Grenze, danach passt eine neue Kante.
    a.dialog_mut().def.edges.pop();
    a.pick(1, e).unwrap();
    assert_eq!(a.dialog().unwrap().def.edges.len(), MAX_ANALYSIS_EDGES);
    a.click_text(&tr("analysis-ok"));
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].curvature_comb().unwrap().edges.len(),
        MAX_ANALYSIS_EDGES
    );
}

#[test]
fn mesh_edge_rejected_with_status() {
    let mut a = App::cubes("planora-kamm-netz");
    a.open_via_menu();
    a.state()
        .import_mesh("Netz", std::sync::Arc::new(mesh()), 10.0)
        .unwrap();
    a.settle(2);
    let i = a.st().bodies.len() - 1;
    assert!(a.st().is_mesh(i));
    // Ein Netzkörper hat keine Kanten mit Flächen: abgewiesen, mit Text in der Statuszeile.
    let e = nth_edge(a.st(), 0, 0);
    assert_eq!(a.pick(i, e), Err(tr("iso-mesh-only")));
    assert_eq!(a.dialog().unwrap().def.edges, vec![]);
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
// Vorschau, Rückgängig, Bearbeiten
// ---------------------------------------------------------------------------------------------

#[test]
fn cancel_leaves_nothing() {
    let mut a = App::cubes("planora-kamm-abbrechen");
    let steps = a.steps();
    a.open_via_menu();
    let e = nth_edge(a.st(), 0, 0);
    a.pick(0, e).unwrap();
    a.dialog_mut().set_density(40);
    a.settle(2);
    let p = a.st().comb_preview.clone().expect("preview");
    assert_eq!((p.def.edges.len(), p.def.comb.density), (1, 40));
    let shown = visible_comb(a.st());
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, Owner::Preview);
    a.click_text(&tr("common-cancel"));
    a.settle(2);
    assert!(a.analyses().is_empty());
    assert_eq!(a.steps(), steps, "no undo step");
    assert!(a.st().comb_preview.is_none() && a.st().comb_pick.is_none());
    assert!(visible_comb(a.st()).is_empty(), "nothing drawn");
    // Auch Esc lässt nichts zurück.
    a.open_via_menu();
    a.pick(0, e).unwrap();
    a.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(2);
    assert!(a.dialog().is_none() && a.analyses().is_empty());
    assert_eq!(a.steps(), steps);
}

#[test]
fn ok_is_one_undo_step() {
    let mut a = App::cubes("planora-kamm-ok");
    let steps = a.steps();
    let (e0, e1) = (nth_edge(a.st(), 0, 0), nth_edge(a.st(), 1, 2));
    a.open_via_menu();
    a.pick(0, e0).unwrap();
    a.pick(1, e1).unwrap();
    a.dialog_mut().set_scale(2.5);
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert!(a.dialog().is_none() && a.st().comb_pick.is_none() && a.st().comb_preview.is_none());
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    let def = list[0].curvature_comb().expect("comb analysis");
    assert_eq!(
        def.edges,
        vec![edge_ref(a.st(), 0, e0), edge_ref(a.st(), 1, e1)]
    );
    assert_eq!((def.comb.density, def.comb.scale), (50, 2.5));
    assert_eq!(list[0].name, comb_name(list[0].id));
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-comb-add")));
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Krümmungskammanalyse anlegen")
    );
    assert_eq!(visible_comb(a.st())[0].0, Owner::Analysis(list[0].id));
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    assert!(a.analyses().is_empty(), "one undo removes it");
}

#[test]
fn row_edit_opens_the_comb_window_in_one_step_and_own_glyph() {
    let mut a = App::cubes("planora-kamm-bearbeiten");
    let e = nth_edge(a.st(), 0, 0);
    let id = a.make(&[(0, e)]);
    let hint = browser::analysis_row_hint(a.st(), id, AnalysisRow::CurvatureComb);
    assert_eq!(hint, (false, tr("tree-comb-hint")));
    // Rechtsklick → Bearbeiten.
    let at = a.row(&comb_name(id));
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
    let d = a.dialog().expect("edit window open");
    assert_eq!(d.editing, Some(id));
    assert_eq!(&d.def, a.analyses()[0].curvature_comb().unwrap());
    // Die Vorschau ersetzt die Analyse, sie zeichnet nicht doppelt.
    a.dialog_mut().set_density(30);
    a.settle(2);
    let shown = visible_comb(a.st());
    assert_eq!(shown.len(), 1, "only the edited values");
    assert_eq!((shown[0].0, shown[0].1.comb.density), (Owner::Preview, 30));
    let steps = a.steps();
    a.click_text(&tr("analysis-ok"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1, "same analysis");
    assert_eq!(a.analyses()[0].curvature_comb().unwrap().comb.density, 30);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label(), Some(tr("undo-comb-edit")));
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Krümmungskammanalyse bearbeiten")
    );
}

/// Die bearbeitete Analyse verschwindet, während ihr Fenster offen ist: Das Fenster bleibt,
/// bearbeitet nichts mehr (OK legt neu an) und zeigt eine Hinweiszeile.
#[test]
fn edited_analysis_gone_keeps_the_window() {
    let mut a = App::cubes("planora-kamm-weg");
    let e = nth_edge(a.st(), 0, 0);
    let id = a.make(&[(0, e)]);
    comb_dialog::open_edit(a.app.ws_mut(), id);
    a.settle(2);
    assert_eq!(a.dialog().map(|d| d.editing), Some(Some(id)));
    a.state().document.delete_analysis(id);
    let f = a.settle(2);
    let d = a.dialog().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.edges.len(), 1, "inputs kept");
    assert!(f.has(&tr("analysis-gone-recreate")), "{:?}", f.all());
    assert_eq!(
        tr("analysis-gone-recreate"),
        "Die Analyse wurde rückgängig gemacht. OK legt sie neu an."
    );
    assert_eq!(
        a.st().comb_preview.as_ref().map(|p| p.editing),
        Some(None),
        "preview stays, as a new analysis"
    );
    a.click_text(&tr("analysis-ok"));
    assert_eq!(a.analyses().len(), 1, "OK creates it again");
}

/// Zurückrollen nimmt eine der Kanten weg: Die übrigen zeichnen weiter, die Zeile warnt.
#[test]
fn lost_edge_keeps_others() {
    let mut a = App::with("planora-kamm-zurueckrollen", cylinders);
    let (c0, c1) = (circle_edge(a.st(), 0), circle_edge(a.st(), 1));
    let id = a.make(&[(0, c0), (1, c1)]);
    a.settle(2);
    let drawn = shape_view::drawn(a.st(), Owner::Analysis(id)).expect("drawn");
    assert_eq!(drawn.comb.hulls.len(), 2, "both circles draw a comb");
    assert!(!shape_view::has_warning(a.st(), id));
    let n = a.st().document.features().len();
    // Marke vor das Feature des zweiten Zylinders.
    a.state().document.set_marker(1).unwrap();
    a.state().refresh();
    a.settle(2);
    assert_eq!(a.st().bodies.len(), 1);
    let drawn = shape_view::drawn(a.st(), Owner::Analysis(id)).expect("drawn");
    assert_eq!(drawn.comb.hulls.len(), 1, "the other edge still draws");
    assert!(!drawn.comb.teeth.is_empty());
    assert!(shape_view::has_warning(a.st(), id));
    let (warn, hint) = browser::analysis_row_hint(a.st(), id, AnalysisRow::CurvatureComb);
    assert!(warn);
    assert_eq!(hint, tr("analysis-target-missing"));
    // Wieder vor: beide Kanten, keine Warnung.
    a.state().document.set_marker(n).unwrap();
    a.state().refresh();
    a.settle(2);
    let drawn = shape_view::drawn(a.st(), Owner::Analysis(id)).expect("drawn");
    assert_eq!(drawn.comb.hulls.len(), 2);
    assert!(!shape_view::has_warning(a.st(), id));
}

// ---------------------------------------------------------------------------------------------
// Taste, Menü, Andocken
// ---------------------------------------------------------------------------------------------

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = Keymap::defaults();
    assert!(planora_app::keymap::shortcut_hint(&km, Action::CurvatureCombAnalysis).is_empty());
    assert_eq!(Action::CurvatureCombAnalysis.id(), "pruefen.kruemmungskamm");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"curvature_comb"));
}

#[test]
fn menu_entry_sits_directly_below_isocurves() {
    let mut a = App::cubes("planora-kamm-reihenfolge");
    a.click_text(&tr("menu-inspect"));
    let f = a.settle(2);
    let y = |id: &str| f.at(&tr(id)).y;
    assert!(y("menu-inspect-isocurves") < y("menu-inspect-comb"));
    assert!(y("menu-inspect-comb") < y("menu-inspect-accessibility"));
    assert_eq!(tr("menu-inspect-comb"), "Krümmungskammanalyse …");
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Kanten“)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl Rig {
    fn new(prefix: &str) -> Rig {
        let mut ws = workspace(prefix);
        cubes(&mut ws);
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
            comb_dialog::show_in_ws(ui.ctx(), ws);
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

    fn edges(&self) -> Vec<EdgeRef> {
        self.ws
            .active_tab()
            .comb_dialog
            .as_ref()
            .unwrap()
            .def
            .edges
            .clone()
    }

    /// Bildpunkt einer Kante des Körpers `body`, die die Kantenwahl dort auch trifft.
    fn visible_edge(&self, body: usize) -> (Id<Edge>, Pos2) {
        let s = &self.ws.active_tab().state;
        s.bodies[body]
            .mesh
            .edge_lines
            .iter()
            .find_map(|l| {
                let (a, b) = (l.points.first()?, l.points.last()?);
                let mid = (*a + *b) * 0.5;
                let v = s.camera().project(
                    glam::Vec3::new(mid.x as f32, mid.y as f32, mid.z as f32),
                    VIEW,
                )?;
                let hit = s.pick_with(glam::Vec2::new(v.x, v.y), VIEW, EDGES);
                matches!(hit, Some(Pick::Edge(e)) if e.body == body && e.edge == l.edge)
                    .then_some((l.edge, pos2(v.x, v.y)))
            })
            .expect("a visible edge")
    }

    fn open(&mut self) {
        self.state().set_body_selection(vec![]);
        self.state().set_selection(None);
        commands::run_action(&mut self.ws, Action::CurvatureCombAnalysis);
        self.frame(vec![]);
        self.frame(vec![]);
        assert_eq!(self.edges(), vec![]);
    }
}

#[test]
fn click_edge_toggles() {
    let mut r = Rig::new("planora-kamm-ansicht");
    r.open();
    let (e0, at0) = r.visible_edge(0);
    let (e1, at1) = r.visible_edge(1);
    let (ref0, ref1) = (edge_ref(r.state(), 0, e0), edge_ref(r.state(), 1, e1));
    // Ein Klick nimmt die Kante auf, wählt aber nichts in der normalen Auswahl.
    r.click(at0);
    assert_eq!(r.edges(), vec![ref0.clone()]);
    assert!(r.state().primary_pick().is_none(), "does not select");
    r.click(at1);
    assert_eq!(r.edges(), vec![ref0.clone(), ref1.clone()]);
    // Derselbe Klick nochmals nimmt sie wieder heraus.
    r.click(at0);
    assert_eq!(r.edges(), vec![ref1.clone()]);
    // Ein Klick ins Leere ändert nichts.
    r.click(pos2(40.0, 600.0));
    assert_eq!(r.edges(), vec![ref1]);
    assert!(r.state().message.is_none());
    // Die Kante unter dem Zeiger ist hervorgehoben, bis das Fenster schließt.
    r.frame(vec![Event::PointerMoved(at0)]);
    assert!(
        matches!(r.state().hover, Some(Pick::Edge(e)) if e.edge == e0),
        "hover edge"
    );
    // OK legt die Analyse an und beendet die Wahl.
    let f = r.frame(vec![]);
    let ok = f.at(&tr("analysis-ok"));
    r.click(ok);
    let list = r.state().document.materials().analyses.clone();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].curvature_comb().unwrap().edges.len(), 1);
    assert!(r.ws.active_tab().comb_dialog.is_none());
    assert!(r.state().comb_pick.is_none(), "pick mode ended");
    assert!(r.state().hover.is_none(), "hover cleared with the window");
}

#[test]
fn edges_of_a_def_resolve_for_outlines() {
    // Die Umrisse folgen den gewählten Kanten (aufgelöst je Stand der Körper).
    let mut r = Rig::new("planora-kamm-umriss");
    r.open();
    let (e0, at0) = r.visible_edge(0);
    r.click(at0);
    r.frame(vec![]);
    let spots = r.state().comb_pick.as_ref().unwrap().spots.clone();
    assert_eq!(spots, vec![Some((0, e0))]);
    let view = planora_app::view_panes::PaneView {
        camera: *r.state().camera(),
        rect: SCREEN,
    };
    assert!(!comb_dialog::pick_outlines(r.state(), &view).is_empty());
}

#[test]
fn clicks_reuse_the_resolved_edges_of_the_list() {
    // Ein Klick löst die Kanten der Liste nicht je Eintrag neu auf: Sie liegen in
    // `comb_pick.spots`, nach dem Entfernen oder Anhängen kommt nur das Neue dazu.
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let mut refs = Vec::new();
    let mut ids = Vec::new();
    for body in 0..2 {
        for (e, _) in s.bodies[body].solid.edges.iter() {
            refs.push(EdgeRef::from_edge(&s.bodies[body].solid, e, &s.kernel.tolerance).unwrap());
            ids.push((body, e));
        }
    }
    let n = refs.len();
    let mut dialog = CombDialog::new(refs);
    s.comb_pick = Some(comb_dialog::CombPick::default());
    let before = comb_dialog::edge_resolutions();
    comb_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        comb_dialog::edge_resolutions() - before,
        n,
        "first pass: once each"
    );
    let (body, edge) = ids[3];
    // Klick auf eine Kante der Liste: nimmt sie heraus, ohne eine Kante der Liste aufzulösen.
    let before = comb_dialog::edge_resolutions();
    dialog.click(&s, body, edge).unwrap();
    assert_eq!(dialog.def.edges.len(), n - 1, "toggled off");
    assert_eq!(
        comb_dialog::edge_resolutions() - before,
        0,
        "list edges come from the spots"
    );
    let before = comb_dialog::edge_resolutions();
    comb_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        comb_dialog::edge_resolutions() - before,
        0,
        "removal re-resolves nothing"
    );
    // Wieder hinein: auch das löst nichts je Listenkante auf; das Auffrischen nur die neue.
    let before = comb_dialog::edge_resolutions();
    dialog.click(&s, body, edge).unwrap();
    assert_eq!(dialog.def.edges.len(), n, "toggled on");
    assert_eq!(comb_dialog::edge_resolutions() - before, 0);
    let before = comb_dialog::edge_resolutions();
    comb_dialog::refresh_spots(&mut s, &dialog.def);
    assert_eq!(
        comb_dialog::edge_resolutions() - before,
        1,
        "only the appended edge is new"
    );
    let spots = s.comb_pick.as_ref().unwrap().spots.clone();
    assert_eq!(spots.len(), n);
    assert!(spots.iter().all(Option::is_some));
    assert!(spots.contains(&Some((body, edge))));
}
