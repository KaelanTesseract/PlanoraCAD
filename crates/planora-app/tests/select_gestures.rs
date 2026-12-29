//! Ziehauswahl der 3D-Ansicht (TP 8 Task 5): Linksziehen zieht ein Fenster auf statt zu drehen,
//! Umschalt+Mitte dreht weiter, Esc und Rechtsklick brechen ab, Malen sammelt, was unter dem Weg
//! liegt, der Würfel dreht fest mit links, die Tasten 1/2/3 wählen das Werkzeug, in der Skizze
//! schwenkt Umschalt+links nicht mehr. Ohne Fenster: Rohereignisse je Bild gegen einen
//! egui-Kontext (wie `keymap_mouse`), für die Tasten die ganze App.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use glam::Vec2;
use planora_app::app::{self, PlanoraApp};
use planora_app::keymap::{Action, Binding, Gesture, Keymap, MouseButton, mouse};
use planora_app::select_drag::{self, DragSelect};
use planora_app::select_filter::{Priority, SelectTool};
use planora_app::state::{AppState, StandardPlane};
use planora_app::window_select::{self, Region};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme, viewport};
use planora_feature::SketchPlane;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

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

    /// Drücken an `from` (ohne Loslassen) und in `steps` Schritten nach `to`.
    fn press_and_move(
        &mut self,
        s: &mut AppState,
        b: PointerButton,
        mods: Modifiers,
        from: Pos2,
        to: Pos2,
        steps: usize,
    ) {
        self.frame(s, mods, vec![]);
        self.frame(s, mods, vec![Event::PointerMoved(from)]);
        self.frame(
            s,
            mods,
            vec![
                Event::PointerMoved(from),
                Event::PointerButton {
                    pos: from,
                    button: b,
                    pressed: true,
                    modifiers: mods,
                },
            ],
        );
        for i in 1..=steps {
            let p = from + (to - from) * (i as f32 / steps as f32);
            self.frame(s, mods, vec![Event::PointerMoved(p)]);
        }
    }

    /// Ganzer Zug mit `b` und `mods` von `from` nach `to` in sechs Schritten.
    fn drag(&mut self, s: &mut AppState, b: PointerButton, mods: Modifiers, from: Pos2, to: Pos2) {
        self.press_and_move(s, b, mods, from, to, 6);
        self.button(s, b, mods, to, false);
        self.frame(s, NONE, vec![]);
    }
}

fn model() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(100.0)).unwrap();
    s.camera_mut().home();
    s
}

fn sketch() -> AppState {
    let mut s = AppState::new();
    let i = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(i).unwrap();
    s
}

fn angles(s: &AppState) -> (f32, f32) {
    (s.camera().yaw(), s.camera().pitch())
}

fn v(p: Pos2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// Fenster über (fast) die ganze Ansicht, links oben begonnen (nicht am Würfel).
const ALL_FROM: Pos2 = pos2(5.0, 5.0);
const ALL_TO: Pos2 = pos2(795.0, 595.0);

#[test]
fn left_drag_in_model_draws_window_not_orbit() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let (a, t) = (angles(&s), s.camera().target);
    r.drag(&mut s, PointerButton::Primary, NONE, ALL_FROM, ALL_TO);
    assert_eq!(angles(&s), a, "Linksziehen dreht nicht mehr");
    assert_eq!(s.camera().target, t, "Linksziehen schwenkt nicht");
    let region = Region::Rect {
        a: v(ALL_FROM),
        b: v(ALL_TO),
    };
    let expected = window_select::find(&s, s.camera(), viewport_size(), &region, &s.tools.filter);
    assert!(expected.contains(&Pick::Body(0)), "{expected:?}");
    assert_eq!(
        s.selection.items(),
        expected.as_slice(),
        "Auswahl = Treffer"
    );
    assert!(
        s.drag_select.is_none(),
        "nach dem Loslassen kein Ziehen mehr"
    );
}

