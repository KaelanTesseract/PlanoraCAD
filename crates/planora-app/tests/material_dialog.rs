//! Material 10b, Task 4: Fenster „Physisches Material“ (Bearbeiten → Physisches Material),
//! Zuweisen per Ziehen auf Körper in Ansicht und Browser und auf den Dokumentknoten, Suche,
//! eigene Materialien in `config.json`, Einstellung „Standardmaterial“. Echte Maus- und
//! Tastenereignisse mit der ganzen App bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_math::DVec3;
use planora_project::config::{Config, CustomMaterial};
use planora_project::docstore::LockMode;
use planora_project::library::Library;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

struct Seen {
    text: String,
    rect: Rect,
}

fn texts(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &Shape, v: &mut Vec<Seen>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, v)),
            Shape::Text(t) => v.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut v);
    }
    v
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

    /// Mitte des untersten Texts `text`.
    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| {
                let all: Vec<&str> = self.seen.iter().map(|s| s.text.as_str()).collect();
                panic!("„{text}“ nicht sichtbar: {all:?}")
            })
    }

    /// Oberkante des obersten Texts `text`.
    fn top_of(&self, text: &str) -> f32 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .map(|s| s.rect.top())
            .fold(f32::INFINITY, f32::min)
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn temp_config(prefix: &str) -> std::path::PathBuf {
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    cfg.join("config.json")
}

fn workspace_with(prefix: &str, config: Config) -> (Workspace, std::path::PathBuf) {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), config);
    ws.config_path = temp_config(prefix);
    (ws, root)
}

/// Würfel 10 bei x = 0 und x = 25, je ein Rückgängig-Schritt.
fn cubes(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
}

/// Kamera schräg von oben; die Würfel liegen links der Bildmitte, frei von Browser und Fenster.
fn aim(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(110.0, 5.0, 5.0),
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
    fn new(prefix: &str) -> App {
        let (mut ws, _) = workspace_with(prefix, Config::default());
        cubes(&mut ws);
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

    fn ws(&self) -> &Workspace {
        self.app.ws()
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.app.ws().active_tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let fr = Frame { seen: texts(&out) };
        out.drop_without_applying_deltas();
        fr
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    fn button(&mut self, at: Pos2, button: PointerButton) {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle(3);
    }

    fn click(&mut self, at: Pos2) {
        self.button(at, PointerButton::Primary);
    }

    /// Strg-Klick (Mehrfachauswahl von Körpern, R4).
    fn ctrl_click(&mut self, at: Pos2) {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: ctrl,
        };
        self.frame(vec![Event::ModifiersChanged(ctrl), Event::PointerMoved(at)]);
        self.frame(vec![Event::ModifiersChanged(ctrl), ev(true)]);
        self.frame(vec![Event::ModifiersChanged(ctrl), ev(false)]);
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle(3);
    }

    fn click_text(&mut self, text: &str) {
        let at = self.settle(2).at(text);
        self.click(at);
    }

    fn right_click_text(&mut self, text: &str) {
        let at = self.settle(2).at(text);
        self.button(at, PointerButton::Secondary);
    }

    /// Zieht mit gedrückter linker Taste von `from` nach `to`; vor dem Loslassen wird
    /// `before_release` mit dem Zustand aufgerufen (Hervorhebung prüfen).
    fn drag_with(&mut self, from: Pos2, to: Pos2, before_release: impl FnOnce(&AppState)) {
        let ev = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![ev(from, true)]);
        for i in 1..=10 {
            let p = from + (to - from) * (i as f32 / 10.0);
            self.frame(vec![Event::PointerMoved(p)]);
        }
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![Event::PointerMoved(to)]);
        before_release(self.st());
        self.frame(vec![ev(to, false)]);
        self.settle(3);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.drag_with(from, to, |_| {});
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_string())]);
        self.settle(2);
    }

    /// Ersetzt den Inhalt des Felds rechts neben der Beschriftung `label` (Fenster „Material
    /// bearbeiten“: Name, Dichte).
    fn replace_field(&mut self, label: &str, new: &str) {
        let f = self.settle(2);
        let r = f
            .seen
            .iter()
            .filter(|s| s.text == label)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap_or_else(|| panic!("Beschriftung „{label}“ fehlt"))
            .rect;
        self.click(pos2(r.right() + 60.0, r.center().y));
        self.frame(vec![key(Key::A, Modifiers::COMMAND | Modifiers::CTRL)]);
        self.type_text(new);
    }

    fn open(&self) -> bool {
        self.ws().active_tab().material_dialog.is_some()
    }

    fn undo_len(&self) -> usize {
        self.ws().active_tab().history().undo_len()
    }

    fn open_window(&mut self) {
        commands::run_action(self.app.ws_mut(), Action::PhysicalMaterial);
        self.settle(3);
        assert!(self.open(), "Fenster offen");
    }

    /// Klappt die Gruppe `group` der Bibliothek auf.
    fn unfold(&mut self, group: &str) {
        self.click_text(&tr(group));
    }

    /// Ein Bildpunkt auf dem Körper `i` (Treffer über die Auswahl der Ansicht), möglichst nahe
    /// der Mitte seiner Deckfläche.
    fn body_point(&self, i: usize) -> Pos2 {
        let s = self.st();
        let (lo, hi) = s.bodies[i].bounds;
        let c = (lo + hi) * 0.5;
        let p = s
            .camera()
            .project(glam::Vec3::new(c.x as f32, c.y as f32, hi.z as f32), VIEW)
            .expect("im Bild");
        for r in 0..40 {
            for dx in -r..=r {
                for dy in -r..=r {
                    let q = glam::Vec2::new(p.x + dx as f32 * 2.0, p.y + dy as f32 * 2.0);
                    if let Some(planora_app::plane_dialog::PlaneClick::View(pick)) =
                        s.view_click_at(q, VIEW)
                        && body_of(pick) == Some(i)
                    {
                        return pos2(q.x, q.y);
                    }
                }
            }
        }
        panic!("Körper {i} nicht getroffen");
    }

    /// Mitte der Browserzeile `name`.
    fn row(&self, name: &str) -> Pos2 {
        planora_app::browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
    }
}

