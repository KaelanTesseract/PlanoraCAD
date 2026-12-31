//! Fenster „Drehen“ (TP 5b, Task 8, Spec §5–§7): der Befehl ohne Vorgabetaste, Felder und
//! Gruppen je Typ und Richtung, Formeln im Winkelfeld, Achse aus Kante und zylindrischer Fläche,
//! Objekte zum Ausschneiden, Bearbeiten mit gespeicherten Werten und Esc ohne Spuren. Mit der
//! ganzen App, echten Tasten (ein Zeichen je Bild) und Mausklicks.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::commands;
use planora_app::create_dialog::{CreateDialog, axis_candidates};
use planora_app::detach::DIALOG_KEYS;
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, SetResult};
use planora_app::msg::Msg;
use planora_app::plane_dialog::PlaneClick;
use planora_app::revolve_dialog::{
    AxisChoice, RevolveDirectionKind, RevolveField, RevolveForm, RevolveKind,
};
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::planes::{AxisRef, PlaneBase};
use planora_feature::{
    BodyOp, BodyRef, ExtentTarget, FeatureId, FeatureKind, FieldKey, Formulas, ParamEdit,
    ParamUnit, Participants, ProfileSel, RevolveAxisRef, RevolveDirection, RevolveExtent,
    RevolveOptions, RevolveSide2, SketchPlane, StandardPlane,
};
use planora_i18n::{english, german, tr, with_lang};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const NONE: Modifiers = Modifiers::NONE;
const TITLE: &str = "Drehen";

// ---- Hilfen ---------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Seen {
    text: String,
    rect: Rect,
    clip: Rect,
}

fn walk(shape: &egui::epaint::Shape, clip: Rect, out: &mut Vec<Seen>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
        egui::epaint::Shape::Text(t) => out.push(Seen {
            text: t.galley.text().to_string(),
            rect: Rect::from_min_size(t.pos, t.galley.size()),
            clip,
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

fn button(p: Pos2, b: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: b,
        pressed,
        modifiers: NONE,
    }
}

fn chord(k: Key) -> KeyChord {
    KeyChord {
        key: k,
        ctrl: false,
        shift: false,
        alt: false,
    }
}

fn ws() -> Workspace {
    let root = common::temp_root("planora-revolve-dialog");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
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
            walk(&c.shape, c.clip_rect, &mut seen);
        }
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

    fn click_with(&mut self, p: Pos2, b: PointerButton) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, b, true)]);
        self.frame(vec![button(p, b, false)]);
        self.frame(vec![]);
    }

    fn click(&mut self, p: Pos2) {
        self.click_with(p, PointerButton::Primary);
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

    fn form(&mut self) -> &mut RevolveForm {
        match self.tab().dialog.as_mut() {
            Some(CreateDialog::Revolve(f)) => f,
            d => panic!("kein Fenster „Drehen“: {d:?}"),
        }
    }

    /// Das Fenster „Drehen“ samt Zustand der App (für Aufrufe, die beides brauchen).
    fn with<R>(&mut self, f: impl FnOnce(&mut RevolveForm, &AppState) -> R) -> R {
        let tab = self.tab();
        match tab.dialog.as_mut() {
            Some(CreateDialog::Revolve(form)) => f(form, &tab.state),
            d => panic!("kein Fenster „Drehen“: {d:?}"),
        }
    }

    fn spec(&mut self) -> Result<RevolveSpec, Msg> {
        self.with(|f, s| f.spec(s))
    }

    fn last_feature(&mut self) -> (FeatureId, FeatureKind, Formulas) {
        let f = self.st().document.features().last().unwrap().clone();
        (f.id, f.kind.clone(), f.formulas().clone())
    }

    fn undo_len(&mut self) -> usize {
        self.tab().history().undo_len()
    }
}

/// Skizze mit Rechteck (ein Profil) und einer Konstruktionslinie als Achse auf der XY-Ebene.
fn revolve_sketch(s: &mut AppState) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    {
        let session = s.session_sketch_mut().unwrap().1;
        session
            .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 10.0))
            .unwrap();
        let a = session.add_point(0.0, -2.0).unwrap();
        let b = session.add_point(0.0, 12.0).unwrap();
        let axis = session.add_line(a, b).unwrap();
        session.set_construction(axis, true).unwrap();
    }
    s.close_sketch();
    sk
}

/// Arbeitsbereich mit der Drehskizze, im Baum gewählt.
fn sketch_ws() -> (Workspace, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = revolve_sketch(s);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk)
}

fn small_box(s: &mut AppState, name: &str, origin: DVec3, size: f64) -> FeatureId {
    let id = s
        .document
        .add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(size),
                origin,
            },
        )
        .unwrap();
    s.refresh();
    id
}

fn options(kind: &FeatureKind) -> RevolveOptions {
    match kind {
        FeatureKind::Revolve { options, .. } => options.as_deref().cloned().unwrap_or_default(),
        k => panic!("{k:?}"),
    }
}

fn first_axis(s: &AppState, sk: FeatureId) -> planora_sketch::model::CurveId {
    axis_candidates(s.document.sketch_of(sk).unwrap())[0].0
}