#[test]
fn window_preview_follows_the_drag_until_it_gets_slow() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    r.press_and_move(&mut s, PointerButton::Primary, NONE, ALL_FROM, ALL_TO, 6);
    let d: &DragSelect = s.drag_select.as_ref().expect("Ziehen läuft");
    assert_eq!(d.tool, SelectTool::Window);
    assert!(s.selection.is_empty(), "vor dem Loslassen nichts gewählt");
    assert!(s.drag_preview().contains(&Pick::Body(0)), "Vorschau");
    assert!(s.is_hovered(&Pick::Body(0)));
    assert!(s.scene_marks().0.previews.contains(&Pick::Body(0)));
    // Zu langsam gewesen: nur noch der Rahmen.
    s.drag_select.as_mut().unwrap().preview_off = true;
    s.drag_select.as_mut().unwrap().picks.clear();
    r.frame(&mut s, NONE, vec![Event::PointerMoved(pos2(790.0, 590.0))]);
    assert!(s.drag_preview().is_empty(), "ohne Vorschau");
    r.button(
        &mut s,
        PointerButton::Primary,
        NONE,
        pos2(790.0, 590.0),
        false,
    );
    assert!(
        s.selection.contains(&Pick::Body(0)),
        "Loslassen wählt trotzdem"
    );
    assert!(select_drag::PREVIEW_BUDGET.as_millis() == 8);
}

#[test]
fn shift_middle_still_orbits() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    let (a, t) = (angles(&s), s.camera().target);
    r.drag(
        &mut s,
        PointerButton::Middle,
        SHIFT,
        pos2(400.0, 300.0),
        pos2(470.0, 340.0),
    );
    assert_ne!(angles(&s), a, "Umschalt+Mitte dreht");
    assert_eq!(s.camera().target, t);
    assert!(s.selection.is_empty(), "Mitte wählt nicht");
    // Mitte schwenkt weiter.
    let t = s.camera().target;
    r.drag(
        &mut s,
        PointerButton::Middle,
        NONE,
        pos2(400.0, 300.0),
        pos2(470.0, 340.0),
    );
    assert_ne!(s.camera().target, t, "Mitte schwenkt");
}

#[test]
fn escape_aborts_drag_and_keeps_selection() {
    for abort in ["esc", "right"] {
        let mut r = Rig::new();
        let mut s = model();
        r.frame(&mut s, NONE, vec![]);
        s.set_selection(Some(Pick::OriginPlane(StandardPlane::XY)));
        let before = s.selection.clone();
        let a = angles(&s);
        r.press_and_move(
            &mut s,
            PointerButton::Primary,
            NONE,
            ALL_FROM,
            pos2(400.0, 300.0),
            4,
        );
        assert!(s.drag_select.is_some(), "{abort}: Ziehen läuft");
        let event = if abort == "esc" {
            Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: NONE,
            }
        } else {
            Event::PointerButton {
                pos: pos2(400.0, 300.0),
                button: PointerButton::Secondary,
                pressed: true,
                modifiers: NONE,
            }
        };
        r.frame(&mut s, NONE, vec![event]);
        assert!(s.drag_preview().is_empty(), "{abort}: keine Vorschau mehr");
        r.frame(&mut s, NONE, vec![Event::PointerMoved(ALL_TO)]);
        r.button(&mut s, PointerButton::Primary, NONE, ALL_TO, false);
        if abort == "right" {
            r.button(&mut s, PointerButton::Secondary, NONE, ALL_TO, false);
        }
        r.frame(&mut s, NONE, vec![]);
        assert_eq!(s.selection, before, "{abort}: Auswahl unverändert");
        assert!(s.drag_select.is_none(), "{abort}");
        assert_eq!(angles(&s), a, "{abort}: nicht gedreht");
    }
}

#[test]
fn shift_and_ctrl_drag_add_and_toggle() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    s.set_selection(Some(Pick::OriginPlane(StandardPlane::XY)));
    r.drag(&mut s, PointerButton::Primary, SHIFT, ALL_FROM, ALL_TO);
    assert!(s.selection.contains(&Pick::OriginPlane(StandardPlane::XY)));
    assert!(s.selection.contains(&Pick::Body(0)), "Umschalt fügt hinzu");
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..NONE
    };
    r.drag(&mut s, PointerButton::Primary, ctrl, ALL_FROM, ALL_TO);
    assert!(!s.selection.contains(&Pick::Body(0)), "Strg schaltet um");
    assert!(s.selection.contains(&Pick::OriginPlane(StandardPlane::XY)));
}

