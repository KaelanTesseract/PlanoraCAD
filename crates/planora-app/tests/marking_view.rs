//! Markierungsmenü in der Ansicht (TP 8 E3 Task 9, Spec §5.1–§5.6, §10): Rechtsklick öffnet Rad und
//! Liste statt abzubrechen, Rechtszug wählt einen Platz ohne die Auswahl zu ändern, graue Plätze
//! melden ihren Grund, Randlage, Schließen bei Esc, Klick daneben, Tabwechsel, neuem Fenster und
//! verschwundenem Ziel. Rohereignisse je Bild gegen die Ansicht; der Arbeitsbereich führt die
//! Befehle danach aus wie in der App (`serve_menu_commands`).

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::commands;
use planora_app::keymap::{Action, Binding, Gesture, Keymap, MouseButton, mouse};
use planora_app::marking_menu::view::{self, layout};
use planora_app::marking_menu::{Slot, Wheel};
use planora_app::nav_tool::NavTool;
use planora_app::plane_dialog::PlaneClick;
use planora_app::sketch_state::Tool;
use planora_app::state::{AppState, PendingPick};
use planora_app::workspace::Workspace;
use planora_app::{command_box, fonts, viewport};
use planora_feature::{
    CanvasBase, CanvasFeature, CanvasImage, FeatureId, SketchPlane, StandardPlane, image_hash,
};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;
use std::sync::Arc;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1400.0, 900.0),
};
const NONE: Modifiers = Modifiers::NONE;

fn de() {
    planora_i18n::set_global(planora_i18n::german());
}

fn ws() -> Workspace {
    de();
    let root = common::temp_root("planora-marking-view");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.json");
    w
}

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    km: Keymap,
    time: f64,
    /// Ist ein Fenster offen (wie `PlanoraApp::windows_open`)?
    windows: bool,
    /// Die Texte des letzten Bilds (mit Lage und Ausschnitt).
    seen: Vec<common::Seen>,
}

impl Rig {
    fn new(ws: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut r = Rig {
            ctx,
            ws,
            km: Keymap::defaults(),
            time: 0.0,
            windows: false,
            seen: Vec::new(),
        };
        r.idle(3);
        r
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    /// Ein Bild wie in der App: Menü und Box schließen bei Tabwechsel und neuem Fenster, Esc des
    /// Menüs vor allem anderen, laufender Befehl, Ansicht; danach führt der Arbeitsbereich die
    /// Befehle aus und schreibt den Verlauf fort.
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        let km = &self.km;
        let windows = self.windows;
        let out = self.ctx.run_ui(raw, |ui| {
            mouse::set_current(ui.ctx(), km);
            view::close_on_change(ws, windows);
            view::take_escape(ui.ctx(), &mut ws.active_tab_mut().state);
            let _ = command_box::show(ui.ctx(), ws, windows);
            ws.active_tab_mut().state.begin_running_frame(ui.ctx());
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
            ws.active_tab_mut().state.end_running_frame(ui.ctx());
        });
        let down = self.ctx.input(|i| i.pointer.any_down());
        self.seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        self.ws.serve_menu_commands();
        self.ws.observe_history(down);
    }

    fn idle(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn button(&mut self, b: PointerButton, at: Pos2, down: bool) {
        self.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: b,
                pressed: down,
                modifiers: NONE,
            },
        ]);
    }

    fn click(&mut self, b: PointerButton, at: Pos2) {
        self.button(b, at, true);
        self.button(b, at, false);
        self.idle(2);
    }

    fn right_click(&mut self, at: Pos2) {
        self.click(PointerButton::Secondary, at);
    }

    /// Rechtszug von `from` über die Punkte `via` (je einige Bilder), Loslassen am letzten.
    fn right_drag(&mut self, from: Pos2, via: &[Pos2]) {
        self.button(PointerButton::Secondary, from, true);
        let mut last = from;
        for &to in via {
            for i in 1..=4 {
                let p = last + (to - last) * (i as f32 / 4.0);
                self.frame(vec![Event::PointerMoved(p)]);
            }
            last = to;
        }
        self.button(PointerButton::Secondary, last, false);
        self.idle(3);
    }

    fn key(&mut self, k: Key) {
        self.frame(vec![Event::Key {
            key: k,
            physical_key: Some(k),
            pressed: true,
            repeat: false,
            modifiers: NONE,
        }]);
        self.idle(1);
    }

    fn open(&mut self) -> bool {
        self.st().marking.as_ref().is_some_and(|m| m.is_open())
    }

    fn steps(&self) -> usize {
        self.ws.active_tab().history().undo_len()
    }

    /// Bildschirmort des Weltpunkts `p` im aktiven Fenster.
    fn screen(&mut self, p: DVec3) -> Pos2 {
        let pane = self.st().panes().active();
        let q = pane
            .camera
            .project(
                p.as_vec3(),
                glam::Vec2::new(pane.rect.width(), pane.rect.height()),
            )
            .expect("im Bild");
        pane.rect.min + vec2(q.x, q.y)
    }

    fn view_rect(&mut self) -> Rect {
        self.st().panes().active().rect
    }
}

/// Ein Quader 100 mm, Blick von der Startansicht.
fn model() -> Rig {
    let mut w = ws();
    let st = &mut w.active_tab_mut().state;
    st.create_box(DVec3::splat(100.0)).unwrap();
    st.camera_mut().home();
    let mut r = Rig::new(w);
    r.idle(2);
    r
}

/// Mitte des Quaders 0 auf dem Bildschirm.
fn body_center(r: &mut Rig) -> Pos2 {
    r.screen(DVec3::splat(50.0))
}

/// Eine Stelle ohne Körper (links oben).
fn empty_spot(r: &mut Rig) -> Pos2 {
    r.view_rect().min + vec2(60.0, 60.0)
}