/// Öffnet das Fenster über den Befehl (ohne Taste) und lässt es zeichnen.
fn open(rig: &mut Rig) {
    commands::run_action(rig.app.ws_mut(), Action::RevolveSketch);
    rig.settle();
}

/// Neuer Längen-Parameter über die App.
fn param(s: &mut AppState, name: &str, formula: &str) {
    let id = s.add_parameter().unwrap();
    s.edit_parameter(
        id,
        ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit: ParamUnit::Length,
            comment: String::new(),
        },
    )
    .unwrap();
}

// ---- Tests ----------------------------------------------------------------------------------

#[test]
fn revolve_command_opens_the_window_without_a_default_key() {
    assert!(
        Keymap::defaults()
            .bindings(Action::RevolveSketch)
            .is_empty(),
        "Vorgabe: keine Taste"
    );
    assert_eq!(Action::RevolveSketch.id(), "modell.drehen");
    assert_eq!(Action::RevolveSketch.area(), Area::Model);
    assert!(Action::RevolveSketch.repeatable());
    assert_eq!(Action::RevolveSketch.label(), "Drehen");

    let (w, sk) = sketch_ws();
    let mut rig = Rig::new(w);
    // Ohne Belegung öffnet keine Taste das Fenster; der Befehl selbst schon.
    rig.press(Key::R);
    assert!(rig.tab().dialog.is_none(), "keine Vorgabetaste");
    open(&mut rig);
    let seen = rig.settle();
    assert!(has(&seen, TITLE), "{}", all(&seen));
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[0usize][..])));
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());

    // In den Einstellungen belegbar; danach wirkt die Taste wie der Befehl.
    let mut km = rig.app.ws_mut().keymap.clone();
    assert_eq!(
        km.set(Action::RevolveSketch, 0, Binding::Key(chord(Key::R))),
        SetResult::Ok
    );
    rig.app.ws_mut().keymap = km;
    rig.press(Key::R);
    assert!(
        matches!(rig.tab().dialog, Some(CreateDialog::Revolve(_))),
        "belegte Taste öffnet das Fenster"
    );
}

#[test]
fn menu_create_revolve_opens_the_new_window_with_the_first_construction_line_as_axis() {
    let (mut w, sk) = sketch_ws();
    app::do_create(&mut w, CreateKind::Revolution);
    let mut rig = Rig::new(w);
    let seen = rig.settle();
    assert!(has(&seen, TITLE), "{}", all(&seen));
    let want = first_axis(rig.st(), sk);
    let spec = rig.spec().unwrap();
    assert_eq!(spec.axis, want);
    assert!(
        spec.options.axis.is_none(),
        "Linie der Skizze: Feld des Features"
    );
    // Die Reihenfolge der Felder wie in Fusion.
    let order = ["Profil", "Achse", "Projektionsachse", "Typ", "Operation"];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{order:?} {tops:?}");
}

/// O-A5: Mit vorgewähltem Profil nimmt das Fenster die Linie daneben als Achse, nicht eine Kante
/// des Profils; eine Mittellinie ebenso.
#[test]
fn a_line_beside_the_profile_becomes_the_axis() {
    for centerline in [false, true] {
        let mut w = ws();
        let s = &mut w.active_tab_mut().state;
        let plane = SketchPlane::Standard(StandardPlane::XY);
        let sk = s.add_sketch(plane).unwrap();
        s.open_sketch(sk).unwrap();
        let session = s.session_sketch_mut().unwrap().1;
        let (from, to) = (DVec2::new(10.0, 0.0), DVec2::new(15.0, 10.0));
        session.add_rectangle(from, to).unwrap();
        let a = session.add_point(0.0, -2.0).unwrap();
        let b = session.add_point(0.0, 12.0).unwrap();
        let line = session.add_line(a, b).unwrap();
        if centerline {
            session.set_centerline(line, true).unwrap();
        }
        s.close_sketch();
        s.selected_feature = Some(sk);
        w.observe_history(false);
        let mut rig = Rig::new(w);
        open(&mut rig);
        let spec = rig.spec().unwrap();
        assert_eq!(spec.axis, line, "Mittellinie {centerline}");
        assert_eq!(spec.options.op, BodyOp::NewBody);
    }
}

#[test]
fn defaults_create_the_old_kind_enter_creates_one_undo_step() {
    let (w, sk) = sketch_ws();
    let mut rig = Rig::new(w);
    let steps = rig.undo_len();
    let axis = first_axis(rig.st(), sk);
    open(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, formulas) = rig.last_feature();
    match &kind {
        FeatureKind::Revolve {
            sketch,
            profiles,
            axis: a,
            options,
        } => {
            assert_eq!(*sketch, sk);
            assert!(
                matches!(profiles, ProfileSel::Refs(r) if r.len() == 1),
                "{profiles:?}"
            );
            assert_eq!(*a, axis);
            assert!(options.is_none(), "Vorgaben: altes Format, {options:?}");
        }
        k => panic!("{k:?}"),
    }
    assert!(formulas.is_empty());
    assert_eq!(rig.undo_len(), steps + 1, "ein Schritt");
    assert_eq!(rig.st().bodies.len(), 1);
}

