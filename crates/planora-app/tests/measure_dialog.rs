//! Messen (10a), Task 6: Fenster „Messen“, Menü „Prüfen“, Taste I und die Rechnung im
//! Hintergrund. Echte Klicks und Tasten bei 1920 × 1080: teils mit der ganzen App (Menü, Taste,
//! alte Version, Schließen, gemerkte Einstellungen), teils mit `Workspace`, Fenster und Ansicht in
//! einem Bild (Klicks ins Modell).

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::icons::{self, Icon};
use planora_app::keymap::Action;
use planora_app::measure_dialog::{self, MeasureDialog};
use planora_app::measure_target::MeasureTarget;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_exchange::ExchangeMesh;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

struct Seen {
    text: String,
    rect: Rect,
}

fn texts(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &Shape, v: &mut Vec<Seen>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, v)),
            Shape::Text(t) => v.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut v);
    }
    v
}

/// Zahl der Kreisumrisse eines Bilds (Fangsymbole „Mitte“ sind Kreise).
fn circles(out: &egui::FullOutput) -> usize {
    fn walk(shape: &Shape) -> usize {
        match shape {
            Shape::Vec(s) => s.iter().map(walk).sum(),
            Shape::Circle(_) => 1,
            _ => 0,
        }
    }
    out.shapes.iter().map(|c| walk(&c.shape)).sum()
}

fn copied(out: &egui::FullOutput) -> Vec<String> {
    out.platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn key(k: Key) -> Vec<Event> {
    vec![Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

fn temp_config(prefix: &str) -> std::path::PathBuf {
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    cfg.join("config.json")
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    ws.config_path = temp_config(prefix);
    ws
}

/// Würfel 10 bei x = 0 und x = 25 (Abstand der Deckflächen 15), dazu optional ein dritter bei
/// x = 45. Jeder Schritt wird ein eigener Rückgängig-Schritt.
fn cubes(ws: &mut Workspace, three: bool) {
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
    if three {
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        let x = tab.state.bodies[2].bounds.0.x;
        tab.state
            .move_body(2, DVec3::new(45.0 - x, 0.0, 0.0))
            .unwrap();
        tab.observe_history(false);
    }
    aim(&mut tab.state);
}

/// Kamera schräg von oben; die Würfel liegen links vom mittigen Fenster.
fn aim(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn screen(s: &AppState, p: DVec3) -> Pos2 {
    let v = s
        .camera()
        .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
        .expect("im Bild");
    pos2(v.x, v.y)
}

/// Mitte der Deckfläche des Würfels bei `x0`.
fn top(x0: f64) -> DVec3 {
    DVec3::new(x0 + 5.0, 5.0, 10.0)
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (ohne den Rest der App)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
    /// Gehaltene Tasten (Strg, Umschalt) in jedem Bild.
    mods: Modifiers,
}

struct Frame {
    seen: Vec<Seen>,
    copied: Vec<String>,
    circles: usize,
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| {
                let all: Vec<&str> = self.seen.iter().map(|s| s.text.as_str()).collect();
                panic!("„{text}“ nicht sichtbar: {all:?}")
            })
    }
}

impl Rig {
    fn new(prefix: &str, three: bool) -> Rig {
        let mut ws = workspace(prefix);
        cubes(&mut ws, three);
        Rig::with(ws)
    }

    fn with(mut ws: Workspace) -> Rig {
        commands::run_action(&mut ws, Action::Measure);
        assert!(ws.active_tab().measure_dialog.is_some(), "Fenster offen");
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig {
            ctx,
            ws,
            time: 0.0,
            mods: Modifiers::NONE,
        }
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

    fn frame(&mut self, mut events: Vec<Event>) -> Frame {
        self.time += 0.05;
        if self.mods != Modifiers::NONE {
            events.insert(0, Event::ModifiersChanged(self.mods));
        }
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
        let f = Frame {
            seen: texts(&out),
            copied: copied(&out),
            circles: circles(&out),
        };
        out.drop_without_applying_deltas();
        f
    }

    fn click(&mut self, at: Pos2) -> Frame {
        let mods = self.mods;
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: mods,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        let f = self.frame(vec![ev(false)]);
        self.frame(vec![]);
        f
    }

    fn click_model(&mut self, p: DVec3) {
        let at = screen(&self.ws.active_tab().state, p);
        assert!(at.x < 700.0, "{at:?} nicht neben dem Fenster");
        self.click(at);
    }

    /// Klick nahe `p` an einer Stelle, an der der Zeiger `want` trifft (die Vorschau eines
    /// Netz-Körpers zeigt nur jedes n-te Dreieck; zwischen ihnen trifft der Zeiger nichts).
    fn click_model_where(&mut self, p: DVec3, want: impl Fn(&MeasureTarget) -> bool) {
        let c = screen(&self.ws.active_tab().state, p);
        for dy in -6..=6 {
            for dx in -6..=6 {
                let at = c + vec2(dx as f32, dy as f32);
                self.frame(vec![Event::PointerMoved(at)]);
                let hover = self.state().measure_pick.and_then(|m| m.hover);
                if hover.as_ref().is_some_and(&want) {
                    self.click(at);
                    return;
                }
            }
        }
        panic!("nichts Passendes nahe {c:?}");
    }
    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.frame(vec![]).at(text);
        self.click(at)
    }

    /// Bilder, bis die Rechnung fertig ist.
    fn settle(&mut self) -> Frame {
        let start = Instant::now();
        loop {
            let f = self.frame(vec![]);
            if !self.dialog().busy() {
                return self.frame(vec![]);
            }
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "rechnet zu lange"
            );
            std::thread::sleep(Duration::from_millis(5));
            drop(f);
        }
    }

    fn sel(&self) -> [Option<MeasureTarget>; 2] {
        self.dialog().sel
    }

    /// Hält ab jetzt die Tasten `mods` (echte Tastenereignisse: Wechsel der Modifikatoren).
    fn hold(&mut self, mods: Modifiers) {
        self.mods = mods;
        self.frame(vec![Event::ModifiersChanged(mods)]);
    }

    /// Bildpunkt nahe `p`, an dem der Zeiger (mit den gehaltenen Tasten) `want` trifft.
    fn find_hover(&mut self, p: DVec3, want: impl Fn(&MeasureTarget) -> bool) -> Pos2 {
        let c = screen(&self.ws.active_tab().state, p);
        for r in 0..=6 {
            for dy in -r..=r {
                for dx in -r..=r {
                    let at = c + vec2(dx as f32, dy as f32);
                    self.frame(vec![Event::PointerMoved(at)]);
                    let hover = self.state().measure_pick.and_then(|m| m.hover);
                    if hover.as_ref().is_some_and(&want) {
                        return at;
                    }
                }
            }
        }
        panic!("nichts Passendes nahe {c:?}");
    }
}

fn mm(v: f64) -> String {
    planora_app::measure_format::value_text(
        v,
        planora_app::measure_format::ValueKind::Length,
        3,
        None,
    )
}

#[test]
fn two_faces_give_the_distance_and_settings_change_the_text() {
    let mut r = Rig::new("planora-messen-abstand", false);
    r.click_model(top(0.0));
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Face(_))),
        "{:?}",
        r.sel()
    );
    let f = r.settle();
    assert!(f.has("100,000 mm²"), "Deckfläche");
    assert!(f.has("40,000 mm"), "Randlänge");
    r.click_model(top(25.0));
    assert!(
        matches!(r.sel()[1], Some(MeasureTarget::Face(_))),
        "{:?}",
        r.sel()
    );
    let f = r.settle();
    assert!(f.has(&tr("measure-results")));
    assert!(f.has("15,000 mm"), "Abstand");
    // Genauigkeit 1
    r.click_text("0,000");
    let f = r.click_text("0,0");
    drop(f);
    let f = r.frame(vec![]);
    assert_eq!(r.dialog().precision, 1);
    assert!(f.has("15,0 mm"), "Abstand mit einer Stelle");
    // zweite Einheit cm
    r.click_text(&tr("measure-secondary-none"));
    r.click_text("cm");
    let f = r.frame(vec![]);
    assert!(f.has("15,0 mm (1,5 cm)"), "zweite Einheit");
    // gemerkt
    let saved = Config::read_from(&r.ws.config_path).unwrap();
    assert_eq!(saved.measure.precision, 1);
    assert_eq!(saved.measure.secondary.as_deref(), Some("cm"));
    assert_eq!(r.ws.config.measure.precision, 1);
}

#[test]
fn third_click_replaces_selection_two_and_restart_clears_both() {
    let mut r = Rig::new("planora-messen-dritter", true);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let second = r.sel()[1];
    r.click_model(top(45.0));
    let sel = r.sel();
    assert!(sel[0].is_some());
    assert_ne!(sel[1], second, "Auswahl 2 ersetzt");
    let f = r.settle();
    assert!(f.has("35,000 mm"), "Abstand zum dritten Würfel");
    // Klick auf das Feld „Auswahl 1“ macht es aktiv; der nächste Klick ersetzt Auswahl 1.
    let field = r
        .frame(vec![])
        .seen
        .iter()
        .filter(|s| s.text == tr("measure-target-face"))
        .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
        .map(|s| s.rect.center())
        .expect("Feld Auswahl 1");
    r.click(field);
    assert_eq!(r.dialog().active, 0);
    r.click_model(top(25.0));
    assert_eq!(r.sel()[1], sel[1], "Auswahl 2 bleibt");
    let f = r.settle();
    assert!(f.has("10,000 mm"), "Würfel 2 zu Würfel 3");
    // Auswahl neu
    r.click_text(&tr("measure-restart"));
    assert_eq!(r.sel(), [None, None]);
    assert_eq!(r.dialog().active, 0);
    let f = r.frame(vec![]);
    assert_eq!(
        f.seen
            .iter()
            .filter(|s| s.text == tr("measure-select"))
            .count(),
        2,
        "beide Felder leer"
    );
}

/// Ein Klick, und das Bild direkt danach, in dem das Fenster die neue Auswahl übernimmt.
fn click_and_look(r: &mut Rig, p: DVec3) -> Frame {
    let at = screen(&r.ws.active_tab().state, p);
    let ev = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![ev(true)]);
    r.frame(vec![ev(false)]);
    r.frame(vec![])
}

