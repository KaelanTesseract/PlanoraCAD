//! Erscheinungsbild, Task 5: Fenster „Erscheinungsbild“ (Bearbeiten → Erscheinungsbild …,
//! Taste A, Rechtsklick auf Körper). „Anwenden auf: Körper | Flächen“, Suche, „In diesem
//! Entwurf“ und Bibliothek, Ziehen auf Körper (Ansicht, Browser, Mehrfachauswahl) und Flächen,
//! Ersetzen in „In diesem Entwurf“, „Eigene Farbe …“, Entfernen per Rechtsklick. Echte Maus- und
//! Tastenereignisse mit der ganzen App bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::appearance_dialog::{AppearanceDrop, ApplyTo};
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_exchange::ExchangeMesh;
use planora_material::{Appearance, Gloss};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use std::sync::Arc;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

struct Seen {
    text: String,
    rect: Rect,
}

struct Frame {
    seen: Vec<Seen>,
    /// Gefüllte Rechtecke (Farbfelder) mit ihrer Füllfarbe.
    fills: Vec<(Rect, Color32)>,
}

fn collect(out: &egui::FullOutput) -> Frame {
    fn walk(shape: &Shape, f: &mut Frame) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, f)),
            Shape::Text(t) => f.seen.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            Shape::Rect(r) => f.fills.push((r.rect, r.fill)),
            _ => {}
        }
    }
    let mut f = Frame {
        seen: Vec::new(),
        fills: Vec::new(),
    };
    for c in &out.shapes {
        walk(&c.shape, &mut f);
    }
    f
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn count(&self, text: &str) -> usize {
        self.seen.iter().filter(|s| s.text == text).count()
    }

    fn rect_of(&self, text: &str) -> Rect {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect)
            .unwrap_or_else(|| {
                let all: Vec<&str> = self.seen.iter().map(|s| s.text.as_str()).collect();
                panic!("„{text}“ nicht sichtbar: {all:?}")
            })
    }

    /// Mitte des untersten Texts `text`.
    fn at(&self, text: &str) -> Pos2 {
        self.rect_of(text).center()
    }

    /// Füllfarbe des Farbfelds links neben dem untersten Text `text`.
    fn swatch_left_of(&self, text: &str) -> Color32 {
        let r = self.rect_of(text);
        self.fills
            .iter()
            .filter(|(f, _)| {
                f.width() < 20.0
                    && f.right() <= r.left() + 1.0
                    && f.right() > r.left() - 20.0
                    && (f.center().y - r.center().y).abs() < 6.0
            })
            .map(|(_, c)| *c)
            .next_back()
            .unwrap_or_else(|| panic!("kein Farbfeld vor „{text}“"))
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

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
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

fn look(id: &str) -> Appearance {
    planora_material::builtin_appearance(id).unwrap().clone()
}

fn cube_mesh() -> ExchangeMesh {
    ExchangeMesh {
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

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn new(prefix: &str) -> App {
        let mut ws = workspace(prefix);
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
        let fr = collect(&out);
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

    /// Ersetzt den Inhalt des Felds rechts neben der Beschriftung `label`.
    fn replace_field(&mut self, label: &str, new: &str) {
        let r = self.settle(2).rect_of(label);
        self.click(pos2(r.right() + 40.0, r.center().y));
        self.frame(vec![key(Key::A, Modifiers::COMMAND | Modifiers::CTRL)]);
        self.type_text(new);
    }

    fn open(&self) -> bool {
        self.ws().active_tab().appearance_dialog.is_some()
    }

    fn custom_open(&self) -> bool {
        self.ws()
            .active_tab()
            .appearance_dialog
            .as_ref()
            .is_some_and(|d| d.custom_open())
    }

    fn undo_len(&self) -> usize {
        self.ws().active_tab().history().undo_len()
    }

    fn undo_label(&self) -> Option<String> {
        self.ws().active_tab().undo_label()
    }

    fn open_window(&mut self) {
        commands::run_action(self.app.ws_mut(), Action::Appearance);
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
                    if s.pick_face_under(q, VIEW).is_some_and(|f| f.body == i)
                        && let Some(planora_app::plane_dialog::PlaneClick::View(pick)) =
                            s.view_click_at(q, VIEW)
                        && planora_app::state::pick_body_of(pick) == Some(i)
                    {
                        return pos2(q.x, q.y);
                    }
                }
            }
        }
        panic!("Körper {i} nicht getroffen");
    }

    /// Die Fläche des Körpers unter dem Bildpunkt `p`.
    fn face_at(&self, p: Pos2) -> (usize, planora_kernel::Id<planora_kernel::Face>) {
        let f = self
            .st()
            .pick_face_under(glam::Vec2::new(p.x, p.y), VIEW)
            .expect("Fläche unter dem Zeiger");
        (f.body, f.face)
    }

    /// Stabile Marke der Fläche `face` von Körper `i`.
    fn face_ref(
        &self,
        i: usize,
        face: planora_kernel::Id<planora_kernel::Face>,
    ) -> planora_feature::FaceRef {
        let s = self.st();
        planora_feature::FaceRef::from_face(
            &s.bodies[i].solid,
            face,
            &s.document.kernel().tolerance,
        )
        .unwrap()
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

fn red() -> String {
    tr("appearance-paint-red")
}

fn blue() -> String {
    tr("appearance-paint-blue")
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

// ---------------------------------------------------------------------------------------------

#[test]
fn key_a_opens_window() {
    let mut a = App::new("planora-erscheinung-taste");
    let steps = a.undo_len();
    a.frame(vec![key(Key::A, Modifiers::NONE)]);
    let f = a.settle(3);
    assert!(a.open(), "Taste A öffnet");
    assert!(f.has(&tr("appearance-title")));
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(3);
    assert!(!a.open(), "Esc schließt");
    assert_eq!(a.undo_len(), steps, "kein Rückgängig-Schritt");
}

#[test]
fn edit_menu_opens_window() {
    let mut a = App::new("planora-erscheinung-menue");
    a.click_text(&tr("menu-edit"));
    let f = a.settle(2);
    // „Erscheinungsbild …“ steht unter „Physisches Material …“.
    assert!(f.at(&tr("menu-edit-appearance")).y > f.at(&tr("menu-edit-material")).y);
    a.click_text(&tr("menu-edit-appearance"));
    assert!(a.open(), "Bearbeiten → Erscheinungsbild …");
    let f = a.settle(2);
    for t in [
        "appearance-title",
        "appearance-apply-to",
        "appearance-apply-bodies",
        "appearance-apply-faces",
        "appearance-in-design",
        "appearance-library",
        "appearance-group-paint",
        "appearance-group-plastic",
        "appearance-group-metal",
        "appearance-group-other",
        "appearance-custom",
    ] {
        assert!(f.has(&tr(t)), "{t}");
    }
    let d = a.ws().active_tab().appearance_dialog.as_ref().unwrap();
    assert_eq!(d.apply_to, ApplyTo::Bodies, "ab Werk Körper");
    // ✕ und Schließen
    let cross = planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string();
    a.click_text(&cross);
    assert!(!a.open(), "✕ schließt");
    a.open_window();
    a.click_text(&planora_app::dialog::close_label());
    assert!(!a.open(), "Schließen");
}

#[test]
fn window_is_as_tall_as_its_content() {
    // Handtest 10b: Fußzeilenknöpfe ohne eigene Zeile machten das Fenster bildschirmhoch.
    let mut a = App::new("planora-erscheinung-hoehe");
    a.open_window();
    let f = a.settle(2);
    let last = f.at(&tr("appearance-custom"));
    let close = f.at(&planora_app::dialog::close_label());
    assert!(
        close.y - last.y < 80.0,
        "Schließen direkt unter dem Inhalt: {last:?}, {close:?}"
    );
    a.click_text(&tr("appearance-custom"));
    assert!(a.custom_open());
    let f = a.settle(2);
    let gloss = f.at(&tr("appearance-gloss"));
    let ok = f.at(&tr("common-ok"));
    assert!(ok.y - gloss.y < 80.0, "OK unter Glanz: {gloss:?}, {ok:?}");
}

#[test]
fn search_filters_library() {
    let mut a = App::new("planora-erscheinung-suche");
    a.open_window();
    a.click_text(&tr("appearance-search"));
    a.type_text("rot");
    let f = a.settle(2);
    assert!(f.has(&red()), "Lack Rot gefunden");
    assert!(f.has(&tr("appearance-plastic-red")));
    assert!(!f.has(&blue()), "Lack Blau ausgefiltert");
}

#[test]
fn drag_onto_body_overrides_look_not_mass() {
    let mut a = App::new("planora-erscheinung-ziehen");
    let pla = planora_material::builtin("pla").unwrap().clone();
    let k0 = key_of(a.st(), 0);
    a.state().document.assign_material(&[k0], &pla);
    a.settle(2);
    let mass = a.st().document.body_material(k0).unwrap();
    let steps = a.undo_len();
    a.open_window();
    // „aus Material“ unter „In diesem Entwurf“.
    let f = a.settle(2);
    let from_mat = planora_i18n::tr!("appearance-from-material", name = tr("material-pla"));
    assert!(f.has(&from_mat), "PLA (aus Material)");
    a.unfold("appearance-group-paint");
    let f = a.settle(2);
    // Farbfeld in der Farbe des Eintrags.
    assert_eq!(f.swatch_left_of(&red()), rgb(look("paint-red").color));
    let from = f.at(&red());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert!(s.appearance_drag.is_some(), "zieht");
        assert_eq!(
            s.appearance_drop,
            Some(AppearanceDrop::Body(0)),
            "Ziel hervorgehoben"
        );
    });
    let s = a.st();
    assert_eq!(s.document.body_appearance(k0).unwrap().id, "paint-red");
    assert_eq!(s.document.body_material(k0), Some(mass), "Masse bleibt");
    assert_eq!(s.document.body_appearance(key_of(s, 1)), None);
    assert!(s.appearance_drag.is_none() && s.appearance_drop.is_none());
    assert_eq!(a.undo_len(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(a.undo_label().as_deref(), Some("Erscheinungsbild zuweisen"));
    let f = a.settle(2);
    assert_eq!(f.count(&red()), 2, "Lack Rot jetzt auch im Entwurf");
    // Browserzeile ist ebenfalls ein Ziel.
    let name = a.st().bodies[1].name.clone();
    let from = a.settle(2).at(&blue());
    let to = a.row(&name);
    a.drag_with(from, to, |s| {
        assert_eq!(
            s.appearance_drop,
            Some(AppearanceDrop::Body(1)),
            "Zeile hebt hervor"
        );
    });
    let s = a.st();
    assert_eq!(
        s.document.body_appearance(key_of(s, 1)).unwrap().id,
        "paint-blue"
    );
}

#[test]
fn drag_onto_preselected_bodies() {
    let mut a = App::new("planora-erscheinung-auswahl");
    let p0 = a.body_point(0);
    a.click(p0);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    let steps = a.undo_len();
    a.open_window();
    a.unfold("appearance-group-metal");
    let from = a.settle(2).at(&tr("appearance-metal-brass"));
    let to = a.body_point(1);
    a.drag(from, to);
    let s = a.st();
    for i in [0, 1] {
        assert_eq!(
            s.document.body_appearance(key_of(s, i)).unwrap().id,
            "metal-brass"
        );
    }
    assert_eq!(a.undo_len(), steps + 1, "ein Schritt für beide");
}

#[test]
fn faces_mode_targets_face_under_pointer() {
    let mut a = App::new("planora-erscheinung-flaechen");
    a.open_window();
    a.click_text(&tr("appearance-apply-faces"));
    assert_eq!(
        a.ws()
            .active_tab()
            .appearance_dialog
            .as_ref()
            .unwrap()
            .apply_to,
        ApplyTo::Faces
    );
    a.unfold("appearance-group-paint");
    let steps = a.undo_len();
    let from = a.settle(2).at(&blue());
    let to = a.body_point(0);
    let (body, face) = a.face_at(to);
    assert_eq!(body, 0);
    a.drag_with(from, to, |s| {
        assert_eq!(s.appearance_drop, Some(AppearanceDrop::Face(0, face)));
    });
    let s = a.st();
    let k0 = key_of(s, 0);
    assert_eq!(
        s.document.face_appearance(k0, face).unwrap().id,
        "paint-blue"
    );
    assert_eq!(s.document.body_appearance(k0), None, "nur die Fläche");
    assert_eq!(s.document.appearances().faces.len(), 1);
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Erscheinungsbild der Fläche zuweisen")
    );
    // Browserzeilen sind im Flächenmodus kein Ziel.
    let name = a.st().bodies[1].name.clone();
    let from = a.settle(2).at(&red());
    let to = a.row(&name);
    a.drag(from, to);
    assert!(a.st().document.body_appearance(key_of(a.st(), 1)).is_none());
}

#[test]
fn mesh_body_rejects_face_override() {
    let mut ws = workspace("planora-erscheinung-netz");
    ws.active_tab_mut()
        .state
        .import_mesh("Würfel", Arc::new(cube_mesh()), 10.0)
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let mut a = App::with(ws);
    a.open_window();
    a.click_text(&tr("appearance-apply-faces"));
    a.unfold("appearance-group-paint");
    let edits = a.st().document.edit_count();
    let from = a.settle(2).at(&red());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert!(s.appearance_drag.is_some());
        assert_eq!(s.appearance_drop, None, "keine Hervorhebung");
        assert_eq!(
            s.info.as_deref(),
            Some(tr("appearance-face-untagged").as_str()),
            "Hinweis in der Statuszeile"
        );
    });
    let s = a.st();
    assert_eq!(s.document.edit_count(), edits, "nichts geändert");
    assert!(s.document.appearances().faces.is_empty());
    // Als Körper geht es.
    a.click_text(&tr("appearance-apply-bodies"));
    let from = a.settle(2).at(&red());
    let to = a.body_point(0);
    a.drag(from, to);
    let s = a.st();
    assert_eq!(
        s.document.body_appearance(key_of(s, 0)).unwrap().id,
        "paint-red"
    );
}