#[test]
fn paint_collects_faces_under_path() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let mut tools = s.tools.clone();
    tools.select_tool(SelectTool::Paint);
    tools.set_priority(Some(Priority::Face));
    s.set_tools(tools);
    // Zeile 310, nicht 300: Durch 300 läuft der Weg genau durch die vordere Würfelecke, wo drei
    // Flächen zusammenstoßen; dort trifft ein einzelner Bildpunkt je nach Rundung (ulp der
    // Blickmatrix) die Deckfläche, die Malproben im Abstand `PAINT_STEP` nie (TP 8 E2 Task 8).
    let (from, to) = (pos2(300.0, 310.0), pos2(680.0, 310.0));
    // Erwartung: was ein Klick an jedem Bildpunkt des Wegs wählt.
    let mut expected: Vec<Pick> = Vec::new();
    for i in 0..=380 {
        let at = Vec2::new(from.x + i as f32, from.y);
        if let Some(p) = s.select_pick_at(at, viewport_size())
            && !expected.contains(&p)
        {
            expected.push(p);
        }
    }
    assert!(
        expected.len() >= 2,
        "Weg über mehrere Flächen: {expected:?}"
    );
    assert!(expected.iter().all(|p| matches!(p, Pick::Face(_))));
    let a = angles(&s);
    r.drag(&mut s, PointerButton::Primary, NONE, from, to);
    let mut got = s.selection.items().to_vec();
    got.sort_by_key(|p| format!("{p:?}"));
    expected.sort_by_key(|p| format!("{p:?}"));
    assert_eq!(got, expected, "Malen sammelt jede Fläche unter dem Weg");
    assert_eq!(angles(&s), a);
}

#[test]
fn cube_left_drag_still_orbits() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    let start = viewport::cube_rect(FREE).center();
    let (a, t) = (angles(&s), s.camera().target);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        start,
        start + vec2(-30.0, 12.0),
    );
    assert_ne!(angles(&s), a, "Würfel dreht mit links");
    assert!(s.selection.is_empty(), "Würfel zieht kein Fenster");
    assert!(s.drag_select.is_none());
    // Auch mit einer Belegung ohne Linksziehen (Vorgabe) und unabhängig von ihr: Umschalt+links
    // schwenkt am Würfel nicht mehr.
    let a = angles(&s);
    r.drag(
        &mut s,
        PointerButton::Primary,
        SHIFT,
        start,
        start + vec2(-30.0, 12.0),
    );
    assert_eq!(
        s.camera().target,
        t,
        "Umschalt+links am Würfel schwenkt nicht"
    );
    assert_eq!(angles(&s), a, "Umschalt+links am Würfel dreht nicht");
    // Eine eigene Belegung ändert den Würfel nicht.
    r.km = Keymap::defaults();
    r.km.swap(
        Action::ViewPan,
        0,
        Binding::Mouse(Gesture::Drag {
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
            alt: false,
        }),
    );
    let (a, t) = (angles(&s), s.camera().target);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        start,
        start + vec2(-30.0, 12.0),
    );
    assert_ne!(angles(&s), a, "Würfel dreht fest");
    assert_eq!(s.camera().target, t, "Würfel schwenkt nicht");
}

#[test]
fn left_drag_bound_to_orbit_navigates_instead_of_selecting() {
    let mut r = Rig::new();
    r.km.swap(
        Action::ViewOrbit,
        0,
        Binding::Mouse(Gesture::Drag {
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
            alt: false,
        }),
    );
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    let a = angles(&s);
    r.drag(
        &mut s,
        PointerButton::Primary,
        NONE,
        pos2(400.0, 300.0),
        pos2(470.0, 340.0),
    );
    assert_ne!(angles(&s), a, "eigene Belegung dreht");
    assert!(s.selection.is_empty());
}

