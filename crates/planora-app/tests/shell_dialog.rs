//! Fenster „Schale“ (TP 13 Etappe 1, Entwurf §6.1): Felder und Vorgaben, Wahl von Flächen und
//! Körpern, Tangentenkette, Anlegen als ein Rückgängig-Schritt, Esc ohne Spuren, Befehlsbox und
//! Sperrgrund. Mit der ganzen App, echten Tasten und Mausklicks.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_box;
use planora_app::command_catalog::availability;
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::{Action, Area};
use planora_app::plane_dialog::PlaneClick;
use planora_app::shell_dialog::ShellForm;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::{
    BodyMove, BodyRef, FeatureId, FeatureKind, FeatureStatus, FieldKey, Motion, ShellDirection,
    ShellKind, ShellSpec, SketchPlane, Space, StandardPlane,
};
use planora_i18n::{english, with_lang};
use planora_kernel::{Face, Id};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, Pick};

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const NONE: Modifiers = Modifiers::NONE;
const TITLE: &str = "Schale";

// ---- Hilfen ---------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Seen {
    text: String,
    rect: Rect,
}

fn walk(shape: &egui::epaint::Shape, out: &mut Vec<Seen>) {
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
fn label_of(seen: &[Seen], text: &str) -> Rect {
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

fn has(seen: &[Seen], text: &str) -> bool {
    seen.iter().any(|s| s.text == text)
}

fn all(seen: &[Seen]) -> String {
    seen.iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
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

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: NONE,
    }
}

fn ws() -> Workspace {
    let root = common::temp_root("planora-shell-dialog");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
    /// Wann die App nach dem letzten Bild wieder zeichnen will.
    repaint: std::time::Duration,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
            repaint: std::time::Duration::MAX,
        };
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let mut seen = Vec::new();
        for c in &out.shapes {
            walk(&c.shape, &mut seen);
        }
        self.repaint = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(std::time::Duration::MAX, |v| v.repaint_delay);
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self) -> Vec<Seen> {
        self.frame(vec![]);
        self.frame(vec![]);
        self.frame(vec![])
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k, NONE)]);
        self.settle();
    }

    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }

    /// Der Text `text` unter dem Fenstertitel `title` (der zuletzt gezeichnete, also oben
    /// liegende, etwa im Aufklappmenü).
    fn in_window(&mut self, title: &str, text: &str) -> Option<Rect> {
        let seen = self.settle();
        let t = seen.iter().find(|s| s.text == title)?.rect;
        seen.iter()
            .rfind(|s| s.text == text && s.rect.top() > t.top() - 1.0)
            .map(|s| s.rect)
    }

    fn click_text(&mut self, title: &str, text: &str) {
        let r = self
            .in_window(title, text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt in „{title}“: {}", all(&self.settle())));
        self.click(r.center());
    }

    /// Wählt in der Auswahlliste, die gerade `current` zeigt, den Eintrag `choice`.
    fn choose(&mut self, title: &str, current: &str, choice: &str) {
        self.click_text(title, current);
        self.click_text(title, choice);
        self.settle();
    }

    /// Tippt `text` Zeichen für Zeichen (ein Zeichen je Bild) in das Feld rechts neben der
    /// Bezeichnung `label` (alles ersetzt), ohne Enter.
    fn type_beside(&mut self, title: &str, label: &str, text: &str) {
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

    fn form(&mut self) -> &mut ShellForm {
        match self.tab().dialog.as_mut() {
            Some(CreateDialog::Shell(f)) => f,
            d => panic!("kein Fenster „Schale“: {d:?}"),
        }
    }

    fn open(&mut self) -> Vec<Seen> {
        commands::run_action_from(self.app.ws_mut(), Action::Shell, commands::Origin::Menu);
        self.settle()
    }

    /// Klick auf die Fläche `face` des Körpers `body` in der Ansicht.
    fn pick(&mut self, body: usize, face: Id<Face>) {
        let at = Pick::Face(FaceRef { body, face });
        let wahl = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        wahl.clicked = Some(PlaneClick::View(at));
        self.settle();
    }

    /// Wahl eines ganzen Körpers im Browser.
    fn pick_body(&mut self, body: usize) {
        self.st().select_single_body(Some(body));
        self.settle();
    }

    /// Die letzte Schale im Dokument.
    fn shell(&mut self) -> (FeatureId, ShellSpec) {
        let f = self.st().document.features().last().unwrap().clone();
        match f.kind {
            FeatureKind::Shell(s) => {
                assert_eq!(f.status, FeatureStatus::Ok);
                (f.id, s)
            }
            k => panic!("{k:?}"),
        }
    }
}

/// Quader 40×30×20 mit der Ecke in `origin`.
fn quader(s: &mut AppState, name: &str, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin,
    };
    let feature = s.document.add_feature(name, kind).unwrap();
    s.refresh();
    BodyRef { feature, index: 0 }
}