/// Eine neue Auswahl rechnet nur, was sich geändert hat: Die Werte von Auswahl 1 bleiben stehen,
/// während Auswahl 2 rechnet. Das alte Paarergebnis gehört zur alten Auswahl 2 und fällt beim
/// Wechsel sofort weg (P1-25), „rechnet …“ steht bis zum neuen.
#[test]
fn values_stay_visible_while_the_next_selection_computes() {
    let mut r = Rig::new("planora-messen-stehen", true);
    r.ws.active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_job_delay(Duration::from_millis(300));
    r.click_model(top(0.0));
    r.settle();
    let f = click_and_look(&mut r, top(25.0));
    assert!(r.sel()[1].is_some(), "Auswahl 2 übernommen");
    assert!(f.has("100,000 mm²"), "Werte von Auswahl 1 bleiben stehen");
    let f = r.settle();
    assert!(f.has("15,000 mm"), "Abstand");
    let f = click_and_look(&mut r, top(45.0));
    assert!(r.dialog().busy(), "rechnet das neue Paar");
    assert!(f.has("100,000 mm²"), "Werte von Auswahl 1 bleiben stehen");
    assert!(f.has(&tr("measure-results")));
    assert!(!f.has("15,000 mm"), "altes Paarergebnis sofort weg");
    assert!(f.has(&tr("measure-computing")), "Hinweis „rechnet …“");
    let f = r.settle();
    assert!(f.has("35,000 mm"), "neues Paarergebnis");
    assert!(!f.has("15,000 mm"));
}

