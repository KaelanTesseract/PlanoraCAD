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
    /// Die Formen des letzten Bildes.
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Rig {
    fn new() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        Rig {
            ctx,
            km: Keymap::defaults(),
            time: 0.0,
            shapes: Vec::new(),
        }
    }

    /// Wie viele gefüllte Rechtecke in der Füllfarbe des Auswahlrahmens hat das letzte Bild?
    fn frame_rects(&self, dark: bool) -> usize {
        fn walk(s: &egui::Shape, fill: egui::Color32) -> usize {
            match s {
                egui::Shape::Vec(v) => v.iter().map(|s| walk(s, fill)).sum(),
                egui::Shape::Rect(r) => usize::from(r.fill == fill),
                _ => 0,
            }
        }
        let fill = theme::sketch_colors(dark).box_fill;
        self.shapes.iter().map(|c| walk(&c.shape, fill)).sum()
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
        let out = self.ctx.run_ui(raw, |ui| {
            mouse::set_current(ui.ctx(), km);
            viewport::show_in(ui, s, Some(FREE));
            viewport::remember_keyboard_focus(ui.ctx());
        });
        self.shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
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
    // Rechtsklick (nur Ansicht): öffnet das Markierungsmenü, das Werkzeug läuft weiter (TP 8 E3).
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Pan);
    r.frame(&mut s, NONE, vec![Event::PointerMoved(FREE.center())]);
    r.button(&mut s, PointerButton::Secondary, NONE, FREE.center(), true);
    r.button(&mut s, PointerButton::Secondary, NONE, FREE.center(), false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(
        s.nav_tool,
        Some(NavTool::Pan),
        "Rechtsklick lässt das Werkzeug"
    );
    assert!(s.marking.is_some(), "Rechtsklick öffnet das Rad");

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
    for a in [Action::ViewWindowZoom, Action::ViewLookAt] {
        assert!(
            Keymap::defaults().bindings(a).is_empty(),
            "{a:?} ohne Vorgabe"
        );
    }
    assert_eq!(Action::ViewWindowZoom.id(), "ansicht.fenster_zoom");
    assert_eq!(Action::ViewLookAt.id(), "ansicht.blick_auf");
    // Fenster-Zoom ist ein Werkzeug; Blick auf ohne passende Auswahl wartet auf einen Klick.
    commands::run_action(&mut w, Action::ViewWindowZoom);
    assert_eq!(w.active_tab().state.nav_tool, Some(NavTool::WindowZoom));
    commands::run_action(&mut w, Action::ViewLookAt);
    assert_eq!(w.active_tab().state.nav_tool, Some(NavTool::LookAt));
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

/// Eine Skizze mit einem Rechteck auf XY; liefert ihre Id.
fn rect_sketch(s: &mut AppState) -> planora_feature::FeatureId {
    let sk = s
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(glam::DVec2::new(0.0, 0.0), glam::DVec2::new(20.0, 20.0))
        .unwrap();
    s.close_sketch();
    sk
}

#[test]
fn esc_keeps_extrude_dialog_and_document() {
    let mut w = ws();
    {
        let st = &mut w.active_tab_mut().state;
        let sk = rect_sketch(st);
        st.selected_feature = Some(sk);
    }
    w.observe_history(false);
    commands::run_action(&mut w, Action::ExtrudeSketch);
    assert!(w.active_tab().dialog.is_some(), "Extrudieren offen");
    let mut rig = AppRig::new(w);
    for _ in 0..3 {
        rig.frame(vec![]);
    }
    let snap = |rig: &mut AppRig| {
        let t = rig.app.ws_mut().active_tab();
        (
            t.history().undo_len(),
            t.state.document.edit_count(),
            t.dialog.is_some(),
        )
    };
    let before = snap(&mut rig);
    assert!(before.2, "Dialog steht nach den Bildern noch");
    commands::run_action(rig.app.ws_mut(), Action::ViewOrbitFree);
    rig.frame(vec![]);
    assert!(rig.app.ws_mut().active_tab().state.nav_tool.is_some());
    rig.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: NONE,
    }]);
    rig.frame(vec![]);
    assert_eq!(rig.app.ws_mut().active_tab().state.nav_tool, None);
    assert_eq!(
        snap(&mut rig),
        before,
        "Dialog, Verlauf und Dokument gleich"
    );
}

