//! „Nach Begrenzung auswählen“ (TP 8 Etappe 3, Spec §7): Form um den Schwerpunktkörper, Vorgaben
//! aus seinem Hüllquader, Innere/Äußere Begrenzung, „Geschnitten“, der Schwerpunktkörper zählt
//! immer; jede Änderung (auch ein Griff) wählt sofort neu. Abbrechen stellt die alte Auswahl her,
//! OK behält die Treffer, keiner von beiden ist ein Rückgängig-Schritt.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::extrude_grip::Pointer;
use planora_app::keymap::Action;
use planora_app::running_command::Confirm;
use planora_app::select_boundary::{
    self, BoundaryDialog, BoundaryMode, ShapeKind, grip_input, grip_point, world_for,
};
use planora_app::select_tools;
use planora_app::state::AppState;
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{FeatureKind, SketchPlane, StandardPlane};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const RECT: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn ws() -> Workspace {
    let root = common::temp_root("planora-select-boundary");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Körper 0: Quader 10 × 6 × 4 am Ursprung (Mitte (5, 3, 2)); Würfel mit Kante 4 bei x 12 (1),
/// x 23 (2), x 50 (3), alle bei y, z 0 bis 4; Körper 4 ein ausgeblendeter Würfel bei x 12.
/// Körper 0 ist vorgewählt.
fn bodies() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let boxes = [
        (DVec3::new(10.0, 6.0, 4.0), 0.0),
        (DVec3::splat(4.0), 12.0),
        (DVec3::splat(4.0), 23.0),
        (DVec3::splat(4.0), 50.0),
        (DVec3::splat(4.0), 12.0),
    ];
    for (size, x) in boxes {
        s.document
            .add_feature(
                "Quader",
                FeatureKind::Box {
                    size,
                    origin: DVec3::new(x, 0.0, 0.0),
                },
            )
            .unwrap();
    }
    s.refresh();
    s.set_body_hidden(4, true);
    s.selection.set_single(Some(Pick::Body(0)));
    w.observe_history(false);
    w
}

fn tab(w: &mut Workspace) -> &mut DocTab {
    w.active_tab_mut()
}

/// Ändert das offene Fenster wie eine Eingabe (wählt sofort neu).
fn edit(w: &mut Workspace, f: impl FnOnce(&mut BoundaryDialog)) {
    let tab = tab(w);
    let mut d = tab.select_boundary.take().expect("Fenster offen");
    d.edit(&mut tab.state, f);
    tab.select_boundary = Some(d);
}

fn picks(w: &mut Workspace) -> Vec<Pick> {
    tab(w).state.selection.items().to_vec()
}

fn bodies_of(js: &[usize]) -> Vec<Pick> {
    js.iter().map(|j| Pick::Body(*j)).collect()
}

/// Öffnet das Fenster mit Körper 0 als Schwerpunkt und einem Quader mit Kante 40.
fn open_with_box_40() -> Workspace {
    let mut w = bodies();
    select_boundary::open(&mut w);
    edit(&mut w, |d| d.box_size = DVec3::splat(40.0));
    w
}

