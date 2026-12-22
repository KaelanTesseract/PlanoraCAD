//! Auswahlwerkzeuge „Auswahl invertieren“, „Nach Name wählen“ und „Auswahl nach Größe“ (TP 8
//! Etappe 3, Spec §7):
//! Invertieren bleibt bei der Art des zuletzt gewählten Elements, leer heißt alles Sichtbare;
//! Filter, Sperre und Sichtbarkeit gelten. „Auswahl nach Größe“ wählt Körper nach der Diagonale
//! ihres achsparallelen Hüllquaders, die Grenzen zählen mit, Treffer sofort; Abbrechen stellt die
//! alte Auswahl her. Keiner der beiden Befehle ist ein Rückgängig-Schritt.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_box::{self, HitAction};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::keymap::{Action, Area};
use planora_app::running_command::Confirm;
use planora_app::select_tools::{self, NameDialog, SizeDialog};
use planora_app::state::AppState;
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{EdgeRef, FaceRef, Pick};

const SIZE: Vec2 = vec2(1920.0, 1080.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-select-tools");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

fn face(s: &AppState, body: usize, i: usize) -> Pick {
    Pick::Face(FaceRef {
        body,
        face: s.bodies[body].mesh.face_ranges[i].face,
    })
}

fn edge(s: &AppState, body: usize, i: usize) -> Pick {
    Pick::Edge(EdgeRef {
        body,
        edge: s.bodies[body].mesh.edge_lines[i].edge,
    })
}

/// Eine fertige Skizze auf XY mit einem Rechteck (vier Linien).
fn rectangle_sketch(s: &mut AppState) {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(100.0, 0.0), DVec2::new(110.0, 10.0))
        .unwrap();
    s.close_sketch();
}

// ---- Auswahl invertieren ----------------------------------------------------------------------

#[test]
fn invert_face_gives_other_faces() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let f = face(s, 0, 2);
    s.selection.set_single(Some(f));
    select_tools::invert(s);
    let items = s.selection.items();
    assert_eq!(items.len(), 5, "{items:?}");
    assert!(
        items.iter().all(|p| matches!(p, Pick::Face(_))),
        "nur Flächen"
    );
    assert!(!items.contains(&f), "die gewählte Fläche fällt heraus");
}

#[test]
fn invert_edge_gives_other_edges() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let e = edge(s, 0, 0);
    s.selection.set_single(Some(e));
    select_tools::invert(s);
    let items = s.selection.items();
    assert_eq!(items.len(), 11, "{items:?}");
    assert!(
        items.iter().all(|p| matches!(p, Pick::Edge(_))),
        "nur Kanten"
    );
    assert!(!items.contains(&e));
}

#[test]
fn invert_body_skips_hidden_and_locked() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    for _ in 0..4 {
        s.create_box(DVec3::splat(10.0)).unwrap();
    }
    s.set_body_hidden(2, true);
    s.toggle_selectable(&[Pick::Body(3)]);
    s.selection.set_single(Some(Pick::Body(0)));
    select_tools::invert(s);
    assert_eq!(s.selection.items(), [Pick::Body(1)]);

    // Über den Befehl (Menü) ebenso; erneut invertiert kommt Körper 0 zurück.
    commands::run_action_from(&mut w, Action::SelectInvert, Origin::Menu);
    assert_eq!(w.active_tab().state.selection.items(), [Pick::Body(0)]);
}

