//! Befehle rechnen im Hintergrund (T-B7): „OK“, Zeitleiste, Rückgängig und Öffnen lassen das
//! Hauptfenster frei, sind abbrechbar und bleiben ein Rückgängig-Schritt. Festgehalten wird die
//! Rechnung mit [`hold_for_tests`], also unabhängig davon, wie schnell der Rechner ist.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::background::{self, hold_for_tests};
use planora_app::keymap::Action;
use planora_app::project_actions::open_node;
use planora_feature::{BodyRef, FeatureKind};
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