#[test]
fn defaults_from_center_body_bbox() {
    let mut w = bodies();
    // Lage wie angelegt (sonst stimmen die übrigen Tests nicht).
    let e = w.active_tab().state.body_extent(2).unwrap();
    assert!(
        (e.min - DVec3::new(23.0, 0.0, 0.0)).length() < 1e-9,
        "{e:?}"
    );
    select_boundary::open(&mut w);
    let d = tab(&mut w).select_boundary.clone().expect("Fenster offen");
    assert_eq!(d.center, Some(0), "vorgewählter Körper ist Schwerpunkt");
    assert_eq!(d.kind, ShapeKind::Box);
    assert_eq!(d.mode, BoundaryMode::Inner);
    assert!(!d.crossing, "Geschnitten ist aus");
    assert_eq!(d.box_size, DVec3::new(10.0, 6.0, 4.0));
    assert_eq!(d.cylinder_length, 10.0);
    assert_eq!(d.cylinder_radius, 3.0);
    assert_eq!(d.sphere_radius, 5.0);
    assert_eq!(
        d.center_point(&w.active_tab().state),
        Some(DVec3::new(5.0, 3.0, 2.0))
    );
    // Mit den Vorgaben liegt nur der Schwerpunktkörper in der Form.
    assert_eq!(picks(&mut w), bodies_of(&[0]));
    assert_eq!(d.hit_count(), 1);
    assert!(d.can_apply());
    // Form und Griffe stehen in der Ansicht, der Wahlmodus wartet auf Klicks.
    let s = &w.active_tab().state;
    assert!(s.boundary_view.is_some());
    assert!(s.boundary_pick.is_some());
}

#[test]
fn box_inner_with_and_without_cut() {
    // Quader 40 um (5, 3, 2): x −15 bis 25. Körper 1 liegt innen, 2 (x 23 bis 27) schneidet den
    // Rand, 3 liegt außen, 4 ist ausgeblendet.
    let mut w = open_with_box_40();
    assert_eq!(picks(&mut w), bodies_of(&[0, 1]));
    edit(&mut w, |d| d.crossing = true);
    assert_eq!(picks(&mut w), bodies_of(&[0, 1, 2]));
}

#[test]
fn outer_mode_selects_outside() {
    let mut w = open_with_box_40();
    edit(&mut w, |d| d.mode = BoundaryMode::Outer);
    assert_eq!(picks(&mut w), bodies_of(&[0, 3]), "Schwerpunkt und außen");
    edit(&mut w, |d| d.crossing = true);
    assert_eq!(picks(&mut w), bodies_of(&[0, 2, 3]));
    // Gesperrte Körper zählen nicht.
    let s = &mut tab(&mut w).state;
    s.toggle_selectable(&[Pick::Body(3)]);
    edit(&mut w, |d| d.crossing = false);
    assert_eq!(picks(&mut w), bodies_of(&[0]));
}

#[test]
fn sphere_partial_counts_only_with_cut() {
    // Kugel um (5, 3, 2): Körper 1 (x 12 bis 16) ist bei Radius 9 geschnitten (nächster Punkt 7,
    // fernste Ecke 11,6), bei Radius 12 innen.
    let mut w = bodies();
    select_boundary::open(&mut w);
    edit(&mut w, |d| {
        d.kind = ShapeKind::Sphere;
        d.sphere_radius = 9.0;
    });
    assert_eq!(picks(&mut w), bodies_of(&[0]));
    edit(&mut w, |d| d.crossing = true);
    assert_eq!(picks(&mut w), bodies_of(&[0, 1]));
    edit(&mut w, |d| {
        d.crossing = false;
        d.sphere_radius = 12.0;
    });
    assert_eq!(picks(&mut w), bodies_of(&[0, 1]));
}

#[test]
fn cylinder_axis_x_reaches_along_x() {
    // Zylinder mit Achse X, Länge 60 (x −25 bis 35) und Radius 4 um (5, 3, 2): Körper 1 und 2
    // liegen auf der Achse und ganz innen; quer gemessen reicht der Radius nicht bis x 50.
    let mut w = bodies();
    select_boundary::open(&mut w);
    edit(&mut w, |d| {
        d.kind = ShapeKind::Cylinder;
        d.cylinder_length = 60.0;
        d.cylinder_radius = 4.0;
    });
    assert_eq!(picks(&mut w), bodies_of(&[0, 1, 2]));
}

