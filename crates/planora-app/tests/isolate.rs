//! Isolieren, Isolierung aufheben und Alle anzeigen (TP 8 Etappe 3, Spec §8): eine Schicht über
//! den Augen. Die Ansicht folgt ihr, Augen, Stückliste und Zeichnungen nicht. Je Befehl ein
//! Rückgängig-Schritt; im Browser heißt der Eintrag beim isolierten Körper „Isolierung
//! aufheben“.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::browser;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::keymap::Action;
use planora_app::operation_ui::OpChoice;
use planora_app::state::{AppState, ExtrudeSpec, suggest_op};
use planora_app::workspace::Workspace;
use planora_drawing::sheet_info::Stamp;
use planora_drawing::{Paper, Sheet};
use planora_feature::{
    BodyOp, BodyRef, ExtrudeOptions, FeatureId, FeatureKind, Formulas, ProfileSel, SketchPlane,
    StandardPlane,
};
use planora_i18n::tr;
use planora_kernel::boolean::BoolOp;
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn ws() -> Workspace {
    let root = common::temp_root("planora-isolate");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Drei Körper A, B, C (Quader nebeneinander).
fn three_boxes(s: &mut AppState) {
    for size in [10.0, 8.0, 6.0] {
        s.create_box(DVec3::splat(size)).unwrap();
    }
    assert_eq!(s.bodies.len(), 3);
}

fn sketch(s: &mut AppState) -> FeatureId {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(4.0, 3.0))
        .unwrap();
    s.close_sketch();
    id
}

fn key(s: &AppState, j: usize) -> planora_drawing::BodyKey {
    s.document.body_key(s.bodies[j].source)
}

#[test]
fn isolate_hides_others_and_shows_isolated_with_own_eye_off() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    s.set_origin_plane_shown(StandardPlane::XY, true);
    // A selbst aus, Ordner „Körper“ aus: A isoliert wird trotzdem gezeigt.
    s.set_body_hidden(0, true);
    s.toggle_folder_hidden(browser::Folder::Bodies);
    let eyes = s.document.visibility().clone();
    s.isolate(&[0]);
    assert!(s.isolation_active());
    assert!(s.is_isolated(0));
    assert!(!s.is_body_hidden(0), "isoliert = sichtbar");
    assert!(!s.own_body_hidden(0), "das Auge zeigt den wirksamen Stand");
    assert!(s.is_body_hidden(1) && s.is_body_hidden(2));
    assert!(s.is_feature_hidden(sk));
    assert!(s.own_feature_hidden(sk));
    assert!(!s.is_origin_plane_shown(StandardPlane::XY));
    assert!(s.origin_plane_rects().is_empty());
    // Die Augen selbst bleiben, die Isolierung steht daneben.
    let v = s.document.visibility();
    assert_eq!(v.bodies, eyes.bodies);
    assert_eq!(v.features, eyes.features);
    assert_eq!(v.folders, eyes.folders);
    assert_eq!(v.origin_planes, eyes.origin_planes);
    // Zeichnungen und Stückliste lesen weiter nur die Augen.
    assert!(!s.document.body_shown(s.bodies[0].source));
    assert!(!s.document.body_shown(s.bodies[1].source));
}

#[test]
fn new_body_visible_while_isolated() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    s.isolate(&[1]);
    s.create_box(DVec3::splat(4.0)).unwrap();
    assert_eq!(s.bodies.len(), 4);
    assert!(!s.is_body_hidden(3), "neue Körper sind sichtbar");
    let sk = sketch(&mut s);
    assert!(!s.is_feature_hidden(sk), "neue Skizzen auch");
    assert!(s.is_body_hidden(0));
}

#[test]
fn unisolate_restores_previously_hidden() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    s.set_body_hidden(1, true);
    s.isolate(&[0]);
    assert!(s.is_body_hidden(1) && s.is_body_hidden(2));
    s.unisolate();
    assert!(!s.isolation_active());
    assert!(!s.is_body_hidden(0));
    assert!(s.is_body_hidden(1), "B war aus und bleibt aus");
    assert!(!s.is_body_hidden(2), "C ist wieder an");
    assert!(!s.is_feature_hidden(sk));
}