#[test]
fn clicking_a_value_copies_it_with_its_unit() {
    let mut r = Rig::new("planora-messen-kopieren", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let f = r.settle();
    let at = f.at("15,000 mm");
    let f = r.click(at);
    let f2 = r.frame(vec![]);
    let all: Vec<String> = f.copied.iter().chain(&f2.copied).cloned().collect();
    assert!(
        all.iter().any(|t| t == "15,000 mm"),
        "Zwischenablage: {all:?}"
    );
    assert!(f2.has(&tr("measure-copied")), "Hinweis „Kopiert“");
    // Mit zweiter Einheit wird nur der Hauptwert kopiert.
    r.click_text(&tr("measure-secondary-none"));
    r.click_text("cm");
    let at = r.frame(vec![]).at("15,000 mm (1,500 cm)");
    let f = r.click(at);
    let f2 = r.frame(vec![]);
    let all: Vec<String> = f.copied.iter().chain(&f2.copied).cloned().collect();
    assert_eq!(all, vec!["15,000 mm".to_string()]);
}

#[test]
fn xyz_global_shows_the_deltas() {
    let mut r = Rig::new("planora-messen-xyz", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let f = r.settle();
    assert!(!f.has(&tr("measure-value-dx")));
    r.click_text(&tr("measure-xyz-none"));
    r.click_text(&tr("measure-xyz-global"));
    let f = r.frame(vec![]);
    assert!(f.has(&tr("measure-value-dx")), "ΔX");
    assert!(f.has(&mm(15.0)), "ΔX = 15");
    assert!(r.ws.config.measure.xyz == "global");
}

/// Lässt sich der Abstand nicht bestimmen (`MeasureError::Unsupported`, etwa ein Profil ohne
/// Gebiet), steht die Abstandszeile mit „nicht messbar“ da, statt still zu fehlen.
#[test]
fn unsupported_distance_is_shown_as_not_measurable() {
    let r = measure_dialog::compute_pair(
        &planora_measure::Element::Point(DVec3::ZERO),
        &planora_measure::Element::Profile {
            loops: Vec::new(),
            frame: planora_math::Frame::WORLD,
        },
        &|| false,
    )
    .expect("nicht abgebrochen");
    let d = r
        .pair
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::Distance)
        .expect("Abstandszeile");
    assert!(!d.measurable(), "{d:?}");
    assert!(r.closest.is_none());
}

/// Ein nicht messbarer Wert (NaN, etwa die Fläche einer Freiformfläche, die sich nicht zerlegen
/// ließ) zeigt im Fenster „nicht messbar“.
#[test]
fn not_measurable_value_is_shown_in_the_window() {
    let mut r = Rig::new("planora-messen-nan", false);
    r.click_model(top(0.0));
    let f = r.settle();
    assert!(f.has("100,000 mm²"));
    assert!(!f.has(&tr("measure-not-measurable")));
    r.ws.active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_values(
            0,
            vec![measure_dialog::Value::new(
                measure_dialog::ValueId::Area,
                f64::NAN,
            )],
        );
    let f = r.frame(vec![]);
    assert!(f.has(&tr("measure-not-measurable")), "„nicht messbar“");
    assert!(!f.has("100,000 mm²"));
    assert!(f.has(&tr("measure-value-area")), "Zeile bleibt");
}

/// Das Testprotokoll der Aufträge wächst nicht ohne Grenze: nur die letzten 64.
#[test]
fn job_log_keeps_only_the_last_entries() {
    let mut r = Rig::new("planora-messen-protokoll", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    r.settle();
    let t = r.sel()[1].unwrap();
    for _ in 0..100 {
        let tab = r.ws.active_tab_mut();
        tab.measure_dialog.as_mut().unwrap().choose(&tab.state, t);
    }
    r.settle();
    // Verworfene Aufträge enden in beliebiger Reihenfolge, unter Last auch nach dem letzten.
    // Erst wenn das Protokoll voll ist, stehen weniger als 64 Enden aus: Dann kann keines mehr
    // den nächsten Auftrag hinausschieben.
    let start = Instant::now();
    while r.dialog().job_log().len() < 64 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "Protokoll wird nicht voll"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let tab = r.ws.active_tab_mut();
    tab.measure_dialog.as_mut().unwrap().choose(&tab.state, t);
    r.settle();
    let last = r.dialog().generation();
    let start = Instant::now();
    while !r.dialog().job_log().iter().any(|e| e.generation == last) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "letzter Auftrag fehlt"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // Verworfene Aufträge enden womöglich noch etwas später.
    std::thread::sleep(Duration::from_millis(200));
    let log = r.dialog().job_log();
    assert!(log.len() <= 64, "{} Einträge", log.len());
}

/// Review-Schwerpunkt 3: Rückgängig entfernt Körper B, während die Rechnung läuft oder danach:
/// nur Auswahl 2 wird leer, Auswahl 1 bleibt, nichts stürzt ab, und Messen hinterlässt keinen
/// Schritt.
#[test]
fn selection_cleared_when_face_disappears() {
    let mut ws = workspace("planora-messen-weg");
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    aim(&mut tab.state);
    let b = tab.state.bodies[1].bounds.0.x;
    let mut r = Rig::with(ws);
    let steps = r.ws.active_tab().history().undo_len();
    r.click_model(top(0.0));
    r.click_model(top(b));
    assert!(r.sel().iter().all(Option::is_some));
    // Sofort Rückgängig (die Rechnung läuft womöglich noch).
    commands::run_action(&mut r.ws, Action::Undo);
    assert_eq!(r.state().bodies.len(), 1, "Körper B weg");
    let f = r.settle();
    let sel = r.sel();
    assert!(matches!(sel[0], Some(MeasureTarget::Face(_))), "{sel:?}");
    assert_eq!(sel[1], None, "Auswahl 2 leer");
    assert!(f.has("100,000 mm²"), "Werte von Auswahl 1");
    assert!(!f.has(&tr("measure-results")));
    assert_eq!(r.ws.active_tab().history().undo_len(), steps - 1);
    // Wiederholen bringt B zurück; die leere Auswahl bleibt leer, nichts geht kaputt.
    commands::run_action(&mut r.ws, Action::Redo);
    r.settle();
    assert_eq!(r.sel()[1], None);
    // B wieder da: neu wählbar, das Paar rechnet wieder.
    r.click_model(top(b));
    r.settle();
    assert!(r.sel().iter().all(Option::is_some));
}

/// Die Körperindizes verschieben sich (Körper A gelöscht): Auswahl 1 auf A wird leer,
/// Auswahl 2 auf B folgt ihrem Körper über seine Quelle auf den neuen Index.
#[test]
fn selection_follows_its_body_when_indices_shift() {
    let mut r = Rig::new("planora-messen-index", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let Some(MeasureTarget::Face(b)) = r.sel()[1] else {
        panic!("{:?}", r.sel());
    };
    assert_eq!(b.body, 1);
    r.settle();
    r.state().delete_body(0).unwrap();
    assert_eq!(r.state().bodies.len(), 1, "A gelöscht");
    let f = r.settle();
    let sel = r.sel();
    assert_eq!(sel[0], None, "A fehlt: Auswahl 1 leer");
    let Some(MeasureTarget::Face(moved)) = sel[1] else {
        panic!("{sel:?}");
    };
    assert_eq!(moved.body, 0, "neuer Index");
    assert_eq!(moved.face, b.face);
    assert!(f.has("100,000 mm²"), "Werte von B");
    assert_eq!(r.dialog().active, 0, "Feld 1 nimmt den nächsten Klick");
}

/// Beide Auswahlen verschwinden zugleich (etwa Rückgängig des Imports): Feld 1 wird wieder
/// aktiv, der nächste Klick füllt Auswahl 1 (Handtest 2026-11-25).
#[test]
fn both_selections_vanishing_reactivates_field_one() {
    let mut r = Rig::new("planora-messen-beide-weg", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    r.settle();
    r.state().delete_body(1).unwrap();
    r.state().delete_body(0).unwrap();
    r.settle();
    assert_eq!(r.sel(), [None, None], "beide leer");
    assert_eq!(r.dialog().active, 0, "Feld 1 nimmt den nächsten Klick");
}

/// Ein gewählter Eckpunkt wird nach einer Feature-Änderung und nach Rückgängig neu gerechnet
/// (Wert und Ort folgen dem Körper) und verschwindet mit seinem Körper (Spec §12.8).
#[test]
fn chosen_corner_follows_changes_and_undo_and_vanishes_with_its_body() {
    let mut r = Rig::new("planora-messen-ecke", false);
    // Eine sichtbare Ecke der Deckfläche des zweiten Würfels (x = 25..35).
    let corners = [(25.0, 0.0), (35.0, 0.0), (25.0, 10.0), (35.0, 10.0)];
    let corner = corners
        .into_iter()
        .map(|(x, y)| DVec3::new(x, y, 10.0))
        .find(|&c| {
            let at = screen(&r.ws.active_tab().state, c);
            r.frame(vec![Event::PointerMoved(at)]);
            matches!(
                r.state().measure_pick.and_then(|m| m.hover),
                Some(MeasureTarget::Point { at, .. }) if at.distance(c) < 1e-9
            )
        })
        .expect("keine Ecke unter dem Zeiger");
    r.click_model_where(
        corner,
        |t| matches!(t, MeasureTarget::Point { at, .. } if at.distance(corner) < 1e-9),
    );
    r.settle();
    let chosen_at = |r: &Rig| match r.sel()[0] {
        Some(MeasureTarget::Point { at, .. }) => at,
        other => panic!("Ecke nicht mehr gewählt: {other:?}"),
    };
    let x_value = |r: &Rig| {
        r.dialog().result.as_ref().unwrap().sel[0]
            .iter()
            .find(|v| v.id == measure_dialog::ValueId::X)
            .unwrap()
            .mm
    };
    // Feature-Änderung: das Verschieben des zweiten Würfels wird um 5 länger.
    r.state().move_body(1, DVec3::new(5.0, 0.0, 0.0)).unwrap();
    r.ws.active_tab_mut().observe_history(false);
    let f = r.settle();
    let moved = corner + DVec3::new(5.0, 0.0, 0.0);
    assert!(
        chosen_at(&r).distance(moved) < 1e-9,
        "Ort folgt: {}",
        chosen_at(&r)
    );
    assert!(
        (x_value(&r) - moved.x).abs() < 1e-9,
        "X folgt: {}",
        x_value(&r)
    );
    assert!(f.has(&mm(moved.x)), "Wert im Fenster");
    // Rückgängig: zurück an den alten Ort.
    commands::run_action(&mut r.ws, Action::Undo);
    r.settle();
    assert!(
        chosen_at(&r).distance(corner) < 1e-9,
        "zurück: {}",
        chosen_at(&r)
    );
    assert!((x_value(&r) - corner.x).abs() < 1e-9);
    // Körper weg: die Ecke gibt es nicht mehr, die Auswahl ist leer.
    r.state().delete_body(1).unwrap();
    r.settle();
    assert_eq!(r.sel()[0], None, "Ecke mit dem Körper verschwunden");
}

/// Review-Schwerpunkt 5: ein Netz-Körper mit 2 Mio. Dreiecken (die Ansicht zeigt nur eine
/// Vorschau). Die Messung nutzt das volle Netz; eine neue Auswahl während der Rechnung bricht
/// den alten Auftrag ab, das Ergebnis gehört zur neuen Auswahl.
#[test]
fn mesh_body_measure_uses_full_mesh_and_cancels() {
    let mut ws = workspace("planora-messen-netz");
    let n: u32 = 1000;
    let mut positions = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            positions.push([x as f32, y as f32, 0.0]);
        }
    }
    let at = |x: u32, y: u32| y * (n + 1) + x;
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            indices.extend([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
            indices.extend([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
        }
    }
    assert_eq!(indices.len() / 3, 2_000_000);
    let tab = ws.active_tab_mut();
    tab.state.display_triangles = 1_000_000;
    // 1000 Einheiten zu je 0,01 mm: Platte 10 × 10 mm in z = 0.
    tab.state
        .import_mesh(
            "Platte",
            Arc::new(ExchangeMesh { positions, indices }),
            0.01,
        )
        .unwrap();
    assert!(tab.state.bodies[0].preview, "Vorschau an");
    assert_eq!(tab.state.bodies[0].mesh.indices.len() / 3, 1_000_000);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    // Netz-Körper stehen in der Körperliste hinter den exakten Körpern.
    let mesh = tab
        .state
        .bodies
        .iter()
        .position(|b| b.kind == planora_app::state::BodyKind::Mesh)
        .unwrap();
    assert_eq!(mesh, 2);
    let (c1, c2) = (
        tab.state.bodies[0].bounds.0.x,
        tab.state.bodies[1].bounds.0.x,
    );
    aim(&mut tab.state);
    let mut r = Rig::with(ws);
    r.click_model_where(
        DVec3::new(5.0, 5.0, 0.0),
        |t| matches!(t, MeasureTarget::Body(i) if *i == mesh),
    );
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Body(i)) if i == mesh),
        "{:?}",
        r.sel()
    );
    let f = r.settle();
    assert!(f.has("100,000 mm²"), "Fläche aller Dreiecke");
    r.click_model(top(c1));
    let g_old = r.dialog().generation();
    assert!(r.dialog().busy(), "rechnet");
    r.click_model(top(c2));
    let g_new = r.dialog().generation();
    assert!(g_new > g_old);
    let f = r.settle();
    // Plattenrand x = 10, z = 0 zur Deckfläche bei x = c2, z = 10.
    let want = ((c2 - 10.0).powi(2) + 100.0).sqrt();
    let got = r
        .dialog()
        .result
        .as_ref()
        .unwrap()
        .closest
        .unwrap()
        .distance;
    assert!((got - want).abs() < 1e-9, "{got} statt {want}");
    assert!(f.has(&mm(want)), "Abstand zur neuen Auswahl");
    let log = r.dialog().job_log();
    let old = log.iter().position(|e| e.generation == g_old);
    let new = log.iter().position(|e| e.generation == g_new);
    let (Some(old), Some(new)) = (old, new) else {
        panic!("Aufträge fehlen: {log:?}");
    };
    assert!(log[old].cancelled, "alter Auftrag abgebrochen: {log:?}");
    assert!(old < new, "alter Auftrag endet vor dem neuen: {log:?}");
    assert!(!log[new].cancelled);
}

/// P1-19: Ändert sich nur ein Körper, behält der andere seinen geteilten exakten Körper (`Arc`)
/// und seinen Stempel; der geänderte bekommt einen neuen Stempel.
#[test]
fn unchanged_body_keeps_its_solid_and_stamp() {
    let mut ws = workspace("planora-messen-stand");
    cubes(&mut ws, false);
    let s = &mut ws.active_tab_mut().state;
    let (solid0, stamp0) = (Arc::clone(&s.bodies[0].solid), s.bodies[0].stamp);
    let (solid1, stamp1) = (Arc::clone(&s.bodies[1].solid), s.bodies[1].stamp);
    let revision = s.bodies_revision;
    // Das Verschieben des zweiten Würfels wird um 5 länger.
    s.move_body(1, DVec3::new(5.0, 0.0, 0.0)).unwrap();
    assert!(s.bodies_revision > revision, "neu berechnet");
    assert_eq!(s.bodies.len(), 2);
    assert!(Arc::ptr_eq(&s.bodies[0].solid, &solid0), "same Arc");
    assert_eq!(s.bodies[0].stamp, stamp0);
    assert_ne!(s.bodies[1].stamp, stamp1, "neuer Stempel");
    assert!(!Arc::ptr_eq(&s.bodies[1].solid, &solid1));
}

/// P1-19: Eine Fläche von Würfel 1 und eine von Würfel 3 sind gewählt; Würfel 2 ändert sich. Die
/// Messung startet nicht neu (kein neuer Auftrag), die Auswahl hält ihren Körperstand.
#[test]
fn editing_another_body_does_not_restart_the_measurement() {
    let mut r = Rig::new("planora-messen-anderer", true);
    r.click_model(top(0.0));
    r.click_model(top(45.0));
    r.settle();
    assert!(r.sel().iter().all(Option::is_some));
    let generation = r.dialog().generation();
    let log = r.dialog().job_log().len();
    let solid = Arc::clone(r.dialog().chosen_solid(0).expect("Körperstand der Auswahl"));
    assert!(Arc::ptr_eq(&solid, &r.state().bodies[0].solid));
    let revision = r.state().bodies_revision;
    r.state().move_body(1, DVec3::new(0.0, 5.0, 0.0)).unwrap();
    r.ws.active_tab_mut().observe_history(false);
    assert!(r.state().bodies_revision > revision, "neu berechnet");
    r.frame(vec![]);
    assert!(!r.dialog().busy(), "keine Rechnung gestartet");
    r.settle();
    assert_eq!(r.dialog().generation(), generation, "kein Neustart");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(r.dialog().job_log().len(), log, "kein neuer Auftrag");
    assert!(Arc::ptr_eq(r.dialog().chosen_solid(0).unwrap(), &solid));
}

/// Ein ganzes Netz-Körper-Gitter (2 Mio. Dreiecke) als Platte 10 × 10 mm in z = 0.
fn plate(ws: &mut Workspace) -> usize {
    let n: u32 = 1000;
    let mut positions = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            positions.push([x as f32, y as f32, 0.0]);
        }
    }
    let at = |x: u32, y: u32| y * (n + 1) + x;
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            indices.extend([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
            indices.extend([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
        }
    }
    let tab = ws.active_tab_mut();
    tab.state.display_triangles = 1_000_000;
    tab.state
        .import_mesh(
            "Platte",
            Arc::new(ExchangeMesh { positions, indices }),
            0.01,
        )
        .unwrap();
    aim(&mut tab.state);
    tab.state
        .bodies
        .iter()
        .position(|b| b.kind == planora_app::state::BodyKind::Mesh)
        .unwrap()
}

/// P1-19: Das volle Netz eines Netz-Körpers entsteht im Hintergrund. Bis es fertig ist, liefert
/// der Speicher nichts und meldet „entsteht“; die Auswahl steht trotzdem sofort und wird gerechnet,
/// sobald das Netz da ist.
#[test]
fn mesh_body_is_placed_in_the_background() {
    let mut ws = workspace("planora-messen-netz-hintergrund");
    let mesh = plate(&mut ws);
    {
        let s = &ws.active_tab().state;
        assert!(s.measure_bodies.get(s, mesh).is_none(), "entsteht noch");
        assert!(s.measure_bodies.is_pending(mesh));
        let start = Instant::now();
        let full = loop {
            if let Some(b) = s.measure_bodies.get(s, mesh) {
                break b;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "Netz fehlt");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(!s.measure_bodies.is_pending(mesh));
        let planora_app::measure_target::SharedBody::Mesh(m) = full else {
            panic!("Netz-Körper");
        };
        assert_eq!(
            m.indices.len() / 3,
            2_000_000,
            "volles Netz, nicht die Vorschau"
        );
        s.measure_bodies.clear();
    }
    let mut r = Rig::with(ws);
    r.click_model_where(
        DVec3::new(5.0, 5.0, 0.0),
        |t| matches!(t, MeasureTarget::Body(i) if *i == mesh),
    );
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Body(i)) if i == mesh),
        "Auswahl steht sofort: {:?}",
        r.sel()
    );
    let f = r.settle();
    assert!(!r.state().measure_bodies.is_pending(mesh));
    assert!(f.has("100,000 mm²"), "Fläche aller Dreiecke");
}

