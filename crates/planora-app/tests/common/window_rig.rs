//! Gemeinsamer Aufbau für Fenster, die in der Ansicht Flächen wählen (Schale, Fläche versetzen,
//! Fläche ersetzen, Drücken/Ziehen): die ganze App mit echten Tasten und Mausklicks.

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::extrude_grip::{Pointer, grip_input, grip_point, world_for};
use planora_app::keymap::Action;
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::{BodyRef, FeatureKind, Snapshot};
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, OrbitCamera, Pick};

pub const SIZE: Vec2 = vec2(1920.0, 1080.0);
pub const NONE: Modifiers = Modifiers::NONE;

#[derive(Clone, Debug)]
pub struct Seen {
    pub text: String,
    pub rect: Rect,
}

pub fn walk(shape: &egui::epaint::Shape, out: &mut Vec<Seen>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        egui::epaint::Shape::Text(t) => out.push(Seen {
            text: t.galley.text().to_string(),
            rect: Rect::from_min_size(t.pos, t.galley.size()),
        }),
        _ => {}
    }
}

/// Die Bezeichnung `text` (ganz links; gleichnamige Werte in Auswahllisten stehen rechts).
pub fn label_of(seen: &[Seen], text: &str) -> Rect {
    seen.iter()
        .filter(|s| s.text == text)
        .min_by(|a, b| {
            a.rect
                .left()
                .total_cmp(&b.rect.left())
                .then(a.rect.top().total_cmp(&b.rect.top()))
        })
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", all(seen)))
        .rect
}

pub fn has(seen: &[Seen], text: &str) -> bool {
    seen.iter().any(|s| s.text == text)
}

pub fn all(seen: &[Seen]) -> String {
    seen.iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

pub fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: NONE,
    }
}

pub fn ws() -> Workspace {
    let root = super::temp_root("planora-window");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

pub struct Rig {
    pub ctx: egui::Context,
    pub app: PlanoraApp,
    pub time: f64,
    /// Wann die App nach dem letzten Bild wieder zeichnen will.
    pub repaint: std::time::Duration,
    /// Größe des Programmfensters.
    pub size: Vec2,
}

impl Rig {
    pub fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
            repaint: std::time::Duration::MAX,
            size: SIZE,
        };
        rig.settle();
        rig
    }

    pub fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    pub fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    pub fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        let mut seen = Vec::new();
        for s in &self.draw(events) {
            walk(s, &mut seen);
        }
        seen
    }

    /// Alles, was das nächste Bild ohne Eingaben zeichnet.
    pub fn shapes(&mut self) -> Vec<egui::epaint::Shape> {
        self.draw(vec![])
    }

    fn draw(&mut self, events: Vec<Event>) -> Vec<egui::epaint::Shape> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let shapes = out.shapes.iter().map(|c| c.shape.clone()).collect();
        self.repaint = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(std::time::Duration::MAX, |v| v.repaint_delay);
        out.drop_without_applying_deltas();
        shapes
    }

    pub fn settle(&mut self) -> Vec<Seen> {
        self.frame(vec![]);
        self.frame(vec![]);
        self.frame(vec![])
    }

    pub fn press(&mut self, k: Key) {
        self.frame(vec![key(k, NONE)]);
        self.settle();
    }

    pub fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }

    /// Der Text `text` unter dem Fenstertitel `title` (der zuletzt gezeichnete, also oben
    /// liegende, etwa im Aufklappmenü).
    pub fn in_window(&mut self, title: &str, text: &str) -> Option<Rect> {
        let seen = self.settle();
        let t = seen.iter().find(|s| s.text == title)?.rect;
        seen.iter()
            .rfind(|s| s.text == text && s.rect.top() > t.top() - 1.0)
            .map(|s| s.rect)
    }

    pub fn click_text(&mut self, title: &str, text: &str) {
        let r = self
            .in_window(title, text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt in „{title}“: {}", all(&self.settle())));
        self.click(r.center());
    }

    /// Wählt in der Auswahlliste, die gerade `current` zeigt, den Eintrag `choice`.
    pub fn choose(&mut self, title: &str, current: &str, choice: &str) {
        self.click_text(title, current);
        self.click_text(title, choice);
        self.settle();
    }

    /// Tippt `text` Zeichen für Zeichen (ein Zeichen je Bild) in das Feld rechts neben der
    /// Bezeichnung `label` (alles ersetzt), ohne Enter.
    pub fn type_beside(&mut self, title: &str, label: &str, text: &str) {
        let seen = self.settle();
        let t = seen.iter().find(|s| s.text == title).expect("Fenster").rect;
        let below: Vec<Seen> = seen
            .iter()
            .filter(|s| s.rect.top() > t.top())
            .cloned()
            .collect();
        let l = label_of(&below, label);
        let field = seen
            .iter()
            .filter(|s| {
                s.rect.left() > l.right() + 2.0 && (s.rect.center().y - l.center().y).abs() < 6.0
            })
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .unwrap_or_else(|| panic!("kein Feld neben „{label}“"))
            .rect;
        self.click(field.center());
        self.frame(vec![key(Key::A, Modifiers::COMMAND)]);
        for c in text.chars() {
            self.frame(vec![Event::Text(c.to_string())]);
        }
        self.frame(vec![]);
    }

    /// Klick auf die Fläche `face` des Körpers `body` in der Ansicht.
    pub fn pick(&mut self, body: usize, face: Id<Face>) {
        let at = Pick::Face(FaceRef { body, face });
        let wahl = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        wahl.clicked = Some(PlaneClick::View(at));
        self.settle();
    }

    /// Wahl eines ganzen Körpers im Browser.
    pub fn pick_body(&mut self, body: usize) {
        self.st().select_single_body(Some(body));
        self.settle();
    }
}