#[test]
fn invert_empty_selects_all_visible() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    for _ in 0..3 {
        s.create_box(DVec3::splat(10.0)).unwrap();
    }
    rectangle_sketch(s);
    s.set_body_hidden(1, true);
    s.selection.clear();
    select_tools::invert(s);
    let items = s.selection.items().to_vec();
    let bodies: Vec<_> = items
        .iter()
        .filter(|p| matches!(p, Pick::Body(_)))
        .copied()
        .collect();
    assert_eq!(bodies, [Pick::Body(0), Pick::Body(2)], "sichtbare Körper");
    let curves = items
        .iter()
        .filter(|p| matches!(p, Pick::SketchCurve { .. }))
        .count();
    assert_eq!(curves, 4, "die Kurven der Skizze");
    assert_eq!(items.len(), 6, "{items:?}");

    // Filter gelten: ohne Skizzenkurven nur die Körper.
    let s = &mut w.active_tab_mut().state;
    s.tools.filter.sketch_curves = false;
    s.tools.filter.sketch_points = false;
    s.selection.clear();
    select_tools::invert(s);
    assert_eq!(s.selection.items(), [Pick::Body(0), Pick::Body(2)]);
}

#[test]
fn invert_empty_takes_sketches_with_content() {
    // Eine Skizze nur mit Punkten trägt ihre Punkte bei, eine leere nichts.
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let se = s.session_sketch_mut().unwrap();
    se.1.add_point(5.0, 5.0).unwrap();
    se.1.add_point(8.0, 5.0).unwrap();
    s.close_sketch();
    let empty = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.selection.clear();
    select_tools::invert(s);
    let items = s.selection.items();
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(
        items
            .iter()
            .all(|p| matches!(p, Pick::SketchPoint { sketch, .. } if *sketch == sk))
    );
    assert!(!items.iter().any(|p| matches!(p,
        Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } if *sketch == empty)));
}

#[test]
fn invert_mixed_keeps_last_kind() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Kante, dann Fläche: zuletzt die Fläche, also nur Flächen.
    let (e, f) = (edge(s, 0, 0), face(s, 0, 0));
    s.selection.set_single(Some(e));
    s.selection.add(f);
    select_tools::invert(s);
    let items = s.selection.items();
    assert_eq!(items.len(), 5);
    assert!(items.iter().all(|p| matches!(p, Pick::Face(_))));
    // Fläche, dann Kante: nur Kanten.
    s.selection.set_single(Some(f));
    s.selection.add(e);
    select_tools::invert(s);
    let items = s.selection.items();
    assert_eq!(items.len(), 11);
    assert!(items.iter().all(|p| matches!(p, Pick::Edge(_))));
    // Ist die Art im Filter aus (Priorität Körper), bleibt nichts.
    s.tools
        .set_priority(Some(planora_app::select_filter::Priority::Body));
    s.selection.set_single(Some(e));
    select_tools::invert(s);
    assert!(s.selection.is_empty());
}

#[test]
fn invert_available_in_old_versions_not_in_open_sketch() {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    for a in [Action::SelectInvert, Action::SelectBySize] {
        assert_eq!(availability(&w, a), Ok(()), "{a:?}");
    }
    w.active_tab_mut().read_only = true;
    for a in [Action::SelectInvert, Action::SelectBySize] {
        assert_eq!(availability(&w, a), Ok(()), "alte Version: {a:?}");
    }
    w.active_tab_mut().read_only = false;
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    for a in [Action::SelectInvert, Action::SelectBySize] {
        let why = availability(&w, a).expect_err("offene Skizze");
        assert!(!why.is_empty());
        commands::run_action_from(&mut w, a, Origin::Menu);
        assert!(w.active_tab().select_size.is_none());
    }
}

#[test]
fn pinned_invert_runs_from_marking_list() {
    let mut w = ws();
    command_box::pin(
        &mut w.config,
        Area::Model,
        HitAction::App(Action::SelectInvert),
    );
    let st = &mut w.active_tab_mut().state;
    st.create_box(DVec3::splat(10.0)).unwrap();
    st.create_box(DVec3::splat(10.0)).unwrap();
    st.selection.clear();
    planora_app::marking_menu::view::open(
        st,
        egui::pos2(10.0, 10.0),
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)),
    );
    w.serve_menu_commands();
    let list = planora_app::marking_menu::list::list_for_ws(&w, false);
    assert!(
        planora_app::marking_menu::list::actions_of(&list).contains(&Action::SelectInvert),
        "angeheftet in der Liste"
    );
    let grey = &w.active_tab().state.list_grey;
    assert!(
        !grey.iter().any(|(a, _)| *a == Action::SelectInvert),
        "nicht grau: {grey:?}"
    );
    w.active_tab_mut().state.list_request = Some(HitAction::App(Action::SelectInvert));
    w.serve_menu_commands();
    assert_eq!(
        w.active_tab().state.selection.items(),
        [Pick::Body(0), Pick::Body(1)]
    );
}

