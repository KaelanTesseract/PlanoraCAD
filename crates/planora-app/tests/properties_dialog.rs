//! Material 10b, Task 5: Fenster „Eigenschaften“ (Rechtsklick auf Körper → Eigenschaften), das
//! Eigenschaftenfeld der Seitenleiste mit Material und Masse, die Rechnung im Hintergrund und die
//! Mehrfachauswahl von Körpern per Strg-Klick (R4). Echte Maus- und Tastenereignisse mit der
//! ganzen App bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::mass_cache::{MassCache, MassFailure, MassJobEnd, MassState};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_exchange::ExchangeMesh;
use planora_material::Accuracy;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use std::sync::Arc;
use std::time::{Duration, Instant};

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const CTRL: Modifiers = Modifiers {
    alt: false,
    ctrl: true,
    shift: false,
    mac_cmd: false,
    command: true,
};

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
    copied: Option<String>,
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn all(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }

    /// Mitte des untersten Texts `text`.
    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("„{text}“ nicht sichtbar: {:?}", self.all()))
    }

    /// Der Wert rechts neben der Beschriftung `label` (gleiche Zeile), im zuletzt gezeichneten
    /// Bereich (das Fenster liegt über Browser und Eigenschaftenfeld).
    fn value_of(&self, label: &str) -> String {
        let r = self
            .seen
            .iter()
            .rfind(|s| s.text == label)
            .unwrap_or_else(|| panic!("„{label}“ fehlt: {:?}", self.all()))
            .rect;
        self.seen
            .iter()
            .filter(|s| (s.rect.center().y - r.center().y).abs() < 4.0 && s.rect.left() > r.right())
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .map(|s| s.text.clone())
            .unwrap_or_else(|| panic!("kein Wert zu „{label}“: {:?}", self.all()))
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

/// Arbeitsbereich mit Einstellung „Standardmaterial: Stahl“: neue Dokumente haben Stahl bewusst
/// als Standardmaterial (Spec §6; ohne die Einstellung hätten die Körper kein Material).
fn workspace(prefix: &str) -> Workspace {
    let mut config = Config::default();
    config.materials.default = Some("steel".into());
    workspace_with(prefix, config)
}

/// Arbeitsbereich mit den Werkseinstellungen („Kein Material“).
fn workspace_with(prefix: &str, mut config: Config) -> Workspace {
    // Diese Tests rechnen mit „Hoch“ (neue Einstellungen beginnen mit „Niedrig“).
    config.materials.set_accuracy(Accuracy::High);
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), config);
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Würfel 10 bei x = 0 und x = 25.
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

/// Quader 10 × 20 × 30 (ohne Zuweisung: Standardmaterial des Dokuments).
fn block(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    tab.observe_history(false);
}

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

fn body_of(p: planora_render::Pick) -> Option<usize> {
    use planora_render::{EdgeRef, FaceRef, Pick};
    match p {
        Pick::Face(FaceRef { body, .. }) | Pick::Edge(EdgeRef { body, .. }) => Some(body),
        _ => None,
    }
}

/// Würfelnetz der Kantenlänge 1 (nach außen gerichtet); `open`: ohne das letzte Dreieck.
fn cube_mesh(open: bool) -> ExchangeMesh {
    let mut indices = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    if open {
        indices.truncate(indices.len() - 3);
    }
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
        indices,
    }
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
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

    fn cubes(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws);
        App::with(ws)
    }

    fn block(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        block(&mut ws);
        App::with(ws)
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

    fn frame_with(&mut self, events: Vec<Event>, modifiers: Modifiers) -> Frame {
        // Vor jedem Drücken eine Pause: zwei Klicks nacheinander sind kein Doppelklick.
        let pause = events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        self.time += if pause { 1.0 } else { 0.05 };
        let mut events = events;
        events.insert(0, Event::ModifiersChanged(modifiers));
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let copied = out.platform_output.commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        });
        let fr = Frame {
            seen: texts(&out),
            copied,
        };
        out.drop_without_applying_deltas();
        fr
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.frame_with(events, Modifiers::NONE)
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    /// Wartet die Rechnungen ab und zeichnet danach.
    fn computed(&mut self) -> Frame {
        self.settle(1);
        self.state().mass_cache.settle();
        self.settle(3)
    }

    fn button(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) -> Frame {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers,
        };
        self.frame_with(vec![Event::PointerMoved(at)], modifiers);
        self.frame_with(vec![ev(true)], modifiers);
        let f = self.frame_with(vec![ev(false)], modifiers);
        self.settle(3);
        f
    }

    fn click(&mut self, at: Pos2) -> Frame {
        self.button(at, PointerButton::Primary, Modifiers::NONE)
    }

    fn ctrl_click(&mut self, at: Pos2) {
        self.button(at, PointerButton::Primary, CTRL);
    }

    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.settle(2).at(text);
        self.click(at)
    }

    /// Rechtsklick bei `at`, dann Klick auf den neu erschienenen Menüeintrag `entry`.
    fn menu(&mut self, at: Pos2, entry: &str) {
        let before = self.settle(2);
        self.button(at, PointerButton::Secondary, Modifiers::NONE);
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
            .unwrap_or_else(|| panic!("Menüeintrag „{entry}“ fehlt: {:?}", after.all()))
            .rect
            .center();
        self.click(item);
    }

    fn open(&self) -> bool {
        self.ws().active_tab().properties_dialog.is_some()
    }

    fn dialog_bodies(&self) -> Vec<BodyKey> {
        self.ws()
            .active_tab()
            .properties_dialog
            .as_ref()
            .map(|d| d.bodies.clone())
            .unwrap_or_default()
    }

    /// Wählt die Körper `bodies` (erster Klick einfach, die übrigen mit Strg) über den Befehl.
    fn open_for(&mut self, bodies: &[usize]) {
        self.state().set_body_selection(bodies.to_vec());
        commands::run_action(self.app.ws_mut(), Action::Properties);
        self.settle(2);
        assert!(self.open(), "Fenster offen");
    }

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
                        return Pos2::new(q.x, q.y);
                    }
                }
            }
        }
        panic!("Körper {i} nicht getroffen");
    }

    fn row(&self, name: &str) -> Pos2 {
        planora_app::browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
    }

    /// Klappt einen Block des Fensters auf (Klick auf seine Überschrift).
    fn unfold(&mut self, title: &str) {
        self.click_text(title);
    }
}