// ---------------------------------------------------------------------------------------------
// Die ganze App
// ---------------------------------------------------------------------------------------------

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn new(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws, false);
        App::with(ws)
    }

    fn with(ws: Workspace) -> App {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        a
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let fr = Frame {
            seen: texts(&out),
            copied: copied(&out),
            circles: circles(&out),
        };
        out.drop_without_applying_deltas();
        fr
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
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
        self.settle(3);
    }

    fn click_text(&mut self, text: &str) {
        let at = self.settle(2).at(text);
        self.click(at);
    }

    fn open(&self) -> bool {
        self.app.ws().active_tab().measure_dialog.is_some()
    }

    fn undo_len(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

#[test]
fn key_i_opens_measure_and_esc_closes_without_undo_step() {
    let mut a = App::new("planora-messen-taste");
    let steps = a.undo_len();
    let edits = a.app.ws().active_tab().state.document.edit_count();
    a.frame(key(Key::I));
    let f = a.settle(3);
    assert!(a.open(), "Taste I öffnet");
    assert!(f.has(&tr("measure-title")), "Titel „Messen“");
    assert!(f.has(&tr("measure-selection-1")));
    a.frame(key(Key::Escape));
    a.settle(3);
    assert!(!a.open(), "Esc schließt");
    assert!(a.app.ws().active_tab().state.measure_pick.is_none());
    assert_eq!(a.undo_len(), steps, "kein Rückgängig-Schritt");
    assert_eq!(
        a.app.ws().active_tab().state.document.edit_count(),
        edits,
        "Dokument unverändert"
    );
}

#[test]
fn inspect_menu_opens_measure_and_close_button_and_cross_close() {
    let mut a = App::new("planora-messen-menue");
    let steps = a.undo_len();
    a.click_text(&tr("menu-inspect"));
    a.click_text(&tr("menu-inspect-measure"));
    assert!(a.open(), "Prüfen → Messen …");
    // Fuß „Schließen“
    a.click_text(&planora_app::dialog::close_label());
    assert!(!a.open(), "Schließen");
    // ✕ in der Kopfzeile
    a.frame(key(Key::I));
    a.settle(3);
    assert!(a.open());
    let cross = icons::glyph(Icon::Close).to_string();
    a.click_text(&cross);
    assert!(!a.open(), "✕ schließt");
    assert_eq!(a.undo_len(), steps, "kein Rückgängig-Schritt");
}

#[test]
fn measure_works_in_a_read_only_version() {
    let mut ws = workspace("planora-messen-alt");
    cubes(&mut ws, false);
    ws.active_tab_mut().read_only = true;
    let mut a = App::with(ws);
    a.frame(key(Key::I));
    a.settle(3);
    assert!(a.open(), "Taste I auch in alter Version");
    a.frame(key(Key::Escape));
    a.settle(3);
    assert!(!a.open());
    a.click_text(&tr("menu-inspect"));
    a.click_text(&tr("menu-inspect-measure"));
    assert!(a.open(), "Menü auch in alter Version");
}

#[test]
fn settings_are_kept_after_reopening() {
    let mut a = App::new("planora-messen-merken");
    a.frame(key(Key::I));
    a.settle(3);
    a.click_text("0,000");
    a.click_text("0,00000");
    a.click_text(&tr("measure-secondary-none"));
    a.click_text("in");
    a.click_text(&tr("measure-snap"));
    a.click_text(&tr("measure-xyz-none"));
    a.click_text(&tr("measure-xyz-global"));
    a.frame(key(Key::Escape));
    a.settle(3);
    assert!(!a.open());
    let saved = Config::read_from(&a.app.ws().config_path).unwrap().measure;
    assert_eq!(saved.precision, 5);
    assert_eq!(saved.secondary.as_deref(), Some("in"));
    assert!(!saved.snap);
    assert_eq!(saved.xyz, "global");
    a.frame(key(Key::I));
    let f = a.settle(3);
    let d = a.app.ws().active_tab().measure_dialog.as_ref().unwrap();
    assert_eq!(d.precision, 5);
    assert!(!d.snap);
    assert!(d.xyz_global);
    assert!(f.has("0,00000"), "Genauigkeit angezeigt");
    assert!(f.has("in"), "zweite Einheit angezeigt");
    assert!(f.has(&tr("measure-xyz-global")));
}

/// Gekreuzte Zylinder (r = 2, Achse x von x = 0 bis 10; r = 2, Achse y bei x = 20, z = 10):
/// „Min. Abstand“ ist der genaue kürzeste Abstand der Flächen, nicht Achsabstand − r₁ − r₂.
#[test]
fn crossed_cylinders_show_the_exact_min_distance() {
    use planora_kernel::primitives::make_cylinder;
    use planora_kernel::{AnalyticKernel, Kernel, Surface};
    use planora_math::{DMat4, PI, Tolerance};
    use planora_measure::Element;
    let k = AnalyticKernel::default();
    let base = make_cylinder(2.0, 10.0, &Tolerance::default()).unwrap();
    let a = k
        .transform(&base, &DMat4::from_rotation_y(PI / 2.0))
        .unwrap();
    let b = k
        .transform(
            &base,
            &(DMat4::from_translation(DVec3::new(20.0, -5.0, 10.0))
                * DMat4::from_rotation_x(-PI / 2.0)),
        )
        .unwrap();
    let side = |s: planora_kernel::Solid| {
        let face = s
            .faces
            .iter()
            .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
            .map(|(id, _)| id)
            .expect("cylinder side");
        Element::Face {
            solid: Arc::new(s),
            face,
        }
    };
    let (fa, fb) = (side(a), side(b));
    let r = measure_dialog::compute_pair(&fa, &fb, &|| false).expect("not cancelled");
    let min = r
        .pair
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::Min)
        .expect("min row");
    let exact = planora_measure::closest(&fa, &fb, &|| false)
        .unwrap()
        .distance;
    assert!((min.mm - exact).abs() < 1e-9, "{min:?} instead of {exact}");
    // Achsabstand 10 − 2 − 2 wäre 6; die Zylinder enden aber vor der Kreuzung.
    assert!(exact > 6.5, "{exact}");
}

/// Zylinder r = 3, h = 20, dessen Mantel eine NURBS-Drehfläche ist, durch den STEP-Normalisierer
/// geschickt wie beim Import (`shape()` in `tests/step_state.rs`): Der Mantel bleibt NURBS und
/// zeigt trotzdem Radius und Durchmesser.
#[test]
fn step_nurbs_cylinder_shows_radius_and_diameter() {
    use planora_kernel::primitives::make_cylinder;
    use planora_kernel::{Surface, UvRect};
    use planora_math::nurbs::{NurbsCurve, NurbsSurface};
    use planora_math::{TAU, Tolerance};
    use planora_measure::Element;
    let (r, h) = (3.0, 20.0);
    let mut solid = make_cylinder(r, h, &Tolerance::default()).unwrap();
    let foot = DVec3::new(r, 0.0, 0.0);
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![foot, foot + DVec3::Z * h],
        vec![1.0; 2],
    )
    .unwrap();
    let side = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .map(|(id, _)| id)
        .expect("cylinder side");
    solid.faces[side].surface = Surface::nurbs(
        NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap(),
        true,
        false,
    )
    .unwrap();
    solid.faces[side].patch = Some(UvRect {
        u0: 0.0,
        u1: TAU,
        v0: 0.0,
        v1: 1.0,
    });
    let n = planora_step::normalize(&solid, "Teil").unwrap();
    let shape = Arc::new(planora_feature::StepShape::with_solid(
        n.text, 1e-6, n.solid,
    ));
    let body = shape.solid().expect("STEP body").clone();
    let face = body
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        .map(|(id, _)| id)
        .expect("NURBS side after import");
    let values = measure_dialog::single_values(&Element::Face {
        solid: Arc::new(body),
        face,
    });
    let get = |id: measure_dialog::ValueId| {
        values
            .iter()
            .find(|v| v.id == id)
            .unwrap_or_else(|| panic!("{id:?} missing: {values:?}"))
            .mm
    };
    assert!((get(measure_dialog::ValueId::Radius) - 3.0).abs() < 1e-9);
    assert!((get(measure_dialog::ValueId::Diameter) - 6.0).abs() < 1e-9);
}

/// Eine entartete Richtung (Linie der Länge 0) gibt keinen Winkel 0°/90°/NaN: Die Zeile
/// „Winkel“ zeigt „Richtung nicht bestimmbar“, nirgends steht „NaN“.
#[test]
fn degenerate_direction_shows_a_hint() {
    use planora_kernel::Curve;
    use planora_measure::Element;
    let line = |dir: DVec3| Element::Curve {
        curve: Curve::Line {
            origin: DVec3::ZERO,
            dir,
        },
        t0: 0.0,
        t1: 5.0,
    };
    let r = measure_dialog::compute_pair(&line(DVec3::ZERO), &line(DVec3::X), &|| false)
        .expect("not cancelled");
    let w = r
        .pair
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::Angle)
        .expect("angle row")
        .clone();
    assert_eq!(w.hint, Some(measure_dialog::ValueHint::DirectionUndefined));
    assert!(r.angle.is_none());
    // Punkt und Linie haben gar keinen Winkel: keine Zeile.
    let r = measure_dialog::compute_pair(&Element::Point(DVec3::Y), &line(DVec3::X), &|| false)
        .expect("not cancelled");
    assert!(
        r.pair
            .iter()
            .all(|v| v.id != measure_dialog::ValueId::Angle)
    );

    let mut rig = Rig::new("planora-messen-richtung", false);
    rig.click_model(top(0.0));
    rig.settle();
    rig.ws
        .active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_values(0, vec![w]);
    let f = rig.frame(vec![]);
    assert!(f.has(&tr("measure-value-angle")), "row stays");
    assert!(f.has(&tr("measure-direction-undefined")), "hint shown");
    assert!(f.seen.iter().all(|s| !s.text.contains("NaN")), "no NaN");
}