/// Offene Skizze auf XY mit dem Linienwerkzeug.
fn sketch_with_line_tool() -> Rig {
    let mut w = ws();
    let st = &mut w.active_tab_mut().state;
    let id = st
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    st.open_sketch(id).unwrap();
    let mut r = Rig::new(w);
    commands::run_action(&mut r.ws, Action::SketchLine);
    r.idle(3);
    r
}

fn tool(r: &mut Rig) -> Tool {
    r.st().sketch_session.as_ref().unwrap().tool
}

fn points(r: &mut Rig) -> usize {
    r.st().session_sketch().unwrap().points().count()
}

fn curves(r: &mut Rig) -> usize {
    r.st().session_sketch().unwrap().curves().count()
}

fn center(r: &mut Rig) -> Pos2 {
    r.view_rect().center()
}

// ---- Rechtsklick öffnet das Rad statt abzubrechen ----------------------------------------------

#[test]
fn right_click_opens_wheel_instead_of_cancel() {
    // Skizzenlinie halb gezeichnet.
    let mut r = sketch_with_line_tool();
    let c = center(&mut r);
    r.click(PointerButton::Primary, c);
    r.click(PointerButton::Primary, c + vec2(80.0, 0.0));
    r.idle(2);
    let (p0, c0) = (points(&mut r), curves(&mut r));
    assert!(c0 >= 1, "eine Linie gezeichnet");
    r.right_click(c + vec2(150.0, 60.0));
    assert!(r.open(), "Linie: Rad offen");
    assert_eq!(tool(&mut r), Tool::Line, "Linie läuft weiter");
    assert_eq!(
        (points(&mut r), curves(&mut r)),
        (p0, c0),
        "nichts zurückgenommen"
    );
    // Laufendes Werkzeug: die Liste zeigt nur OK und Abbrechen.
    let m = r.st().marking.clone().unwrap();
    let list = m.list.clone().expect("Liste vom Arbeitsbereich");
    assert_eq!(
        list,
        vec![
            planora_app::marking_menu::list::ListItem::Action(Action::MarkingOk),
            planora_app::marking_menu::list::ListItem::Action(Action::MarkingCancel)
        ]
    );

    // Wahlmodus „Skizze erstellen“.
    let mut r = model();
    commands::run_action(&mut r.ws, Action::CreateSketch);
    r.idle(2);
    assert!(matches!(r.st().pending_pick, Some(PendingPick::NewSketch)));
    let e = empty_spot(&mut r);
    r.right_click(e);
    assert!(r.open(), "Wahlmodus: Rad offen");
    assert!(
        matches!(r.st().pending_pick, Some(PendingPick::NewSketch)),
        "Wahlmodus läuft weiter"
    );

    // Orbit-Werkzeug.
    let mut r = model();
    r.st().start_nav_tool(NavTool::Orbit);
    let e = empty_spot(&mut r);
    r.right_click(e);
    assert!(r.open(), "Orbit: Rad offen");
    assert_eq!(r.st().nav_tool, Some(NavTool::Orbit), "Orbit läuft weiter");

    // Kalibrieren einer Leinwand.
    let mut r = model();
    let id = insert_canvas(r.st());
    r.st().start_calibrate(id).unwrap();
    r.idle(2);
    let e = empty_spot(&mut r);
    r.right_click(e);
    assert!(r.open(), "Kalibrieren: Rad offen");
    assert!(r.st().calibrate.is_some(), "Kalibrieren läuft weiter");
    // „Abbrechen“ im Rad (links, laufender Befehl) beendet es.
    let at = r
        .st()
        .marking
        .as_ref()
        .unwrap()
        .wheel_rect
        .unwrap()
        .center();
    r.key(Key::Escape);
    r.right_drag(at, &[at + vec2(-80.0, 0.0)]);
    assert!(r.st().calibrate.is_none(), "Abbrechen aus dem Rad");

    // Triade einer 3D-Skizze (Text): Neben der Triade öffnet das Rad, das Werkzeug bleibt.
    let mut r = sketch_with_line_tool();
    {
        let (se, sk) = r.st().session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Text);
    }
    r.idle(3);
    let at = r
        .st()
        .sketch_session
        .as_ref()
        .and_then(|se| se.triad_ui.layout.as_ref().map(|l| l.center))
        .unwrap_or(center(&mut r))
        + vec2(300.0, 120.0);
    r.right_click(at);
    assert!(r.open(), "Triade: Rad offen");
    assert_eq!(tool(&mut r), Tool::Text, "Text läuft weiter");
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let data = vec![200u8; (w * h * 4) as usize];
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().unwrap();
        wr.write_image_data(&data).unwrap();
    }
    out
}

fn insert_canvas(s: &mut AppState) -> FeatureId {
    let bytes = png(64, 32);
    let image = CanvasImage {
        hash: image_hash(&bytes),
        bytes: Arc::from(bytes),
        format: planora_exchange::ImageFormat::Png,
        width: 64,
        height: 32,
    };
    let f = CanvasFeature::new(
        planora_feature::ImageId(0),
        CanvasBase::Standard(StandardPlane::XY),
    );
    s.insert_canvas(image, f).unwrap()
}

// ---- Rechtszug ---------------------------------------------------------------------------------

#[test]
fn drag_left_cancels_tool() {
    let mut r = sketch_with_line_tool();
    let steps = r.steps();
    let c = center(&mut r);
    r.right_drag(c, &[c + vec2(-80.0, 0.0)]);
    assert_eq!(tool(&mut r), Tool::Select, "Abbrechen beendet die Linie");
    assert!(r.st().marking.is_none());
    assert_eq!(curves(&mut r), 0);
    assert_eq!(r.steps(), steps, "kein Schritt");
}

