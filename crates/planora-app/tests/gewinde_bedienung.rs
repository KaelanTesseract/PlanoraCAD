//! Bedienung an modellierten Gewinden (dev.10, Handtest-Nachprüfung): Kein Fenster darf je Bild
//! teuer rechnen.

mod common;

use common::window_rig::*;
use egui::{Event, Key};
use planora_app::background::{self, hold_for_tests};
use planora_app::create_dialog::CreateDialog;
use planora_app::hole_dialog::{HoleExtentKind, HoleTapKind};
use planora_app::keymap::Action;
use planora_app::revolve_dialog::AxisChoice;
use planora_app::state::AppState;
use planora_feature::planes::{AxisRef, PlaneBase, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Surface;
use planora_kernel::boolean::checks_for_tests;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_render::{OrbitCamera, Pick};
use planora_sketch::model::Sketch;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Bolzen mit modelliertem Regelgewinde über die ganze Länge.
fn threaded_bolt(s: &mut AppState, diameter: f64, designation: &str, height: f64) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height,
        origin: DVec3::ZERO,
    };
    let id = s.document.add_feature("Bolzen", kind).unwrap();
    let body = BodyRef {
        feature: id,
        index: 0,
    };
    let solid = s.document.body(body).unwrap();
    let round = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
    let (wall, _) = solid.faces.iter().find(|(_, f)| round(f)).unwrap();
    let faces = vec![FaceRef::from_face(solid, wall, &Tolerance::default()).unwrap()];
    let library = ThreadLibrary::default();
    let iso = ThreadStandard::IsoMetric;
    let thread = ThreadSpec::from_library(&library, iso, designation, "6g", false, true).unwrap();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread,
        internal: false,
        part: None,
        modeled: true,
    }));
    let id = s.document.add_feature("Gewinde", kind).unwrap();
    assert_eq!(s.document.feature(id).unwrap().status, FeatureStatus::Ok);
    s.refresh();
    BodyRef {
        feature: id,
        index: 0,
    }
}

/// Bolzen M3x30 (486 Flächen) neben einem Quader, schräg von oben gesehen, wie im Programm mit
/// Rechnen im Hintergrund.
fn m3_rig() -> Rig {
    let mut rig = Rig::new(ws());
    threaded_bolt(rig.st(), 3.0, "M3x0.5", 30.0);
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::new(20.0, 0.0, 0.0),
    };
    rig.st().document.add_feature("Quader", kind).unwrap();
    rig.st().refresh();
    rig.app.ws_mut().background_on = true;
    rig.settle();
    let look = OrbitCamera::from_yaw_pitch(glam::Vec3::new(2.0, 0.0, 27.0), 30.0, -0.9, 0.9);
    *rig.st().camera_mut() = look;
    rig.settle();
    rig
}

fn at(s: &AppState, p: DVec3) -> egui::Pos2 {
    let r = s.panes().active().rect;
    let size = glam::Vec2::new(r.width(), r.height());
    let c = s.camera().project(p.as_vec3(), size).expect("im Bild");
    r.min + egui::vec2(c.x, c.y)
}

/// Zeichnet ein Bild und merkt sich das langsamste.
fn timed(rig: &mut Rig, worst: &mut Duration, events: Vec<Event>) {
    let t = Instant::now();
    rig.frame(events);
    *worst = (*worst).max(t.elapsed());
}

/// Zeigt auf `p`, klickt und zeichnet noch einige Bilder; das langsamste Bild je Abschnitt.
fn point_and_click(rig: &mut Rig, p: egui::Pos2) -> [Duration; 3] {
    let [mut hover, mut click, mut after] = [Duration::ZERO; 3];
    rig.time += 1.0;
    for _ in 0..4 {
        timed(rig, &mut hover, vec![Event::PointerMoved(p)]);
    }
    timed(rig, &mut click, vec![button(p, true)]);
    timed(rig, &mut click, vec![button(p, false)]);
    for _ in 0..4 {
        timed(rig, &mut after, vec![]);
    }
    [hover, click, after]
}