#[test]
fn no_drag_select_while_a_pick_mode_is_active() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    // Ein Wahlmodus mit Einzelfeldern („Messen“); Felder mit mehreren Werten (Verrunden) füllt
    // das Fenster seit Task 6 (`window_target`).
    s.measure_pick = Some(planora_app::measure_dialog::MeasurePick {
        filter: Default::default(),
        snap_on: false,
        hover: None,
        clicked: None,
    });
    assert!(s.view_select_blocked());
    let a = angles(&s);
    r.drag(&mut s, PointerButton::Primary, NONE, ALL_FROM, ALL_TO);
    assert!(s.selection.is_empty(), "kein Fenster im Wahlmodus");
    assert!(s.drag_select.is_none());
    assert_eq!(angles(&s), a, "und keine Drehung");
    s.measure_pick = None;
    assert!(!s.view_select_blocked());
}

#[test]
fn freehand_lasso_selects_like_find() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let mut tools = s.tools.clone();
    tools.select_tool(SelectTool::Freehand);
    s.set_tools(tools);
    // Großes Dreieck im Uhrzeigersinn um die Ansichtsmitte, Ende rechts vom Anfang (Fenster).
    let pts = [
        pos2(10.0, 10.0),
        pos2(790.0, 10.0),
        pos2(790.0, 590.0),
        pos2(10.0, 590.0),
        pos2(12.0, 30.0),
    ];
    r.frame(&mut s, NONE, vec![Event::PointerMoved(pts[0])]);
    r.button(&mut s, PointerButton::Primary, NONE, pts[0], true);
    let mut path = vec![v(pts[0])];
    for w in pts.windows(2) {
        for i in 1..=20 {
            let p = w[0] + (w[1] - w[0]) * (i as f32 / 20.0);
            r.frame(&mut s, NONE, vec![Event::PointerMoved(p)]);
            path.push(v(p));
        }
    }
    let lasso = s.drag_select.as_ref().unwrap().points.clone();
    r.button(&mut s, PointerButton::Primary, NONE, pts[4], false);
    let expected = window_select::find(
        &s,
        s.camera(),
        viewport_size(),
        &Region::Lasso(lasso),
        &s.tools.filter,
    );
    assert!(expected.contains(&Pick::Body(0)));
    assert_eq!(s.selection.items(), expected.as_slice());
}

#[test]
fn sketch_shift_left_drag_no_longer_pans() {
    let mut r = Rig::new();
    let mut s = sketch();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let t = s.camera().target;
    r.drag(
        &mut s,
        PointerButton::Primary,
        SHIFT,
        pos2(400.0, 300.0),
        pos2(470.0, 340.0),
    );
    assert_eq!(
        s.camera().target,
        t,
        "Umschalt+links schwenkt in der Skizze nicht mehr"
    );
    r.drag(
        &mut s,
        PointerButton::Middle,
        NONE,
        pos2(400.0, 300.0),
        pos2(470.0, 340.0),
    );
    assert_ne!(s.camera().target, t, "Mitte schwenkt in der Skizze");
    assert!(
        s.drag_select.is_none(),
        "in der Skizze keine Ziehauswahl der Ansicht"
    );
}

#[test]
fn view_defaults_have_no_left_drag() {
    let km = Keymap::defaults();
    for a in [Action::ViewPan, Action::ViewOrbit] {
        assert!(
            km.bindings(a).iter().all(|b| !matches!(
                b,
                Binding::Mouse(Gesture::Drag {
                    button: MouseButton::Left,
                    ..
                })
            )),
            "{a:?}"
        );
    }
}

// ---- Tasten und Menü (ganze App) --------------------------------------------------------------

fn ws() -> Workspace {
    let root = common::temp_root("planora-select-gestures");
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

    fn press(&mut self, k: Key) {
        self.frame(vec![Event::Key {
            key: k,
            physical_key: Some(k),
            pressed: true,
            repeat: false,
            modifiers: NONE,
        }]);
        self.frame(vec![]);
    }

    fn tool(&mut self) -> SelectTool {
        self.app.ws_mut().active_tab().state.tools.tool
    }
}