#[test]
fn ok_from_the_wheel_ends_the_line_without_a_point() {
    // Entscheidung (Task 9): OK aus dem Rad ohne getippten Wert setzt keinen Punkt am Zeiger, die
    // Kette endet wie in Fusion.
    let mut r = sketch_with_line_tool();
    let c = center(&mut r);
    r.click(PointerButton::Primary, c);
    r.click(PointerButton::Primary, c + vec2(80.0, 0.0));
    r.idle(2);
    let (p0, c0) = (points(&mut r), curves(&mut r));
    assert_eq!(c0, 1);
    let at = c + vec2(160.0, 90.0);
    r.right_drag(at, &[at + vec2(80.0, 0.0)]);
    r.idle(2);
    assert_eq!(curves(&mut r), c0, "keine neue Linie");
    assert_eq!(points(&mut r), p0, "kein Punkt am Zeiger");
    let se = r.st().sketch_session.as_ref().unwrap();
    assert!(!se.enter_has_effect(), "die Kette ist beendet");
}

#[test]
fn left_drag_plus_right_only_aborts_drag() {
    let mut r = model();
    let before = r.st().selection.clone();
    let from = empty_spot(&mut r);
    let over = body_center(&mut r);
    r.button(PointerButton::Primary, from, true);
    for i in 1..=4 {
        let p = from + (over - from) * (i as f32 / 4.0);
        r.frame(vec![Event::PointerMoved(p)]);
    }
    assert!(r.st().drag_select.is_some(), "Ziehauswahl läuft");
    r.button(PointerButton::Secondary, over, true);
    assert!(r.st().marking.is_none(), "kein Zug des Menüs");
    r.button(PointerButton::Secondary, over, false);
    r.button(PointerButton::Primary, over, false);
    r.idle(3);
    assert!(r.st().marking.is_none(), "kein Rad");
    assert_eq!(r.st().selection, before, "Abbruch wählt nichts");
}

#[test]
fn drag_delete_without_selection_does_nothing() {
    // Spec §5.4: Ohne Auswahl ist „Löschen“ grau (Rad und Liste); der Zug nach links oben meldet
    // den Grund und löscht nicht, was unter dem Zeiger liegt.
    let mut r = model();
    {
        let st = r.st();
        st.set_selection(None);
        st.selected_body = None;
        st.selected_feature = None;
    }
    r.idle(1);
    let steps = r.steps();
    let why = tr!("marking-delete-need-selection");
    assert!(r.st().selection.items().is_empty());
    let e = empty_spot(&mut r) + vec2(200.0, 200.0);
    r.right_click(e);
    assert!(r.open());
    let m = r.st().marking.clone().unwrap();
    assert_eq!(m.grey_reason(Slot::Delete), Some(why.as_str()), "Rad: grau");
    let grey = r.st().list_grey.clone();
    assert!(
        grey.iter()
            .all(|(a, w)| *a != Action::DeleteSelection || *w == why),
        "{grey:?}"
    );
    r.key(Key::Escape);
    let over = body_center(&mut r);
    r.right_drag(over, &[over + vec2(-60.0, -60.0)]);
    assert_eq!(r.st().bodies.len(), 1, "der Körper unter dem Zeiger bleibt");
    assert!(r.st().selection.items().is_empty(), "der Zug wählt nichts");
    assert!(r.st().marking.is_none());
    assert_eq!(
        r.st().info.as_deref(),
        Some(why.as_str()),
        "Grund in der Statuszeile"
    );
    assert_eq!(r.steps(), steps, "kein Schritt");
}

/// Rechtsklick auf leeren Grund: „Löschen“ im Rad ist nicht grau; danach der Zug nach links oben.
fn delete_not_grey_then_drag(r: &mut Rig) {
    let e = empty_spot(r) + vec2(200.0, 200.0);
    r.right_click(e);
    assert!(r.open());
    let m = r.st().marking.clone().unwrap();
    assert_eq!(m.grey_reason(Slot::Delete), None, "Rad: nicht grau");
    let grey = r.st().list_grey.clone();
    assert!(
        grey.iter().all(|(a, _)| *a != Action::DeleteSelection),
        "{grey:?}"
    );
    r.key(Key::Escape);
    r.right_drag(e, &[e + vec2(-60.0, -60.0)]);
}

#[test]
fn delete_with_only_a_sketch_group_selected() {
    // Wie die Taste Entf: Eine im Browser gewählte Skizzengruppe wird aufgelöst.
    let mut r = model();
    let g = {
        let st = r.st();
        let id = st
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        let g = st
            .document
            .create_sketch_group(&[planora_feature::GroupItem::Sketch(id)])
            .unwrap();
        st.set_selection(None);
        st.selected_body = None;
        st.selected_feature = None;
        st.browser_group = Some(g);
        g
    };
    r.idle(1);
    assert_eq!(r.st().selected_sketch_group(), Some(g));
    delete_not_grey_then_drag(&mut r);
    assert!(
        r.st().document.sketch_groups().group(g).is_none(),
        "die Gruppe ist aufgelöst"
    );
}

#[test]
fn delete_with_only_an_analysis_selected() {
    // Wie die Taste Entf: Eine im Browser gewählte Analyse (Schwerpunkt) wird gelöscht.
    let mut r = model();
    let id = {
        let st = r.st();
        let key = st.document.body_key(st.bodies[0].source);
        let id = st.document.add_center_of_mass(vec![key]);
        st.select_analysis(id);
        id
    };
    r.idle(1);
    assert_eq!(r.st().selected_analysis_id(), Some(id));
    let steps = r.steps();
    delete_not_grey_then_drag(&mut r);
    assert!(
        r.st()
            .document
            .materials()
            .analyses
            .iter()
            .all(|a| a.id != id),
        "die Analyse ist gelöscht"
    );
    assert_eq!(r.steps(), steps + 1, "ein Schritt");
}