// ---- Auswahl nach Größe -----------------------------------------------------------------------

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
    /// Die Texte des letzten Bilds.
    seen: Vec<common::Seen>,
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
            seen: Vec::new(),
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
        self.seen = common::collect_seen(&out.shapes);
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

    fn dialog(&mut self) -> Option<SizeDialog> {
        self.tab().select_size.clone()
    }

    fn name_dialog(&mut self) -> Option<NameDialog> {
        self.tab().select_name.clone()
    }

    /// Setzt den Text im offenen Namensfenster (wie Tippen, ohne zu suchen).
    fn type_name(&mut self, text: &str) {
        self.tab().select_name.as_mut().unwrap().text = text.to_string();
        self.settle();
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }
}

/// Würfel mit Kante 10, 20 und 40 (Körper 0, 1, 2) und ein vierter, ausgeblendeter mit 5.
fn cubes() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    for a in [10.0, 20.0, 40.0, 5.0] {
        s.create_box(DVec3::splat(a)).unwrap();
    }
    s.set_body_hidden(3, true);
    s.selection.clear();
    w.observe_history(false);
    w
}

#[test]
fn size_defaults_and_inclusive_bounds() {
    let mut rig = Rig::new(cubes());
    let d = |rig: &mut Rig, j| select_tools::body_size(rig.st(), j);
    let d40 = d(&mut rig, 2);
    assert!((d40 - 40.0 * 3f64.sqrt()).abs() < 1e-9, "Diagonale {d40}");
    rig.run(Action::SelectBySize);
    let dialog = rig.dialog().expect("Fenster offen");
    assert_eq!(rig.st().running_window_key(), Some("select_by_size"));
    assert_eq!(dialog.min, 0.0);
    assert_eq!(dialog.max, d40 / 2.0);
    // Würfel 20 liegt genau auf Max: er zählt mit. Der ausgeblendete fehlt.
    assert_eq!(d(&mut rig, 1), dialog.max);
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);

    // Neue Grenzen wählen sofort neu; Min zählt ebenfalls mit.
    let d20 = d(&mut rig, 1);
    let tab = rig.tab();
    let mut dialog = tab.select_size.take().unwrap();
    dialog.set_bounds(&mut tab.state, d20, d40);
    tab.select_size = Some(dialog);
    assert_eq!(rig.st().selection.items(), [Pick::Body(1), Pick::Body(2)]);

    // Gesperrte Körper zählen nicht.
    let tab = rig.tab();
    tab.state.toggle_selectable(&[Pick::Body(2)]);
    let mut dialog = tab.select_size.take().unwrap();
    dialog.set_bounds(&mut tab.state, 0.0, d40);
    assert_eq!(dialog.hit_count(), 2);
    // Min über Max: nichts gewählt, OK gesperrt.
    dialog.set_bounds(&mut tab.state, d40, d20);
    assert!(!dialog.can_apply());
    assert!(tab.state.selection.is_empty());
}

#[test]
fn size_cancel_restores_selection() {
    let mut rig = Rig::new(cubes());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    // Abbrechen aus dem Markierungsmenü.
    rig.run(Action::SelectBySize);
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.dialog().is_none(), "Fenster zu");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Esc ebenso.
    rig.run(Action::SelectBySize);
    assert!(rig.dialog().is_some());
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    assert!(rig.dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Werkzeugwechsel (ein anderes Befehlsfenster) ebenso.
    rig.run(Action::SelectBySize);
    assert!(rig.dialog().is_some());
    rig.run(Action::CenterOfMass);
    rig.settle();
    assert!(rig.dialog().is_none(), "vom Schwerpunkt abgelöst");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    rig.tab().com_dialog = None;
    rig.settle();
    // OK übernimmt die Treffer.
    rig.run(Action::SelectBySize);
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);
}

