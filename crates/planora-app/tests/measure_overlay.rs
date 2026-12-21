//! Messen (10a), Task 7: Anzeige im Ansichtsfenster. Echte Klicks bei 1920 × 1080 mit Fenster und
//! Ansicht in einem Bild; geprüft werden die Striche, Schilder und Fangsymbole, die die Ansicht
//! daraus zeichnet.

mod common;

use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::measure_dialog::{self, MeasureDialog};
use planora_app::measure_overlay::{
    axis_color, hover_outlined, labels_of, line_color, place_label, snap_marks, strokes_of,
};
use planora_app::measure_target::{MeasureFilter, MeasureTarget, SketchSource};
use planora_app::state::{AppState, IncludePick, StandardPlane};
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_feature::SketchPlane;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::StrokeVertex;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

fn temp_config(prefix: &str) -> std::path::PathBuf {
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    cfg.join("config.json")
}

/// Würfel 10 bei x = 0 und der zweite bei x = 25, um `shift` in y und z verschoben.
fn rig(prefix: &str, shift: DVec3) -> Rig {
    rig_with(prefix, shift, |_| {})
}

/// Wie [`rig`], `extra` legt vor dem Öffnen des Fensters noch etwas an.
fn rig_with(prefix: &str, shift: DVec3, extra: impl FnOnce(&mut AppState)) -> Rig {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    ws.config_path = temp_config(prefix);
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0) + shift)
        .unwrap();
    tab.observe_history(false);
    tab.state
        .set_camera_mode(planora_feature::CameraMode::Perspective);
    *tab.state.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    tab.state.camera_mut().set_viewport(VIEW.x, VIEW.y);
    extra(&mut tab.state);
    commands::run_action(&mut ws, Action::Measure);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    Rig { ctx, ws, time: 0.0 }
}

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

/// Ein Bild: Text aller Formen und die Schilder der Anzeige.
struct Frame {
    /// Schilder aus der Momentaufnahme `state.measure_view`.
    labels: Vec<Shape>,
    /// Alle Formen, die die Ansicht (der Weg der App) in diesem Bild gezeichnet hat.
    shapes: Vec<Shape>,
}

impl Frame {
    /// Fangquadrate (10 x 10 Punkte) im Bild der Ansicht.
    fn squares(&self) -> usize {
        fn walk(s: &Shape, n: &mut usize) {
            match s {
                Shape::Vec(x) => x.iter().for_each(|y| walk(y, n)),
                Shape::Path(p) if p.closed && p.points.len() == 4 => {
                    let r = Rect::from_points(&p.points);
                    if (r.width() - 10.0).abs() < 0.1 && (r.height() - 10.0).abs() < 0.1 {
                        *n += 1;
                    }
                }
                _ => {}
            }
        }
        let mut n = 0;
        self.shapes.iter().for_each(|s| walk(s, &mut n));
        n
    }
}