fn mass_label() -> String {
    tr("properties-mass")
}

// ---------------------------------------------------------------------------------------------

#[test]
fn right_click_on_body_opens_properties() {
    // Browser: Rechtsklick auf die Körperzeile.
    let mut a = App::cubes("planora-eig-menue");
    let name = a.st().bodies[1].name.clone();
    let row = a.row(&name);
    a.menu(row, &tr("menu-properties"));
    assert!(a.open(), "Browser → Eigenschaften");
    assert_eq!(a.dialog_bodies(), vec![key_of(a.st(), 1)]);
    let f = a.computed();
    assert!(f.has(&tr("properties-title")));
    assert_eq!(f.value_of(&tr("properties-name")), name);
    // OK schließt.
    a.click_text(&tr("properties-ok"));
    assert!(!a.open(), "OK schließt");
    // Ansicht: Rechtsklick auf den Körper.
    let p = a.body_point(0);
    a.menu(p, &tr("menu-properties"));
    assert!(a.open(), "Ansicht → Eigenschaften");
    assert_eq!(a.dialog_bodies(), vec![key_of(a.st(), 0)]);
    // Esc schließt.
    a.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(2);
    assert!(!a.open(), "Esc schließt");
}

#[test]
fn window_is_as_tall_as_its_content() {
    // Handtest 2026-11-26: Die Fußzeile mit OK lag weit unter dem Inhalt, das Fenster war fast
    // bildschirmhoch und die aufgeklappte Trägheit rollte in einem schmalen Streifen.
    let mut a = App::block("planora-eig-hoehe");
    a.open_for(&[0]);
    let f = a.computed();
    let last = f.at(&tr("properties-principal"));
    let ok = f.at(&tr("properties-ok"));
    assert!(
        ok.y - last.y < 80.0,
        "OK direkt unter dem Inhalt: Hauptachsen {last:?}, OK {ok:?}"
    );
    // Aufgeklappt: alle neun Werte und OK darunter, nichts abgeschnitten.
    a.unfold(&planora_i18n::tr!("properties-inertia-cm", unit = "g·mm²"));
    let f = a.settle(2);
    let izz = f.at("Izz");
    let ok = f.at(&tr("properties-ok"));
    assert!(izz.y < ok.y, "Izz {izz:?} über OK {ok:?}");
}

#[test]
fn steel_block_shows_exact_values() {
    let mut a = App::block("planora-eig-quader");
    a.open_for(&[0]);
    let f = a.computed();
    assert_eq!(f.value_of(&tr("properties-material")), tr("material-steel"));
    assert_eq!(f.value_of(&mass_label()), "47,100 g");
    assert_eq!(f.value_of(&tr("properties-volume")), "6 000,000 mm³");
    assert_eq!(f.value_of(&tr("properties-density")), "0,008 g/mm³");
    assert_eq!(f.value_of(&tr("properties-area")), "2 200,000 mm²");
    assert_eq!(
        f.value_of(&tr("properties-world-xyz")),
        "10,000 / 20,000 / 30,000 mm"
    );
    let lo = a.st().bodies[0].bounds.0;
    let c = lo + DVec3::new(5.0, 10.0, 15.0);
    let fmt = planora_app::properties_dialog::fmt3;
    assert_eq!(
        f.value_of(&tr("properties-centroid")),
        format!("{} / {} / {} mm", fmt(c.x), fmt(c.y), fmt(c.z))
    );
    assert!(
        !f.all().iter().any(|t| t.contains('≈')),
        "B-rep genau, kein ≈"
    );
    // Trägheit am Schwerpunkt: Ixx = m (b² + c²) / 12 = 47,1 · (400 + 900) / 12 g·mm².
    a.unfold(&planora_i18n::tr!("properties-inertia-cm", unit = "g·mm²"));
    let f = a.settle(2);
    let ixx = 47.1 * (400.0 + 900.0) / 12.0;
    assert!(f.has(&fmt(ixx)), "Ixx {}: {:?}", fmt(ixx), f.all());
    assert!(f.has("Ixy"));
}

#[test]
fn inch_document_shows_pounds() {
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let mut a = App::block("planora-eig-zoll");
        a.open_for(&[0]);
        let f = a.computed();
        let mass = f.value_of(&mass_label());
        assert!(mass.ends_with(" lb"), "{mass}");
        // 47,1 g = 0,104 lb
        assert_eq!(mass, "0,104 lb");
        assert!(f.value_of(&tr("properties-volume")).ends_with(" in³"));
        assert!(f.value_of(&tr("properties-density")).ends_with(" lb/in³"));
    });
}

/// Ein Würfel 10 (Standardmaterial Stahl) in einem Arbeitsbereich mit Genauigkeit „Hoch“.
fn single_cube(prefix: &str) -> App {
    let mut ws = workspace(prefix);
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    App::with(ws)
}

#[test]
fn properties_in_cm_show_g_and_cm3() {
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zentimeter, || {
        let mut a = single_cube("planora-eig-cm");
        a.open_for(&[0]);
        let f = a.computed();
        assert_eq!(f.value_of(&tr("properties-volume")), "1,000 cm³");
        // 1 cm³ Stahl = 7,85 g
        assert_eq!(f.value_of(&mass_label()), "7,850 g");
        assert!(f.value_of(&tr("properties-density")).ends_with(" g/cm³"));
        assert!(f.value_of(&tr("properties-area")).ends_with(" cm²"));
    });
}

#[test]
fn properties_in_m_show_kg_and_m3() {
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Meter, || {
        let mut a = single_cube("planora-eig-m");
        a.open_for(&[0]);
        let f = a.computed();
        // 10 mm Würfel: 0,000001 m³; drei gültige Ziffern, nicht „0,000“.
        assert_eq!(f.value_of(&tr("properties-volume")), "0,00000100 m³");
        // 7,85 g Stahl = 0,00785 kg
        assert_eq!(f.value_of(&mass_label()), "0,008 kg");
        assert!(f.value_of(&tr("properties-density")).ends_with(" kg/m³"));
        assert!(f.value_of(&tr("properties-area")).ends_with(" m²"));
    });
}