#[test]
fn partial_angle_field_takes_a_formula() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    rig.choose(TITLE, "Vollständig", "Teilweise");
    let seen = rig.settle();
    assert!(has(&seen, "Winkel"), "{}", all(&seen));
    assert_eq!(rig.form().text(FieldKey::Winkel), Some("90"), "Vorgabe 90");
    rig.type_beside(TITLE, "Winkel", "45+45");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, formulas) = rig.last_feature();
    let o = options(&kind);
    assert_eq!(o.extent, RevolveExtent::Angle);
    assert_eq!(o.angle, 90.0);
    assert_eq!(
        formulas.get(&FieldKey::Winkel).map(String::as_str),
        Some("45+45")
    );
}

#[test]
fn symmetric_is_disabled_for_to_object() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    // Über die Oberfläche: Typ „Auf Objekt“, Richtung „Symmetrisch“ lässt sich nicht wählen.
    rig.choose(TITLE, "Vollständig", "Auf Objekt");
    rig.click_text(TITLE, "Eine Seite");
    rig.click_text(TITLE, "Symmetrisch");
    rig.settle();
    assert_eq!(rig.form().direction(), RevolveDirectionKind::OneSide);

    // Über die Schnittstelle: kein Symmetrisch bei „Auf Objekt“, in keiner Reihenfolge.
    let (w, _) = sketch_ws();
    let s = &w.active_tab().state;
    let mut f = RevolveForm::new_create(s, s.selected_feature.unwrap(), None);
    f.set_kind(RevolveKind::Angle);
    f.set_direction(RevolveDirectionKind::Symmetric);
    assert_eq!(f.direction(), RevolveDirectionKind::Symmetric);
    f.set_kind(RevolveKind::ToObject);
    assert_ne!(
        f.direction(),
        RevolveDirectionKind::Symmetric,
        "Wechsel auf Auf Objekt nimmt Symmetrisch weg"
    );
    f.set_direction(RevolveDirectionKind::Symmetric);
    assert_ne!(f.direction(), RevolveDirectionKind::Symmetric);
    f.set_target(
        0,
        ExtentTarget::Base(PlaneBase::Standard(StandardPlane::YZ)),
    );
    let spec = f.spec(s).unwrap();
    assert!(matches!(spec.options.extent, RevolveExtent::ToObject(_)));
    assert_ne!(spec.options.direction, RevolveDirection::Symmetric);
}

#[test]
fn full_hides_direction_and_side_two() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    let seen = rig.settle();
    for t in ["Richtung", "Seite 2", "Winkel", "Ziel"] {
        assert!(!has(&seen, t), "„{t}“ bei Vollständig: {}", all(&seen));
    }
    // Auch bei Zwei Seiten gespeichert: Vollständig zeigt weiter nichts davon.
    rig.form().set_direction(RevolveDirectionKind::TwoSides);
    let seen = rig.settle();
    assert!(
        !has(&seen, "Richtung") && !has(&seen, "Seite 2"),
        "{}",
        all(&seen)
    );
    rig.form().set_kind(RevolveKind::Angle);
    let seen = rig.settle();
    assert!(has(&seen, "Richtung"), "{}", all(&seen));
}

#[test]
fn side_two_group_shows_for_two_sides_only() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    rig.form().set_kind(RevolveKind::Angle);
    let seen = rig.settle();
    assert!(
        has(&seen, "Richtung") && !has(&seen, "Seite 2"),
        "{}",
        all(&seen)
    );
    rig.choose(TITLE, "Eine Seite", "Zwei Seiten");
    let seen = rig.settle();
    assert!(has(&seen, "Seite 2"), "{}", all(&seen));
    assert!(has(&seen, "Winkel 2"), "Winkel der Seite 2: {}", all(&seen));
    rig.choose(TITLE, "Zwei Seiten", "Symmetrisch");
    let seen = rig.settle();
    assert!(!has(&seen, "Seite 2"), "{}", all(&seen));

    // Die Seite 2 reicht bis ins Modell: Winkel 2 mit Formel.
    rig.form().set_direction(RevolveDirectionKind::TwoSides);
    rig.settle();
    rig.type_beside(TITLE, "Winkel 2", "20+10");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, formulas) = rig.last_feature();
    let o = options(&kind);
    assert_eq!(
        o.direction,
        RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Angle,
            angle: 30.0
        })
    );
    assert_eq!(
        formulas.get(&FieldKey::Winkel2).map(String::as_str),
        Some("20+10")
    );
}

#[test]
fn projection_checkbox_is_on_by_default_and_reaches_the_spec() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    let seen = rig.settle();
    assert!(has(&seen, "Projektionsachse"), "{}", all(&seen));
    assert!(rig.form().project_axis());
    assert!(rig.spec().unwrap().options.project_axis);
    // Klick auf das Häkchen (links in der Spalte der Felder, in der Zeile der Bezeichnung).
    let label = label_of(&seen, "Projektionsachse");
    let field_x = label_of(&seen, "Vollständig").left();
    rig.click(Pos2::new(field_x + 4.0, label.center().y));
    assert!(!rig.form().project_axis(), "abgewählt");
    assert!(!rig.spec().unwrap().options.project_axis);
    rig.press(Key::Enter);
    let (_, kind, _) = rig.last_feature();
    assert!(!options(&kind).project_axis);
}

