//! Navigationsleiste und Menü „Ansicht“ (TP 8 E2 Task 15, Spec §5.3). Bilder bei 1920×1080.

mod common;

use common::{Screen, Seen};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::nav_bar::{self, NavButton};
use planora_app::nav_tool::{NavTool, OrbitKind};
use planora_app::shell::ShellState;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::{app, viewport};
use planora_feature::{CameraMode, SketchPlane, StandardPlane};
use planora_i18n::tr;
use planora_project::config::Config;
use planora_render::VisualStyle;

/// Das freie Rechteck mit dem Browser links (wie im Programm).
const FREE: Rect = Rect {
    min: pos2(300.0, 90.0),
    max: pos2(1600.0, 1050.0),
};

fn press(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Ansicht mit Leiste in einem dauerhaften Kontext.
struct Rig {
    screen: Screen,
    state: AppState,
}

impl Rig {
    fn new(state: AppState) -> Rig {
        Rig {
            screen: Screen::new(1920.0, 1080.0),
            state,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        let state = &mut self.state;
        self.screen.frame_ui(events, &mut |ui| {
            viewport::show_in(ui, state, Some(FREE));
        })
    }

    fn settle(&mut self) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = self.frame(vec![]);
        }
        seen
    }

    fn rect(&self, b: NavButton) -> Rect {
        nav_bar::button_rect(&self.screen.ctx, b)
            .unwrap_or_else(|| panic!("{b:?} nicht gezeichnet"))
    }

    fn click(&mut self, p: Pos2) -> Vec<Seen> {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![press(p, true)]);
        self.frame(vec![press(p, false)]);
        self.settle()
    }

    fn click_button(&mut self, b: NavButton) -> Vec<Seen> {
        let p = self.rect(b).center();
        self.click(p)
    }

    /// Klick auf den ersten Text `text` (Eintrag einer offenen Liste).
    fn click_text(&mut self, seen: &[Seen], text: &str) -> Vec<Seen> {
        let at = seen
            .iter()
            .find(|s| s.text == text)
            .unwrap_or_else(|| panic!("„{text}“ nicht zu sehen: {}", common::join(seen)))
            .rect
            .center();
        self.click(at)
    }
}

fn rig() -> Rig {
    let mut r = Rig::new(AppState::new());
    r.settle();
    r
}

#[test]
fn bar_sits_bottom_center_of_free_rect() {
    let size = nav_bar::bar_size();
    let bar = nav_bar::bar_rect(FREE, size);
    assert!((bar.center().x - FREE.center().x).abs() <= 1.0, "{bar:?}");
    assert!(FREE.contains_rect(bar), "{bar:?} in {FREE:?}");
    assert!(bar.bottom() > FREE.bottom() - 40.0, "unten: {bar:?}");
    // Im Bild: die gezeichneten Knöpfe liegen mittig in der Leiste und im freien Rechteck.
    let r = rig();
    let (first, last) = (r.rect(NavButton::Orbit), r.rect(NavButton::Viewports));
    let mid = (first.left() + last.right()) / 2.0;
    assert!((mid - FREE.center().x).abs() <= 1.0, "Mitte {mid}");
    for b in [
        NavButton::Orbit,
        NavButton::LookAt,
        NavButton::Pan,
        NavButton::Zoom,
        NavButton::Fit,
        NavButton::Display,
        NavButton::Viewports,
    ] {
        assert!(FREE.contains_rect(r.rect(b)), "{b:?}");
    }
    // Fusion-Reihenfolge von links nach rechts.
    let xs: Vec<f32> = [
        NavButton::Orbit,
        NavButton::LookAt,
        NavButton::Pan,
        NavButton::Zoom,
        NavButton::Fit,
        NavButton::Display,
        NavButton::Viewports,
    ]
    .map(|b| r.rect(b).left())
    .to_vec();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
}

#[test]
fn bar_visible_while_sketching() {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let mut r = Rig::new(s);
    r.settle();
    assert!(r.state.open_sketch_id().is_some());
    assert!(FREE.contains_rect(r.rect(NavButton::Fit)));
    // Bedienbar: Schwenken startet das Werkzeug in der offenen Skizze.
    r.click_button(NavButton::Pan);
    assert_eq!(r.state.nav_tool, Some(NavTool::Pan));
    assert!(r.state.open_sketch_id().is_some(), "Skizze bleibt offen");
}