fn body_of(p: planora_render::Pick) -> Option<usize> {
    use planora_render::{EdgeRef, FaceRef, Pick};
    match p {
        Pick::Face(FaceRef { body, .. }) | Pick::Edge(EdgeRef { body, .. }) => Some(body),
        _ => None,
    }
}

fn pla() -> String {
    tr("material-pla")
}

// ---------------------------------------------------------------------------------------------

#[test]
fn edit_menu_opens_window_and_esc_cross_and_close_close_it() {
    let mut a = App::new("planora-material-menue");
    let steps = a.undo_len();
    a.click_text(&tr("menu-edit"));
    a.click_text(&tr("menu-edit-material"));
    assert!(a.open(), "Bearbeiten → Physisches Material …");
    let f = a.settle(2);
    assert!(f.has(&tr("material-title")));
    assert!(f.has(&tr("material-in-design")));
    assert!(f.has(&tr("material-library")));
    assert!(f.has(&tr("material-group-metals")));
    // Ab Werk kein Material (Spec §6): „In diesem Entwurf“ ist leer, kein stilles Stahl (die
    // Gruppen der Bibliothek sind zugeklappt).
    assert!(
        !f.has(&tr("material-steel")),
        "kein Stahl unter „In diesem Entwurf“"
    );
    assert!(!f.has("7,850 g/cm³"));
    // Esc
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(3);
    assert!(!a.open(), "Esc schließt");
    // ✕
    a.open_window();
    let cross = planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string();
    a.click_text(&cross);
    assert!(!a.open(), "✕ schließt");
    // Schließen
    a.open_window();
    a.click_text(&planora_app::dialog::close_label());
    assert!(!a.open(), "Schließen");
    assert_eq!(a.undo_len(), steps, "kein Rückgängig-Schritt");
}

#[test]
fn window_does_not_end_measure() {
    let mut a = App::new("planora-material-messen");
    commands::run_action(a.app.ws_mut(), Action::Measure);
    a.settle(2);
    a.open_window();
    a.settle(3);
    assert!(
        a.ws().active_tab().measure_dialog.is_some(),
        "Messen bleibt offen"
    );
}

#[test]
fn drag_pla_onto_body() {
    let mut a = App::new("planora-material-ziehen");
    let steps = a.undo_len();
    a.open_window();
    a.unfold("material-group-plastics");
    let f = a.settle(2);
    assert_eq!(f.count(&pla()), 1, "PLA nur in der Bibliothek");
    let from = f.at(&pla());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert_eq!(
            s.material_drop,
            Some(0),
            "Körper unter dem Zeiger hervorgehoben"
        );
        assert!(s.material_drag.is_some());
    });
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 0)).unwrap().id, "pla");
    assert_eq!(s.document.body_material(key_of(s, 1)), None);
    assert!(s.material_drag.is_none() && s.material_drop.is_none());
    assert_eq!(a.undo_len(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some(tr("undo-material-assign").as_str())
    );
    let f = a.settle(2);
    assert_eq!(
        f.count(&pla()),
        2,
        "PLA jetzt auch unter „In diesem Entwurf“"
    );
    assert!(
        f.top_of(&pla()) < f.at(&tr("material-library")).y,
        "über der Bibliothek"
    );
    // Rückgängig nimmt die Zuweisung zurück.
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 0)), None);
}

#[test]
fn drag_onto_preselected_assigns_all() {
    let mut a = App::new("planora-material-auswahl");
    // Beide Körper vorab wählen: Klick auf Körper 0, Strg-Klick auf Körper 1 (R4).
    let p0 = a.body_point(0);
    a.click(p0);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert_eq!(a.st().selected_body, Some(1), "zuletzt geklickt");
    assert_eq!(
        planora_app::material_dialog::selected_bodies(a.st()),
        vec![0, 1]
    );
    let steps = a.undo_len();
    a.open_window();
    a.unfold("material-group-plastics");
    // Auf einen gewählten Körper: die ganze Auswahl, ein Schritt.
    let from = a.settle(2).at(&tr("material-petg"));
    let to = a.body_point(1);
    a.drag_with(from, to, |s| {
        assert!(s.material_drag.is_some(), "zieht");
        assert_eq!(s.material_drop, Some(1), "Ziel hervorgehoben");
    });
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 1)).unwrap().id, "petg");
    assert_eq!(s.document.body_material(key_of(s, 0)).unwrap().id, "petg");
    assert_eq!(a.undo_len(), steps + 1, "ein Rückgängig-Schritt");
    // Nur Körper 1 gewählt: ABS auf Körper 0 (außerhalb der Auswahl) trifft nur diesen.
    let p1 = a.body_point(1);
    a.click(p1);
    assert_eq!(
        planora_app::material_dialog::selected_bodies(a.st()),
        vec![1]
    );
    let from = a.settle(2).at(&tr("material-abs"));
    let to = a.body_point(0);
    a.drag(from, to);
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 0)).unwrap().id, "abs");
    assert_eq!(s.document.body_material(key_of(s, 1)).unwrap().id, "petg");
    assert_eq!(planora_app::material_dialog::drop_targets(s, 0), vec![0]);
}

#[test]
fn drag_onto_browser_body_row() {
    let mut a = App::new("planora-material-browser");
    a.open_window();
    a.unfold("material-group-wood");
    let name = a.st().bodies[1].name.clone();
    let from = a.settle(2).at(&tr("material-beech"));
    let to = a.row(&name);
    a.drag_with(from, to, |s| {
        assert_eq!(s.material_drop, Some(1), "Zeile hebt den Körper hervor");
    });
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 1)).unwrap().id, "beech");
    assert_eq!(s.document.body_material(key_of(s, 0)), None);
}

#[test]
fn drag_onto_document_node_sets_default() {
    let mut a = App::new("planora-material-dokument");
    let steps = a.undo_len();
    a.open_window();
    a.unfold("material-group-plastics");
    let doc = a.ws().active_tab().name.clone();
    let from = a.settle(2).at(&tr("material-petg"));
    let to = a.settle(1).at(&doc);
    a.drag(from, to);
    let s = a.st();
    assert_eq!(s.document.default_material().unwrap().id, "petg");
    assert_eq!(s.document.body_material(key_of(s, 0)).unwrap().id, "petg");
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some(tr("undo-material-default").as_str())
    );
    let rows = planora_app::material_dialog::design_rows(a.st());
    assert!(rows.iter().any(|(m, d)| m.id == "petg" && *d), "★ bei PETG");
    assert!(
        rows.iter().all(|(m, d)| m.id == "petg" || !*d),
        "nur ein Standardmaterial"
    );
}