#[test]
fn replace_in_design_changes_everywhere() {
    let mut a = App::new("planora-erscheinung-ersetzen");
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    a.state()
        .document
        .assign_appearance(&[k0, k1], &look("paint-red"));
    a.settle(2);
    // Lack Blau als zweiter Eintrag im Entwurf: über eine Fläche von Körper 1.
    let face = a.st().bodies[1].mesh.face_ranges[0].face;
    let fr = a.face_ref(1, face);
    a.state()
        .document
        .assign_face_appearance(&[(k1, fr)], &look("paint-blue"));
    a.settle(2);
    let steps = a.undo_len();
    a.open_window();
    let f = a.settle(2);
    assert_eq!(f.count(&red()), 1, "Lack Rot im Entwurf");
    let from = f.at(&blue());
    let to = f.at(&red());
    a.drag(from, to);
    let s = a.st();
    let blue_c = look("paint-blue").color;
    for k in [k0, k1] {
        let got = s.document.body_appearance(k).unwrap();
        assert_eq!(got.id, "paint-red", "Kennung bleibt");
        assert_eq!(got.color, blue_c, "Farbe der Quelle");
    }
    assert_eq!(a.undo_len(), steps + 1, "ein Schritt");
    assert_eq!(a.undo_label().as_deref(), Some("Erscheinungsbild ersetzen"));
    // Der Eintrag behält seinen Namen und zeigt die neue Farbe.
    let f = a.settle(2);
    assert_eq!(f.swatch_left_of(&red()), rgb(blue_c));
    // „aus Material“: Farbe der Material-Kopie, Masse unverändert.
    let pla = planora_material::builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[k0], &pla);
    a.settle(2);
    let from_mat = planora_i18n::tr!("appearance-from-material", name = tr("material-pla"));
    let f = a.settle(2);
    let from = f.at(&blue());
    let to = f.at(&from_mat);
    a.drag(from, to);
    let m = a.st().document.body_material(k0).unwrap();
    assert_eq!(m.color, blue_c);
    assert_eq!(m.density, pla.density, "Masse unverändert");
}

