//! TP 10 Paket 3, Task 8 (P3-9): Rückgängig bei offenem Analyse-Fenster. Strg+Z läuft, während
//! eines der sieben Analyse-Fenster offen ist. Verschwindet dabei die bearbeitete Analyse, bleibt
//! das Fenster mit seinen Eingaben offen, bearbeitet nichts mehr (OK legt neu an) und sagt es in
//! einer Hinweiszeile. Die Vorschau folgt dem Dokumentstand.
//!
//! Echte Bilder der ganzen App bei 1920 × 1080 und Tastenereignisse mit `Modifiers::COMMAND`
//! (wie `undo_keys.rs`).

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::state::AppState;
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{
    access_dialog, comb_dialog, curvature_map_dialog, draft_dialog, iso_dialog, min_radius_dialog,
    theme, zebra, zebra_dialog,
};
use planora_feature::planes::StdAxis;
use planora_feature::{
    AccessibilityDef, Analysis, CombAnalysisDef, CurvatureDef, DirectionRef, DraftDef, EdgeRef,
    IsocurveDef, MinRadiusDef, PullDirection, SketchPlane, StandardPlane, SurfaceTarget, ZebraDef,
};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

struct Seen {
    text: String,
    rect: Rect,
}

struct Frame {
    seen: Vec<Seen>,
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn all(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }

    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("{text:?} not visible: {:?}", self.all()))
    }
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    /// Ein Würfel 10 (Körper 0), Kamera schräg von oben.
    fn cube(prefix: &str) -> App {
        let root = common::temp_root(prefix);
        let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
        let cfg = common::temp_root(&format!("{prefix}-cfg"));
        std::fs::create_dir_all(&cfg).unwrap();
        ws.config_path = cfg.join("config.json");
        let tab = ws.active_tab_mut();
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        let s = a.state();
        *s.camera_mut() = OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(5.0, 5.0, 5.0),
            80.0,
            OrbitCamera::DEFAULT_YAW,
            1.0,
        );
        s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
        s.fit_pending = false;
        a.settle(2);
        a
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn t(&self) -> &DocTab {
        self.app.ws().active_tab()
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn st(&self) -> &AppState {
        &self.t().state
    }

    fn analyses(&self) -> Vec<Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn steps(&self) -> usize {
        self.t().history().undo_len()
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        let pause = events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        self.time += if pause { 1.0 } else { 0.05 };
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let mut seen = Vec::new();
        fn walk(shape: &Shape, out: &mut Vec<Seen>) {
            match shape {
                Shape::Vec(s) => s.iter().for_each(|x| walk(x, out)),
                Shape::Text(t) => out.push(Seen {
                    text: t.galley.text().to_string(),
                    rect: Rect::from_min_size(t.pos, t.galley.size()),
                }),
                _ => {}
            }
        }
        for c in &out.shapes {
            walk(&c.shape, &mut seen);
        }
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    fn click_text(&mut self, text: &str) {
        let at = self.settle(2).at(text);
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle(3);
    }

    /// Strg+Z über die Tastenkürzel (nicht `tab.undo()` direkt).
    fn undo_key(&mut self) -> Frame {
        self.frame(vec![key(Key::Z, Modifiers::COMMAND)]);
        self.settle(3)
    }

    /// Strg+Y über die Tastenkürzel.
    fn redo_key(&mut self) -> Frame {
        self.frame(vec![key(Key::Y, Modifiers::COMMAND)]);
        self.settle(3)
    }
}

/// Richtung +Z (Entformschräge, Zugänglichkeit).
fn up() -> DirectionRef {
    DirectionRef::Axis(StdAxis::Z)
}

/// Eines der sieben Analyse-Fenster, so weit der gemeinsame Ablauf es braucht.
struct Win {
    name: &'static str,
    /// Legt die Analyse auf Körper 0 (bzw. seiner ersten Kante) im Dokument an.
    add: fn(&mut AppState) -> u32,
    open_edit: fn(&mut Workspace, u32),
    /// `None`: Fenster zu; sonst die bearbeitete Analyse.
    editing: fn(&DocTab) -> Option<Option<u32>>,
    /// Ändert eine Eingabe des offenen Fensters.
    change: fn(&mut DocTab),
    /// Zeigt das Fenster die geänderte Eingabe?
    changed: fn(&DocTab) -> bool,
    /// Ist `a` eine Analyse dieser Art mit der geänderten Eingabe?
    stored_changed: fn(&Analysis) -> bool,
}

fn key0(s: &AppState) -> planora_drawing::BodyKey {
    s.document.body_key(s.bodies[0].source)
}

const CHANGED: u32 = 37;

const WINDOWS: [Win; 7] = [
    Win {
        name: "zebra",
        add: |s| s.document.add_zebra(ZebraDef::new(vec![key0(s)])),
        open_edit: zebra_dialog::open_edit,
        editing: |t| t.zebra_dialog.as_ref().map(|d| d.editing),
        change: |t| t.zebra_dialog.as_mut().unwrap().set_repetitions(7),
        changed: |t| t.zebra_dialog.as_ref().unwrap().def.repetitions == 7,
        stored_changed: |a| a.zebra().is_some_and(|d| d.repetitions == 7),
    },
    Win {
        name: "curvature",
        add: |s| s.document.add_curvature(CurvatureDef::new(vec![key0(s)])),
        open_edit: curvature_map_dialog::open_edit,
        editing: |t| t.curvature_map_dialog.as_ref().map(|d| d.editing),
        change: |t| t.curvature_map_dialog.as_mut().unwrap().def.opacity_pct = CHANGED,
        changed: |t| t.curvature_map_dialog.as_ref().unwrap().def.opacity_pct == CHANGED,
        stored_changed: |a| a.curvature().is_some_and(|d| d.opacity_pct == CHANGED),
    },
    Win {
        name: "min_radius",
        add: |s| s.document.add_min_radius(MinRadiusDef::new(vec![key0(s)])),
        open_edit: min_radius_dialog::open_edit,
        editing: |t| t.min_radius_dialog.as_ref().map(|d| d.editing),
        change: |t| t.min_radius_dialog.as_mut().unwrap().def.opacity_pct = CHANGED,
        changed: |t| t.min_radius_dialog.as_ref().unwrap().def.opacity_pct == CHANGED,
        stored_changed: |a| a.min_radius().is_some_and(|d| d.opacity_pct == CHANGED),
    },
    Win {
        name: "draft",
        add: |s| {
            let dir = PullDirection {
                reference: up(),
                flip: false,
            };
            s.document.add_draft(DraftDef::new(vec![key0(s)], dir))
        },
        open_edit: draft_dialog::open_edit,
        editing: |t| t.draft_dialog.as_ref().map(|d| d.editing),
        change: |t| t.draft_dialog.as_mut().unwrap().form.opacity_pct = CHANGED,
        changed: |t| t.draft_dialog.as_ref().unwrap().form.opacity_pct == CHANGED,
        stored_changed: |a| a.draft().is_some_and(|d| d.opacity_pct == CHANGED),
    },
    Win {
        name: "access",
        add: |s| {
            s.document
                .add_accessibility(AccessibilityDef::new(vec![key0(s)], up()))
        },
        open_edit: access_dialog::open_edit,
        editing: |t| t.access_dialog.as_ref().map(|d| d.editing),
        change: |t| t.access_dialog.as_mut().unwrap().form.opacity_pct = CHANGED,
        changed: |t| t.access_dialog.as_ref().unwrap().form.opacity_pct == CHANGED,
        stored_changed: |a| a.accessibility().is_some_and(|d| d.opacity_pct == CHANGED),
    },
    Win {
        name: "iso",
        add: |s| {
            let target = SurfaceTarget::Body(key0(s));
            s.document.add_isocurve(IsocurveDef::new(vec![target]))
        },
        open_edit: iso_dialog::open_edit,
        editing: |t| t.iso_dialog.as_ref().map(|d| d.editing),
        change: |t| t.iso_dialog.as_mut().unwrap().def.count = 7,
        changed: |t| t.iso_dialog.as_ref().unwrap().def.count == 7,
        stored_changed: |a| a.isocurve().is_some_and(|d| d.count == 7),
    },
    Win {
        name: "comb",
        add: |s| {
            let solid = &s.bodies[0].solid;
            let edge = solid.edges.iter().next().unwrap().0;
            let r = EdgeRef::from_edge(solid, edge, &s.kernel.tolerance).expect("edge ref");
            s.document.add_curvature_comb(CombAnalysisDef::new(vec![r]))
        },
        open_edit: comb_dialog::open_edit,
        editing: |t| t.comb_dialog.as_ref().map(|d| d.editing),
        change: |t| t.comb_dialog.as_mut().unwrap().def.comb.density = CHANGED,
        changed: |t| t.comb_dialog.as_ref().unwrap().def.comb.density == CHANGED,
        stored_changed: |a| {
            a.curvature_comb()
                .is_some_and(|d| d.comb.density == CHANGED)
        },
    },
];

/// Gemeinsamer Ablauf je Fenster: Analyse anlegen, zum Bearbeiten öffnen, eine Eingabe ändern,
/// Strg+Z nimmt das Anlegen zurück. Das Fenster bleibt mit der Eingabe offen, bearbeitet nichts
/// mehr und zeigt den Hinweis; OK legt genau eine Analyse mit der Eingabe an, in einem Schritt.
fn undo_keeps_window_and_inputs(w: &Win) {
    let mut a = App::cube(&format!("planora-analyse-undo-{}", w.name));
    let base = a.steps();
    let id = (w.add)(a.state());
    a.tab().observe_history(false);
    a.settle(2);
    assert_eq!(a.steps(), base + 1, "{}: adding is one step", w.name);
    (w.open_edit)(a.app.ws_mut(), id);
    a.settle(2);
    assert_eq!((w.editing)(a.t()), Some(Some(id)), "{}: editing", w.name);
    (w.change)(a.tab());
    a.settle(2);
    assert!((w.changed)(a.t()), "{}: input changed", w.name);

    let f = a.undo_key();
    assert!(
        a.analyses().is_empty(),
        "{}: undo removed the analysis",
        w.name
    );
    assert_eq!(a.steps(), base, "{}: one step undone", w.name);
    assert_eq!(
        (w.editing)(a.t()),
        Some(None),
        "{}: window open, edits nothing",
        w.name
    );
    assert!((w.changed)(a.t()), "{}: input kept", w.name);
    assert!(
        f.has(&tr("analysis-gone-recreate")),
        "{}: hint visible: {:?}",
        w.name,
        f.all()
    );

    a.click_text(&tr("analysis-ok"));
    assert_eq!((w.editing)(a.t()), None, "{}: OK closes", w.name);
    let list = a.analyses();
    assert_eq!(list.len(), 1, "{}: exactly one analysis", w.name);
    assert!(
        (w.stored_changed)(&list[0]),
        "{}: stored with the changed input",
        w.name
    );
    assert_eq!(a.steps(), base + 1, "{}: OK is one step", w.name);
    a.undo_key();
    assert!(a.analyses().is_empty(), "{}: one undo removes it", w.name);
}

#[test]
fn undo_removing_the_edited_analysis_keeps_window_and_inputs() {
    for w in &WINDOWS {
        undo_keeps_window_and_inputs(w);
    }
}

/// Wiederholen bei offenem Fenster: Die Analyse kommt zurück, das Fenster bearbeitet sie wieder
/// (Hinweis weg, Eingaben bleiben); OK legt keine zweite an, sondern speichert die Änderung.
#[test]
fn redo_after_undo_relinks_the_window() {
    for w in WINDOWS.iter() {
        let mut a = App::cube("planora-analyse-redo");
        let id = (w.add)(a.state());
        a.tab().observe_history(false);
        a.settle(2);
        (w.open_edit)(a.app.ws_mut(), id);
        a.settle(2);
        (w.change)(a.tab());
        a.undo_key();
        assert_eq!(
            (w.editing)(a.t()),
            Some(None),
            "{}: gone after undo",
            w.name
        );
        let f = a.redo_key();
        assert_eq!(a.analyses().len(), 1, "{}: redo brought it back", w.name);
        assert_eq!(
            (w.editing)(a.t()),
            Some(Some(id)),
            "{}: window edits it again",
            w.name
        );
        assert!(
            !f.has(&tr("analysis-gone-recreate")),
            "{}: hint gone",
            w.name
        );
        assert!((w.changed)(a.t()), "{}: input kept", w.name);
        a.click_text(&tr("analysis-ok"));
        assert_eq!(
            a.analyses().len(),
            1,
            "{}: OK creates no second analysis",
            w.name
        );
        assert!(
            (w.stored_changed)(&a.analyses()[0]),
            "{}: OK stores the edit",
            w.name
        );
    }
}

/// Neues Zebra-Fenster auf dem Würfel und einem extrudierten Körper; Strg+Z nimmt die
/// Extrusion zurück. Das Fenster bleibt mit seinen Eingaben offen, die Vorschau zeigt den neuen
/// Körperstand des Dokuments.
#[test]
fn undo_with_new_analysis_window_keeps_inputs_and_preview_follows() {
    let mut a = App::cube("planora-analyse-undo-vorschau");
    let s = a.state();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(40.0, 0.0), DVec2::new(50.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.extrude_sketch(sk, 0, 10.0).unwrap();
    a.tab().observe_history(false);
    a.settle(3);
    assert_eq!(a.st().bodies.len(), 2);
    let keys: Vec<_> = (0..2)
        .map(|i| a.st().document.body_key(a.st().bodies[i].source))
        .collect();
    a.state().set_body_selection(vec![0, 1]);
    zebra_dialog::open(a.app.ws_mut());
    a.settle(2);
    a.tab().zebra_dialog.as_mut().unwrap().set_repetitions(7);
    a.settle(3);
    assert_eq!(
        zebra::draw(a.st(), a.st().camera()).unwrap().data.bodies,
        vec![0, 1]
    );

    a.undo_key();
    assert_eq!(a.st().bodies.len(), 1, "undo removed the extrusion");
    let d = a.t().zebra_dialog.clone().expect("window stays open");
    assert_eq!(d.editing, None);
    assert_eq!(d.def.repetitions, 7, "inputs kept");
    assert_eq!(d.def.bodies, keys, "the field keeps both entries");
    // Die Vorschau ist neu gebaut: nur noch der Würfel, mit seinem Stand im Dokument.
    let draw = zebra::draw(a.st(), a.st().camera()).expect("preview drawn");
    assert_eq!(draw.data.bodies, vec![0]);
    let (lo, hi) = a.st().bodies[0].bounds;
    for v in &draw.data.vertices {
        let p = DVec3::new(
            f64::from(v.position[0]),
            f64::from(v.position[1]),
            f64::from(v.position[2]),
        );
        assert!(
            p.cmpge(lo - DVec3::splat(1e-3)).all() && p.cmple(hi + DVec3::splat(1e-3)).all(),
            "preview vertex {p:?} outside the cube {lo:?}..{hi:?}"
        );
    }
    let f = a.settle(2);
    assert!(f.has(&tr("analysis-body-gone")), "{:?}", f.all());
}