#[test]
fn buttons_start_the_tools_and_show_them_pressed() {
    let mut r = rig();
    for (b, tool) in [
        (NavButton::Pan, NavTool::Pan),
        (NavButton::Zoom, NavTool::Zoom),
        (NavButton::Orbit, NavTool::Orbit),
    ] {
        r.click_button(b);
        assert_eq!(r.state.nav_tool, Some(tool), "{b:?}");
    }
    // Einpassen ist kein Werkzeug und beendet keins.
    r.click_button(NavButton::Fit);
    assert_eq!(r.state.nav_tool, Some(NavTool::Orbit));
}

#[test]
fn bar_orbit_menu_sets_orbit_kind_and_starts_tool() {
    let mut r = rig();
    assert_eq!(r.state.orbit_kind, OrbitKind::Free);
    let seen = r.click_button(NavButton::OrbitMenu);
    assert!(
        seen.iter().any(|s| s.text == tr!("action-view-orbit-free")),
        "Liste offen: {}",
        common::join(&seen)
    );
    r.click_text(&seen, &tr!("action-view-orbit-constrained"));
    assert_eq!(r.state.orbit_kind, OrbitKind::Constrained);
    assert_eq!(r.state.nav_tool, Some(NavTool::Orbit));
    // Die Wahl bleibt: der Orbit-Knopf startet nun den eingeschränkten Orbit.
    r.state.end_nav_tool();
    r.click_button(NavButton::Orbit);
    assert_eq!(r.state.orbit_kind, OrbitKind::Constrained);
    assert_eq!(r.state.nav_tool, Some(NavTool::Orbit));
}

#[test]
fn bar_zoom_menu_offers_window_zoom_and_remembers_it() {
    let mut r = rig();
    let seen = r.click_button(NavButton::ZoomMenu);
    r.click_text(&seen, &tr!("menu-view-window-zoom"));
    assert_eq!(r.state.nav_tool, Some(NavTool::WindowZoom));
    r.state.end_nav_tool();
    r.click_button(NavButton::Zoom);
    assert_eq!(r.state.nav_tool, Some(NavTool::WindowZoom), "gemerkt");
}

/// Die Art des Zoom-Werkzeugs steht im Zustand, nicht in der Leiste: Wird sie über Menü oder
/// Taste gewählt (dieselbe Aktion), zeigt und startet der Zoom-Knopf der Leiste sie auch.
#[test]
fn bar_zoom_follows_the_zoom_kind_chosen_by_menu_or_key() {
    use planora_app::keymap::Action;
    let mut r = rig();
    for (action, tool) in [
        (Action::ViewWindowZoom, NavTool::WindowZoom),
        (Action::ViewZoomTool, NavTool::Zoom),
    ] {
        action.view_command().unwrap().run(&mut r.state);
        assert_eq!(r.state.nav_tool, Some(tool), "{action:?}");
        r.state.end_nav_tool();
        r.settle();
        r.click_button(NavButton::Zoom);
        assert_eq!(r.state.nav_tool, Some(tool), "Leiste nach {action:?}");
        r.state.end_nav_tool();
    }
}

/// Die Leiste trägt ihren Namen für Bildschirmleser („Navigationsleiste“).
#[test]
fn bar_has_an_accessible_label() {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let mut state = AppState::new();
    let label = tr!("nav-bar-label");
    let mut found = false;
    for _ in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| viewport::show_in(ui, &mut state, Some(FREE)));
        if let Some(u) = out.platform_output.accesskit_update.take() {
            found |= u
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some(label.as_str()));
        }
        out.drop_without_applying_deltas();
    }
    assert!(found, "kein Knoten mit „{label}“");
}

#[test]
fn bar_display_settings_sets_style_and_camera() {
    let mut r = rig();
    assert_ne!(r.state.panes().active().style, VisualStyle::Wireframe);
    let seen = r.click_button(NavButton::Display);
    let seen = r.click_text(&seen, &tr!("menu-view-visual-style"));
    r.click_text(&seen, &tr!("style-wireframe"));
    assert_eq!(r.state.panes().active().style, VisualStyle::Wireframe);

    let seen = r.click_button(NavButton::Display);
    let seen = r.click_text(&seen, &tr!("menu-view-camera"));
    r.click_text(&seen, &tr!("camera-perspective-ortho-faces"));
    assert_eq!(
        r.state.panes().active().mode,
        CameraMode::PerspectiveOrthoFaces
    );
}

