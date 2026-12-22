//! Auswählbar/Nicht auswählbar (TP 8 Etappe 3, Spec §8): Ein gesperrter Körper lässt sich in der
//! Ansicht nicht anklicken, Klicks gehen auf das Nächste dahinter; Fenster, Malen und Wahlfelder
//! der Dialoge übergehen ihn. Im Browser und über Auswahlsätze bleibt er wählbar; sein Symbol
//! trägt ein Sperrzeichen. Leinwände benutzen ihren eigenen Schalter. Ein Rückgängig-Schritt.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use glam::{Vec2, Vec3};
use planora_app::browser;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::icons::{self, Icon};
use planora_app::keymap::Action;
use planora_app::select_filter::SelectFilter;
use planora_app::selection::SelectMode;
use planora_app::state::AppState;
use planora_app::window_select::{self, Region};
use planora_app::workspace::Workspace;
use planora_feature::{CanvasBase, CanvasFeature, CanvasImage, FeatureId, FeatureKind, ImageId};
use planora_feature::{SketchPlane, StandardPlane};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const CENTER: Vec2 = Vec2::new(960.0, 540.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-selectable");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Zwei Quader (Kante 20) hintereinander: Körper 0 bei x 0..20, Körper 1 bei x 40..60; das Auge
/// liegt auf der +x-Seite und blickt nach −x, Körper 1 verdeckt also Körper 0 ganz.
fn in_line(s: &mut AppState) {
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let x = s.bodies[1].bounds.0.x;
    s.move_body(1, DVec3::new(40.0 - x, 0.0, 0.0)).unwrap();
    let y = s.bodies[0].bounds.0.y;
    let z = s.bodies[0].bounds.0.z;
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(30.0, (y + 10.0) as f32, (z + 10.0) as f32),
        200.0,
        0.0,
        0.0,
    );
    cam.set_viewport(VIEW.x, VIEW.y);
    *s.camera_mut() = cam;
}