#[test]
fn one_cm3_in_m_shows_three_significant_digits() {
    use planora_app::properties_dialog::{fmt3, fmt3_sig};
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Meter, || {
        assert_eq!(fmt3_sig(0.000001), "0,00000100");
        assert_eq!(fmt3(0.000001), "0,000");
        assert_eq!(planora_i18n::fmt_volume(1000.0), "0,00000100 m³");
        assert_eq!(planora_i18n::fmt_area(100.0), "0,000100 m²");
    });
    // In mm bleibt es bei drei Stellen.
    assert_eq!(fmt3(6000.0), "6 000,000");
    assert_eq!(fmt3(0.5), "0,500");
}

#[test]
fn inertia_group_hides_rounding_residue() {
    use planora_app::properties_dialog::fmt3_sig_group;
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Meter, || {
        let t = fmt3_sig_group(&[
            1.31e-7,
            2e-9 * 1.31e-7,
            -1.0e-9 * 1.31e-7 * 1e-1,
            -1.0e-4 * 1.31e-7,
        ]);
        assert_eq!(t[0], "0,000000131");
        assert_eq!(t[1], "0,000000000", "Rest unter 1e-9 des Maximums");
        assert_eq!(t[2], "0,000000000", "nie -0");
        assert_eq!(t[3], "0,000000000", "unter der Anzeigestelle, nie -0");
    });
    // Große Werte: mm behalten drei Nachkommastellen, der Rest zeigt 0.
    assert_eq!(
        fmt3_sig_group(&[3925.0, -1.0e-10, 0.5]),
        vec!["3 925,000", "0,000", "0,500"]
    );
}

#[test]
fn shifted_cube_inertia_shows_no_off_diagonal_residue() {
    for (unit, expected_ixx) in [
        (planora_i18n::DisplayUnit::Millimeter, None),
        (planora_i18n::DisplayUnit::Meter, Some("0,000000131")),
    ] {
        planora_i18n::with_unit(unit, || {
            let mut ws = workspace("planora-eig-traeg");
            let tab = ws.active_tab_mut();
            tab.state.create_box(DVec3::splat(10.0)).unwrap();
            tab.observe_history(false);
            let x = tab.state.bodies[0].bounds.0.x;
            tab.state
                .move_body(0, DVec3::new(123.0 - x, 47.0, 311.0))
                .unwrap();
            tab.observe_history(false);
            let mut a = App::with(ws);
            a.open_for(&[0]);
            let f = a.computed();
            let _ = f;
            a.unfold(&planora_i18n::tr!(
                "properties-inertia-cm",
                unit = if expected_ixx.is_some() {
                    "kg·m²"
                } else {
                    "g·mm²"
                }
            ));
            let f = a.settle(2);
            let zero = if expected_ixx.is_some() {
                "0,000000000"
            } else {
                "0,000"
            };
            for name in ["Ixy", "Ixz", "Iyz", "Iyx", "Izx", "Izy"] {
                assert_eq!(f.value_of(name), zero, "{name} in {unit:?}: {:?}", f.all());
            }
            match expected_ixx {
                Some(v) => assert_eq!(f.value_of("Ixx"), v),
                // Ixx = 7,85 g · 200 mm² / 12 ... = m (b² + c²) / 12 mit m = 7,85 g, b = c = 10 mm.
                None => assert_eq!(f.value_of("Ixx"), "130,833"),
            }
        });
    }
}

#[test]
fn two_bodies_show_count_and_mixed_material() {
    let mut a = App::cubes("planora-eig-zwei");
    let alu = planora_material::builtin("aluminium-6061").unwrap().clone();
    let k1 = key_of(a.st(), 1);
    a.state().document.assign_material(&[k1], &alu);
    // Strg-Klick wählt beide, Rechtsklick → Eigenschaften gilt beiden.
    let p0 = a.body_point(0);
    a.click(p0);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    let p1 = a.body_point(1);
    a.menu(p1, &tr("menu-properties"));
    assert!(a.open());
    assert_eq!(a.dialog_bodies().len(), 2, "Fenster gilt beiden Körpern");
    let f = a.computed();
    assert_eq!(
        f.value_of(&tr("properties-name")),
        planora_i18n::tr!("properties-n-bodies", n = 2)
    );
    assert_eq!(
        f.value_of(&tr("properties-material")),
        tr("properties-material-mixed")
    );
    let grams = 1000.0 * (7850.0 + alu.density) * 1e-6;
    assert_eq!(
        f.value_of(&mass_label()),
        format!("{} g", planora_app::properties_dialog::fmt3(grams))
    );
    assert_eq!(f.value_of(&tr("properties-volume")), "2 000,000 mm³");
}

#[test]
fn mixed_mesh_and_brep_selection_is_approximate() {
    let mut a = App::block("planora-eig-gemischt");
    a.state()
        .import_mesh("Netz", Arc::new(cube_mesh(false)), 10.0)
        .unwrap();
    a.settle(2);
    let n = a.st().bodies.len();
    assert_eq!(n, 2);
    a.open_for(&[0, 1]);
    let f = a.computed();
    assert_eq!(f.value_of(&tr("properties-volume")), "≈ 7 000,000 mm³");
    assert!(f.value_of(&mass_label()).starts_with("≈ "));
    assert!(f.has(&tr("properties-from-mesh")));
    // Netz allein: ebenfalls „≈“.
    a.open_for(&[1]);
    let f = a.computed();
    assert_eq!(f.value_of(&tr("properties-volume")), "≈ 1 000,000 mm³");
    assert_eq!(f.value_of(&mass_label()), "≈ 7,850 g");
}

#[test]
fn open_mesh_shows_dash_with_hint() {
    let mut a = App::block("planora-eig-offen");
    a.state()
        .import_mesh("Netz", Arc::new(cube_mesh(true)), 10.0)
        .unwrap();
    a.settle(2);
    a.open_for(&[1]);
    let f = a.computed();
    assert_eq!(f.value_of(&mass_label()), "–");
    assert_eq!(f.value_of(&tr("properties-volume")), "–");
    assert_eq!(f.value_of(&tr("properties-centroid")), "–");
    assert!(f.value_of(&tr("properties-area")).starts_with("≈ "));
    assert!(f.has(&tr("properties-mesh-open")));
    // Zusammen mit dem Quader: kein Absturz, Masse „–“.
    a.open_for(&[0, 1]);
    let f = a.computed();
    assert_eq!(f.value_of(&mass_label()), "–");
    assert!(f.has(&tr("properties-mesh-open")));
}