/// Mitte der Linie `a`–`b` auf dem Bildschirm.
fn screen_of(s: &AppState, p: DVec3) -> Pos2 {
    let q = s
        .camera()
        .project(p.as_vec3(), viewport_size())
        .expect("im Bild");
    pos2(q.x, q.y)
}

/// Abstand von `p` zum Linienzug `line`.
fn dist_to_polyline(p: DVec3, line: &[DVec3]) -> f64 {
    line.windows(2)
        .map(|w| {
            let e = w[1] - w[0];
            let t = ((p - w[0]).dot(e) / e.length_squared()).clamp(0.0, 1.0);
            (p - (w[0] + e * t)).length()
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn click_on_body_edge_sets_pivot_on_the_edge() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Orbit);
    // Eine sichtbare Kante: Ihre Mitte liefert beim Wählen genau diese Kante.
    let lines: Vec<(planora_kernel::Id<planora_kernel::Edge>, Vec<DVec3>)> = s.bodies[0]
        .mesh
        .edge_lines
        .iter()
        .map(|l| (l.edge, l.points.clone()))
        .collect();
    let (line, at) = lines
        .iter()
        .find_map(|(e, pts)| {
            let mid = (pts[0] + pts[pts.len() - 1]) * 0.5;
            let at = screen_of(&s, mid);
            (FREE.contains(at)
                && s.pick(v(at), viewport_size())
                    == Some(planora_render::Pick::Edge(planora_render::EdgeRef {
                        body: 0,
                        edge: *e,
                    })))
            .then(|| (pts.clone(), at))
        })
        .expect("eine sichtbare Kante");
    r.click(&mut s, at);
    let pivot = s.panes().active().pivot.expect("Kantenklick setzt");
    assert!(
        dist_to_polyline(pivot, &line) < 0.1,
        "Drehpunkt {pivot:?} nicht auf der Kante {line:?}"
    );
}

#[test]
fn click_on_finished_sketch_curve_in_empty_space_sets_pivot_on_it() {
    use planora_app::sketch_state::Tool;
    use planora_feature::SketchPlane;
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    s.camera_mut().target = glam::Vec3::new(10.0, 10.0, 2.5);
    s.camera_mut().distance = 100.0;
    s.camera_mut().set_yaw(0.3);
    s.camera_mut().set_pitch(1.5);
    let id = s
        .add_sketch(SketchPlane::Standard(planora_app::state::StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.place_point_3d(sk, DVec3::new(20.0, 0.0, 0.0), None)
            .unwrap();
        se.place_point_3d(sk, DVec3::new(20.0, 10.0, 0.0), None)
            .unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    s.observe_sketch(false);
    s.close_sketch();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::Orbit);
    let on = DVec3::new(20.0, 5.0, 0.0);
    let at = screen_of(&s, on);
    assert!(
        matches!(
            s.pick(v(at), viewport_size()),
            Some(planora_render::Pick::SketchCurve { .. })
        ),
        "die Kurve liegt im Freien: {:?}",
        s.pick(v(at), viewport_size())
    );
    r.click(&mut s, at);
    let pivot = s.panes().active().pivot.expect("Kurvenklick setzt");
    assert!(
        (pivot - on).length() < 0.1,
        "Drehpunkt {pivot:?} statt {on:?}"
    );
}

#[test]
fn nav_tool_works_in_an_open_sketch() {
    let mut s = model();
    let sk = rect_sketch(&mut s);
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    let mut r = settled(&mut s);
    let curves = |s: &AppState| s.session_sketch().unwrap().curves().count();
    let (n, edits, yaw) = (curves(&s), s.document.edit_count(), s.camera().yaw());
    s.start_nav_tool(NavTool::Orbit);
    let from = FREE.center();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(50.0, 0.0),
    );
    assert_ne!(s.camera().yaw(), yaw, "Linksziehen dreht in der Skizze");
    assert_eq!(curves(&s), n, "nichts gezeichnet");
    assert_eq!(s.document.edit_count(), edits, "Dokument unverändert");
    // Pan und Zoom ebenso.
    let t = s.camera().target;
    s.start_nav_tool(NavTool::Pan);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(40.0, 10.0),
    );
    assert_ne!(s.camera().target, t, "Schwenken in der Skizze");
    let d = s.camera().distance;
    s.start_nav_tool(NavTool::Zoom);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(0.0, -40.0),
    );
    assert!(s.camera().distance < d, "Zoomen in der Skizze");
    assert_eq!(curves(&s), n);
    // Esc beendet nur das Werkzeug; die Skizze bleibt offen.
    r.frame(
        &mut s,
        NONE,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: NONE,
        }],
    );
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(s.nav_tool, None, "Esc beendet das Werkzeug");
    assert!(s.session_sketch().is_some(), "Skizze bleibt offen");
    // Rechtsklick öffnet das Markierungsmenü, das Werkzeug läuft weiter (TP 8 E3).
    s.start_nav_tool(NavTool::Orbit);
    r.frame(&mut s, NONE, vec![Event::PointerMoved(from)]);
    r.button(&mut s, PointerButton::Secondary, NONE, from, true);
    r.button(&mut s, PointerButton::Secondary, NONE, from, false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(
        s.nav_tool,
        Some(NavTool::Orbit),
        "Rechtsklick lässt das Werkzeug"
    );
    assert!(s.marking.is_some(), "Rechtsklick öffnet das Rad");
    assert!(s.session_sketch().is_some(), "Skizze bleibt offen");
    assert_eq!(s.document.edit_count(), edits);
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

fn esc() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: NONE,
    }
}