/// Körper für die Achswahl: ein Quader (gerade Kanten) und ein Zylinder (zylindrische Fläche).
fn axis_bodies_ws() -> (Workspace, FeatureId, usize, usize) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    small_box(s, "Quader", DVec3::new(30.0, 0.0, 0.0), 10.0);
    s.document
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(60.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    let sk = revolve_sketch(s);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk, 0, 1)
}

#[test]
fn picking_a_body_edge_and_a_cylinder_face_sets_the_axis() {
    let (w, sk, box_body, cyl_body) = axis_bodies_ws();
    let s = &w.active_tab().state;
    let mut f = RevolveForm::new_create(s, sk, None);
    // Eine gerade Kante des Quaders.
    let edge = s.bodies[box_body]
        .solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, planora_kernel::Curve::Line { .. }))
        .map(|(id, _)| id)
        .expect("gerade Kante");
    f.set_active(RevolveField::Axis);
    f.take_click(
        s,
        PlaneClick::View(Pick::Edge(planora_render::EdgeRef {
            body: box_body,
            edge,
        })),
    );
    assert_eq!(f.error(s), None);
    let spec = f.spec(s).unwrap();
    assert!(
        matches!(
            spec.options.axis,
            Some(RevolveAxisRef::Axis(AxisRef::Edge(_)))
        ),
        "{:?}",
        spec.options.axis
    );
    assert!(matches!(f.axis(), AxisChoice::Other(_)));
    // Die Mantelfläche des Zylinders.
    let solid = &s.bodies[cyl_body].solid;
    let side = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| planora_sketch::plane_of_face(solid, *id).is_none())
        .expect("Mantelfläche");
    f.set_active(RevolveField::Axis);
    f.take_click(
        s,
        PlaneClick::View(Pick::Face(planora_render::FaceRef {
            body: cyl_body,
            face: side,
        })),
    );
    assert_eq!(f.error(s), None);
    let spec = f.spec(s).unwrap();
    assert!(
        matches!(spec.options.axis, Some(RevolveAxisRef::CylinderFace(_))),
        "{:?}",
        spec.options.axis
    );
    // Eine ebene Fläche ist keine Achse: benannte Ablehnung, die Achse bleibt.
    let flat = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| planora_sketch::plane_of_face(solid, *id).is_some())
        .unwrap();
    f.set_active(RevolveField::Axis);
    f.take_click(
        s,
        PlaneClick::View(Pick::Face(planora_render::FaceRef {
            body: cyl_body,
            face: flat,
        })),
    );
    assert!(f.error(s).is_some(), "ebene Fläche abgelehnt");
    assert!(matches!(
        f.spec(s).unwrap().options.axis,
        Some(RevolveAxisRef::CylinderFace(_))
    ));
    // Eine Linie der Profilskizze zurück: wieder das Feld des Features, keine Optionsachse.
    let line = first_axis(s, sk);
    f.set_axis(AxisChoice::Sketch(line));
    let spec = f.spec(s).unwrap();
    assert_eq!((spec.axis, spec.options.axis), (line, None));
}

#[test]
fn body_list_hidden_bodies_start_unchecked_and_list_scrolls() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    // Dreißig kleine Körper im Drehkörper (Radius 5, Höhe 10 um die Achse x = 0).
    let ids: Vec<FeatureId> = (0..30)
        .map(|i| {
            small_box(
                s,
                &format!("Teil {}", i + 1),
                DVec3::new(0.5 + 0.1 * f64::from(i), 1.0, -0.5),
                1.0,
            )
        })
        .collect();
    let sk = revolve_sketch(s);
    let j = s
        .bodies
        .iter()
        .position(|b| b.source.feature == ids[29])
        .unwrap();
    s.set_body_hidden(j, true);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    open(&mut rig);
    // Berührt eingeblendete Körper: Vorschlag Verbinden.
    assert_eq!(rig.form().op(), BodyOp::Join);
    rig.choose(TITLE, "Verbinden", "Ausschneiden");
    let seen = rig.settle();
    assert!(has(&seen, "Objekte zum Ausschneiden"), "{}", all(&seen));
    let list = rig.with(|f, s| f.body_list(s));
    assert_eq!(list.len(), 30);
    let hidden = BodyRef {
        feature: ids[29],
        index: 0,
    };
    for (r, on) in &list {
        assert_eq!(
            *on,
            *r != hidden,
            "{r:?}: ausgeblendet anfangs ohne Häkchen"
        );
    }
    // Die Liste rollt: der erste Eintrag ist sichtbar, der letzte liegt außerhalb des
    // Ausschnitts der Liste.
    // „Teil 1“ steht auch im Browser; die Zeile in der Liste hat einen kleinen Ausschnitt.
    let firsts: Vec<_> = seen.iter().filter(|s| s.text == "Teil 1").collect();
    assert!(!firsts.is_empty(), "Teil 1");
    assert!(
        firsts
            .iter()
            .any(|f| f.clip.contains_rect(f.rect) && f.clip.height() < 200.0),
        "Ausschnitt der Liste: {:?}",
        firsts
    );
    // Im Fenster (nach der Überschrift der Liste) steht „Teil 30“ nicht: Der Browser nennt es
    // zwar, die Liste zeigt es aber nur beim Rollen.
    let text = all(&seen);
    let in_window = text
        .split("Objekte zum Ausschneiden")
        .nth(1)
        .expect("Liste im Fenster");
    assert!(
        !in_window.contains("Teil 30"),
        "Teil 30 liegt in der ScrollArea außerhalb: {in_window}"
    );
}