#[test]
fn non_integrable_face_shows_dash() {
    let mut a = App::block("planora-eig-nan");
    // Eine Fläche ohne endliche Lage (kaputte Ebene): Sie lässt sich nicht integrieren.
    {
        let s = a.state();
        let solid = Arc::make_mut(&mut s.bodies[0].solid);
        let f = solid.faces.iter().next().unwrap().0;
        if let planora_kernel::Surface::Plane { frame } = &mut solid.faces[f].surface {
            let nan = DVec3::new(f64::NAN, 0.0, 0.0);
            (frame.origin, frame.x, frame.y, frame.z) = (nan, nan, nan, nan);
        } else {
            panic!("Quader hat Ebenen");
        }
        // Neuer Stand (wie nach einer Änderung): Das Feld hat den Körper schon gerechnet.
        s.bodies[0].stamp ^= 1;
        s.bodies_revision += 1;
    }
    a.open_for(&[0]);
    let f = a.computed();
    assert_eq!(f.value_of(&mass_label()), "–");
    assert_eq!(f.value_of(&tr("properties-volume")), "–");
    assert!(f.has(&tr("properties-not-measurable")), "{:?}", f.all());
    assert!(
        !f.all()
            .iter()
            .any(|t| t.contains("NaN") || t.contains("inf ") || t.ends_with("inf")),
        "nie NaN in der Anzeige"
    );
}

#[test]
fn accuracy_low_is_remembered() {
    let mut a = App::block("planora-eig-genau");
    assert_eq!(a.ws().config.materials.accuracy(), Accuracy::High);
    a.open_for(&[0]);
    a.computed();
    a.click_text(&tr("properties-accuracy-high"));
    a.click_text(&tr("properties-accuracy-low"));
    a.computed();
    assert_eq!(a.ws().config.materials.accuracy(), Accuracy::Low);
    let on_disk = Config::load_from(&a.ws().config_path);
    assert_eq!(
        on_disk.materials.accuracy(),
        Accuracy::Low,
        "in config.json"
    );
    assert_eq!(
        a.st().mass_cache.accuracy,
        Accuracy::Low,
        "auch für das Feld"
    );
    // Wieder geöffnet: „Niedrig“.
    a.click_text(&tr("properties-ok"));
    a.open_for(&[0]);
    let f = a.computed();
    assert!(f.has(&tr("properties-accuracy-low")));
    assert_eq!(f.value_of(&mass_label()), "47,100 g");
}

#[test]
fn copy_gives_tab_separated_lines() {
    let mut a = App::block("planora-eig-kopie");
    a.open_for(&[0]);
    a.computed();
    let at = a.settle(2).at(&tr("properties-copy"));
    let ev = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    a.frame(vec![Event::PointerMoved(at)]);
    a.frame(vec![ev(true)]);
    let f = a.frame(vec![ev(false)]);
    let text = f.copied.expect("Text in der Zwischenablage");
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.contains(&format!("{}\t47,100\tg", mass_label()).as_str()),
        "{text}"
    );
    assert!(lines.contains(&format!("{}\t6 000,000\tmm³", tr("properties-volume")).as_str()));
    assert!(lines.iter().all(|l| l.split('\t').count() == 3), "{text}");
    assert!(lines.iter().any(|l| l.contains("Ixx")));
}

#[test]
fn material_change_updates_mass_without_closing() {
    let mut a = App::block("planora-eig-material");
    a.open_for(&[0]);
    let f = a.computed();
    assert_eq!(f.value_of(&mass_label()), "47,100 g");
    let alu = planora_material::builtin("aluminium-6061").unwrap().clone();
    let k = key_of(a.st(), 0);
    a.state().document.assign_material(&[k], &alu);
    let f = a.settle(2);
    assert!(a.open(), "bleibt offen");
    let grams = 6000.0 * alu.density * 1e-6;
    assert_eq!(
        f.value_of(&mass_label()),
        format!("{} g", planora_app::properties_dialog::fmt3(grams)),
        "ohne neue Rechnung"
    );
    // Modelländerung rechnet neu (Schwerpunkt wandert mit).
    a.state().move_body(0, DVec3::new(100.0, 0.0, 0.0)).unwrap();
    let f = a.computed();
    let c = a.st().bodies[0].bounds.0 + DVec3::new(5.0, 10.0, 15.0);
    let fmt = planora_app::properties_dialog::fmt3;
    assert_eq!(
        f.value_of(&tr("properties-centroid")),
        format!("{} / {} / {} mm", fmt(c.x), fmt(c.y), fmt(c.z))
    );
}

#[test]
fn window_does_not_follow_the_selection() {
    let mut a = App::cubes("planora-eig-folgt");
    a.open_for(&[0]);
    let p = a.body_point(1);
    a.click(p);
    assert_eq!(a.st().selected_body, Some(1));
    assert_eq!(a.dialog_bodies(), vec![key_of(a.st(), 0)]);
}

#[test]
fn window_does_not_freeze_while_computing() {
    let mut a = App::block("planora-eig-friert");
    a.state().mass_cache.delay = Duration::from_millis(400);
    a.open_for(&[0]);
    let t = Instant::now();
    let f = a.settle(1);
    assert!(
        t.elapsed() < Duration::from_millis(300),
        "Bild kommt sofort"
    );
    assert_eq!(
        f.value_of(&mass_label()),
        tr("properties-computing"),
        "rechnet …"
    );
    let f = a.computed();
    assert_eq!(f.value_of(&mass_label()), "47,100 g");
}