#[test]
fn search_filters_both_sections() {
    let mut a = App::new("planora-material-suche");
    a.open_window();
    // PLA in den Entwurf bringen, damit beide Abschnitte etwas zeigen.
    let key0 = key_of(a.st(), 0);
    let m = planora_material::builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[key0], &m);
    for typed in ["pe", "PE"] {
        if let Some(d) = a.app.ws_mut().active_tab_mut().material_dialog.as_mut() {
            d.search.clear();
        }
        a.click_text(&tr("material-search"));
        a.type_text(typed);
        let f = a.settle(2);
        assert!(f.has(&tr("material-petg")), "{typed}: PETG");
        assert!(f.has(&tr("material-pe-hd")), "{typed}: PE-HD");
        assert!(
            !f.has(&pla()),
            "{typed}: kein PLA (weder Entwurf noch Bibliothek)"
        );
        assert!(!f.has(&tr("material-steel")), "{typed}: kein Stahl");
        assert!(!f.has(&tr("material-group-wood")) || f.has(&tr("material-plywood-birch")));
    }
    // „pla“ findet PLA in beiden Abschnitten.
    a.app
        .ws_mut()
        .active_tab_mut()
        .material_dialog
        .as_mut()
        .unwrap()
        .search = "pla".into();
    let f = a.settle(3);
    assert_eq!(f.count(&pla()), 2, "PLA im Entwurf und in der Bibliothek");
    assert!(f.has(&tr("material-pla-cf")));
}

/// Kopieren und bearbeiten: rechts auf PLA, dann Name und Dichte.
fn copy_pla(a: &mut App, name: &str, density: &str) {
    a.right_click_text(&pla());
    a.click_text(&tr("material-copy-edit"));
    assert!(
        a.ws()
            .active_tab()
            .material_dialog
            .as_ref()
            .unwrap()
            .editing(),
        "Fenster „Kopieren und bearbeiten“"
    );
    let f = a.settle(2);
    assert!(f.has(&tr("material-copy-title")));
    let suggested = planora_i18n::tr!("material-copy-name", name = pla());
    assert!(f.has(&suggested), "Vorschlag „PLA (Kopie)“");
    a.replace_field(&tr("material-name"), name);
    a.replace_field(&tr("material-density"), density);
    a.click_text(&tr("common-ok"));
}

#[test]
fn copy_and_edit_creates_custom() {
    let mut a = App::new("planora-material-eigen");
    a.open_window();
    a.unfold("material-group-plastics");
    copy_pla(&mut a, "Mein PLA", "1250 kg/m^3");
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert!(!d.editing(), "übernommen: {:?}", d.edit_error());
    let custom = &a.ws().config.materials.custom;
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].name, "Mein PLA");
    assert!((custom[0].density - 1250.0).abs() < 1e-9);
    assert!(custom[0].id.starts_with("user-"));
    // unter „Eigene“
    a.unfold("material-group-custom");
    let f = a.settle(2);
    assert!(f.has("Mein PLA"));
    assert!(f.has("1,250 g/cm³"));
    assert!(f.top_of("Mein PLA") > f.at(&tr("material-group-custom")).y);
    // in config.json und nach einem Neustart da
    let path = a.ws().config_path.clone();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Mein PLA"), "{text}");
    let cfg = Config::load_from(&path);
    let (ws2, _) = workspace_with("planora-material-eigen-2", cfg);
    assert_eq!(ws2.config.materials.custom[0].name, "Mein PLA");
    // Das Dokument ändert sich dabei nicht.
    assert!(a.st().document.materials().is_default());
}

#[test]
fn copy_and_edit_sets_color_and_gloss() {
    // Spec §5: Farbe und Glanz im Fenster „Kopieren und bearbeiten“, vorbelegt vom Material.
    let mut a = App::new("planora-material-eigen-farbe");
    a.open_window();
    a.unfold("material-group-plastics");
    a.right_click_text(&pla());
    a.click_text(&tr("material-copy-edit"));
    let src = planora_material::builtin("pla").unwrap().clone();
    let f = a.settle(2);
    assert!(f.has(&tr("material-color")));
    assert!(f.has(&tr("material-gloss")));
    assert!(
        f.has(&planora_material::format_color(src.color)),
        "Farbe des kopierten Materials vorbelegt"
    );
    a.replace_field(&tr("material-name"), "Rotes PLA");
    a.replace_field(&tr("material-color"), "#cc2200");
    a.click_text(&tr("gloss-glossy"));
    a.click_text(&tr("common-ok"));
    let custom = &a.ws().config.materials.custom;
    assert_eq!(custom.len(), 1, "übernommen");
    assert_eq!(custom[0].color, [0xcc, 0x22, 0x00]);
    assert_eq!(custom[0].gloss, planora_material::Gloss::Glossy);
}

#[test]
fn duplicate_name_rejected() {
    let mut a = App::new("planora-material-doppelt");
    a.open_window();
    a.unfold("material-group-plastics");
    copy_pla(&mut a, "petg", "1,3");
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert!(d.editing(), "Fenster bleibt offen");
    assert_eq!(
        d.edit_error(),
        Some(planora_i18n::tr!("material-name-taken", name = "petg").as_str())
    );
    assert!(a.ws().config.materials.custom.is_empty());
    let f = a.settle(2);
    assert!(f.has(&planora_i18n::tr!("material-name-taken", name = "petg")));
    // leerer Name
    a.replace_field(&tr("material-name"), " ");
    a.click_text(&tr("common-ok"));
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert_eq!(d.edit_error(), Some(tr("material-name-required").as_str()));
    assert!(a.ws().config.materials.custom.is_empty());
}