#[test]
fn drag_delete_in_sketch_without_sketch_selection_is_grey() {
    let mut r = sketch_with_line_tool();
    let c = center(&mut r);
    r.click(PointerButton::Primary, c);
    r.click(PointerButton::Primary, c + vec2(80.0, 0.0));
    r.key(Key::Escape);
    r.key(Key::Escape);
    assert_eq!(tool(&mut r), Tool::Select);
    {
        let se = r.st().sketch_session.as_mut().unwrap();
        se.selection.clear();
    }
    r.idle(1);
    let (p0, c0) = (points(&mut r), curves(&mut r));
    let steps =
        r.ws.active_tab()
            .state
            .sketch_history()
            .map(|h| h.undo_len());
    let why = tr!("marking-delete-need-selection");
    let at = c + vec2(0.0, 150.0);
    r.right_click(at);
    assert!(r.open());
    let m = r.st().marking.clone().unwrap();
    assert_eq!(m.grey_reason(Slot::Delete), Some(why.as_str()), "Rad: grau");
    r.key(Key::Escape);
    r.right_drag(at, &[at + vec2(-60.0, -60.0)]);
    assert_eq!(
        (points(&mut r), curves(&mut r)),
        (p0, c0),
        "nichts gelöscht"
    );
    assert_eq!(r.st().info.as_deref(), Some(why.as_str()));
    assert_eq!(
        r.ws.active_tab()
            .state
            .sketch_history()
            .map(|h| h.undo_len()),
        steps,
        "kein Schritt"
    );
}

#[test]
fn click_in_the_centre_closes_the_main_wheel() {
    let mut r = model();
    r.st().apply_selection(
        &[Pick::Body(0)],
        planora_app::selection::SelectMode::Replace,
    );
    r.idle(1);
    let before = r.st().selection.clone();
    let steps = r.steps();
    let e = empty_spot(&mut r) + vec2(250.0, 250.0);
    r.right_click(e);
    assert!(r.open());
    let mid = r
        .st()
        .marking
        .as_ref()
        .unwrap()
        .wheel_rect
        .unwrap()
        .center();
    r.click(PointerButton::Primary, mid);
    assert!(r.st().marking.is_none(), "die Mitte schließt");
    assert_eq!(r.st().selection, before, "Auswahl unverändert");
    assert_eq!(r.steps(), steps, "kein Schritt");
}

#[test]
fn drag_delete_with_selection_deletes_selection_only() {
    let mut w = ws();
    let st = &mut w.active_tab_mut().state;
    let f0 = st.create_box(DVec3::splat(100.0)).unwrap();
    let f1 = st.create_box(DVec3::splat(100.0)).unwrap();
    st.camera_mut().home();
    let mut r = Rig::new(w);
    r.idle(2);
    r.st().apply_selection(
        &[Pick::Body(1)],
        planora_app::selection::SelectMode::Replace,
    );
    let steps = r.steps();
    // Zeiger über dem nicht gewählten Körper 0.
    let over = body_center(&mut r);
    r.right_drag(over, &[over + vec2(-60.0, -60.0)]);
    let st = r.st();
    assert!(
        st.document.feature(f0).is_some(),
        "Körper unter dem Zeiger bleibt"
    );
    assert!(
        st.document.feature(f1).is_none(),
        "der gewählte Körper ist weg"
    );
    assert_eq!(r.steps(), steps + 1, "ein Schritt");
}

#[test]
fn sketch_line_from_model_starts_plane_pick() {
    let mut r = model();
    let e = empty_spot(&mut r) + vec2(200.0, 0.0);
    // Nach unten: Skizzenrad, dort noch einmal nach unten: Linie.
    r.right_drag(e, &[e + vec2(0.0, 40.0), e + vec2(0.0, 90.0)]);
    assert!(
        matches!(r.st().pending_pick, Some(PendingPick::NewSketch)),
        "Skizze erstellen: Wahlmodus"
    );
    r.st()
        .pick_sketch_plane(PlaneClick::Standard(StandardPlane::XY));
    r.idle(2);
    assert!(r.st().sketch_session.is_some(), "Skizze offen");
    assert_eq!(tool(&mut r), Tool::Line, "danach das Linienwerkzeug");
}

#[test]
fn press_pull_slot_opens_its_window() {
    let mut r = model();
    let e = empty_spot(&mut r) + vec2(200.0, 200.0);
    r.right_drag(e, &[e + vec2(60.0, -60.0)]);
    assert!(matches!(
        r.ws.active_tab().dialog,
        Some(planora_app::create_dialog::CreateDialog::PressPull)
    ));
}

#[test]
fn grey_slot_reports_reason_in_status() {
    let mut r = Rig::new(ws());
    let steps = r.steps();
    let e = empty_spot(&mut r) + vec2(200.0, 200.0);
    // Unten links: Verschieben/Kopieren (ohne Körper grau).
    r.right_drag(e, &[e + vec2(-60.0, 60.0)]);
    assert_eq!(r.st().info.as_deref(), Some(tr!("move-no-body").as_str()));
    assert_eq!(r.steps(), steps);
    assert!(r.st().marking.is_none());
    assert!(r.st().move_dialog.is_none());
}

// ---- Lage und Schließen ------------------------------------------------------------------------