#[test]
fn edit_dialog_opens_with_stored_values_and_formulas() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let axis = first_axis(s, sk);
    let mut formulas = Formulas::new();
    formulas.insert(FieldKey::Winkel, "45+45".to_string());
    let e = s
        .create_revolve(RevolveSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            axis,
            options: RevolveOptions {
                extent: RevolveExtent::Angle,
                angle: 90.0,
                project_axis: false,
                op: BodyOp::NewBody,
                participants: Participants::default(),
                ..Default::default()
            },
            formulas,
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    let steps = rig.undo_len();
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap_or_else(|| panic!("Titel fehlt: {}", all(&seen)));
    for t in ["45+45", "Teilweise", "Winkel", "Neuer Körper"] {
        assert!(has(&seen, t), "„{t}“ fehlt: {}", all(&seen));
    }
    let form = rig
        .tab()
        .feature_dialog
        .as_ref()
        .and_then(|d| d.revolve_form())
        .expect("Fenster „Drehen“ (Bearbeiten)")
        .clone();
    assert_eq!(form.dock_key(), "edit_revolve");
    assert!(!form.project_axis());
    let spec = form.spec(&rig.tab().state).unwrap();
    assert_eq!(spec.options.angle, 90.0);
    assert_eq!(spec.options.extent, RevolveExtent::Angle);
    assert_eq!(
        spec.formulas.get(&FieldKey::Winkel).map(String::as_str),
        Some("45+45")
    );
    // Winkel im Fenster ändern und übernehmen: ein Schritt, die Formel bleibt.
    rig.tab()
        .feature_dialog
        .as_mut()
        .and_then(|d| d.revolve_form_mut())
        .expect("Fenster")
        .set_text(FieldKey::Winkel, "30+30");
    rig.settle();
    rig.click_text(&title, "Übernehmen");
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    let o = options(&kind);
    assert_eq!(
        (o.extent, o.angle, o.project_axis),
        (RevolveExtent::Angle, 60.0, false)
    );
    assert_eq!(rig.undo_len(), steps + 1);
}

#[test]
fn esc_and_right_click_leave_nothing() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    let features = rig.st().document.features().len();
    let steps = rig.undo_len();
    open(&mut rig);
    // Ein Rechtsklick in die Ansicht legt nichts an; er öffnet das Markierungsmenü (TP 8 E3),
    // Esc schließt erst das Menü, das Fenster bleibt.
    rig.click_with(Pos2::new(1500.0, 900.0), PointerButton::Secondary);
    assert_eq!(rig.st().document.features().len(), features);
    assert_eq!(rig.undo_len(), steps);
    assert!(rig.st().marking.is_some(), "Rad offen");
    rig.press(Key::Escape);
    assert!(rig.st().marking.is_none());
    assert!(rig.tab().dialog.is_some(), "das Fenster bleibt");
    // Esc schließt das Fenster samt Wahlmodus.
    rig.choose(TITLE, "Vollständig", "Auf Objekt");
    assert!(
        rig.st().plane_pick.is_some(),
        "Zielfeld wählt in der Ansicht"
    );
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert!(rig.st().plane_pick.is_none(), "Wahlmodus beendet");
    assert!(rig.st().profile_pick.is_none());
    assert_eq!(rig.st().document.features().len(), features);
    assert_eq!(rig.undo_len(), steps);

    // Beim Bearbeiten: geänderte Felder verfallen, der Marker kehrt zurück.
    let sk = rig.st().selected_feature.unwrap();
    let axis = first_axis(rig.st(), sk);
    let e = rig.st().revolve_sketch(sk, 0, axis).unwrap();
    rig.app.ws_mut().observe_history(false);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    let steps = rig.undo_len();
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap();
    rig.choose(&title, "Vollständig", "Teilweise");
    rig.press(Key::Escape);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.st().document.feature(e).unwrap().kind, kind);
    assert_eq!(rig.undo_len(), steps);
}