#[test]
fn keys_1_2_3_switch_tool() {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(20.0))
        .unwrap();
    let mut rig = AppRig::new(w);
    assert_eq!(rig.tool(), SelectTool::Window, "Vorgabe Fensterauswahl");
    rig.press(Key::Num2);
    assert_eq!(rig.tool(), SelectTool::Freehand);
    rig.press(Key::Num3);
    assert_eq!(rig.tool(), SelectTool::Paint);
    rig.press(Key::Num1);
    assert_eq!(rig.tool(), SelectTool::Window);
    // Der Wechsel gilt für alle Tabs.
    rig.press(Key::Num3);
    rig.app.ws_mut().new_tab();
    rig.frame(vec![]);
    rig.frame(vec![]);
    assert_eq!(
        rig.tool(),
        SelectTool::Paint,
        "neuer Tab übernimmt das Werkzeug"
    );
}

#[test]
fn select_actions_toggle_priority_and_through() {
    let mut w = ws();
    use planora_app::commands;
    commands::run_action(&mut w, Action::SelectPriorityFace);
    let t = w.active_tab().state.tools.clone();
    assert_eq!(t.priority, Some(Priority::Face));
    assert!(t.filter.body_faces && !t.filter.bodies);
    commands::run_action(&mut w, Action::SelectPriorityFace);
    let t = w.active_tab().state.tools.clone();
    assert_eq!(t.priority, None, "erneut: aufgehoben");
    assert!(t.filter.bodies, "Filter zurück");
    assert!(!t.filter.through);
    commands::run_action(&mut w, Action::SelectThrough);
    assert!(w.active_tab().state.tools.filter.through);
    commands::run_action(&mut w, Action::SelectThrough);
    assert!(!w.active_tab().state.tools.filter.through);
    // Vorgaben: 1/2/3, Priorität und „Durch alles wählen“ ohne Taste.
    let km = Keymap::defaults();
    for (a, k) in [
        (Action::SelectWindow, "1"),
        (Action::SelectFreehand, "2"),
        (Action::SelectPaint, "3"),
    ] {
        assert_eq!(planora_app::keymap::shortcut_hint(&km, a), k, "{a:?}");
    }
    for a in [
        Action::SelectPriorityBody,
        Action::SelectPriorityFace,
        Action::SelectPriorityEdge,
        Action::SelectThrough,
    ] {
        assert!(km.bindings(a).is_empty(), "{a:?}");
    }
}

#[test]
fn select_menu_lists_tools_priority_and_filters() {
    let mut w = ws();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut texts = String::new();
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| app::select_menu(ui, &mut w));
        texts = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    let lines: Vec<&str> = texts.lines().collect();
    for want in [
        "Fensterauswahl",
        "Freihandauswahl",
        "Malauswahl",
        "1",
        "2",
        "3",
        "Auswahlpriorität",
        "Auswahlfilter",
    ] {
        assert!(lines.contains(&want), "{want}: {lines:?}");
    }
}

// ---- Nacharbeit aus der Abschlussprüfung ------------------------------------------------------

/// Abschlussprüfung Important 2: Rechtsklick bricht das Fenster ab; Loslassen erst links, dann
/// rechts über einer nicht gewählten Fläche wählt nichts und öffnet kein Körpermenü.
#[test]
fn right_abort_then_release_over_a_face_changes_nothing() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    s.set_selection(Some(Pick::OriginPlane(StandardPlane::XY)));
    let before = s.selection.clone();
    let over = FREE.center();
    let hit = s.select_click_at(v(over), viewport_size());
    assert!(
        matches!(
            hit,
            Some(planora_app::plane_dialog::PlaneClick::View(
                Pick::Face(_) | Pick::Edge(_) | Pick::Vertex { .. }
            ))
        ),
        "Körper unter dem Zeiger: {hit:?}"
    );
    // Beide Reihenfolgen des Loslassens: erst links, dann rechts, und umgekehrt.
    for left_first in [true, false] {
        r.press_and_move(&mut s, PointerButton::Primary, NONE, ALL_FROM, over, 4);
        assert!(s.drag_select.is_some(), "Ziehen läuft");
        r.button(&mut s, PointerButton::Secondary, NONE, over, true);
        assert!(s.drag_select.as_ref().is_some_and(|d| d.cancelled));
        let order = if left_first {
            [PointerButton::Primary, PointerButton::Secondary]
        } else {
            [PointerButton::Secondary, PointerButton::Primary]
        };
        for b in order {
            r.button(&mut s, b, NONE, over, false);
        }
        r.frame(&mut s, NONE, vec![]);
        assert_eq!(s.selection, before, "{left_first}: Abbruch wählt nichts");
        assert!(s.marking.is_none(), "{left_first}: kein Markierungsmenü");
        assert!(!s.drag_right_abort, "{left_first}: Merker wieder aus");
        // Abstand, damit kein Doppelklick entsteht.
        for _ in 0..40 {
            r.frame(&mut s, NONE, vec![]);
        }
    }
    // Der nächste Rechtsklick gilt wieder.
    r.button(&mut s, PointerButton::Secondary, NONE, over, true);
    r.button(&mut s, PointerButton::Secondary, NONE, over, false);
    r.frame(&mut s, NONE, vec![]);
    assert!(
        s.marking.as_ref().is_some_and(|m| m.is_open()),
        "Rechtsklick danach öffnet das Menü"
    );
}