#[test]
fn invalid_density_rejected() {
    let mut a = App::new("planora-material-dichte");
    a.open_window();
    a.unfold("material-group-plastics");
    copy_pla(&mut a, "Neu", "abc");
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert!(d.editing());
    assert_eq!(
        d.edit_error(),
        Some(tr("material-density-invalid").as_str())
    );
    for bad in ["-1", "0", "1e9 kg/m^3"] {
        let shown = a
            .ws()
            .active_tab()
            .material_dialog
            .as_ref()
            .unwrap()
            .editing();
        assert!(shown);
        a.replace_field(&tr("material-density"), bad);
        a.click_text(&tr("common-ok"));
        let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
        assert_eq!(
            d.edit_error(),
            Some(tr("material-density-invalid").as_str()),
            "{bad}"
        );
    }
    assert!(a.ws().config.materials.custom.is_empty());
    // Abbrechen schließt nur das kleine Fenster.
    a.click_text(&tr("common-cancel"));
    assert!(a.open());
    assert!(
        !a.ws()
            .active_tab()
            .material_dialog
            .as_ref()
            .unwrap()
            .editing()
    );
}

fn with_custom(prefix: &str) -> App {
    let mut cfg = Config::default();
    cfg.materials.custom.push(CustomMaterial {
        id: "user-test1".into(),
        name: "Mein Harz".into(),
        density: 1100.0,
        color: [0x9a, 0xa3, 0xad],
        gloss: planora_material::Gloss::Satin,
    });
    let (mut ws, _) = workspace_with(prefix, cfg);
    let path = ws.config_path.clone();
    let materials = ws.config.materials.clone();
    Config::update_at(&path, |c| c.materials = materials).unwrap();
    cubes(&mut ws);
    App::with(ws)
}

#[test]
fn deleting_library_material_keeps_document_copy() {
    let mut a = with_custom("planora-material-loeschen");
    a.open_window();
    a.unfold("material-group-custom");
    let from = a.settle(2).at("Mein Harz");
    let to = a.body_point(0);
    a.drag(from, to);
    let k0 = key_of(a.st(), 0);
    assert_eq!(a.st().document.body_material(k0).unwrap().id, "user-test1");
    // In der Bibliothek umbenennen: das Dokument behält Name und Dichte seiner Kopie.
    a.right_click_text("Mein Harz");
    a.click_text(&tr("material-edit"));
    a.replace_field(&tr("material-name"), "Harz neu");
    a.replace_field(&tr("material-density"), "1,5");
    a.click_text(&tr("common-ok"));
    assert_eq!(a.ws().config.materials.custom[0].name, "Harz neu");
    assert_eq!(a.ws().config.materials.custom[0].density, 1500.0);
    let m = a.st().document.body_material(k0).unwrap();
    assert_eq!((m.name.as_str(), m.density), ("Mein Harz", 1100.0));
    // Löschen: aus der Bibliothek und config.json weg, das Dokument rechnet gleich.
    a.right_click_text("Harz neu");
    a.click_text(&tr("material-delete"));
    assert!(a.ws().config.materials.custom.is_empty());
    let cfg = Config::load_from(&a.ws().config_path);
    assert!(cfg.materials.custom.is_empty());
    let m = a.st().document.body_material(k0).unwrap();
    assert_eq!((m.id.as_str(), m.density), ("user-test1", 1100.0));
    let f = a.settle(2);
    assert!(f.has("Mein Harz"), "„In diesem Entwurf“ zeigt die Kopie");
    assert!(!f.has("Harz neu"));
}

#[test]
fn design_entries_edit_and_remove() {
    let mut a = with_custom("planora-material-entwurf");
    a.open_window();
    a.unfold("material-group-custom");
    let from = a.settle(2).at("Mein Harz");
    let to = a.body_point(0);
    a.drag(from, to);
    let k0 = key_of(a.st(), 0);
    let steps = a.undo_len();
    // Bearbeiten in „In diesem Entwurf“ (oberer Eintrag): ändert die Dichte im Dokument, die
    // Bibliothek bleibt.
    let f = a.settle(2);
    let upper = f
        .seen
        .iter()
        .filter(|s| s.text == "Mein Harz")
        .min_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
        .unwrap()
        .rect
        .center();
    a.button(upper, PointerButton::Secondary);
    a.click_text(&tr("material-edit"));
    a.replace_field(&tr("material-density"), "1,2");
    a.click_text(&tr("common-ok"));
    assert_eq!(a.st().document.body_material(k0).unwrap().density, 1200.0);
    assert_eq!(a.ws().config.materials.custom[0].density, 1100.0);
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some(tr("undo-material-edit").as_str())
    );
    // Entfernen geht erst, wenn das Material unbenutzt ist: zuerst gesperrt.
    let upper_of = |f: &Frame, t: &str| {
        f.seen
            .iter()
            .filter(|s| s.text == t)
            .min_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
            .unwrap()
            .rect
            .center()
    };
    let at = upper_of(&a.settle(2), "Mein Harz");
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("material-remove-from-design"));
    assert!(
        a.st()
            .document
            .materials()
            .in_design
            .iter()
            .any(|m| m.id == "user-test1"),
        "benutzt: bleibt"
    );
    // Esc bei offenem Kontextmenü schließt nur das Menü.
    let at = upper_of(&a.settle(2), "Mein Harz");
    a.button(at, PointerButton::Secondary);
    assert!(a.settle(2).has(&tr("material-copy-edit")), "Menü offen");
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(a.open(), "Esc bei offenem Menü lässt das Fenster offen");
    // „Material entfernen“ am Körper (Spec §6; ohne Standardmaterial gibt es kein Stahl in
    // „In diesem Entwurf“ mehr): jetzt ist das Harz unbenutzt.
    a.state().document.remove_material(&[k0]);
    a.settle(2);
    assert_eq!(a.st().document.body_material(k0), None);
    let at = upper_of(&a.settle(2), "Mein Harz");
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("material-remove-from-design"));
    assert!(
        a.st()
            .document
            .materials()
            .in_design
            .iter()
            .all(|m| m.id != "user-test1"),
        "unbenutzt: entfernt"
    );
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some(tr("undo-material-remove").as_str())
    );
    assert!(a.open(), "das Fenster bleibt offen");
}