#[test]
fn wheel_stays_inside_view_at_edge() {
    let mut r = model();
    let view = r.view_rect();
    for at in [
        view.max - vec2(4.0, 4.0),
        view.min + vec2(4.0, 4.0),
        pos2(view.max.x - 4.0, view.min.y + 4.0),
    ] {
        r.right_click(at);
        r.idle(2);
        let m = r.st().marking.clone().expect("Menü offen");
        let wheel = m.wheel_rect.unwrap();
        let list = m.list_rect.unwrap();
        assert!(
            view.contains_rect(wheel),
            "{at:?}: Rad {wheel:?} in {view:?}"
        );
        assert!(
            view.expand(0.5).contains_rect(list),
            "{at:?}: Liste {list:?} in {view:?}"
        );
        r.key(Key::Escape);
    }
    // Kleine abgedockte Ansicht: die Liste weicht neben das Rad aus.
    let small = Rect::from_min_size(pos2(100.0, 100.0), vec2(700.0, 260.0));
    let (_, wheel, list) = layout(small.max, Some(vec2(200.0, 240.0)), small);
    let list = list.unwrap();
    assert!(small.contains_rect(wheel), "{wheel:?}");
    assert!(small.contains_rect(list), "{list:?}");
    assert!(!wheel.intersects(list.shrink(1.0)), "nicht übereinander");
}

#[test]
fn esc_and_outside_click_close_without_change() {
    let mut r = sketch_with_line_tool();
    let c = center(&mut r);
    r.right_click(c);
    assert!(r.open());
    r.key(Key::Escape);
    assert!(r.st().marking.is_none(), "Esc schließt");
    assert_eq!(tool(&mut r), Tool::Line, "Esc beendet die Linie nicht");
    // Klick daneben: schließt, setzt keinen Punkt.
    r.right_click(c);
    assert!(r.open());
    let p0 = points(&mut r);
    let far = r.view_rect().min + vec2(20.0, 20.0);
    r.click(PointerButton::Primary, far);
    assert!(r.st().marking.is_none(), "Klick daneben schließt");
    assert_eq!(points(&mut r), p0, "kein Punkt");
    assert_eq!(tool(&mut r), Tool::Line);
    // Mittlere Taste ebenso.
    r.right_click(c);
    assert!(r.open());
    r.click(PointerButton::Middle, far);
    assert!(r.st().marking.is_none(), "Mitte schließt");
    assert_eq!(tool(&mut r), Tool::Line);
}

#[test]
fn tab_change_or_new_window_closes_wheel_and_box() {
    let mut r = model();
    let e = empty_spot(&mut r);
    r.right_click(e);
    assert!(r.open());
    commands::run_action(&mut r.ws, Action::CommandBox);
    r.idle(1);
    assert!(r.st().command_box.is_some(), "Box offen");
    let first = r.ws.active;
    let second = r.ws.new_tab();
    r.ws.activate(second);
    r.idle(2);
    r.ws.activate(first);
    r.idle(1);
    assert!(r.st().marking.is_none(), "Tabwechsel schließt das Rad");
    assert!(r.st().command_box.is_none(), "Tabwechsel schließt die Box");
    // Ein Fenster geht auf: beide zu.
    r.right_click(e);
    assert!(r.open());
    commands::run_action(&mut r.ws, Action::CommandBox);
    r.idle(1);
    r.windows = true;
    r.idle(2);
    assert!(r.st().marking.is_none(), "Fenster schließt das Rad");
    assert!(r.st().command_box.is_none(), "Fenster schließt die Box");
}

#[test]
fn target_vanishes_closes_menu() {
    let mut r = model();
    let over = body_center(&mut r);
    r.right_click(over);
    assert!(r.open());
    assert!(!r.st().selection.items().is_empty(), "Körper gewählt");
    r.ws.active_tab_mut().undo().unwrap();
    r.idle(2);
    assert!(r.st().bodies.is_empty(), "Körper weg");
    assert!(r.st().marking.is_none(), "Menü zu");
}

#[test]
fn read_only_version_changing_entries_grey() {
    let mut r = model();
    r.ws.active_tab_mut().read_only = true;
    let over = body_center(&mut r);
    r.right_click(over);
    assert!(r.open());
    r.idle(1);
    let old = tr!("shell-old-version-readonly");
    let m = r.st().marking.clone().unwrap();
    assert_eq!(
        m.grey_reason(Slot::Delete),
        Some(old.as_str()),
        "Löschen grau"
    );
    let grey = r.st().list_grey.clone();
    assert!(
        grey.iter()
            .any(|(a, why)| *a == Action::DeleteSelection && *why == old),
        "Liste: Löschen grau: {grey:?}"
    );
    // Ein Zug auf den grauen Platz meldet den Grund und löscht nichts.
    r.key(Key::Escape);
    r.right_drag(over, &[over + vec2(-60.0, -60.0)]);
    assert_eq!(r.st().bodies.len(), 1);
    assert_eq!(r.st().info.as_deref(), Some(old.as_str()));
}

#[test]
fn right_button_bound_to_orbit_no_gesture() {
    let mut r = model();
    r.km.swap(
        Action::ViewOrbit,
        9,
        Binding::Mouse(Gesture::Drag {
            button: MouseButton::Right,
            ctrl: false,
            shift: false,
            alt: false,
        }),
    );
    r.idle(1);
    r.st().apply_selection(
        &[Pick::Body(0)],
        planora_app::selection::SelectMode::Replace,
    );
    let cam = *r.st().camera();
    let e = empty_spot(&mut r) + vec2(200.0, 200.0);
    // Zug nach links oben (wäre Löschen): dreht nur die Ansicht.
    r.right_drag(e, &[e + vec2(-60.0, -60.0)]);
    assert_eq!(r.st().bodies.len(), 1, "nichts gelöscht");
    assert!(r.st().marking.is_none(), "kein Rad");
    assert_ne!(*r.st().camera(), cam, "die Ansicht dreht");
    // Ein Klick öffnet Rad und Liste weiter.
    r.right_click(e);
    assert!(r.open());
    assert_eq!(r.st().marking.as_ref().unwrap().wheel(), Wheel::Main);
}