#[test]
fn custom_color_appears_in_design() {
    let mut a = App::new("planora-erscheinung-eigen");
    a.open_window();
    let steps = a.undo_len();
    a.click_text(&tr("appearance-custom"));
    assert!(a.custom_open(), "Fenster „Eigene Farbe“");
    let f = a.settle(2);
    let start = planora_material::format_color(planora_material::DEFAULT_COLOR);
    let name0 = planora_i18n::tr!("appearance-custom-name", color = start.clone());
    assert!(f.has(&name0), "Name vorbelegt: {name0}");
    assert!(f.has(&start), "Farbe als #rrggbb");
    // Neue Farbe: der vorbelegte Name folgt.
    a.replace_field(&tr("appearance-color"), "#336699");
    let f = a.settle(2);
    let name1 = planora_i18n::tr!("appearance-custom-name", color = "#336699");
    assert!(f.has(&name1), "Name folgt der Farbe");
    a.click_text(&tr("gloss-glossy"));
    a.click_text(&tr("common-ok"));
    assert!(!a.custom_open(), "übernommen");
    let s = a.st();
    let custom: Vec<&Appearance> = s
        .document
        .appearances()
        .in_design
        .iter()
        .filter(|x| planora_feature::is_custom_appearance(&x.id))
        .collect();
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].name, name1);
    assert_eq!(custom[0].color, [0x33, 0x66, 0x99]);
    assert_eq!(custom[0].gloss, Gloss::Glossy);
    // R6: nur angelegt, nichts zugewiesen.
    assert!(s.document.appearances().bodies.is_empty());
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Eigene Farbe anlegen"));
    let f = a.settle(2);
    assert!(f.has(&name1), "unter „In diesem Entwurf“");
    assert!(f.top_of_le(&name1, f.at(&tr("appearance-library")).y));
    // Ziehen weist zu.
    let from = f.at(&name1);
    let to = a.body_point(0);
    a.drag(from, to);
    let id = a.st().document.body_appearance(key_of(a.st(), 0)).unwrap();
    assert_eq!(id.name, name1);
    // Rechtsklick → Bearbeiten … ändert den Namen.
    a.right_click_text(&name1);
    let f = a.settle(2);
    let remove = f.rect_of(&tr("appearance-remove-from-design"));
    assert!(remove.width() > 0.0, "Eintrag da (benutzt: gesperrt)");
    a.click_text(&tr("appearance-edit"));
    assert!(a.custom_open());
    a.replace_field(&tr("appearance-name"), "Hausfarbe");
    a.click_text(&tr("common-ok"));
    let got = a.st().document.body_appearance(key_of(a.st(), 0)).unwrap();
    assert_eq!(got.name, "Hausfarbe");
    // Unbenutzt lässt sie sich aus dem Entwurf entfernen.
    let k0 = key_of(a.st(), 0);
    a.state().document.remove_appearance(&[k0]);
    a.settle(2);
    a.right_click_text("Hausfarbe");
    a.click_text(&tr("appearance-remove-from-design"));
    assert!(
        !a.st()
            .document
            .appearances()
            .in_design
            .iter()
            .any(|x| x.name == "Hausfarbe"),
        "entfernt"
    );
}