#[test]
fn side_panel_shows_material_and_exact_mass() {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    // Stahl bewusst gesetzt (ohne Zuweisung und Standard gäbe es keine Masse).
    let steel = planora_material::builtin("steel").unwrap().clone();
    s.document.set_default_material(&steel);
    s.selected_body = Some(0);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut all: Vec<String> = Vec::new();
    for _ in 0..3 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            planora_app::properties::show(ui, &mut s)
        });
        all = common::collect_seen(&out.shapes)
            .into_iter()
            .map(|x| x.text)
            .collect();
        out.drop_without_applying_deltas();
        s.mass_cache.settle();
    }
    assert!(all.contains(&tr("props-mass")), "{all:?}");
    assert!(all.contains(&"47,100 g".to_string()), "{all:?}");
    assert!(all.contains(&tr("material-steel")), "{all:?}");
    assert!(
        !all.iter().any(|t| t.contains('≈')),
        "kein ≈ beim Quader: {all:?}"
    );
}

#[test]
fn properties_without_material_show_dash() {
    // Spec §6: ohne Material Volumen, Fläche, Welt X/Y/Z und geometrischer Mittelpunkt wie
    // bisher; Material, Masse, Dichte und Trägheit „–“ mit Hinweis „Kein Material zugewiesen“.
    let mut ws = workspace_with("planora-eig-ohne", Config::default());
    block(&mut ws);
    let mut a = App::with(ws);
    let k = key_of(a.st(), 0);
    assert_eq!(a.st().document.body_material(k), None);
    a.open_for(&[0]);
    let f = a.computed();
    assert_eq!(f.value_of(&tr("properties-material")), "–");
    assert_eq!(f.value_of(&mass_label()), "–");
    assert_eq!(f.value_of(&tr("properties-density")), "–");
    assert_eq!(f.value_of(&tr("properties-volume")), "6 000,000 mm³");
    assert_eq!(f.value_of(&tr("properties-area")), "2 200,000 mm²");
    assert_eq!(
        f.value_of(&tr("properties-world-xyz")),
        "10,000 / 20,000 / 30,000 mm"
    );
    let lo = a.st().bodies[0].bounds.0;
    let c = lo + DVec3::new(5.0, 10.0, 15.0);
    let fmt = planora_app::properties_dialog::fmt3;
    assert_eq!(
        f.value_of(&tr("properties-centroid")),
        format!("{} / {} / {} mm", fmt(c.x), fmt(c.y), fmt(c.z)),
        "geometrischer Mittelpunkt"
    );
    assert!(f.has("Kein Material zugewiesen"), "{:?}", f.all());
    a.unfold(&planora_i18n::tr!("properties-inertia-cm", unit = "g·mm²"));
    let f = a.settle(2);
    assert_eq!(f.value_of("Ixx"), "–", "Trägheit ohne Material");
    // Eigenschaftenfeld: Material und Masse „–“, derselbe Hinweis.
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    s.selected_body = Some(0);
    let all = side_panel_texts(&mut s);
    assert!(all.contains(&tr("props-mass")), "{all:?}");
    assert!(all.contains(&"6 000,000 mm³".to_string()), "{all:?}");
    assert!(
        all.contains(&"5,00 / 10,00 / 15,00 mm".to_string()),
        "geometrischer Mittelpunkt: {all:?}"
    );
    assert!(
        all.contains(&"Kein Material zugewiesen".to_string()),
        "{all:?}"
    );
    assert!(
        !all.iter().any(|t| t.ends_with(" g")),
        "keine Masse: {all:?}"
    );
}

#[test]
fn mixed_selection_names_missing_bodies() {
    // Spec §6: gemischt mit/ohne Material: Volumen und Fläche summiert; Masse, Dichte, Trägheit
    // und Mittelpunkt „–“ mit Hinweis „Material fehlt bei: <Namen>“.
    let mut ws = workspace_with("planora-eig-gemischt", Config::default());
    cubes(&mut ws);
    let mut a = App::with(ws);
    let alu = planora_material::builtin("aluminium-6061").unwrap().clone();
    let k1 = key_of(a.st(), 1);
    a.state().document.assign_material(&[k1], &alu);
    a.open_for(&[0, 1]);
    let f = a.computed();
    assert_eq!(f.value_of(&tr("properties-volume")), "2 000,000 mm³");
    assert_eq!(f.value_of(&tr("properties-area")), "1 200,000 mm²");
    assert_eq!(f.value_of(&mass_label()), "–");
    assert_eq!(f.value_of(&tr("properties-density")), "–");
    assert_eq!(f.value_of(&tr("properties-centroid")), "–");
    let missing = a.st().bodies[0].name.clone();
    let hint = format!("Material fehlt bei: {missing}");
    assert!(f.has(&hint), "{hint}: {:?}", f.all());
    let named = a.st().bodies[1].name.clone();
    assert!(!f.has(&format!("Material fehlt bei: {missing}, {named}")));
    // Beide ohne Material: wieder der Hinweis „Kein Material zugewiesen“ und der
    // geometrische Mittelpunkt (17,5 / 5 / 5).
    a.state().document.remove_material(&[k1]);
    let f = a.settle(3);
    assert!(f.has("Kein Material zugewiesen"), "{:?}", f.all());
    assert!(!f.has(&hint));
    let fmt = planora_app::properties_dialog::fmt3;
    let lo = a.st().bodies[0].bounds.0;
    let c = lo + DVec3::new(17.5, 5.0, 5.0);
    assert_eq!(
        f.value_of(&tr("properties-centroid")),
        format!("{} / {} / {} mm", fmt(c.x), fmt(c.y), fmt(c.z))
    );
}

/// Texte des Eigenschaftenfelds für die Auswahl in `s` (nach fertiger Rechnung).
#[test]
fn property_panel_shows_three_decimals() {
    // Würfel 10 mm: Volumen und Fläche mit drei Nachkommastellen wie die Masse.
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.selected_body = Some(0);
    let all = side_panel_texts(&mut s);
    assert!(all.contains(&"1 000,000 mm³".to_string()), "{all:?}");
    assert!(all.contains(&"600,000 mm²".to_string()), "{all:?}");
}