/// Ein nicht ebenes Skizzenprofil zeigt bei der Fläche „Das Profil ist nicht eben.“ statt NaN.
#[test]
fn non_planar_profile_shows_a_hint() {
    use planora_kernel::Curve;
    use planora_measure::Element;
    let q = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 0.1),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    let lp = (0..4)
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            (
                Curve::Line {
                    origin: a,
                    dir: (b - a).normalize(),
                },
                0.0,
                a.distance(b),
            )
        })
        .collect();
    let values = measure_dialog::single_values(&Element::Profile {
        loops: vec![lp],
        frame: planora_math::Frame::WORLD,
    });
    let area = values
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::Area)
        .expect("area row")
        .clone();
    assert_eq!(area.hint, Some(measure_dialog::ValueHint::NotPlanar));

    let mut rig = Rig::new("planora-messen-uneben", false);
    rig.click_model(top(0.0));
    rig.settle();
    rig.ws
        .active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_values(0, vec![area]);
    let f = rig.frame(vec![]);
    assert!(f.has(&tr("measure-profile-not-planar")), "hint shown");
    assert!(f.seen.iter().all(|s| !s.text.contains("NaN")), "no NaN");
}

// ---------------------------------------------------------------------------------------------
// TP 10 Paket 1, Task 8: Flächen und Kanten nach einer Neuberechnung wiederfinden
// ---------------------------------------------------------------------------------------------

/// Dieselbe Geometrie mit umgekehrter Reihenfolge der Flächen (Ids verschoben); optional ohne
/// Flächenmarken.
fn shuffled_faces(s: &planora_kernel::Solid, strip_tags: bool) -> planora_kernel::Solid {
    use planora_kernel::{Arena, Face, Id};
    let mut out = s.clone();
    let mut faces: Arena<Face> = Arena::new();
    let n = s.faces.len();
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids.iter().rev() {
        let mut f = s.faces[*id].clone();
        if strip_tags {
            f.tag = None;
        }
        faces.push(f);
    }
    out.faces = faces;
    for sh in &mut out.shells {
        for f in &mut sh.faces {
            *f = Id::from_index(n - 1 - f.index());
        }
    }
    out
}

/// Dieselbe Geometrie mit umgekehrter Reihenfolge der Kanten.
fn shuffled_edges(s: &planora_kernel::Solid) -> planora_kernel::Solid {
    use planora_kernel::{Arena, Edge, Face, Id};
    let mut out = s.clone();
    let m = s.edges.len();
    let mut edges: Arena<Edge> = Arena::new();
    let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
    for id in ids.iter().rev() {
        edges.push(s.edges[*id].clone());
    }
    out.edges = edges;
    let fids: Vec<Id<Face>> = out.faces.iter().map(|(i, _)| i).collect();
    for fid in fids {
        let f = &mut out.faces[fid];
        for lp in std::iter::once(&mut f.outer).chain(f.inner.iter_mut()) {
            for he in &mut lp.half_edges {
                he.edge = Id::from_index(m - 1 - he.edge.index());
            }
        }
    }
    out
}

/// Der Körper `body` wird durch `solid` ersetzt, als wäre er neu berechnet worden.
fn replace_solid(r: &mut Rig, body: usize, solid: planora_kernel::Solid) {
    let s = r.state();
    // Das Netz gehört dazu: Seine Flächen und Kanten sind die des neuen Körpers.
    let mesh = planora_mesh::tessellate(
        &solid,
        &planora_mesh::TessellationOptions {
            chord_tolerance: s.chord_tolerance,
        },
    )
    .unwrap();
    s.bodies[body].pick_index = Arc::new(planora_render::PickBvh::build(&mesh));
    s.bodies[body].edge_boxes = Arc::new(planora_render::EdgeBoxes::build(&mesh));
    s.bodies[body].mesh = mesh;
    s.bodies[body].solid = Arc::new(solid);
    s.bodies[body].stamp += 1;
    s.bodies_revision += 1;
}

/// Normale (nach außen) und Schwerpunkt der gewählten Fläche 1 im jetzigen Körper.
fn face_of_selection(r: &mut Rig) -> Option<(DVec3, DVec3)> {
    let Some(MeasureTarget::Face(f)) = r.sel()[0] else {
        return None;
    };
    let solid = Arc::clone(&r.state().bodies[f.body].solid);
    let face = &solid.faces[f.face];
    let n = face.surface.normal(0.0, 0.0);
    let n = if face.same_sense { n } else { -n };
    Some((
        n,
        planora_app::measure_topo::face_centroid(&solid, f.face).unwrap(),
    ))
}

fn one_box(prefix: &str) -> Rig {
    let mut ws = workspace(prefix);
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    aim(&mut tab.state);
    Rig::with(ws)
}

/// Die Höhe des ersten Quaders ändern (ein Rückgängig-Schritt); die Deckfläche wandert.
fn set_height(r: &mut Rig, z: f64) {
    use planora_feature::FeatureKind;
    let id = r.state().document.features()[0].id;
    r.state()
        .document
        .update(id, |k| {
            if let FeatureKind::Box { size, .. } = k {
                size.z = z;
            }
        })
        .unwrap();
    r.state().refresh();
    r.ws.active_tab_mut().observe_history(false);
}

#[test]
fn face_is_refound_by_role_after_recompute() {
    let mut r = one_box("planora-messen-rolle");
    r.click_model(top(0.0));
    r.settle();
    let (n0, c0) = face_of_selection(&mut r).expect("Fläche gewählt");
    assert!((n0 - DVec3::Z).length() < 1e-12);
    // Die Ids verschieben sich (Flächenmarken bleiben): dieselbe Deckfläche.
    let Some(MeasureTarget::Face(before)) = r.sel()[0] else {
        panic!("{:?}", r.sel());
    };
    let old = Arc::clone(&r.state().bodies[0].solid);
    replace_solid(&mut r, 0, shuffled_faces(&old, false));
    r.settle();
    let Some(MeasureTarget::Face(f)) = r.sel()[0] else {
        panic!("{:?}", r.sel());
    };
    assert_ne!(f.face, before.face, "Id verschoben");
    let (n1, c1) = face_of_selection(&mut r).expect("wiedergefunden");
    assert!(
        (n1 - n0).length() < 1e-9 && (c1 - c0).length() < 1e-9,
        "dieselbe Fläche"
    );
    assert!(r.state().info.is_none(), "kein Hinweis");
    // Eine Änderung davor: die Deckfläche wandert mit ihrer Rolle, Normale und Fläche bleiben.
    set_height(&mut r, 12.0);
    let f = r.settle();
    let (n2, c2) = face_of_selection(&mut r).expect("folgt der Rolle");
    assert!((n2 - n0).length() < 1e-9);
    assert!((c2 - DVec3::new(5.0, 5.0, 12.0)).length() < 1e-9, "{c2:?}");
    assert!(f.has("100,000 mm²"), "gleiche Fläche");
}

/// Körper ohne Marken (wie aus dem Import): die Geometrie entscheidet.
#[test]
fn step_face_is_refound_by_geometry_when_ids_shift() {
    let mut r = one_box("planora-messen-step-flaeche");
    let plain = shuffled_faces(&r.state().bodies[0].solid.clone(), true);
    replace_solid(&mut r, 0, plain.clone());
    r.click_model(top(0.0));
    r.settle();
    let (n0, c0) = face_of_selection(&mut r).expect("Fläche gewählt");
    replace_solid(&mut r, 0, shuffled_faces(&plain, true));
    r.settle();
    let (n1, c1) = face_of_selection(&mut r).expect("wiedergefunden");
    assert!((n1 - n0).length() < 1e-9 && (c1 - c0).length() < 1e-9);
    assert!(r.state().info.is_none());
}

#[test]
fn edge_is_refound_by_geometry() {
    use planora_app::measure_topo::refind_edge;
    let mut r = one_box("planora-messen-kante");
    let old = Arc::clone(&r.state().bodies[0].solid);
    let edge = old.edges_between(|t| t.role == "Deckel", |t| t.role == "Wand 1")[0];
    r.frame(vec![]);
    r.state().measure_pick.as_mut().unwrap().clicked =
        Some(MeasureTarget::Edge(planora_render::EdgeRef {
            body: 0,
            edge,
        }));
    r.settle();
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Edge(_))),
        "{:?}",
        r.sel()
    );
    let new = shuffled_edges(&old);
    let want = refind_edge(&old, edge, &new).expect("eindeutig");
    assert_ne!(want, edge, "Id verschoben");
    replace_solid(&mut r, 0, new.clone());
    r.settle();
    let Some(MeasureTarget::Edge(e)) = r.sel()[0] else {
        panic!("{:?}", r.sel());
    };
    assert_eq!(e.edge, want);
    // Dieselbe Strecke: gleiche Endpunkte.
    let (a, b) = (&old.edges[edge], &new.edges[e.edge]);
    let pa = [a.curve.point(a.t0), a.curve.point(a.t1)];
    let pb = [b.curve.point(b.t0), b.curve.point(b.t1)];
    let same = |x: [DVec3; 2], y: [DVec3; 2]| {
        (x[0] - y[0]).length() < 1e-9 && (x[1] - y[1]).length() < 1e-9
    };
    assert!(same(pa, pb) || same(pa, [pb[1], pb[0]]));
    assert!(r.state().info.is_none());
}

/// Restpunkt 18: Eine gewählte Ecke bleibt an ihrem Ort, wenn die Kanten neue Nummern bekommen.
/// Vorher sprang sie an die Kante mit der alten Nummer.
#[test]
fn corner_stays_when_edges_are_renumbered() {
    let mut r = Rig::new("planora-messen-ecke-nummern", false);
    let corner = choose_corner(&mut r);
    let old = Arc::clone(&r.state().bodies[1].solid);
    replace_solid(&mut r, 1, shuffled_edges(&old));
    r.settle();
    match r.sel()[0] {
        Some(MeasureTarget::Point { at, .. }) => assert_eq!(at, corner),
        other => panic!("{other:?}"),
    }
    assert_eq!(shown_x(&r), Some(corner.x));
}