#[test]
fn layout_keeps_wheel_and_list_apart() {
    let view = Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0));
    let (c, wheel, list) = layout(pos2(700.0, 300.0), Some(Vec2::new(220.0, 300.0)), view);
    let list = list.unwrap();
    assert_eq!(c, pos2(700.0, 300.0), "mitten im Bild bleibt die Mitte");
    assert!(list.min.y >= wheel.max.y, "Liste unter dem Rad");
}

// ---- Handtest-Nacharbeit (2026-12-22) --------------------------------------------------------

/// Das offene Menü (Kopie).
fn menu(r: &mut Rig) -> view::MarkingMenu {
    r.st().marking.clone().expect("Menü offen")
}

/// Lage des Platzes `s` im letzten Bild.
fn slot_at(r: &mut Rig, s: Slot) -> Rect {
    menu(r)
        .slot_rects
        .iter()
        .find(|(x, _)| *x == s)
        .map(|(_, rect)| *rect)
        .unwrap_or_else(|| panic!("{s:?} fehlt"))
}

/// Rad und Liste auf leerem Grund geöffnet (Hauptrad).
fn opened() -> Rig {
    let mut r = model();
    let e = empty_spot(&mut r) + vec2(300.0, 200.0);
    r.right_click(e);
    assert!(r.open());
    assert_eq!(menu(&mut r).wheel(), Wheel::Main);
    r
}

/// Befund 1: rechts „Wiederherstellen“ (Redo), oben „Wiederholen“ (ohne gemerkten Befehl ohne
/// Namen) – zwei verschiedene Texte wie in Fusion.
#[test]
fn east_slot_is_redo_named_wiederherstellen() {
    let mut r = opened();
    let m = menu(&mut r);
    assert_eq!(view::slot_text(&m, Slot::Redo), "Wiederherstellen");
    assert_eq!(view::slot_text(&m, Slot::Repeat), "Wiederholen");
    assert!(r.seen.iter().any(|t| t.text == "Wiederherstellen"));
}

/// Befund 2: „Skizze“ ohne Zeichen, das die Schrift nicht hat (der Pfeil ist gezeichnet).
#[test]
fn sketch_slot_text_has_no_missing_glyph() {
    let mut r = opened();
    r.idle(1);
    assert!(
        r.seen.iter().any(|t| t.text == "Skizze"),
        "„Skizze“ gezeichnet"
    );
    assert!(
        r.seen
            .iter()
            .all(|t| !t.text.contains(['\u{25be}', '\u{25bc}'])),
        "kein ▾/▼ als Text"
    );
}

/// Befund 4: Der Zeiger auf „Skizze ▾“ öffnet das Skizzenrad nach kurzem Verweilen (Fusion).
#[test]
fn hover_on_sketch_slot_opens_sketch_wheel() {
    let mut r = opened();
    let at = slot_at(&mut r, Slot::SketchMenu).center();
    r.frame(vec![Event::PointerMoved(at)]);
    let frames = (view::SKETCH_HOVER_SECS * 60.0).ceil() as usize + 3;
    r.idle(frames);
    assert!(r.open());
    assert_eq!(menu(&mut r).wheel(), Wheel::Sketch, "Skizzenrad offen");
}

/// Wer zügig über „Skizze ▾“ zur Liste darunter fährt, behält das Hauptrad.
#[test]
fn passing_over_sketch_slot_to_the_list_keeps_main_wheel() {
    let mut r = opened();
    let slot = slot_at(&mut r, Slot::SketchMenu);
    let list = menu(&mut r).list_rect.expect("Liste");
    r.frame(vec![Event::PointerMoved(slot.center())]);
    r.frame(vec![Event::PointerMoved(slot.center_bottom())]);
    r.frame(vec![Event::PointerMoved(list.center())]);
    r.idle(30);
    assert!(r.open());
    assert_eq!(menu(&mut r).wheel(), Wheel::Main, "Hauptrad bleibt");
}

/// Der Klick auf „Skizze ▾“ öffnet weiter sofort.
#[test]
fn click_on_sketch_slot_still_opens_sketch_wheel() {
    let mut r = opened();
    let at = slot_at(&mut r, Slot::SketchMenu).center();
    r.click(PointerButton::Primary, at);
    assert!(r.open());
    assert_eq!(menu(&mut r).wheel(), Wheel::Sketch);
}

/// Breite eines Texts in der Schrift der Plätze.
fn text_w(r: &Rig, t: &str) -> f32 {
    r.ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            t.to_string(),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        )
        .size()
        .x
    })
}

/// Befund 5: Die Namen passen ganz in ihre Plätze (Skizzenrad: „Mittelpunkt-Durchmesser-Kreis“,
/// „Spline durch Stützpunkte“), das Rad bleibt am Rand in der Ansicht.
#[test]
fn sketch_wheel_slots_fit_their_names_and_stay_in_view() {
    let mut r = opened();
    let at = slot_at(&mut r, Slot::SketchMenu).center();
    r.click(PointerButton::Primary, at);
    r.idle(2);
    let m = menu(&mut r);
    assert_eq!(m.wheel(), Wheel::Sketch);
    assert_eq!(m.slot_rects.len(), 8);
    for (s, rect) in &m.slot_rects {
        let t = view::slot_text(&m, *s);
        let need = 8.0 + 16.0 + 6.0 + text_w(&r, &t);
        assert!(
            need <= rect.width(),
            "{s:?} „{t}“: {need} > {}",
            rect.width()
        );
        // Gezeichnet ganz, nicht gekappt.
        let seen = r.seen.iter().find(|x| x.text == t).expect("gezeichnet");
        assert!(seen.clip.contains_rect(seen.rect), "{t} gekappt");
    }
    // Rand: rechts unten, Skizzenrad, ganz in der Ansicht.
    r.key(Key::Escape);
    let view_r = r.view_rect();
    r.right_click(view_r.max - vec2(4.0, 4.0));
    let at = slot_at(&mut r, Slot::SketchMenu).center();
    r.click(PointerButton::Primary, at);
    r.idle(2);
    let m = menu(&mut r);
    assert_eq!(m.wheel(), Wheel::Sketch);
    let wheel = m.wheel_rect.unwrap();
    assert!(view_r.contains_rect(wheel), "Rad {wheel:?} in {view_r:?}");
}