/// Abschlussprüfung Minor 1: Ein Klick, bei dem die Maus bis zu egui's Klicktoleranz
/// (`max_click_dist`, 6 Punkte) wackelt, bleibt ein Klick; erst darüber beginnt ein Fenster.
#[test]
fn click_with_small_wobble_stays_a_click() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let at = FREE.center();
    let to = at + vec2(5.0, 0.0);
    let Some(planora_app::plane_dialog::PlaneClick::View(hit)) =
        s.select_click_at(v(to), viewport_size())
    else {
        panic!("Treffer unter dem Zeiger");
    };
    r.press_and_move(&mut s, PointerButton::Primary, NONE, at, to, 2);
    assert!(s.drag_select.is_none(), "5 Punkte: noch kein Fenster");
    r.button(&mut s, PointerButton::Primary, NONE, to, false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(s.selection.items(), &[hit], "ein Klick wählt");
    // Über der Toleranz beginnt das Fenster.
    r.press_and_move(
        &mut s,
        PointerButton::Primary,
        NONE,
        at,
        at + vec2(8.0, 0.0),
        2,
    );
    assert!(s.drag_select.is_some(), "8 Punkte: Fenster");
    r.button(
        &mut s,
        PointerButton::Primary,
        NONE,
        at + vec2(8.0, 0.0),
        false,
    );
    r.frame(&mut s, NONE, vec![]);
}

/// Abschlussprüfung Important 1: Esc während eines Fensters in einem Dialogfeld bricht nur den
/// Rahmen ab; der Dialog (Schwerpunkt) bleibt offen mit seinen Körpern.
#[test]
fn escape_during_field_window_keeps_the_dialog() {
    let mut w = ws();
    {
        let s = &mut w.active_tab_mut().state;
        s.create_box(DVec3::splat(100.0)).unwrap();
        s.camera_mut().home();
    }
    w.observe_history(false);
    w.active_tab_mut().state.set_selection(Some(Pick::Body(0)));
    planora_app::commands::run_action(&mut w, Action::CenterOfMass);
    let mut r = AppRig::new(w);
    let bodies = |r: &mut AppRig| {
        r.app
            .ws_mut()
            .active_tab()
            .com_dialog
            .as_ref()
            .map(|d| d.bodies.clone())
    };
    let before = bodies(&mut r).expect("Schwerpunkt offen");
    assert_eq!(before.len(), 1);
    // Links in der freien Fläche: Das Fenster „Schwerpunkt“ steht rechts.
    let (from, to) = (pos2(420.0, 250.0), pos2(620.0, 450.0));
    let press = |down| Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: down,
        modifiers: NONE,
    };
    r.frame(vec![Event::PointerMoved(from)]);
    r.frame(vec![Event::PointerMoved(from), press(true)]);
    for i in 1..=4 {
        r.frame(vec![Event::PointerMoved(
            from + (to - from) * (i as f32 / 4.0),
        )]);
    }
    let drag = |r: &mut AppRig| r.app.ws_mut().active_tab().state.drag_select.clone();
    assert!(drag(&mut r).is_some(), "Fenster im Feld läuft");
    r.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: NONE,
    }]);
    assert!(
        drag(&mut r).is_some_and(|d| d.cancelled),
        "Rahmen abgebrochen"
    );
    assert_eq!(bodies(&mut r), Some(before.clone()), "Dialog bleibt offen");
    r.frame(vec![Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: NONE,
    }]);
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(drag(&mut r).is_none());
    assert_eq!(bodies(&mut r), Some(before), "Körper unverändert");
}

