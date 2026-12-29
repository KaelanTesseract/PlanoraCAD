//! Befehle rechnen im Hintergrund (T-B7): „OK“, Zeitleiste, Rückgängig und Öffnen lassen das
//! Hauptfenster frei, sind abbrechbar und bleiben ein Rückgängig-Schritt. Festgehalten wird die
//! Rechnung mit [`hold_for_tests`], also unabhängig davon, wie schnell der Rechner ist.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::background::{self, hold_for_tests};
use planora_app::keymap::Action;
use planora_app::project_actions::open_node;
use planora_feature::{BodyRef, FeatureKind, FieldKey, ParamEdit, ParamUnit};
use planora_i18n::tr;
use planora_kernel::boolean::checks_for_tests;
use planora_math::DVec3;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Hält die Rechnungen dieses Threads fest, bis er [`Hold::release`] ruft.
struct Hold(Arc<AtomicBool>);

impl Hold {
    fn new() -> Hold {
        let flag = Arc::new(AtomicBool::new(true));
        hold_for_tests(Some(Arc::clone(&flag)));
        Hold(flag)
    }

    fn release(&self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.release();
        hold_for_tests(None);
    }
}

fn wait_done(rig: &mut Rig) {
    let start = Instant::now();
    while background::running(rig.st()) {
        assert!(start.elapsed() < Duration::from_secs(60), "endet nicht");
        std::thread::sleep(Duration::from_millis(2));
        rig.frame(vec![]);
    }
    rig.settle();
}

/// Platte mit einem Pfosten und offenem Fenster „Kombinieren“ (Ausschneiden), bereit zum
/// Bestätigen, wie im Programm mit Rechnen im Hintergrund.
fn ready() -> (Rig, [BodyRef; 2]) {
    let (mut rig, a) = box_rig();
    let b = quader(rig.st(), "Pfosten", DVec3::new(-5.0, -5.0, 0.0));
    rig.st().refresh();
    rig.st().set_selection(None);
    rig.st().selected_body = None;
    rig.app.ws_mut().background_on = true;
    rig.settle();
    run_action(&mut rig, Action::BooleanSubtract);
    for i in 0..2 {
        let top = face(rig.st(), i, DVec3::Z);
        rig.pick(i, top);
    }
    wait_ready(&mut rig);
    (rig, [a, b])
}

fn steps(rig: &mut Rig) -> usize {
    rig.st().document.features().len()
}

#[test]
fn ok_computes_in_the_background_and_stays_one_undo_step() {
    let (mut rig, [a, _]) = ready();
    let mut plain = rig.st().document.clone();
    let (before, undo) = (steps(&mut rig), rig.tab().history().undo_len());
    let hold = Hold::new();
    let work = checks_for_tests();
    rig.press(Key::Enter);
    assert!(background::running(rig.st()));
    // Das Fenster bleibt offen, das Dokument unverändert, die Ansicht frei.
    assert!(rig.tab().dialog.is_some());
    assert_eq!(steps(&mut rig), before);
    assert_eq!(rig.tab().history().undo_len(), undo);
    let seen = rig.settle();
    assert!(has(&seen, &tr!("background-running")), "{}", all(&seen));
    rig.st().camera_mut().distance *= 0.5;
    rig.settle();
    assert!(background::running(rig.st()), "Zoomen stört nicht");
    assert_eq!(rig.tab().undo_blocked(), Some(tr!("background-locked")));

    hold.release();
    wait_done(&mut rig);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(steps(&mut rig), before + 1);
    assert_eq!(rig.tab().history().undo_len(), undo + 1);
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
    // Dasselbe Ergebnis wie ohne Hintergrund.
    let made = rig.st().document.features().last().unwrap().clone();
    let id = plain
        .add_feature(made.name.clone(), made.kind.clone())
        .unwrap();
    assert_eq!(id, made.id);
    assert_eq!(
        plain.result_version(id),
        rig.st().document.result_version(id)
    );
    let solid = |d: &planora_feature::Document| format!("{:?}", d.body(a_of(id)).unwrap());
    fn a_of(feature: planora_feature::FeatureId) -> BodyRef {
        BodyRef { feature, index: 0 }
    }
    assert_eq!(solid(&plain), solid(&rig.st().document));
    assert!(matches!(&made.kind, FeatureKind::Combine(c) if c.target == a));
}