#[test]
fn read_only_version_cannot_assign() {
    let mut a = App::new("planora-material-alt");
    a.app.ws_mut().active_tab_mut().read_only = true;
    a.click_text(&tr("menu-edit"));
    a.click_text(&tr("menu-edit-material"));
    assert!(a.open(), "auch in alten Versionen zu sehen");
    a.unfold("material-group-plastics");
    let edits = a.st().document.edit_count();
    let from = a.settle(2).at(&pla());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert!(s.material_drag.is_none(), "kein Ziehen");
    });
    let doc = a.ws().active_tab().name.clone();
    let to = a.settle(1).at(&doc);
    a.drag(from, to);
    let s = a.st();
    assert_eq!(s.document.edit_count(), edits, "Dokument unverändert");
    assert_eq!(s.document.body_material(key_of(s, 0)), None);
    // Kopieren und bearbeiten ist gesperrt.
    a.right_click_text(&pla());
    a.click_text(&tr("material-copy-edit"));
    assert!(
        !a.ws()
            .active_tab()
            .material_dialog
            .as_ref()
            .unwrap()
            .editing()
    );
}

#[test]
fn body_context_menus_open_the_window() {
    let mut a = App::new("planora-material-kontext");
    // Rechtsklick auf den Körper im Modell
    let p = a.body_point(1);
    a.button(p, PointerButton::Secondary);
    assert_eq!(a.st().selected_body, Some(1));
    a.click_text(&tr("menu-edit-material"));
    assert!(a.open(), "Rechtsklick im Modell → Physisches Material …");
    a.click_text(&planora_app::dialog::close_label());
    assert!(!a.open());
    // Rechtsklick auf die Körperzeile im Browser
    let name = a.st().bodies[0].name.clone();
    let at = a.row(&name);
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("menu-edit-material"));
    assert!(a.open(), "Rechtsklick im Browser → Physisches Material …");
    assert_eq!(a.st().selected_body, Some(0));
}

#[test]
fn new_document_takes_default_from_settings() {
    let mut cfg = Config::default();
    cfg.materials.default = Some("pla".into());
    let (mut ws, root) = workspace_with("planora-material-neu", cfg);
    // Der erste Tab entsteht schon mit der Einstellung.
    assert_eq!(
        ws.active_tab()
            .state
            .document
            .default_material()
            .unwrap()
            .id,
        "pla"
    );
    assert_eq!(
        ws.active_tab().history().undo_len(),
        0,
        "kein Rückgängig-Schritt"
    );
    let i = ws.new_tab();
    ws.activate(i);
    let tab = ws.active_tab_mut();
    assert_eq!(tab.state.document.default_material().unwrap().id, "pla");
    assert_eq!(tab.history().undo_len(), 0);
    // Ein Schritt und Rückgängig nehmen das Standardmaterial nicht weg.
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.undo().unwrap();
    assert_eq!(tab.state.document.default_material().unwrap().id, "pla");
    // Gespeichert mit PLA; geöffnet mit Einstellung „Kein Material“ bleibt PLA (die Datei
    // gewinnt).
    let p = ws.library.as_ref().unwrap().create_project("P").unwrap();
    ws.save_as(&p, "Teil", "").unwrap();
    let path = ws.active_tab().path.clone().unwrap();
    let idx = ws.tabs.len() - 1;
    ws.close_tab(idx);
    let mut ws2 = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    ws2.config_path = temp_config("planora-material-neu-2");
    let r = ws2.open_document(&path, LockMode::Acquire).unwrap();
    assert_eq!(
        ws2.tabs[r.tab]
            .state
            .document
            .default_material()
            .unwrap()
            .id,
        "pla"
    );
    // Und umgekehrt: eine Datei mit bewusst gesetztem Stahl bleibt Stahl (jetzt gespeichert),
    // auch wenn die Einstellung PLA sagt.
    let mut cfg = Config::default();
    cfg.materials.default = Some("pla".into());
    ws2.config = cfg;
    ws2.activate(0);
    let steel_tab = ws2.new_tab();
    ws2.activate(steel_tab);
    let steel = planora_material::builtin("steel").unwrap().clone();
    ws2.active_tab_mut()
        .state
        .document
        .set_default_material(&steel);
    ws2.save_as(&p, "Stahlteil", "").unwrap();
    let steel_path = ws2.active_tab().path.clone().unwrap();
    let idx = ws2.tabs.len() - 1;
    ws2.close_tab(idx);
    let mut c3 = Config::default();
    c3.materials.default = Some("pla".into());
    let mut ws3 = Workspace::new(Some(Library::open(&root).unwrap()), c3);
    ws3.config_path = temp_config("planora-material-neu-3");
    let r = ws3.open_document(&steel_path, LockMode::Acquire).unwrap();
    assert_eq!(
        ws3.tabs[r.tab]
            .state
            .document
            .default_material()
            .unwrap()
            .id,
        "steel"
    );
    // Ein neues Dokument mit „Kein Material“ (ab Werk) bleibt ohne Materialdaten (altes Format
    // bleibt möglich).
    let (ws4, _) = workspace_with("planora-material-neu-4", Config::default());
    assert!(ws4.active_tab().state.document.materials().is_default());
}

#[test]
fn settings_choose_default_material() {
    let mut a = App::new("planora-material-einstellung");
    {
        let (ws, projects, settings) = a.app.windows_mut();
        planora_app::app::open_settings(ws, projects, settings, false);
    }
    let f = a.settle(3);
    assert!(f.has(&tr("settings-default-material")));
    // Ab Werk „Kein Material“ (Spec §6); aufklappen und ein Material wählen.
    let none = tr("material-none");
    assert_eq!(none, "Kein Material");
    let at = f
        .seen
        .iter()
        .filter(|s| s.text == none)
        .map(|s| s.rect.center())
        .next()
        .expect("„Kein Material“ in der Auswahl");
    a.click(at);
    let f = a.settle(2);
    // „Kein Material“ steht oben, über dem ersten Material der Liste.
    let first = tr("material-aluminium-6061");
    let tops: Vec<f32> = f
        .seen
        .iter()
        .filter(|s| s.text == none)
        .map(|s| s.rect.top())
        .collect();
    assert!(tops.len() >= 2, "Anzeige und Eintrag");
    assert!(
        tops.iter().any(|&t| t < f.at(&first).y),
        "„Kein Material“ oben in der Liste"
    );
    // Ein Eintrag ohne Rollen der Liste (Aluminium 6061).
    a.click_text(&first);
    assert_eq!(
        a.ws().config.materials.default.as_deref(),
        Some("aluminium-6061")
    );
    let cfg = Config::load_from(&a.ws().config_path);
    assert_eq!(cfg.materials.default.as_deref(), Some("aluminium-6061"));
    // Ein neues Dokument übernimmt es.
    let i = a.app.ws_mut().new_tab();
    assert_eq!(
        a.ws().tabs[i].state.document.default_material().unwrap().id,
        "aluminium-6061"
    );
    // Das schon offene Dokument behält sein Standardmaterial (keines).
    assert_eq!(a.ws().tabs[0].state.document.default_material(), None);
    // Zurück auf „Kein Material“: nichts mehr gespeichert, neue Dokumente ohne Material.
    a.app.ws_mut().activate(0);
    let at = a.settle(2).at(&first);
    a.click(at);
    a.settle(2);
    let at = a
        .settle(1)
        .seen
        .iter()
        .filter(|s| s.text == none)
        .map(|s| s.rect.center())
        .next()
        .expect("„Kein Material“ in der offenen Liste");
    a.click(at);
    assert_eq!(a.ws().config.materials.default, None);
    assert_eq!(
        Config::load_from(&a.ws().config_path).materials.default,
        None
    );
    let i = a.app.ws_mut().new_tab();
    assert_eq!(a.ws().tabs[i].state.document.default_material(), None);
}

