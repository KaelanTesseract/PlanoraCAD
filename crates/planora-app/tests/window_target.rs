//! Fenster in Dialogfeldern (TP 8 Task 6, wie Fusion): Ist in einem Dialog ein Feld mit
//! mehreren Werten aktiv (Kanten beim Verrunden, Körper beim Schwerpunkt, Profile beim
//! Extrudieren …), füllt Linksziehen mit dem aktiven Werkzeug dieses Feld, mit dem Filter des
//! Felds statt dem Nutzerfilter; die Modellauswahl bleibt unberührt. Ohne Umschalttaste ersetzt
//! das Ergebnis den Inhalt, mit Umschalt kommt es dazu, mit Strg wird umgeschaltet. Bei einem
//! Einzelfeld oder einem anderen Wahlmodus (Messen) tut Linksziehen nichts. Ohne Fenster bei
//! 1920 × 1080.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::Vec2;
use planora_app::center_of_mass::{self, ComPick};
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::measure_dialog::MeasurePick;
use planora_app::selection::SelectMode;
use planora_app::state::{AppState, StandardPlane};
use planora_app::window_select::{self, Region};
use planora_app::window_target::FieldKind;
use planora_app::workspace::Workspace;
use planora_app::{fonts, sketch_view, viewport};
use planora_drawing::BodyKey;
use planora_feature::{FeatureId, SketchPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{EdgeRef, Pick};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const VIEW: Vec2 = Vec2::new(W, H);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(W, H),
};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    ctx
}

/// Rohe Eingabe eines Bilds mit den gehaltenen Tasten `mods`.
fn raw(time: f64, mods: Modifiers, events: Vec<Event>) -> egui::RawInput {
    let mut all = vec![Event::ModifiersChanged(mods)];
    all.extend(events);
    egui::RawInput {
        screen_rect: Some(SCREEN),
        events: all,
        time: Some(time),
        ..Default::default()
    }
}

/// Ganzer Linkszug von `from` nach `to` mit den Tasten `mods` (sechs Schritte), danach ein
/// leeres Bild. `frame` zeichnet ein Bild mit den Ereignissen.
fn drag(frame: &mut impl FnMut(Modifiers, Vec<Event>), mods: Modifiers, from: Pos2, to: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed,
        modifiers: mods,
    };
    frame(mods, vec![]);
    frame(mods, vec![Event::PointerMoved(from)]);
    frame(mods, vec![Event::PointerMoved(from), button(true)]);
    for i in 1..=6 {
        let p = from + (to - from) * (i as f32 / 6.0);
        frame(mods, vec![Event::PointerMoved(p)]);
    }
    frame(
        mods,
        vec![Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: mods,
        }],
    );
    frame(NONE, vec![]);
    frame(NONE, vec![]);
}