#[test]
fn center_body_always_selected() {
    let mut w = bodies();
    select_boundary::open(&mut w);
    // Eine winzige Kugel in seiner Mitte: Der Schwerpunktkörper umschließt sie und läge außen,
    // er zählt trotzdem; ebenso bei „Äußere Begrenzung“.
    edit(&mut w, |d| {
        d.kind = ShapeKind::Sphere;
        d.sphere_radius = 0.5;
    });
    assert_eq!(picks(&mut w), bodies_of(&[0]));
    edit(&mut w, |d| d.mode = BoundaryMode::Outer);
    assert_eq!(picks(&mut w), bodies_of(&[0, 1, 2, 3]));

    // Ein Klick auf einen anderen Körper macht ihn zum Schwerpunkt, mit seinen Maßen.
    let tab = tab(&mut w);
    tab.state.boundary_pick.as_mut().unwrap().clicked.push(1);
    let mut d = tab.select_boundary.take().unwrap();
    d.sync(&mut tab.state);
    assert_eq!(d.center, Some(1));
    assert_eq!(d.sphere_radius, 2.0, "Vorgabe des neuen Schwerpunkts");
    assert!(tab.state.selection.items().contains(&Pick::Body(1)));
    // Derselbe Körper noch einmal leert das Feld: nichts gewählt, OK gesperrt.
    tab.state.boundary_pick.as_mut().unwrap().clicked.push(1);
    d.sync(&mut tab.state);
    assert_eq!(d.center, None);
    assert!(tab.state.selection.is_empty());
    assert!(!d.can_apply());
    assert!(
        tab.state.boundary_view.is_none(),
        "ohne Schwerpunkt keine Form"
    );
}

#[test]
fn center_that_becomes_unpickable_is_cleared() {
    // Wird der Schwerpunktkörper bei offenem Fenster ausgeblendet, gesperrt oder wegisoliert,
    // leert sich das Feld: Er ist nicht mehr gewählt, OK ist gesperrt.
    for how in ["Auge", "Sperre", "Isolierung"] {
        let mut w = bodies();
        select_boundary::open(&mut w);
        let tab = tab(&mut w);
        let mut d = tab.select_boundary.take().unwrap();
        assert_eq!(d.center, Some(0), "{how}");
        match how {
            "Auge" => tab.state.set_body_hidden(0, true),
            "Sperre" => tab.state.toggle_selectable(&[Pick::Body(0)]),
            _ => tab.state.isolate(&[1]),
        }
        assert!(tab.state.bodies.len() > 1, "{how}");
        d.sync(&mut tab.state);
        assert_eq!(d.center, None, "{how}");
        assert!(
            !tab.state.selection.items().contains(&Pick::Body(0)),
            "{how}: nicht gewählt"
        );
        assert!(!d.can_apply(), "{how}");
        assert!(tab.state.boundary_view.is_none(), "{how}: keine Form");
        tab.select_boundary = Some(d);
    }
}

fn held(p: Pos2) -> Pointer {
    Pointer {
        down: true,
        pos: Some(p),
        ..Pointer::default()
    }
}

#[test]
fn handle_drag_changes_size_and_hits_live() {
    let mut w = bodies();
    select_boundary::open(&mut w);
    let tab = tab(&mut w);
    let s = &mut tab.state;
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(5.0, 3.0, 2.0),
        120.0,
        0.6,
        0.5,
    );
    s.camera_mut().set_viewport(RECT.width(), RECT.height());
    assert_eq!(s.selection.items(), [Pick::Body(0)]);
    // Griff X (halbe Kante 5) auf 20 ziehen: Der Quader wird 40 lang, Körper 1 leuchtet sofort.
    let p0 = grip_point(s, RECT, 0).expect("Griff X im Bild");
    let p1 = world_for(s, RECT, 0, p0, 20.0).expect("Ziel im Bild");
    assert!(grip_input(
        s,
        RECT,
        Some(p0),
        Pointer {
            pressed: true,
            ..held(p0)
        }
    ));
    grip_input(s, RECT, Some(p1), held(p1));
    let mut d = tab.select_boundary.take().unwrap();
    d.sync(&mut tab.state);
    assert!((d.box_size.x - 40.0).abs() < 0.11, "{}", d.box_size.x);
    assert_eq!(d.box_size.y, 6.0);
    assert_eq!(tab.state.selection.items(), bodies_of(&[0, 1]));
    // Esc während des Zugs nimmt nur den Zug zurück.
    grip_input(
        &mut tab.state,
        RECT,
        Some(p1),
        Pointer {
            esc: true,
            ..held(p1)
        },
    );
    // Das Fenster sieht, dass Esc nur den Zug galt (es schließt darauf nicht).
    assert!(tab.state.boundary_view.unwrap().esc_taken());
    d.sync(&mut tab.state);
    assert_eq!(d.box_size.x, 10.0);
    assert_eq!(tab.state.selection.items(), bodies_of(&[0]));
    tab.select_boundary = Some(d);
}