#[test]
fn context_menus_remove_material_and_default() {
    // Spec §6: Rechtsklick auf einen Körper → „Material entfernen“; Rechtsklick auf den
    // Dokumentknoten → „Standardmaterial entfernen“. Je ein Rückgängig-Schritt mit Namen.
    let mut a = App::new("planora-material-entfernen");
    let pla = planora_material::builtin("pla").unwrap().clone();
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    a.state().document.assign_material(&[k0, k1], &pla);
    a.settle(2);
    // Browser: Körperzeile.
    let steps = a.undo_len();
    let name = a.st().bodies[0].name.clone();
    let at = a.row(&name);
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-material"));
    a.settle(2);
    assert_eq!(a.st().document.body_material(k0), None);
    assert_eq!(a.st().document.body_material(k1).unwrap().id, "pla");
    assert_eq!(a.undo_len(), steps + 1, "ein Schritt");
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some("Material entfernen")
    );
    // Ansicht: Rechtsklick auf den Körper.
    let p = a.body_point(1);
    a.button(p, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-material"));
    a.settle(2);
    assert_eq!(a.st().document.body_material(k1), None);
    assert_eq!(a.undo_len(), steps + 2);
    // Dokumentknoten: erst bewusst ein Standardmaterial setzen, dann entfernen.
    let steel = planora_material::builtin("steel").unwrap().clone();
    a.state().document.set_default_material(&steel);
    a.settle(2);
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some("Standardmaterial ändern")
    );
    assert_eq!(a.st().document.body_material(k0).unwrap().id, "steel");
    let steps = a.undo_len();
    let doc = a.ws().active_tab().name.clone();
    let at = a.settle(1).at(&doc);
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-default-material"));
    a.settle(2);
    assert_eq!(a.st().document.default_material(), None);
    assert_eq!(a.st().document.body_material(k0), None);
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some("Standardmaterial entfernen")
    );
    // Rückgängig bringt Stahl zurück.
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    assert_eq!(a.st().document.body_material(k0).unwrap().id, "steel");
}

#[test]
fn window_speaks_english() {
    let mut a = App::new("planora-material-englisch");
    a.open_window();
    a.unfold("material-group-plastics");
    let f = planora_i18n::with_lang(&planora_i18n::english(), || {
        a.settle(3);
        a.settle(1)
    });
    let seen: Vec<common::Seen> = f
        .seen
        .iter()
        .map(|s| common::Seen {
            text: s.text.clone(),
            rect: s.rect,
            clip: Rect::EVERYTHING,
        })
        .collect();
    planora_i18n::with_lang(&planora_i18n::english(), || {
        common::assert_has(
            "Physical Material",
            &seen,
            &[
                &tr("material-title"),
                &tr("material-in-design"),
                &tr("material-library"),
                &tr("material-group-plastics"),
                "PETG",
                "1.270 g/cm³",
            ],
        );
        common::assert_english("Physical Material", &seen, &[], &[]);
    });
    let names = planora_i18n::with_lang(&planora_i18n::english(), || {
        (tr("material-title"), tr("material-in-design"))
    });
    assert_eq!(names.0, "Physical Material");
    assert_eq!(names.1, "In This Design");
}

#[test]
fn failed_write_of_custom_materials_is_reported() {
    let (mut ws, _) = workspace_with("planora-material-schreibfehler", Config::default());
    // Der Ordner der Konfiguration ist eine Datei: Schreiben ist unmöglich.
    let blocker = common::temp_root("planora-material-blockiert");
    std::fs::write(&blocker, b"x").unwrap();
    ws.config_path = blocker.join("config.json");
    cubes(&mut ws);
    let mut a = App::with(ws);
    a.open_window();
    a.unfold("material-group-plastics");
    copy_pla(&mut a, "Mein PLA", "1,25");
    // Das Material gilt für die Sitzung, das Fenster sagt, dass es nicht gespeichert ist.
    assert_eq!(a.ws().config.materials.custom.len(), 1);
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert!(!d.editing());
    assert!(d.save_failed(), "Schreibfehler gemerkt");
    let text = planora_app::material_dialog::save_failed_text();
    assert!(a.settle(2).has(&text), "Hinweis im Fenster");
    // Gelingt das Schreiben wieder, verschwindet der Hinweis.
    a.app.ws_mut().config_path = temp_config("planora-material-schreibfehler-gut");
    a.unfold("material-group-custom");
    a.right_click_text("Mein PLA");
    a.click_text(&tr("material-delete"));
    let d = a.ws().active_tab().material_dialog.as_ref().unwrap();
    assert!(!d.save_failed());
    assert!(!a.settle(2).has(&text));
}

