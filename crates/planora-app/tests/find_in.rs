//! „In Fenster suchen“, „In Browser suchen“ und „In Zeitachse suchen“ (TP 8 E3, Spec §8): Einpassen
//! auf die Hülle der Ziele wie „Einpassen“ und Wählen, ohne Rückgängig-Schritt; Ausgeblendetes
//! und Wegisoliertes bleibt aus; Ziele ohne Ausdehnung ohne NaN; die Einträge der Kontextmenüs von
//! Browser und Zeitleiste; Katalog und Ausführung stimmen überein, auch in alten Versionen.

use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::find_in::{FindIn, FindRow, MIN_FIND_MM, row_labels, run_row};
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::{history_bar, testing};
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{FeatureId, Formulas, PointDef, SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_render::{FaceRef, Pick};

fn de() {
    planora_i18n::set_global(planora_i18n::german());
}

/// Zwei Würfel (Kante 10 und 40, Körper 0 und 1), nichts gewählt, Verlauf beobachtet.
fn cubes() -> Workspace {
    de();
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(40.0)).unwrap();
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    w.observe_history(false);
    w
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn center(b: (DVec3, DVec3)) -> DVec3 {
    (b.0 + b.1) * 0.5
}

fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-3
}

fn target(s: &AppState) -> DVec3 {
    s.camera().target.as_dvec3()
}

/// Die Kamera ist endlich und nicht entartet.
fn camera_ok(s: &AppState) {
    let c = s.camera();
    assert!(c.target.is_finite(), "{:?}", c.target);
    assert!(c.distance.is_finite() && c.distance > 0.0, "{}", c.distance);
}

/// Skizze mit Rechteck (0,0)–(5,10) auf XY, Extrusion, Verschieben: `[s, e, m]`.
fn chain(s: &mut AppState) -> [FeatureId; 3] {
    let sk = rectangle(s, DVec2::ZERO, DVec2::new(5.0, 10.0));
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let j = s.bodies.iter().position(|b| b.source.feature == e).unwrap();
    s.move_body(j, DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    [sk, e, m]
}

fn rectangle(s: &mut AppState, a: DVec2, b: DVec2) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(a, b)
        .unwrap();
    s.close_sketch();
    sk
}

fn offset_plane(s: &mut AppState, d: f64) -> FeatureId {
    s.add_plane(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: d,
        to: None,
    })
    .unwrap()
}

#[test]
fn find_in_window_fits_and_selects() {
    let mut w = cubes();
    let steps = w.active_tab().history().undo_len();
    let s = st(&mut w);
    let small = s.bodies[0].bounds;
    // „Einpassen“ auf alles zum Vergleich: auf den kleinen Würfel ist die Kamera näher dran.
    s.frame_all();
    let all = s.camera().distance;
    s.find_in_window(&[Pick::Body(0)]);
    assert!(near(target(s), center(small)), "Mitte des Ziels");
    assert!(s.camera().distance < all * 0.6, "näher als Einpassen");
    assert_eq!(s.selection.items(), [Pick::Body(0)]);
    assert_eq!(s.selected_body, Some(0));
    // Dieselbe Rechnung wie „Einpassen“, nur für die Hülle des Ziels.
    let mut cam = *s.camera();
    cam.frame_bounds(small.0.as_vec3(), small.1.as_vec3());
    assert!((cam.distance - s.camera().distance).abs() < 1e-4);
    // Eine Fläche: ihre Hülle, gewählt ist die Fläche.
    let face = Pick::Face(FaceRef {
        body: 1,
        face: s.bodies[1].mesh.face_ranges[0].face,
    });
    s.find_in_window(&[face]);
    assert_eq!(s.selection.items(), [face]);
    assert!(s.camera().distance < all);
    camera_ok(s);
    // Kein Rückgängig-Schritt, das Dokument bleibt.
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps);
}