trait TopOf {
    fn top_of_le(&self, text: &str, y: f32) -> bool;
}

impl TopOf for Frame {
    fn top_of_le(&self, text: &str, y: f32) -> bool {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .any(|s| s.rect.top() < y)
    }
}

#[test]
fn remove_body_appearance_menu() {
    let mut a = App::new("planora-erscheinung-entfernen");
    let (k0, k1) = (key_of(a.st(), 0), key_of(a.st(), 1));
    a.state()
        .document
        .assign_appearance(&[k0, k1], &look("paint-red"));
    let face = a.st().bodies[0].mesh.face_ranges[0].face;
    let fr = a.face_ref(0, face);
    a.state()
        .document
        .assign_face_appearance(&[(k0, fr)], &look("paint-blue"));
    a.settle(2);
    // Browser: Körperzeile → „Erscheinungsbild entfernen“ nimmt Körper und Flächen weg.
    let steps = a.undo_len();
    let name = a.st().bodies[0].name.clone();
    let at = a.row(&name);
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-appearance"));
    a.settle(2);
    let s = a.st();
    assert_eq!(s.document.body_appearance(k0), None);
    assert!(s.document.appearances().faces.is_empty(), "Flächen mit");
    assert_eq!(s.document.body_appearance(k1).unwrap().id, "paint-red");
    assert_eq!(a.undo_len(), steps + 1, "ein Schritt");
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Erscheinungsbild entfernen")
    );
    // Ansicht: Rechtsklick auf Körper 1.
    let p = a.body_point(1);
    a.button(p, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-appearance"));
    a.settle(2);
    assert_eq!(a.st().document.body_appearance(k1), None);
    assert_eq!(a.undo_len(), steps + 2);
    // „Erscheinungsbild …“ im Kontextmenü öffnet das Fenster.
    let p = a.body_point(1);
    a.button(p, PointerButton::Secondary);
    a.click_text(&tr("menu-edit-appearance"));
    assert!(a.open(), "Rechtsklick im Modell → Erscheinungsbild …");
    a.click_text(&planora_app::dialog::close_label());
    let at = a.row(&name);
    a.button(at, PointerButton::Secondary);
    a.click_text(&tr("menu-edit-appearance"));
    assert!(a.open(), "Rechtsklick im Browser → Erscheinungsbild …");
}

