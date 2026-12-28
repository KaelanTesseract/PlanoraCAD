//! Querschnittanalyse 10c, Task 8: Befehl „Querschnittanalyse …“ (Prüfen), Fenster mit Ebenenfeld,
//! Abstand, Winkel, Umkehren, Schnittfarbe und Schraffur, Ziehgriffe (Pfeil, Drehbogen), Vorschau
//! und genau ein Rückgängig-Schritt. Echte Zeiger- und Tastenereignisse bei 1920 × 1080: die
//! ganze App für Menü und Rückgängig, ein Gerüst aus Fenster und Ansicht für die Griffe.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::{Action, Binding, KeyChord, Keymap, SetResult};
use planora_app::plane_dialog::PlaneClick;
use planora_app::plane_grip::{self, GripShape};
use planora_app::section_analysis::{self, SectionDialog, SectionField};
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_feature::planes::PlaneBase;
use planora_feature::{AnalysisKind, SECTION_DEFAULT_GRAY, SectionColor, SectionDef};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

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

/// Ein Würfel 20 mm im Ursprung.
fn cube(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(20.0)).unwrap();
    tab.observe_history(false);
}

/// Schräg von vorn oben, der Würfel links im Bild: die Mitte gehört dem Fenster.
fn aim(s: &mut AppState) {
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(-140.0, 60.0, 0.0),
        400.0,
        0.6,
        0.5,
    );
    s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
    s.fit_pending = false;
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn esc() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn xy() -> PlaneClick {
    PlaneClick::Standard(planora_app::state::StandardPlane::XY)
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
    fn new(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        cube(&mut ws);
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

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true)]);
        self.frame(vec![button(at, false)]);
        self.settle(3);
    }

    /// Wartet, bis kein Schnittauftrag mehr läuft oder aussteht. Er rechnet im Hintergrund mit
    /// echter Uhrzeit: Verschwindet der Hinweis „Genaue Kontur wird berechnet …“ zwischen Suchen und
    /// Klicken, rutschen die Knöpfe darunter hoch und der Klick geht daneben.
    fn wait_section_jobs(&mut self) {
        for _ in 0..500 {
            self.state().section_cache.settle();
            self.settle(1);
            if !self.st().section_cache.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("Schnittauftrag wird nicht fertig");
    }

    fn click_text(&mut self, text: &str) {
        self.wait_section_jobs();
        let at = self.settle(2).at(text);
        self.click(at);
    }

    fn analyses(&self) -> Vec<planora_feature::Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn dialog(&self) -> Option<&SectionDialog> {
        self.app.ws().active_tab().section_dialog.as_ref()
    }

    fn open_via_menu(&mut self) -> Frame {
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-section"));
        self.settle(2)
    }

    /// Wählt die Grundebene XY wie ein Klick im Ordner „Ursprung“.
    fn pick_xy(&mut self) {
        self.settle(2);
        self.state()
            .plane_pick
            .as_mut()
            .expect("Wahlmodus des Fensters")
            .clicked = Some(xy());
        self.settle(3);
    }
}

#[test]
fn ok_creates_one_undo_step_named_section_analysis_add() {
    let mut a = App::new("planora-querschnitt-ok");
    let steps = a.steps();
    let f = a.open_via_menu();
    assert!(f.has(&tr("section-title")), "{:?}", f.all());
    assert!(a.analyses().is_empty(), "noch nichts angelegt");
    // Ohne Ebene ist OK gesperrt: ein Klick auf OK legt nichts an.
    a.click_text(&tr("common-ok"));
    assert!(a.analyses().is_empty() && a.dialog().is_some());
    a.pick_xy();
    assert!(
        a.st().section_live.is_some(),
        "Vorschau sofort bei der Wahl"
    );
    a.click_text(&tr("common-ok"));
    assert!(a.dialog().is_none(), "Fenster zu");
    assert!(a.st().section_live.is_none() && a.st().plane_pick.is_none());
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Querschnitt1");
    let AnalysisKind::Section(def) = &list[0].kind else {
        panic!("{:?}", list[0].kind)
    };
    assert_eq!(def.offset_mm, 0.0);
    assert_eq!(def.angle_deg, 0.0);
    assert!(!def.flipped);
    assert_eq!(def.color, SectionColor::FromBody);
    assert!(def.hatch);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(
        a.app.ws().active_tab().undo_label().as_deref(),
        Some("Querschnittanalyse anlegen")
    );
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
}