#[test]
fn select_tools_no_undo_step() {
    let mut rig = Rig::new(cubes());
    let steps = rig.steps();
    rig.run(Action::SelectInvert);
    assert!(!rig.st().selection.is_empty());
    assert_eq!(rig.steps(), steps, "Invertieren");
    rig.run(Action::SelectBySize);
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);
    assert_eq!(rig.steps(), steps, "OK der Größe");
    rig.run(Action::SelectBySize);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert_eq!(rig.steps(), steps, "Abbrechen");
}

// ---- Nach Name wählen -------------------------------------------------------------------------

/// Würfel „Platte groß“, „Platte klein“, „Block“ (Körper 0 bis 2) und ein ausgeblendeter
/// „Plattenrest“ (Körper 3).
fn named() -> Workspace {
    let mut w = cubes();
    let s = &mut w.active_tab_mut().state;
    for (i, name) in ["Platte groß", "Platte klein", "Block", "Plattenrest"]
        .iter()
        .enumerate()
    {
        let id = s.bodies[i].source.feature;
        s.rename_feature(id, name).unwrap();
        assert_eq!(s.bodies[i].name, *name, "Körper {i} heißt {name}");
    }
    w.observe_history(false);
    w
}

#[test]
fn by_name_substring_case_insensitive() {
    let mut w = named();
    let s = &mut w.active_tab_mut().state;
    assert_eq!(
        select_tools::by_name(s, "plat"),
        [Pick::Body(0), Pick::Body(1)]
    );
    assert_eq!(
        select_tools::by_name(s, "PLAT"),
        [Pick::Body(0), Pick::Body(1)]
    );
    assert_eq!(select_tools::by_name(s, "te kl"), [Pick::Body(1)]);
    assert_eq!(select_tools::by_name(s, "  block "), [Pick::Body(2)]);
    assert!(select_tools::by_name(s, "").is_empty());
    assert!(select_tools::by_name(s, "   ").is_empty());
    assert!(select_tools::by_name(s, "xyz").is_empty());
}

#[test]
fn by_name_skips_hidden_and_locked() {
    let mut w = named();
    let s = &mut w.active_tab_mut().state;
    // „Plattenrest“ (3) ist ausgeblendet und fehlt.
    assert_eq!(
        select_tools::by_name(s, "platte"),
        [Pick::Body(0), Pick::Body(1)]
    );
    s.toggle_selectable(&[Pick::Body(1)]);
    assert_eq!(select_tools::by_name(s, "platte"), [Pick::Body(0)]);
    s.set_body_hidden(0, true);
    assert!(select_tools::by_name(s, "platte").is_empty());
}

#[test]
fn search_waits_for_button_and_keeps_selection_until_then() {
    let mut rig = Rig::new(named());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    rig.run(Action::SelectByName);
    assert_eq!(rig.st().running_window_key(), Some("select_by_name"));
    // Öffnen und Tippen ändern die Auswahl nicht.
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    assert!(
        !rig.name_dialog().unwrap().can_search(),
        "Suchen erst mit Text"
    );
    rig.type_name("plat");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)], "nicht live");
    assert!(rig.name_dialog().unwrap().can_search());
    // „Suchen“ ohne Text wirkt nicht.
    let mut d = rig.name_dialog().unwrap();
    d.text.clear();
    d.search(rig.st());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Mit Text wählt es die Treffer.
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);
    assert_eq!(d.hit_count(), 2);
    assert!(d.can_apply());
    // Ohne Haken „Körper“ gibt es nichts zu suchen.
    let mut d = rig.name_dialog().unwrap();
    d.bodies = false;
    assert!(!d.can_search());
    assert!(d.found(rig.st()).is_empty());
}