#[test]
fn window_zoom_stays_active_until_esc() {
    let mut s = model();
    let mut r = settled(&mut s);
    let before = *s.camera();
    s.start_nav_tool(NavTool::WindowZoom);
    let from = pos2(400.0, 250.0);
    let to = from + vec2(120.0, 80.0);
    r.drag(&mut s, PointerButton::Primary, NONE, from, to);
    assert_eq!(
        s.nav_tool,
        Some(NavTool::WindowZoom),
        "bleibt nach dem Rechteck"
    );
    assert!(s.camera().distance < before.distance * 0.6, "näher heran");
    assert!(s.window_zoom_drag.is_none(), "Rechteck ist abgeschlossen");
    assert!(s.primary_pick().is_none(), "das Rechteck wählt nichts");
    // Noch ein Rechteck zoomt weiter.
    let d1 = s.camera().distance;
    r.drag(&mut s, PointerButton::Primary, NONE, from, to);
    assert!(s.camera().distance < d1);
    assert_eq!(s.nav_tool, Some(NavTool::WindowZoom));
    // Ein Klick ohne Ziehen tut nichts.
    let d2 = s.camera().distance;
    r.click(&mut s, from);
    assert_eq!(s.camera().distance, d2);
    r.frame(&mut s, NONE, vec![esc()]);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(s.nav_tool, None, "Esc beendet das Werkzeug");
}

/// Die ebene Fläche des Körpers 0, deren Außennormale `n` ist.
fn face_with_normal(s: &AppState, n: glam::DVec3) -> planora_render::FaceRef {
    let b = &s.bodies[0];
    let face = b
        .mesh
        .face_ranges
        .iter()
        .map(|r| r.face)
        .find(|f| planora_sketch::plane_of_face(&b.solid, *f).is_some_and(|fr| fr.z.dot(n) > 0.999))
        .expect("Fläche");
    planora_render::FaceRef { body: 0, face }
}