#[test]
fn cancel_and_esc_leave_nothing() {
    let mut a = App::new("planora-querschnitt-abbruch");
    let steps = a.steps();
    a.open_via_menu();
    a.pick_xy();
    assert!(a.st().section_live.is_some());
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog().is_none());
    assert!(a.st().section_live.is_none(), "Vorschau weg");
    assert!(a.st().plane_pick.is_none(), "Wahlmodus beendet");
    assert!(a.analyses().is_empty());
    assert_eq!(a.steps(), steps);
    // Esc ohne Griff im Zug: wie Abbrechen.
    a.open_via_menu();
    a.pick_xy();
    a.frame(vec![esc()]);
    a.settle(3);
    assert!(a.dialog().is_none());
    assert!(a.st().section_live.is_none() && a.st().plane_pick.is_none());
    assert!(a.analyses().is_empty());
    assert_eq!(a.steps(), steps);
}

#[test]
fn custom_color_defaults_to_light_gray() {
    let mut a = App::new("planora-querschnitt-farbe");
    a.open_via_menu();
    assert_eq!(a.dialog().unwrap().color, SectionColor::FromBody);
    a.click_text(&tr("section-color-custom"));
    assert_eq!(
        a.dialog().unwrap().color,
        SectionColor::Custom(SECTION_DEFAULT_GRAY)
    );
    a.click_text(&tr("section-color-from-body"));
    assert_eq!(a.dialog().unwrap().color, SectionColor::FromBody);
}

#[test]
fn flip_button_switches_side() {
    let mut a = App::new("planora-querschnitt-umkehren");
    a.open_via_menu();
    a.pick_xy();
    assert!(!a.dialog().unwrap().flipped);
    a.click_text(&tr("section-flip"));
    assert!(a.dialog().unwrap().flipped);
    assert!(a.st().section_live.as_ref().unwrap().def.flipped);
    a.click_text(&tr("section-flip"));
    assert!(!a.dialog().unwrap().flipped);
    a.click_text(&tr("section-hatch"));
    assert!(!a.dialog().unwrap().hatch);
    assert!(!a.st().section_live.as_ref().unwrap().def.hatch);
}

#[test]
fn edit_existing_keeps_name_and_id() {
    let mut a = App::new("planora-querschnitt-bearbeiten");
    let id = a
        .state()
        .document
        .add_section(SectionDef::new(PlaneBase::Standard(
            planora_app::state::StandardPlane::XY,
        )));
    assert_ne!(id, 0);
    a.app.ws_mut().active_tab_mut().observe_history(false);
    let steps = a.steps();
    // Der Browser meldet den Wunsch, der Arbeitsbereich öffnet das Fenster mit den Werten.
    a.state().section_edit_request = Some(id);
    a.settle(3);
    let d = a.dialog().expect("Fenster zum Bearbeiten");
    assert_eq!(d.editing, Some(id));
    assert_eq!(d.offset.text, "0");
    // Neuer Abstand per Tastatur ins Feld, dann OK.
    a.app
        .ws_mut()
        .active_tab_mut()
        .section_dialog
        .as_mut()
        .unwrap()
        .offset
        .text = "7,5".into();
    a.settle(2);
    a.click_text(&tr("common-ok"));
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, id);
    assert_eq!(list[0].name, "Querschnitt1");
    let AnalysisKind::Section(def) = &list[0].kind else {
        panic!()
    };
    assert_eq!(def.offset_mm, 7.5);
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(
        a.app.ws().active_tab().undo_label().as_deref(),
        Some("Querschnittanalyse bearbeiten")
    );
}

#[test]
fn angle_field_rejects_over_180_and_shows_error() {
    let mut a = App::new("planora-querschnitt-winkel");
    a.open_via_menu();
    a.pick_xy();
    let set = |a: &mut App, text: &str| {
        a.app
            .ws_mut()
            .active_tab_mut()
            .section_dialog
            .as_mut()
            .unwrap()
            .angle
            .text = text.into();
    };
    set(&mut a, "200");
    let f = a.settle(3);
    let msg = tr("section-angle-range");
    assert!(
        f.seen.iter().any(|s| s.text.contains(&msg)),
        "Fehler sichtbar: {:?}",
        f.all()
    );
    // OK ist gesperrt: nichts wird angelegt.
    a.click_text(&tr("common-ok"));
    assert!(a.analyses().is_empty() && a.dialog().is_some());
    set(&mut a, "-180");
    let f = a.settle(3);
    assert!(!f.seen.iter().any(|s| s.text.contains(&msg)));
    a.click_text(&tr("common-ok"));
    let AnalysisKind::Section(def) = &a.analyses()[0].kind else {
        panic!()
    };
    assert_eq!(def.angle_deg, -180.0);
}