/// Die Fläche des Körpers `body` mit der Außennormale `n` (Quader).
fn face(s: &AppState, body: usize, n: DVec3) -> Id<Face> {
    let solid = &s.bodies[body].solid;
    let hit = solid.faces.iter().find(|(_, f)| {
        let v = f.surface.normal(0.0, 0.0) * if f.same_sense { 1.0 } else { -1.0 };
        v.dot(n) > 0.999
    });
    hit.expect("Fläche").0
}

/// Offenes Fenster mit einem Quader ohne Vorauswahl.
fn open_rig() -> (Rig, BodyRef) {
    let mut w = ws();
    let b = quader(&mut w.active_tab_mut().state, "Quader 1", DVec3::ZERO);
    w.active_tab_mut().state.set_selection(None);
    w.active_tab_mut().state.selected_body = None;
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.open();
    (rig, b)
}

/// Wie viele Flächen die Ansicht als gewählt hervorhebt.
fn marked(rig: &mut Rig) -> usize {
    rig.st().dialog_marks.len()
}

// ---- Tests ----------------------------------------------------------------------------------

#[test]
fn fields_in_order_with_defaults() {
    let (mut rig, _) = open_rig();
    let seen = rig.settle();
    assert!(has(&seen, TITLE), "{}", all(&seen));
    let order = [
        "Flächen/Körper",
        "Tangentenkette",
        "Wandungstyp",
        "Innere Dicke",
        "Richtung",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{order:?} {tops:?}");
    assert!(has(&seen, "Scharfkantige Schale") && has(&seen, "Innen"));
    assert!(!has(&seen, "Äußere Dicke"), "gilt bei „Innen“ nicht");
    let f = rig.form();
    assert!(f.tangent_chain);
    assert_eq!(f.kind, ShellKind::Sharp);
    assert_eq!(f.direction, ShellDirection::Inside);
    assert_eq!(f.value(FieldKey::InnereDicke), 0.0);
    assert_eq!(f.value(FieldKey::AeussereDicke), 0.0);
}

#[test]
fn english_labels_match_fusion_names() {
    with_lang(&english(), || {
        let (mut rig, _) = open_rig();
        rig.form().direction = ShellDirection::Both;
        let seen = rig.settle();
        for t in [
            "Shell",
            "Faces/Body",
            "Tangent Chain",
            "Shell Type",
            "Sharp Offset",
            "Inside Thickness",
            "Outside Thickness",
            "Direction",
            "Both",
        ] {
            assert!(has(&seen, t), "{t}: {}", all(&seen));
        }
    });
}

#[test]
fn direction_shows_thickness() {
    let (mut rig, _) = open_rig();
    for (dir, inside, outside) in [
        (ShellDirection::Inside, true, false),
        (ShellDirection::Outside, false, true),
        (ShellDirection::Both, true, true),
    ] {
        rig.form().direction = dir;
        let seen = rig.settle();
        assert_eq!(has(&seen, "Innere Dicke"), inside, "{dir:?}");
        assert_eq!(has(&seen, "Äußere Dicke"), outside, "{dir:?}");
    }
    // Über die Auswahlliste, wie der Nutzer.
    rig.choose(TITLE, "Beide", "Außen");
    assert_eq!(rig.form().direction, ShellDirection::Outside);
}

#[test]
fn ok_blocked_at_zero() {
    let (mut rig, b) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.press(Key::Enter);
    assert!(
        rig.tab().dialog.is_some(),
        "Dicke 0: Eingabe legt nichts an"
    );
    assert_eq!(rig.st().document.features().len(), 1);
    // Auch eine negative Dicke nicht.
    rig.type_beside(TITLE, "Innere Dicke", "-2");
    rig.press(Key::Enter);
    assert_eq!(rig.st().document.features().len(), 1);
    rig.type_beside(TITLE, "Innere Dicke", "2");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "geschlossen");
    let (_, s) = rig.shell();
    assert_eq!((s.inside, s.bodies()), (2.0, vec![b]));
    assert_eq!(s.targets[0].faces.len(), 1);
}