fn label_texts(shapes: &[Shape]) -> Vec<String> {
    fn walk(s: &Shape, v: &mut Vec<String>) {
        match s {
            Shape::Vec(x) => x.iter().for_each(|y| walk(y, v)),
            Shape::Text(t) => v.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut v = Vec::new();
    shapes.iter().for_each(|s| walk(s, &mut v));
    v
}

impl Rig {
    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn dialog(&self) -> &MeasureDialog {
        self.ws.active_tab().measure_dialog.as_ref().expect("offen")
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.frame_mods(events, Modifiers::NONE)
    }

    fn frame_mods(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> Frame {
        events.insert(0, Event::ModifiersChanged(modifiers));
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        let mut labels = Vec::new();
        let out = self.ctx.run_ui(raw, |ui| {
            measure_dialog::show_in_ws(ui.ctx(), ws);
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
            let state = &ws.active_tab().state;
            if let Some(v) = &state.measure_view {
                labels = labels_of(
                    ui.ctx(),
                    v,
                    state,
                    &planora_app::view_panes::PaneView {
                        camera: *state.camera(),
                        rect: SCREEN,
                    },
                );
            }
        });
        let shapes = out.shapes.iter().map(|c| c.shape.clone()).collect();
        out.drop_without_applying_deltas();
        Frame { labels, shapes }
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

    fn click_model(&mut self, p: DVec3) {
        let at = self.screen(p);
        assert!(at.x < 700.0, "{at:?} nicht neben dem Fenster");
        self.click(at);
    }

    fn screen(&self, p: DVec3) -> Pos2 {
        let v = self
            .ws
            .active_tab()
            .state
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("im Bild");
        pos2(v.x, v.y)
    }

    fn settle(&mut self) -> Frame {
        let start = std::time::Instant::now();
        loop {
            self.frame(vec![]);
            if !self.dialog().busy() {
                return self.frame(vec![]);
            }
            assert!(start.elapsed().as_secs() < 120, "rechnet zu lange");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Striche der Anzeige.
    fn strokes(&self) -> Vec<StrokeVertex> {
        let state = &self.ws.active_tab().state;
        let view = viewport::stroke_view(state.camera(), SCREEN, 1.0);
        let mut out = Vec::new();
        // Der Weg der App: die Momentaufnahme, die das Fenster je Bild in den Zustand legt.
        if let Some(v) = &state.measure_view {
            strokes_of(v, state, &view, &mut out);
        }
        out
    }

    fn closest(&self) -> planora_measure::Closest {
        self.dialog()
            .result
            .as_ref()
            .and_then(|r| r.closest)
            .expect("Abstand")
    }
}

fn rgba(c: egui::Color32) -> [f32; 4] {
    planora_app::sketch_view::stroke_rgba(c)
}

/// Bildschirmlage der Ecken der Dreiecke dieser Farbe.
fn corners(strokes: &[StrokeVertex], color: [f32; 4]) -> Vec<Pos2> {
    strokes
        .iter()
        .filter(|v| v.color == color)
        .map(|v| {
            pos2(
                (v.ndc[0] + 1.0) * 0.5 * VIEW.x,
                (1.0 - v.ndc[1]) * 0.5 * VIEW.y,
            )
        })
        .collect()
}

/// Breite quer zur Linie von `a` nach `b` (größter Abstand zweier Ecken in Querrichtung).
fn width_across(pts: &[Pos2], a: Pos2, b: Pos2) -> f32 {
    let d = (b - a).normalized();
    let n = vec2(-d.y, d.x);
    let s: Vec<f32> = pts.iter().map(|p| (*p - a).dot(n)).collect();
    s.iter().cloned().fold(f32::MIN, f32::max) - s.iter().cloned().fold(f32::MAX, f32::min)
}

fn two_faces(r: &mut Rig, top1: DVec3) {
    r.click_model(DVec3::new(5.0, 5.0, 10.0));
    r.click_model(top1);
    r.settle();
}

#[test]
fn line_between_the_closest_points_and_the_value_label() {
    let mut r = rig("planora-messen-anz-linie", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    let c = r.closest();
    assert!(
        (c.a.x - 10.0).abs() < 1e-6 && (c.b.x - 25.0).abs() < 1e-6,
        "{c:?}"
    );
    let col = rgba(line_color(r.ws.active_tab().state.dark));
    let pts = corners(&r.strokes(), col);
    assert!(!pts.is_empty(), "Messlinie");
    let (pa, pb) = (r.screen(c.a), r.screen(c.b));
    let d = (pb - pa).normalized();
    let along: Vec<f32> = pts.iter().map(|p| (*p - pa).dot(d)).collect();
    let (lo, hi) = (
        along.iter().cloned().fold(f32::MAX, f32::min),
        along.iter().cloned().fold(f32::MIN, f32::max),
    );
    assert!(lo.abs() < 3.0, "Anfang an a: {lo}");
    assert!((hi - (pb - pa).length()).abs() < 3.0, "Ende an b: {hi}");
    // Schild „15,000 mm“ in den Formen obenauf, dazu zwei Endpunkte.
    let f = r.frame(vec![]);
    assert!(label_texts(&f.labels).iter().any(|t| t == "15,000 mm"));
    let dots = f
        .labels
        .iter()
        .filter(|s| matches!(s, Shape::Circle(_)))
        .count();
    assert_eq!(dots, 2, "Endpunkte");
}

#[test]
fn xyz_global_draws_three_legs_in_the_axis_colours() {
    let mut r = rig("planora-messen-anz-xyz", DVec3::new(0.0, 20.0, 6.0));
    two_faces(&mut r, DVec3::new(30.0, 25.0, 16.0));
    let c = r.closest();
    assert!(
        ((c.b - c.a) - DVec3::new(15.0, 10.0, 6.0)).length() < 1e-6,
        "{c:?}"
    );
    let colors = |r: &Rig| {
        let s = r.strokes();
        [
            axis_color(&r.ws.active_tab().state, measure_dialog::ValueId::Dx),
            axis_color(&r.ws.active_tab().state, measure_dialog::ValueId::Dy),
            axis_color(&r.ws.active_tab().state, measure_dialog::ValueId::Dz),
        ]
        .map(|c| !corners(&s, rgba(c)).is_empty())
    };
    assert_eq!(colors(&r), [false; 3], "ohne XYZ keine Schenkel");
    for id in ["measure-xyz-none", "measure-xyz-global"] {
        let at = value_pos(&mut r, &planora_i18n::t(id));
        r.click(at);
    }
    assert_eq!(colors(&r), [true; 3], "drei Schenkel");
    let f = r.frame(vec![]);
    let texts = label_texts(&f.labels);
    for t in ["15,000 mm", "10,000 mm", "6,000 mm"] {
        assert!(texts.iter().any(|x| x == t), "{t}: {texts:?}");
    }
}

#[test]
fn hovered_value_doubles_the_stroke_width() {
    let mut r = rig("planora-messen-anz-hover", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    let c = r.closest();
    let col = rgba(line_color(r.ws.active_tab().state.dark));
    let (pa, pb) = (r.screen(c.a), r.screen(c.b));
    let before = width_across(&corners(&r.strokes(), col), pa, pb);
    // Zeiger auf den Wert „Abstand“ im Fenster (rechts neben den Modellen).
    let f = r.frame(vec![]);
    assert!(
        r.dialog().hovered_block().is_none(),
        "noch kein Wert überfahren"
    );
    assert!(
        label_texts(&f.labels).iter().any(|t| t == "15,000 mm"),
        "Schild der Messlinie in der Ansicht"
    );
    let at = value_pos(&mut r, "15,000 mm");
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![Event::PointerMoved(at)]);
    assert!(r.dialog().hovered_block().is_some(), "Wert überfahren");
    let after = width_across(&corners(&r.strokes(), col), pa, pb);
    assert!(after > before * 1.6, "{before} -> {after}");
}

/// Mitte des Werttexts `text` im Fenster (nicht des Schilds in der Ansicht).
fn value_pos(r: &mut Rig, text: &str) -> Pos2 {
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        time: Some(r.time + 0.05),
        ..Default::default()
    };
    r.time += 0.05;
    let ws = &mut r.ws;
    let out = r.ctx.run_ui(raw, |ui| {
        measure_dialog::show_in_ws(ui.ctx(), ws);
        viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
    });
    fn walk(s: &Shape, text: &str, v: &mut Vec<Pos2>) {
        match s {
            Shape::Vec(x) => x.iter().for_each(|y| walk(y, text, v)),
            Shape::Text(t) if t.galley.text() == text => {
                v.push(Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => {}
        }
    }
    let mut v = Vec::new();
    out.shapes.iter().for_each(|c| walk(&c.shape, text, &mut v));
    out.drop_without_applying_deltas();
    v.into_iter()
        .find(|p| p.x > 700.0)
        .expect("Wert im Fenster")
}

#[test]
fn hovering_an_edge_shows_two_squares_and_a_circle() {
    let mut r = rig("planora-messen-anz-fang", DVec3::ZERO);
    // Viertelpunkt der Vorderkante oben: weit genug von Ende und Mitte.
    let at = r.screen(DVec3::new(2.5, 0.0, 10.0));
    r.frame(vec![Event::PointerMoved(at)]);
    let hover = r
        .state()
        .measure_pick
        .and_then(|p| p.hover)
        .expect("Ziel unter dem Zeiger");
    assert!(matches!(hover, MeasureTarget::Edge(_)), "{hover:?}");
    let marks = snap_marks(
        &r.ws.active_tab().state,
        &hover,
        &planora_app::view_panes::PaneView {
            camera: *r.ws.active_tab().state.camera(),
            rect: SCREEN,
        },
    );
    let squares = marks.iter().filter(|s| matches!(s, Shape::Path(_))).count();
    let circles = marks
        .iter()
        .filter(|s| matches!(s, Shape::Circle(_)))
        .count();
    assert_eq!((squares, circles), (2, 1), "zwei Enden, eine Mitte");
}

#[test]
fn nothing_is_drawn_after_closing() {
    let mut r = rig("planora-messen-anz-zu", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    assert!(!r.strokes().is_empty());
    assert!(r.state().measure_view.is_some());
    assert!(!r.state().dialog_marks.is_empty(), "Auswahl markiert");
    // Esc schließt das Fenster.
    r.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(r.ws.active_tab().measure_dialog.is_none(), "geschlossen");
    assert!(r.state().measure_view.is_none());
    assert!(r.state().dialog_marks.is_empty());
    assert!(
        r.state().measure_bodies.is_empty(),
        "Netze fürs Messen nach dem Schließen freigegeben"
    );
}

#[test]
fn two_edges_with_a_common_point_get_an_angle_arc() {
    let mut r = rig("planora-messen-anz-winkel", DVec3::ZERO);
    r.click_model(DVec3::new(2.5, 0.0, 10.0));
    r.click_model(DVec3::new(10.0, 2.5, 10.0));
    r.settle();
    assert!(
        r.dialog()
            .sel
            .iter()
            .all(|t| matches!(t, Some(MeasureTarget::Edge(_)))),
        "{:?}",
        r.dialog().sel
    );
    let col = rgba(line_color(r.ws.active_tab().state.dark));
    let pts = corners(&r.strokes(), col);
    assert!(!pts.is_empty(), "Bogen");
    // Der Bogen liegt um den gemeinsamen Eckpunkt (10, 0, 10), nicht auf einer Messlinie.
    let apex = r.screen(DVec3::new(10.0, 0.0, 10.0));
    assert!(
        pts.iter().all(|p| (*p - apex).length() < 80.0),
        "Bogen nahe der Ecke"
    );
    let f = r.frame(vec![]);
    let texts = label_texts(&f.labels);
    assert!(
        texts.iter().any(|t| t == "90,000°" || t.starts_with("90")),
        "{texts:?}"
    );
}

/// Das Schild der Ansicht (Weg der App) steht wirklich in den Formen des Bilds, und die Fangsymbole
/// folgen dem Fangen: ein, aus und mit Umschalt keine.
#[test]
fn viewport_draws_the_label_and_snap_marks_follow_snapping() {
    let mut r = rig("planora-messen-anz-gate", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    let f = r.frame(vec![]);
    let in_view = |f: &Frame| label_texts(&f.shapes).iter().any(|t| t == "15,000 mm");
    assert!(in_view(&f), "Schild in der Ansicht gezeichnet");
    // Zeiger auf die Kante (Viertelpunkt): Fangquadrate nur mit Fangen und ohne Umschalt.
    let at = r.screen(DVec3::new(2.5, 0.0, 10.0));
    r.frame(vec![Event::PointerMoved(at)]);
    let f = r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(f.squares(), 2, "Fangen an: zwei Enden");
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    r.frame_mods(vec![Event::PointerMoved(at)], shift);
    let f = r.frame_mods(vec![Event::PointerMoved(at)], shift);
    assert_eq!(f.squares(), 0, "mit Umschalt keine Fangsymbole");
    let f = r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(f.squares(), 2, "ohne Umschalt wieder");
    r.ws.active_tab_mut().measure_dialog.as_mut().unwrap().snap = false;
    r.frame(vec![Event::PointerMoved(at)]);
    let f = r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(f.squares(), 0, "Fangen aus");
}

/// Die Momentaufnahme folgt einem neuen Dokumentstand (Körper verschoben) und einer neuen
/// Auswahl: die Linie wandert bzw. verschwindet.
#[test]
fn snapshot_follows_a_refresh_and_a_new_selection() {
    let mut r = rig("planora-messen-anz-frisch", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    let col = rgba(line_color(r.ws.active_tab().state.dark));
    let end = |r: &Rig| {
        let c = r.closest();
        let (pa, pb) = (r.screen(c.a), r.screen(c.b));
        let d = (pb - pa).normalized();
        let hi = corners(&r.strokes(), col)
            .iter()
            .map(|p| (*p - pa).dot(d))
            .fold(f32::MIN, f32::max);
        (hi - (pb - pa).length()).abs()
    };
    assert!(end(&r) < 3.0);
    let before = r.closest().b.x;
    // Neuer Dokumentstand: Körper 2 um 5 nach rechts.
    let tab = r.ws.active_tab_mut();
    tab.state.move_body(1, DVec3::new(5.0, 0.0, 0.0)).unwrap();
    tab.observe_history(false);
    r.settle();
    assert!(
        (r.closest().b.x - before - 5.0).abs() < 1e-6,
        "neu gerechnet"
    );
    assert!(end(&r) < 3.0, "Linie folgt dem neuen Stand");
    // Neue Auswahl: Auswahl 2 = dieselbe Fläche wie Auswahl 1 -> Abstand 0, keine Messlinie.
    r.click_model(DVec3::new(5.0, 5.0, 10.0));
    r.settle();
    assert!(
        corners(&r.strokes(), col).is_empty(),
        "keine Messlinie bei Abstand 0"
    );
}

/// Schilder bleiben im Ansichtsfenster, auch wenn die Messung außerhalb des Bilds liegt.
#[test]
fn labels_stay_inside_the_viewport() {
    let mut r = rig("planora-messen-anz-rand", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    // Kamera so weit nach rechts, dass die Messung links aus dem Bild fällt.
    r.state().camera_mut().target = glam::Vec3::new(400.0, 5.0, 5.0);
    r.state().camera_mut().set_viewport(VIEW.x, VIEW.y);
    let f = r.frame(vec![]);
    let f = r
        .frame(vec![])
        .labels
        .into_iter()
        .chain(f.labels)
        .collect::<Vec<_>>();
    fn rects(s: &Shape, v: &mut Vec<Rect>) {
        match s {
            Shape::Vec(x) => x.iter().for_each(|y| rects(y, v)),
            Shape::Rect(r) => v.push(r.rect),
            _ => {}
        }
    }
    let mut v = Vec::new();
    f.iter().for_each(|s| rects(s, &mut v));
    assert!(!v.is_empty(), "Schilder vorhanden");
    for r in v {
        assert!(SCREEN.contains_rect(r), "{r:?} liegt außerhalb");
    }
    // Mutationsprobe (Z-10a-6): Ein Schild, dessen Mitte knapp innen am linken und am unteren
    // Rand liegt, ragte ohne Klemmen halb hinaus; geklemmt liegt es ganz im Fenster.
    let size = vec2(120.0, 20.0);
    for at in [pos2(5.0, 540.0), pos2(960.0, 1078.0), pos2(1919.0, 2.0)] {
        assert!(!SCREEN.contains_rect(Rect::from_center_size(at, size)));
        let r = place_label(size, at, SCREEN, &mut Vec::new());
        assert!(SCREEN.contains_rect(r), "{r:?} liegt außerhalb");
    }
}

/// Nur das Fenster (ohne Ansicht), mit `hover` als Ziel unter dem Zeiger.
fn dialog_frame(r: &mut Rig, hover: Option<MeasureTarget>) {
    if let Some(p) = r.state().measure_pick.as_mut() {
        p.hover = hover;
    }
    r.time += 0.05;
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        time: Some(r.time),
        ..Default::default()
    };
    let ws = &mut r.ws;
    let out = r
        .ctx
        .run_ui(raw, |ui| measure_dialog::show_in_ws(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

fn hover_paths(r: &mut Rig) -> Vec<Vec<DVec3>> {
    r.state()
        .measure_view
        .as_ref()
        .expect("Anzeige")
        .hover_paths
        .to_vec()
}

fn choose(r: &mut Rig, t: MeasureTarget) {
    let tab = r.ws.active_tab_mut();
    tab.measure_dialog
        .as_mut()
        .expect("offen")
        .choose(&tab.state, t);
}

/// Körper, Konstruktionsebenen und Profile werden unter dem Zeiger und nach dem Wählen
/// hervorgehoben (Spec §7 „Auswahl 1 und 2 hervorgehoben“, §12.1 „alles andere als
/// Überlagerung“): exakte Körper über die Szene (alle Flächen markiert) bzw. ihre Kanten,
/// Netz-Körper als Hüllquader, Ebenen als Rechteck, Profile über ihre Schleifen.
#[test]
fn body_plane_and_profile_are_highlighted_on_hover_and_selection() {
    let mut plane = None;
    let mut sketch = None;
    let mut r = rig_with("planora-messen-anz-koerper", DVec3::ZERO, |s| {
        plane = Some(
            s.add_plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: -20.0,
                to: None,
            })
            .unwrap(),
        );
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(id).unwrap();
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_rectangle(DVec2::new(-30.0, -20.0), DVec2::new(-20.0, -14.0))
            .unwrap();
        s.close_sketch();
        sketch = Some(id);
    });
    let (plane, sketch) = (plane.unwrap(), sketch.unwrap());
    r.frame(vec![]);

    // Körperfilter: Überfahren zeichnet die Kanten des Körpers in der Überfahrfarbe.
    r.ws.active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .filter = MeasureFilter::Body;
    let at = r.screen(DVec3::new(5.0, 5.0, 10.0));
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(
        r.state().measure_pick.and_then(|p| p.hover),
        Some(MeasureTarget::Body(0))
    );
    let hover_col = r.state().palette().edge_hover;
    assert!(
        !corners(&r.strokes(), hover_col).is_empty(),
        "Körper unter dem Zeiger hervorgehoben"
    );
    // Gewählt: alle Flächen des Körpers markiert.
    r.click(at);
    assert_eq!(r.dialog().sel[0], Some(MeasureTarget::Body(0)));
    let faces = r.state().bodies[0].solid.faces.len();
    let marked = r
        .state()
        .dialog_marks
        .iter()
        .filter(|m| matches!(m, IncludePick::Face(0, _)))
        .count();
    assert_eq!(marked, faces, "alle Flächen des Körpers markiert");

    // Ebene unter dem Zeiger und gewählt: ihr Rechteck als geschlossener Umriss.
    let rect = r.state().plane_rect(plane).expect("Ebene");
    dialog_frame(&mut r, Some(MeasureTarget::Plane(plane)));
    let paths = hover_paths(&mut r);
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert_eq!(paths[0].len(), 5, "geschlossenes Rechteck");
    for c in rect.corners() {
        assert!(paths[0].iter().any(|p| p.distance(c) < 1e-9), "Ecke {c}");
    }
    choose(&mut r, MeasureTarget::Plane(plane));
    dialog_frame(&mut r, None);
    assert!(
        hover_paths(&mut r).is_empty(),
        "nichts mehr unter dem Zeiger"
    );
    let view = r.state().measure_view.clone().unwrap();
    assert_eq!(view.sel[1], Some(MeasureTarget::Plane(plane)));
    assert_eq!(view.paths[1].len(), 1, "Ebene gewählt: Umriss");

    // Profil unter dem Zeiger: seine Schleife (vier Strecken).
    let profile = MeasureTarget::SketchProfile {
        sketch: SketchSource::Finished(sketch),
        profile: 0,
    };
    dialog_frame(&mut r, Some(profile));
    let paths = hover_paths(&mut r);
    assert_eq!(paths.len(), 4, "{paths:?}");
    assert!(
        paths
            .iter()
            .flatten()
            .all(|p| p.z.abs() < 1e-9 && (-30.0 - 1e-9..=-20.0 + 1e-9).contains(&p.x))
    );
}

/// Ein Netz-Körper unter dem Zeiger und gewählt: sein Hüllquader (zwölf Kanten).
#[test]
fn mesh_body_is_outlined_by_its_box() {
    let mut r = rig_with("planora-messen-anz-netz", DVec3::ZERO, |s| {
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let indices = vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3];
        s.import_mesh(
            "Tetra",
            std::sync::Arc::new(planora_exchange::ExchangeMesh { positions, indices }),
            10.0,
        )
        .unwrap();
    });
    let mesh = r
        .state()
        .bodies
        .iter()
        .position(|b| b.kind == planora_app::state::BodyKind::Mesh)
        .unwrap();
    let (lo, hi) = r.state().bodies[mesh].bounds;
    dialog_frame(&mut r, Some(MeasureTarget::Body(mesh)));
    let paths = hover_paths(&mut r);
    assert_eq!(paths.len(), 12, "{paths:?}");
    for p in paths.iter().flatten() {
        assert!(p.cmpge(lo - 1e-9).all() && p.cmple(hi + 1e-9).all(), "{p}");
    }
    choose(&mut r, MeasureTarget::Body(mesh));
    // Das volle Netz entsteht im Hintergrund; die Auswahl wartet darauf.
    let start = std::time::Instant::now();
    loop {
        dialog_frame(&mut r, None);
        let view = r.state().measure_view.clone().unwrap();
        if !view.paths[0].is_empty() {
            assert_eq!(view.paths[0].len(), 12, "gewählt: Hüllquader");
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "Netz fehlt"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// ---------------------------------------------------------------------------------------------
// TP 10 Paket 1, Task 9
// ---------------------------------------------------------------------------------------------

/// P1-25: Wird Auswahl 2 gewechselt, hat schon das nächste Bild keine Paar-Linie und kein Schild
/// der alten Messung mehr (auch während die neue noch rechnet).
#[test]
fn changing_selection_two_drops_the_old_pair_line_at_once() {
    let mut r = rig("planora-messen-anz-wechsel", DVec3::ZERO);
    two_faces(&mut r, DVec3::new(30.0, 5.0, 10.0));
    let col = rgba(line_color(r.ws.active_tab().state.dark));
    let f = r.frame(vec![]);
    assert!(!corners(&r.strokes(), col).is_empty(), "Paar-Linie vorher");
    assert!(label_texts(&f.labels).iter().any(|t| t == "15,000 mm"));
    r.ws.active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_job_delay(std::time::Duration::from_secs(5));
    choose(&mut r, MeasureTarget::Body(1));
    let f = r.frame(vec![]);
    assert!(r.dialog().busy(), "das neue Paar rechnet");
    let view = r.state().measure_view.clone().expect("Anzeige");
    let res = view.result.expect("Einzelwerte stehen");
    assert!(res.pair.is_empty(), "{:?}", res.pair);
    assert!(res.closest.is_none());
    assert!(res.angle.is_none());
    assert!(view.arc.is_none());
    assert!(
        !label_texts(&f.labels).iter().any(|t| t == "15,000 mm"),
        "altes Schild weg"
    );
    assert!(corners(&r.strokes(), col).is_empty(), "keine Paar-Linie");
}

/// Z-10a-4: Zwei Schilder unter dem unteren Rand werden an den Rand geklemmt und überlappen
/// danach nicht (das zweite weicht nach oben aus); beide liegen im Ansichtsfenster.
#[test]
fn labels_do_not_overlap_after_clamping() {
    let size = vec2(90.0, 20.0);
    let mut placed = Vec::new();
    let a = place_label(size, pos2(500.0, 1200.0), SCREEN, &mut placed);
    let b = place_label(size, pos2(510.0, 1195.0), SCREEN, &mut placed);
    for r in [a, b] {
        assert!(SCREEN.contains_rect(r), "{r:?} liegt außerhalb");
    }
    assert!(!a.intersects(b), "{a:?} überlappt {b:?}");
    assert_eq!(placed, vec![a, b]);
    // Drei Schilder am rechten unteren Eck: keines überlappt ein anderes.
    let mut placed = Vec::new();
    let all: Vec<Rect> = (0..3)
        .map(|i| place_label(size, pos2(1950.0, 1100.0 + i as f32), SCREEN, &mut placed))
        .collect();
    for (i, a) in all.iter().enumerate() {
        assert!(SCREEN.contains_rect(*a), "{a:?} liegt außerhalb");
        for b in &all[i + 1..] {
            assert!(!a.intersects(*b), "{a:?} überlappt {b:?}");
        }
    }
}

/// P1-33: Ein Ziel unter dem Zeiger, das kein Element ergibt (ein Profil, das es nicht gibt),
/// bekommt keinen Umriss; Punkte haben nie einen (sie zeigen ihre Fangsymbole).
#[test]
fn hover_without_element_shows_nothing() {
    let mut sketch = None;
    let mut r = rig_with("planora-messen-anz-ohne", DVec3::ZERO, |s| {
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(id).unwrap();
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_rectangle(DVec2::new(-30.0, -20.0), DVec2::new(-20.0, -14.0))
            .unwrap();
        s.close_sketch();
        sketch = Some(id);
    });
    let sketch = sketch.unwrap();
    r.frame(vec![]);
    let missing = MeasureTarget::SketchProfile {
        sketch: SketchSource::Finished(sketch),
        profile: 99,
    };
    assert!(!hover_outlined(&r.ws.active_tab().state, &missing));
    dialog_frame(&mut r, Some(missing));
    assert!(hover_paths(&mut r).is_empty(), "kein Umriss ohne Element");
    let point = MeasureTarget::Point {
        at: DVec3::new(5.0, 5.0, 10.0),
        snap: None,
        origin: None,
    };
    assert!(!hover_outlined(&r.ws.active_tab().state, &point));
    dialog_frame(&mut r, Some(point));
    assert!(hover_paths(&mut r).is_empty(), "Punkt ohne Umriss");
    // Das vorhandene Profil bekommt seinen Umriss.
    let present = MeasureTarget::SketchProfile {
        sketch: SketchSource::Finished(sketch),
        profile: 0,
    };
    assert!(hover_outlined(&r.ws.active_tab().state, &present));
    dialog_frame(&mut r, Some(present));
    assert_eq!(hover_paths(&mut r).len(), 4);
}