#[test]
fn find_in_window_keeps_hidden_and_isolated_hidden() {
    let mut w = cubes();
    let s = st(&mut w);
    let big = s.bodies[1].bounds;
    s.set_body_hidden(1, true);
    s.find_in_window(&[Pick::Body(1)]);
    assert!(s.is_body_hidden(1), "bleibt ausgeblendet");
    assert!(near(target(s), center(big)), "trotzdem eingepasst");
    assert_eq!(s.selection.items(), [Pick::Body(1)]);
    // Wegisoliert: eingepasst, die Isolierung bleibt.
    s.set_body_hidden(1, false);
    s.isolate(&[0]);
    assert!(s.is_body_hidden(1));
    s.find_in_window(&[Pick::Body(1)]);
    assert!(s.is_isolated(0) && s.is_body_hidden(1), "Isolierung bleibt");
    assert!(near(target(s), center(big)));
    // Nicht auswählbar: eingepasst und gewählt wie im Browser.
    s.unisolate();
    s.toggle_selectable_items(&[0], &[]);
    s.find_in_window(&[Pick::Body(0)]);
    assert_eq!(s.selection.items(), [Pick::Body(0)]);
}

#[test]
fn find_in_window_without_extent_has_no_nan() {
    let mut w = cubes();
    let s = st(&mut w);
    // Konstruktionspunkt im Ursprung: Mindestgröße statt Zoom ins Unendliche.
    let p = s
        .add_point(
            PointDef::ThreePlanes([
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::XZ),
                PlaneBase::Standard(StandardPlane::YZ),
            ]),
            Formulas::new(),
        )
        .unwrap();
    s.find_in_window(&[Pick::Point(p)]);
    camera_ok(s);
    assert!(near(target(s), DVec3::ZERO));
    let mut cam = *s.camera();
    let h = MIN_FIND_MM * 0.5;
    cam.frame_bounds(DVec3::splat(-h).as_vec3(), DVec3::splat(h).as_vec3());
    assert!(
        (cam.distance - s.camera().distance).abs() < 1e-4,
        "Mindestgröße"
    );
    assert_eq!(s.selection.items(), [Pick::Point(p)]);
    // Unendliche Ebene: ihr Rechteck; Grundebene ebenso.
    let pl = offset_plane(s, 7.0);
    s.find_in_window(&[Pick::Plane(pl)]);
    camera_ok(s);
    assert!((target(s).z - 7.0).abs() < 1e-3);
    s.find_in_window(&[Pick::OriginPlane(StandardPlane::XZ)]);
    camera_ok(s);
    assert_eq!(s.selection.items(), [Pick::OriginPlane(StandardPlane::XZ)]);
    // Leere Skizze aus dem Browser: eine sinnvolle Hülle, kein NaN.
    let empty = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    run_row(s, FindRow::Feature(empty), FindIn::Window);
    camera_ok(s);
    assert_eq!(s.selected_feature, Some(empty));
    // Nichts: die Kamera bleibt.
    let before = *s.camera();
    s.find_in_window(&[]);
    assert_eq!(s.camera().target, before.target);
}

#[test]
fn find_in_window_from_browser_row() {
    let mut w = cubes();
    let s = st(&mut w);
    let sk = rectangle(s, DVec2::new(100.0, 0.0), DVec2::new(110.0, 10.0));
    let pl = offset_plane(s, -30.0);
    s.set_selection(None);
    // Skizzenzeile: auf die Skizze, gewählt wie ein Klick auf die Zeile.
    run_row(s, FindRow::Feature(sk), FindIn::Window);
    assert!(
        near(target(s), DVec3::new(105.0, 5.0, 0.0)),
        "{:?}",
        target(s)
    );
    assert_eq!(s.selected_feature, Some(sk));
    assert_eq!(s.browser_sketch_selection(), [sk]);
    // Ebenenzeile: die Ebene ist gewählt.
    run_row(s, FindRow::Feature(pl), FindIn::Window);
    assert!((target(s).z + 30.0).abs() < 1e-3);
    assert_eq!(s.selection.items(), [Pick::Plane(pl)]);
    assert_eq!(s.selected_feature, Some(pl));
    // Körperzeile.
    let small = s.bodies[0].bounds;
    let tip = s.bodies[0].source.feature;
    run_row(s, FindRow::Body(tip, Some(0)), FindIn::Window);
    assert!(near(target(s), center(small)));
    assert_eq!(s.selection.items(), [Pick::Body(0)]);
    // Schritt der Zeitleiste: der Körper seiner Kette.
    let [_, e, _] = chain(s);
    let j = s.bodies.len() - 1;
    history_bar::click_step(s, e, Default::default());
    run_row(s, FindRow::Step(e), FindIn::Window);
    assert_eq!(s.selection.items(), [Pick::Body(j)]);
    assert!(near(target(s), center(s.bodies[j].bounds)));
}