#[test]
fn ok_blocked_without_pick() {
    let (mut rig, _) = open_rig();
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 1);
}

#[test]
fn face_replaces_its_body_and_back() {
    let (mut rig, b) = open_rig();
    let other = quader(rig.st(), "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    rig.pick_body(1);
    rig.pick_body(0);
    let faces = |rig: &mut Rig| -> Vec<(BodyRef, usize)> {
        let t = rig.form().targets();
        t.iter().map(|t| (t.body, t.faces.len())).collect()
    };
    assert_eq!(faces(&mut rig), [(other, 0), (b, 0)]);
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!(faces(&mut rig), [(other, 0), (b, 1)], "Fläche statt Körper");
    rig.pick_body(1);
    rig.pick_body(0);
    let now = faces(&mut rig);
    assert!(now.contains(&(b, 0)), "Körper statt Fläche: {now:?}");
}

#[test]
fn click_again_removes() {
    let (mut rig, _) = open_rig();
    let (top, side) = (face(rig.st(), 0, DVec3::Z), face(rig.st(), 0, DVec3::X));
    rig.pick(0, top);
    rig.pick(0, side);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (2, 2));
    rig.pick(0, top);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (1, 1));
    rig.pick(0, side);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (0, 0));
}

#[test]
fn preselection_is_taken() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let b = quader(s, "Quader 1", DVec3::ZERO);
    let top = face(s, 0, DVec3::Z);
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face: top })));
    let mut rig = Rig::new(w);
    rig.open();
    let t = rig.form().targets();
    assert_eq!((t.len(), t[0].body, t[0].faces.len()), (1, b, 1));
    // Ein ganzer Körper.
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let b = quader(s, "Quader 1", DVec3::ZERO);
    s.set_selection(None);
    s.select_single_body(Some(0));
    let mut rig = Rig::new(w);
    rig.open();
    let t = rig.form().targets();
    assert_eq!((t.len(), t[0].body, t[0].faces.len()), (1, b, 0));
}

/// Quader mit verrundeten senkrechten Kanten: Die acht Wände hängen glatt zusammen (S6).
#[test]
fn chain_marks_all_but_stores_one() {
    let (mut rig, _) = open_rig();
    rig.press(Key::Escape);
    let s = rig.st();
    let edges: Vec<_> = {
        let solid = &s.bodies[0].solid;
        let up = |e: &planora_kernel::Edge| {
            let (a, b) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            (a - b).truncate().length() < 1e-9
        };
        let all = solid.edges.iter();
        all.filter(|(_, e)| up(e)).map(|(id, _)| id).collect()
    };
    assert_eq!(edges.len(), 4);
    let art = planora_feature::BlendArt::Rundung { radius: 5.0 };
    s.add_blend(0, &edges, art, false).unwrap();
    s.set_selection(None);
    s.selected_body = None;
    rig.settle();
    rig.open();
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (1, 8));
    // Ein Klick auf ein anderes Glied der Kette nimmt sie wieder heraus.
    let next = face(rig.st(), 0, DVec3::Y);
    rig.pick(0, next);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (0, 0));
    rig.pick(0, side);
    rig.form().tangent_chain = false;
    rig.settle();
    assert_eq!(marked(&mut rig), 1, "ohne Kette nur die geklickte");
}