#[test]
fn cancel_leaves_nothing_and_keeps_the_window() {
    let (mut rig, _) = ready();
    let before = rig.st().document.snapshot();
    let undo = rig.tab().history().undo_len();
    let hold = Hold::new();
    for by_key in [true, false] {
        rig.press(Key::Enter);
        assert!(background::running(rig.st()));
        if by_key {
            rig.press(Key::Escape);
        } else {
            let seen = rig.settle();
            let text = label_of(&seen, &tr!("background-running"));
            let cancel = seen
                .iter()
                .filter(|s| s.text == tr!("common-cancel"))
                .min_by_key(|s| (s.rect.center().y - text.center().y).abs() as i32)
                .unwrap()
                .rect;
            rig.click(cancel.center());
        }
        wait_done(&mut rig);
        assert!(rig.tab().dialog.is_some(), "das Fenster bleibt offen");
        assert!(rig.st().document.snapshot().same_content(&before));
        assert_eq!(rig.tab().history().undo_len(), undo);
    }
    // Die Eingaben stehen noch: Noch einmal bestätigen geht.
    hold.release();
    rig.press(Key::Enter);
    wait_done(&mut rig);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.tab().history().undo_len(), undo + 1);
}

#[test]
fn a_changed_document_takes_no_stale_result() {
    let (mut rig, [_, b]) = ready();
    let hold = Hold::new();
    rig.press(Key::Enter);
    rig.st().document.set_suppressed(b.feature, true).unwrap();
    rig.st().document.set_suppressed(b.feature, false).unwrap();
    let now = steps(&mut rig);
    hold.release();
    wait_done(&mut rig);
    assert_eq!(steps(&mut rig), now);
    assert!(rig.tab().dialog.is_some());
    let seen = rig.settle();
    assert!(
        all(&seen).contains("während der Rechnung geändert"),
        "{}",
        all(&seen)
    );
    // Mit dem neuen Stand geht es.
    rig.press(Key::Enter);
    wait_done(&mut rig);
    assert_eq!(steps(&mut rig), now + 1);
}

#[test]
fn closing_the_window_ends_the_run() {
    let (mut rig, _) = ready();
    let _hold = Hold::new();
    let before = steps(&mut rig);
    rig.press(Key::Enter);
    rig.tab().close_dialogs();
    rig.settle();
    assert!(!background::running(rig.st()));
    assert_eq!(steps(&mut rig), before);
}

#[test]
fn a_failing_step_says_why_and_leaves_nothing() {
    use planora_feature::FeatureId;
    let (mut rig, _) = box_rig();
    let bad = FeatureKind::Box {
        size: DVec3::new(-1.0, 5.0, 5.0),
        origin: DVec3::ZERO,
    };
    let mut told = Vec::new();
    for on in [false, true] {
        let st = rig.st();
        st.background_on = on;
        let before = st.document.snapshot();
        let mut error = None;
        let bad = bad.clone();
        let command = move |st: &mut planora_app::state::AppState,
                            error: &mut Option<planora_app::msg::Msg>| {
            let id: Result<FeatureId, _> = st.document.add_feature("Quader", bad);
            let failed = id.map_err(|e| e.to_string()).and_then(|id| {
                let status = format!("{:?}", st.document.feature(id).unwrap().status);
                st.document.delete(id).unwrap();
                Err::<(), _>(status)
            });
            *error = failed.err().map(planora_app::msg::Msg::Raw);
            error.is_none()
        };
        assert!(!background::in_window(st, &mut error, command));
        let start = Instant::now();
        while background::running(st) && start.elapsed() < Duration::from_secs(60) {
            assert!(!background::window_done(st, &mut error));
        }
        assert_eq!(st.document.snapshot().features, before.features);
        told.push(error.expect("mit Grund").text());
    }
    assert_eq!(told[0], told[1]);
}

#[test]
fn timeline_and_undo_compute_in_the_background() {
    let (mut rig, _) = ready();
    rig.press(Key::Enter);
    wait_done(&mut rig);
    let id = rig.st().document.features().last().unwrap().id;
    let undo = rig.tab().history().undo_len();
    let bodies = rig.st().bodies.len();
    let hold = Hold::new();
    background::run(rig.st(), move |st| {
        let _ = planora_app::browser::toggle_suppress(st, id);
    });
    assert!(background::running(rig.st()));
    assert!(!rig.st().document.feature(id).unwrap().suppressed);
    // Ein zweiter Befehl wartet nicht unbemerkt.
    background::run(rig.st(), |_| panic!("läuft nicht"));
    assert_eq!(rig.st().message, Some(tr!("background-locked")));
    hold.release();
    wait_done(&mut rig);
    assert!(rig.st().document.feature(id).unwrap().suppressed);
    assert_eq!(rig.tab().history().undo_len(), undo + 1);

    let hold = Hold::new();
    let work = checks_for_tests();
    run_action(&mut rig, Action::Undo);
    assert!(background::running(rig.st()));
    assert!(rig.st().document.feature(id).unwrap().suppressed);
    hold.release();
    wait_done(&mut rig);
    assert!(!rig.st().document.feature(id).unwrap().suppressed);
    assert_eq!(rig.st().bodies.len(), bodies);
    assert_eq!(rig.tab().history().undo_len(), undo);
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );

    // Abgebrochen bleibt der Stand, und Wiederholen geht danach.
    let hold = Hold::new();
    run_action(&mut rig, Action::Redo);
    rig.press(Key::Escape);
    wait_done(&mut rig);
    assert!(!rig.st().document.feature(id).unwrap().suppressed);
    hold.release();
    run_action(&mut rig, Action::Redo);
    wait_done(&mut rig);
    assert!(rig.st().document.feature(id).unwrap().suppressed);
}