/// Hält die Rechnungen dieses Threads fest, bis `store(false)` oder zum Ende.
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

fn steps(rig: &mut Rig) -> usize {
    rig.st().document.features().len()
}

/// Zeichnet, bis kein Befehl und kein Fenster mehr rechnet.
fn until_closed(rig: &mut Rig) {
    let start = Instant::now();
    while rig.tab().dialog.is_some() {
        assert!(start.elapsed() < Duration::from_secs(120), "endet nicht");
        std::thread::sleep(Duration::from_millis(5));
        rig.frame(vec![]);
    }
}

/// Zeigen und Klicken auf die Mitte der Stirnfläche vernetzt nicht mehr den ganzen Bolzen (vorher
/// mehrere Sekunden je Bild). Die Grenze ist weit, damit sie auf jedem Rechner gilt.
#[test]
fn align_at_the_end_face_of_a_thread_stays_quick() {
    let mut rig = m3_rig();
    run_action(&mut rig, Action::Align);
    let p = at(rig.st(), DVec3::new(0.05, 0.0, 30.0));
    let worst = point_and_click(&mut rig, p);
    for t in worst {
        assert!(t < Duration::from_millis(1500), "{worst:?}");
    }
}

/// Genau von oben liegen die Gangkanten unter der Stirnkante, ihre gezeichneten Züge weichen um
/// Bruchteile eines Pixels ab: Der Klick nahe dem Rand nimmt trotzdem eine Kante der Stirnfläche.
#[test]
fn from_above_the_end_edge_wins_over_the_turns_below() {
    let mut rig = Rig::new(ws());
    threaded_bolt(rig.st(), 10.0, "M10x1.5", 20.0);
    rig.settle();
    let up = std::f32::consts::FRAC_PI_2;
    for distance in [15.0, 30.0, 60.0] {
        let target = glam::Vec3::new(0.0, 0.0, 20.0);
        *rig.st().camera_mut() = OrbitCamera::from_yaw_pitch(target, distance, 0.0, up);
        rig.settle();
        let s = rig.st();
        let r = s.panes().active().rect;
        let size = glam::Vec2::new(r.width(), r.height());
        let solid = &s.bodies[0].solid;
        let on_top = |id| {
            let e = solid.edges.get(id).unwrap();
            [0.1, 0.5, 0.9].iter().all(|t| {
                let p = e.curve.point(e.t0 + (e.t1 - e.t0) * t);
                (p.z - 20.0).abs() < 1e-6
            })
        };
        let lines = &s.bodies[0].mesh.edge_lines;
        let height_at = |id, p: glam::Vec3| {
            let e = solid.edges.get(id).unwrap();
            let on = (0..=500).map(|i| e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 500.0));
            let far = |q: &DVec3| q.truncate().distance(p.truncate().as_dvec2());
            on.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap().z
        };
        let (mut wrong, mut seen) = (Vec::new(), 0);
        for line in lines.iter().filter(|l| on_top(l.edge)) {
            for ab in line.points.windows(2) {
                let mid = ab[0].midpoint(ab[1]).as_vec3();
                let c = s.camera().project(mid, size).unwrap();
                let middle = s.camera().project(target, size).unwrap();
                for off in [-1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5] {
                    let at = c + (c - middle).normalize() * off;
                    seen += 1;
                    match s.pick(at, size) {
                        // Am Auslauf fällt eine Gangkante flach von der Stirnfläche ab.
                        Some(Pick::Edge(hit)) if height_at(hit.edge, mid) > 19.9 => {}
                        hit => wrong.push((off, mid, hit)),
                    }
                }
            }
        }
        assert!(seen > 100, "{seen}");
        assert!(wrong.is_empty(), "Abstand {distance}: {wrong:?}");
    }
}

