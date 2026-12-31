//! Messen (10a), Task 8: Messen in der offenen Skizze. Taste I öffnet „Messen“, ohne die Skizze
//! zu schließen; Klicks auf Punkte, Kurven und Profile der offenen Skizze werden zur Auswahl
//! (eigene Treffertests der Skizze, Spec §12.1; Kurven genau über `Sketch::curve_world`, §12.5).
//! Die Skizze bleibt offen, ihr Verlauf unverändert; Schließen kehrt ins Skizzenwerkzeug zurück.
//! Echte Klicks und Tasten bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::measure_dialog::{self, MeasureDialog, ValueId};
use planora_app::measure_target::{MeasureTarget, PointOrigin, SketchSource, SnapKind, SnapOn};
use planora_app::sketch_state::{Item, Tool};
use planora_app::state::{AppState, StandardPlane};
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_feature::SketchPlane;
use planora_kernel::Curve;
use planora_math::{DVec2, DVec3};
use planora_measure::Element;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_sketch::model::{CurveId, PointId};
use std::time::{Duration, Instant};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

fn key(k: Key) -> Vec<Event> {
    vec![Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Was die offene Skizze enthält.
struct Scene {
    line: CurveId,
    /// Anfang der Linie (0, 0).
    line_start: PointId,
    circle: CurveId,
    spline: CurveId,
    point: PointId,
}

/// Würfel 10 bei x 50..60, y 0..10, z −10..0 (Deckfläche in der Skizzenebene), dazu eine offene
/// Skizze auf XY mit Linie (0,0)–(30,40), Kreis r = 5 um (−20, 10), Spline durch (−10,−20),
/// (0,−25), (10,−20), Einzelpunkt (0,−35) und Rechteck 10 × 20 bei (−40..−30, −30..−10).
/// Kamera schräg von oben, die Szene links vom mittigen Fenster.
fn scene(ws: &mut Workspace) -> Scene {
    let tab = ws.active_tab_mut();
    let s = &mut tab.state;
    s.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let s = &mut tab.state;
    let lo = s.bodies[0].bounds.0;
    s.move_body(0, DVec3::new(50.0, 0.0, -10.0) - lo).unwrap();
    tab.observe_history(false);
    let s = &mut tab.state;
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    tab.observe_history(false);
    let s = &mut tab.state;
    s.open_sketch(id).unwrap();
    let scene = {
        let (_, sk) = s.session_sketch_mut().unwrap();
        let a = sk.add_point(0.0, 0.0).unwrap();
        let b = sk.add_point(30.0, 40.0).unwrap();
        let line = sk.add_line(a, b).unwrap();
        let c = sk.add_point(-20.0, 10.0).unwrap();
        let circle = sk.add_circle(c, 5.0).unwrap();
        let p: Vec<PointId> = [(-10.0, -20.0), (0.0, -25.0), (10.0, -20.0)]
            .into_iter()
            .map(|(x, y)| sk.add_point(x, y).unwrap())
            .collect();
        let spline = sk.add_spline(&p).unwrap();
        let point = sk.add_point(0.0, -35.0).unwrap();
        sk.add_rectangle(DVec2::new(-40.0, -30.0), DVec2::new(-30.0, -10.0))
            .unwrap();
        Scene {
            line,
            line_start: a,
            circle,
            spline,
            point,
        }
    };
    s.observe_sketch(false);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().target = glam::Vec3::new(119.0, -10.0, 0.0);
    s.camera_mut().distance = 218.0;
    s.camera_mut()
        .look_along(glam::Vec3::new(0.0, -0.5, 1.0).normalize(), glam::Vec3::Z);
    scene
}

fn screen(s: &AppState, p: DVec3) -> Pos2 {
    let v = s
        .camera()
        .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
        .expect("im Bild");
    pos2(v.x, v.y)
}

/// Stand der offenen Skizze: Stand der Skizze, Schritte ihres Verlaufs, Werkzeug.
fn sketch_stand(s: &AppState) -> (u64, usize, Tool) {
    (
        s.session_sketch().expect("Skizze offen").revision(),
        s.sketch_history().expect("Skizzenverlauf").undo_len(),
        s.sketch_session.as_ref().expect("Sitzung").tool,
    )
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
    scene: Scene,
}

impl Rig {
    fn new(prefix: &str) -> Rig {
        let mut ws = workspace(prefix);
        let scene = scene(&mut ws);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut r = Rig {
            ctx,
            ws,
            time: 0.0,
            scene,
        };
        r.frame(vec![]);
        commands::run_action(&mut r.ws, Action::Measure);
        assert!(r.ws.active_tab().measure_dialog.is_some(), "Fenster offen");
        assert!(r.state().sketch_session.is_some(), "Skizze bleibt offen");
        r
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn dialog(&self) -> &MeasureDialog {
        self.ws
            .active_tab()
            .measure_dialog
            .as_ref()
            .expect("Fenster offen")
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        let out = self.ctx.run_ui(raw, |ui| {
            measure_dialog::show_in_ws(ui.ctx(), ws);
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
        });
        out.drop_without_applying_deltas();
    }

    fn click(&mut self, at: Pos2) {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.frame(vec![]);
    }

    /// Klick nahe `p` an einer Stelle, an der der Zeiger `want` trifft.
    fn click_where(&mut self, p: DVec3, want: impl Fn(&MeasureTarget) -> bool) {
        let c = screen(&self.ws.active_tab().state, p);
        assert!(
            SCREEN.contains(c) && c.x < 700.0,
            "{p} bei {c:?} nicht neben dem Fenster"
        );
        for r in 0..=6 {
            for dy in -r..=r {
                for dx in -r..=r {
                    let at = c + vec2(dx as f32, dy as f32);
                    self.frame(vec![Event::PointerMoved(at)]);
                    let hover = self.state().measure_pick.and_then(|m| m.hover);
                    if hover.as_ref().is_some_and(&want) {
                        self.click(at);
                        return;
                    }
                }
            }
        }
        let hover = self.state().measure_pick.and_then(|m| m.hover);
        panic!("nichts Passendes nahe {c:?}, zuletzt {hover:?}");
    }

    /// Bilder, bis die Rechnung fertig ist.
    fn settle(&mut self) {
        let start = Instant::now();
        loop {
            self.frame(vec![]);
            if !self.dialog().busy() {
                self.frame(vec![]);
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "rechnet zu lange"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn sel(&self) -> [Option<MeasureTarget>; 2] {
        self.dialog().sel
    }

    /// Wert `id` der Auswahl `block` (0, 1) oder des Paars (2).
    fn value(&self, block: usize, id: ValueId) -> f64 {
        let r = self.dialog().result.as_ref().expect("Ergebnis");
        let list = if block == 2 { &r.pair } else { &r.sel[block] };
        list.iter()
            .find(|v| v.id == id)
            .unwrap_or_else(|| panic!("{id:?} fehlt in {list:?}"))
            .mm
    }

    fn restart(&mut self) {
        self.ws
            .active_tab_mut()
            .measure_dialog
            .as_mut()
            .expect("Fenster offen")
            .restart_selection();
        self.frame(vec![]);
    }
}

fn is_curve(c: CurveId) -> impl Fn(&MeasureTarget) -> bool {
    move |t| {
        *t == MeasureTarget::SketchCurve {
            sketch: SketchSource::Open,
            curve: c,
        }
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn open_sketch_line_circle_face_spline_and_profile_measure_exactly() {
    let mut r = Rig::new("planora-messen-skizze");
    let before = sketch_stand(r.state());
    let edits = r.state().document.edit_count();
    let undo = r.ws.active_tab().history().undo_len();
    let (line, circle, spline, point) =
        (r.scene.line, r.scene.circle, r.scene.spline, r.scene.point);

    // Linie: Länge 50.
    r.click_where(DVec3::new(6.0, 8.0, 0.0), is_curve(line));
    r.settle();
    assert!(close(r.value(0, ValueId::Length), 50.0), "Länge der Linie");

    // Linie gegen die Deckfläche des Würfels (z = 0, x 50..60, y 0..10): kürzester Abstand 34
    // (von (50, 10) senkrecht auf die Linie).
    r.click_where(DVec3::new(55.0, 5.0, 0.0), |t| {
        matches!(t, MeasureTarget::Face(_))
    });
    r.settle();
    assert!(matches!(r.sel()[1], Some(MeasureTarget::Face(_))));
    assert!(
        close(r.value(2, ValueId::Distance), 34.0),
        "Abstand Linie–Fläche"
    );

    // Kreis: Länge, Radius, Durchmesser.
    r.restart();
    r.click_where(DVec3::new(-15.0, 10.0, 0.0), is_curve(circle));
    r.settle();
    assert!(close(
        r.value(0, ValueId::Length),
        std::f64::consts::TAU * 5.0
    ));
    assert!(close(r.value(0, ValueId::Radius), 5.0));
    assert!(close(r.value(0, ValueId::Diameter), 10.0));

    // Spline gegen Einzelpunkt: dasselbe Ergebnis wie über `curve_world` als NURBS.
    r.restart();
    let (exact, t0, t1) = r
        .state()
        .session_sketch()
        .unwrap()
        .curve_world(spline)
        .expect("Spline in der Welt");
    assert!(matches!(exact, Curve::Nurbs(_)), "Spline als NURBS");
    let on = exact.point(0.5 * (t0 + t1));
    r.click_where(on, is_curve(spline));
    let Some(Element::Curve { curve, .. }) = r.dialog().element(0).cloned() else {
        panic!("Spline nicht als Kurve gewählt");
    };
    assert!(matches!(curve, Curve::Nurbs(_)));
    let at = {
        let sk = r.state().session_sketch().unwrap();
        let p = sk.point_xyz(point).unwrap();
        sk.frame().point(p.x, p.y, p.z)
    };
    r.click_where(
        at,
        |t| matches!(t, MeasureTarget::Point { at: q, .. } if q.distance(at) < 1e-9),
    );
    r.settle();
    let want = measure_dialog::compute(
        &[
            Some(Element::Curve {
                curve: exact,
                t0,
                t1,
            }),
            Some(Element::Point(at)),
        ],
        &|| false,
    )
    .expect("Rechnung");
    let want = want
        .pair
        .iter()
        .find(|v| v.id == ValueId::Distance)
        .unwrap()
        .mm;
    let got = r.value(2, ValueId::Distance);
    assert!((got - want).abs() <= 1e-9, "{got} gegen {want}");
    // Plausibel: der Spline läuft unten bei y ≈ −25, der Punkt liegt bei y = −35.
    assert!((9.0..=10.5).contains(&got), "{got}");

    // Geschlossenes Rechteckprofil 10 × 20: Fläche 200, Randlänge 60.
    r.restart();
    r.click_where(DVec3::new(-35.0, -20.0, 0.0), |t| {
        matches!(
            t,
            MeasureTarget::SketchProfile {
                sketch: SketchSource::Open,
                ..
            }
        )
    });
    r.settle();
    assert!(close(r.value(0, ValueId::Area), 200.0), "Fläche");
    assert!(close(r.value(0, ValueId::LoopLength), 60.0), "Randlänge");

    // Die Skizze bleibt offen und unverändert; kein Schritt im Dokument.
    assert_eq!(sketch_stand(r.state()), before, "Skizze unverändert");
    assert_eq!(r.state().document.edit_count(), edits);
    assert_eq!(r.ws.active_tab().history().undo_len(), undo);
    assert!(
        r.state()
            .sketch_session
            .as_ref()
            .unwrap()
            .selection
            .is_empty(),
        "Klicks wählen nichts in der Skizze"
    );
}

/// Eine Änderung der offenen Skizze (neuer Stand) prüft die Auswahl neu: Eine gelöschte Kurve
/// verschwindet aus der Auswahl, die Rechnung startet neu.
#[test]
fn editing_the_open_sketch_revalidates_the_selection() {
    let mut r = Rig::new("planora-messen-skizze-stand");
    let (line, circle) = (r.scene.line, r.scene.circle);
    r.click_where(DVec3::new(6.0, 8.0, 0.0), is_curve(line));
    r.click_where(DVec3::new(-15.0, 10.0, 0.0), is_curve(circle));
    r.settle();
    let generation = r.dialog().generation();
    {
        let (_, sk) = r.state().session_sketch_mut().unwrap();
        sk.remove_curve(circle).unwrap();
    }
    r.state().observe_sketch(false);
    r.settle();
    assert_eq!(r.sel()[1], None, "gelöschter Kreis nicht mehr gewählt");
    assert!(r.sel()[0].is_some(), "Linie bleibt");
    assert!(r.dialog().generation() > generation, "neu gerechnet");
    assert!(close(r.value(0, ValueId::Length), 50.0));
}

/// Eine Änderung der offenen Skizze, die keine Auswahl betrifft, startet keine neue Rechnung;
/// die Werte bleiben stehen.
#[test]
fn unrelated_sketch_edit_starts_no_job() {
    let mut r = Rig::new("planora-messen-skizze-fremd");
    let (line, circle) = (r.scene.line, r.scene.circle);
    r.click_where(DVec3::new(6.0, 8.0, 0.0), is_curve(line));
    r.click_where(DVec3::new(-15.0, 10.0, 0.0), is_curve(circle));
    r.settle();
    let generation = r.dialog().generation();
    let distance = r.value(2, ValueId::Distance);
    {
        let (_, sk) = r.state().session_sketch_mut().unwrap();
        sk.add_point(70.0, 70.0).unwrap();
    }
    r.state().observe_sketch(false);
    r.frame(vec![]);
    assert!(!r.dialog().busy(), "keine Rechnung gestartet");
    r.settle();
    assert_eq!(r.dialog().generation(), generation, "kein neuer Auftrag");
    assert!(r.sel().iter().all(Option::is_some));
    assert_eq!(r.value(2, ValueId::Distance), distance);
    assert!(close(r.value(0, ValueId::Length), 50.0));
}

/// P1-19: Der Stand der offenen Skizze zählt nur, wenn ein gewähltes Element zu ihr gehört. Ist
/// eine Körperfläche gewählt, startet das Verschieben einer Skizzenlinie nichts; ist die Linie
/// gewählt, genau einen neuen Auftrag.
#[test]
fn sketch_edit_restarts_only_measurements_of_the_sketch() {
    let mut r = Rig::new("planora-messen-skizze-nur");
    let (line, start) = (r.scene.line, r.scene.line_start);
    // Deckfläche des Würfels (x 50..60, y 0..10, z = 0).
    r.click_where(DVec3::new(55.0, 5.0, 0.0), |t| {
        matches!(t, MeasureTarget::Face(_))
    });
    r.settle();
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Face(_))),
        "{:?}",
        r.sel()
    );
    let generation = r.dialog().generation();
    let mut x = 0.0;
    let mut move_line = |r: &mut Rig| {
        x += 1.0;
        {
            let (_, sk) = r.state().session_sketch_mut().unwrap();
            sk.set_point_xy(start, x, 0.0).unwrap();
        }
        r.state().observe_sketch(false);
    };
    move_line(&mut r);
    r.frame(vec![]);
    assert!(!r.dialog().busy(), "keine Rechnung gestartet");
    r.settle();
    assert_eq!(r.dialog().generation(), generation, "kein neuer Auftrag");
    // Jetzt die Linie als Auswahl 2: Verschieben rechnet genau einmal neu.
    r.click_where(DVec3::new(18.0, 24.0, 0.0), is_curve(line));
    r.settle();
    let generation = r.dialog().generation();
    move_line(&mut r);
    r.settle();
    assert_eq!(
        r.dialog().generation(),
        generation + 1,
        "genau ein neuer Auftrag"
    );
    r.frame(vec![]);
    r.settle();
    assert_eq!(r.dialog().generation(), generation + 1);
}

/// Korrektur 1: Ein Fangpunkt (Mitte) auf einer Linie der offenen Skizze gehört zur Skizze.
/// Wird die Linie verschoben, folgen Punkt und Wert (genau ein neuer Auftrag).
#[test]
fn snap_point_on_open_sketch_line_follows_the_line() {
    let mut r = Rig::new("planora-messen-skizze-fang");
    let (line, start) = (r.scene.line, r.scene.line_start);
    let mid = MeasureTarget::Point {
        at: DVec3::new(15.0, 20.0, 0.0),
        snap: Some(SnapKind::Mid),
        origin: Some(PointOrigin::Snap {
            on: SnapOn::SketchCurve {
                sketch: SketchSource::Open,
                curve: line,
            },
            kind: SnapKind::Mid,
            nth: 0,
        }),
    };
    {
        let tab = r.ws.active_tab_mut();
        tab.measure_dialog.as_mut().unwrap().choose(&tab.state, mid);
    }
    r.settle();
    assert!(close(r.value(0, ValueId::X), 15.0));
    let generation = r.dialog().generation();
    {
        let (_, sk) = r.state().session_sketch_mut().unwrap();
        sk.set_point_xy(start, 10.0, 0.0).unwrap();
    }
    r.state().observe_sketch(false);
    r.settle();
    let Some(MeasureTarget::Point { at, .. }) = r.sel()[0] else {
        panic!("Fangpunkt nicht mehr gewählt: {:?}", r.sel());
    };
    assert!(at.distance(DVec3::new(20.0, 20.0, 0.0)) < 1e-9, "{at}");
    assert!(close(r.value(0, ValueId::X), 20.0), "Wert folgt");
    assert_eq!(
        r.dialog().generation(),
        generation + 1,
        "genau ein neuer Auftrag"
    );
}

/// Ein gewählter Skizzenpunkt folgt, wenn er in der offenen Skizze verschoben wird (Spec §12.8).
#[test]
fn moving_a_chosen_sketch_point_updates_its_value() {
    let mut r = Rig::new("planora-messen-skizze-punkt");
    let point = r.scene.point;
    let at = DVec3::new(0.0, -35.0, 0.0);
    r.click_where(
        at,
        |t| matches!(t, MeasureTarget::Point { at: q, .. } if q.distance(at) < 1e-9),
    );
    r.settle();
    assert!(close(r.value(0, ValueId::X), 0.0));
    {
        let (_, sk) = r.state().session_sketch_mut().unwrap();
        sk.set_point_xy(point, 3.0, -35.0).unwrap();
    }
    r.state().observe_sketch(false);
    r.settle();
    let Some(MeasureTarget::Point { at: moved, .. }) = r.sel()[0] else {
        panic!("Punkt nicht mehr gewählt: {:?}", r.sel());
    };
    assert!(
        moved.distance(DVec3::new(3.0, -35.0, 0.0)) < 1e-9,
        "{moved}"
    );
    assert!(close(r.value(0, ValueId::X), 3.0), "Wert folgt");
}

// ---------------------------------------------------------------------------------------------
// Die ganze App: Taste I in der Skizze, Esc schließt nur „Messen“
// ---------------------------------------------------------------------------------------------

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn state(&self) -> &AppState {
        &self.app.ws().active_tab().state
    }

    fn open(&self) -> bool {
        self.app.ws().active_tab().measure_dialog.is_some()
    }

    fn click(&mut self, at: Pos2) {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle(2);
    }
}

#[test]
fn key_i_in_the_sketch_keeps_it_open_and_closing_returns_to_the_tool() {
    let mut ws = workspace("planora-messen-skizze-taste");
    let sc = scene(&mut ws);
    {
        let (se, sk) = ws.active_tab_mut().state.session_sketch_mut().unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut a = App {
        ctx,
        app: PlanoraApp::for_tests(ws),
        time: 0.0,
    };
    a.settle(3);
    let before = sketch_stand(a.state());
    let undo = a.app.ws().active_tab().history().undo_len();
    a.frame(key(Key::I));
    a.settle(3);
    assert!(a.open(), "Taste I öffnet „Messen“");
    assert!(a.state().sketch_session.is_some(), "Skizze bleibt offen");
    assert!(a.state().measure_pick.is_some());
    // Ein Klick auf die Linie wählt sie zum Messen, nicht in der Skizze.
    let on_line = screen(a.state(), DVec3::new(18.0, 24.0, 0.0));
    a.click(on_line);
    let sel = a.app.ws().active_tab().measure_dialog.as_ref().unwrap().sel;
    assert_eq!(
        sel[0],
        Some(MeasureTarget::SketchCurve {
            sketch: SketchSource::Open,
            curve: sc.line,
        })
    );
    assert!(
        a.state()
            .sketch_session
            .as_ref()
            .unwrap()
            .selection
            .is_empty()
    );
    // Esc schließt nur „Messen“.
    a.frame(key(Key::Escape));
    a.settle(3);
    assert!(!a.open(), "Esc schließt „Messen“");
    assert!(a.state().measure_pick.is_none());
    assert!(a.state().sketch_session.is_some(), "Skizze weiter offen");
    assert_eq!(
        sketch_stand(a.state()),
        before,
        "Skizze und Verlauf unverändert"
    );
    assert_eq!(a.app.ws().active_tab().history().undo_len(), undo);
    // Zurück im Skizzenwerkzeug: Der Klick auf die Linie wählt sie in der Skizze.
    a.click(on_line);
    assert_eq!(
        a.state().sketch_session.as_ref().unwrap().selection,
        vec![Item::Curve(sc.line)],
        "Auswahlwerkzeug wählt wieder"
    );
}

/// Ein anderes Werkzeug der Skizze (Taste L) beendet „Messen“ wie in Fusion; die Skizze bleibt.
#[test]
fn a_sketch_tool_key_ends_measure() {
    let mut ws = workspace("planora-messen-skizze-werkzeug");
    scene(&mut ws);
    {
        let (se, sk) = ws.active_tab_mut().state.session_sketch_mut().unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut a = App {
        ctx,
        app: PlanoraApp::for_tests(ws),
        time: 0.0,
    };
    a.settle(3);
    a.frame(key(Key::I));
    a.settle(3);
    assert!(a.open());
    a.frame(key(Key::L));
    a.settle(3);
    assert!(!a.open(), "Linie beendet „Messen“");
    assert!(a.state().measure_pick.is_none());
    assert_eq!(a.state().sketch_session.as_ref().unwrap().tool, Tool::Line);
}

/// Skizze fertig stellen, während „Messen“ offen ist und eine Kurve der offenen Skizze gewählt ist: Die
/// Auswahl der offenen Skizze fällt weg (nie eine ungültige Auswahl oder ein alter Wert), die
/// Fläche bleibt; danach ist dieselbe Linie als Kurve der fertigen Skizze wählbar.
#[test]
fn finishing_the_sketch_with_measure_open_keeps_a_valid_selection() {
    let mut r = Rig::new("planora-messen-skizze-beenden");
    let line = r.scene.line;
    r.click_where(DVec3::new(6.0, 8.0, 0.0), is_curve(line));
    r.click_where(DVec3::new(55.0, 5.0, 0.0), |t| {
        matches!(t, MeasureTarget::Face(_))
    });
    r.settle();
    assert!(close(r.value(2, ValueId::Distance), 34.0));
    r.state().close_sketch();
    assert!(r.state().sketch_session.is_none(), "Skizze beendet");
    r.frame(vec![]);
    r.settle();
    let sel = r.sel();
    assert_eq!(sel[0], None, "Kurve der offenen Skizze fällt weg: {sel:?}");
    assert!(matches!(sel[1], Some(MeasureTarget::Face(_))), "{sel:?}");
    for t in sel.iter().flatten() {
        assert!(
            planora_app::measure_target::to_element(r.state(), t).is_some(),
            "ungültige Auswahl {t:?}"
        );
    }
    let result = r.dialog().result.as_ref().expect("Ergebnis");
    assert!(
        result.sel[0].is_empty(),
        "kein alter Wert: {:?}",
        result.sel[0]
    );
    assert!(result.pair.is_empty(), "kein Paarwert ohne Auswahl 1");
    assert_eq!(r.dialog().active, 0, "Feld 1 nimmt den nächsten Klick");
    // Dieselbe Linie jetzt aus der fertigen Skizze (Beenden stellt die vorige Kamera her:
    // wieder wie in `scene` ausrichten).
    let st = r.state();
    st.camera_mut().target = glam::Vec3::new(119.0, -10.0, 0.0);
    st.camera_mut().distance = 218.0;
    st.camera_mut()
        .look_along(glam::Vec3::new(0.0, -0.5, 1.0).normalize(), glam::Vec3::Z);
    st.fit_pending = false;
    r.click_where(DVec3::new(6.0, 8.0, 0.0), |t| {
        matches!(
            t,
            MeasureTarget::SketchCurve {
                sketch: SketchSource::Finished(_),
                ..
            }
        )
    });
    r.settle();
    assert!(close(r.value(0, ValueId::Length), 50.0));
    assert!(close(r.value(2, ValueId::Distance), 34.0));
}

/// Skizze auf einer um 30° um die x-Achse geneigten Ebene: Klick auf die Linie wählt sie, Länge
/// und Endpunkte stimmen in der Welt, der Abstand zu einem Punkt über der Ebene ist das Lot.
#[test]
fn measure_on_a_sketch_on_a_slanted_plane() {
    use planora_app::measure_target::{MeasureFilter, Mods, measure_pick, to_element};
    use planora_feature::planes::{AxisRef, PlaneDef, StdAxis};
    let mut s = AppState::new();
    let plane = s
        .add_plane(PlaneDef::Angle {
            axis: AxisRef::Standard(StdAxis::X),
            angle: 30.0,
        })
        .unwrap();
    let sketch = s.add_sketch(SketchPlane::OnPlane(plane)).unwrap();
    s.open_sketch(sketch).unwrap();
    let curve = {
        let (_, sk) = s.session_sketch_mut().unwrap();
        let a = sk.add_point(0.0, 0.0).unwrap();
        let b = sk.add_point(30.0, 40.0).unwrap();
        sk.add_line(a, b).unwrap()
    };
    s.close_sketch();
    let frame = s.document.plane_frame(plane).expect("Ebene");
    assert!(
        (frame.z.angle_between(DVec3::Z) - 30f64.to_radians()).abs() < 1e-9,
        "geneigt: {:?}",
        frame.z
    );
    let world = |x: f64, y: f64| frame.origin + frame.x * x + frame.y * y;
    let (start, end) = (world(0.0, 0.0), world(30.0, 40.0));
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    let mid = (start + end) * 0.5;
    s.camera_mut().target = glam::Vec3::new(mid.x as f32, mid.y as f32, mid.z as f32);
    s.camera_mut().distance = 150.0;
    let n = frame.z;
    s.camera_mut().look_along(
        -glam::Vec3::new(n.x as f32, n.y as f32, n.z as f32),
        glam::Vec3::Z,
    );
    let on = screen(&s, world(12.0, 16.0));
    let want = MeasureTarget::SketchCurve {
        sketch: SketchSource::Finished(sketch),
        curve,
    };
    let hit = (-4..=4)
        .flat_map(|dy| (-4..=4).map(move |dx| vec2(dx as f32, dy as f32)))
        .find_map(|d| {
            let p = on + d;
            measure_pick(
                &s,
                glam::Vec2::new(p.x, p.y),
                VIEW,
                MeasureFilter::FaceEdgeVertex,
                false,
                Mods::default(),
            )
            .filter(|t| *t == want)
        });
    assert_eq!(hit, Some(want), "Linie auf der geneigten Ebene getroffen");
    let el = to_element(&s, &want).expect("Element");
    let Element::Curve { curve: c, t0, t1 } = &el else {
        panic!("Kurve erwartet: {el:?}");
    };
    let (p0, p1) = (c.point(*t0), c.point(*t1));
    let ends_ok = (p0.distance(start) < 1e-9 && p1.distance(end) < 1e-9)
        || (p0.distance(end) < 1e-9 && p1.distance(start) < 1e-9);
    assert!(ends_ok, "Endpunkte {p0} {p1} statt {start} {end}");
    let values = measure_dialog::single_values(&el);
    let length = values.iter().find(|v| v.id == ValueId::Length).unwrap().mm;
    assert!(close(length, 50.0), "{length}");
    // Punkt 7 über der Linienmitte (senkrecht zur geneigten Ebene): Abstand 7.
    let above = Element::Point(mid + frame.z * 7.0);
    let r = measure_dialog::compute(&[Some(el), Some(above)], &|| false).unwrap();
    let d = r
        .pair
        .iter()
        .find(|v| v.id == ValueId::Distance)
        .unwrap()
        .mm;
    assert!(close(d, 7.0), "{d}");
}