#[test]
fn mesh_body_properties_show_mesh_checks() {
    // Fusion (F3): Netzzahlen, Hüllquader und Netzprüfungen. Das Feld zeigt Punkte und
    // Ausrichtung zusätzlich zu Dreiecken, „geschlossen“ und Maßen.
    let mut s = AppState::new();
    s.import_mesh("Netz", Arc::new(cube_mesh(false)), 10.0)
        .unwrap();
    s.selected_body = Some(0);
    let all = side_panel_texts(&mut s);
    for key in [
        "props-triangles-label",
        "props-mesh-vertices",
        "props-closed-at-import",
        "props-mesh-oriented",
        "props-dimensions",
    ] {
        assert!(all.contains(&tr(key)), "{key}: {all:?}");
    }
    assert!(all.contains(&"12".to_string()), "triangles: {all:?}");
    assert!(all.contains(&"8".to_string()), "vertices: {all:?}");
    // Ein Dreieck gedreht: nicht mehr ausgerichtet.
    let mut m = cube_mesh(false);
    m.indices.swap(1, 2);
    let mut s = AppState::new();
    s.import_mesh("Netz", Arc::new(m), 10.0).unwrap();
    s.selected_body = Some(0);
    let report = s.bodies[0].mesh_report.unwrap();
    assert!(report.flipped_edges > 0);
    let all = side_panel_texts(&mut s);
    assert!(all.contains(&tr("props-mesh-oriented")), "{all:?}");
    assert!(all.contains(&tr("props-no")), "{all:?}");
}

fn side_panel_texts(s: &mut AppState) -> Vec<String> {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut all: Vec<String> = Vec::new();
    for _ in 0..3 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            planora_app::properties::show(ui, s)
        });
        all = common::collect_seen(&out.shapes)
            .into_iter()
            .map(|x| x.text)
            .collect();
        out.drop_without_applying_deltas();
        s.mass_cache.settle();
    }
    all
}

#[test]
fn ctrl_click_selects_several_bodies() {
    let mut a = App::cubes("planora-eig-strg");
    // Ansicht.
    let p0 = a.body_point(0);
    a.click(p0);
    assert_eq!(a.st().body_selection(), vec![0]);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    assert_eq!(a.st().selected_body, Some(1), "zuletzt geklickt");
    let p0 = a.body_point(0);
    a.ctrl_click(p0);
    assert_eq!(a.st().body_selection(), vec![1], "Strg-Klick nimmt heraus");
    let p0 = a.body_point(0);
    a.ctrl_click(p0);
    assert_eq!(a.st().body_selection(), vec![1, 0]);
    let p1 = a.body_point(1);
    a.click(p1);
    assert_eq!(
        a.st().body_selection(),
        vec![1],
        "einfacher Klick: nur dieser"
    );
    // Browser.
    let n0 = a.st().bodies[0].name.clone();
    let n1 = a.st().bodies[1].name.clone();
    let r0 = a.row(&n0);
    a.click(r0);
    assert_eq!(a.st().body_selection(), vec![0]);
    let r1 = a.row(&n1);
    a.ctrl_click(r1);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    let r0 = a.row(&n0);
    a.ctrl_click(r0);
    assert_eq!(a.st().body_selection(), vec![1]);
    // Esc hebt die Wahl auf.
    let r0 = a.row(&n0);
    a.ctrl_click(r0);
    a.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(2);
    assert!(a.st().body_selection().len() <= 1);
}

#[test]
fn cache_reuses_results_and_drops_old_ones() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let k = key_of(&s, 0);
    let mut cache = MassCache::default();
    assert_eq!(cache.get(&s, k, Accuracy::High), MassState::Pending);
    cache.settle();
    let MassState::Exact(m) = cache.get(&s, k, Accuracy::High) else {
        panic!("genau");
    };
    assert!((m.volume - 1000.0).abs() < 1e-6);
    assert_eq!(cache.len(), 1);
    // Andere Genauigkeit: eigener Eintrag.
    let _ = cache.get(&s, k, Accuracy::Low);
    assert_eq!(cache.len(), 2);
    // Neuer Stand: alles neu.
    s.move_body(0, DVec3::new(5.0, 0.0, 0.0)).unwrap();
    assert_eq!(cache.get(&s, k, Accuracy::High), MassState::Pending);
    assert_eq!(cache.len(), 1);
    cache.settle();
    // Unbekannter Körper.
    let gone = BodyKey {
        feature: 9999,
        index: 0,
    };
    assert!(matches!(
        cache.get(&s, gone, Accuracy::High),
        MassState::Failed(_)
    ));
}

#[test]
fn inside_out_mesh_counts_like_its_solid() {
    let mut m = cube_mesh(false);
    for t in m.indices.chunks_mut(3) {
        t.swap(1, 2);
    }
    let mesh = m.placed(&planora_exchange::MeshTransform {
        offset: DVec3::ZERO,
        rotation: planora_math::DQuat::IDENTITY,
        scale: 10.0,
    });
    let p = planora_mesh::mass_properties(&mesh);
    assert!(p.volume < 0.0, "nach innen gekehrt");
    let MassState::Approx(b) = planora_app::mass_cache::mesh_state(&p) else {
        panic!("Werte");
    };
    assert!((b.volume - 1000.0).abs() < 1e-6);
    assert!(b.inertia_cm.x_axis.x > 0.0);
    assert!((b.centroid - DVec3::splat(5.0)).length() < 1e-9);
}

impl App {
    /// Ein Bildpunkt auf einer Kante des Körpers `i`.
    fn edge_point(&self, i: usize) -> Pos2 {
        use planora_render::{EdgeRef, Pick};
        let s = self.st();
        let (lo, hi) = s.bodies[i].bounds;
        let c = (lo + hi) * 0.5;
        let p = s
            .camera()
            .project(glam::Vec3::new(c.x as f32, c.y as f32, hi.z as f32), VIEW)
            .expect("im Bild");
        for r in 0..80 {
            for dx in -r..=r {
                for dy in -r..=r {
                    let q = glam::Vec2::new(p.x + dx as f32, p.y + dy as f32);
                    if let Some(planora_app::plane_dialog::PlaneClick::View(Pick::Edge(EdgeRef {
                        body,
                        ..
                    }))) = s.view_click_at(q, VIEW)
                        && body == i
                    {
                        return Pos2::new(q.x, q.y);
                    }
                }
            }
        }
        panic!("keine Kante von Körper {i} getroffen");
    }
}