#[test]
fn find_in_timeline_from_body() {
    de();
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let [sk, e, m] = chain(s);
    let j = s.bodies.len() - 1;
    // Aus der Ansicht (Katalog): Körper gewählt, die Kette seiner Spitze in der Zeitleiste.
    s.set_selection(Some(Pick::Body(j)));
    assert_eq!(availability(&w, Action::FindInTimeline), Ok(()));
    commands::run_action_from(&mut w, Action::FindInTimeline, Origin::Menu);
    let s = st(&mut w);
    assert_eq!(s.timeline_selection, [sk, e, m]);
    assert_eq!(s.timeline_reveal, Some(m));
    // Körperzeile des Browsers: dasselbe.
    s.timeline_selection.clear();
    run_row(s, FindRow::Body(m, Some(j)), FindIn::Timeline);
    assert_eq!(s.timeline_selection, [sk, e, m]);
    // Skizzenzeile: nur der Schritt der Skizze.
    run_row(s, FindRow::Feature(sk), FindIn::Timeline);
    assert_eq!(s.timeline_selection, [sk]);
    assert_eq!(s.timeline_reveal, Some(sk));
    // Grundebene: kein Schritt, grau mit Grund.
    s.set_selection(Some(Pick::OriginPlane(StandardPlane::XY)));
    let why = availability(&w, Action::FindInTimeline).expect_err("Grundebene");
    assert!(!why.is_empty() && !why.starts_with("find-"));
    // „In Browser suchen“ aus der Ansicht: Zeile des Körpers, die Auswahl bleibt.
    let s = st(&mut w);
    let face = Pick::Face(FaceRef {
        body: j,
        face: s.bodies[j].mesh.face_ranges[0].face,
    });
    s.set_selection(Some(face));
    s.tree_reveal = None;
    commands::run_action_from(&mut w, Action::FindInBrowser, Origin::Menu);
    let s = st(&mut w);
    assert_eq!(s.tree_reveal, Some(m));
    assert_eq!(s.selection.items(), [face], "Auswahl bleibt");
}

#[test]
fn menus_offer_find_entries() {
    for (lang, window, timeline, browser) in [
        (
            planora_i18n::german(),
            "In Fenster suchen",
            "In Zeitachse suchen",
            "In Browser suchen",
        ),
        (
            planora_i18n::english(),
            "Find in Window",
            "Find in Timeline",
            "Find in Browser",
        ),
    ] {
        planora_i18n::with_lang(&lang, || {
            let mut s = AppState::new();
            let [sk, e, m] = chain(&mut s);
            let pl = offset_plane(&mut s, 5.0);
            let j = s.bodies.len() - 1;
            // Browser: Körper, Skizze, Ebene; Grundebene ohne Zeitachse.
            for row in [
                FindRow::Body(m, Some(j)),
                FindRow::Feature(sk),
                FindRow::Feature(pl),
            ] {
                assert_eq!(row_labels(&s, row), [window, timeline], "{row:?}");
            }
            assert_eq!(row_labels(&s, FindRow::Origin(StandardPlane::XY)), [window]);
            // Zeitleiste: am Schritt „In Browser suchen“, dann „In Fenster suchen“; die übrigen
            // Einträge bleiben.
            let labels = history_bar::step_menu_labels(&s, e);
            let i = labels.iter().position(|l| l == browser).expect("Browser");
            assert_eq!(labels[i + 1], window, "{labels:?}");
            assert_eq!(labels.len(), 8, "{labels:?}");
        });
    }
}