// ---------------------------------------------------------------------------------------------
// Menü, Taste, Fensterschlüssel, Texte
// ---------------------------------------------------------------------------------------------

#[test]
fn no_default_key_but_assignable() {
    let mut km = Keymap::defaults();
    assert!(
        planora_app::keymap::shortcut_hint(&km, Action::SectionAnalysis).is_empty(),
        "ohne Standardtaste"
    );
    assert_eq!(Action::SectionAnalysis.id(), "pruefen.querschnitt");
    let b = Binding::Key(KeyChord {
        key: Key::F9,
        ctrl: false,
        shift: false,
        alt: false,
    });
    assert_eq!(km.set(Action::SectionAnalysis, 0, b), SetResult::Ok);
    assert_eq!(km.bindings(Action::SectionAnalysis), &[b]);
}

#[test]
fn dock_key_is_registered() {
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"section_analysis"));
}

/// Beschriftung, Höhe und Sperre der Einträge des Menüs „Prüfen“.
fn inspect_entries(ws: &mut Workspace) -> Vec<(String, f32, bool)> {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let mut tops = Vec::new();
    let mut disabled = Vec::new();
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| planora_app::app::inspect_menu(ui, ws));
        tops = scan(&out)
            .into_iter()
            .map(|s| (s.text, s.rect.top()))
            .collect();
        if let Some(u) = out.platform_output.accesskit_update.take() {
            disabled = u
                .nodes
                .iter()
                .filter_map(|(_, n)| n.label().map(|l| (l.to_string(), n.is_disabled())))
                .collect();
        }
        out.drop_without_applying_deltas();
    }
    tops.into_iter()
        .map(|(t, y)| {
            let off = disabled
                .iter()
                .find(|(l, _)| l.contains(t.as_str()))
                .is_some_and(|(_, d)| *d);
            (t, y, off)
        })
        .collect()
}

fn entry(list: &[(String, f32, bool)], text: &str) -> (f32, bool) {
    list.iter()
        .find(|(t, ..)| t == text)
        .map(|(_, y, d)| (*y, *d))
        .unwrap_or_else(|| panic!("Eintrag „{text}“ fehlt: {list:?}"))
}

#[test]
fn menu_entry_sits_between_measure_and_center_of_mass() {
    let mut ws = workspace("planora-querschnitt-menue");
    cube(&mut ws);
    let list = inspect_entries(&mut ws);
    let measure = entry(&list, &tr("menu-inspect-measure")).0;
    let section = entry(&list, &tr("menu-inspect-section")).0;
    let com = entry(&list, &tr("menu-inspect-center-of-mass")).0;
    assert!(measure < section && section < com, "{list:?}");
}

#[test]
fn menu_entry_disabled_in_drawing_and_old_versions() {
    let mut ws = workspace("planora-querschnitt-menue-alt");
    cube(&mut ws);
    let label = tr("menu-inspect-section");
    let com = tr("menu-inspect-center-of-mass");
    let list = inspect_entries(&mut ws);
    assert!(!entry(&list, &label).1, "frei");
    // Alte Version: gesperrt wie „Schwerpunkt …“.
    ws.active_tab_mut().read_only = true;
    let list = inspect_entries(&mut ws);
    assert!(entry(&list, &label).1 && entry(&list, &com).1, "{list:?}");
    commands::run_action(&mut ws, Action::SectionAnalysis);
    assert!(ws.active_tab().section_dialog.is_none());
    // Zeichnung: ebenfalls gesperrt.
    ws.active_tab_mut().read_only = false;
    ws.active_tab_mut().state.drawing_ui.area =
        planora_app::drawing_state::WorkArea::Drawing(planora_drawing::DrawingId(1));
    let list = inspect_entries(&mut ws);
    assert!(entry(&list, &label).1, "{list:?}");
    commands::run_action(&mut ws, Action::SectionAnalysis);
    assert!(ws.active_tab().section_dialog.is_none());
}