fn body_of(p: Option<Pick>) -> Option<usize> {
    match p? {
        Pick::Face(f) => Some(f.body),
        Pick::Edge(e) => Some(e.body),
        Pick::Vertex { body, .. } | Pick::Body(body) => Some(body),
        _ => None,
    }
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

#[test]
fn locked_body_click_goes_through_to_body_behind() {
    let mut s = AppState::new();
    in_line(&mut s);
    assert_eq!(
        body_of(s.pick(CENTER, VIEW)),
        Some(1),
        "vorn liegt Körper 1"
    );
    assert!(!s.is_pick_locked(&Pick::Body(1)));
    s.toggle_selectable(&[Pick::Body(1)]);
    assert!(s.is_pick_locked(&Pick::Body(1)));
    assert!(!s.is_pick_locked(&Pick::Body(0)));
    // Der Klick geht durch den gesperrten Körper auf den dahinter.
    assert_eq!(body_of(s.pick(CENTER, VIEW)), Some(0));
    assert_eq!(body_of(s.select_pick_at(CENTER, VIEW)), Some(0));
    // Hover: der gesperrte Körper leuchtet nicht auf.
    s.toggle_selectable(&[Pick::Body(0)]);
    assert_eq!(s.pick(CENTER, VIEW), None, "beide gesperrt: nichts");
    assert_eq!(s.select_pick_at(CENTER, VIEW), None);
    // Entsperren: wieder vorn.
    s.toggle_selectable(&[Pick::Body(0), Pick::Body(1)]);
    assert_eq!(body_of(s.pick(CENTER, VIEW)), Some(1));
}

#[test]
fn locked_body_not_in_window_or_paint_selection() {
    let mut s = AppState::new();
    in_line(&mut s);
    // Körper 0 seitlich daneben, damit beide im Bild sind.
    let filter = SelectFilter {
        through: true,
        ..SelectFilter::default()
    };
    let huge = Region::Rect {
        a: Vec2::splat(-1.0e6),
        b: Vec2::splat(1.0e6),
    };
    let crossing = Region::Rect {
        a: Vec2::new(1.0e6, -1.0e6),
        b: Vec2::new(-1.0e6, 1.0e6),
    };
    let find =
        |s: &AppState, r: &Region, f: &SelectFilter| window_select::find(s, s.camera(), VIEW, r, f);
    let got = find(&s, &huge, &filter);
    assert!(got.contains(&Pick::Body(1)), "{got:?}");
    s.toggle_selectable(&[Pick::Body(1)]);
    for r in [&huge, &crossing] {
        let got = find(&s, r, &filter);
        assert!(!got.contains(&Pick::Body(1)), "{got:?}");
        assert!(got.contains(&Pick::Body(0)), "{got:?}");
    }
    // Ohne „Durch alles wählen“ verdeckt der gesperrte Körper nichts: Klicks gehen hindurch.
    let got = find(&s, &crossing, &SelectFilter::default());
    assert!(got.contains(&Pick::Body(0)), "{got:?}");
    // Flächen, Kanten und Ecken des gesperrten Körpers fehlen auch.
    let faces = SelectFilter {
        bodies: false,
        body_faces: true,
        body_edges: true,
        body_vertices: true,
        through: true,
        ..SelectFilter::default()
    };
    let got = find(&s, &crossing, &faces);
    assert!(!got.is_empty());
    assert!(got.iter().all(|p| body_of(Some(*p)) != Some(1)), "{got:?}");
    // Malen nimmt je Stelle, was ein Klick nähme.
    assert_eq!(body_of(s.select_pick_at(CENTER, VIEW)), Some(0));
}

#[test]
fn locked_body_selectable_from_browser_and_set() {
    let mut s = AppState::new();
    in_line(&mut s);
    s.set_selection(Some(Pick::Body(1)));
    let set = s.create_selection_set().unwrap();
    s.set_selection(None);
    s.toggle_selectable(&[Pick::Body(1)]);
    // Browser: Klick auf die Zeile wählt den Körper.
    s.select_single_body(Some(1));
    assert_eq!(s.chosen_body(), Some(1));
    s.select_single_body(None);
    // Auswahlsatz: wählt den gesperrten Körper.
    s.select_set(set, SelectMode::Replace);
    assert!(
        s.selection.items().contains(&Pick::Body(1)),
        "{:?}",
        s.selection.items()
    );
    // Gesperrt bleibt gesperrt.
    assert!(s.is_pick_locked(&Pick::Body(1)));
}

#[test]
fn face_toggle_locks_its_body() {
    let mut s = AppState::new();
    in_line(&mut s);
    let Some(face @ Pick::Face(_)) = s.pick(CENTER, VIEW) else {
        panic!("Fläche erwartet");
    };
    s.toggle_selectable(&[face]);
    let key = s.document.body_key(s.bodies[1].source);
    assert!(s.document.visibility().locked.bodies.contains(&key));
    assert!(
        s.is_pick_locked(&face),
        "die Fläche gehört zum gesperrten Körper"
    );
    // Konstruktionsobjekte und Skizzen über `locked.features`, Grundebenen nie.
    let sk = sketch(&mut s);
    let curve = s.document.sketch_of(sk).unwrap().curves().next().unwrap().0;
    s.toggle_selectable(&[Pick::SketchCurve { sketch: sk, curve }]);
    assert!(s.document.visibility().locked.features.contains(&sk));
    let before = s.document.visibility().clone();
    s.toggle_selectable(&[Pick::OriginPlane(StandardPlane::XY)]);
    assert_eq!(
        s.document.visibility(),
        &before,
        "Grundebenen lassen sich nicht sperren"
    );
    assert!(!s.is_pick_locked(&Pick::OriginPlane(StandardPlane::XY)));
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

    fn row(&mut self, name: &str) -> Rect {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
    }

    /// Sperrzeichen im Rechteck `r`?
    fn lock_in(seen: &[common::Seen], r: Rect) -> bool {
        let lock = icons::glyph(Icon::Lock).to_string();
        seen.iter()
            .any(|x| x.text == lock && r.expand(4.0).contains(x.rect.center()))
    }
}

#[test]
fn browser_shows_lock_mark() {
    let mut s = AppState::new();
    in_line(&mut s);
    s.tree_folders.set_open(browser::Folder::Bodies, true);
    let a = s.bodies[0].name.clone();
    let b = s.bodies[1].name.clone();
    let mut t = Tree::new();
    let seen = t.settle(&mut s);
    let (ra, rb) = (t.row(&a), t.row(&b));
    assert!(!Tree::lock_in(&seen, ra) && !Tree::lock_in(&seen, rb));
    // Kontextmenü der Zeile: „Auswählbar/Nicht auswählbar“ in der Gruppe mit „Isolieren“.
    let label = tr!("action-toggle-selectable");
    let seen = t.button(
        &mut s,
        rb.center() + vec2(40.0, 0.0),
        PointerButton::Secondary,
    );
    let entry = common::find(&seen, &label).unwrap_or_else(|| panic!("{}", common::join(&seen)));
    let iso = common::find(&seen, &tr!("action-isolate")).expect("Isolieren");
    assert!(
        entry.rect.top() > iso.rect.top(),
        "direkt unter „Isolieren“"
    );
    let at = entry.rect.center();
    t.button(&mut s, at, PointerButton::Primary);
    assert!(s.is_pick_locked(&Pick::Body(1)));
    let seen = t.settle(&mut s);
    assert!(Tree::lock_in(&seen, t.row(&b)), "gesperrt: Sperrzeichen");
    assert!(!Tree::lock_in(&seen, t.row(&a)));
    // Noch einmal: wieder auswählbar, das Zeichen verschwindet.
    let seen = t.button(
        &mut s,
        rb.center() + vec2(40.0, 0.0),
        PointerButton::Secondary,
    );
    let at = common::find(&seen, &label).unwrap().rect.center();
    t.button(&mut s, at, PointerButton::Primary);
    assert!(!s.is_pick_locked(&Pick::Body(1)));
    let seen = t.settle(&mut s);
    assert!(!Tree::lock_in(&seen, t.row(&b)));
}

fn canvas(s: &mut AppState) -> FeatureId {
    let bytes: std::sync::Arc<[u8]> = vec![1u8, 2, 3, 4].into();
    let img = CanvasImage {
        hash: planora_feature::canvas::image_hash(&bytes),
        bytes,
        format: planora_exchange::ImageFormat::Png,
        width: 10,
        height: 10,
    };
    let f = CanvasFeature::new(ImageId(0), CanvasBase::Standard(StandardPlane::XY));
    s.insert_canvas(img, f).unwrap()
}

fn canvas_selectable(s: &AppState, id: FeatureId) -> bool {
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Canvas(c) => c.selectable,
        k => panic!("keine Leinwand: {k:?}"),
    }
}