#[test]
fn english_labels_match_fusion_names() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    rig.form().set_kind(RevolveKind::Angle);
    rig.form().set_direction(RevolveDirectionKind::TwoSides);
    rig.form().set_op(BodyOp::Cut);
    let expect = |lang, words: &[&str], rig: &mut Rig| {
        let seen = with_lang(&lang, || rig.settle());
        for w in words {
            assert!(has(&seen, w), "„{w}“ fehlt: {}", all(&seen));
        }
    };
    expect(
        english(),
        &[
            "Revolve",
            "Profile",
            "Axis",
            "Project Axis",
            "Type",
            "Angle",
            "Direction",
            "Two Sides",
            "Side 2",
            "Angle 2",
            "Operation",
            "Cut",
            "Objects To Cut",
        ],
        &mut rig,
    );
    rig.form().set_kind(RevolveKind::ToObject);
    expect(english(), &["To Object", "Target"], &mut rig);
    rig.form().set_kind(RevolveKind::Full);
    expect(english(), &["Full"], &mut rig);
    rig.form().set_kind(RevolveKind::Angle);
    expect(
        german(),
        &[
            "Drehen",
            "Profil",
            "Achse",
            "Projektionsachse",
            "Typ",
            "Teilweise",
            "Winkel",
            "Richtung",
            "Zwei Seiten",
            "Seite 2",
            "Winkel 2",
            "Operation",
            "Ausschneiden",
            "Objekte zum Ausschneiden",
        ],
        &mut rig,
    );
}

#[test]
fn dialog_dock_keys_still_complete() {
    // Anlegen und Bearbeiten haben je einen Platz zum Abdocken aus `DIALOG_KEYS`.
    let mut s = AppState::new();
    let sk = revolve_sketch(&mut s);
    let create = RevolveForm::new_create(&s, sk, None);
    let axis = first_axis(&s, sk);
    let e = s.revolve_sketch(sk, 0, axis).unwrap();
    let edit = RevolveForm::edit(&s, e).unwrap();
    assert_eq!(create.dock_key(), "revolve");
    for f in [&create, &edit] {
        assert!(DIALOG_KEYS.contains(&f.dock_key()), "{}", f.dock_key());
    }
    assert_ne!(create.dock_key(), edit.dock_key());
    assert!(
        RevolveForm::edit(&s, sk).is_none(),
        "eine Skizze ist keine Drehung"
    );
    // Der Griff: ohne Winkelgriffe (Task 9) meldet das Fenster noch keine Lage.
    assert!(create.grip().is_none());
}

#[test]
fn formula_names_resolve_in_the_angle_field() {
    let mut s = AppState::new();
    param(&mut s, "Breite", "40");
    // Ein Name im Feld, den es nicht gibt: Meldung am Feld statt eines Fehlers im Modell.
    let sk = revolve_sketch(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_kind(RevolveKind::Angle);
    // Ein Name, den es nicht gibt: Meldung am Feld statt eines Fehlers im Modell.
    assert!(f.set_text(FieldKey::Winkel, "Gibtsnicht*2"));
    let e = f.spec(&s).unwrap_err().text();
    assert!(e.starts_with("Winkel: "), "{e}");
    assert!(f.set_text(FieldKey::Winkel, "30+30"));
    assert_eq!(f.spec(&s).unwrap().options.angle, 60.0);
    // Ohne Ziel bei „Auf Objekt“: benannte Meldung statt eines Fehlers im Modell.
    f.set_kind(RevolveKind::ToObject);
    assert_eq!(f.spec(&s).unwrap_err().text(), tr!("revolve-pick-target"));
}

impl Rig {
    /// Zeichnet, bis die Vorschau fertig gerechnet hat (ihre Meldung steht dann im Fenster).
    fn settle_preview(&mut self) -> Vec<Seen> {
        for _ in 0..3 {
            self.settle();
            let st = self.st();
            if let Some(mut pv) = st.extrude_preview.take() {
                pv.settle(st);
                st.extrude_preview = Some(pv);
            }
        }
        self.settle()
    }

    fn preview_error(&mut self) -> Option<String> {
        self.st()
            .extrude_preview
            .as_ref()
            .and_then(|p| p.error())
            .map(str::to_string)
    }
}

#[test]
fn long_red_message_wraps_inside_the_window() {
    // Handtest Befund 2: Die rote Meldung war am Fensterrand abgeschnitten.
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    // Ausschneiden ohne Körper: Die Vorschau meldet, dass das Werkzeug nichts trifft.
    rig.form().set_op(BodyOp::Cut);
    let seen = rig.settle_preview();
    let e = rig.preview_error().expect("Meldung der Vorschau");
    let shown = seen
        .iter()
        .find(|s| s.text == e)
        .unwrap_or_else(|| panic!("„{e}“ fehlt: {}", all(&seen)));
    assert!(
        shown.rect.right() <= shown.clip.right() + 0.5,
        "abgeschnitten: {:?} in {:?}",
        shown.rect,
        shown.clip
    );
    // Der Satz endet nicht mehr mitten im Gedanken („… brauchen mindestens einen“), was im
    // Handtest wie abgeschnitten aussah.
    assert!(e.ends_with("mindestens einen Körper berühren."), "{e}");
}

/// Arbeitsbereich mit einer Skizze, deren Rechteck (x −10…20, y 0…10) die erste
/// Konstruktionslinie (die y-Achse) kreuzt: Mit ihr als Achse liegt das Profil auf beiden Seiten.
fn crossing_ws() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    {
        let session = s.session_sketch_mut().unwrap().1;
        session
            .add_rectangle(DVec2::new(-10.0, 0.0), DVec2::new(20.0, 10.0))
            .unwrap();
        let a = session.add_point(0.0, -2.0).unwrap();
        let b = session.add_point(0.0, 12.0).unwrap();
        let axis = session.add_line(a, b).unwrap();
        session.set_construction(axis, true).unwrap();
    }
    s.close_sketch();
    s.selected_feature = Some(sk);
    w.observe_history(false);
    w
}