#[test]
fn ambiguous_match_clears_the_selection_with_a_hint() {
    let mut r = one_box("planora-messen-mehrdeutig");
    r.click_model(top(0.0));
    r.settle();
    assert!(face_of_selection(&mut r).is_some());
    // Nach der Änderung liegen zwei gleichartige Flächen am Ort der Deckfläche (ohne Marken).
    let mut new = shuffled_faces(&r.state().bodies[0].solid.clone(), true);
    let (_, c) = face_of_selection(&mut r).unwrap();
    let twin = new
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            planora_app::measure_topo::face_centroid(&new, id)
                .is_some_and(|x| (x - c).length() < 1e-9)
        })
        .unwrap();
    let copy = new.faces[twin].clone();
    let id = new.faces.push(copy);
    new.shells[0].faces.push(id);
    replace_solid(&mut r, 0, new);
    r.settle();
    assert_eq!(r.sel(), [None, None], "Auswahl leer");
    assert_eq!(r.state().info, Some(tr("measure-selection-lost")));
    assert_eq!(r.dialog().active, 0, "Feld 1 nimmt den nächsten Klick");
}

/// Review-Schwerpunkt 1: Rückgängig und Wiederholen springen nie auf eine andere Fläche.
#[test]
fn undo_redo_never_jumps_to_another_face() {
    let mut r = one_box("planora-messen-rueckgaengig");
    r.click_model(top(0.0));
    r.settle();
    let (n0, c0) = face_of_selection(&mut r).expect("gewählt");
    // Die Box behält ihre Flächenmarken: hier muss die Fläche immer wiedergefunden werden;
    // Leeren wäre ein Fehler (sonst fiele eine Regression „leert immer“ nicht auf).
    let check = |r: &mut Rig, z: f64| {
        let (n, c) = face_of_selection(r).expect("wiedergefunden, nicht geleert");
        assert!((n - n0).length() < 1e-9, "gleiche Normale");
        assert!((c - DVec3::new(c0.x, c0.y, z)).length() < 1e-9, "{c:?}");
    };
    set_height(&mut r, 12.0);
    r.settle();
    check(&mut r, 12.0);
    commands::run_action(&mut r.ws, Action::Undo);
    r.settle();
    check(&mut r, 10.0);
    commands::run_action(&mut r.ws, Action::Redo);
    r.settle();
    check(&mut r, 12.0);
}

/// Rechteck 20 × 10 als Skizzen-Feature, 5 mm hoch extrudiert.
fn extruded_plate(r: &mut Rig) -> planora_feature::FeatureId {
    use planora_feature::{FeatureKind, ProfileSel, SketchFeature, SketchPlane};
    use planora_math::{DVec2, Frame, Tolerance};
    use planora_sketch::model::Sketch;
    let s = r.state();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(20.0, 10.0))
        .unwrap();
    let id = s
        .document
        .add_feature(
            "Skizze",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(planora_app::state::StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    s.document
        .add_feature(
            "Extrusion",
            FeatureKind::Extrude {
                sketch: id,
                profiles: ProfileSel::Index(0),
                height: 5.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    s.refresh();
    r.ws.active_tab_mut().observe_history(false);
    id
}

/// Echte Neuberechnung mit verschobenen Ids: In die Skizze unter der Extrusion kommt ein Loch,
/// die Seitenflächen des Lochs schieben die Ids; die gewählte Fläche bleibt die richtige.
#[test]
fn face_survives_a_real_recompute_that_shifts_ids() {
    use planora_feature::FeatureKind;
    let mut ws = workspace("planora-messen-loch");
    {
        let tab = ws.active_tab_mut();
        aim(&mut tab.state);
    }
    let mut r = Rig::with(ws);
    let sketch = extruded_plate(&mut r);
    assert_eq!(r.state().bodies.len(), 1);
    // Die Deckfläche wählen (über ihre Marke).
    let old = Arc::clone(&r.state().bodies[0].solid);
    let cap = old
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            old.faces[id]
                .tag
                .as_ref()
                .is_some_and(|t| t.role == "Deckel")
        })
        .expect("Deckel");
    r.frame(vec![]);
    r.state().measure_pick.as_mut().unwrap().clicked =
        Some(MeasureTarget::Face(planora_render::FaceRef {
            body: 0,
            face: cap,
        }));
    r.settle();
    let (n0, c0) = face_of_selection(&mut r).expect("gewählt");
    // Loch in der Skizze.
    r.state()
        .document
        .update(sketch, |k| {
            if let FeatureKind::Sketch(sf) = k {
                let m = sf.sketch.add_point(10.0, 5.0).unwrap();
                sf.sketch.add_circle(m, 2.0).unwrap();
            }
        })
        .unwrap();
    r.state().refresh();
    r.ws.active_tab_mut().observe_history(false);
    r.settle();
    let new = Arc::clone(&r.state().bodies[0].solid);
    assert!(new.faces.len() > old.faces.len(), "Lochwand dazugekommen");
    let Some(MeasureTarget::Face(f)) = r.sel()[0] else {
        panic!("Auswahl verloren: {:?}", r.sel());
    };
    assert_ne!(f.face, cap, "Id hat sich verschoben");
    assert_eq!(
        new.faces[f.face].tag.as_ref().map(|t| t.role.as_str()),
        Some("Deckel")
    );
    let (n1, c1) = face_of_selection(&mut r).unwrap();
    assert!(
        (n1 - n0).length() < 1e-9 && (c1 - c0).length() < 1e-9,
        "dieselbe Wand"
    );
    assert!(r.state().info.is_none());
}

/// Ganzer Körper um mehr als 1 % der Diagonale verschoben: Fläche und Kante folgen ihren Marken.
#[test]
fn face_and_edge_follow_a_body_moved_far() {
    let mut r = one_box("planora-messen-weit");
    let old = Arc::clone(&r.state().bodies[0].solid);
    let edge = old.edges_between(|t| t.role == "Deckel", |t| t.role == "Wand 1")[0];
    let (_, top_c) = {
        r.click_model(top(0.0));
        r.settle();
        face_of_selection(&mut r).expect("Fläche gewählt")
    };
    // Kante in Feld 2 wählen.
    r.state().measure_pick.as_mut().unwrap().clicked =
        Some(MeasureTarget::Edge(planora_render::EdgeRef {
            body: 0,
            edge,
        }));
    r.frame(vec![]);
    r.settle();
    assert!(matches!(r.sel()[0], Some(MeasureTarget::Face(_))));
    assert!(
        matches!(r.sel()[1], Some(MeasureTarget::Edge(_))),
        "{:?}",
        r.sel()
    );
    // Die Lage des Quaders ändern: derselbe Körper (gleiche Quelle), alles um 50 mm nach x.
    let id = r.state().document.features()[0].id;
    r.state()
        .document
        .update(id, |k| {
            if let planora_feature::FeatureKind::Box { origin, .. } = k {
                origin.x += 50.0;
            }
        })
        .unwrap();
    r.state().refresh();
    r.ws.active_tab_mut().observe_history(false);
    r.settle();
    assert!(r.state().info.is_none(), "{:?}", r.state().info);
    let (_, c1) = face_of_selection(&mut r).expect("Fläche folgt");
    assert!((c1 - top_c - DVec3::new(50.0, 0.0, 0.0)).length() < 1e-9);
    let Some(MeasureTarget::Edge(e)) = r.sel()[1] else {
        panic!("Kante verloren: {:?}", r.sel());
    };
    let solid = Arc::clone(&r.state().bodies[0].solid);
    let a = &old.edges[edge];
    let b = &solid.edges[e.edge];
    let mid = |x: &planora_kernel::Edge| x.curve.point(0.5 * (x.t0 + x.t1));
    assert!((mid(b) - mid(a) - DVec3::new(50.0, 0.0, 0.0)).length() < 1e-9);
}

// ---------------------------------------------------------------------------------------------
// TP 10 Paket 1, Task 9: Ziehen, Paarwerte, Sprache, Schreibfehler
// ---------------------------------------------------------------------------------------------

fn dialog_mut(r: &mut Rig) -> &mut MeasureDialog {
    r.ws.active_tab_mut()
        .measure_dialog
        .as_mut()
        .expect("Fenster offen")
}

/// Wählt eine sichtbare Ecke der Deckfläche des zweiten Würfels (x = 25..35) und rechnet fertig.
fn choose_corner(r: &mut Rig) -> DVec3 {
    let corners = [(25.0, 0.0), (35.0, 0.0), (25.0, 10.0), (35.0, 10.0)];
    let corner = corners
        .into_iter()
        .map(|(x, y)| DVec3::new(x, y, 10.0))
        .find(|&c| {
            let at = screen(&r.ws.active_tab().state, c);
            r.frame(vec![Event::PointerMoved(at)]);
            matches!(
                r.state().measure_pick.and_then(|m| m.hover),
                Some(MeasureTarget::Point { at, .. }) if at.distance(c) < 1e-9
            )
        })
        .expect("keine Ecke unter dem Zeiger");
    r.click_model_where(
        corner,
        |t| matches!(t, MeasureTarget::Point { at, .. } if at.distance(corner) < 1e-9),
    );
    r.settle();
    corner
}

/// X-Wert von Auswahl 1 im angezeigten Ergebnis.
fn shown_x(r: &Rig) -> Option<f64> {
    r.dialog().result.as_ref()?.sel[0]
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::X)
        .map(|v| v.mm)
}