#[test]
fn canvas_toggle_uses_its_own_flag() {
    let mut w = ws();
    let id = canvas(&mut w.active_tab_mut().state);
    w.observe_history(false);
    let s = &mut w.active_tab_mut().state;
    assert!(canvas_selectable(s, id));
    assert!(!s.is_pick_locked(&Pick::Canvas(id)));
    s.toggle_selectable(&[Pick::Canvas(id)]);
    assert!(!canvas_selectable(s, id));
    assert!(s.is_pick_locked(&Pick::Canvas(id)));
    assert!(
        s.document.visibility().locked.is_empty(),
        "kein Eintrag in locked"
    );
    w.observe_history(false);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some(tr!("action-toggle-selectable").as_str())
    );
    w.active_tab_mut().undo().unwrap();
    assert!(canvas_selectable(&w.active_tab().state, id));
}

#[test]
fn toggle_is_one_undo_step() {
    let mut w = ws();
    {
        let s = &mut w.active_tab_mut().state;
        in_line(s);
        s.select_single_body(None);
    }
    w.observe_history(false);
    let why = availability(&w, Action::ToggleSelectable).expect_err("ohne Auswahl grau");
    assert_eq!(why, commands::need_selection());
    w.active_tab_mut().state.select_single_body(Some(1));
    assert!(availability(&w, Action::ToggleSelectable).is_ok());
    let before = w.active_tab().state.snapshot();
    commands::run_action_from(&mut w, Action::ToggleSelectable, Origin::Menu);
    w.observe_history(false);
    assert!(w.active_tab().state.is_pick_locked(&Pick::Body(1)));
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Auswählbar/Nicht auswählbar")
    );
    // Modell unverändert, nur die Ansicht.
    assert!(before.same_model(&w.active_tab().state.snapshot()));
    w.active_tab_mut().undo().unwrap();
    assert!(!w.active_tab().state.is_pick_locked(&Pick::Body(1)));
    assert_eq!(
        w.active_tab().state.document.visibility(),
        &before.visibility
    );
    w.active_tab_mut().redo().unwrap();
    assert!(w.active_tab().state.is_pick_locked(&Pick::Body(1)));
}