/// Steht `text` im Fenster „Drehen“ (nicht etwa in der Statuszeile)?
fn in_dialog(seen: &[Seen], text: &str) -> bool {
    let Some(t) = seen.iter().find(|s| s.text == TITLE) else {
        return false;
    };
    seen.iter().any(|s| {
        s.text == text
            && s.rect.top() > t.rect.top()
            && s.clip.left() >= t.clip.left() - 1.0
            && s.clip.right() <= t.clip.right() + 1.0
    })
}

fn x_axis() -> AxisChoice {
    AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Standard(
        planora_feature::planes::StdAxis::X,
    )))
}

#[test]
fn old_red_message_goes_once_the_axis_is_valid_again() {
    // Handtest Befund 3: Nach dem Fehler blieb die rote Meldung stehen, obwohl die neue Achse
    // gültig war.
    let mut rig = Rig::new(crossing_ws());
    open(&mut rig);
    rig.settle_preview();
    // Anlegen trotz Fehler (etwa bevor die Vorschau fertig ist): Die Meldung steht im Fenster.
    let ok = {
        let tab = rig.tab();
        match tab.dialog.as_mut() {
            Some(CreateDialog::Revolve(f)) => f.run(&mut tab.state),
            d => panic!("{d:?}"),
        }
    };
    assert!(!ok);
    let old = rig
        .with(|f, s| f.error(s))
        .expect("Meldung nach dem Anlegen");
    assert!(in_dialog(&rig.settle(), &old), "{old}");
    // Gültige Achse (x-Achse: das Profil liegt ganz auf einer Seite): Die Meldung verschwindet.
    rig.form().set_axis(x_axis());
    let seen = rig.settle_preview();
    assert!(!in_dialog(&seen, &old), "veraltet: {}", all(&seen));
    assert_eq!(rig.with(|f, s| f.error(s)), None);
    assert_eq!(rig.preview_error(), None);
}

#[test]
fn preview_error_is_plain_and_blocks_create() {
    // Handtest Befund 4: „Der Kernel hat die Operation abgelehnt …“ und „Erzeugen“ blieb frei.
    let mut rig = Rig::new(crossing_ws());
    let features = rig.st().document.features().len();
    let steps = rig.undo_len();
    open(&mut rig);
    let seen = rig.settle_preview();
    let e = rig.preview_error().expect("Meldung der Vorschau");
    assert!(e.contains(&tr!("kernel-revolve-both-sides")), "{e}");
    assert!(!e.to_lowercase().contains("kernel"), "{e}");
    assert!(in_dialog(&seen, &e), "{}", all(&seen));
    with_lang(&english(), || {
        let en = tr!(
            "feature-err-kernel",
            detail = tr!("kernel-revolve-both-sides")
        );
        assert!(!en.to_lowercase().contains("kernel"), "{en}");
    });
    // Weder Eingabe noch Klick auf „Erzeugen“ legen etwas an oder melden etwas.
    rig.press(Key::Enter);
    rig.click_text(TITLE, &tr!("create-create"));
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), features);
    assert_eq!(rig.undo_len(), steps);
    assert_eq!(rig.st().message, None);
    // Gültige Achse: „Erzeugen“ ist wieder frei.
    rig.form().set_axis(x_axis());
    rig.settle_preview();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.st().document.features().len(), features + 1);
}

#[test]
fn body_list_heading_follows_the_operation() {
    // Handtest Befund 5: Bei Verbinden hieß die Liste noch „Objekte zum Ausschneiden“.
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    small_box(s, "Teil 1", DVec3::new(0.5, 1.0, -0.5), 1.0);
    let sk = revolve_sketch(s);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    open(&mut rig);
    let headings = [
        (BodyOp::Join, tr!("extrude-objects-to-join")),
        (BodyOp::Cut, tr!("extrude-objects-to-cut")),
        (BodyOp::Intersect, tr!("extrude-objects-to-intersect")),
    ];
    for (op, heading) in &headings {
        rig.form().set_op(*op);
        let seen = rig.settle();
        assert!(in_dialog(&seen, heading), "{op:?}: {}", all(&seen));
        for (_, other) in headings.iter().filter(|(o, _)| o != op) {
            assert!(!in_dialog(&seen, other), "{op:?}: {other}");
        }
    }
    with_lang(&english(), || {
        assert_eq!(tr!("extrude-objects-to-join"), "Objects To Join");
    });
}