#[test]
fn edge_click_in_fillet_ends_the_multi_selection() {
    let mut a = App::cubes("planora-eig-verrunden");
    let p0 = a.body_point(0);
    a.click(p0);
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    commands::run_action(a.app.ws_mut(), Action::Fillet);
    a.settle(3);
    assert!(a.st().edge_picking, "Verrunden wählt Kanten");
    // Einfacher Kantenklick auf Körper 0: nur noch dieser gewählt.
    let e0 = a.edge_point(0);
    a.click(e0);
    assert_eq!(a.st().selected_body, Some(0));
    assert_eq!(
        a.st().body_selection(),
        vec![0],
        "Mehrfachauswahl verfallen"
    );
    // Strg-Klick auf den Körper schaltet während der Kantenwahl keinen Körper um.
    let p1 = a.body_point(1);
    a.ctrl_click(p1);
    assert!(a.st().body_selection().len() <= 1, "kein Umschalten");
    assert_ne!(a.st().body_selection(), vec![0, 1]);
}

#[test]
fn other_selection_paths_let_the_list_expire() {
    let mut a = App::cubes("planora-eig-verfall");
    a.state().set_body_selection(vec![0, 1]);
    assert_eq!(a.st().body_selection(), vec![0, 1]);
    // Ein anderer Weg setzt `selected_body` (wie Kantenmarkierung, Verlaufsleiste, Import) …
    a.state().selected_body = Some(0);
    assert_eq!(a.st().body_selection(), vec![0], "sofort nur dieser");
    a.settle(1);
    // … und zurück auf den alten Körper: Die alte Liste lebt nicht wieder auf.
    a.state().selected_body = Some(1);
    assert_eq!(a.st().body_selection(), vec![1]);
}

#[test]
fn accuracy_switch_while_computing_does_not_stay_busy() {
    // Genauigkeit wechselt, während noch gerechnet wird: der alte Auftrag wird verworfen, und
    // ohne weitere Nachfrage (nur `busy()` je Bild) meldet der Zwischenspeicher irgendwann
    // „fertig“ statt für immer neu zeichnen zu lassen.
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    let key = key_of(&s, 0);
    let mut c = MassCache::default();
    c.delay = Duration::from_millis(100);
    assert!(c.get(&s, key, Accuracy::High).is_pending());
    assert!(c.get(&s, key, Accuracy::Low).is_pending());
    assert_eq!(
        c.len(),
        1,
        "der Auftrag mit der alten Genauigkeit ist verworfen"
    );
    let t = Instant::now();
    while c.busy() {
        assert!(t.elapsed() < Duration::from_secs(10), "bleibt beschäftigt");
        std::thread::sleep(Duration::from_millis(5));
    }
    c.settle();
    assert!(!c.busy());
    assert!(matches!(c.get(&s, key, Accuracy::Low), MassState::Exact(_)));
}

#[test]
fn nearly_zero_mesh_volume_is_not_measurable() {
    // Gleiche Schwelle wie planora-mesh (|V| ≤ 1e-12 → Schwerpunkt im Ursprung): kein „≈“-Wert
    // mit falschem Schwerpunkt, sondern „–“ mit Grund.
    for v in [0.0, 1e-13, -1e-13, 1e-12] {
        let p = planora_mesh::MassProperties {
            volume: v,
            surface_area: 6.0,
            centroid: DVec3::ZERO,
            inertia_cm: planora_math::DMat3::ZERO,
            bbox: (DVec3::ZERO, DVec3::ONE),
            closed: true,
        };
        assert_eq!(
            planora_app::mass_cache::mesh_state(&p),
            MassState::Failed(MassFailure::NotMeasurable),
            "V = {v}"
        );
    }
}

/// P1-21: Ändert sich ein Körper, bleiben die Ergebnisse der anderen; nur der geänderte rechnet
/// neu.
#[test]
fn mass_cache_keeps_results_of_unchanged_bodies() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let (k0, k1) = (key_of(&s, 0), key_of(&s, 1));
    let mut cache = MassCache::default();
    assert!(cache.get(&s, k0, Accuracy::High).is_pending());
    assert!(cache.get(&s, k1, Accuracy::High).is_pending());
    cache.settle();
    s.move_body(1, DVec3::new(30.0, 0.0, 0.0)).unwrap();
    let MassState::Exact(m) = cache.get(&s, k0, Accuracy::High) else {
        panic!("unchanged body must stay exact without recomputing");
    };
    assert!((m.volume - 1000.0).abs() < 1e-6);
    let moved = key_of(&s, 1);
    assert!(cache.get(&s, moved, Accuracy::High).is_pending(), "neu");
    cache.settle();
    let MassState::Exact(m) = cache.get(&s, moved, Accuracy::High) else {
        panic!("moved body must be exact");
    };
    assert!((m.volume - 8000.0).abs() < 1e-6);
}

/// P1-35: Fragt ein Bild einen laufenden Auftrag nicht mehr an (Körper abgewählt), bricht
/// `end_frame` ihn ab und verwirft seinen Eintrag.
#[test]
fn deselected_body_job_is_cancelled() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let (k0, k1) = (key_of(&s, 0), key_of(&s, 1));
    let mut cache = MassCache::default();
    cache.delay = Duration::from_millis(500);
    // Bild 1: Körper 1 gewählt.
    assert!(cache.get(&s, k0, Accuracy::High).is_pending());
    cache.end_frame();
    assert_eq!(cache.len(), 1, "requested in this frame: stays");
    // Bild 2: nur noch Körper 2.
    assert!(cache.get(&s, k1, Accuracy::High).is_pending());
    cache.end_frame();
    assert_eq!(cache.len(), 1, "entry of body 1 is gone");
    let cancelled = MassJobEnd {
        body: k0,
        accuracy: Accuracy::High,
        cancelled: true,
    };
    let t = Instant::now();
    while !cache.job_log().contains(&cancelled) {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "job of body 1 not cancelled: {:?}",
            cache.job_log()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // Körper 2 rechnet weiter und wird fertig.
    cache.settle();
    assert!(matches!(
        cache.get(&s, k1, Accuracy::High),
        MassState::Exact(_)
    ));
    assert!(
        !cache.job_log().iter().any(|e| e.body == k1 && e.cancelled),
        "{:?}",
        cache.job_log()
    );
}