/// Quader 40×30×20 mit der Ecke in `origin`.
pub fn quader(s: &mut AppState, name: &str, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin,
    };
    let feature = s.document.add_feature(name, kind).unwrap();
    s.refresh();
    BodyRef { feature, index: 0 }
}

/// Die Fläche des Körpers `body` mit der Außennormale `n` (Quader).
pub fn face(s: &AppState, body: usize, n: DVec3) -> Id<Face> {
    let solid = &s.bodies[body].solid;
    let hit = solid.faces.iter().find(|(_, f)| {
        let v = f.surface.normal(0.0, 0.0) * if f.same_sense { 1.0 } else { -1.0 };
        v.dot(n) > 0.999
    });
    hit.expect("Fläche").0
}

/// Wie viele Flächen die Ansicht als gewählt hervorhebt.
pub fn marked(rig: &mut Rig) -> usize {
    rig.st().dialog_marks.len()
}

pub fn wait_ready(rig: &mut Rig) {
    let start = std::time::Instant::now();
    loop {
        rig.settle();
        let busy = rig.st().extrude_preview.as_ref().is_some_and(|p| p.busy());
        if !busy {
            return;
        }
        assert!(start.elapsed().as_secs() < 60, "Vorschau hängt");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// ---- Ein Befehl zur Zeit (Gesamtprüfung) ------------------------------------------------------

pub fn run_action(rig: &mut Rig, a: Action) {
    commands::run_action_from(rig.app.ws_mut(), a, commands::Origin::Menu);
    rig.settle();
}

/// Die App mit einem Quader ohne Vorauswahl.
pub fn box_rig() -> (Rig, BodyRef) {
    let mut w = ws();
    let b = quader(&mut w.active_tab_mut().state, "Quader 1", DVec3::ZERO);
    w.active_tab_mut().state.set_selection(None);
    w.active_tab_mut().state.selected_body = None;
    w.observe_history(false);
    (Rig::new(w), b)
}

/// Kleinste und größte Ecke des Körpers.
pub fn bounds(s: &AppState, body: usize) -> (DVec3, DVec3) {
    let points = s.bodies[body].solid.vertices.iter().map(|(_, v)| v.point);
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

/// Höchster Punkt der benutzten Dreiecke.
pub fn mesh_top(meshes: &[planora_mesh::Mesh]) -> f64 {
    let points = meshes
        .iter()
        .flat_map(|m| m.indices.iter().map(|i| m.positions[*i as usize].z));
    points.fold(f64::NEG_INFINITY, f64::max)
}

/// Zieht den ersten Pfeil ohne Bild dazwischen über die Werte `to`, lässt los und zeichnet.
pub fn drag_grip(rig: &mut Rig, to: &[f64]) {
    let rect = Rect::from_min_size(Pos2::ZERO, SIZE);
    let s = rig.st();
    let target = glam::Vec3::new(20.0, 15.0, 20.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 200.0, 0.6, 0.5);
    s.camera_mut().set_viewport(SIZE.x, SIZE.y);
    let held = |p: Pos2, pressed: bool| Pointer {
        down: true,
        pressed,
        pos: Some(p),
        ..Pointer::default()
    };
    let from = grip_point(s, rect, 0).expect("Griff im Bild");
    grip_input(s, rect, Some(from), held(from, true));
    let mut at = from;
    for v in to {
        at = world_for(s, rect, 0, from, *v).expect("Ziel im Bild");
        grip_input(s, rect, Some(at), held(at, false));
    }
    grip_input(s, rect, Some(at), Pointer::default());
    rig.settle();
}

/// Das abgebrochene Fenster hinterließ nichts: Modell, Verlauf und Ansicht wie vorher.
pub fn assert_clean(rig: &mut Rig, before: &Snapshot, steps: usize) {
    let tab = rig.tab();
    assert!(tab.dialog.is_none() && tab.feature_dialog.is_none());
    assert_eq!(tab.history().undo_len(), steps);
    let s = &tab.state;
    assert!(s.document.snapshot().same_content(before));
    assert!(s.dialog_marks.is_empty() && s.plane_pick.is_none());
    assert!(s.extrude_preview.is_none() && s.extrude_grip.is_none());
}