/// Befund 3: In der Liste stehen „OK“ und „Abbrechen“, nicht die Namen der Tastenbelegung.
#[test]
fn list_shows_short_ok_and_cancel() {
    let mut r = opened();
    r.idle(1);
    assert!(r.seen.iter().any(|t| t.text == "OK"));
    assert!(r.seen.iter().any(|t| t.text == "Abbrechen"));
    assert!(
        r.seen
            .iter()
            .all(|t| !t.text.contains("im Markierungsmenü")),
        "keine langen Namen"
    );
}

// ---- Korrektur nach dem Review ---------------------------------------------------------------

/// Mitte des Rads und Platzbreite des offenen Menüs.
fn wheel_geometry(m: &view::MarkingMenu) -> (Pos2, f32) {
    let w = m.slot_rects[0].1.width();
    (m.wheel_rect.unwrap().center(), w)
}

/// Punkte eines Platzes: Mitte und beide Enden (je 4 px innen).
fn slot_points(rect: Rect) -> [Pos2; 3] {
    let y = rect.center().y;
    [
        rect.center(),
        pos2(rect.min.x + 4.0, y),
        pos2(rect.max.x - 4.0, y),
    ]
}

/// Review 1: Im offenen Rad trifft ein Punkt auf einem Platz diesen Platz, auch an den Enden der
/// breiten schrägen Plätze (die weit in die Sektoren von O und W reichen); Haupt- und Skizzenrad.
#[test]
fn every_point_of_a_slot_hits_that_slot() {
    use planora_app::marking_menu::Dir;
    let mut r = opened();
    for round in 0..2 {
        let m = menu(&mut r);
        let (c, w) = wheel_geometry(&m);
        for (i, d) in Dir::ALL.into_iter().enumerate() {
            let rect = m.slot_rects[i].1;
            for p in slot_points(rect) {
                assert_eq!(
                    view::hit_dir(c, w, p),
                    Some(d),
                    "Rad {round}, {d:?} bei {p:?}"
                );
            }
        }
        // Mitte: kein Platz.
        assert_eq!(view::hit_dir(c, w, c), None);
        if round == 0 {
            let at = slot_at(&mut r, Slot::SketchMenu).center();
            r.click(PointerButton::Primary, at);
            r.idle(2);
            assert_eq!(menu(&mut r).wheel(), Wheel::Sketch);
        }
    }
}

/// Review 1, echter Klick: das linke Ende von „Rechteck“ (oben rechts im Skizzenrad) wählt das
/// Rechteck, nicht den Platz rechts daneben (Spline); das rechte Ende von „Skizze ▾“ öffnet das
/// Skizzenrad und hebt dabei nicht „Bohrung“ hervor.
#[test]
fn click_on_the_end_of_a_diagonal_slot_runs_that_slot() {
    let mut r = sketch_with_line_tool();
    let c = center(&mut r);
    r.right_click(c);
    assert!(r.open());
    let sk = slot_at(&mut r, Slot::SketchMenu);
    r.click(PointerButton::Primary, pos2(sk.max.x - 4.0, sk.center().y));
    r.idle(2);
    assert_eq!(menu(&mut r).wheel(), Wheel::Sketch);
    let rect = slot_at(&mut r, Slot::Rectangle);
    let far = pos2(rect.max.x - 4.0, rect.center().y);
    r.click(PointerButton::Primary, far);
    r.idle(2);
    assert_eq!(tool(&mut r), Tool::Rectangle);
}

/// Review 2: Öffnet das Rad am unteren Rand, schiebt es sich hoch, und „Skizze ▾“ liegt unter dem
/// ruhenden Zeiger. Ohne Bewegung öffnet das Skizzenrad nicht von selbst.
#[test]
fn resting_pointer_on_sketch_slot_after_opening_does_not_open_it() {
    // Ein laufender Befehl (Linienwerkzeug): Die Liste hat nur OK und Abbrechen. In einer
    // niedrigen Ansicht steht sie neben dem Rad, und das Rad schiebt sich ganz an den unteren
    // Rand: Ein Rechtsklick 5 px darüber liegt dann auf „Skizze“.
    let mut r = sketch_with_line_tool();
    assert!(r.st().running_command().is_some(), "Befehl läuft");
    let view_r = r.view_rect();
    let low = Rect::from_min_size(view_r.min + vec2(50.0, 100.0), vec2(1000.0, 200.0));
    let at = pos2(low.center().x, low.max.y - 5.0);
    r.frame(vec![Event::PointerMoved(at)]);
    view::open(r.st(), at, low);
    r.idle(2);
    assert!(r.open());
    let sk = slot_at(&mut r, Slot::SketchMenu);
    assert!(
        sk.contains(at),
        "der Zeiger steht auf „Skizze“: {sk:?} {at:?}"
    );
    r.idle(40);
    assert_eq!(
        menu(&mut r).wheel(),
        Wheel::Main,
        "kein Wechsel ohne Bewegung"
    );
    // Erst nach einer Bewegung zählt das Verweilen.
    r.frame(vec![Event::PointerMoved(at + vec2(2.0, 0.0))]);
    r.idle(30);
    assert_eq!(menu(&mut r).wheel(), Wheel::Sketch);
}