#[test]
fn escape_leaves_nothing() {
    let (mut rig, _) = open_rig();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.settle();
    rig.press(Key::Escape);
    let tab = rig.tab();
    assert!(tab.dialog.is_none());
    assert_eq!(tab.history().undo_len(), steps);
    let s = &tab.state;
    assert!(s.document.snapshot().same_content(&before));
    assert!(s.dialog_marks.is_empty() && s.plane_pick.is_none());
    assert!(s.extrude_preview.is_none() && s.extrude_grip.is_none());
}

#[test]
fn another_command_leaves_no_marks() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!(marked(&mut rig), 1);
    commands::run_action_from(rig.app.ws_mut(), Action::Fillet, commands::Origin::Menu);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "ein Befehl zur Zeit");
    assert_eq!(marked(&mut rig), 0);
}

#[test]
fn one_undo_step() {
    let (mut rig, b) = open_rig();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    let (id, _) = rig.shell();
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some("Schale"));
    assert_eq!(rig.st().bodies.len(), 1);
    assert_eq!(rig.st().bodies[0].source.feature, id);
    commands::run_action(rig.app.ws_mut(), Action::Undo);
    rig.settle();
    assert_eq!(rig.st().bodies[0].source, b);
}

#[test]
fn found_by_wandstaerke() {
    let (rig, _) = open_rig();
    let hits = |q: &str| -> Vec<String> {
        let found = command_box::search(q, Area::Model, rig.app.ws());
        found.into_iter().map(|h| h.label).collect()
    };
    for q in ["Schale", "wandst", "Aushöhlen"] {
        assert!(hits(q).contains(&TITLE.to_string()), "{q}: {:?}", hits(q));
    }
    assert!(!hits("Verrunden").contains(&TITLE.to_string()));
    with_lang(&english(), || {
        for q in ["shell", "wall", "hollow"] {
            assert!(hits(q).contains(&"Shell".to_string()), "{q}: {:?}", hits(q));
        }
    });
}

#[test]
fn reason_without_body() {
    let w = ws();
    let why = availability(&w, Action::Shell).unwrap_err();
    assert_eq!(why, "Dafür wird mindestens ein Körper benötigt.");
}

#[test]
fn undo_keeps_second_body_selected() {
    let (mut rig, _) = open_rig();
    let other = quader(rig.st(), "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    rig.pick_body(0);
    rig.pick_body(1);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    let (id, s) = rig.shell();
    assert_eq!(s.targets.len(), 2);
    let second = BodyRef {
        feature: id,
        index: 1,
    };
    let at = rig.st().body_index(second);
    rig.st().set_selection(None);
    rig.st().select_single_body(at);
    rig.settle();
    commands::run_action(rig.app.ws_mut(), Action::Undo);
    rig.settle();
    let s = rig.st();
    let now = s.selected_body.map(|i| s.bodies[i].source);
    assert_eq!(now, Some(other), "der zweite Körper bleibt gewählt");
}

// ---- Bearbeiten -----------------------------------------------------------------------------

/// Quader mit einer Schale (oben offen, innen 2) samt offenem Fenster zum Bearbeiten.
fn edit_rig(change: impl Fn(&mut ShellSpec)) -> (Rig, BodyRef, FeatureId) {
    let (mut rig, b) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    let (id, mut spec) = rig.shell();
    change(&mut spec);
    let s = rig.st();
    s.document
        .update(id, |k| *k = FeatureKind::Shell(spec.clone()))
        .unwrap();
    s.refresh();
    rig.settle();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    (rig, b, id)
}

fn edit_form(rig: &mut Rig) -> &mut ShellForm {
    let d = rig.tab().feature_dialog.as_mut().expect("Fenster");
    d.shell_form_mut().expect("Schale")
}

#[test]
fn edit_restores_all_fields() {
    let (mut rig, b, id) = edit_rig(|s| {
        s.tangent_chain = false;
        s.kind = ShellKind::Rounded;
        s.direction = ShellDirection::Both;
        s.inside = 1.5;
        s.outside = 0.5;
    });
    let steps = rig.tab().history().undo_len();
    let f = edit_form(&mut rig);
    assert!(!f.tangent_chain);
    assert_eq!(f.kind, ShellKind::Rounded);
    assert_eq!(f.direction, ShellDirection::Both);
    assert_eq!(f.value(FieldKey::InnereDicke), 1.5);
    assert_eq!(f.value(FieldKey::AeussereDicke), 0.5);
    let t = f.targets();
    assert_eq!((t.len(), t[0].body, t[0].faces.len()), (1, b, 1));
    let before = rig.st().document.feature(id).unwrap().kind.clone();
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.st().document.feature(id).unwrap().kind, before);
    assert_eq!(rig.tab().history().undo_len(), steps, "nichts geändert");
}

