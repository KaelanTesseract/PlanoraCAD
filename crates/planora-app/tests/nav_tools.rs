//! Navigationswerkzeuge der 3D-Ansicht (TP 8 E2 Task 13): Orbit, Schwenken und Zoom mit der
//! linken Maustaste, Drehpunkt per Klick, Umschalt+Mitte folgt der Orbitart. Ohne Fenster:
//! Rohereignisse je Bild gegen einen egui-Kontext (wie `select_gestures`), für Esc mit offenem
//! Dialog die ganze App.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use glam::Vec2;
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::{Action, Keymap, mouse};
use planora_app::nav_tool::{NavTool, OrbitKind};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme, viewport};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(800.0, 600.0),
};

const FREE: Rect = Rect {
    min: pos2(278.0, 90.0),
    max: pos2(700.0, 500.0),
};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;

fn viewport_size() -> Vec2 {
    Vec2::new(SCREEN.width(), SCREEN.height())
}

struct Rig {
    ctx: egui::Context,
    km: Keymap,
    time: f64,
}

impl Rig {
    fn new() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        Rig {
            ctx,
            km: Keymap::defaults(),
            time: 0.0,
        }
    }

    fn frame(&mut self, s: &mut AppState, mods: Modifiers, events: Vec<Event>) {
        let mut all = vec![Event::ModifiersChanged(mods)];
        all.extend(events);
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events: all,
            time: Some(self.time),
            ..Default::default()
        };
        let km = &self.km;
        self.ctx
            .run_ui(raw, |ui| {
                mouse::set_current(ui.ctx(), km);
                viewport::show_in(ui, s, Some(FREE));
                viewport::remember_keyboard_focus(ui.ctx());
            })
            .drop_without_applying_deltas();
    }

    fn button(
        &mut self,
        s: &mut AppState,
        b: PointerButton,
        mods: Modifiers,
        at: Pos2,
        down: bool,
    ) {
        self.frame(
            s,
            mods,
            vec![Event::PointerButton {
                pos: at,
                button: b,
                pressed: down,
                modifiers: mods,
            }],
        );
    }

    /// Ganzer Zug mit `b` und `mods` von `from` nach `to` in sechs Schritten.
    fn drag(&mut self, s: &mut AppState, b: PointerButton, mods: Modifiers, from: Pos2, to: Pos2) {
        self.frame(s, mods, vec![]);
        self.frame(s, mods, vec![Event::PointerMoved(from)]);
        self.button(s, b, mods, from, true);
        for i in 1..=6 {
            let p = from + (to - from) * (i as f32 / 6.0);
            self.frame(s, mods, vec![Event::PointerMoved(p)]);
        }
        self.button(s, b, mods, to, false);
        self.frame(s, NONE, vec![]);
    }

    /// Klick mit der linken Taste.
    fn click(&mut self, s: &mut AppState, at: Pos2) {
        self.frame(s, NONE, vec![Event::PointerMoved(at)]);
        self.button(s, PointerButton::Primary, NONE, at, true);
        self.button(s, PointerButton::Primary, NONE, at, false);
        self.frame(s, NONE, vec![]);
    }
}

fn model() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(100.0)).unwrap();
    s.camera_mut().home();
    s
}

fn settled(s: &mut AppState) -> Rig {
    let mut r = Rig::new();
    r.frame(s, NONE, vec![]);
    r.frame(s, NONE, vec![]);
    r
}

fn v(p: Pos2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// Ein Punkt außerhalb des Quaders (links oben im freien Rechteck).
const EMPTY: Pos2 = pos2(300.0, 110.0);

#[test]
fn orbit_tool_drags_with_left() {
    let mut s = model();
    let mut r = settled(&mut s);
    let from = FREE.center();
    // Ohne Werkzeug zieht Linksziehen ein Auswahlfenster und dreht nicht.
    let yaw = s.camera().yaw();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(50.0, 0.0),
    );
    assert_eq!(s.camera().yaw(), yaw, "ohne Werkzeug dreht Links nicht");
    // Mit dem Werkzeug dreht es.
    s.start_nav_tool(NavTool::Orbit);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(50.0, 0.0),
    );
    assert_ne!(s.camera().yaw(), yaw, "Orbit-Werkzeug dreht mit Links");
    assert_eq!(s.nav_tool, Some(NavTool::Orbit), "das Werkzeug bleibt");
}