#[test]
fn esc_in_color_picker_keeps_copy_window() {
    let mut a = App::new("planora-material-esc-farbwaehler");
    a.open_window();
    a.unfold("material-group-plastics");
    a.right_click_text(&pla());
    a.click_text(&tr("material-copy-edit"));
    let editing = |a: &App| {
        a.ws()
            .active_tab()
            .material_dialog
            .as_ref()
            .unwrap()
            .editing()
    };
    assert!(editing(&a), "Fenster „Kopieren und bearbeiten“");
    a.replace_field(&tr("material-name"), "Meine Kopie");
    // Farbfeld: das Farbfeld rechts neben dem Hex-Feld (Farbe `#rrggbb`).
    let hex = a
        .settle(2)
        .seen
        .iter()
        .find(|s| s.text.starts_with('#') && s.text.len() == 7)
        .map(|s| s.rect)
        .expect("Hex-Feld sichtbar");
    a.click(pos2(hex.left() + 90.0 + 24.0, hex.center().y));
    a.settle(2);
    assert!(egui::Popup::is_any_open(&a.ctx), "Farbwähler offen");
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(editing(&a), "Esc schließt nur den Farbwähler");
    assert!(a.settle(2).has("Meine Kopie"), "Eingaben erhalten");
    assert!(!egui::Popup::is_any_open(&a.ctx));
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(!editing(&a), "zweites Esc schließt das Fenster");
}

#[test]
fn read_only_body_menu_disables_remove_material() {
    let mut a = App::new("planora-material-alt-menue");
    let k0 = key_of(a.st(), 0);
    let pla = planora_material::builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[k0], &pla);
    a.settle(2);
    let remove = tr("menu-remove-material");
    let p0 = a.body_point(0);
    a.button(p0, PointerButton::Secondary);
    assert!(a.settle(2).has(&remove), "Menü offen");
    a.app.ws_mut().active_tab_mut().read_only = true;
    let at = a.settle(2).at(&remove);
    a.click(at);
    // Ein gesperrter Eintrag lässt das Menü stehen (ein angeklickter schließt es).
    assert!(a.st().body_pick_menu.is_some(), "Eintrag gesperrt");
    assert!(a.st().document.body_material(k0).is_some());
}

/// P1-35: Lässt sich `config.json` nicht schreiben und schließt das Fenster im selben Bild, sagt
/// es die Statuszeile (sonst bliebe der Fehler unsichtbar).
#[test]
fn write_error_on_close_is_shown() {
    let (mut ws, _) = workspace_with("planora-material-schreibfehler-zu", Config::default());
    let blocker = common::temp_root("planora-material-blockiert-zu");
    std::fs::write(&blocker, b"x").unwrap();
    ws.config_path = blocker.join("config.json");
    planora_app::material_dialog::open(&mut ws);
    let dialog = ws.active_tab_mut().material_dialog.take().unwrap();
    let mut cfg = ws.config.materials.clone();
    cfg.custom.push(CustomMaterial {
        id: "user-zu".into(),
        name: "Mein PLA".into(),
        density: 1250.0,
        color: [0x9a, 0xa3, 0xad],
        gloss: planora_material::Gloss::Satin,
    });
    // Ein Bild, in dem sich die Materialien ändern und das Fenster schließt (`keep == false`).
    planora_app::material_dialog::finish(&mut ws, dialog, false, cfg);
    assert!(ws.active_tab().material_dialog.is_none(), "Fenster zu");
    assert_eq!(
        ws.active_tab().state.message,
        Some(planora_app::material_dialog::save_failed_text())
    );
    assert_eq!(ws.config.materials.custom.len(), 1, "gilt bis zum Beenden");
}

/// Gegenfall: Bleibt das Fenster offen, zeigt es den Schreibfehler selbst; die Statuszeile
/// bleibt leer.
#[test]
fn write_error_with_open_window_shows_no_status_message() {
    let (mut ws, _) = workspace_with("planora-material-schreibfehler-offen", Config::default());
    let blocker = common::temp_root("planora-material-blockiert-offen");
    std::fs::write(&blocker, b"x").unwrap();
    ws.config_path = blocker.join("config.json");
    planora_app::material_dialog::open(&mut ws);
    let dialog = ws.active_tab_mut().material_dialog.take().unwrap();
    let mut cfg = ws.config.materials.clone();
    cfg.custom.push(CustomMaterial {
        id: "user-offen".into(),
        name: "Mein PLA".into(),
        density: 1250.0,
        color: [0x9a, 0xa3, 0xad],
        gloss: planora_material::Gloss::Satin,
    });
    planora_app::material_dialog::finish(&mut ws, dialog, true, cfg);
    let d = ws
        .active_tab()
        .material_dialog
        .as_ref()
        .expect("Fenster offen");
    assert!(d.save_failed(), "Hinweis im Fenster");
    assert_eq!(ws.active_tab().state.message, None);
}

/// Spec 15: Rechtsklick auf die Kopie im Entwurf → „Aus Bibliothek aktualisieren“ holt die
/// Werte des eigenen Materials zurück (ein Schritt); ohne Bibliothekseintrag fehlt der Eintrag.
#[test]
fn refresh_from_library_menu() {
    let mut a = with_custom("planora-material-aktualisieren");
    a.open_window();
    a.unfold("material-group-custom");
    let from = a.settle(2).at("Mein Harz");
    let to = a.body_point(0);
    a.drag(from, to);
    let k0 = key_of(a.st(), 0);
    let upper = |f: &Frame| {
        f.seen
            .iter()
            .filter(|s| s.text == "Mein Harz")
            .min_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
            .unwrap()
            .rect
            .center()
    };
    let at = upper(&a.settle(2));
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("material-edit"));
    a.replace_field(&tr("material-density"), "1,5");
    a.click_text(&tr("common-ok"));
    assert_eq!(a.st().document.body_material(k0).unwrap().density, 1500.0);
    let steps = a.undo_len();
    let at = upper(&a.settle(2));
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("material-refresh-from-library"));
    assert_eq!(a.st().document.body_material(k0).unwrap().density, 1100.0);
    assert_eq!(a.undo_len(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        a.ws().active_tab().undo_label().as_deref(),
        Some(tr("undo-material-edit").as_str())
    );
    // Eigenes Material in der Bibliothek gelöscht: Die Kopie hat keinen Eintrag mehr.
    let lib_row = a
        .settle(2)
        .seen
        .iter()
        .filter(|s| s.text == "Mein Harz")
        .max_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
        .unwrap()
        .rect
        .center();
    a.button(lib_row, PointerButton::Secondary);
    a.click_text(&tr("material-delete"));
    assert!(a.ws().config.materials.custom.is_empty());
    let at = upper(&a.settle(2));
    a.button(at, PointerButton::Secondary);
    let f = a.settle(2);
    assert!(f.has(&tr("material-copy-edit")), "Menü offen");
    assert!(!f.has(&tr("material-refresh-from-library")));
}