#[test]
fn edit_shows_original_faces() {
    let (mut rig, b, _) = edit_rig(|_| {});
    let s = rig.st();
    assert_eq!(s.bodies.len(), 1);
    assert_eq!(s.bodies[0].source, b, "der volle Körper ist da und wählbar");
    let top = face(s, 0, DVec3::Z);
    assert_eq!(s.dialog_marks, [IncludePick::Face(0, top)]);
    // Eine weitere Fläche öffnen und übernehmen: ein Schritt, Marker wieder am Ende.
    let steps = rig.tab().history().undo_len();
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    let (id, spec) = rig.shell();
    assert_eq!(spec.targets[0].faces.len(), 2);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    let s = rig.st();
    assert_eq!(s.document.marker(), s.document.features().len());
    assert_eq!(s.bodies[0].source.feature, id);
    assert!(s.dialog_marks.is_empty());
}

#[test]
fn edit_cancel_keeps_model() {
    let (mut rig, _, id) = edit_rig(|_| {});
    let steps = rig.tab().history().undo_len();
    edit_form(&mut rig).set_text(FieldKey::InnereDicke, "5");
    rig.settle();
    rig.press(Key::Escape);
    assert!(rig.tab().feature_dialog.is_none());
    let (_, spec) = rig.shell();
    assert_eq!(spec.inside, 2.0);
    assert_eq!(rig.tab().history().undo_len(), steps);
    let s = rig.st();
    assert_eq!(s.document.marker(), 2);
    assert_eq!(s.bodies[0].source.feature, id);
    assert!(s.dialog_marks.is_empty() && s.plane_pick.is_none());
}

#[test]
fn error_shows_in_window() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "16");
    wait_ready(&mut rig);
    let seen = rig.settle();
    assert!(
        all(&seen).contains("Die Wand ist zu dick für „Quader 1“"),
        "{}",
        all(&seen)
    );
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some(), "mit Fehler gesperrt");
    assert_eq!(rig.st().document.features().len(), 1);
}