#[test]
fn eye_click_on_hidden_leaves_layer() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    let b = key(&s, 1);
    s.set_body_hidden(1, true);
    s.isolate(&[0]);
    // Auge an B (eigenes Auge aus, aber angezeigt „aus“): B wird sichtbar.
    let hidden = s.own_body_hidden(1);
    assert!(hidden);
    s.set_body_hidden(1, !hidden);
    assert!(!s.is_body_hidden(1));
    assert!(
        !s.document.visibility().bodies.contains(&b),
        "eigenes Auge an"
    );
    assert!(s.is_body_hidden(2), "C bleibt in der Schicht");
    // Auge an der Skizze: verlässt die Schicht.
    let hidden = s.own_feature_hidden(sk);
    s.set_feature_hidden(sk, !hidden);
    assert!(!s.is_feature_hidden(sk));
    // Auge am isolierten Körper: blendet ihn aus (eigenes Auge aus), die Isolierung endet mit
    // dem letzten isolierten Körper.
    let a = key(&s, 0);
    s.set_body_hidden(0, true);
    assert!(s.is_body_hidden(0));
    assert!(s.document.visibility().bodies.contains(&a));
    assert!(!s.isolation_active());
    // Aufheben danach: B bleibt an, C wieder an.
    assert!(!s.is_body_hidden(1) && !s.is_body_hidden(2));
}

#[test]
fn eye_click_on_hidden_group_and_origin_leaves_layer() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    s.selected_feature = Some(sk);
    s.create_sketch_group_from_browser(Some(sk)).unwrap();
    let g = s.document.sketch_groups().groups[0].id;
    s.set_origin_plane_shown(StandardPlane::XZ, true);
    s.isolate(&[0]);
    assert!(s.own_group_hidden(g));
    assert!(s.is_feature_hidden(sk));
    s.set_sketch_group_hidden(g, false);
    assert!(!s.own_group_hidden(g));
    assert!(!s.is_feature_hidden(sk), "die Skizze der Gruppe kommt mit");
    assert!(!s.is_origin_plane_shown(StandardPlane::XZ));
    s.set_origin_plane_shown(StandardPlane::XZ, true);
    assert!(s.is_origin_plane_shown(StandardPlane::XZ));
    assert!(s.isolation_active(), "die Isolierung läuft weiter");
}

#[test]
fn show_all_ends_isolation_and_turns_on_bodies_and_folder() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    let other = sketch(&mut s);
    s.set_feature_hidden(other, true);
    s.set_body_hidden(1, true);
    s.toggle_folder_hidden(browser::Folder::Bodies);
    s.isolate(&[0]);
    s.show_all();
    assert!(!s.isolation_active());
    let v = s.document.visibility();
    assert!(v.bodies.is_empty() && !v.folders.bodies);
    for j in 0..3 {
        assert!(!s.is_body_hidden(j));
    }
    // Skizzen behalten ihr eigenes Auge.
    assert!(!s.is_feature_hidden(sk));
    assert!(s.is_feature_hidden(other));
}