/// Bibliothek mit einem Dokument „Teil“ (Platte mit Ausschnitt); gibt seinen Pfad zurück.
fn saved() -> (Rig, planora_project::library::NodePath) {
    let (mut rig, _) = ready();
    rig.press(Key::Enter);
    wait_done(&mut rig);
    let ws = rig.app.ws_mut();
    let project = ws.library.as_ref().unwrap().create_project("P").unwrap();
    ws.save_as(&project, "Teil", "Anfang").unwrap();
    let path = ws.active_tab().path.clone().unwrap();
    ws.new_tab();
    ws.close_tab(0);
    rig.settle();
    (rig, path)
}

#[test]
fn opening_computes_in_the_background() {
    let (mut rig, path) = saved();
    let tabs = |rig: &mut Rig| rig.app.ws_mut().tabs.len();
    let hold = Hold::new();
    let work = checks_for_tests();
    open_node(rig.app.ws_mut(), &path);
    let seen = rig.settle();
    let text = tr!("background-opening", name = "Teil");
    assert!(has(&seen, &text), "{}", all(&seen));
    assert_eq!(rig.app.ws_mut().active_tab().path, None);
    // Abbrechen öffnet nichts.
    rig.press(Key::Escape);
    let seen = rig.settle();
    assert!(!has(&seen, &text));
    assert_eq!((tabs(&mut rig), rig.tab().path.clone()), (1, None));

    open_node(rig.app.ws_mut(), &path);
    hold.release();
    let start = Instant::now();
    while rig.tab().path.is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "öffnet nicht");
        std::thread::sleep(Duration::from_millis(2));
        rig.frame(vec![]);
    }
    assert_eq!(tabs(&mut rig), 1);
    assert_eq!(rig.st().bodies.len(), 1);
    assert_eq!(steps(&mut rig), 3);
    assert_eq!(rig.tab().history().undo_len(), 0);
    assert!(!rig.tab().is_dirty());
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
}