// ---- Lebenszyklus im Programm -----------------------------------------------------------------

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.settle();
    }

    fn dialog(&mut self) -> Option<BoundaryDialog> {
        self.tab().select_boundary.clone()
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    /// Setzt den Quader auf Kante 40 (wie eine Eingabe).
    fn box_40(&mut self) {
        let tab = self.tab();
        let mut d = tab.select_boundary.take().unwrap();
        d.edit(&mut tab.state, |d| d.box_size = DVec3::splat(40.0));
        tab.select_boundary = Some(d);
        self.settle();
    }
}

#[test]
fn cancel_restores_selection_ok_keeps_no_undo_step() {
    let mut rig = Rig::new(bodies());
    let steps = rig.steps();
    // Abbrechen aus dem Markierungsmenü.
    rig.run(Action::SelectByBoundary);
    assert_eq!(rig.st().running_window_key(), Some("select_by_boundary"));
    rig.box_40();
    assert_eq!(rig.st().selection.items(), bodies_of(&[0, 1]));
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.dialog().is_none(), "Fenster zu");
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
    assert!(rig.st().boundary_view.is_none(), "Form weg");
    assert!(rig.st().boundary_pick.is_none(), "Wahlmodus weg");
    // Esc ebenso.
    rig.run(Action::SelectByBoundary);
    rig.box_40();
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    assert!(rig.dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
    // Werkzeugwechsel (ein anderes Befehlsfenster) ebenso.
    rig.run(Action::SelectByBoundary);
    rig.box_40();
    rig.run(Action::SelectBySize);
    rig.settle();
    assert!(rig.dialog().is_none(), "abgelöst");
    assert!(rig.st().boundary_view.is_none());
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
    // OK (von außen, wie der Knopf) behält die Treffer.
    rig.run(Action::SelectByBoundary);
    rig.box_40();
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.dialog().is_none());
    assert_eq!(rig.st().selection.items(), bodies_of(&[0, 1]));
    assert!(rig.st().boundary_view.is_none());
    assert_eq!(rig.steps(), steps, "kein Rückgängig-Schritt");
}

#[test]
fn esc_during_a_grip_drag_only_takes_back_the_drag() {
    // Esc im Zug gehört dem Griff (er nimmt den Zug zurück); das Fenster bleibt offen. Ein
    // zweites Esc ohne Zug bricht den Befehl ab.
    let mut rig = Rig::new(bodies());
    rig.run(Action::SelectByBoundary);
    let rect = rig.st().panes().active().rect;
    let st = rig.st();
    let p0 = grip_point(st, rect, 0).expect("Griff X im Bild");
    let p1 = p0 + vec2(40.0, 0.0);
    assert!(grip_input(
        st,
        rect,
        Some(p0),
        Pointer {
            pressed: true,
            ..held(p0)
        }
    ));
    grip_input(st, rect, Some(p1), held(p1));
    assert!(st.boundary_view.unwrap().dragging(), "im Zug");
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    let d = rig.dialog().expect("Fenster bleibt offen");
    assert_eq!(d.box_size.x, 10.0, "Zug zurückgenommen");
    assert!(!rig.st().boundary_view.unwrap().dragging());
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    assert!(rig.dialog().is_none(), "Esc ohne Zug bricht ab");
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
}