/// Wartet, bis die Vorschau im Hintergrund fertig ist.
fn wait_ready(rig: &mut Rig) {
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

fn run_action(rig: &mut Rig, a: Action) {
    commands::run_action_from(rig.app.ws_mut(), a, commands::Origin::Menu);
    rig.settle();
}

#[test]
fn shell_closes_an_open_fillet() {
    let (mut rig, _) = open_rig();
    rig.press(Key::Escape);
    run_action(&mut rig, Action::Fillet);
    assert!(rig.tab().blend_dialog.is_some());
    rig.open();
    assert!(rig.tab().blend_dialog.is_none() && !rig.st().edge_picking);
    assert!(rig.tab().dialog.is_some());
}

#[test]
fn editing_a_shell_closes_an_open_fillet() {
    let (mut rig, _, id) = edit_rig(|_| {});
    rig.press(Key::Escape);
    run_action(&mut rig, Action::Fillet);
    assert!(rig.tab().blend_dialog.is_some());
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert!(rig.tab().blend_dialog.is_none() && !rig.st().edge_picking);
    assert_eq!(marked(&mut rig), 1);
}

#[test]
fn shell_ends_the_profile_pick_of_an_extrusion() {
    let (mut rig, _) = open_rig();
    rig.press(Key::Escape);
    let s = rig.st();
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(xy).unwrap();
    s.open_sketch(sk).unwrap();
    let (a, b) = (DVec2::ZERO, DVec2::splat(10.0));
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch.add_rectangle(a, b).unwrap();
    s.close_sketch();
    s.selected_feature = Some(sk);
    run_action(&mut rig, Action::ExtrudeSketch);
    assert!(rig.st().profile_pick.is_some());
    rig.open();
    assert!(rig.st().profile_pick.is_none());
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!(rig.form().pick_count(), 1);
}

#[test]
fn plane_and_combine_close_the_shell() {
    for a in [Action::PlaneOffset, Action::BooleanUnion] {
        let (mut rig, _) = open_rig();
        rig.press(Key::Escape);
        // „Kombinieren“ braucht zwei Körper.
        quader(rig.st(), "Quader 2", DVec3::X * 100.0);
        rig.settle();
        rig.open();
        let top = face(rig.st(), 0, DVec3::Z);
        rig.pick(0, top);
        assert_eq!(marked(&mut rig), 1);
        run_action(&mut rig, a);
        assert!(rig.tab().dialog.is_none(), "{a:?}");
        assert_eq!(marked(&mut rig), 0, "{a:?}");
    }
}

/// Zwei vorgewählte Wände derselben Tangentenkette heben sich nicht gegenseitig auf.
#[test]
fn preselected_faces_of_one_chain_stay_picked() {
    let (mut rig, b) = open_rig();
    rig.press(Key::Escape);
    let s = rig.st();
    let edge = {
        let solid = &s.bodies[0].solid;
        let corner = DVec3::new(40.0, 30.0, 0.0);
        let far = |v| {
            let d: DVec3 = solid.vertices[v].point - corner;
            d.truncate().length()
        };
        let mut all = solid.edges.iter();
        let hit = all.find(|(_, e)| far(e.start) < 1e-9 && far(e.end) < 1e-9);
        hit.expect("senkrechte Kante").0
    };
    let art = planora_feature::BlendArt::Rundung { radius: 5.0 };
    s.add_blend(0, &[edge], art, false).unwrap();
    let sides = [DVec3::X, DVec3::Y].map(|n| {
        let face = face(s, 0, n);
        Pick::Face(FaceRef { body: 0, face })
    });
    s.set_selection(None);
    for p in sides {
        s.selection.toggle(p);
    }
    assert_eq!(s.selection.items().len(), 2);
    rig.open();
    let t = rig.form().targets();
    assert_eq!(
        (t.len(), t[0].faces.len()),
        (1, 1),
        "offen, nicht {b:?} ganz"
    );
    assert_eq!(marked(&mut rig), 3, "beide Wände und die Rundung");
}

/// Nochmals „Bearbeiten“ an der schon offenen Schale lässt das Fenster, wie es ist.
#[test]
fn editing_the_same_shell_again_keeps_the_window() {
    let (mut rig, b, id) = edit_rig(|_| {});
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    let marker = rig.st().document.marker();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(rig.st().document.marker(), marker);
    assert_eq!(rig.st().bodies[0].source, b);
    assert_eq!(marked(&mut rig), 2);
    rig.press(Key::Escape);
    let s = rig.st();
    assert_eq!(s.document.marker(), s.document.features().len());
    assert!(s.dialog_marks.is_empty());
}

/// Eine getippte Dicke bleibt gespeichert, auch wenn die Richtung ihr Feld ausblendet.
#[test]
fn hidden_thickness_is_kept() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().direction = ShellDirection::Both;
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.form().set_text(FieldKey::AeussereDicke, "1");
    rig.form().direction = ShellDirection::Inside;
    rig.settle();
    rig.press(Key::Enter);
    let (_, spec) = rig.shell();
    assert_eq!((spec.inside, spec.outside), (2.0, 1.0));
}