#[test]
fn remove_face_appearance_menu_only_on_overridden_face() {
    let mut a = App::new("planora-erscheinung-flaeche-weg");
    let p0 = a.body_point(0);
    let (_, face) = a.face_at(p0);
    let k0 = key_of(a.st(), 0);
    let fr = a.face_ref(0, face);
    a.state()
        .document
        .assign_face_appearance(&[(k0, fr)], &look("paint-green"));
    a.settle(2);
    // Körper 1 hat keine Flächen-Überschreibung: kein Eintrag.
    let p1 = a.body_point(1);
    a.button(p1, PointerButton::Secondary);
    let f = a.settle(2);
    assert!(f.has(&tr("menu-edit-appearance")), "Menü offen");
    assert!(!f.has(&tr("menu-remove-face-appearance")));
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    // Auf der überschriebenen Fläche: Eintrag, ein Schritt.
    let steps = a.undo_len();
    a.button(p0, PointerButton::Secondary);
    a.click_text(&tr("menu-remove-face-appearance"));
    a.settle(2);
    assert!(a.st().document.face_appearance(k0, face).is_none());
    assert_eq!(a.undo_len(), steps + 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Erscheinungsbild entfernen")
    );
}

#[test]
fn read_only_cannot_assign() {
    let mut a = App::new("planora-erscheinung-alt");
    a.app.ws_mut().active_tab_mut().read_only = true;
    a.click_text(&tr("menu-edit"));
    a.click_text(&tr("menu-edit-appearance"));
    assert!(a.open(), "auch in alten Versionen zu sehen");
    a.unfold("appearance-group-paint");
    let edits = a.st().document.edit_count();
    let from = a.settle(2).at(&red());
    let to = a.body_point(0);
    a.drag_with(from, to, |s| {
        assert!(s.appearance_drag.is_none(), "kein Ziehen");
    });
    assert_eq!(a.st().document.edit_count(), edits, "Dokument unverändert");
    a.click_text(&tr("appearance-custom"));
    assert!(!a.custom_open(), "„Eigene Farbe …“ gesperrt");
}