/// Handtest-Befund 3 (wie Fusion): Ein Klick ins Leere leert alles, auch den aktiven Körper
/// (Baumzeile, „Eigenschaften“ zeigt „Nichts ausgewählt.“); ebenso ein Fenster ohne Treffer.
#[test]
fn empty_click_and_empty_window_clear_the_active_body() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let empty = FREE.min + vec2(8.0, 8.0);
    assert!(
        s.select_click_at(v(empty), viewport_size()).is_none(),
        "links oben ist leer"
    );
    let click = |r: &mut Rig, s: &mut AppState, at: Pos2| {
        r.frame(s, NONE, vec![Event::PointerMoved(at)]);
        r.button(s, PointerButton::Primary, NONE, at, true);
        r.button(s, PointerButton::Primary, NONE, at, false);
        r.frame(s, NONE, vec![]);
    };
    click(&mut r, &mut s, FREE.center());
    assert!(!s.selection.is_empty(), "Klick auf den Quader wählt");
    assert_eq!(s.selected_body, Some(0));
    click(&mut r, &mut s, empty);
    assert!(s.selection.is_empty(), "Klick ins Leere leert die Auswahl");
    assert_eq!(s.selected_body, None, "und den aktiven Körper");
    assert_eq!(s.selected_feature, None);
    // Ein Fenster ohne Treffer (links oben, ersetzen) leert ebenso.
    click(&mut r, &mut s, FREE.center());
    assert_eq!(s.selected_body, Some(0));
    let to = empty + vec2(20.0, 20.0);
    assert!(
        window_select::find(
            &s,
            s.camera(),
            viewport_size(),
            &Region::Rect {
                a: v(empty),
                b: v(to)
            },
            &s.tools.filter.clone()
        )
        .is_empty()
    );
    r.drag(&mut s, PointerButton::Primary, NONE, empty, to);
    assert!(
        s.selection.is_empty(),
        "Fenster ohne Treffer leert die Auswahl"
    );
    assert_eq!(s.selected_body, None, "und den aktiven Körper");
    // Umschalt-Klick ins Leere lässt alles, wie es ist.
    click(&mut r, &mut s, FREE.center());
    r.frame(&mut s, SHIFT, vec![Event::PointerMoved(empty)]);
    r.button(&mut s, PointerButton::Primary, SHIFT, empty, true);
    r.button(&mut s, PointerButton::Primary, SHIFT, empty, false);
    r.frame(&mut s, NONE, vec![]);
    assert!(!s.selection.is_empty(), "Umschalt-Klick ins Leere behält");
    assert_eq!(s.selected_body, Some(0));
}

/// Wie [`empty_click_and_empty_window_clear_the_active_body`]: Esc in der Ansicht leert die
/// Auswahl samt aktivem Körper.
#[test]
fn escape_clears_the_active_body() {
    let mut r = Rig::new();
    let mut s = model();
    r.frame(&mut s, NONE, vec![]);
    r.frame(&mut s, NONE, vec![]);
    let at = FREE.center();
    r.frame(&mut s, NONE, vec![Event::PointerMoved(at)]);
    r.button(&mut s, PointerButton::Primary, NONE, at, true);
    r.button(&mut s, PointerButton::Primary, NONE, at, false);
    r.frame(&mut s, NONE, vec![]);
    assert_eq!(s.selected_body, Some(0), "Klick auf den Quader");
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
    assert!(s.selection.is_empty(), "Esc leert die Auswahl");
    assert_eq!(s.selected_body, None, "und den aktiven Körper");
}