#[test]
fn enter_searches_and_confirms() {
    let mut rig = Rig::new(named());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    rig.run(Action::SelectByName);
    // Enter ohne Text tut nichts.
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert!(rig.name_dialog().is_some(), "ohne Text bleibt das Fenster");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Mit Text und ohne vorheriges „Suchen“: Enter sucht und übernimmt.
    rig.type_name("klein");
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert!(rig.name_dialog().is_none(), "Enter bestätigt");
    assert_eq!(rig.st().selection.items(), [Pick::Body(1)]);
    assert_eq!(rig.st().running_window_key(), None);
}

#[test]
fn enter_without_hits_keeps_window() {
    let mut rig = Rig::new(named());
    rig.run(Action::SelectByName);
    rig.type_name("gibtesnicht");
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert!(
        rig.name_dialog().is_some(),
        "ohne Treffer bleibt das Fenster"
    );
    assert!(rig.st().selection.is_empty());
}

#[test]
fn zero_hits_ok_disabled() {
    let mut rig = Rig::new(named());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    rig.run(Action::SelectByName);
    assert!(!rig.name_dialog().unwrap().can_apply());
    // OK von außen ohne Treffer: wirkungslos wie der gesperrte Knopf.
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.name_dialog().is_some());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Nach einer Suche ohne Treffer ebenso; die Auswahl ist dann leer.
    rig.type_name("gibtesnicht");
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    assert_eq!(d.hit_count(), 0);
    *rig.tab().select_name.as_mut().unwrap() = d;
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.name_dialog().is_some());
    // Mit Treffern übernimmt OK.
    rig.type_name("block");
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    *rig.tab().select_name.as_mut().unwrap() = d;
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.name_dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
}

#[test]
fn hits_expand_browser() {
    let mut rig = Rig::new(named());
    // Ordner „Körper“ zu: die Suche klappt ihn auf und rollt zum ersten Treffer.
    rig.st()
        .tree_folders
        .set_open(planora_app::browser::Folder::Bodies, false);
    rig.run(Action::SelectByName);
    rig.type_name("klein");
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    assert!(
        rig.st()
            .tree_folders
            .is_open(planora_app::browser::Folder::Bodies)
    );
    let tip = rig.st().bodies[1].source.feature;
    assert_eq!(rig.st().tree_reveal, Some(tip));
    // Die Treffer bleiben gewählt (nur das Aufklappen, keine Wahl im Baum).
    assert_eq!(rig.st().selection.items(), [Pick::Body(1)]);
}

#[test]
fn name_cancel_restores_selection() {
    let mut rig = Rig::new(named());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    let search = |rig: &mut Rig| {
        rig.run(Action::SelectByName);
        rig.type_name("plat");
        let mut d = rig.name_dialog().unwrap();
        d.search(rig.st());
        assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);
        *rig.tab().select_name.as_mut().unwrap() = d;
    };
    // Abbrechen aus dem Markierungsmenü.
    search(&mut rig);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.name_dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Esc.
    search(&mut rig);
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    assert!(rig.name_dialog().is_none());
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    // Werkzeugwechsel.
    search(&mut rig);
    rig.run(Action::CenterOfMass);
    rig.settle();
    assert!(rig.name_dialog().is_none(), "vom Schwerpunkt abgelöst");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    rig.tab().com_dialog = None;
    rig.settle();
    // Das andere Auswahlfenster löst es ebenfalls ab (ein Befehl zur Zeit).
    rig.run(Action::SelectByName);
    rig.run(Action::SelectBySize);
    assert!(rig.name_dialog().is_none());
    assert!(rig.dialog().is_some());
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
}