#[test]
fn window_speaks_english() {
    let mut a = App::new("planora-erscheinung-englisch");
    a.open_window();
    a.unfold("appearance-group-paint");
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
            "Appearance",
            &seen,
            &[
                &tr("appearance-title"),
                &tr("appearance-apply-to"),
                &tr("appearance-in-design"),
                &tr("appearance-library"),
                &tr("appearance-custom"),
                "Paint red",
            ],
        );
        common::assert_english("Appearance", &seen, &[], &[]);
    });
    let names = planora_i18n::with_lang(&planora_i18n::english(), || {
        (tr("appearance-title"), tr("menu-remove-face-appearance"))
    });
    assert_eq!(names.0, "Appearance");
    assert_eq!(names.1, "Remove Face Appearance");
}

#[test]
fn esc_in_color_picker_keeps_custom_window() {
    let mut a = App::new("planora-erscheinung-esc-farbwaehler");
    a.open_window();
    a.click_text(&tr("appearance-custom"));
    assert!(a.custom_open());
    a.replace_field(&tr("appearance-name"), "Hausfarbe");
    // Der Farbwähler öffnet sich über dem Farbfeld rechts neben der Hex-Eingabe.
    let start = planora_material::format_color(planora_material::DEFAULT_COLOR);
    let hex = a.settle(2).rect_of(&start);
    a.click(pos2(hex.left() + 90.0 + 24.0, hex.center().y));
    a.settle(2);
    assert!(egui::Popup::is_any_open(&a.ctx), "Farbwähler offen");
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(a.custom_open(), "Esc schließt nur den Farbwähler");
    assert!(a.settle(2).has("Hausfarbe"), "Eingaben erhalten");
    // Ohne Farbwähler schließt Esc das kleine Fenster wie bisher.
    assert!(!egui::Popup::is_any_open(&a.ctx), "Farbwähler zu");
    a.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    a.settle(2);
    assert!(!a.custom_open(), "zweites Esc schließt das Fenster");
}

#[test]
fn read_only_body_menus_disable_remove_entries() {
    let mut a = App::new("planora-erscheinung-alt-menue");
    let k0 = key_of(a.st(), 0);
    a.state()
        .document
        .assign_appearance(&[k0], &look("paint-green"));
    a.settle(2);
    let remove = tr("menu-remove-appearance");
    // Das Menü ist offen, dann wird die Version zur alten (Menü bleibt stehen).
    let p0 = a.body_point(0);
    a.button(p0, PointerButton::Secondary);
    assert!(a.settle(2).has(&remove), "Menü in der Ansicht offen");
    a.app.ws_mut().active_tab_mut().read_only = true;
    let at = a.settle(2).at(&remove);
    a.click(at);
    // Ein gesperrter Eintrag lässt das Menü stehen (ein angeklickter schließt es).
    assert!(a.st().body_pick_menu.is_some(), "Ansicht: Eintrag gesperrt");
    assert!(a.st().document.body_appearance(k0).is_some());
}