/// Das gezeichnete Kontextmenü der Browserzeile `row` (Text am Anfang der Zeile): alle Texte des
/// Bildes, mit dem Baum.
fn browser_menu(s: &mut AppState, row: &str) -> String {
    let c = testing::ui_context();
    testing::tree_menu(&c, s, row, "").0
}

/// Die Browsermenüs von Körper, Skizze und Ebene, wie `browser::show` sie zeichnet: die Sucheinträge
/// stehen da, die bisherigen Einträge bleiben.
#[test]
fn browser_menus_show_find_entries() {
    de();
    let mut s = AppState::new();
    let [sk, _, _] = chain(&mut s);
    let pl = offset_plane(&mut s, 5.0);
    let body = s.bodies[s.bodies.len() - 1].name.clone();
    let sketch = s.document.feature(sk).unwrap().name.clone();
    let plane = s.document.feature(pl).unwrap().name.clone();
    let has = |menu: &str, entry: &str| menu.lines().any(|l| l == entry);
    for (row, keep) in [
        (body, "Auswählbar/Nicht auswählbar"),
        (sketch, "Skizzenebene neu festlegen"),
        (plane, "Auswählbar/Nicht auswählbar"),
    ] {
        let menu = browser_menu(&mut s, &row);
        assert!(has(&menu, "In Fenster suchen"), "{row}:\n{menu}");
        assert!(has(&menu, "In Zeitachse suchen"), "{row}:\n{menu}");
        assert!(has(&menu, keep), "{row} behält {keep}:\n{menu}");
    }
}

#[test]
fn catalog_matches_execution_also_in_old_versions() {
    let mut w = cubes();
    // Ohne Auswahl grau mit Grund, und dann ohne Wirkung.
    let why = availability(&w, Action::FindInWindow).expect_err("ohne Auswahl");
    assert_eq!(why, planora_i18n::t("find-nothing-selected"));
    let before = *w.active_tab().state.camera();
    commands::run_action_from(&mut w, Action::FindInWindow, Origin::Menu);
    assert_eq!(w.active_tab().state.camera().target, before.target);
    // Alte Version: aktiv angezeigt und ausgeführt.
    w.active_tab_mut().read_only = true;
    st(&mut w).set_selection(Some(Pick::Body(0)));
    let small = w.active_tab().state.bodies[0].bounds;
    for a in [
        Action::FindInWindow,
        Action::FindInBrowser,
        Action::FindInTimeline,
    ] {
        assert_eq!(availability(&w, a), Ok(()), "{a:?}");
        assert!(a.selection_tool(), "{a:?}");
    }
    commands::run_action_from(&mut w, Action::FindInWindow, Origin::Menu);
    assert!(near(target(&w.active_tab().state), center(small)));
    st(&mut w).tree_reveal = None;
    commands::run_action_from(&mut w, Action::FindInBrowser, Origin::Menu);
    assert!(w.active_tab().state.tree_reveal.is_some());
    commands::run_action_from(&mut w, Action::FindInTimeline, Origin::Menu);
    assert!(!w.active_tab().state.timeline_selection.is_empty());
    // Offene Skizze: „In Fenster suchen“ grau (wie die Auswahlwerkzeuge), „In Browser suchen“
    // sucht die Skizze.
    w.active_tab_mut().read_only = false;
    let s = st(&mut w);
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    assert!(availability(&w, Action::FindInWindow).is_err());
    st(&mut w).tree_reveal = None;
    assert_eq!(availability(&w, Action::FindInBrowser), Ok(()));
    commands::run_action_from(&mut w, Action::FindInBrowser, Origin::Menu);
    assert_eq!(w.active_tab().state.tree_reveal, Some(sk));
}