/// Einen Körper beim Bearbeiten aufnehmen und wieder herausnehmen: Das spätere Verschieben
/// bleibt heil, je ein Rückgängig-Schritt, und Rückgängig stellt beides zusammen her.
#[test]
fn body_taken_in_while_editing_keeps_later_steps() {
    let (mut rig, _) = open_rig();
    let b = quader(rig.st(), "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    let (id, _) = rig.shell();
    let s = rig.st();
    let delta = DVec3::new(0.0, 0.0, 100.0);
    let kind = FeatureKind::Move { body: b, delta };
    let m = s.document.add_feature("Verschieben 1", kind).unwrap();
    s.refresh();
    rig.settle();
    let steps = rig.tab().history().undo_len();
    let taken = BodyRef {
        feature: id,
        index: 1,
    };
    let check = |rig: &mut Rig, want: BodyRef| {
        let f = rig.st().document.feature(m).unwrap();
        assert_eq!(f.status, FeatureStatus::Ok);
        assert!(
            matches!(f.kind, FeatureKind::Move { body, .. } if body == want),
            "{:?} statt {want:?}",
            f.kind
        );
    };
    for (n, want) in [taken, b].into_iter().enumerate() {
        planora_app::browser::open_editor(rig.st(), id);
        rig.settle();
        let at = rig.st().body_index(b).expect("Quader 2");
        rig.pick_body(at);
        wait_ready(&mut rig);
        rig.press(Key::Enter);
        assert!(rig.tab().feature_dialog.is_none());
        let FeatureKind::Shell(spec) = &rig.st().document.feature(id).unwrap().kind else {
            panic!("keine Schale");
        };
        assert_eq!(spec.targets.len(), 2 - n);
        check(&mut rig, want);
        assert_eq!(rig.tab().history().undo_len(), steps + n + 1);
    }
    for want in [taken, b] {
        commands::run_action(rig.app.ws_mut(), Action::Undo);
        rig.settle();
        check(&mut rig, want);
    }
}

/// Handtest 2026-12-24: Nach der Wahl „Abgerundete Schale“ blieb die alte Vorschau stehen, bis
/// die Maus sich bewegte. Die Ansicht ist schon gezeichnet, wenn das Fenster das Ergebnis
/// abholt, also braucht es danach sofort noch ein Bild.
#[test]
fn finished_preview_is_drawn_without_mouse() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.type_beside("Schale", "Innere Dicke", "2");
    rig.press(Key::Tab);
    // Ruhe: kein Bild wegen Blinken oder Aufklappen.
    let busy = |rig: &mut Rig| rig.st().extrude_preview.as_ref().is_some_and(|p| p.busy());
    let start = std::time::Instant::now();
    while busy(&mut rig) {
        assert!(start.elapsed().as_secs() < 30, "Vorschau wird nicht fertig");
        std::thread::sleep(std::time::Duration::from_millis(5));
        rig.frame(vec![]);
    }
    for _ in 0..60 {
        rig.frame(vec![]);
    }
    assert_eq!(rig.repaint, std::time::Duration::MAX, "in Ruhe kein Bild");
    // Neue Eingabe ohne Maus und Tastatur. Die Kette ändert die Zeilen des Fensters nicht; ein
    // anderer Text richtete die Tabelle neu aus, und die bestellt selbst ein Bild.
    rig.form().tangent_chain = false;
    rig.frame(vec![]);
    assert!(busy(&mut rig), "die neue Vorschau rechnet");
    while busy(&mut rig) {
        assert!(start.elapsed().as_secs() < 30, "Vorschau wird nicht fertig");
        std::thread::sleep(std::time::Duration::from_millis(5));
        rig.frame(vec![]);
    }
    assert_eq!(rig.repaint, std::time::Duration::ZERO);
}

// ---- Zusammen mit „Verschieben/Kopieren“ (TP 9) -------------------------------------------------