/// P1-18: Beim Ziehen eines Körpers mit gewählter Ecke stehen in jedem Bild Werte, bis das neue
/// Ergebnis da ist (die alten), statt kurz zu verschwinden.
#[test]
fn dragging_keeps_values_visible() {
    let mut r = Rig::new("planora-messen-ziehen", false);
    let corner = choose_corner(&mut r);
    assert_eq!(shown_x(&r), Some(corner.x));
    dialog_mut(&mut r).set_job_delay(Duration::from_millis(200));
    // Ein Zug in drei Schritten, je ein Bild dazwischen.
    for _ in 0..3 {
        r.state()
            .move_body_dragging(1, DVec3::new(1.0, 0.0, 0.0))
            .unwrap();
        let f = r.frame(vec![]);
        assert!(r.dialog().busy(), "rechnet die verschobene Ecke");
        let x = shown_x(&r).expect("Werte stehen während der Rechnung");
        assert!(f.has(&mm(x)), "Wert {x} im Fenster");
    }
    r.state().end_drag();
    r.ws.active_tab_mut().observe_history(false);
    let start = Instant::now();
    while r.dialog().busy() {
        let f = r.frame(vec![]);
        let x = shown_x(&r).expect("Werte stehen bis zum neuen Ergebnis");
        assert!(f.has(&mm(x)), "Wert {x} im Fenster");
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "rechnet zu lange"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let f = r.frame(vec![]);
    let moved = corner.x + 3.0;
    assert_eq!(shown_x(&r), Some(moved), "neues Ergebnis");
    assert!(f.has(&mm(moved)));
}

/// P1-18: Ändert sich eine gewählte Ecke nur im Rundungsrauschen (1e-12), startet keine neue
/// Rechnung.
#[test]
fn unchanged_point_within_tolerance_does_not_restart() {
    let mut r = Rig::new("planora-messen-rauschen", false);
    let corner = choose_corner(&mut r);
    let generation = r.dialog().generation();
    r.state().move_body(1, DVec3::new(1e-12, 0.0, 0.0)).unwrap();
    r.ws.active_tab_mut().observe_history(false);
    for _ in 0..3 {
        r.frame(vec![]);
    }
    match r.sel()[0] {
        Some(MeasureTarget::Point { at, .. }) => assert!(at.distance(corner) < 1e-9, "{at}"),
        other => panic!("Ecke nicht mehr gewählt: {other:?}"),
    }
    assert_eq!(r.dialog().generation(), generation, "kein neuer Auftrag");
    assert!(!r.dialog().busy());
}

/// P1-25: Ein Klick auf den Paarwert, während das Paar neu rechnet (der alte Wert steht noch),
/// kopiert nichts; nach dem Ergebnis kopiert er den neuen Wert.
#[test]
fn copy_never_returns_a_stale_pair_value() {
    let mut r = Rig::new("planora-messen-kopie-alt", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let f = r.settle();
    assert!(f.has("15,000 mm"));
    dialog_mut(&mut r).set_job_delay(Duration::from_millis(1500));
    r.state().move_body(1, DVec3::new(5.0, 0.0, 0.0)).unwrap();
    r.ws.active_tab_mut().observe_history(false);
    let f = r.frame(vec![]);
    assert!(r.dialog().busy(), "rechnet das verschobene Paar");
    let at = f.at("15,000 mm");
    let f = r.click(at);
    let f2 = r.frame(vec![]);
    assert!(r.dialog().busy(), "Klick fiel in die Rechnung");
    let all: Vec<String> = f.copied.iter().chain(&f2.copied).cloned().collect();
    assert!(all.is_empty(), "alter Wert kopiert: {all:?}");
    assert!(!f2.has(&tr("measure-copied")));
    let f = r.settle();
    let at = f.at("20,000 mm");
    let f = r.click(at);
    let f2 = r.frame(vec![]);
    let all: Vec<String> = f.copied.iter().chain(&f2.copied).cloned().collect();
    assert_eq!(all, vec!["20,000 mm".to_string()]);
}

/// P1-24 (Review-Schwerpunkt 2): Wechselt die Sprache, während gerechnet wird, zeigt schon das
/// nächste Bild die Beschriftungen und den Fehlertext eines Werts in der neuen Sprache (die
/// Werte halten nur Kennungen, übersetzt wird beim Zeichnen). Die Sprache wechselt nur für den
/// Test-Thread (`with_lang`); die Rechen-Threads bleiben bei Deutsch.
#[test]
fn language_switch_while_computing_updates_labels_and_errors() {
    use measure_dialog::{Value, ValueHint, ValueId};
    let mut r = Rig::new("planora-messen-sprache", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let f = r.settle();
    let de_distance = tr("measure-value-distance");
    assert!(f.has(&de_distance));
    // Auswahl 1 zeigt einen Wert mit Fehlertext.
    dialog_mut(&mut r).set_values(
        0,
        vec![Value::with_hint(ValueId::Area, ValueHint::NotPlanar)],
    );
    dialog_mut(&mut r).set_job_delay(Duration::from_secs(5));
    r.state().move_body(1, DVec3::new(2.0, 0.0, 0.0)).unwrap();
    r.ws.active_tab_mut().observe_history(false);
    let f = r.frame(vec![]);
    assert!(r.dialog().busy(), "rechnet");
    assert!(f.has(&tr("measure-profile-not-planar")));
    let en = planora_i18n::english();
    let (distance, hint) = planora_i18n::with_lang(&en, || {
        (
            tr("measure-value-distance"),
            tr("measure-profile-not-planar"),
        )
    });
    assert_ne!(distance, de_distance, "Englisch unterscheidet sich");
    let f = planora_i18n::with_lang(&en, || r.frame(vec![]));
    assert!(r.dialog().busy(), "rechnet noch");
    assert!(f.has(&distance), "Beschriftung auf Englisch");
    assert!(!f.has(&de_distance), "keine deutsche Beschriftung mehr");
    assert!(f.has(&hint), "Fehlertext auf Englisch");
}

/// P1-35: Lässt sich `config.json` nicht schreiben, sagt es eine Meldung, auch wenn das Fenster
/// im selben Bild schließt.
#[test]
fn measure_settings_write_error_is_shown() {
    let mut r = Rig::new("planora-messen-schreibfehler", false);
    // Der Konfigurationspfad zeigt auf einen Ordner.
    let dir = r.ws.config_path.with_extension("ordner");
    std::fs::create_dir_all(&dir).unwrap();
    r.ws.config_path = dir;
    let at = r.frame(vec![]).at(&tr("measure-snap"));
    let ev = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![ev(true)]);
    let mut close = vec![ev(false)];
    close.extend(key(Key::Escape));
    r.frame(close);
    assert!(r.ws.active_tab().measure_dialog.is_none(), "Fenster zu");
    assert_eq!(
        r.ws.active_tab().state.message,
        Some(tr("measure-settings-not-saved"))
    );
}

/// P1-33 (Spec Punkt 33): Ein Profil hat keine Tiefe. Der Winkel zu einer Ebene fehlte bisher
/// still; jetzt zeigt die Zeile den Hinweis „Das Profil hat keine Tiefe.“, nie NaN.
#[test]
fn profile_without_depth_shows_a_hint() {
    use planora_kernel::Curve;
    use planora_measure::Element;
    let q = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 0.0),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    let lp = (0..4)
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            (
                Curve::Line {
                    origin: a,
                    dir: (b - a).normalize(),
                },
                0.0,
                a.distance(b),
            )
        })
        .collect();
    let profile = Element::Profile {
        loops: vec![lp],
        frame: planora_math::Frame::WORLD,
    };
    let plane = Element::Plane {
        frame: planora_math::Frame {
            origin: DVec3::new(0.0, 0.0, 20.0),
            ..planora_math::Frame::WORLD
        },
    };
    let r = measure_dialog::compute_pair(&profile, &plane, &|| false).expect("not cancelled");
    let angle = r
        .pair
        .iter()
        .find(|v| v.id == measure_dialog::ValueId::Angle)
        .expect("angle row")
        .clone();
    assert_eq!(angle.hint, Some(measure_dialog::ValueHint::NoDepth));
    assert!(r.angle.is_none());
    // Umgekehrte Reihenfolge ebenso.
    let r = measure_dialog::compute_pair(&plane, &profile, &|| false).expect("not cancelled");
    assert!(
        r.pair
            .iter()
            .any(|v| v.hint == Some(measure_dialog::ValueHint::NoDepth))
    );

    let mut rig = Rig::new("planora-messen-ohne-tiefe", false);
    rig.click_model(top(0.0));
    rig.settle();
    rig.ws
        .active_tab_mut()
        .measure_dialog
        .as_mut()
        .unwrap()
        .set_values(0, vec![angle]);
    let f = rig.frame(vec![]);
    assert!(f.has(&tr("measure-profile-no-depth")), "hint shown");
    assert!(f.seen.iter().all(|s| !s.text.contains("NaN")), "no NaN");
}

/// Korrektur 1 (Spec 25): Eine neu geklickte Auswahl zeigt bis zu ihrem Ergebnis keine Werte
/// der vorigen Auswahl (nur beim Nachführen derselben Auswahl bleiben die alten stehen).
#[test]
fn newly_clicked_selection_shows_no_old_values() {
    let mut r = Rig::new("planora-messen-neu-geklickt", true);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    r.settle();
    assert!(!r.dialog().result.as_ref().unwrap().sel[1].is_empty());
    dialog_mut(&mut r).set_job_delay(Duration::from_millis(500));
    let f = click_and_look(&mut r, top(45.0));
    assert!(r.dialog().busy(), "rechnet die neue Auswahl 2");
    let res = r.dialog().result.as_ref().expect("Auswahl 1 steht");
    assert!(res.sel[1].is_empty(), "alte Werte: {:?}", res.sel[1]);
    assert!(!res.sel[0].is_empty(), "Auswahl 1 behält ihre Werte");
    assert!(f.has(&tr("measure-computing")));
    let f = r.settle();
    assert!(!r.dialog().result.as_ref().unwrap().sel[1].is_empty());
    assert!(f.has("35,000 mm"));
}

// ---------------------------------------------------------------------------------------------
// Task 15: Testlücken 10a (P1-38, Z-10a-6)
// ---------------------------------------------------------------------------------------------

/// Haupteinheit Zoll: Abstand, Fläche und Randlänge in Zoll mit drei Nachkommastellen.
#[test]
fn values_in_inch_use_inch_and_three_decimals() {
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let mut r = Rig::new("planora-messen-zoll", false);
        assert_eq!(r.dialog().precision, 3);
        r.click_model(top(0.0));
        let f = r.settle();
        assert!(f.has("0,155 in²"), "Deckfläche 100 mm²");
        assert!(f.has("1,575 in"), "Randlänge 40 mm");
        r.click_model(top(25.0));
        let f = r.settle();
        assert!(f.has("0,591 in"), "Abstand 15 mm");
        assert!(!f.seen.iter().any(|s| s.text.contains(" mm")), "kein mm");
    });
}