/// P1-24: Der Grund steht als Schlüssel im Ergebnis. Eine offene Schale ist `NotSolid`; nach
/// einem Sprachwechsel zeigt schon das nächste Bild den Text in der neuen Sprache.
#[test]
fn failure_text_follows_the_language() {
    let mut a = App::block("planora-eig-sprache");
    {
        let s = a.state();
        let solid = Arc::make_mut(&mut s.bodies[0].solid);
        let n = solid.faces.len();
        solid.faces.truncate(n - 1);
        // Neuer Körperstand wie nach einer Änderung.
        s.bodies[0].stamp ^= 1;
        s.bodies_revision += 1;
    }
    a.open_for(&[0]);
    let f = a.computed();
    let key = key_of(a.st(), 0);
    let acc = a.st().mass_cache.accuracy;
    let mut cache = std::mem::take(&mut a.state().mass_cache);
    let got = cache.get(a.st(), key, acc);
    a.state().mass_cache = cache;
    assert_eq!(got, MassState::Failed(MassFailure::NotSolid));
    assert!(f.has("Kein geschlossener Körper"), "{:?}", f.all());
    let f = planora_i18n::with_lang(&planora_i18n::english(), || a.settle(1));
    assert!(f.has("Not a closed body"), "{:?}", f.all());
    assert!(!f.has("Kein geschlossener Körper"));
}

/// P5: Abbildung der Fehler des Messkerns auf die Gründe der App.
#[test]
fn mass_errors_map_to_failures() {
    use planora_measure::MassError;
    assert_eq!(
        MassFailure::from_error(MassError::NotMeasurable),
        Some(MassFailure::NotMeasurable)
    );
    assert_eq!(
        MassFailure::from_error(MassError::NotSolid),
        Some(MassFailure::NotSolid)
    );
    assert_eq!(MassFailure::from_error(MassError::Cancelled), None);
    assert_eq!(
        MassFailure::NotMeasurable.text(),
        tr("properties-not-measurable")
    );
}

/// Zylinder r, h, dessen Mantel eine NURBS-Drehfläche vom Grad 8 ist (wie in
/// `curvature_view.rs`): ein Freiformkörper, dessen genaue Hülle nur genähert ist.
fn degree8_cylinder(r: f64, h: f64) -> planora_kernel::Solid {
    use planora_kernel::{AnalyticKernel, Kernel, Surface, UvRect};
    use planora_math::TAU;
    use planora_math::nurbs::{NurbsCurve, NurbsSurface};
    let mut solid = AnalyticKernel::default().make_cylinder(r, h).unwrap();
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec3::new(r, 0.0, 0.0), DVec3::new(r, 0.0, h)],
        vec![1.0, 1.0],
    )
    .unwrap()
    .elevated(8)
    .unwrap();
    let ns = NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    let ((u0, u1), (v0, v1)) = ns.domain();
    let surface = Surface::nurbs(ns, true, false).unwrap();
    let (id, f) = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let p = DVec3::new(r * 0.6, r * 0.8, h * 0.5);
    let (ou, ov) = f.surface.project(p);
    let outward = f.surface.normal(ou, ov) * if f.same_sense { 1.0 } else { -1.0 };
    let (nu, nv) = surface.project(p);
    let same_sense = surface.normal(nu, nv).dot(outward) > 0.0;
    let f = &mut solid.faces[id];
    f.surface = surface;
    f.same_sense = same_sense;
    f.patch = Some(UvRect { u0, u1, v0, v1 });
    solid
}

/// Die Zahlenfelder unter der Überschrift „Position“ (links nach rechts).
fn position_fields(f: &Frame) -> Vec<&Seen> {
    let label = planora_app::properties::position_label();
    let r = f
        .seen
        .iter()
        .rfind(|s| s.text == label)
        .unwrap_or_else(|| panic!("„{label}“ fehlt: {:?}", f.all()))
        .rect;
    let mut v: Vec<&Seen> = f
        .seen
        .iter()
        .filter(|s| s.rect.top() >= r.bottom() - 0.5 && s.rect.top() < r.bottom() + 40.0)
        .collect();
    v.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
    v
}

/// TP 10 Nacharbeit Task 8 (N1, Review Focus 1): Bei einem Freiformkörper ist die genaue Hülle
/// nur genähert. Die Abmessungen tragen „≈ “, die Positionsfelder bleiben ohne Zeichen und
/// eingebbar, und die eingegebene Lage gilt für die (genäherte) genaue Hülle.
#[test]
fn freeform_body_dimensions_show_approx_but_position_does_not() {
    use planora_feature::{NewStepBody, StepShape};
    let mut ws = workspace("props-freeform-extent");
    {
        let tab = ws.active_tab_mut();
        let shape = StepShape::with_solid("NURBS".into(), 1e-6, degree8_cylinder(5.0, 10.0));
        tab.state
            .document
            .add_step_bodies(vec![NewStepBody {
                name: "Body".into(),
                shape: Arc::new(shape),
            }])
            .unwrap();
        tab.state.refresh();
        tab.observe_history(false);
    }
    let mut a = App::with(ws);
    let i = a.st().bodies.len() - 1;
    assert!(!a.st().body_extent(i).unwrap().exact);
    a.state().selected_body = Some(i);
    let f = a.computed();
    // Im Eigenschaftenfeld steht der Wert unter der Beschriftung: der nächste Text.
    let label = tr("props-dimensions");
    let at = f
        .seen
        .iter()
        .rposition(|s| s.text == label)
        .unwrap_or_else(|| panic!("„{label}“ fehlt: {:?}", f.all()));
    let dims = f.seen[at + 1].text.clone();
    assert!(dims.starts_with("≈ "), "{dims}");
    let fields = position_fields(&f);
    assert!(fields.len() >= 3, "{:?}", f.all());
    for s in &fields {
        assert!(!s.text.contains('≈'), "{}", s.text);
    }
    // „Position x“: Klick, alles markieren, 5 eingeben, Enter.
    let x = fields
        .iter()
        .find(|s| s.text.replace(',', ".").parse::<f64>().is_ok())
        .unwrap_or_else(|| panic!("kein Zahlenfeld: {:?}", f.all()))
        .rect
        .center();
    a.click(x);
    a.frame_with(
        vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        Modifiers::NONE,
    );
    a.frame(vec![Event::Text("5".into())]);
    a.frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(3);
    let i = a.st().selected_body.unwrap_or(i);
    let e = a.st().body_extent(i).unwrap();
    assert!((e.min.x - 5.0).abs() < 1e-9, "min {:?}", e.min);
}