#[test]
fn isolate_is_one_undo_step() {
    let mut w = ws();
    {
        let s = &mut w.active_tab_mut().state;
        three_boxes(s);
        s.set_body_hidden(2, true);
        s.select_single_body(Some(0));
    }
    w.observe_history(false);
    let before = w.active_tab().state.snapshot();
    assert!(availability(&w, Action::Unisolate).is_err());
    assert!(availability(&w, Action::Isolate).is_ok());
    commands::run_action_from(&mut w, Action::Isolate, Origin::Menu);
    w.observe_history(false);
    assert!(w.active_tab().state.isolation_active());
    assert_eq!(w.active_tab().undo_label().as_deref(), Some("Isolieren"));
    // Modell unverändert, nur die Ansicht.
    assert!(before.same_model(&w.active_tab().state.snapshot()));
    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert!(s.document.visibility().isolation.is_none());
    assert_eq!(
        s.document.visibility(),
        &before.visibility,
        "Augen wie vorher"
    );
    assert!(!s.is_body_hidden(1) && s.is_body_hidden(2));
    // Aufheben und Alle anzeigen: je ein Schritt.
    commands::run_action_from(&mut w, Action::Isolate, Origin::Menu);
    w.observe_history(false);
    assert!(availability(&w, Action::Unisolate).is_ok());
    commands::run_action_from(&mut w, Action::Unisolate, Origin::Menu);
    w.observe_history(false);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Isolierung aufheben")
    );
    assert!(!w.active_tab().state.isolation_active());
    commands::run_action_from(&mut w, Action::ShowAll, Origin::Menu);
    w.observe_history(false);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Alle anzeigen")
    );
    assert!(!w.active_tab().state.is_body_hidden(2));
}

#[test]
fn isolate_without_body_is_grey_with_reason() {
    let mut w = ws();
    three_boxes(&mut w.active_tab_mut().state);
    w.active_tab_mut().state.select_single_body(None);
    let why = availability(&w, Action::Isolate).expect_err("grau ohne Körper");
    assert_eq!(why, commands::need_body());
    let why = availability(&w, Action::Unisolate).expect_err("grau ohne Isolierung");
    assert!(!why.is_empty() && !why.starts_with("catalog-"));
    assert!(availability(&w, Action::ShowAll).is_ok());
    commands::run_action_from(&mut w, Action::Isolate, Origin::Menu);
    assert!(!w.active_tab().state.isolation_active());
}

#[test]
fn isolate_save_load_unisolate_keeps_sheet_ids() {
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let mut s = AppState::new();
    // So viele Körper, dass die Stückliste zwei Blätter braucht.
    let rows = planora_drawing::sheet_frame::parts_rows_per_page(sheet) + 2;
    for i in 0..rows {
        s.create_box(DVec3::splat(2.0 + i as f64 * 0.1)).unwrap();
    }
    let stamp = Stamp {
        date: "2026-12-22".into(),
        user: String::new(),
    };
    s.document.add_parts_sheets(sheet, &stamp).unwrap();
    let sheets = s.document.parts_sheets();
    assert_eq!(sheets.len(), 2, "Folgeblatt");
    let drawings = s.snapshot().drawings;
    s.isolate(&[0]);
    assert_eq!(
        s.document.parts_sheets(),
        sheets,
        "Isolieren lässt die Blätter"
    );
    let text = planora_project::encode_version(&s.snapshot()).unwrap();
    let back = planora_project::decode_version(&text, "Test").unwrap();
    let mut l = AppState::from_snapshot(back).unwrap();
    assert!(l.isolation_active());
    assert!(l.is_body_hidden(1) && !l.is_body_hidden(0));
    l.unisolate();
    assert_eq!(l.document.parts_sheets(), sheets);
    assert_eq!(l.snapshot().drawings, drawings, "Folgeblätter unverändert");
    // Ohne Isolierung ist die Datei wieder die alte (kein Format 43).
    assert!(planora_project::required_format(&l.snapshot()) < 43);
}