/// „Erzeugen“, bevor die Vorschau fertig ist: Das Fenster rechnet im Hintergrund, lässt sich
/// abbrechen und behauptet nicht, das Werkzeug berühre keinen Körper.
#[test]
fn a_hole_across_a_thread_computes_in_the_background() {
    let mut rig = cross_hole(5.0, 9.0);
    let before = steps(&mut rig);
    let hold = Hold::new();
    let seen = rig.frame(vec![]);
    assert!(rig.st().extrude_preview.as_ref().is_some_and(|p| p.busy()));
    let none = tr!("extrude-no-body-touched");
    assert!(!has(&seen, &none), "{}", all(&seen));
    let work = checks_for_tests();
    rig.press(Key::Enter);
    assert!(background::running(rig.st()));
    assert!(rig.tab().dialog.is_some());
    rig.press(Key::Escape);
    while background::running(rig.st()) {
        std::thread::sleep(Duration::from_millis(2));
        rig.frame(vec![]);
    }
    assert!(rig.tab().dialog.is_some(), "das Fenster bleibt offen");
    assert_eq!(steps(&mut rig), before);

    hold.release();
    rig.press(Key::Enter);
    until_closed(&mut rig);
    assert_eq!(steps(&mut rig), before + 1);
    assert_eq!(checks_for_tests(), work, "das Hauptfenster rechnet nicht");
    let made = rig.st().document.features().last().unwrap();
    assert_eq!(made.status, FeatureStatus::Ok);
}

/// Gewindebohrung quer durch den Bolzen, „Erzeugen“ vor der Vorschau: Am Ende rechnet das
/// Hauptfenster nichts nach, weder beim Übernehmen (Gewindelinien) noch bei einer Ablehnung.
#[test]
fn nothing_is_computed_twice_after_a_tapped_hole() {
    for modeled in [false, true] {
        let mut rig = cross_hole(5.0, 9.0);
        tapped(&mut rig, modeled);
        let before = steps(&mut rig);
        let (work, lines) = (checks_for_tests(), rig.st().thread_cache.computations());
        rig.press(Key::Enter);
        while background::running(rig.st()) {
            std::thread::sleep(Duration::from_millis(5));
            rig.frame(vec![]);
        }
        rig.settle();
        assert_eq!(checks_for_tests(), work, "modelliert {modeled}");
        let now = rig.st().thread_cache.computations();
        assert_eq!(now, lines, "Gewindelinien, modelliert {modeled}");
        // Die modellierten Gänge passen nicht an die Gänge des Bolzens: Meldung, Fenster bleibt.
        assert_eq!(rig.tab().dialog.is_some(), modeled);
        assert_eq!(rig.st().message.is_some(), modeled);
        assert_eq!(steps(&mut rig), before + usize::from(!modeled));
        if !modeled {
            let st = rig.st();
            assert!(!st.thread_cache.get(&st.document).is_empty());
        }
    }
}

/// Stellt das offene Fenster „Bohrung“ auf M6 durch alles.
fn tapped(rig: &mut Rig, modeled: bool) {
    let hold = Hold::new();
    let tab = rig.tab();
    let Some(CreateDialog::Hole(form)) = tab.dialog.as_mut() else {
        panic!("kein Fenster „Bohrung“");
    };
    form.set_extent(HoleExtentKind::All);
    form.set_tap(&tab.state, HoleTapKind::Tapped);
    if modeled {
        rig.click_text(&tr!("hole-title"), &tr!("hole-modeled"));
    }
    hold.release();
}