#[test]
fn locked_body_not_offered_in_dialog_pick_field() {
    let mut s = AppState::new();
    in_line(&mut s);
    // Fenster „Verrunden“: Die Ansicht wählt Kanten für sein Feld.
    s.edge_picking = true;
    let hit = |s: &AppState| match s.select_click_at(CENTER, VIEW) {
        Some(planora_app::plane_dialog::PlaneClick::View(p)) => body_of(Some(p)),
        _ => None,
    };
    assert_eq!(hit(&s), Some(1));
    s.toggle_selectable(&[Pick::Body(1)]);
    assert_eq!(hit(&s), Some(0), "das Feld bekommt den Körper dahinter");
    // Kanten des gesperrten Körpers sind auch am Rand nicht zu haben.
    let (lo, hi) = s.bodies[1].bounds;
    let corner = s
        .camera()
        .project(
            Vec3::new(hi.x as f32, lo.y as f32, (lo.z + hi.z) as f32 * 0.5),
            VIEW,
        )
        .unwrap();
    let edge = s.pick_with(corner, VIEW, planora_app::state::PickFilter::GEOMETRY);
    assert_ne!(body_of(edge), Some(1), "{edge:?}");
}

/// Fix-Runde 1, I1: Der Fang beim Zeichnen in 3D nimmt keine Ecken gesperrter Körper, auch
/// wenn die Sperre bei offener Skizze kommt.
#[test]
fn locked_body_vertices_are_not_snapped() {
    let vertices = |s: &mut AppState| s.session_sketch_mut().unwrap().0.body_vertices.len();
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.refresh();
    s.toggle_selectable(&[Pick::Body(0)]);
    let i = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(i).unwrap();
    let (se, sk) = s.session_sketch_mut().unwrap();
    se.set_three_d(sk, true);
    assert_eq!(vertices(&mut s), 0, "gesperrt: keine Ecke zu fangen");
    // Freigeben bei offener Skizze: Die acht Ecken fangen wieder.
    s.toggle_selectable(&[Pick::Body(0)]);
    assert_eq!(vertices(&mut s), 8);
    s.toggle_selectable(&[Pick::Body(0)]);
    assert_eq!(vertices(&mut s), 0);
}