#[test]
fn consumed_isolated_body_never_traps_the_view() {
    // Bekannte Lücke aus Task 2: Kombinieren verbraucht den isolierten Körper B, sein Schlüssel
    // bleibt in der Schicht. Aufheben und Alle anzeigen müssen trotzdem gehen.
    let mut w = ws();
    {
        let s = &mut w.active_tab_mut().state;
        for (size, x) in [(10.0, 0.0), (10.0, 5.0), (6.0, 50.0)] {
            s.document
                .add_feature(
                    "Q",
                    FeatureKind::Box {
                        size: DVec3::splat(size),
                        origin: DVec3::new(x, x, x),
                    },
                )
                .unwrap();
        }
        s.refresh();
        assert_eq!(s.bodies.len(), 3);
        s.isolate(&[1]);
        s.add_boolean(0, 1, BoolOp::Union).unwrap();
        assert_eq!(s.bodies.len(), 2);
        assert!(s.isolation_active());
        // Die Ansicht ist leer: kein Körper ist mehr isoliert.
        assert!((0..s.bodies.len()).all(|j| s.is_body_hidden(j) && !s.is_isolated(j)));
        s.tree_folders.set_open(browser::Folder::Bodies, true);
    }
    w.observe_history(false);
    assert!(availability(&w, Action::Unisolate).is_ok());
    assert!(availability(&w, Action::ShowAll).is_ok());
    // Ausweg über die Oberfläche: Jede Körperzeile bietet „Isolierung aufheben“ an.
    let unisolate = tr!("action-unisolate");
    let s = &mut w.active_tab_mut().state;
    let name = s.bodies[1].name.clone();
    let mut t = Tree::new();
    let seen = t.menu_of(s, &name);
    let at = common::find(&seen, &unisolate)
        .unwrap_or_else(|| panic!("{}", common::join(&seen)))
        .rect
        .center();
    t.button(s, at, PointerButton::Primary);
    assert!(!s.isolation_active());
    assert!((0..s.bodies.len()).all(|j| !s.is_body_hidden(j)));
}

#[test]
fn folder_eye_shows_effective_state_while_isolated() {
    use browser::Folder;
    let mut s = AppState::new();
    three_boxes(&mut s);
    let sk = sketch(&mut s);
    s.isolate(&[0]);
    let flags = s.document.visibility().folders;
    assert!(
        s.is_folder_hidden(Folder::Sketches),
        "alle Skizzen in der Schicht"
    );
    assert!(
        !s.is_folder_hidden(Folder::Bodies),
        "der isolierte Körper ist sichtbar"
    );
    assert_eq!(s.document.visibility().folders, flags, "nur die Anzeige");
    // Das Auge am Ordner nimmt den Inhalt aus der Schicht; der Schalter bleibt.
    s.toggle_folder_hidden(Folder::Sketches);
    assert!(!s.is_feature_hidden(sk));
    assert!(!s.is_folder_hidden(Folder::Sketches));
    assert_eq!(s.document.visibility().folders, flags);
    assert!(s.isolation_active());
    s.unisolate();
    assert!(!s.is_folder_hidden(Folder::Sketches));
}

/// Skizze mit einem Rechteck von `a` nach `b` auf XY; liefert Skizze und Profil 0.
fn rect_sketch(s: &mut AppState, a: DVec2, b: DVec2) -> (FeatureId, ProfileSel) {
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
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    (sk, ProfileSel::Refs(vec![refs[0].clone()]))
}

fn extrude(sketch: FeatureId, profiles: ProfileSel) -> ExtrudeSpec {
    ExtrudeSpec {
        sketch,
        profiles,
        height: 5.0,
        taper: 0.0,
        options: ExtrudeOptions::default(),
        formulas: Formulas::new(),
    }
}