#[test]
fn ok_locked_without_center() {
    let mut w = bodies();
    w.active_tab_mut().state.selection.clear();
    let mut rig = Rig::new(w);
    rig.run(Action::SelectByBoundary);
    let d = rig.dialog().expect("Fenster offen");
    assert_eq!(d.center, None, "ohne Vorauswahl leer");
    assert!(!d.can_apply());
    assert!(rig.st().selection.is_empty());
    // OK von außen wirkt wie der gesperrte Knopf: nichts.
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.dialog().is_some(), "bleibt offen");
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.dialog().is_none());
}

#[test]
fn available_in_old_versions_not_in_open_sketch() {
    let mut w = bodies();
    assert_eq!(availability(&w, Action::SelectByBoundary), Ok(()));
    w.active_tab_mut().read_only = true;
    assert_eq!(
        availability(&w, Action::SelectByBoundary),
        Ok(()),
        "alte Version"
    );
    // In einer alten Version öffnet der Befehl wirklich und wählt.
    let mut old = Rig::new(w);
    let steps = old.steps();
    old.run(Action::SelectByBoundary);
    assert!(old.dialog().is_some(), "Fenster auf in alter Version");
    old.box_40();
    assert_eq!(old.st().selection.items(), bodies_of(&[0, 1]));
    old.st().request_confirm(Confirm::Ok);
    old.settle();
    assert!(old.dialog().is_none());
    assert_eq!(old.st().selection.items(), bodies_of(&[0, 1]));
    assert_eq!(old.steps(), steps);
    // Bei offener Skizze gesperrt (nur ein Hinweis).
    let mut w = bodies();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    assert!(availability(&w, Action::SelectByBoundary).is_err());
    commands::run_action_from(&mut w, Action::SelectByBoundary, Origin::Menu);
    assert!(w.active_tab().select_boundary.is_none());
}

#[test]
fn boundary_in_menu_between_name_and_size() {
    let menu = select_tools::MENU;
    let pos = |a| menu.iter().position(|m| *m == a).unwrap();
    assert!(pos(Action::SelectByName) < pos(Action::SelectByBoundary));
    assert!(pos(Action::SelectByBoundary) < pos(Action::SelectBySize));
    assert!(Action::SelectByBoundary.selection_tool());
}

#[test]
fn preview_paths_follow_shape() {
    use planora_mesh::BoundShape;
    let c = DVec3::new(5.0, 3.0, 2.0);
    // Quader: zwei Ringe und vier Kanten, alle Ecken auf dem Rand.
    let paths = select_boundary::shape_paths(
        c,
        &BoundShape::Box {
            half: DVec3::new(1.0, 2.0, 3.0),
        },
    );
    assert_eq!(paths.len(), 6);
    for p in paths.iter().flatten() {
        let d = (*p - c).abs();
        assert!((d - DVec3::new(1.0, 2.0, 3.0)).abs().max_element() < 1e-12);
    }
    // Zylinder mit Achse X: Stirnkreise bei x ± halber Länge, Radius quer zur Achse.
    let paths = select_boundary::shape_paths(
        c,
        &BoundShape::Cylinder {
            radius: 2.0,
            half_len: 7.0,
        },
    );
    for p in paths.iter().flatten() {
        let d = *p - c;
        assert!((d.y.hypot(d.z) - 2.0).abs() < 1e-9);
        assert!(d.x.abs() <= 7.0 + 1e-9);
    }
    // Kugel: drei Großkreise.
    let paths = select_boundary::shape_paths(c, &BoundShape::Sphere { radius: 4.0 });
    assert_eq!(paths.len(), 3);
    assert!(
        paths
            .iter()
            .flatten()
            .all(|p| ((*p - c).length() - 4.0).abs() < 1e-9)
    );
}