#[test]
fn new_texts_exist_in_de_and_en() {
    let keys = [
        "menu-inspect-section",
        "action-section-analysis",
        "section-title",
        "section-plane",
        "section-pick-plane",
        "section-offset",
        "section-angle",
        "section-angle-range",
        "section-flip",
        "section-color",
        "section-color-from-body",
        "section-color-custom",
        "section-hatch",
        "undo-section-add",
        "undo-section-edit",
    ];
    for lang in [planora_i18n::german(), planora_i18n::english()] {
        planora_i18n::with_lang(&lang, || {
            for k in keys {
                assert_ne!(planora_i18n::t(k), k, "{k} fehlt");
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Vorauswahl und Griffe)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl Rig {
    fn new(prefix: &str) -> Rig {
        let mut ws = workspace(prefix);
        cube(&mut ws);
        aim(&mut ws.active_tab_mut().state);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig { ctx, ws, time: 0.0 }
    }

    /// Fenster offen, Ebene XY gewählt, Bild ruhig.
    fn with_plane(prefix: &str) -> Rig {
        let mut r = Rig::new(prefix);
        section_analysis::open(&mut r.ws);
        r.frame(vec![]);
        r.pick(xy());
        r
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.ws.active_tab().state
    }

    fn dialog(&self) -> Option<&SectionDialog> {
        self.ws.active_tab().section_dialog.as_ref()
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
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
            section_analysis::show_in_ws(ui.ctx(), ws);
        });
        let seen = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn pick(&mut self, click: PlaneClick) {
        self.frame(vec![]);
        self.state().plane_pick.as_mut().expect("Wahlmodus").clicked = Some(click);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn grip_at(&self) -> Pos2 {
        let p = plane_grip::grip_point(self.st(), SCREEN).expect("Griff im Bild");
        assert!(
            p.x < 600.0 && SCREEN.contains(p),
            "Griff frei neben dem Fenster: {p:?}"
        );
        p
    }

    fn grip(&self) -> GripShape {
        self.st()
            .plane_pick
            .and_then(|p| p.grip)
            .expect("Griff")
            .shape
    }

    fn second_at(&self) -> Pos2 {
        let p = plane_grip::second_grip_point(self.st(), SCREEN).expect("zweiter Griff im Bild");
        assert!(SCREEN.contains(p), "Drehgriff im Bild: {p:?}");
        p
    }

    fn second(&self) -> GripShape {
        self.st()
            .plane_pick
            .and_then(|p| p.second)
            .expect("zweiter Griff")
            .shape
    }

    fn press(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![]);
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }

    fn live(&self) -> SectionDef {
        self.st().section_live.clone().expect("Vorschau").def
    }
}

#[test]
fn preselect_takes_planar_face() {
    let mut ws = workspace("planora-querschnitt-vorauswahl");
    cube(&mut ws);
    // Ohne Auswahl ist das Ebenenfeld leer.
    section_analysis::open(&mut ws);
    assert!(
        ws.active_tab()
            .section_dialog
            .as_ref()
            .unwrap()
            .base
            .is_none()
    );
    ws.active_tab_mut().section_dialog = None;
    ws.active_tab_mut().state.plane_pick = None;
    // Eine gewählte ebene Fläche wird übernommen.
    let state = &mut ws.active_tab_mut().state;
    let solid = &state.bodies[0].solid;
    let face = solid
        .faces
        .iter()
        .find(|(id, _)| planora_sketch::plane_of_face(solid, *id).is_some())
        .map(|(id, _)| id)
        .expect("ebene Fläche");
    state
        .selection
        .set_single(Some(Pick::Face(planora_render::FaceRef { body: 0, face })));
    section_analysis::open(&mut ws);
    let d = ws.active_tab().section_dialog.as_ref().unwrap();
    assert!(matches!(d.base, Some(PlaneBase::Face(_))), "{:?}", d.base);
    assert!(
        ws.active_tab().state.section_live.is_some(),
        "Vorschau gleich beim Öffnen"
    );
}

#[test]
fn drag_distance_grip_updates_field_and_preview_without_job() {
    let mut r = Rig::with_plane("planora-querschnitt-ziehen");
    let GripShape::Distance { dir, value, .. } = r.grip() else {
        panic!("Pfeil für den Abstand erwartet")
    };
    assert_eq!(value, 0.0);
    assert!((dir - DVec3::Z).length() < 1e-9, "entlang der Normale");
    let before = r.st().section_cache.started;
    let p = r.grip_at();
    r.press(p);
    assert!(r.st().plane_pick.unwrap().grip.unwrap().drag.is_some());
    r.move_to(p - vec2(0.0, 40.0));
    r.move_to(p - vec2(0.0, 50.0));
    let text = r.dialog().unwrap().offset.text.clone();
    assert_ne!(text, "0", "Feld folgt dem Zug");
    let v = r.live().offset_mm;
    assert!(v > 1.0 && v < 19.0, "Vorschau folgt: {v}");
    assert_eq!((v * 100.0).round() / 100.0, v, "auf 0,01 mm gerundet");
    assert_eq!(
        r.st().section_cache.started,
        before,
        "kein Kernel-Auftrag während des Ziehens"
    );
    r.release(p - vec2(0.0, 50.0));
    r.frame(vec![]);
    assert_eq!(
        r.st().section_cache.started,
        before + 1,
        "gleich nach dem Loslassen startet einer"
    );
    assert_eq!(r.live().offset_mm, v, "Loslassen behält den Wert");
}

#[test]
fn both_grips_are_shown() {
    let mut r = Rig::with_plane("planora-querschnitt-griff");
    assert!(matches!(r.grip(), GripShape::Distance { .. }));
    assert!(matches!(r.second(), GripShape::Angle { .. }));
    // Das aktive Feld ändert daran nichts.
    r.ws.active_tab_mut()
        .section_dialog
        .as_mut()
        .unwrap()
        .active = SectionField::Angle;
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(matches!(r.grip(), GripShape::Distance { .. }));
    assert!(matches!(r.second(), GripShape::Angle { .. }));
}

#[test]
fn dragging_the_angle_grip_changes_only_the_angle() {
    let mut r = Rig::with_plane("planora-querschnitt-winkelgriff");
    let p = r.second_at();
    r.press(p);
    assert!(r.st().plane_pick.unwrap().second.unwrap().drag.is_some());
    assert!(r.st().plane_pick.unwrap().grip.unwrap().drag.is_none());
    r.move_to(p + vec2(0.0, 60.0));
    r.move_to(p + vec2(0.0, 90.0));
    let a = r.live().angle_deg;
    assert!(a.abs() > 1.0, "{a}");
    assert_eq!((a * 10.0).round() / 10.0, a, "auf 0,1 Grad gerundet");
    assert_eq!(r.live().offset_mm, 0.0, "der Abstand bleibt");
    r.release(p + vec2(0.0, 90.0));
    // Der Pfeil ändert nur den Abstand.
    let angle = r.live().angle_deg;
    let q = r.grip_at();
    r.press(q);
    r.move_to(q - vec2(0.0, 40.0));
    r.move_to(q - vec2(0.0, 50.0));
    assert!(r.live().offset_mm.abs() > 1.0, "{}", r.live().offset_mm);
    assert_eq!(r.live().angle_deg, angle, "der Winkel bleibt");
    r.release(q - vec2(0.0, 50.0));
}

#[test]
fn only_the_grip_under_the_pointer_is_hot() {
    let mut r = Rig::with_plane("planora-querschnitt-heiss");
    let p = r.second_at();
    r.frame(vec![Event::PointerMoved(p)]);
    r.frame(vec![]);
    let pick = r.st().plane_pick.unwrap();
    assert!(pick.second.unwrap().hot && !pick.grip.unwrap().hot);
    let q = r.grip_at();
    r.frame(vec![Event::PointerMoved(q)]);
    r.frame(vec![]);
    let pick = r.st().plane_pick.unwrap();
    assert!(pick.grip.unwrap().hot && !pick.second.unwrap().hot);
}

#[test]
fn esc_goes_to_grip_first() {
    let mut r = Rig::with_plane("planora-querschnitt-esc");
    let p = r.grip_at();
    r.press(p);
    r.move_to(p - vec2(0.0, 120.0));
    assert!(r.live().offset_mm > 5.0);
    r.frame(vec![esc()]);
    r.frame(vec![]);
    assert!(r.dialog().is_some(), "das Fenster bleibt offen");
    assert_eq!(r.live().offset_mm, 0.0, "der Zug ist zurück");
    assert!(r.st().plane_pick.unwrap().grip.unwrap().drag.is_none());
    // Ohne Zug schließt Esc das Fenster ohne Rest.
    r.release(p - vec2(0.0, 120.0));
    // Auch der Zug am Drehgriff geht mit Esc erst zurück, ohne das Fenster zu schließen.
    let q = r.second_at();
    r.press(q);
    r.move_to(q + vec2(0.0, 90.0));
    assert!(r.live().angle_deg.abs() > 1.0);
    r.frame(vec![esc()]);
    r.frame(vec![]);
    assert!(r.dialog().is_some(), "das Fenster bleibt offen");
    assert_eq!(r.live().angle_deg, 0.0, "der Zug am Bogen ist zurück");
    assert!(r.st().plane_pick.unwrap().second.unwrap().drag.is_none());
    r.release(q + vec2(0.0, 90.0));
    r.frame(vec![esc()]);
    r.frame(vec![]);
    assert!(r.dialog().is_none());
    assert!(r.st().section_live.is_none() && r.st().plane_pick.is_none());
}

/// Fußzeile wie im Schwerpunkt-Fenster: OK ganz rechts, Abbrechen links davon, beide auf einer
/// Zeile und rechtsbündig (OK rechts von allen Feldbeschriftungen und vom Umkehren-Knopf).
#[test]
fn footer_buttons_are_right_aligned_with_ok_rightmost() {
    let mut a = App::new("planora-querschnitt-fuss");
    let f = a.open_via_menu();
    let rect = |t: &str| {
        f.seen
            .iter()
            .filter(|s| s.text == t)
            .max_by(|x, y| x.rect.top().total_cmp(&y.rect.top()))
            .map(|s| s.rect)
            .unwrap_or_else(|| panic!("„{t}“ fehlt: {:?}", f.all()))
    };
    let (ok, cancel) = (rect(&tr("common-ok")), rect(&tr("common-cancel")));
    assert!(ok.left() > cancel.right(), "OK rechts von Abbrechen");
    assert!(
        (ok.center().y - cancel.center().y).abs() < 2.0,
        "eine Zeile"
    );
    let flip = rect(&tr("section-flip"));
    assert!(ok.right() > flip.right(), "rechtsbündig: {ok:?} {flip:?}");
}

#[test]
fn editing_section_with_missing_plane_shows_hint_and_disables_ok() {
    let mut a = App::new("planora-querschnitt-ebene-fehlt");
    let top = {
        let s = a.st();
        let solid = &s.bodies[0].solid;
        let (id, _) = solid
            .faces
            .iter()
            .find(|(f, _)| {
                planora_sketch::plane_of_face(solid, *f)
                    .is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
            })
            .expect("Fläche fehlt");
        planora_feature::FaceRef::from_face(solid, id, &s.kernel.tolerance).unwrap()
    };
    let id = a
        .state()
        .document
        .add_section(SectionDef::new(PlaneBase::Face(top)));
    a.app.ws_mut().active_tab_mut().observe_history(false);
    // Der Körper fällt weg, mit ihm die Bezugsfläche.
    let feature = a.st().document.features()[0].id;
    a.state().delete_feature(feature).unwrap();
    a.app.ws_mut().active_tab_mut().observe_history(false);
    a.settle(3);
    let steps = a.steps();
    a.state().section_edit_request = Some(id);
    let f = a.settle(3);
    assert!(a.dialog().is_some(), "Fenster zum Bearbeiten");
    assert!(
        f.has(&tr("section-base-invalid")),
        "Hinweis sichtbar: {:?}",
        f.seen.iter().map(|s| s.text.clone()).collect::<Vec<_>>()
    );
    // OK ist gesperrt: der Klick ändert nichts, das Fenster bleibt.
    a.click_text(&tr("common-ok"));
    assert!(a.dialog().is_some(), "Fenster bleibt offen");
    assert_eq!(a.steps(), steps, "kein Schritt");
}

// ---- Handtest: Drehpunkt und Griffe in der Flächenmitte ---------------------------------------

/// Die Deckfläche (Normale +z) des Würfels als Klick und ihre Mitte.
fn top_face_click(s: &AppState) -> (PlaneClick, DVec3) {
    let solid = &s.bodies[0].solid;
    let (face, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .expect("Deckfläche");
    let (lo, hi) = s.bodies[0].bounds;
    let centre = DVec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, hi.z);
    (
        PlaneClick::View(Pick::Face(planora_render::FaceRef { body: 0, face })),
        centre,
    )
}

#[test]
fn face_section_grips_and_pivot_sit_at_face_centre() {
    let mut r = Rig::new("planora-querschnitt-drehpunkt");
    section_analysis::open(&mut r.ws);
    r.frame(vec![]);
    let (click, centre) = top_face_click(r.st());
    r.pick(click);
    {
        let d = r.ws.active_tab_mut().section_dialog.as_mut().unwrap();
        d.offset.text = "-10".into();
        d.angle.text = "30".into();
    }
    r.frame(vec![]);
    r.frame(vec![]);
    let pivot = centre - DVec3::Z * 10.0;
    let a = r.st().active_section().expect("Vorschau schneidet");
    assert!(
        (a.frame.origin - pivot).length() < 1e-6,
        "Drehpunkt {} statt {pivot}",
        a.frame.origin
    );
    assert!((pivot - a.frame.origin).dot(a.frame.z).abs() < 1e-6);
    let GripShape::Distance { at, .. } = r.grip() else {
        panic!("Pfeil erwartet")
    };
    assert!((at - pivot).length() < 1e-6, "Pfeil bei {at}");
    let GripShape::Angle { center, .. } = r.second() else {
        panic!("Bogen erwartet")
    };
    assert!((center - pivot).length() < 1e-6, "Bogen um {center}");
}

#[test]
fn origin_plane_section_grip_stays_at_origin() {
    let mut r = Rig::with_plane("planora-querschnitt-drehpunkt-xy");
    let a = r.st().active_section().expect("Vorschau");
    assert!(a.frame.origin.length() < 1e-9, "{}", a.frame.origin);
    let GripShape::Distance { at, .. } = r.grip() else {
        panic!("Pfeil erwartet")
    };
    // Grundebene: die Mitte des Ebenen-Rechtecks liegt im Ursprung.
    assert!(at.length() < 1e-6, "{at}");
    r.frame(vec![]);
}

/// Die Einheit wechselt bei offenem Fenster: Abstand und Winkel bleiben, die Texte folgen.
#[test]
fn changing_the_unit_keeps_the_offset() {
    let mut r = Rig::new("planora-querschnitt-einheit");
    section_analysis::open(&mut r.ws);
    r.frame(vec![]);
    let (click, _) = top_face_click(r.st());
    r.pick(click);
    {
        let d = r.ws.active_tab_mut().section_dialog.as_mut().unwrap();
        d.offset.text = "-10".into();
        d.angle.text = "30".into();
    }
    r.frame(vec![]);
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        r.frame(vec![]);
        r.frame(vec![]);
        let tab = r.ws.active_tab_mut();
        let d = tab.section_dialog.as_ref().unwrap();
        let def = d.definition(&tab.state).unwrap();
        assert!((def.offset_mm + 10.0).abs() < 1e-6, "{}", def.offset_mm);
        assert_eq!(def.angle_deg, 30.0);
    });
}

/// M-A7: Die Knöpfe bleiben an ihrer Stelle, ob der Hinweis „Genaue Kontur wird berechnet …“
/// steht oder nicht (er belegt immer eine Zeile).
#[test]
fn buttons_do_not_jump_when_the_contour_hint_disappears() {
    let mut a = App::new("planora-querschnitt-knoepfe");
    a.open_via_menu();
    a.settle(3);
    a.state()
        .plane_pick
        .as_mut()
        .expect("Wahlmodus des Fensters")
        .clicked = Some(xy());
    let ok = tr("common-ok");
    let (mut with_hint, mut without_hint) = (Vec::new(), Vec::new());
    for i in 1..=400 {
        // Unter Last ist die Kontur manchmal schon im selben Bild fertig: dann noch einmal rechnen.
        if i % 20 == 0 && with_hint.is_empty() {
            a.state().section_cache = Default::default();
        }
        let f = a.frame(vec![]);
        let y = f.at(&ok).y;
        if a.st().section_cache.hint().is_some() {
            with_hint.push(y);
        } else {
            without_hint.push(y);
        }
        if !with_hint.is_empty() && without_hint.len() > 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(!with_hint.is_empty(), "der Hinweis war nie zu sehen");
    let want = without_hint[without_hint.len() - 1];
    for y in with_hint.iter().chain(&without_hint) {
        assert!((y - want).abs() < 0.5, "OK springt: {y} statt {want}");
    }
}