#[test]
fn look_at_face_then_fits() {
    use planora_render::Pick;
    let mut s = model();
    let mut r = settled(&mut s);
    for n in [glam::DVec3::Z, glam::DVec3::X, -glam::DVec3::Y] {
        let f = face_with_normal(&s, n);
        s.set_selection(Some(Pick::Face(f)));
        s.start_nav_tool(NavTool::LookAt);
        assert_eq!(s.nav_tool, None, "passende Auswahl: wirkt sofort");
        r.frame(&mut s, NONE, vec![]);
        let back = s.camera().back();
        assert!(back.dot(n.as_vec3()) > 0.9999, "{n:?}: back {back:?}");
        let b = &s.bodies[0];
        let pts = planora_feature::plane_rect::mesh_face_points(&b.mesh, f.face).unwrap();
        let cam = *s.camera();
        let proj: Vec<Vec2> = pts
            .iter()
            .map(|p| cam.project(p.as_vec3(), viewport_size()).expect("im Bild"))
            .collect();
        let (lo, hi) = proj
            .iter()
            .fold((proj[0], proj[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let free_h = viewport_size().y * cam.visible_height_fraction;
        let fill = ((hi.y - lo.y) / free_h).max((hi.x - lo.x) / (free_h * cam.visible_aspect));
        assert!(fill >= 0.5, "{n:?}: Fläche füllt nur {fill}");
        assert!(fill <= 1.0, "{n:?}: Fläche ragt hinaus: {fill}");
    }
    assert!(
        s.panes().active().pivot.is_none(),
        "Drehpunkt zurückgesetzt"
    );
}

#[test]
fn look_at_without_selection_waits_for_a_click() {
    use planora_app::state::PickFilter;
    use planora_render::Pick;
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::LookAt);
    assert_eq!(s.nav_tool, Some(NavTool::LookAt));
    // Klick ins Leere: Der Punkt trifft wirklich nichts, das Werkzeug bleibt aktiv, nichts dreht.
    let empty = pos2(300.0, 120.0);
    assert_eq!(
        s.pick_with(v(empty), viewport_size(), PickFilter::SELECT),
        None
    );
    let before = s.camera().rotation();
    r.click(&mut s, empty);
    assert_eq!(s.nav_tool, Some(NavTool::LookAt));
    assert_eq!(s.camera().rotation(), before);
    // Klick auf eine bekannte Fläche: Die getroffene Fläche wird angeblickt, das Werkzeug endet.
    let faces = PickFilter {
        edges: false,
        axes: false,
        ..PickFilter::SELECT
    };
    let Some(Pick::Face(f)) = s.pick_with(v(FREE.center()), viewport_size(), faces) else {
        panic!("in der Mitte liegt eine Fläche");
    };
    let n = planora_sketch::plane_of_face(&s.bodies[f.body].solid, f.face)
        .expect("eben")
        .z
        .as_vec3();
    r.click(&mut s, FREE.center());
    assert_eq!(s.nav_tool, None, "Werkzeug endet nach dem Blick");
    assert!(
        s.camera().back().dot(n) > 0.9999,
        "back {:?} statt {n:?}",
        s.camera().back()
    );
}

#[test]
fn look_at_click_on_an_origin_plane_looks_at_it() {
    let mut s = model();
    // Der Körper weicht nach hinten, davor liegt die Grundebene XZ frei.
    s.move_body(0, DVec3::new(0.0, 200.0, 0.0)).unwrap();
    s.set_origin_plane_shown(planora_feature::StandardPlane::XZ, true);
    let mut r = settled(&mut s);
    let at = screen_of(&s, DVec3::new(11.0, 0.0, 11.0));
    assert_eq!(
        s.look_target_at(v(at), viewport_size()),
        Some(planora_app::nav_tool::LookTarget::OriginPlane(
            planora_feature::StandardPlane::XZ,
        ))
    );
    s.start_nav_tool(NavTool::LookAt);
    r.click(&mut s, at);
    assert_eq!(s.nav_tool, None);
    assert!(
        s.camera().back().dot(glam::Vec3::Y).abs() > 0.9999,
        "back {:?}",
        s.camera().back()
    );
}

#[test]
fn sketch_look_at_uses_same_math() {
    let mut s = model();
    let sk = rect_sketch(&mut s);
    s.open_sketch(sk).unwrap();
    // Schräge, aus der Achse gedrehte Ausgangskamera.
    s.camera_mut().set_view(planora_render::ViewFace::Front);
    s.camera_mut().orbit_free(37.0, -23.0);
    let start = *s.camera();
    s.look_at_sketch();
    let a = s.camera().rotation();
    *s.camera_mut() = start;
    assert!(s.look_at(planora_app::nav_tool::LookTarget::Sketch(sk)));
    let b = s.camera().rotation();
    assert!(a.dot(b).abs() > 0.99999, "{a:?} gegen {b:?}");
}

#[test]
fn window_zoom_in_an_open_sketch_draws_the_frame_and_zooms() {
    let mut s = model();
    let sk = rect_sketch(&mut s);
    s.open_sketch(sk).unwrap();
    let mut r = settled(&mut s);
    assert_eq!(r.frame_rects(s.dark), 0);
    s.start_nav_tool(NavTool::WindowZoom);
    let d0 = s.camera().distance;
    let from = pos2(400.0, 250.0);
    let to = from + vec2(120.0, 80.0);
    r.frame(&mut s, NONE, vec![Event::PointerMoved(from)]);
    r.button(&mut s, PointerButton::Primary, NONE, from, true);
    for i in 1..=4 {
        let p = from + (to - from) * (i as f32 / 4.0);
        r.frame(&mut s, NONE, vec![Event::PointerMoved(p)]);
    }
    assert_eq!(r.frame_rects(s.dark), 1, "Rahmen während des Ziehens");
    assert!(s.window_zoom_drag.is_some());
    r.button(&mut s, PointerButton::Primary, NONE, to, false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(r.frame_rects(s.dark), 0, "Rahmen nach dem Loslassen weg");
    assert!(s.camera().distance < d0 * 0.6, "zoomt beim Loslassen");
    assert_eq!(s.nav_tool, Some(NavTool::WindowZoom));
    assert!(s.sketch_session.is_some(), "die Skizze bleibt offen");
}

// ---- ein anderer Befehl beendet das Navigationswerkzeug (Endreview 1) ----------------------------

impl AppRig {
    /// Klick ohne Ziehen an `p` (mit Bildern davor und danach, wie in der App).
    fn click(&mut self, p: Pos2) {
        let at = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: NONE,
        };
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![at(true)]);
        self.frame(vec![at(false)]);
        self.frame(vec![]);
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }
}

/// Bildschirmlage von `p` im aktiven Fenster der ganzen App.
fn app_screen(s: &AppState, p: DVec3) -> Pos2 {
    let pane = s.panes().active();
    let q = pane
        .camera
        .project(
            p.as_vec3(),
            Vec2::new(pane.rect.width(), pane.rect.height()),
        )
        .expect("im Bild");
    pane.rect.min + vec2(q.x, q.y)
}

/// Skizze auf XY mit zwei getrennten Rechtecken A (−60…−50) und B (−40…−30), Höhe 0…10; die
/// Skizze ist gewählt (Extrudieren wählt damit beide Profile vor).
fn two_profiles_ws() -> Workspace {
    let mut w = ws();
    let st = &mut w.active_tab_mut().state;
    let sk = st
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    st.open_sketch(sk).unwrap();
    {
        let sketch = st.session_sketch_mut().unwrap().1;
        sketch
            .add_rectangle(glam::DVec2::new(-60.0, 0.0), glam::DVec2::new(-50.0, 10.0))
            .unwrap();
        sketch
            .add_rectangle(glam::DVec2::new(-40.0, 0.0), glam::DVec2::new(-30.0, 10.0))
            .unwrap();
    }
    st.close_sketch();
    st.selected_feature = Some(sk);
    w.observe_history(false);
    w
}

/// Kamera senkrecht von oben; die Rechtecke liegen links der Bildmitte (dort steht das Fenster).
fn aim_top(s: &mut AppState) {
    s.camera_mut().set_view(planora_render::ViewFace::Top);
    s.camera_mut().target = glam::Vec3::new(0.0, 5.0, 0.0);
    s.camera_mut().distance = 120.0;
}

/// Gewählte Profile des offenen Fensters „Extrudieren“.
fn picked_profiles(rig: &mut AppRig) -> Vec<usize> {
    let t = rig.app.ws_mut().active_tab();
    let d = t.dialog.as_ref().expect("Extrudieren offen");
    d.profile_choice().expect("Profilwahl").1.to_vec()
}

/// Orbit läuft, dann startet „Extrudieren“: wie in Fusion endet der Orbit, und ein Klick in die
/// Ansicht schaltet ein Profil um statt zu drehen. Einmal über die Aktion (Taste, Menü), einmal direkt
/// wie ein Knopf ohne Aktion: Beides beendet das Werkzeug.
#[test]
fn starting_extrude_ends_the_orbit_and_the_click_picks_a_profile() {
    for via_action in [true, false] {
        let mut rig = AppRig::new(two_profiles_ws());
        aim_top(rig.state());
        rig.frame(vec![]);
        commands::run_action(rig.app.ws_mut(), Action::ViewOrbitFree);
        rig.frame(vec![]);
        assert_eq!(rig.state().nav_tool, Some(NavTool::Orbit));
        if via_action {
            commands::run_action(rig.app.ws_mut(), Action::ExtrudeSketch);
        } else {
            planora_app::app::do_create(rig.app.ws_mut(), planora_app::app::CreateKind::Extrusion);
        }
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert_eq!(
            rig.state().nav_tool,
            None,
            "Extrudieren beendet den Orbit (Aktion: {via_action})"
        );
        // Die gewählte Skizze wählt beide Profile vor.
        assert_eq!(picked_profiles(&mut rig), vec![0, 1], "beide vorgewählt");
        let rot = rig.state().camera().rotation();
        let b = app_screen(rig.state(), DVec3::new(-35.0, 5.0, 0.0));
        rig.click(b);
        assert_eq!(
            rig.state().camera().rotation(),
            rot,
            "der Klick dreht nicht"
        );
        assert_eq!(
            picked_profiles(&mut rig).len(),
            1,
            "der Klick schaltet das Profil B ab (Aktion: {via_action})"
        );
    }
}

/// Orbit läuft in der offenen Skizze, dann wird „Linie“ gewählt (Aktion oder Knopf der Leiste):
/// Der Orbit endet, zwei Klicks setzen eine Linie.
#[test]
fn choosing_line_in_a_sketch_ends_the_orbit_and_clicks_draw() {
    for via_action in [true, false] {
        let mut w = ws();
        {
            let st = &mut w.active_tab_mut().state;
            let sk = st
                .add_sketch(planora_feature::SketchPlane::Standard(
                    planora_app::state::StandardPlane::XY,
                ))
                .unwrap();
            st.open_sketch(sk).unwrap();
        }
        w.observe_history(false);
        let mut rig = AppRig::new(w);
        commands::run_action(rig.app.ws_mut(), Action::ViewOrbitFree);
        rig.frame(vec![]);
        assert_eq!(rig.state().nav_tool, Some(NavTool::Orbit));
        if via_action {
            commands::run_action(rig.app.ws_mut(), Action::SketchLine);
        } else {
            let (se, sk) = rig.state().session_sketch_mut().unwrap();
            se.choose_tool(sk, planora_app::sketch_state::Tool::Line);
        }
        rig.frame(vec![]);
        assert_eq!(
            rig.state().nav_tool,
            None,
            "Linie beendet den Orbit (Aktion: {via_action})"
        );
        let curves = |rig: &mut AppRig| rig.state().session_sketch().unwrap().curves().count();
        let n = curves(&mut rig);
        let rot = rig.state().camera().rotation();
        let c = rig.state().panes().active().rect.center();
        rig.click(c + vec2(-80.0, 30.0));
        rig.click(c + vec2(60.0, 30.0));
        assert_eq!(
            rig.state().camera().rotation(),
            rot,
            "die Klicks drehen nicht"
        );
        assert_eq!(
            curves(&mut rig),
            n + 1,
            "zwei Klicks setzen eine Linie (Aktion: {via_action})"
        );
    }
}

/// Ansichtsbefehle beenden den Orbit nicht: Stil, Einpassen, Kameraart, Start. Ein anderes
/// Navigationswerkzeug ersetzt ihn.
#[test]
fn view_commands_keep_the_orbit() {
    let mut rig = AppRig::new(ws());
    commands::run_action(rig.app.ws_mut(), Action::ViewOrbitFree);
    rig.frame(vec![]);
    for a in [
        Action::StyleWireframe,
        Action::ViewFit,
        Action::CameraPerspective,
        Action::ViewHome,
        Action::StyleShaded,
    ] {
        commands::run_action(rig.app.ws_mut(), a);
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert_eq!(rig.state().nav_tool, Some(NavTool::Orbit), "{a:?}");
    }
    commands::run_action(rig.app.ws_mut(), Action::ViewPanTool);
    rig.frame(vec![]);
    assert_eq!(
        rig.state().nav_tool,
        Some(NavTool::Pan),
        "Schwenken ersetzt den Orbit"
    );
}

// ---- Orbitmittelpunkt festlegen/zurücksetzen (O-A8) ----------------------------------------

/// Festlegen: Ein Klick ins Leere wartet weiter und lässt den alten Punkt stehen, der Klick auf
/// den Körper setzt denselben Punkt wie das Orbit-Werkzeug und beendet den Befehl. Der nächste
/// Klick wählt wieder.
#[test]
fn set_orbit_center_takes_the_next_click_on_the_model() {
    let mut s = model();
    let mut r = settled(&mut s);
    let at = FREE.center();
    s.start_nav_tool(NavTool::Orbit);
    r.click(&mut s, at);
    let expected = s.panes().active().pivot.expect("Orbit-Werkzeug setzt");
    s.end_nav_tool();

    let old = DVec3::new(1.0, 2.0, 3.0);
    s.panes_mut().active_mut().pivot = Some(old);
    let camera = *s.camera();
    s.start_nav_tool(NavTool::OrbitCenter);
    r.click(&mut s, EMPTY);
    assert_eq!(s.nav_tool, Some(NavTool::OrbitCenter), "wartet weiter");
    assert_eq!(s.panes().active().pivot, Some(old), "Leere ändert nichts");
    r.click(&mut s, at);
    assert_eq!(s.panes().active().pivot, Some(expected));
    assert_eq!(s.nav_tool, None, "ein Klick, dann fertig");
    assert_eq!(*s.camera(), camera, "die Ansicht bleibt stehen");
    assert!(s.selection.items().is_empty(), "der Klick wählt nichts");
    r.click(&mut s, at);
    assert!(!s.selection.items().is_empty(), "danach wird gewählt");
    assert_eq!(s.panes().active().pivot, Some(expected));
}

/// Ziehen mit links dreht und setzt beim Festlegen nichts; Umschalt+Mitte dreht weiter.
#[test]
fn set_orbit_center_ignores_left_drags() {
    let mut s = model();
    let mut r = settled(&mut s);
    s.start_nav_tool(NavTool::OrbitCenter);
    let camera = *s.camera();
    let from = FREE.center();
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        from,
        from + vec2(60.0, 20.0),
    );
    assert_eq!(*s.camera(), camera);
    assert_eq!(s.panes().active().pivot, None);
    assert_eq!(s.nav_tool, Some(NavTool::OrbitCenter));
    r.drag(
        &mut s,
        PointerButton::Middle,
        SHIFT,
        from,
        from + vec2(60.0, 20.0),
    );
    assert_ne!(*s.camera(), camera, "Umschalt+Mitte dreht");
    assert_eq!(s.nav_tool, Some(NavTool::OrbitCenter));
}