/// Ein Bild mit einem zusätzlichen Textfeld `other` vor der App (wie ein Feld in einem anderen
/// Fenster).
fn frame_with_other_field(rig: &mut Rig, other: egui::Id, text: &mut String, events: Vec<Event>) {
    rig.time += 1.0 / 60.0;
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        time: Some(rig.time),
        events,
        ..Default::default()
    };
    let mut f = eframe::Frame::_new_kittest();
    let app = &mut rig.app;
    let out = rig.ctx.run_ui(raw, |ui| {
        // Vor der App gezeichnet: Esc nimmt diesem Feld die Tastatur, bevor das Fenster es sieht
        // (die App merkt sich, dass im Bild davor ein Feld tippte).
        egui::Area::new(egui::Id::unique("planora-test-other-field"))
            .fixed_pos(Pos2::new(900.0, 500.0))
            .show(ui.ctx(), |ui| {
                ui.add(egui::TextEdit::singleline(text).id(other));
            });
        app.ui(ui, &mut f);
    });
    out.drop_without_applying_deltas();
}

#[test]
fn esc_in_the_name_field_restores_and_esc_elsewhere_does_not_cancel() {
    let mut rig = Rig::new(named());
    rig.st().selection.set_single(Some(Pick::Body(2)));
    rig.run(Action::SelectByName);
    rig.type_name("plat");
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    *rig.tab().select_name.as_mut().unwrap() = d;
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);

    // Esc in einem anderen tippenden Feld: Das Fenster bleibt, die Treffer bleiben gewählt.
    let other = egui::Id::unique("planora-test-other-field-edit");
    let mut text = String::from("x");
    // Erst ein Bild mit dem Feld: egui gibt den Fokus eines Felds ab, das es im Bild davor
    // nicht gab.
    frame_with_other_field(&mut rig, other, &mut text, vec![]);
    rig.ctx.memory_mut(|m| m.request_focus(other));
    for _ in 0..2 {
        frame_with_other_field(&mut rig, other, &mut text, vec![]);
    }
    assert!(
        rig.ctx.memory(|m| m.has_focus(other)),
        "das andere Feld tippt: {:?} statt {other:?}",
        rig.ctx.memory(|m| m.focused())
    );
    frame_with_other_field(&mut rig, other, &mut text, vec![key(Key::Escape)]);
    rig.settle();
    assert!(rig.name_dialog().is_some(), "Esc woanders bricht nicht ab");
    assert_eq!(rig.st().selection.items(), [Pick::Body(0), Pick::Body(1)]);

    // Esc im Namensfeld: Abbrechen stellt die alte Auswahl her, und sie bleibt (die Ansicht
    // leert sie im selben Bild nicht).
    let id = egui::Id::unique("planora_select_by_name_field");
    rig.ctx.memory_mut(|m| m.request_focus(id));
    rig.settle();
    assert!(rig.ctx.memory(|m| m.has_focus(id)), "das Namensfeld tippt");
    rig.frame(vec![key(Key::Escape)]);
    assert!(rig.name_dialog().is_none(), "Esc im Feld bricht ab");
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)], "bleibt");
}