/// „OK“, solange noch gesucht wird, welche Körper das Werkzeug berührt: „Wird berechnet …“ mit
/// „Abbrechen“ steht sofort da; Esc nimmt nur das „OK“ zurück.
#[test]
fn a_waiting_ok_says_so_and_can_be_taken_back() {
    for revolve in [false, true] {
        let (mut rig, sketch) = circle_beside_box(if revolve { 5.0 } else { 0.0 });
        let before = steps(&mut rig);
        let hold = Hold::new();
        let st = rig.st();
        let dialog = match revolve {
            false => CreateDialog::extrude_whole_sketch(st, sketch),
            true => CreateDialog::revolve_whole_sketch(st, sketch),
        };
        rig.tab().dialog = Some(dialog);
        if let Some(CreateDialog::Revolve(form)) = rig.tab().dialog.as_mut() {
            form.set_axis(origin_axis(StdAxis::X));
        }
        rig.settle();
        let cancels = |seen: &[Seen]| {
            let cancel = tr!("common-cancel");
            seen.iter().filter(|s| s.text == cancel).count()
        };
        let seen = rig.settle();
        let usual = cancels(&seen);
        rig.frame(vec![key(Key::Enter, NONE)]);
        assert!(!background::running(rig.st()), "wartet erst auf die Körper");
        assert!(
            rig.repaint <= Duration::from_millis(50),
            "{:?}",
            rig.repaint
        );
        // Das erste Bild misst die Anzeige nur aus.
        rig.frame(vec![]);
        let seen = rig.frame(vec![]);
        assert!(has(&seen, &tr!("background-running")), "{}", all(&seen));
        assert_eq!(cancels(&seen), usual + 1, "„Abbrechen“ an der Anzeige");
        rig.press(Key::Escape);
        assert!(rig.tab().dialog.is_some(), "das Fenster bleibt offen");
        assert_eq!(cancels(&rig.settle()), usual);
        hold.release();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {
            rig.frame(vec![]);
        }
        assert_eq!(steps(&mut rig), before, "nichts angelegt");
        assert!(rig.tab().dialog.is_some());
    }
}

/// Welche Körper eine Extrusion berührt, rechnet das Fenster im Hintergrund; „OK“ davor wartet.
#[test]
fn extruding_finds_the_touched_bodies_in_the_background() {
    let (mut rig, sketch) = circle_beside_box(0.0);
    let before = steps(&mut rig);
    let hold = Hold::new();
    let work = checks_for_tests();
    let dialog = CreateDialog::extrude_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    let seen = rig.settle();
    assert!(has(&seen, &tr!("background-running")), "{}", all(&seen));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some(), "wartet auf die Körper");
    assert_eq!(steps(&mut rig), before);
    hold.release();
    until_closed(&mut rig);
    assert_eq!(steps(&mut rig), before + 1);
    assert_eq!(checks_for_tests(), work, "das Hauptfenster rechnet nicht");
}

fn origin_axis(axis: StdAxis) -> AxisChoice {
    AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Standard(axis)))
}