#[test]
fn pan_tool_moves_target() {
    let mut s = model();
    let mut r = settled(&mut s);
    let t = s.camera().target;
    s.start_nav_tool(NavTool::Pan);
    let from = FREE.center();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(40.0, 0.0),
    );
    assert_ne!(s.camera().target, t, "Schwenken verschiebt das Ziel");
}

#[test]
fn esc_and_right_click_end_tool_and_keep_dialog() {
    // Rechtsklick (nur Ansicht).
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Pan);
    r.frame(&mut s, NONE, vec![Event::PointerMoved(FREE.center())]);
    r.button(&mut s, PointerButton::Secondary, NONE, FREE.center(), true);
    r.button(&mut s, PointerButton::Secondary, NONE, FREE.center(), false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(s.nav_tool, None, "Rechtsklick beendet das Werkzeug");

    // Esc mit offenem Dialog (ganze App): Das Werkzeug endet, der Dialog bleibt.
    let mut w = ws();
    {
        let st = &mut w.active_tab_mut().state;
        st.create_box(DVec3::splat(100.0)).unwrap();
        st.camera_mut().home();
        st.set_selection(Some(planora_render::Pick::Body(0)));
    }
    w.observe_history(false);
    commands::run_action(&mut w, Action::CenterOfMass);
    let mut rig = AppRig::new(w);
    let undo = |rig: &mut AppRig| rig.app.ws_mut().active_tab().history().undo_len();
    let open = |rig: &mut AppRig| rig.app.ws_mut().active_tab().com_dialog.is_some();
    assert!(open(&mut rig), "Dialog offen");
    let before = undo(&mut rig);
    commands::run_action(rig.app.ws_mut(), Action::ViewPanTool);
    rig.frame(vec![]);
    assert_eq!(
        rig.app.ws_mut().active_tab().state.nav_tool,
        Some(NavTool::Pan)
    );
    rig.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: NONE,
    }]);
    rig.frame(vec![]);
    assert_eq!(rig.app.ws_mut().active_tab().state.nav_tool, None);
    assert!(open(&mut rig), "Esc lässt den Dialog offen");
    assert_eq!(undo(&mut rig), before, "kein Rückgängig-Schritt");
}

#[test]
fn click_sets_pivot_and_empty_click_resets() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Orbit);
    assert!(
        s.pick(v(EMPTY), viewport_size()).is_none(),
        "EMPTY ist leer"
    );
    let at = FREE.center();
    let expected = s
        .face_point_under(v(at), viewport_size())
        .expect("Fläche unter der Mitte")
        .2;
    r.click(&mut s, at);
    let pivot = s
        .panes()
        .active()
        .pivot
        .expect("Klick auf die Fläche setzt");
    assert!(
        (pivot - expected).length() < 0.1,
        "Drehpunkt {pivot:?} auf der Fläche {expected:?}"
    );
    r.click(&mut s, EMPTY);
    assert_eq!(
        s.panes().active().pivot,
        None,
        "Klick ins Leere setzt zurück"
    );
}

#[test]
fn pivot_stays_on_screen_during_orbit() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Orbit);
    // Ein Punkt abseits der Mitte, damit sich der Unterschied zum Ziel zeigt.
    let at = FREE.center() + vec2(60.0, 40.0);
    r.click(&mut s, at);
    let pivot = s.panes().active().pivot.expect("Drehpunkt gesetzt");
    let screen = |s: &AppState| {
        s.camera()
            .project(pivot.as_vec3(), viewport_size())
            .expect("vor der Kamera")
    };
    let before = screen(&s);
    let from = FREE.center();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(80.0, 0.0),
    );
    let after = screen(&s);
    assert!(
        (after - before).length() < 0.5,
        "Drehpunkt wandert von {before:?} nach {after:?}"
    );
    assert_ne!(
        s.camera().target,
        model().camera().target,
        "Ziel drehte mit"
    );
}

#[test]
fn shift_middle_follows_orbit_kind() {
    for (kind, upright) in [(OrbitKind::Constrained, true), (OrbitKind::Free, false)] {
        let mut s = model();
        let mut r = settled(&mut s);
        s.orbit_kind = kind;
        let from = pos2(480.0, 100.0);
        r.drag(
            &mut s,
            PointerButton::Middle,
            SHIFT,
            from,
            from + vec2(0.0, 300.0),
        );
        let z = s.camera().up().z;
        // Am Pol (Höhenwinkel exakt ±90°) liegt up.z bei Rundungsrauschen um 0.
        assert_eq!(z >= -1e-6, upright, "{kind:?}: up.z = {z}");
    }
}