fn v(p: Pos2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// Bildschirmrechteck um die Weltpunkte `pts`, um `margin` Pixel vergrößert: (links oben,
/// rechts unten) – von links nach rechts gezogen ein umschließendes Fenster.
fn around(s: &AppState, pts: &[DVec3], margin: f32) -> (Pos2, Pos2) {
    let mut lo = Vec2::splat(f32::MAX);
    let mut hi = Vec2::splat(f32::MIN);
    for p in pts {
        let q = s
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("im Bild");
        lo = lo.min(q);
        hi = hi.max(q);
    }
    (
        pos2(lo.x - margin, lo.y - margin),
        pos2(hi.x + margin, hi.y + margin),
    )
}

/// Die acht Ecken des Quaders `lo`..`hi`.
fn corners(lo: DVec3, hi: DVec3) -> Vec<DVec3> {
    (0..8)
        .map(|i| {
            DVec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect()
}

// ---- Verrunden/Fase und Messen: nur die Ansicht ------------------------------------------------

/// Würfel 100 aus der Startansicht.
fn model() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(100.0)).unwrap();
    s.camera_mut().home();
    s.camera_mut().set_viewport(W, H);
    s.fit_pending = false;
    s
}

/// Bilder der 3D-Ansicht über das ganze Fenster.
struct View {
    ctx: egui::Context,
    time: f64,
}

impl View {
    fn new() -> View {
        View {
            ctx: context(),
            time: 0.0,
        }
    }

    fn frame(&mut self, s: &mut AppState, mods: Modifiers, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        self.ctx
            .run_ui(raw(self.time, mods, events), |ui| {
                viewport::show_in(ui, s, None);
            })
            .drop_without_applying_deltas();
    }

    fn drag(&mut self, s: &mut AppState, mods: Modifiers, from: Pos2, to: Pos2) {
        drag(&mut |m, e| self.frame(s, m, e), mods, from, to);
    }
}

fn sorted(mut v: Vec<EdgeRef>) -> Vec<EdgeRef> {
    v.sort_by_key(|e| (e.body, e.edge));
    v.dedup();
    v
}

fn edges_of(picks: &[Pick]) -> Vec<EdgeRef> {
    sorted(
        picks
            .iter()
            .filter_map(|p| match p {
                Pick::Edge(e) => Some(*e),
                _ => None,
            })
            .collect(),
    )
}

/// Review-Schwerpunkt 1: Ein Fenster, während Verrunden Kanten markiert, legt nur Kanten ins
/// Feld (Filter des Felds, nicht der Nutzerfilter) und lässt die Modellauswahl, wie sie ist.
#[test]
fn fillet_window_marks_edges_and_keeps_model_selection() {
    let mut view = View::new();
    let mut s = model();
    s.set_selection(Some(Pick::Body(0)));
    s.edge_picking = true;
    let before = s.selection.clone();
    let body_before = s.selected_body;
    assert_eq!(s.active_multi_field(), Some(FieldKind::Edges));
    let (a, b) = (pos2(5.0, 5.0), pos2(1700.0, 1075.0));
    view.frame(&mut s, NONE, vec![]);
    view.drag(&mut s, NONE, a, b);
    let region = Region::Rect { a: v(a), b: v(b) };
    let found = window_select::find(&s, s.camera(), VIEW, &region, &FieldKind::Edges.filter());
    assert!(!found.is_empty());
    assert!(
        found.iter().all(|p| matches!(p, Pick::Edge(_))),
        "Feldfilter: nur Kanten {found:?}"
    );
    assert_eq!(sorted(s.marked_edges.clone()), edges_of(&found));
    assert_eq!(s.selection, before, "Modellauswahl unverändert");
    assert_eq!(s.selected_body, body_before);
    assert!(s.drag_select.is_none());
    // Der Nutzerfilter bleibt, wie er war.
    assert_eq!(
        s.tools.filter,
        planora_app::select_filter::SelectFilter::default()
    );
}

/// Verrunden/Fase, gemessen 2026-12-30: Ein einfacher Klick nimmt eine Kante dazu, ein zweiter
/// nimmt sie heraus; ein Klick ins Leere ändert nichts.
#[test]
fn fillet_plain_clicks_toggle_edges() {
    let mut view = View::new();
    let mut s = model();
    s.edge_picking = true;
    view.frame(&mut s, NONE, vec![]);
    let mid = |s: &AppState, a: DVec3, b: DVec3| {
        let q = s
            .camera()
            .project(((a + b) / 2.0).as_vec3(), VIEW)
            .expect("im Bild");
        pos2(q.x, q.y)
    };
    let eye = s.camera().eye();
    let near = |v: f32| if v > 50.0 { 100.0 } else { 0.0 };
    let (x, y) = (near(eye.x), near(eye.y));
    // Zwei sichtbare Kanten der Deckfläche an der vordersten Ecke.
    let corner = DVec3::new(x, y, 100.0);
    let a = mid(&s, corner, DVec3::new(100.0 - x, y, 100.0));
    let b = mid(&s, corner, DVec3::new(x, 100.0 - y, 100.0));
    let mut click = |s: &mut AppState, p: Pos2| {
        view.drag(s, NONE, p, p);
        s.marked_edges.clone()
    };
    let first = click(&mut s, a);
    assert_eq!(first.len(), 1);
    let two = click(&mut s, b);
    assert_eq!(two.len(), 2, "ohne Umschalt dazu");
    assert_eq!(two[0], first[0]);
    assert_eq!(click(&mut s, pos2(5.0, 400.0)), two, "ins Leere");
    assert_eq!(click(&mut s, a), vec![two[1]], "zweiter Klick: heraus");
}

/// Umschalt+Fenster nimmt Kanten zur Markierung dazu, Strg+Fenster schaltet sie um.
#[test]
fn fillet_shift_window_adds_edges() {
    let mut view = View::new();
    let mut s = model();
    s.edge_picking = true;
    // Kleines Kreuzungsfenster (rechts nach links) um die vorderste Ecke.
    let corners = corners(DVec3::ZERO, DVec3::splat(100.0));
    let eye = s.camera().eye().as_dvec3();
    let near = *corners
        .iter()
        .min_by(|p, q| p.distance(eye).total_cmp(&q.distance(eye)))
        .unwrap();
    let (lo, hi) = around(&s, &[near], 12.0);
    let (from, to) = (pos2(hi.x, lo.y), pos2(lo.x, hi.y));
    let region = Region::Rect {
        a: v(from),
        b: v(to),
    };
    assert!(region.crossing());
    let at_corner = edges_of(&window_select::find(
        &s,
        s.camera(),
        VIEW,
        &region,
        &FieldKind::Edges.filter(),
    ));
    assert!(!at_corner.is_empty(), "Kanten an der Ecke");
    // Eine sichtbare Kante, die nicht an der Ecke liegt, ist schon markiert.
    let all = edges_of(&window_select::find(
        &s,
        s.camera(),
        VIEW,
        &Region::Rect {
            a: Vec2::new(5.0, 5.0),
            b: Vec2::new(1700.0, 1075.0),
        },
        &FieldKind::Edges.filter(),
    ));
    let other = *all
        .iter()
        .find(|e| !at_corner.contains(e))
        .expect("Kante abseits der Ecke");
    s.toggle_edge_mark(other);
    assert_eq!(s.marked_edges, vec![other]);
    view.frame(&mut s, NONE, vec![]);
    view.drag(&mut s, SHIFT, from, to);
    let mut expected = at_corner.clone();
    expected.push(other);
    assert_eq!(
        sorted(s.marked_edges.clone()),
        sorted(expected),
        "Umschalt: dazu"
    );
    // Strg: dieselben Kanten wieder heraus, die andere bleibt.
    view.drag(&mut s, CTRL, from, to);
    assert_eq!(s.marked_edges, vec![other], "Strg: umgeschaltet");
    // Ohne Taste: ersetzt.
    view.drag(&mut s, NONE, from, to);
    assert_eq!(
        sorted(s.marked_edges.clone()),
        at_corner,
        "ohne Taste: ersetzt"
    );
}

/// Bei „Messen“ (Einzelfelder) tut Linksziehen nichts: keine Drehung, kein Fenster, keine
/// Auswahl, das Feld bleibt.
#[test]
fn measure_open_left_drag_does_nothing() {
    let mut view = View::new();
    let mut s = model();
    s.measure_pick = Some(MeasurePick {
        filter: Default::default(),
        snap_on: false,
        hover: None,
        clicked: None,
    });
    assert_eq!(s.active_multi_field(), None);
    assert!(s.view_select_blocked());
    let cam = (
        s.camera().yaw(),
        s.camera().pitch(),
        s.camera().target,
        s.camera().distance,
    );
    view.frame(&mut s, NONE, vec![]);
    view.drag(&mut s, NONE, pos2(5.0, 5.0), pos2(1700.0, 1075.0));
    assert_eq!(
        (
            s.camera().yaw(),
            s.camera().pitch(),
            s.camera().target,
            s.camera().distance
        ),
        cam,
        "Kamera unverändert"
    );
    assert!(s.drag_select.is_none(), "kein Fenster");
    assert!(s.selection.is_empty(), "keine Auswahl");
    assert!(s.marked_edges.is_empty());
    let pick = s.measure_pick.as_ref().unwrap();
    assert!(pick.clicked.is_none(), "Feld unverändert");
}

/// Welches Feld ein Fenster füllt, folgt der Klickkette der Ansicht: Einzelfelder und andere
/// Wahlmodi geben keins.
#[test]
fn active_field_follows_the_click_chain() {
    let mut s = model();
    assert_eq!(s.active_multi_field(), None, "ohne Dialog: Modellauswahl");
    assert!(!s.view_select_blocked());
    s.com_pick = Some(ComPick::default());
    assert_eq!(s.active_multi_field(), Some(FieldKind::Bodies));
    assert!(!s.view_select_blocked());
    s.com_pick = None;
    s.comb_pick = Some(Default::default());
    assert_eq!(s.active_multi_field(), Some(FieldKind::Edges));
    s.comb_pick = None;
    s.iso_pick = Some(Default::default());
    assert_eq!(s.active_multi_field(), Some(FieldKind::SurfaceTargets));
    s.iso_pick = None;
    // Entformung im Feld „Richtung“: Einzelfeld.
    s.draft_pick = Some(ComPick::default());
    assert_eq!(s.active_multi_field(), Some(FieldKind::Bodies));
    s.pull_pick = Some(planora_app::pull_pick::PullPick::new(
        planora_app::pull_pick::PickField::Direction,
    ));
    assert_eq!(s.active_multi_field(), None);
    assert!(s.view_select_blocked());
    s.draft_pick = None;
    s.pull_pick = None;
    // Feldfilter: nur die Art des Felds.
    let f = FieldKind::Edges.filter();
    assert!(f.body_edges && !f.bodies && !f.body_faces && !f.sketch_curves);
    let f = FieldKind::Bodies.filter();
    assert!(f.bodies && !f.body_edges && !f.construction);
}

// ---- Schwerpunkt: Feld „Körper“ -----------------------------------------------------------------

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Würfel 10 bei x = 0 und x = 25, Kamera schräg von oben, links vom mittigen Fenster.
fn cubes(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
    let s = &mut tab.state;
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(W, H);
    s.fit_pending = false;
}

fn com_bodies(ws: &Workspace) -> Vec<BodyKey> {
    ws.active_tab().com_dialog.as_ref().unwrap().bodies.clone()
}

#[test]
fn com_window_fills_bodies() {
    let ctx = context();
    let mut ws = workspace("planora-fenster-feld");
    cubes(&mut ws);
    ws.active_tab_mut().state.set_selection(None);
    commands::run_action(&mut ws, Action::CenterOfMass);
    assert_eq!(com_bodies(&ws), vec![]);
    let key = |ws: &Workspace, i: usize| {
        let s = &ws.active_tab().state;
        s.document.body_key(s.bodies[i].source)
    };
    let (k0, k1) = (key(&ws, 0), key(&ws, 1));
    let s = &ws.active_tab().state;
    let cube0 = corners(DVec3::ZERO, DVec3::splat(10.0));
    let cube1 = corners(DVec3::new(25.0, 0.0, 0.0), DVec3::new(35.0, 10.0, 10.0));
    let both = around(s, &[cube0.clone(), cube1.clone()].concat(), 10.0);
    let only0 = around(s, &cube0, 10.0);
    let only1 = around(s, &cube1, 10.0);
    // Die umschließenden Fenster treffen je nur ihren Würfel (der andere ragt hinaus).
    let filter = FieldKind::Bodies.filter();
    let found = |w: (Pos2, Pos2)| {
        let region = Region::Rect {
            a: v(w.0),
            b: v(w.1),
        };
        window_select::find(s, s.camera(), VIEW, &region, &filter)
    };
    assert_eq!(found(only0), vec![Pick::Body(0)]);
    assert_eq!(found(only1), vec![Pick::Body(1)]);
    assert_eq!(found(both), vec![Pick::Body(0), Pick::Body(1)]);
    let mut time = 0.0;
    let mut run = |ws: &mut Workspace, mods: Modifiers, (from, to): (Pos2, Pos2)| {
        let mut f = |m: Modifiers, e: Vec<Event>| {
            time += 1.0 / 60.0;
            ctx.run_ui(raw(time, m, e), |ui| {
                center_of_mass::show_in_ws(ui.ctx(), ws);
                viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
            })
            .drop_without_applying_deltas();
        };
        drag(&mut f, mods, from, to);
    };
    run(&mut ws, NONE, both);
    assert_eq!(com_bodies(&ws), vec![k0, k1], "Fenster füllt das Feld");
    run(&mut ws, CTRL, only0);
    assert_eq!(com_bodies(&ws), vec![k1], "Strg schaltet um");
    run(&mut ws, SHIFT, both);
    assert_eq!(com_bodies(&ws), vec![k1, k0], "Umschalt nimmt dazu");
    run(&mut ws, NONE, only1);
    assert_eq!(com_bodies(&ws), vec![k1], "ohne Taste ersetzt");
    let s = &ws.active_tab().state;
    assert!(s.selection.is_empty(), "Modellauswahl unberührt");
    assert!(s.selected_body.is_none());
    assert!(
        s.com_pick.as_ref().is_some_and(|p| p.window.is_none()),
        "abgeholt"
    );
}

// ---- Extrudieren: Profile -----------------------------------------------------------------------

/// Zwei getrennte Rechtecke links der Bildmitte (dort steht der Dialog): A (Profil 1) und B
/// (Profil 2), von oben gesehen.
fn two_rectangles() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let sk = s.session_sketch_mut().unwrap().1;
    sk.add_rectangle(DVec2::new(-60.0, 0.0), DVec2::new(-50.0, 10.0))
        .unwrap();
    sk.add_rectangle(DVec2::new(-40.0, 0.0), DVec2::new(-30.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.camera_mut().set_view(planora_render::ViewFace::Top);
    s.camera_mut().target = glam::Vec3::new(30.0, 5.0, 0.0);
    s.camera_mut().distance = 160.0;
    s.camera_mut().set_viewport(W, H);
    s.fit_pending = false;
    (s, id)
}

fn sketch_screen(s: &AppState, id: FeatureId, p: DVec2) -> Pos2 {
    let frame = *s.document.sketch_of(id).unwrap().frame();
    let q = sketch_view::sketch_to_screen(s.camera(), &frame, VIEW, p).unwrap();
    pos2(q.x, q.y)
}

/// Umschließendes Fenster (links nach rechts) um das Skizzenrechteck `lo`..`hi`.
fn sketch_window(s: &AppState, id: FeatureId, lo: DVec2, hi: DVec2) -> (Pos2, Pos2) {
    let a = sketch_screen(s, id, lo);
    let b = sketch_screen(s, id, hi);
    (
        pos2(a.x.min(b.x), a.y.min(b.y)),
        pos2(a.x.max(b.x), a.y.max(b.y)),
    )
}

#[test]
fn extrude_window_selects_enclosed_profiles() {
    let ctx = context();
    let (mut s, id) = two_rectangles();
    let mut dialog = CreateDialog::extrude_sketch(&s, id);
    let picked = |d: &CreateDialog| d.profile_choice().unwrap().1.to_vec();
    assert_eq!(picked(&dialog), Vec::<usize>::new());
    let mut time = 0.0;
    let mut run = |s: &mut AppState, d: &mut CreateDialog, mods, (from, to): (Pos2, Pos2)| {
        let mut f = |m: Modifiers, e: Vec<Event>| {
            time += 1.0 / 60.0;
            ctx.run_ui(raw(time, m, e), |ui| {
                viewport::show_in(ui, s, None);
                d.show(ui.ctx(), s);
            })
            .drop_without_applying_deltas();
        };
        drag(&mut f, mods, from, to);
    };
    let a = sketch_window(&s, id, DVec2::new(-63.0, -3.0), DVec2::new(-47.0, 13.0));
    let b = sketch_window(&s, id, DVec2::new(-43.0, -3.0), DVec2::new(-27.0, 13.0));
    let both = sketch_window(&s, id, DVec2::new(-63.0, -3.0), DVec2::new(-27.0, 13.0));
    // Ein Fenster nur halb über A: umschließt nichts.
    let half = sketch_window(&s, id, DVec2::new(-63.0, -3.0), DVec2::new(-55.0, 13.0));
    run(&mut s, &mut dialog, NONE, half);
    assert_eq!(picked(&dialog), Vec::<usize>::new(), "A nicht umschlossen");
    run(&mut s, &mut dialog, NONE, a);
    assert_eq!(picked(&dialog), vec![0], "A umschlossen");
    run(&mut s, &mut dialog, SHIFT, b);
    assert_eq!(picked(&dialog), vec![0, 1], "Umschalt: B dazu");
    run(&mut s, &mut dialog, CTRL, both);
    assert_eq!(
        picked(&dialog),
        Vec::<usize>::new(),
        "Strg: beide umgeschaltet"
    );
    run(&mut s, &mut dialog, NONE, b);
    assert_eq!(picked(&dialog), vec![1], "ohne Taste: ersetzt");
    // Kreuzungsfenster (rechts nach links) halb über A wählt A.
    run(&mut s, &mut dialog, NONE, (half.1, half.0));
    assert_eq!(picked(&dialog), vec![0], "Kreuzung");
    assert!(s.primary_pick().is_none(), "keine Körperauswahl");
    assert!(s.selection.is_empty());
}

#[test]
fn field_window_mode_is_kept_for_the_dialog() {
    // Die Lieferung an ein Klickfeld trägt den Modus; das Fenster des Dialogs wendet ihn an.
    let mut s = model();
    s.com_pick = Some(ComPick::default());
    s.deliver_window(FieldKind::Bodies, vec![Pick::Body(0)], SelectMode::Add);
    assert_eq!(
        s.com_pick.as_ref().unwrap().window,
        Some((vec![0], SelectMode::Add))
    );
    assert!(s.selection.is_empty());
}

/// Die Analysefenster mit Feld „Körper“ (Krümmungskarte, Minimalradius, Entformschräge,
/// Zugänglichkeit) holen das Fenster über `sync_body_pick` ab und wenden den Modus an.
#[test]
fn analysis_body_field_applies_the_window_mode() {
    fn slot(s: &mut AppState) -> &mut Option<ComPick> {
        &mut s.draft_pick
    }
    let mut s = model();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let key = |s: &AppState, i: usize| s.document.body_key(s.bodies[i].source);
    let (k0, k1) = (key(&s, 0), key(&s, 1));
    let mut bodies = vec![k0];
    s.draft_pick = Some(ComPick::default());
    assert_eq!(s.active_multi_field(), Some(FieldKind::Bodies));
    let deliver = |s: &mut AppState, found: Vec<Pick>, mode, bodies: &mut Vec<BodyKey>| {
        s.deliver_window(FieldKind::Bodies, found, mode);
        planora_app::inspect_windows::sync_body_pick(s, slot, bodies);
    };
    deliver(&mut s, vec![Pick::Body(1)], SelectMode::Add, &mut bodies);
    assert_eq!(bodies, vec![k0, k1], "Umschalt");
    deliver(
        &mut s,
        vec![Pick::Body(0), Pick::Body(1)],
        SelectMode::Toggle,
        &mut bodies,
    );
    assert_eq!(bodies, Vec::<BodyKey>::new(), "Strg");
    deliver(
        &mut s,
        vec![Pick::Body(1)],
        SelectMode::Replace,
        &mut bodies,
    );
    assert_eq!(bodies, vec![k1], "ersetzt");
    assert_eq!(s.draft_pick.as_ref().unwrap().chosen, vec![1]);
    // Ein Fenster einer anderen Art erreicht das Feld nicht.
    s.deliver_window(FieldKind::Edges, vec![], SelectMode::Replace);
    assert_eq!(s.draft_pick.as_ref().unwrap().window, None);
}

// ---- Nacharbeit aus der Abschlussprüfung ------------------------------------------------------

/// Abschlussprüfung Important 6: Ein Fenster ohne Treffer ändert ein Dialogfeld nicht, in
/// keinem Modus (ein verwackelter Klick ins Leere löscht keine markierten Kanten).
#[test]
fn empty_window_keeps_marked_edges() {
    let mut view = View::new();
    let mut s = model();
    s.edge_picking = true;
    let all = edges_of(&window_select::find(
        &s,
        s.camera(),
        VIEW,
        &Region::Rect {
            a: Vec2::new(5.0, 5.0),
            b: Vec2::new(1700.0, 1075.0),
        },
        &FieldKind::Edges.filter(),
    ));
    s.toggle_edge_mark(all[0]);
    let before = s.marked_edges.clone();
    assert!(!before.is_empty());
    let (a, b) = (pos2(5.0, 5.0), pos2(60.0, 60.0));
    let region = Region::Rect { a: v(a), b: v(b) };
    assert!(
        window_select::find(&s, s.camera(), VIEW, &region, &FieldKind::Edges.filter()).is_empty(),
        "leere Ecke"
    );
    view.frame(&mut s, NONE, vec![]);
    for mods in [NONE, SHIFT, CTRL] {
        view.drag(&mut s, mods, a, b);
        assert_eq!(s.marked_edges, before, "{mods:?}: Markierung bleibt");
    }
}

/// Wie [`empty_window_keeps_marked_edges`] für ein Körperfeld und die Profilwahl: Ein leeres
/// Ergebnis erreicht den Dialog gar nicht.
#[test]
fn empty_window_keeps_body_and_profile_fields() {
    fn slot(s: &mut AppState) -> &mut Option<ComPick> {
        &mut s.draft_pick
    }
    let mut s = model();
    let k0 = s.document.body_key(s.bodies[0].source);
    let mut bodies = vec![k0];
    s.draft_pick = Some(ComPick::default());
    for mode in [SelectMode::Replace, SelectMode::Add, SelectMode::Toggle] {
        s.deliver_window(FieldKind::Bodies, vec![], mode);
        assert_eq!(s.draft_pick.as_ref().unwrap().window, None, "{mode:?}");
        planora_app::inspect_windows::sync_body_pick(&mut s, slot, &mut bodies);
        assert_eq!(bodies, vec![k0], "{mode:?}: Feld bleibt");
        // Treffer nur außerhalb der Feldart (eine Ebene im Körperfeld) zählen wie keiner.
        s.deliver_window(
            FieldKind::Bodies,
            vec![Pick::OriginPlane(StandardPlane::XY)],
            mode,
        );
        assert_eq!(s.draft_pick.as_ref().unwrap().window, None, "{mode:?}");
    }
    // Profilwahl beim Extrudieren: A gewählt, ein Fenster halb über A (umschließt nichts).
    let ctx = context();
    let (mut s, id) = two_rectangles();
    let mut dialog = CreateDialog::extrude_sketch(&s, id);
    let picked = |d: &CreateDialog| d.profile_choice().unwrap().1.to_vec();
    let mut time = 0.0;
    let mut run = |s: &mut AppState, d: &mut CreateDialog, mods, (from, to): (Pos2, Pos2)| {
        let mut f = |m: Modifiers, e: Vec<Event>| {
            time += 1.0 / 60.0;
            ctx.run_ui(raw(time, m, e), |ui| {
                viewport::show_in(ui, s, None);
                d.show(ui.ctx(), s);
            })
            .drop_without_applying_deltas();
        };
        drag(&mut f, mods, from, to);
    };
    let a = sketch_window(&s, id, DVec2::new(-63.0, -3.0), DVec2::new(-47.0, 13.0));
    let half = sketch_window(&s, id, DVec2::new(-63.0, -3.0), DVec2::new(-55.0, 13.0));
    run(&mut s, &mut dialog, NONE, a);
    assert_eq!(picked(&dialog), vec![0], "A umschlossen");
    for mods in [NONE, SHIFT, CTRL] {
        run(&mut s, &mut dialog, mods, half);
        assert_eq!(picked(&dialog), vec![0], "{mods:?}: Profil A bleibt");
    }
}

/// Handtest-Befund 2: Verrunden mit Tangentenkette, Fenster nur um den Quader (der Zylinder ragt
/// hinein): Markiert werden die neun sichtbaren Quaderkanten, nicht die drei an der verdeckten
/// hinteren unteren Ecke (0, 30, 0).
#[test]
fn fillet_window_marks_only_visible_box_edges() {
    let mut view = View::new();
    let mut s = AppState::new();
    s.create_box(DVec3::new(40.0, 30.0, 20.0)).unwrap();
    s.create_cylinder(15.0, 30.0).unwrap();
    s.camera_mut().set_viewport(W, H);
    s.camera_mut().home();
    s.frame_all();
    s.fit_pending = false;
    s.edge_picking = true;
    s.chain_marking = true;
    let (a, b) = around(
        &s,
        &corners(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)),
        10.0,
    );
    view.frame(&mut s, NONE, vec![]);
    view.drag(&mut s, NONE, a, b);
    assert_eq!(s.marked_edges.len(), 9, "{:?}", s.marked_edges);
    let m = &s.bodies[0].mesh;
    for e in &s.marked_edges {
        assert_eq!(e.body, 0);
        let l = m.edge_lines.iter().find(|l| l.edge == e.edge).unwrap();
        let hidden = DVec3::new(0.0, 30.0, 0.0);
        assert!(
            l.points[0].distance(hidden) > 1e-6 && l.points.last().unwrap().distance(hidden) > 1e-6,
            "Kante an der verdeckten Ecke markiert: {e:?}"
        );
    }
}