/// Quader und eine Skizze mit einem Kreis bei (`at`, `at`); gerechnet wird im Hintergrund.
fn circle_beside_box(at: f64) -> (Rig, FeatureId) {
    let (mut rig, _) = box_rig();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = sk.add_point(at, at).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    let sketch = rig
        .st()
        .document
        .add_feature(
            "Skizze",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    rig.st().refresh();
    rig.app.ws_mut().background_on = true;
    rig.settle();
    (rig, sketch)
}

const WINDOWS: [Action; 26] = [
    Action::Align,
    Action::MoveCopy,
    Action::Scale,
    Action::Measure,
    Action::OffsetFace,
    Action::ReplaceFace,
    Action::PressPull,
    Action::Hole,
    Action::Thread,
    Action::Shell,
    Action::Taper,
    Action::SplitFace,
    Action::Fillet,
    Action::Chamfer,
    Action::CreateSketch,
    Action::ExtrudeSketch,
    Action::RevolveSketch,
    Action::Ucs,
    Action::PlaneOffset,
    Action::PlaneAlongPath,
    Action::PlaneTangent,
    Action::AxisRevolved,
    Action::AxisPerpToFace,
    Action::PointAtPoint,
    Action::PointCenter,
    Action::SectionAnalysis,
];

/// Mit der Maus über Stirnfläche und Gang des Bolzens in jedem Fenster, das dort wählt.
#[test]
#[ignore = "Messung"]
fn windows_at_a_modeled_thread() {
    for action in WINDOWS {
        for (what, p) in [
            ("Mitte", DVec3::new(0.05, 0.0, 30.0)),
            ("Stirn", DVec3::new(0.5, -0.5, 30.0)),
            ("Rand", DVec3::new(0.9, -0.9, 30.0)),
            ("Gang", DVec3::new(0.95, -0.95, 27.1)),
        ] {
            let mut rig = m3_rig();
            let mut open = Duration::ZERO;
            let t = Instant::now();
            run_action(&mut rig, action);
            open = open.max(t.elapsed());
            let p = at(rig.st(), p);
            let [hover, click, after] = point_and_click(&mut rig, p);
            let ms = |d: Duration| d.as_secs_f64() * 1e3;
            println!(
                "{action:?} {what}: öffnen {:.1}, zeigen {:.1}, klicken {:.1}, danach {:.1} ms",
                ms(open),
                ms(hover),
                ms(click),
                ms(after)
            );
        }
    }
}

/// Bohrung quer durch einen Bolzen M10x1,5 mit offenem Fenster.
fn cross_hole(diameter: f64, height: f64) -> Rig {
    let mut rig = Rig::new(ws());
    threaded_bolt(rig.st(), 10.0, "M10x1.5", height);
    rig.app.ws_mut().background_on = true;
    rig.settle();
    open_cross_hole(&mut rig, diameter, height / 2.0);
    rig
}

/// Öffnet „Bohrung“ quer durch den Bolzen in der Höhe `z`.
fn open_cross_hole(rig: &mut Rig, diameter: f64, z: f64) {
    rig.st().request_hole_dialog();
    rig.settle();
    let tab = rig.tab();
    let Some(CreateDialog::Hole(form)) = tab.dialog.as_mut() else {
        panic!("kein Fenster „Bohrung“");
    };
    form.set_value(&tab.state, FieldKey::Durchmesser, diameter);
    form.set_value(&tab.state, FieldKey::Tiefe, 20.0);
    form.set_placement(HolePlacement::AtPoint {
        plane: PlaneBase::Standard(StandardPlane::YZ),
        point: HolePoint::Free(DVec2::new(0.0, z)),
        edges: Vec::new(),
    });
}

#[test]
#[ignore = "Messung"]
fn bohrung_quer() {
    for wait in [false, true] {
        let mut rig = cross_hole(5.0, 30.0);
        let mut worst = Duration::ZERO;
        let t = Instant::now();
        timed(&mut rig, &mut worst, vec![]);
        while wait && rig.st().extrude_preview.as_ref().is_none_or(|p| p.busy()) {
            std::thread::sleep(Duration::from_millis(5));
            timed(&mut rig, &mut worst, vec![]);
        }
        println!("Vorschau {:?}, langsamstes Bild {worst:?}", t.elapsed());
        let steps = rig.st().document.features().len();
        let (t, mut worst) = (Instant::now(), Duration::ZERO);
        timed(&mut rig, &mut worst, vec![key(Key::Enter, NONE)]);
        println!("Enter {worst:?}");
        while rig.tab().dialog.is_some() && t.elapsed().as_secs() < 200 {
            std::thread::sleep(Duration::from_millis(5));
            let t = Instant::now();
            timed(&mut rig, &mut worst, vec![]);
            if t.elapsed().as_millis() > 60 {
                println!("  Bild {:?}", t.elapsed());
            }
        }
        println!("Erzeugen {:?}, langsamstes Bild {worst:?}", t.elapsed());
        let mut worst = Duration::ZERO;
        for _ in 0..6 {
            timed(&mut rig, &mut worst, vec![]);
        }
        println!("danach {worst:?}");
        assert_eq!(rig.st().document.features().len(), steps + 1);
    }
}

/// So lange dauerte vorher jedes Bild über der Stirnfläche (der ganze Bolzen wurde vernetzt).
#[test]
#[ignore = "Messung"]
fn ausrichten_stirnflaeche() {
    let mut rig = m3_rig();
    let options = planora_mesh::TessellationOptions::default();
    let t = Instant::now();
    planora_mesh::tessellate(&rig.st().bodies[0].solid, &options).unwrap();
    println!("ganzer Bolzen {:?}", t.elapsed());
    run_action(&mut rig, Action::Align);
    let p = at(rig.st(), DVec3::new(0.05, 0.0, 30.0));
    println!("zeigen, klicken, danach {:?}", point_and_click(&mut rig, p));
}

/// Je Fall von Fund 1 (dev.10, Teil 3): jedes Bild über 60 ms vom Enter bis nach dem Übernehmen.
#[test]
#[ignore = "Messung"]
fn uebernehmen_ohne_stillstand() {
    for (tapped_hole, modeled) in [(false, false), (true, false), (true, true)] {
        let mut rig = cross_hole(5.0, 30.0);
        if tapped_hole {
            tapped(&mut rig, modeled);
        }
        println!("== Gewinde {tapped_hole}, modelliert {modeled}");
        watch(&mut rig);
        if tapped_hole && !modeled {
            // Eine glatte Bohrung daneben: Auch die Linien der ersten rechnen neu.
            open_cross_hole(&mut rig, 5.0, 24.0);
            println!("== danach Ø5 daneben");
            watch(&mut rig);
        }
    }
}

/// Dasselbe für Ausschneiden mit „Extrudieren“ und „Drehen“ am Bolzen; `miss`: das Werkzeug liegt
/// daneben, der Befehl wird abgelehnt.
#[test]
#[ignore = "Messung"]
fn ausschneiden_ohne_stillstand() {
    for (revolve, miss) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut rig = Rig::new(ws());
        threaded_bolt(rig.st(), 10.0, "M10x1.5", 30.0);
        let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        let far = if miss { 40.0 } else { 0.0 };
        let c = sk.add_point(4.0 + far, 3.0).unwrap();
        sk.add_circle(c, 2.0).unwrap();
        let kind = FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XZ),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        });
        let sketch = rig.st().document.add_feature("Skizze", kind).unwrap();
        rig.st().refresh();
        rig.app.ws_mut().background_on = true;
        rig.settle();
        let st = rig.st();
        let mut dialog = match revolve {
            false => CreateDialog::extrude_whole_sketch(st, sketch),
            true => CreateDialog::revolve_whole_sketch(st, sketch),
        };
        match &mut dialog {
            CreateDialog::Extrude(f) => f.set_op(BodyOp::Cut),
            CreateDialog::Revolve(f) => {
                f.set_axis(origin_axis(StdAxis::Z));
                f.set_op(BodyOp::Cut);
            }
            _ => unreachable!(),
        }
        rig.tab().dialog = Some(dialog);
        println!("== Drehen {revolve}, daneben {miss}");
        watch(&mut rig);
    }
}