#[test]
fn standard_view_resets_pivot() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Orbit);
    r.click(&mut s, FREE.center());
    assert!(s.panes().active().pivot.is_some());
    s.set_view(planora_render::ViewFace::Front);
    assert_eq!(s.panes().active().pivot, None, "Standardansicht");
    r.click(&mut s, FREE.center());
    assert!(s.panes().active().pivot.is_some());
    s.go_home();
    assert_eq!(s.panes().active().pivot, None, "Start");
    r.click(&mut s, FREE.center());
    assert!(s.panes().active().pivot.is_some());
    s.set_view_region(planora_render::CubeRegion::Face(
        planora_render::ViewFace::Top,
    ));
    assert_eq!(s.panes().active().pivot, None, "Würfelregion");
}

#[test]
fn zoom_tool_drag_up_moves_closer() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Zoom);
    let d = s.camera().distance;
    let from = FREE.center();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(0.0, -40.0),
    );
    let closer = s.camera().distance;
    assert!(closer < d, "nach oben ziehen: näher ({closer} < {d})");
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(0.0, 40.0),
    );
    assert!(s.camera().distance > closer, "nach unten ziehen: weiter");
}

#[test]
fn actions_start_tools_and_set_orbit_kind() {
    let mut w = ws();
    commands::run_action(&mut w, Action::ViewOrbitConstrained);
    let s = &w.active_tab().state;
    assert_eq!(s.nav_tool, Some(NavTool::Orbit));
    assert_eq!(s.orbit_kind, OrbitKind::Constrained);
    commands::run_action(&mut w, Action::ViewOrbitFree);
    assert_eq!(w.active_tab().state.orbit_kind, OrbitKind::Free);
    commands::run_action(&mut w, Action::ViewZoomTool);
    assert_eq!(w.active_tab().state.nav_tool, Some(NavTool::Zoom));
    commands::run_action(&mut w, Action::ViewPanTool);
    assert_eq!(w.active_tab().state.nav_tool, Some(NavTool::Pan));
    for a in [
        Action::ViewOrbitFree,
        Action::ViewOrbitConstrained,
        Action::ViewPanTool,
        Action::ViewZoomTool,
    ] {
        assert!(
            Keymap::defaults().bindings(a).is_empty(),
            "{a:?} ohne Vorgabe"
        );
        assert!(!a.label().is_empty());
    }
    // Die noch fehlenden Werkzeuge (Task 14) enden sofort.
    w.active_tab_mut().state.start_nav_tool(NavTool::WindowZoom);
    assert_eq!(w.active_tab().state.nav_tool, None);
}

#[test]
fn nav_tools_leave_document_clean() {
    let mut w = ws();
    {
        let st = &mut w.active_tab_mut().state;
        st.create_box(DVec3::splat(100.0)).unwrap();
        st.camera_mut().home();
    }
    w.observe_history(false);
    w.active_tab_mut().history_mut().mark_saved();
    let mut rig = AppRig::new(w);
    assert!(!rig.app.ws_mut().active_tab().is_dirty(), "Ausgang sauber");
    let undo = rig.app.ws_mut().active_tab().history().undo_len();
    for a in [
        Action::ViewOrbitFree,
        Action::ViewOrbitConstrained,
        Action::ViewPanTool,
        Action::ViewZoomTool,
    ] {
        commands::run_action(rig.app.ws_mut(), a);
        rig.frame(vec![]);
        let (from, to) = (pos2(700.0, 450.0), pos2(760.0, 420.0));
        rig.frame(vec![Event::PointerMoved(from)]);
        for (at, pressed) in [(from, true), (to, false)] {
            rig.frame(vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: NONE,
                },
            ]);
        }
        rig.frame(vec![]);
        rig.frame(vec![]);
    }
    assert!(!rig.app.ws_mut().active_tab().is_dirty(), "nicht geändert");
    assert_eq!(rig.app.ws_mut().active_tab().history().undo_len(), undo);
}

// ---- ganze App ---------------------------------------------------------------------------------

fn ws() -> Workspace {
    let root = common::temp_root("planora-nav-tools");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

struct AppRig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl AppRig {
    fn new(w: Workspace) -> AppRig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = AppRig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        for _ in 0..3 {
            rig.frame(vec![]);
        }
        rig
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        self.ctx
            .run_ui(raw, |ui| app.ui(ui, &mut f))
            .drop_without_applying_deltas();
    }
}