/// Review 4: Hauptrad mit langem „Wiederholen <Befehl>“ bleibt an allen Rändern ganz in der
/// Ansicht; in einer kleinen Ansicht wird die Platzbreite gekappt, das Rad bleibt eingeschoben.
#[test]
fn long_repeat_name_wheel_stays_in_view() {
    let mut r = model();
    r.ws.last_command.remember(Action::PointCenter);
    let view_r = r.view_rect();
    for at in [
        view_r.max - vec2(4.0, 4.0),
        view_r.min + vec2(4.0, 4.0),
        pos2(view_r.max.x - 4.0, view_r.min.y + 4.0),
        pos2(view_r.min.x + 4.0, view_r.max.y - 4.0),
    ] {
        r.right_click(at);
        r.idle(2);
        let m = menu(&mut r);
        assert!(
            view::slot_text(&m, Slot::Repeat).ends_with("des Torus"),
            "{}",
            view::slot_text(&m, Slot::Repeat)
        );
        let (_, w) = wheel_geometry(&m);
        assert!(w > 190.0, "Plätze breiter: {w}");
        let wheel = m.wheel_rect.unwrap();
        assert!(
            view_r.contains_rect(wheel),
            "{at:?}: {wheel:?} in {view_r:?}"
        );
        for (s, rect) in &m.slot_rects {
            assert!(view_r.contains_rect(*rect), "{s:?} {rect:?}");
        }
        r.key(Key::Escape);
    }
    // Kleine Ansicht (600 px breit): Breite gekappt, Rad ganz darin.
    let small = Rect::from_min_size(pos2(100.0, 100.0), vec2(600.0, 300.0));
    let w = view::fit_slot_width(340.0, small);
    assert!((190.0..340.0).contains(&w), "{w}");
    let (_, wheel, _) = view::layout_with(small.max, w, None, small);
    assert!(small.contains_rect(wheel), "{wheel:?} in {small:?}");
}

// ---- Nachtest: Breite der Liste ----------------------------------------------------------------

/// Textzeilen der Listeneinträge im letzten Bild: (Name, Höhe der Schrift).
fn list_rows(r: &Rig) -> Vec<(String, f32)> {
    let Some(items) =
        r.ws.active_tab()
            .state
            .marking
            .as_ref()
            .and_then(|m| m.list.clone())
    else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|i| match i {
            planora_app::marking_menu::list::ListItem::Action(a) => {
                Some(planora_app::marking_menu::list::plain_label(*a))
            }
            _ => None,
        })
        .filter_map(|label| {
            r.seen
                .iter()
                .find(|t| t.text == label)
                .map(|t| (label, t.rect.height()))
        })
        .collect()
}

/// Befund 2: Kein Eintrag der Liste bricht um (Fläche, Körper, Kante, leerer Grund): alle Namen
/// stehen einzeilig (gleiche Höhe), und die Liste bleibt in der Ansicht.
#[test]
fn list_entries_never_wrap_and_list_stays_in_view() {
    let mut r = model();
    let view = r.view_rect();
    let mut spots = vec![
        body_center(&mut r),
        empty_spot(&mut r) + vec2(300.0, 200.0),
        view.max - vec2(4.0, 4.0),
        view.min + vec2(4.0, 4.0),
        pos2(view.max.x - 4.0, view.min.y + 4.0),
    ];
    // Mitten auf Kanten des Quaders.
    for p in [
        DVec3::new(50.0, 0.0, 0.0),
        DVec3::new(100.0, 50.0, 0.0),
        DVec3::new(100.0, 0.0, 50.0),
        DVec3::new(50.0, 100.0, 100.0),
    ] {
        spots.push(r.screen(p));
    }
    let mut checked = 0;
    for at in spots {
        r.right_click(at);
        r.idle(3);
        if !r.open() {
            continue;
        }
        let rows = list_rows(&r);
        assert!(rows.len() >= 3, "{at:?}: zu wenige Zeilen {rows:?}");
        let one = rows.iter().map(|(_, h)| *h).fold(f32::MAX, f32::min);
        for (label, h) in &rows {
            assert!(
                *h < one + 2.0,
                "{at:?}: „{label}“ bricht um ({h} statt {one})"
            );
        }
        let m = menu(&mut r);
        let list = m.list_rect.unwrap();
        assert!(
            view.expand(0.5).contains_rect(list),
            "{at:?}: {list:?} in {view:?}"
        );
        assert!(view.contains_rect(m.wheel_rect.unwrap()));
        checked += 1;
        r.key(Key::Escape);
        r.idle(2);
    }
    assert!(checked >= 5, "geprüfte Listen: {checked}");
}

/// Die gemessene Breite fasst den längsten Namen samt Kürzel; sie ist nach oben begrenzt.
#[test]
fn list_width_fits_the_longest_entry() {
    use planora_app::marking_menu::list::{LIST_W_MAX, ListItem, list_width};
    de();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut widths = (0.0, 0.0, 0.0);
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let short = [ListItem::Action(Action::MarkingOk)];
        let long = [
            ListItem::Action(Action::MarkingOk),
            ListItem::Action(Action::PhysicalMaterial),
            ListItem::Action(Action::SketchCircle),
        ];
        let all: Vec<ListItem> = Action::ALL.iter().copied().map(ListItem::Action).collect();
        widths = (
            list_width(ui, &short),
            list_width(ui, &long),
            list_width(ui, &all),
        );
    });
    out.drop_without_applying_deltas();
    assert!(widths.1 > widths.0, "{widths:?}");
    assert!(widths.2 <= LIST_W_MAX, "{widths:?}");
}