/// Verschiebt `body` um 5 in X.
fn add_move(rig: &mut Rig, body: BodyRef) -> FeatureId {
    let motion = Motion::Translate {
        space: Space::Component,
        delta: DVec3::new(5.0, 0.0, 0.0),
    };
    let bodies = vec![body];
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    let s = rig.st();
    let id = s.document.add_feature("Verschieben 1", kind).unwrap();
    s.refresh();
    rig.settle();
    id
}

/// Beim Bearbeiten steht der Verlauf vor dem Schritt; die Schale arbeitet mit dem Ergebnis.
#[test]
fn shell_ends_the_edit_of_a_move() {
    let (mut rig, b) = open_rig();
    rig.press(Key::Escape);
    let m = add_move(&mut rig, b);
    planora_app::browser::open_editor(rig.st(), m);
    rig.settle();
    assert!(rig.st().move_dialog.is_some());
    rig.open();
    assert!(rig.st().move_dialog.is_none());
    assert_eq!(rig.st().document.marker(), 2);
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(FieldKey::InnereDicke, "2");
    rig.press(Key::Enter);
    let (_, spec) = rig.shell();
    assert_eq!(spec.targets[0].body.feature, m);
}

#[test]
fn moving_or_editing_a_move_closes_the_shell() {
    let (mut rig, b) = open_rig();
    rig.press(Key::Escape);
    let m = add_move(&mut rig, b);
    rig.open();
    planora_app::browser::open_editor(rig.st(), m);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "Schale bleibt offen");
    assert!(rig.st().move_dialog.is_some());
    rig.press(Key::Escape);
    for a in [Action::MoveCopy, Action::Align, Action::Scale] {
        rig.open();
        run_action(&mut rig, a);
        assert!(rig.tab().dialog.is_none(), "{a:?}");
        assert!(rig.st().moving_window_open(), "{a:?}");
        rig.press(Key::Escape);
    }
}

/// Einfügen beim Bearbeiten einer Schale arbeitet mit deren Ergebnis: Die Kopie steht hinter ihr.
#[test]
fn paste_ends_the_edit_of_a_shell() {
    let (mut rig, _, id) = edit_rig(|_| {});
    rig.press(Key::Escape);
    rig.pick_body(0);
    assert_eq!(rig.st().copy_bodies(), 1);
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(rig.st().document.marker(), 1);
    run_action(&mut rig, Action::BodyPaste);
    assert!(rig.tab().feature_dialog.is_none());
    let doc = &rig.st().document;
    assert_eq!((doc.features().len(), doc.marker()), (3, 3));
    let last = doc.features().last().unwrap();
    assert!(matches!(last.kind, FeatureKind::CopyBodies(_)));
    assert_eq!(last.status, FeatureStatus::Ok);
    assert_eq!(last.kind.dependencies(), vec![id]);
}

/// Beim Bearbeiten einer Schale gehört jede Wahl dem Fenster: „Entfernen“ findet keinen Körper.
#[test]
fn remove_does_nothing_while_editing_a_shell() {
    let (mut rig, _, id) = edit_rig(|_| {});
    rig.pick_body(0);
    run_action(&mut rig, Action::RemoveBody);
    assert_eq!(rig.st().document.features().len(), 2);
    edit_form(&mut rig);
    assert!(rig.st().edit_marker.is_some_and(|e| e.step == id));
}

/// Eine Eingabe im Fenster ändert die Vorschau erst nach dem Zeichnen der Ansicht; ohne ein
/// weiteres Bild bliebe die alte stehen, bis die Maus sich bewegt.
#[test]
fn move_preview_is_drawn_without_mouse() {
    let (mut rig, _) = open_rig();
    rig.press(Key::Escape);
    rig.pick_body(0);
    run_action(&mut rig, Action::MoveCopy);
    for _ in 0..60 {
        rig.frame(vec![]);
    }
    assert_eq!(rig.repaint, std::time::Duration::MAX, "in Ruhe kein Bild");
    let s = rig.st();
    let mut d = s.move_dialog.take().expect("Fenster");
    d.set_text(s, FieldKey::X, "7");
    s.move_dialog = Some(d);
    rig.frame(vec![]);
    assert_eq!(rig.repaint, std::time::Duration::ZERO);
}