/// Zweite Einheit bei Flächen: Quadrateinheit in der Klammer (cm², in²).
#[test]
fn area_bracket_value_uses_square_units() {
    let mut r = Rig::new("planora-messen-flaeche-klammer", false);
    r.click_model(top(0.0));
    r.settle();
    dialog_mut(&mut r).secondary = Some(planora_app::measure_format::SecondaryUnit::Cm);
    let f = r.frame(vec![]);
    assert!(f.has("100,000 mm² (1,000 cm²)"), "Fläche in cm²");
    assert!(f.has("40,000 mm (4,000 cm)"), "Länge in cm");
    dialog_mut(&mut r).secondary = Some(planora_app::measure_format::SecondaryUnit::In);
    let f = r.frame(vec![]);
    assert!(f.has("100,000 mm² (0,155 in²)"), "Fläche in in²");
}

/// Halbe Scheibe r = 5, Dicke 4: zwei Bogenkanten (Halbkreis) und eine halbe Zylinderfläche.
fn half_disc() -> Arc<planora_kernel::Solid> {
    use planora_kernel::{Profile, ProfileLoop, Segment, extrude};
    use planora_math::DVec2;
    let outer = ProfileLoop {
        start: DVec2::new(5.0, 0.0),
        segments: vec![
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: std::f64::consts::PI,
            },
            Segment::Line {
                to: DVec2::new(5.0, 0.0),
            },
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    Arc::new(
        extrude(
            &profile,
            &planora_math::Frame::WORLD,
            4.0,
            &planora_math::Tolerance::default(),
        )
        .unwrap(),
    )
}

/// Bogenkante ohne Vollkreis: Länge, Radius, Durchmesser, aber keine Mittelpunktzeilen (Spec §6);
/// ihr Mittelpunkt zählt trotzdem für das Kreispaar (Mittenabstand).
#[test]
fn arc_without_full_circle_shows_radius_and_center() {
    use measure_dialog::ValueId;
    use planora_measure::Element;
    let solid = half_disc();
    let arc = solid
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, planora_kernel::Curve::Circle { frame, .. } if frame.origin.z.abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Bogenkante unten");
    let el = Element::Edge {
        solid: solid.clone(),
        edge: arc,
    };
    let values = measure_dialog::single_values(&el);
    let ids: Vec<ValueId> = values.iter().map(|v| v.id).collect();
    assert_eq!(
        ids,
        [ValueId::Length, ValueId::Radius, ValueId::Diameter],
        "{values:?}"
    );
    let get = |id| values.iter().find(|v| v.id == id).unwrap().mm;
    assert!((get(ValueId::Length) - 5.0 * std::f64::consts::PI).abs() < 1e-9);
    assert!((get(ValueId::Radius) - 5.0).abs() < 1e-12);
    assert!((get(ValueId::Diameter) - 10.0).abs() < 1e-12);
    // Mittelpunkt im Kreispaar: Bogen gegen einen Punkt 7 über seiner Mitte.
    let r = measure_dialog::compute(
        &[Some(el), Some(Element::Point(DVec3::new(0.0, 0.0, 7.0)))],
        &|| false,
    )
    .unwrap();
    let pair = |id| r.pair.iter().find(|v| v.id == id).map(|v| v.mm);
    assert!(
        pair(ValueId::CenterDistance).is_none(),
        "ein Punkt hat keinen Radius"
    );
    let other = Element::Edge {
        solid: solid.clone(),
        edge: solid
            .edges
            .iter()
            .find(|(_, e)| {
                matches!(e.curve, planora_kernel::Curve::Circle { frame, .. } if (frame.origin.z - 4.0).abs() < 1e-9)
            })
            .map(|(id, _)| id)
            .expect("Bogenkante oben"),
    };
    let r = measure_dialog::compute(
        &[
            Some(Element::Edge {
                solid: solid.clone(),
                edge: arc,
            }),
            Some(other),
        ],
        &|| false,
    )
    .unwrap();
    let pair = |id| r.pair.iter().find(|v| v.id == id).map(|v| v.mm);
    assert!((pair(ValueId::CenterDistance).unwrap() - 4.0).abs() < 1e-9);
}

/// Kreisringfläche (Scheibe r 10 mit Loch r 4): Fläche und Randlänge beider Ränder, kein
/// Radius und kein Mittelpunkt (zwei Ränder sind keine Kreisfläche).
#[test]
fn annulus_face_shows_area_and_loop_length() {
    use measure_dialog::ValueId;
    use planora_kernel::{Profile, ProfileLoop, Surface, extrude};
    use planora_math::DVec2;
    use std::f64::consts::PI;
    let profile = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, 10.0),
        holes: vec![ProfileLoop::circle(DVec2::ZERO, 4.0)],
    };
    let solid = Arc::new(
        extrude(
            &profile,
            &planora_math::Frame::WORLD,
            2.0,
            &planora_math::Tolerance::default(),
        )
        .unwrap(),
    );
    let face = solid
        .faces
        .iter()
        .find(|(_, f)| {
            matches!(f.surface, Surface::Plane { frame } if (frame.origin.z - 2.0).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Deckfläche");
    let values = measure_dialog::single_values(&planora_measure::Element::Face { solid, face });
    let ids: Vec<ValueId> = values.iter().map(|v| v.id).collect();
    assert_eq!(ids, [ValueId::Area, ValueId::LoopLength], "{values:?}");
    let get = |id| values.iter().find(|v| v.id == id).unwrap().mm;
    assert!((get(ValueId::Area) - PI * (100.0 - 16.0)).abs() < 1e-6);
    assert!((get(ValueId::LoopLength) - 2.0 * PI * 14.0).abs() < 1e-6);
}

/// Überfahren eines Werts zeigt den Hinweis zum Kopieren und hebt die Messung hervor.
#[test]
fn value_tooltip_is_shown_on_hover() {
    let mut r = Rig::new("planora-messen-hinweis", false);
    r.click_model(top(0.0));
    r.click_model(top(25.0));
    let f = r.settle();
    let hint = tr("measure-copy-hint");
    assert!(!f.has(&hint), "ohne Zeiger kein Hinweis");
    // Der Wert im Fenster (das gleiche Schild in der Ansicht liegt links davon).
    let at = f
        .seen
        .iter()
        .filter(|s| s.text == "15,000 mm" && s.rect.center().x > 700.0)
        .map(|s| s.rect.center())
        .next()
        .expect("Wert im Fenster");
    // Zeiger hin und ruhig halten (der Hinweis kommt nach der Verzögerung von egui).
    r.frame(vec![Event::PointerMoved(at)]);
    let mut shown = false;
    for _ in 0..40 {
        if r.frame(vec![]).has(&hint) {
            shown = true;
            break;
        }
    }
    assert!(shown, "Hinweis beim Überfahren");
    assert_eq!(
        r.dialog().hovered_value,
        Some(measure_dialog::ValueId::Distance)
    );
}

/// Strg gehalten: Der Klick auf eine Kante rastet auf ihren nächsten Fangpunkt (hier die
/// Kantenmitte), auch weiter als 8 px davon entfernt (Spec 10a §5).
#[test]
fn ctrl_click_snaps_to_the_nearest_snap_point() {
    let mut r = Rig::new("planora-messen-strg", false);
    // Punkt auf der vorderen oberen Kante, näher an der Mitte (5, 0, 10) als am Ende.
    let on = DVec3::new(3.5, 0.0, 10.0);
    let mid = DVec3::new(5.0, 0.0, 10.0);
    // Ohne Taste trifft der Zeiger dort die Kante selbst (kein Fangpunkt in 8 px).
    let at = r.find_hover(on, |t| matches!(t, MeasureTarget::Edge(_)));
    r.hold(Modifiers::CTRL | Modifiers::COMMAND);
    r.frame(vec![Event::PointerMoved(at)]);
    assert!(
        matches!(
            r.state().measure_pick.and_then(|m| m.hover),
            Some(MeasureTarget::Point { at, .. }) if at.distance(mid) < 1e-9
        ),
        "mit Strg zeigt der Zeiger den Fangpunkt"
    );
    r.click(at);
    r.hold(Modifiers::NONE);
    match r.sel()[0] {
        Some(MeasureTarget::Point { at, snap, .. }) => {
            assert!(at.distance(mid) < 1e-9, "{at}");
            assert_eq!(snap, Some(planora_app::measure_target::SnapKind::Mid));
        }
        other => panic!("kein Fangpunkt: {other:?}"),
    }
    let f = r.settle();
    assert!(f.has(&mm(5.0)), "X der Kantenmitte");
}

/// Umschalt gehalten: keine Fangsymbole, und der Klick nahe der Kantenmitte wählt die ganze
/// Kante statt des Fangpunkts (Spec 10a §5).
#[test]
fn shift_click_hides_snap_points_and_picks_the_whole_element() {
    let mut r = Rig::new("planora-messen-umschalt", false);
    let mid = DVec3::new(5.0, 0.0, 10.0);
    // Ohne Taste über der Kante: ihre Fangsymbole (Kreis = Mitte) sind zu sehen.
    let on_edge = r.find_hover(DVec3::new(3.5, 0.0, 10.0), |t| {
        matches!(t, MeasureTarget::Edge(_))
    });
    let with_marks = r.frame(vec![Event::PointerMoved(on_edge)]).circles;
    // Nahe der Mitte rastet der Zeiger ohne Taste auf den Fangpunkt.
    let at = r.find_hover(
        DVec3::new(5.2, 0.0, 10.0),
        |t| matches!(t, MeasureTarget::Point { at, .. } if at.distance(mid) < 1e-9),
    );
    r.hold(Modifiers::SHIFT);
    let f = r.frame(vec![Event::PointerMoved(on_edge)]);
    assert!(
        f.circles < with_marks,
        "Fangsymbole ausgeblendet ({} statt {with_marks})",
        f.circles
    );
    r.frame(vec![Event::PointerMoved(at)]);
    assert!(matches!(
        r.state().measure_pick.and_then(|m| m.hover),
        Some(MeasureTarget::Edge(_))
    ));
    r.click(at);
    r.hold(Modifiers::NONE);
    assert!(
        matches!(r.sel()[0], Some(MeasureTarget::Edge(_))),
        "{:?}",
        r.sel()
    );
    let f = r.settle();
    assert!(f.has(&mm(10.0)), "Länge der ganzen Kante");
}