/// Fertige Skizze und Ebene tragen den Punkt ebenso.
#[test]
fn set_orbit_center_takes_sketch_curve_and_plane() {
    let mut s = AppState::new();
    rect_sketch(&mut s);
    s.camera_mut().home();
    s.camera_mut().target = glam::Vec3::new(20.0, 10.0, 0.0);
    s.camera_mut().distance = 100.0;
    let mut r = settled(&mut s);
    let on = DVec3::new(20.0, 10.0, 0.0);
    s.start_nav_tool(NavTool::OrbitCenter);
    let at = screen_of(&s, on);
    r.click(&mut s, at);
    let pivot = s.panes().active().pivot.expect("Skizzenkurve");
    assert!((pivot - on).length() < 0.1, "{pivot:?} statt {on:?}");
    assert_eq!(s.nav_tool, None);

    let mut s = AppState::new();
    s.set_origin_plane_shown(planora_feature::StandardPlane::XZ, true);
    s.camera_mut().home();
    let mut r = settled(&mut s);
    let on = DVec3::new(11.0, 0.0, 11.0);
    s.start_nav_tool(NavTool::OrbitCenter);
    let at = screen_of(&s, on);
    r.click(&mut s, at);
    let pivot = s.panes().active().pivot.expect("Grundebene");
    assert!((pivot - on).length() < 0.1, "{pivot:?} statt {on:?}");
    assert_eq!(s.nav_tool, None);
}