fn faces_of(s: &AppState, b: usize) -> Vec<planora_render::Pick> {
    s.bodies[b]
        .solid
        .faces
        .iter()
        .map(|(face, _)| planora_render::Pick::Face(planora_render::FaceRef { body: b, face }))
        .collect()
}

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))
}

/// Z-10b-3: Beim Ziehen leuchtet der ganze Körper unter dem Zeiger (jede Fläche markiert), statt
/// nur seines Umrisses; die Szene wird nur neu gebaut, wenn ein anderer Körper darunter liegt.
#[test]
fn dragging_material_marks_every_face_of_the_body() {
    let mut a = App::new("planora-material-flaechen");
    a.open_window();
    a.unfold("material-group-plastics");
    let from = a.settle(2).at(&pla());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert_eq!(s.material_drop, Some(0));
        let marked = s.scene_marks().1;
        let faces = faces_of(s, 0);
        assert_eq!(faces.len(), 6, "Würfel");
        for f in &faces {
            assert!(marked.contains(f), "{f:?} markiert");
        }
        for f in faces_of(s, 1) {
            assert!(!marked.contains(&f), "anderer Körper nicht");
        }
        assert!(
            planora_app::material_dialog::drop_outline(
                s,
                &planora_app::view_panes::PaneView {
                    camera: *s.camera(),
                    rect: view_rect()
                }
            )
            .is_empty(),
            "kein Umriss bei Körpern mit Flächen"
        );
    });
    let s = a.state();
    s.material_drop = Some(0);
    s.sync_body_marks();
    let v = s.scene_version;
    s.sync_body_marks();
    assert_eq!(s.scene_version, v, "gleicher Körper: kein Neubau");
    s.material_drop = Some(1);
    s.sync_body_marks();
    assert_ne!(s.scene_version, v, "anderer Körper: Neubau");
    s.material_drop = None;
}

/// Z-10b-3: Eine Strg-Mehrfachauswahl färbt jede Fläche jedes gewählten Körpers.
#[test]
fn ctrl_selection_marks_every_face_of_each_body() {
    let mut a = App::new("planora-material-mehrfach-flaechen");
    // TP 8: Strg-Klick auf eine Fläche schaltet nur diese Fläche um (wie Fusion); ganze Körper
    // wählt der Strg-Klick auf die Körperzeilen im Browser.
    a.state().toggle_body_selected(0, None);
    a.state().toggle_body_selected(1, None);
    let s = a.st();
    assert_eq!(s.body_selection(), vec![0, 1]);
    let marked = s.scene_marks().1;
    for b in [0, 1] {
        for f in faces_of(s, b) {
            assert!(marked.contains(&f), "{f:?} markiert");
        }
    }
    assert!(
        planora_app::material_dialog::selection_outline(
            s,
            &planora_app::view_panes::PaneView {
                camera: *s.camera(),
                rect: view_rect()
            }
        )
        .is_empty(),
        "kein Umriss bei Körpern mit Flächen"
    );
}

/// Netzkörper haben keine Flächen des Kerns: Beim Ziehen bleibt für sie der Umriss.
#[test]
fn mesh_body_drag_keeps_the_outline() {
    let (mut ws, _) = workspace_with("planora-material-netz-umriss", Config::default());
    let mesh = planora_exchange::ExchangeMesh {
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
    let tab = ws.active_tab_mut();
    tab.state
        .import_mesh("Netz", std::sync::Arc::new(mesh), 10.0)
        .unwrap();
    tab.observe_history(false);
    tab.state.select_single_body(None);
    let mut a = App::with(ws);
    a.open_window();
    a.unfold("material-group-plastics");
    let from = a.settle(2).at(&pla());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert_eq!(s.material_drop, Some(0));
        assert!(!s.body_has_faces(0));
        assert!(
            !planora_app::material_dialog::drop_outline(
                s,
                &planora_app::view_panes::PaneView {
                    camera: *s.camera(),
                    rect: view_rect()
                }
            )
            .is_empty(),
            "Umriss bleibt"
        );
        let marked = s.scene_marks().1;
        assert!(
            !marked
                .iter()
                .any(|p| matches!(p, planora_render::Pick::Face(f) if f.body == 0)),
            "keine Flächen markiert"
        );
    });
}

/// P1-39: Drei Körper per Klick und Strg-Klick gewählt, einer hat schon PLA: Ziehen auf einen
/// gewählten Körper weist allen dreien das Material zu, in einem Schritt; Rückgängig stellt
/// jeden Körper einzeln wieder her (PLA bzw. keins).
#[test]
fn multi_selection_assigns_material_to_every_body() {
    let (mut ws, _) = workspace_with("planora-material-drei", Config::default());
    cubes(&mut ws);
    {
        let tab = ws.active_tab_mut();
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        let x = tab.state.bodies[2].bounds.0.x;
        tab.state
            .move_body(2, DVec3::new(50.0 - x, 0.0, 0.0))
            .unwrap();
        tab.observe_history(false);
        let pla = planora_material::builtin("pla").unwrap().clone();
        let k0 = key_of(&tab.state, 0);
        tab.state.document.assign_material(&[k0], &pla);
        tab.observe_history(false);
    }
    let mut a = App::with(ws);
    let p0 = a.body_point(0);
    a.click(p0);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    let p2 = a.body_point(2);
    a.ctrl_click(p2);
    assert_eq!(
        planora_app::material_dialog::selected_bodies(a.st()),
        vec![0, 1, 2]
    );
    let steps = a.undo_len();
    a.open_window();
    a.unfold("material-group-plastics");
    let from = a.settle(2).at(&tr("material-abs"));
    let to = a.body_point(1);
    a.drag(from, to);
    let s = a.st();
    for i in 0..3 {
        assert_eq!(
            s.document.body_material(key_of(s, i)).map(|m| m.id.clone()),
            Some("abs".to_string()),
            "Körper {i}"
        );
    }
    assert_eq!(a.undo_len(), steps + 1, "ein Rückgängig-Schritt");
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    let s = a.st();
    assert_eq!(s.document.body_material(key_of(s, 0)).unwrap().id, "pla");
    assert_eq!(s.document.body_material(key_of(s, 1)), None);
    assert_eq!(s.document.body_material(key_of(s, 2)), None);
}