#[test]
fn clicks_on_the_bar_do_not_reach_the_view() {
    let mut r = rig();
    r.state.start_nav_tool(NavTool::WindowZoom);
    // Im Rand der Leiste (zwischen Rand und erstem Knopf) drücken und ziehen: kein Aufziehen.
    let first = r.rect(NavButton::Orbit);
    let at = pos2(first.left() - 3.0, first.center().y);
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![press(at, true)]);
    r.frame(vec![Event::PointerMoved(at + egui::vec2(0.0, -30.0))]);
    assert!(r.state.window_zoom_drag.is_none(), "kein Fensterzoom-Zug");
    r.frame(vec![press(at, false)]);
    // Außerhalb der Leiste zieht es dagegen.
    let out = pos2(FREE.center().x, FREE.top() + 100.0);
    r.frame(vec![Event::PointerMoved(out)]);
    r.frame(vec![press(out, true)]);
    r.frame(vec![Event::PointerMoved(out + egui::vec2(40.0, 40.0))]);
    assert!(r.state.window_zoom_drag.is_some(), "Zug in der Ansicht");
}

fn workspace() -> Workspace {
    let root = common::temp_root("planora-nav-bar");
    Workspace::new(
        Some(planora_project::library::Library::open(&root).unwrap()),
        Config::default(),
    )
}

/// Das Menü „Ansicht“ in einem dauerhaften Kontext.
struct MenuRig {
    screen: Screen,
    ws: Workspace,
    shell: ShellState,
}

impl MenuRig {
    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        let (ws, shell) = (&mut self.ws, &mut self.shell);
        self.screen.frame_ui(events, &mut |ui| {
            planora_app::theme::menu_style(ui.style_mut());
            ui.set_width(320.0);
            app::view_menu(ui, ws, shell);
        })
    }

    fn settle(&mut self) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = self.frame(vec![]);
        }
        seen
    }

    fn click_text(&mut self, seen: &[Seen], text: &str) -> Vec<Seen> {
        let at = seen
            .iter()
            .find(|s| s.text == text)
            .unwrap_or_else(|| panic!("„{text}“ nicht zu sehen: {}", common::join(seen)))
            .rect
            .center();
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![press(at, true)]);
        self.frame(vec![press(at, false)]);
        self.settle()
    }
}

fn menu_rig() -> MenuRig {
    let mut m = MenuRig {
        screen: Screen::new(1920.0, 1080.0),
        ws: workspace(),
        shell: ShellState::default(),
    };
    m.settle();
    m
}

#[test]
fn view_menu_has_new_entries() {
    let mut m = menu_rig();
    let seen = m.settle();
    let has = |seen: &[Seen], t: String| seen.iter().any(|s| s.text == t);
    for key in [
        tr!("menu-view-camera"),
        tr!("menu-view-visual-style"),
        tr!("menu-view-window-zoom"),
        tr!("menu-view-look-at"),
        tr!("menu-view-home"),
    ] {
        assert!(has(&seen, key.clone()), "{key}: {}", common::join(&seen));
    }
    // Vorhandene Einträge bleiben.
    assert!(has(&seen, tr!("menu-view-fit-all")));
    assert!(has(&seen, tr!("menu-view-iso")));
    // Kamera ▸ (3).
    let cam = m.click_text(&seen, &tr!("menu-view-camera"));
    for key in [
        tr!("camera-orthographic"),
        tr!("camera-perspective"),
        tr!("camera-perspective-ortho-faces"),
    ] {
        assert!(has(&cam, key.clone()), "{key}: {}", common::join(&cam));
    }
    // Darstellungsstil ▸ (6).
    let seen = m.settle();
    let styles = m.click_text(&seen, &tr!("menu-view-visual-style"));
    for style in VisualStyle::ALL {
        assert!(
            has(&styles, style.label()),
            "{}: {}",
            style.label(),
            common::join(&styles)
        );
    }
}

#[test]
fn view_menu_entries_run_their_actions() {
    let mut m = menu_rig();
    let seen = m.settle();
    m.click_text(&seen, &tr!("menu-view-window-zoom"));
    assert_eq!(m.ws.active_tab().state.nav_tool, Some(NavTool::WindowZoom));
    let seen = m.settle();
    let styles = {
        let s = m.click_text(&seen, &tr!("menu-view-visual-style"));
        m.click_text(&s, &tr!("style-wireframe"))
    };
    let _ = styles;
    assert_eq!(
        m.ws.active_tab().state.panes().active().style,
        VisualStyle::Wireframe
    );
}