#[test]
fn new_join_merges_faces_and_a_stored_join_keeps_its_marker() {
    // Fix-Runde 1 (I1): Ein neues Verbinden führt gleiche Flächen zusammen; ein gespeichertes
    // ohne Merker (ältere Datei) behält beim Bearbeiten das alte Verhalten.
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    small_box(s, "Teil 1", DVec3::new(0.5, 1.0, -0.5), 1.0);
    let sk = revolve_sketch(s);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    open(&mut rig);
    rig.form().set_op(BodyOp::Join);
    assert!(rig.spec().unwrap().options.merge_faces);
    assert!(rig.spec().unwrap().options.merge_whole);
    rig.form().set_op(BodyOp::Cut);
    assert!(!rig.spec().unwrap().options.merge_faces);

    // Gespeichertes Verbinden ohne Merker.
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    small_box(s, "Teil 1", DVec3::new(0.5, 1.0, -0.5), 1.0);
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let axis = first_axis(s, sk);
    let e = s
        .create_revolve(RevolveSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            axis,
            options: RevolveOptions {
                op: BodyOp::Join,
                participants: Participants::Auto,
                merge_faces: false,
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.tab().open_edit(e);
    rig.settle();
    let form = rig
        .tab()
        .feature_dialog
        .as_ref()
        .and_then(|d| d.revolve_form())
        .expect("Fenster „Drehen“ (Bearbeiten)")
        .clone();
    let spec = form.spec(&rig.tab().state).unwrap();
    assert_eq!(spec.options.op, BodyOp::Join);
    assert!(!spec.options.merge_faces);
    assert!(!spec.options.merge_whole);
}

/// Handtest 2, Befund 1: Ein Klick auf eine Zylinderfläche im Profilfeld (Skizzenprofil gewählt)
/// ändert die Wahl nicht und meldet den eigentlichen Grund (keine ebene Fläche); die Meldung geht
/// beim nächsten Klick, auch ins Leere.
#[test]
fn a_curved_profile_face_changes_nothing_and_its_message_goes_on_the_next_click() {
    let (w, _sk, _box, cyl) = axis_bodies_ws();
    let side = {
        let solid = &w.active_tab().state.bodies[cyl].solid;
        solid
            .faces
            .iter()
            .map(|(id, _)| id)
            .find(|id| planora_sketch::plane_of_face(solid, *id).is_none())
            .expect("Mantelfläche")
    };
    let mut rig = Rig::new(w);
    open(&mut rig);
    let before = rig.form().profiles().clone();
    let click = PlaneClick::View(Pick::Face(planora_render::FaceRef {
        body: cyl,
        face: side,
    }));
    let not_planar = tr!("revolve-face-not-planar");
    rig.st().plane_pick.as_mut().expect("Wahlmodus").clicked = Some(click);
    let seen = rig.settle();
    assert!(in_dialog(&seen, &not_planar), "{}", all(&seen));
    assert!(!in_dialog(&seen, &tr!("extrude-profile-mix")));
    assert_eq!(rig.form().profiles(), &before, "Wahl unverändert");
    // Dieselbe Fläche noch einmal: wieder abgelehnt, die Wahl bleibt.
    rig.st().plane_pick.as_mut().expect("Wahlmodus").clicked = Some(click);
    assert!(in_dialog(&rig.settle(), &not_planar));
    assert_eq!(rig.form().profiles(), &before);
    // Klick ins Leere: Die Meldung verschwindet.
    rig.st().plane_pick.as_mut().expect("Wahlmodus").missed = true;
    let seen = rig.settle();
    assert!(!in_dialog(&seen, &not_planar), "{}", all(&seen));
    assert_eq!(rig.with(|f, s| f.error(s)), None);
    assert_eq!(rig.form().profiles(), &before);
}

/// M3: Wer beim Bearbeiten einer Drehung auf „Neuer Körper“ umstellt, hinterlässt beim Übernehmen
/// keine feste Beteiligtenliste.
#[test]
fn switching_to_new_body_clears_the_participant_list_on_ok() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    let part = small_box(s, "Teil 1", DVec3::new(0.5, 1.0, -0.5), 1.0);
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let axis = first_axis(s, sk);
    let e = s
        .create_revolve(RevolveSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            axis,
            options: RevolveOptions {
                op: BodyOp::Join,
                participants: Participants::Fixed(vec![planora_feature::BodyRef {
                    feature: part,
                    index: 0,
                }]),
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.tab().open_edit(e);
    rig.settle();
    let mut form = rig
        .tab()
        .feature_dialog
        .as_ref()
        .and_then(|d| d.revolve_form())
        .expect("Fenster „Drehen“ (Bearbeiten)")
        .clone();
    form.set_op(BodyOp::NewBody);
    let spec = form.spec(&rig.tab().state).unwrap();
    assert_eq!(spec.options.op, BodyOp::NewBody);
    assert_eq!(spec.options.participants, Participants::default());
}

/// „Drehen“ hat nur Winkelfelder: Eine andere Maßeinheit ändert daran nichts.
#[test]
fn changing_the_unit_keeps_the_angle() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    open(&mut rig);
    rig.choose(TITLE, "Vollständig", "Teilweise");
    assert!(rig.form().set_text(FieldKey::Winkel, "45"));
    rig.settle();
    let before = rig.spec().unwrap();
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        rig.settle();
        assert_eq!(rig.form().text(FieldKey::Winkel), Some("45"));
        assert_eq!(rig.spec().unwrap(), before);
    });
}