#[test]
fn name_available_like_size_and_no_undo_step() {
    let mut w = named();
    assert_eq!(availability(&w, Action::SelectByName), Ok(()));
    w.active_tab_mut().read_only = true;
    assert_eq!(
        availability(&w, Action::SelectByName),
        Ok(()),
        "alte Version"
    );
    // In einer alten Version öffnet der Befehl wirklich (nicht nur im Katalog) und wählt.
    let mut old = Rig::new(w);
    let old_steps = old.steps();
    old.run(Action::SelectByName);
    assert!(old.name_dialog().is_some(), "Fenster auf in alter Version");
    old.type_name("block");
    let mut d = old.name_dialog().unwrap();
    d.search(old.st());
    *old.tab().select_name.as_mut().unwrap() = d;
    assert_eq!(old.st().selection.items(), [Pick::Body(2)]);
    old.st().request_confirm(Confirm::Ok);
    old.settle();
    assert!(old.name_dialog().is_none());
    assert_eq!(old.st().selection.items(), [Pick::Body(2)]);
    assert_eq!(old.steps(), old_steps, "alte Version: kein Schritt");
    let mut w = named();
    w.active_tab_mut().read_only = false;
    let mut rig = Rig::new(w);
    let steps = rig.steps();
    rig.run(Action::SelectByName);
    rig.type_name("block");
    let mut d = rig.name_dialog().unwrap();
    d.search(rig.st());
    *rig.tab().select_name.as_mut().unwrap() = d;
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert_eq!(rig.st().selection.items(), [Pick::Body(2)]);
    assert_eq!(rig.steps(), steps, "OK ohne Rückgängig-Schritt");
    // Bei offener Skizze gesperrt (nur ein Hinweis).
    let s = rig.st();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    assert!(availability(rig.app.ws_mut(), Action::SelectByName).is_err());
    rig.run(Action::SelectByName);
    assert!(rig.name_dialog().is_none());
}

#[test]
fn name_window_is_in_menu_before_size() {
    let menu = select_tools::MENU;
    let pos = |a| menu.iter().position(|m| *m == a).unwrap();
    assert!(pos(Action::SelectByName) < pos(Action::SelectBySize));
}

/// Handtest Befund 8: Min und Max zeigen die Nachkommastellen der Einheit wie die übrigen Längen
/// (mm: zwei), nicht sechs; der Wert dahinter bleibt die genaue halbe Diagonale.
#[test]
fn size_bounds_are_shown_like_other_lengths() {
    use planora_i18n::DisplayUnit;
    planora_i18n::set_global(planora_i18n::german());
    assert_eq!(
        select_tools::format_size(26.925824, DisplayUnit::Millimeter),
        "26,93"
    );
    let mut rig = Rig::new(cubes());
    rig.run(Action::SelectBySize);
    rig.settle();
    let max = rig.dialog().expect("Fenster offen").max;
    assert!((max - 20.0 * 3f64.sqrt()).abs() < 1e-9, "genau: {max}");
    let texts: Vec<String> = rig.seen.iter().map(|t| t.text.clone()).collect();
    assert!(
        texts.iter().any(|t| t == "34,64"),
        "Max gerundet: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.starts_with("34,641")),
        "keine sechs Stellen: {texts:?}"
    );
}

/// Texte des Eigenschaftenfelds (drei Bilder).
fn properties_texts(s: &mut AppState) -> String {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    let mut text = String::new();
    for _ in 0..3 {
        let out = c.run_ui(egui::RawInput::default(), |ui| {
            planora_app::properties::show(ui, s)
        });
        text = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    text
}

/// Kleinigkeit aus dem Handtest: Nach „Auswahl invertieren“ (fünf Flächen) nennt das
/// Eigenschaftenfeld die Anzahl, nicht nur die Art der zuletzt gewählten Fläche; ebenso Kanten.
#[test]
fn properties_count_several_faces_and_edges() {
    planora_i18n::set_global(planora_i18n::german());
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.selected_body = Some(0);
    let f0 = face(&s, 0, 0);
    s.set_selection(Some(f0));
    let one = properties_texts(&mut s);
    assert!(one.contains("Ausgewählte Fläche: "), "{one}");
    let faces: Vec<Pick> = (0..5).map(|i| face(&s, 0, i)).collect();
    s.selection
        .apply(&faces, planora_app::selection::SelectMode::Replace);
    let five = properties_texts(&mut s);
    assert!(five.contains("Ausgewählte Flächen: 5"), "{five}");
    let edges: Vec<Pick> = (0..2).map(|i| edge(&s, 0, i)).collect();
    s.selection
        .apply(&edges, planora_app::selection::SelectMode::Replace);
    let two = properties_texts(&mut s);
    assert!(two.contains("Ausgewählte Kanten: 2"), "{two}");
}