/// Die Miniatur entsteht beim Speichern und beim Öffnen aus den Netzen der Ansicht, auch wenn
/// der Aufbau für das Fenster „Projekte“ zu lange dauert (T-B6: Gewinde).
#[test]
fn saving_and_opening_leave_a_preview() {
    use planora_app::thumbnail_cache::*;
    let (mut rig, path) = saved();
    let library = rig.app.ws_mut().library.as_ref().unwrap();
    let dir = library.document_dir(&path).unwrap();
    let dark = rig.st().dark;
    let wait = |dir: &std::path::Path| {
        let key = ThumbKey::current(dir, dark).unwrap();
        let start = Instant::now();
        loop {
            if let Some(Thumb::Image(img)) = load_cached(dir, &key) {
                return img;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "kein Bild");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let made = wait(&dir);
    // Dasselbe Motiv wie beim Aufbau aus der Datei.
    let key = ThumbKey::current(&dir, dark).unwrap();
    let Thumb::Image(built) = build(&dir, &key, &BuildLimits::default()) else {
        panic!("kein Aufbau")
    };
    let off = made.rgba.iter().zip(&built.rgba);
    let off = off.filter(|(a, b)| a.abs_diff(**b) > 40).count();
    assert!(off * 100 < made.rgba.len(), "{off} Punkte anders");
    // Eine ältere Datei steht als „zu aufwendig“ da; Öffnen holt das Bild nach.
    store(&dir, &key, &Thumb::TooComplex).unwrap();
    open_node(rig.app.ws_mut(), &path);
    let start = Instant::now();
    while rig.tab().path.is_none() && start.elapsed() < Duration::from_secs(60) {
        rig.frame(vec![]);
    }
    wait(&dir);
    // „Version wiederherstellen“ legt eine neue Version an: auch sie bekommt ihr Bild.
    planora_app::versions_panel::restore(rig.app.ws_mut(), 1);
    wait_tab(&mut rig, |r| r.tab().based_on == Some(2));
    wait(&dir);
    assert!(rig.st().background_on, "rechnet weiter im Hintergrund");
}

/// Auch „Sperre übernehmen“ holt das fehlende Bild nach.
#[test]
fn taking_over_a_lock_leaves_a_preview() {
    use planora_app::thumbnail_cache::*;
    let (mut rig, path) = saved();
    let library = rig.app.ws_mut().library.as_ref().unwrap();
    let dir = library.document_dir(&path).unwrap();
    let root = library.root().path().to_path_buf();
    let library = planora_project::library::Library::open(&root).unwrap();
    let mut other = planora_app::workspace::Workspace::new(Some(library), Default::default());
    open_node(&mut other, &path);
    let key = ThumbKey::current(&dir, rig.st().dark).unwrap();
    // Erst das Bild vom Speichern abwarten, sonst käme es noch nach.
    let image = || {
        let start = Instant::now();
        while !matches!(load_cached(&dir, &key), Some(Thumb::Image(_))) {
            assert!(start.elapsed() < Duration::from_secs(20), "kein Bild");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    image();
    store(&dir, &key, &Thumb::TooComplex).unwrap();
    rig.app.ws_mut().prompt = Some(planora_app::workspace::Prompt::TakeOver {
        path: path.clone(),
        version: None,
    });
    rig.settle();
    rig.click_text(&tr!("prompt-locked-title"), &tr!("prompt-take-over"));
    wait_tab(&mut rig, |r| r.tab().path.is_some());
    image();
}

/// Die Leiste „… wird geöffnet“ liegt über dem Fenster „Projekte“, und ihr Knopf geht.
#[test]
fn the_opening_banner_works_over_the_projects_window() {
    let (mut rig, path) = saved();
    let _hold = Hold::new();
    rig.frame(vec![key(Key::O, egui::Modifiers::COMMAND)]);
    rig.settle();
    open_node(rig.app.ws_mut(), &path);
    let seen = rig.settle();
    let text = tr!("background-opening", name = "Teil");
    let at = seen.iter().find(|s| s.text == text).expect("Leiste").rect;
    let cancel = seen
        .iter()
        .filter(|s| s.text == tr!("common-cancel"))
        .find(|s| (s.rect.center().y - at.center().y).abs() < 4.0)
        .expect("Knopf „Abbrechen“")
        .rect
        .center();
    let window = egui::Id::unique("planora_projects_window");
    let window = rig.ctx.memory(|m| m.area_rect(window)).expect("Projekte");
    assert!(
        window.contains(cancel),
        "Fenster {window:?} unter {cancel:?}"
    );
    let top = rig.ctx.layer_id_at(cancel).expect("Ebene");
    assert_eq!(top.order, egui::Order::Tooltip, "{top:?}");
    rig.click(cancel);
    assert!(!has(&rig.settle(), &text));
    assert_eq!(rig.tab().path, None);
}

#[test]
fn a_broken_document_names_the_reason() {
    let (mut rig, path) = saved();
    let dir = rig
        .app
        .ws_mut()
        .library
        .as_ref()
        .unwrap()
        .document_dir(&path)
        .unwrap();
    for f in std::fs::read_dir(dir.join("versionen")).unwrap() {
        std::fs::write(f.unwrap().path(), "kaputt").unwrap();
    }
    open_node(rig.app.ws_mut(), &path);
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        rig.frame(vec![]);
    }
    assert_eq!(rig.tab().path, None);
    assert!(rig.app.ws_mut().prompt.is_some());
}

/// Quader mit offenem Fenster `action` (Verschieben, Ausrichten, Maßstab), bereit für „OK“.
fn moving(action: Action) -> Rig {
    let (mut rig, _) = box_rig();
    if action == Action::Align {
        quader(rig.st(), "Ziel", DVec3::new(100.0, 0.0, 0.0));
        rig.st().refresh();
    }
    rig.app.ws_mut().background_on = true;
    rig.st().select_single_body(Some(0));
    run_action(&mut rig, action);
    let s = rig.st();
    if let Some(mut d) = s.move_dialog.take() {
        d.set_text(s, FieldKey::X, "5");
        s.move_dialog = Some(d);
    }
    if let Some(d) = &mut s.scale_dialog {
        d.set_text(FieldKey::Massstab, "2");
    }
    if action == Action::Align {
        for i in 0..2 {
            let top = face(rig.st(), i, DVec3::Z);
            rig.pick(i, top);
        }
    }
    rig.st().refresh();
    rig.app.ws_mut().observe_history(false);
    rig.settle();
    rig
}

fn moving_open(rig: &mut Rig) -> bool {
    let s = rig.st();
    s.move_dialog.is_some() || s.align_dialog.is_some() || s.scale_dialog.is_some()
}

#[test]
fn moving_aligning_and_scaling_compute_in_the_background() {
    for action in [Action::MoveCopy, Action::Align, Action::Scale] {
        let mut rig = moving(action);
        assert!(moving_open(&mut rig), "{action:?}");
        let (before, undo) = (steps(&mut rig), rig.tab().history().undo_len());
        let hold = Hold::new();
        rig.press(Key::Enter);
        assert!(background::running(rig.st()), "{action:?}");
        assert!(
            moving_open(&mut rig),
            "{action:?}: das Fenster bleibt offen"
        );
        assert_eq!(steps(&mut rig), before);
        // Abbrechen lässt nichts zurück, das Fenster ist wieder frei.
        rig.press(Key::Escape);
        wait_done(&mut rig);
        assert!(moving_open(&mut rig), "{action:?}");
        assert_eq!(steps(&mut rig), before);

        rig.press(Key::Enter);
        hold.release();
        wait_done(&mut rig);
        assert!(!moving_open(&mut rig), "{action:?}: das Fenster schließt");
        assert_eq!(steps(&mut rig), before + 1, "{action:?}");
        assert_eq!(rig.tab().history().undo_len(), undo + 1, "{action:?}");
        assert!(rig.st().move_preview.is_none());
    }
}

/// Platte, Pfosten mit eigenem Verschieben, Ausschnitt: Ändern des Verschiebens rechnet den
/// Schnitt neu.
fn edited_move() -> (Rig, planora_feature::FeatureId) {
    let (mut rig, a) = box_rig();
    let b = quader(rig.st(), "Pfosten", DVec3::new(-5.0, -5.0, 0.0));
    let motion = planora_feature::Motion::Translate {
        space: planora_feature::Space::Design,
        delta: DVec3::X,
    };
    let bodies = vec![b];
    let kind = FeatureKind::MoveBodies(planora_feature::BodyMove { bodies, motion });
    let step = rig.st().document.add_feature("Verschieben", kind).unwrap();
    let moved = BodyRef {
        feature: step,
        index: 0,
    };
    let kind = FeatureKind::Boolean {
        op: planora_kernel::boolean::BoolOp::Difference,
        target: a,
        tool: moved,
    };
    rig.st().document.add_feature("Ausschnitt", kind).unwrap();
    rig.st().refresh();
    rig.app.ws_mut().observe_history(false);
    rig.app.ws_mut().background_on = true;
    rig.tab().open_edit(step);
    let s = rig.st();
    let mut d = s.move_dialog.take().expect("Fenster");
    d.set_text(s, FieldKey::X, "3");
    s.move_dialog = Some(d);
    rig.settle();
    (rig, step)
}

#[test]
fn an_edited_move_is_not_computed_twice() {
    let (mut rig, step) = edited_move();
    let hold = Hold::new();
    let work = checks_for_tests();
    rig.press(Key::Enter);
    assert!(background::running(rig.st()));
    hold.release();
    wait_done(&mut rig);
    assert!(!moving_open(&mut rig));
    let kind = &rig.st().document.feature(step).unwrap().kind;
    assert!(format!("{kind:?}").contains("3.0"), "{kind:?}");
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
    let last = rig.st().document.features().last().unwrap();
    assert_eq!(last.status, planora_feature::FeatureStatus::Ok);
}

/// Platte mit Ausschnitt, dessen Pfosten so breit ist wie der Parameter „Breite“; das Fenster
/// „Parameter“ ist offen.
fn with_parameter() -> (Rig, planora_feature::ParamId) {
    let (mut rig, _) = ready();
    rig.press(Key::Enter);
    wait_done(&mut rig);
    let s = rig.st();
    let id = s.add_parameter().unwrap();
    s.edit_parameter(id, breite("20")).unwrap();
    let pfosten = s.document.features()[1].id;
    let f = s.document.feature(pfosten).unwrap();
    assert!(matches!(f.kind, FeatureKind::Box { .. }));
    let formulas = [(FieldKey::X, "Breite".to_string())].into_iter().collect();
    s.document
        .update_with_formulas(pfosten, |_| {}, formulas)
        .unwrap();
    s.refresh();
    rig.app.ws_mut().observe_history(false);
    run_action(&mut rig, Action::Parameters);
    assert!(rig.tab().parameter_dialog.is_some());
    (rig, id)
}

fn breite(formula: &str) -> ParamEdit {
    ParamEdit {
        name: "Breite".to_string(),
        formula: formula.to_string(),
        unit: ParamUnit::Length,
        comment: String::new(),
    }
}

fn formula_of(rig: &mut Rig, id: planora_feature::ParamId) -> String {
    let p = rig.st().document.parameter(id).unwrap();
    p.formula.clone()
}

/// Tippt `text` in das Formelfeld des Parameters, das gerade `old` zeigt.
fn type_formula(rig: &mut Rig, old: &str, text: &str) {
    let title = tr!("param-title");
    let seen = rig.settle();
    let t = seen.iter().find(|s| s.text == title).expect("Fenster").rect;
    let field = seen
        .iter()
        .find(|s| s.text == old && s.rect.top() > t.top())
        .unwrap_or_else(|| panic!("„{old}“ fehlt: {}", all(&seen)))
        .rect;
    rig.click(field.center());
    rig.frame(vec![key(Key::A, egui::Modifiers::COMMAND)]);
    rig.frame(vec![egui::Event::Text(text.to_string())]);
    rig.frame(vec![]);
}

#[test]
fn a_parameter_computes_in_the_background() {
    let (mut rig, id) = with_parameter();
    let undo = rig.tab().history().undo_len();
    let hold = Hold::new();
    let work = checks_for_tests();
    type_formula(&mut rig, "20", "25");
    rig.press(Key::Enter);
    assert!(background::running(rig.st()));
    assert_eq!(formula_of(&mut rig, id), "20");
    // Abbrechen: Das Dokument bleibt, der Entwurf auch.
    rig.press(Key::Escape);
    wait_done(&mut rig);
    assert_eq!(formula_of(&mut rig, id), "20");
    let dialog = rig.tab().parameter_dialog.as_ref().expect("bleibt offen");
    assert_eq!(
        dialog.text(id, planora_app::parameter_dialog::Column::Formula),
        Some("25")
    );

    type_formula(&mut rig, "25", "30");
    rig.press(Key::Enter);
    assert!(background::running(rig.st()));
    hold.release();
    wait_done(&mut rig);
    assert_eq!(formula_of(&mut rig, id), "30");
    assert_eq!(rig.tab().history().undo_len(), undo + 1);
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
}

/// Ein Klick auf das Kreuz verlässt das Feld und übernimmt es: Die Eingabe geht nicht verloren,
/// auch wenn die Rechnung das Fenster überdauert.
#[test]
fn closing_the_parameters_keeps_the_last_entry() {
    let (mut rig, id) = with_parameter();
    let hold = Hold::new();
    type_formula(&mut rig, "20", "25");
    let dialog = rig.tab().parameter_dialog.as_ref().unwrap();
    let corner = dialog.last_rect.unwrap().right_top();
    rig.click(corner + egui::vec2(-16.0, 16.0));
    rig.settle();
    assert!(background::running(rig.st()));
    let title = tr!("param-title");
    assert!(!has(&rig.settle(), &title), "das Fenster ist zu");
    hold.release();
    wait_done(&mut rig);
    assert_eq!(formula_of(&mut rig, id), "25");
    assert!(rig.tab().parameter_dialog.is_none());
}

fn wait_tab(rig: &mut Rig, done: impl Fn(&mut Rig) -> bool) {
    let start = Instant::now();
    while !done(rig) {
        assert!(start.elapsed() < Duration::from_secs(60), "öffnet nicht");
        std::thread::sleep(Duration::from_millis(2));
        rig.frame(vec![]);
    }
    rig.settle();
}

#[test]
fn an_old_version_opens_in_the_background() {
    let (mut rig, path) = saved();
    rig.app.ws_mut().background_on = false;
    open_node(rig.app.ws_mut(), &path);
    rig.st().create_box(DVec3::splat(3.0)).unwrap();
    rig.app.ws_mut().save_active("mehr", None).unwrap();
    rig.app.ws_mut().background_on = true;
    rig.settle();
    let tabs = rig.app.ws_mut().tabs.len();

    let hold = Hold::new();
    let work = checks_for_tests();
    planora_app::versions_panel::open_version(rig.app.ws_mut(), 1);
    let seen = rig.settle();
    let text = tr!("background-opening", name = "Teil");
    assert!(has(&seen, &text), "{}", all(&seen));
    assert_eq!(rig.app.ws_mut().tabs.len(), tabs);
    // Abbrechen öffnet nichts.
    rig.press(Key::Escape);
    assert!(!has(&rig.settle(), &text));
    assert_eq!(rig.app.ws_mut().tabs.len(), tabs);

    planora_app::versions_panel::open_version(rig.app.ws_mut(), 1);
    hold.release();
    wait_tab(&mut rig, |r| r.tab().read_only);
    assert_eq!(rig.tab().based_on, Some(1));
    assert_eq!(rig.st().bodies.len(), 1);
    assert_eq!(rig.app.ws_mut().tabs.len(), tabs + 1);
    assert_eq!(checks_for_tests(), work, "nicht noch einmal im Fenster");
    // Aus einer alten Version einen Zweig beginnen geht denselben Weg; bearbeitbar wird sie nur,
    // wenn das Dokument sonst nirgends bearbeitet wird.
    let ws = rig.app.ws_mut();
    let view = ws.active;
    ws.background_on = false;
    ws.open_version(&path, 2).unwrap();
    ws.close_tab(view);
    let own = ws.tab_for_path(&path).unwrap();
    ws.close_tab(own);
    ws.background_on = true;
    let work = checks_for_tests();
    planora_app::versions_panel::branch_from(ws, 1);
    wait_tab(&mut rig, |r| r.tab().based_on == Some(1));
    assert!(!rig.tab().read_only);
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
}

#[test]
fn taking_over_a_lock_computes_in_the_background() {
    let (mut rig, path) = saved();
    let root = {
        let library = rig.app.ws_mut().library.as_ref().unwrap();
        library.root().path().to_path_buf()
    };
    let library = planora_project::library::Library::open(&root).unwrap();
    let mut other = planora_app::workspace::Workspace::new(Some(library), Default::default());
    open_node(&mut other, &path);
    assert!(other.tabs[0].path.is_some());

    let hold = Hold::new();
    let work = checks_for_tests();
    rig.app.ws_mut().prompt = Some(planora_app::workspace::Prompt::TakeOver {
        path: path.clone(),
        version: Some(1),
    });
    let title = tr!("prompt-locked-title");
    rig.click_text(&title, &tr!("prompt-take-over"));
    let seen = rig.settle();
    let text = tr!("background-opening", name = "Teil");
    assert!(has(&seen, &text), "{}", all(&seen));
    assert_eq!(rig.tab().path, None);
    hold.release();
    wait_tab(&mut rig, |r| r.tab().read_only);
    let ws = rig.app.ws_mut();
    assert_eq!(ws.tabs.iter().filter(|t| t.path.is_some()).count(), 2);
    assert!(ws.tab_for_path(&path).is_some());
    assert_eq!(
        checks_for_tests(),
        work,
        "das Hauptfenster schneidet nicht selbst"
    );
}

/// Handtest dev.10: Bei einem gesperrten Dokument kommt die Rückfrage gleich, nicht erst nach der
/// Rechnung; gerechnet wird einmal, nach „Sperre übernehmen“.
#[test]
fn a_locked_document_asks_before_computing() {
    use planora_app::workspace::Prompt;
    let (mut rig, path) = saved();
    let root = {
        let library = rig.app.ws_mut().library.as_ref().unwrap();
        library.root().path().to_path_buf()
    };
    let library = planora_project::library::Library::open(&root).unwrap();
    let mut other = planora_app::workspace::Workspace::new(Some(library), Default::default());
    open_node(&mut other, &path);
    let _hold = Hold::new();
    open_node(rig.app.ws_mut(), &path);
    let asked = matches!(
        &rig.app.ws_mut().prompt,
        Some(Prompt::TakeOver { path: p, version: None }) if *p == path
    );
    assert!(asked, "Rückfrage gleich");
    let seen = rig.settle();
    let text = tr!("background-opening", name = "Teil");
    assert!(!has(&seen, &text), "keine Rechnung: {}", all(&seen));
    // Die Frage selbst nimmt die Sperre nicht und lässt sie stehen.
    let dir = other.tabs[0].store.as_ref().unwrap().dir().to_path_buf();
    assert!(planora_project::fsutil::DocLock::is_locked(&dir));
}

/// Ein Dokument mit den Versionen 1 (ein Körper) und 2 (zwei Körper), offen und unverändert.
fn two_versions() -> (Rig, planora_project::library::NodePath) {
    let (mut rig, path) = saved();
    rig.app.ws_mut().background_on = false;
    open_node(rig.app.ws_mut(), &path);
    rig.st().create_box(DVec3::splat(3.0)).unwrap();
    rig.app.ws_mut().save_active("mehr", None).unwrap();
    rig.app.ws_mut().background_on = true;
    rig.settle();
    (rig, path)
}

#[test]
fn restoring_a_version_computes_in_the_background() {
    let (mut rig, _) = two_versions();
    let versions = |rig: &mut Rig| rig.tab().store.as_ref().unwrap().info().versions.len();
    let hold = Hold::new();
    let work = checks_for_tests();
    planora_app::versions_panel::restore(rig.app.ws_mut(), 1);
    let seen = rig.settle();
    let text = tr!("background-restoring", name = "Teil");
    assert!(has(&seen, &text), "{}", all(&seen));
    // Abbrechen legt keine Version an und lässt den Stand.
    rig.press(Key::Escape);
    assert!(!has(&rig.settle(), &text));
    assert_eq!((versions(&mut rig), rig.st().bodies.len()), (2, 2));
    assert_eq!(rig.tab().based_on, Some(2));

    planora_app::versions_panel::restore(rig.app.ws_mut(), 1);
    hold.release();
    wait_tab(&mut rig, |r| r.tab().based_on == Some(3));
    assert_eq!((versions(&mut rig), rig.st().bodies.len()), (3, 1));
    assert!(!rig.tab().is_dirty());
    assert_eq!(checks_for_tests(), work, "nicht noch einmal im Fenster");
}

#[test]
fn a_version_is_not_restored_over_new_changes() {
    let (mut rig, _) = two_versions();
    let hold = Hold::new();
    planora_app::versions_panel::restore(rig.app.ws_mut(), 1);
    rig.st().create_box(DVec3::splat(2.0)).unwrap();
    hold.release();
    wait_tab(&mut rig, |r| r.app.ws_mut().prompt.is_some());
    assert_eq!(rig.st().bodies.len(), 3);
    assert_eq!(rig.tab().based_on, Some(2));
}

/// Ein offenes Dokument, dem nach einem Absturz seine Autosicherung (zwei Körper) angeboten wird.
fn offered() -> Rig {
    let (mut rig, path) = saved();
    let ws = rig.app.ws_mut();
    ws.background_on = false;
    open_node(ws, &path);
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(3.0))
        .unwrap();
    let (based_on, snapshot) = {
        let t = ws.active_tab();
        (t.based_on, t.state.snapshot())
    };
    let store = ws.active_tab().store.as_ref().unwrap();
    store.write_autosave(based_on, &snapshot).unwrap();
    let kept = std::fs::read(store.dir().join(".autosave.json")).unwrap();
    let file = store.dir().join(".autosave.json");
    ws.close_tab(ws.active);
    std::fs::write(file, kept).unwrap();
    open_node(ws, &path);
    assert!(ws.active_tab().pending_autosave.is_some());
    assert_eq!(ws.active_tab().state.bodies.len(), 1);
    ws.background_on = true;
    rig.settle();
    rig
}

#[test]
fn recovering_after_a_crash_computes_in_the_background() {
    let mut rig = offered();
    let hold = Hold::new();
    let work = checks_for_tests();
    let title = tr!("prompt-autosave-title");
    let text = tr!("background-restoring", name = "Teil");
    rig.click_text(&tr!("prompt-autosave-title"), &tr!("prompt-restore"));
    let seen = rig.settle();
    assert!(has(&seen, &text) && !has(&seen, &title), "{}", all(&seen));
    // Abbrechen verwirft die Sicherung nicht: Das Angebot steht wieder da.
    rig.press(Key::Escape);
    let seen = rig.settle();
    assert!(has(&seen, &title) && !has(&seen, &text), "{}", all(&seen));
    assert_eq!(rig.st().bodies.len(), 1);

    // Schließen bricht die Übernahme ab und fragt wieder.
    rig.click_text(&tr!("prompt-autosave-title"), &tr!("prompt-restore"));
    let ws = rig.app.ws_mut();
    let i = ws.active;
    assert!(!ws.request_close(i));
    assert!(has(&rig.settle(), &title));

    rig.click_text(&tr!("prompt-autosave-title"), &tr!("prompt-restore"));
    hold.release();
    wait_tab(&mut rig, |r| r.tab().pending_autosave.is_none());
    assert_eq!(rig.st().bodies.len(), 2);
    assert!(rig.tab().is_dirty());
    assert!(rig.app.ws_mut().prompt.is_none());
    assert_eq!(checks_for_tests(), work, "nicht noch einmal im Fenster");
}

#[test]
fn recovering_does_not_overwrite_new_changes() {
    let mut rig = offered();
    let hold = Hold::new();
    rig.click_text(&tr!("prompt-autosave-title"), &tr!("prompt-restore"));
    rig.st().create_box(DVec3::splat(2.0)).unwrap();
    rig.st().create_box(DVec3::splat(1.0)).unwrap();
    hold.release();
    wait_tab(&mut rig, |r| r.app.ws_mut().prompt.is_some());
    assert_eq!(rig.st().bodies.len(), 3);
    assert!(rig.tab().pending_autosave.is_some());
}