#[test]
fn extrude_defaults_follow_the_isolation() {
    let mut s = AppState::new();
    // A bei 0, B bei x = 50 (je 10 mm).
    let mut ids = Vec::new();
    for x in [0.0, 50.0] {
        ids.push(
            s.document
                .add_feature(
                    "Q",
                    FeatureKind::Box {
                        size: DVec3::splat(10.0),
                        origin: DVec3::new(x, 0.0, 0.0),
                    },
                )
                .unwrap(),
        );
    }
    s.refresh();
    let a = BodyRef {
        feature: ids[0],
        index: 0,
    };
    let b = BodyRef {
        feature: ids[1],
        index: 0,
    };
    s.isolate(&[0]);
    // Ein Werkzeug durch B: B ist ausgeblendet, also weder Vorschlag „Verbinden“ noch Vorgabe.
    let (sk, profiles) = rect_sketch(&mut s, DVec2::new(52.0, 2.0), DVec2::new(54.0, 4.0));
    assert_eq!(
        suggest_op(&s, &extrude(sk, profiles), None),
        BodyOp::NewBody
    );
    let list = OpChoice::new().list(&s, None, &[b]);
    assert_eq!(list, vec![(b, false)], "B ist keine Vorgabe");
    // Umgekehrt: A isoliert, sein eigenes Auge aus; A ist sichtbar und nimmt teil.
    let mut v = s.document.visibility().clone();
    v.bodies.insert(s.document.body_key(a));
    s.document.set_visibility(v);
    assert!(s.is_isolated(0) && !s.is_body_hidden(0));
    let (sk, profiles) = rect_sketch(&mut s, DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    assert_eq!(suggest_op(&s, &extrude(sk, profiles), None), BodyOp::Join);
    assert_eq!(OpChoice::new().list(&s, None, &[a]), vec![(a, true)]);
}

/// Browser ohne Fenster (1920×1080), Rohereignisse je Bild.
struct Tree {
    ctx: egui::Context,
    time: f64,
}

impl Tree {
    fn new() -> Tree {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        planora_app::theme::apply(&ctx, true);
        Tree { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> Vec<common::Seen> {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| browser::show(ui, s));
        let seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self, s: &mut AppState) -> Vec<common::Seen> {
        self.frame(s, vec![]);
        self.frame(s, vec![])
    }

    fn button(&mut self, s: &mut AppState, p: Pos2, button: PointerButton) -> Vec<common::Seen> {
        let ev = |pressed| Event::PointerButton {
            pos: p,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, vec![Event::PointerMoved(p)]);
        self.frame(s, vec![ev(true)]);
        self.frame(s, vec![ev(false)]);
        self.settle(s)
    }

    /// Rechtsklick auf die Zeile `name` (neben dem Auge); die Texte danach.
    fn menu_of(&mut self, s: &mut AppState, name: &str) -> Vec<common::Seen> {
        self.settle(s);
        let eye = browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"));
        let at = eye.center() + vec2(80.0, 0.0);
        self.button(s, at, PointerButton::Secondary)
    }

    fn close(&mut self, s: &mut AppState) {
        self.frame(
            s,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        self.settle(s);
    }
}

#[test]
fn browser_menu_shows_unisolate_on_isolated_body() {
    let mut s = AppState::new();
    three_boxes(&mut s);
    s.tree_folders.set_open(browser::Folder::Bodies, true);
    let a = s.bodies[0].name.clone();
    let b = s.bodies[1].name.clone();
    let isolate = tr!("action-isolate");
    let unisolate = tr!("action-unisolate");
    let mut t = Tree::new();
    let seen = t.menu_of(&mut s, &a);
    assert!(
        common::find(&seen, &isolate).is_some(),
        "{}",
        common::join(&seen)
    );
    assert!(common::find(&seen, &unisolate).is_none());
    // „Isolieren“ wählen: A isoliert, ein Eintrag im Menü.
    let at = common::find(&seen, &isolate).unwrap().rect.center();
    t.button(&mut s, at, PointerButton::Primary);
    assert!(s.is_isolated(0));
    assert!(s.is_body_hidden(1));
    // Beim isolierten Körper heißt der Eintrag „Isolierung aufheben“.
    let seen = t.menu_of(&mut s, &a);
    assert!(common::find(&seen, &unisolate).is_some());
    assert!(common::find(&seen, &isolate).is_none());
    t.close(&mut s);
    // Bei einem anderen Körper bleibt „Isolieren“ und wechselt die Isolierung.
    let seen = t.menu_of(&mut s, &b);
    let at = common::find(&seen, &isolate)
        .unwrap_or_else(|| panic!("{}", common::join(&seen)))
        .rect
        .center();
    t.button(&mut s, at, PointerButton::Primary);
    assert!(s.is_isolated(1) && !s.is_isolated(0));
    assert!(s.is_body_hidden(0));
    let seen = t.menu_of(&mut s, &b);
    let at = common::find(&seen, &unisolate).unwrap().rect.center();
    t.button(&mut s, at, PointerButton::Primary);
    assert!(!s.isolation_active());
    assert!((0..3).all(|j| !s.is_body_hidden(j)));
}