/// Enter, dann Bilder, bis 40-mal nichts mehr rechnet; meldet jedes Bild über 60 ms.
fn watch(rig: &mut Rig) {
    // Der Zeiger steht über dem Bolzen.
    let over = at(rig.st(), DVec3::new(5.0, 0.0, 20.0));
    rig.frame(vec![Event::PointerMoved(over)]);
    let (t, mut worst) = (Instant::now(), Duration::ZERO);
    timed(rig, &mut worst, vec![key(Key::Enter, NONE)]);
    let mut calm = 0;
    while calm < 40 && t.elapsed().as_secs() < 200 {
        std::thread::sleep(Duration::from_millis(5));
        let f = Instant::now();
        timed(rig, &mut worst, vec![]);
        if f.elapsed().as_millis() > 60 {
            println!("  bei {:?}: Bild {:?}", t.elapsed(), f.elapsed());
        }
        let busy = background::running(rig.st())
            || rig.repaint < Duration::from_millis(200) && rig.tab().dialog.is_some();
        calm = if busy { 0 } else { calm + 1 };
    }
    let (open, message) = (rig.tab().dialog.is_some(), rig.st().message.clone());
    println!(
        "Ende {:?}, langsamstes Bild {worst:?}, Fenster offen {open}, {message:?}",
        t.elapsed()
    );
}