/// Fix-Runde 1, I2: Ein gesperrter Körper verdeckt für die Wahl nichts. Eine Skizzenkurve hinter
/// ihm ist per Klick und Hover zu haben, hinter einem freien Körper nicht.
#[test]
fn sketch_behind_locked_body_is_pickable() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let x = s.bodies[0].bounds.0.x;
    s.move_body(0, DVec3::new(40.0 - x, 0.0, 0.0)).unwrap();
    let (lo, hi) = s.bodies[0].bounds;
    let mid = (lo + hi) * 0.5;
    // Skizze auf YZ (x = 0), ganz hinter dem Quader (Blick von +x).
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::YZ))
        .unwrap();
    let frame = *s.document.sketch_of(id).unwrap().frame();
    let c = frame.to_local(DVec3::new(0.0, mid.y, mid.z));
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(
            DVec2::new(c.x - 3.0, c.y - 3.0),
            DVec2::new(c.x + 3.0, c.y + 3.0),
        )
        .unwrap();
    s.close_sketch();
    let mut cam =
        OrbitCamera::from_yaw_pitch(Vec3::new(30.0, mid.y as f32, mid.z as f32), 200.0, 0.0, 0.0);
    cam.set_viewport(VIEW.x, VIEW.y);
    *s.camera_mut() = cam;
    // Mitte der linken Rechteckseite auf dem Bildschirm.
    let on_curve = frame.point(c.x - 3.0, c.y, 0.0);
    let at = s
        .camera()
        .project(on_curve.as_vec3(), VIEW)
        .expect("vor der Kamera");
    let is_curve =
        |p: Option<Pick>| matches!(p, Some(Pick::SketchCurve { sketch, .. }) if sketch == id);
    let hover = |s: &AppState| match s.select_click_at(at, VIEW) {
        Some(planora_app::plane_dialog::PlaneClick::View(p)) => Some(p),
        _ => None,
    };
    assert!(
        !is_curve(s.pick(at, VIEW)),
        "verdeckt: {:?}",
        s.pick(at, VIEW)
    );
    assert!(!is_curve(hover(&s)));
    s.toggle_selectable(&[Pick::Body(0)]);
    assert!(is_curve(s.pick(at, VIEW)), "{:?}", s.pick(at, VIEW));
    assert!(is_curve(hover(&s)), "{:?}", hover(&s));
}

/// Fix-Runde 1, I3: Leinwand und Körper zusammen. Bei offener Skizze ändert sich nichts (mit
/// Meldung); sonst beides in einem Rückgängig-Schritt.
#[test]
fn mixed_canvas_and_body_all_or_nothing_one_step() {
    let mut w = ws();
    let id = {
        let s = &mut w.active_tab_mut().state;
        s.create_box(DVec3::splat(10.0)).unwrap();
        canvas(s)
    };
    w.observe_history(false);
    let targets = [Pick::Canvas(id), Pick::Body(0)];
    // Offene Skizze: nichts geschaltet, Meldung.
    {
        let s = &mut w.active_tab_mut().state;
        let sk = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
            .unwrap();
        s.open_sketch(sk).unwrap();
        s.message = None;
        let before = s.document.visibility().clone();
        s.toggle_selectable(&targets);
        assert!(canvas_selectable(s, id), "Leinwand unverändert");
        assert_eq!(s.document.visibility(), &before, "Körper nicht gesperrt");
        assert!(s.message.is_some(), "Meldung");
        s.close_sketch();
    }
    w.observe_history(false);
    let label_before = w.active_tab().undo_label();
    // Ohne offene Skizze: beides, ein Schritt.
    w.active_tab_mut().state.toggle_selectable(&targets);
    w.observe_history(false);
    {
        let s = &w.active_tab().state;
        assert!(!canvas_selectable(s, id));
        assert!(s.is_pick_locked(&Pick::Body(0)));
    }
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Auswählbar/Nicht auswählbar")
    );
    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert!(
        canvas_selectable(s, id),
        "ein Rückgängig stellt die Leinwand zurück"
    );
    assert!(!s.is_pick_locked(&Pick::Body(0)), "und den Körper");
    assert_eq!(w.active_tab().undo_label(), label_before);
}