/// In der offenen Skizze zeigt die Liste die Einträge auch: Der Klick auf einen Körper setzt den
/// Punkt, die Skizze bleibt, wie sie ist.
#[test]
fn set_orbit_center_works_in_an_open_sketch() {
    let mut s = model();
    let sk = rect_sketch(&mut s);
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    let mut r = settled(&mut s);
    let edits = s.document.edit_count();
    s.start_nav_tool(NavTool::OrbitCenter);
    r.click(&mut s, FREE.center());
    assert!(s.panes().active().pivot.is_some());
    assert_eq!(s.nav_tool, None);
    assert!(s.session_sketch().is_some(), "Skizze bleibt offen");
    assert_eq!(s.document.edit_count(), edits);
}

/// Als Befehl: startet das Werkzeug, Esc bricht ab und behält den alten Punkt; Zurücksetzen
/// entfernt ihn und lässt ein laufendes Navigationswerkzeug stehen. Nichts davon ist ein
/// Rückgängig-Schritt oder markiert das Dokument als geändert.
#[test]
fn orbit_center_commands_keep_the_document_clean() {
    let (set, reset) = (Action::ViewSetOrbitCenter, Action::ViewResetOrbitCenter);
    assert_eq!(set.id(), "ansicht.orbitmittelpunkt_festlegen");
    assert_eq!(reset.id(), "ansicht.orbitmittelpunkt_zuruecksetzen");
    let mut w = ws();
    {
        let st = &mut w.active_tab_mut().state;
        st.create_box(DVec3::splat(100.0)).unwrap();
        st.camera_mut().home();
    }
    w.observe_history(false);
    w.active_tab_mut().history_mut().mark_saved();
    let mut rig = AppRig::new(w);
    let undo = rig.app.ws_mut().active_tab().history().undo_len();
    let click = |rig: &mut AppRig, at: Pos2| {
        rig.frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            rig.frame(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: NONE,
            }]);
        }
        rig.frame(vec![]);
    };

    commands::run_action(rig.app.ws_mut(), set);
    rig.frame(vec![]);
    let st = &rig.app.ws_mut().active_tab().state;
    assert_eq!(st.nav_tool, Some(NavTool::OrbitCenter));
    let at = app_screen(st, DVec3::new(50.0, 50.0, 100.0));
    click(&mut rig, at);
    let st = &rig.app.ws_mut().active_tab().state;
    let pivot = st.panes().active().pivot.expect("Klick setzt den Punkt");
    assert_eq!(st.nav_tool, None);

    commands::run_action(rig.app.ws_mut(), set);
    rig.frame(vec![]);
    rig.frame(vec![esc()]);
    let st = &rig.app.ws_mut().active_tab().state;
    assert_eq!(st.nav_tool, None, "Esc bricht ab");
    assert_eq!(st.panes().active().pivot, Some(pivot), "alter Punkt bleibt");

    commands::run_action(rig.app.ws_mut(), Action::ViewOrbitConstrained);
    commands::run_action(rig.app.ws_mut(), reset);
    rig.frame(vec![]);
    let tab = rig.app.ws_mut().active_tab();
    assert_eq!(tab.state.panes().active().pivot, None);
    assert_eq!(
        tab.state.nav_tool,
        Some(NavTool::Orbit),
        "Orbit läuft weiter"
    );
    assert!(!tab.is_dirty(), "nicht geändert");
    assert_eq!(tab.history().undo_len(), undo);
}
