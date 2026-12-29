//! Fenster „Extrudieren“ (TP 5a, Task 8, Spec §4.1–§4.5, §6, §7): Taste E öffnet es mit der
//! Auswahl als Profil, Felder und Gruppen je Typ, Richtung und Grenztyp, Formeln je Feld,
//! Objekte zum Ausschneiden, Bearbeiten mit „Automatisch auswählen“ und Esc ohne Spuren. Mit
//! der ganzen App, echten Tasten (ein Zeichen je Bild) und Mausklicks.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::create_dialog::CreateDialog;
use planora_app::detach::DIALOG_KEYS;
use planora_app::extrude_dialog::{
    ActiveField, DirectionKind, ExtentKind, ExtrudeForm, ProfileInput, StartKind,
};
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::{
    BodyOp, BodyRef, ExtrudeDirection2, ExtrudeOptions, ExtrudeStart, FeatureId, FeatureKind,
    FeatureStatus, FieldKey, Formulas, ParamEdit, ParamUnit, Participants, ProfileSel, SketchPlane,
    StandardPlane,
};
use planora_i18n::{english, german, with_lang};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const NONE: Modifiers = Modifiers::NONE;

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
    let root = common::temp_root("planora-extrude-dialog");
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
            walk(&c.shape, &mut seen);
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

    fn form(&mut self) -> &mut ExtrudeForm {
        match self.tab().dialog.as_mut() {
            Some(CreateDialog::Extrude(f)) => f,
            d => panic!("kein Fenster „Extrudieren“: {d:?}"),
        }
    }

    fn with_spec(&mut self) -> planora_app::state::ExtrudeSpec {
        let form = self.form().clone();
        form.spec(self.st()).unwrap()
    }

    fn last_feature(&mut self) -> (FeatureId, FeatureKind, Formulas) {
        let f = self.st().document.features().last().unwrap().clone();
        (f.id, f.kind.clone(), f.formulas().clone())
    }
}

/// Skizze mit Rechtecken (je eins ein Profil) auf der XY-Ebene.
fn rect_sketch(s: &mut AppState, rects: &[(DVec2, DVec2)]) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    for (a, b) in rects {
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_rectangle(*a, *b)
            .unwrap();
    }
    s.close_sketch();
    sk
}

fn quader(s: &mut AppState, name: &str, origin: DVec3) -> FeatureId {
    let id = s
        .document
        .add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin,
            },
        )
        .unwrap();
    s.refresh();
    id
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

fn options(kind: &FeatureKind) -> ExtrudeOptions {
    match kind {
        FeatureKind::Extrude { options, .. } => options.as_deref().cloned().unwrap_or_default(),
        k => panic!("{k:?}"),
    }
}

/// Arbeitsbereich mit einer Skizze (ein Rechteck), im Baum gewählt.
fn sketch_ws() -> (Workspace, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = rect_sketch(s, &[(DVec2::ZERO, DVec2::new(4.0, 3.0))]);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk)
}

const TITLE: &str = "Extrudieren";

// ---- Tests ----------------------------------------------------------------------------------

#[test]
fn e_opens_extrude_with_profile_and_creates_on_enter() {
    let (w, sk) = sketch_ws();
    let mut rig = Rig::new(w);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::E);
    let seen = rig.settle();
    assert!(has(&seen, TITLE), "{}", all(&seen));
    // Felder in der Reihenfolge wie Fusion.
    let order = [
        "Typ",
        "Profile",
        "Start",
        "Richtung",
        "Grenztyp",
        "Abstand",
        "Konuswinkel",
        "Operation",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{order:?} {tops:?}");
    assert!(has(&seen, "Neuer Körper"), "frei im Raum: Neuer Körper");
    assert!(!has(&seen, "Neue Komponente"), "kommt erst mit TP 17");
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[0usize][..])));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "geschlossen");
    let (_, kind, _) = rig.last_feature();
    match &kind {
        FeatureKind::Extrude {
            sketch,
            height,
            options,
            ..
        } => {
            assert_eq!(*sketch, sk);
            assert_eq!(*height, 10.0);
            assert!(options.is_none(), "Vorgaben: altes Dateiformat");
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(rig.st().bodies.len(), 1);
    assert_eq!(rig.tab().history().undo_len(), steps + 1, "ein Schritt");
}

#[test]
fn switching_direction_shows_side_two_group() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    let seen = rig.settle();
    assert!(!has(&seen, "Seite 2"));
    rig.choose(TITLE, "Eine Seite", "Zwei Seiten");
    let seen = rig.settle();
    assert!(
        has(&seen, "Seite 1") && has(&seen, "Seite 2"),
        "{}",
        all(&seen)
    );
    let s1 = seen
        .iter()
        .find(|s| s.text == "Seite 1")
        .unwrap()
        .rect
        .top();
    let s2 = seen
        .iter()
        .find(|s| s.text == "Seite 2")
        .unwrap()
        .rect
        .top();
    assert!(s1 < s2);
    // Je Seite ein eigener Grenztyp mit Abstand und Konuswinkel.
    let between = |t: &str| {
        seen.iter()
            .filter(|s| s.text == t && s.rect.top() > s1)
            .count()
    };
    assert_eq!(between("Grenztyp"), 2);
    assert_eq!(between("Abstand"), 4, "Bezeichnung und Wahl je Seite");
    assert_eq!(between("Konuswinkel"), 2);
    assert_eq!(rig.form().direction(), DirectionKind::TwoSides);
    // Symmetrisch: eine Gruppe, dazu die Messung.
    rig.choose(TITLE, "Zwei Seiten", "Symmetrisch");
    let seen = rig.settle();
    assert!(!has(&seen, "Seite 2"));
    assert!(has(&seen, "Messung") && has(&seen, "Halbe Länge"));
    rig.press(Key::Enter);
    let (_, kind, _) = rig.last_feature();
    assert_eq!(
        options(&kind).direction,
        ExtrudeDirection2::Symmetric { full_length: false }
    );
}

#[test]
fn thin_shows_wall_fields_and_takes_open_curve() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    let a = sketch.add_point(0.0, 0.0).unwrap();
    let b = sketch.add_point(20.0, 0.0).unwrap();
    let line = sketch.add_line(a, b).unwrap();
    s.close_sketch();
    s.selection.set_single(Some(Pick::SketchCurve {
        sketch: sk,
        curve: line,
    }));
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    let seen = rig.settle();
    assert!(rig.form().is_thin(), "offene Kurve: Dünne Extrusion");
    assert_eq!(rig.form().profiles(), &ProfileInput::Curves(vec![line]));
    for t in ["Tangentenkette", "Wandstärke", "Wandposition", "Seite 1"] {
        assert!(has(&seen, t), "„{t}“ fehlt: {}", all(&seen));
    }
    // Wandstärke 2 und mittig.
    rig.type_beside(TITLE, "Wandstärke", "2");
    rig.choose(TITLE, "Seite 1", "Mittelpunkt");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (id, kind, _) = rig.last_feature();
    assert!(
        matches!(&kind, FeatureKind::Extrude { profiles: ProfileSel::Curves(c), .. } if c == &vec![line])
    );
    let thin = options(&kind).thin.expect("dünn");
    assert_eq!(thin.thickness, 2.0);
    assert_eq!(thin.location, planora_feature::WallLocation::Center);
    assert_eq!(
        rig.st().document.feature(id).unwrap().status,
        FeatureStatus::Ok
    );

    // Ohne „Dünn“ ist eine Kurve kein Profil: benannte Meldung, nichts angelegt.
    let n = rig.st().document.features().len();
    rig.st().selection.set_single(Some(Pick::SketchCurve {
        sketch: sk,
        curve: line,
    }));
    rig.press(Key::E);
    rig.click_text(TITLE, "Extrusion");
    let seen = rig.settle();
    assert!(
        has(&seen, &planora_i18n::tr!("extrude-curves-need-thin")),
        "{}",
        all(&seen)
    );
    rig.press(Key::Enter);
    assert_eq!(rig.st().document.features().len(), n);
    assert!(rig.tab().dialog.is_some(), "bleibt offen");
}

/// Skizze auf XY mit zwei sich kreuzenden Linien (kein geschlossenes Profil); gewählt im
/// Browser, wenn `selected`.
fn crossing_lines(
    w: &mut Workspace,
    selected: bool,
) -> (FeatureId, Vec<planora_sketch::model::CurveId>) {
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    let mut lines = Vec::new();
    for (a, b) in [((0.0, 0.0), (20.0, 20.0)), ((0.0, 20.0), (20.0, 0.0))] {
        let p = sketch.add_point(a.0, a.1).unwrap();
        let q = sketch.add_point(b.0, b.1).unwrap();
        lines.push(sketch.add_line(p, q).unwrap());
    }
    s.close_sketch();
    s.selection.set_single(None);
    s.selected_feature = selected.then_some(sk);
    (sk, lines)
}

/// Handtest 3 K5: Eine gewählte Skizze nur mit offenen Linien (zwei sich kreuzende) öffnet mit
/// Taste E das Fenster wie in Fusion: ihre Kurven als Profil, „Dünne Extrusion“ an; Enter legt
/// einen Körper an (die Wände treffen sich).
#[test]
fn key_e_on_sketch_with_only_open_lines_opens_thin_extrude() {
    let mut w = ws();
    let (sk, lines) = crossing_lines(&mut w, true);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.settle();
    assert!(rig.tab().dialog.is_some(), "{:?}", rig.st().info);
    assert!(rig.form().is_thin(), "offene Kurven: Dünne Extrusion");
    assert_eq!(rig.form().profiles(), &ProfileInput::Curves(lines.clone()));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (id, kind, _) = rig.last_feature();
    assert!(matches!(
        &kind,
        FeatureKind::Extrude { sketch, profiles: ProfileSel::Curves(c), .. } if *sketch == sk && c == &lines
    ));
    assert_eq!(
        rig.st().document.feature(id).unwrap().status,
        FeatureStatus::Ok
    );
    assert_eq!(rig.st().bodies.len(), 1, "kreuzende Wände: ein Körper");
}

/// Derselbe Fall über das Menü: mit der gewählten Skizze ihre Kurven, dünn; ohne Auswahl öffnet
/// das Fenster für die letzte Skizze ohne Vorwahl, ein Klick auf eine Kurve nimmt sie dünn.
#[test]
fn menu_extrude_on_sketch_with_only_open_lines_takes_its_curves() {
    let mut w = ws();
    let (sk, lines) = crossing_lines(&mut w, true);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    assert_eq!(
        app::create_blocked(rig.app.ws_mut(), CreateKind::Extrusion),
        None
    );
    app::do_create(rig.app.ws_mut(), CreateKind::Extrusion);
    rig.settle();
    assert!(rig.form().is_thin());
    assert_eq!(rig.form().profiles(), &ProfileInput::Curves(lines.clone()));

    rig.tab().dialog = None;
    rig.st().selected_feature = None;
    assert_eq!(
        app::create_blocked(rig.app.ws_mut(), CreateKind::Extrusion),
        None
    );
    app::do_create(rig.app.ws_mut(), CreateKind::Extrusion);
    rig.settle();
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[][..])));
    let mut f = rig.form().clone();
    f.take_click(
        rig.st(),
        PlaneClick::View(Pick::SketchCurve {
            sketch: sk,
            curve: lines[0],
        }),
    );
    assert!(f.is_thin());
    assert_eq!(f.profiles(), &ProfileInput::Curves(vec![lines[0]]));
}

#[test]
fn formula_in_start_offset_is_stored() {
    let (mut w, _) = sketch_ws();
    param(&mut w.active_tab_mut().state, "Breite", "40");
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.choose(TITLE, "Profilebene", "Versatz");
    rig.type_beside(TITLE, "Versatz", "Breite/8");
    let seen = rig.settle();
    assert!(has(&seen, "= 5,00 mm"), "{}", all(&seen));
    rig.type_beside(TITLE, "Abstand", "Breite/4");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, formulas) = rig.last_feature();
    assert_eq!(options(&kind).start, ExtrudeStart::Offset(5.0));
    assert!(matches!(kind, FeatureKind::Extrude { height, .. } if height == 10.0));
    assert_eq!(
        formulas.get(&FieldKey::StartVersatz).map(String::as_str),
        Some("Breite/8")
    );
    assert_eq!(
        formulas.get(&FieldKey::Hoehe).map(String::as_str),
        Some("Breite/4")
    );
}

/// Zwei Quader nebeneinander, eine Skizze unter beiden; der zweite mit dem Auge ausgeblendet.
fn two_boxes_ws() -> (Workspace, FeatureId, FeatureId, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    // Die Quader reichen von z = −5 bis 5: Die Skizze bei z = 0 liegt mitten darin.
    let q1 = quader(s, "Quader 1", DVec3::new(0.0, 0.0, -5.0));
    let q2 = quader(s, "Quader 2", DVec3::new(20.0, 0.0, -5.0));
    let sk = rect_sketch(s, &[(DVec2::new(2.0, 2.0), DVec2::new(28.0, 6.0))]);
    let j = s
        .bodies
        .iter()
        .position(|b| b.source.feature == q2)
        .unwrap();
    s.set_body_hidden(j, true);
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, q1, q2, sk)
}

#[test]
fn hidden_body_starts_unchecked_in_cut_list() {
    let (w, q1, q2, _) = two_boxes_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    // Berührt einen eingeblendeten Körper: Vorschlag Verbinden.
    assert_eq!(rig.form().op(), BodyOp::Join);
    rig.choose(TITLE, "Verbinden", "Ausschneiden");
    let seen = rig.settle();
    assert!(has(&seen, "Objekte zum Ausschneiden"), "{}", all(&seen));
    assert!(
        has(&seen, "Quader 1") && has(&seen, "Quader 2"),
        "{}",
        all(&seen)
    );
    let b1 = BodyRef {
        feature: q1,
        index: 0,
    };
    let b2 = BodyRef {
        feature: q2,
        index: 0,
    };
    let form = rig.form().clone();
    let list = form.body_list(&rig.tab().state);
    assert_eq!(list, vec![(b1, true), (b2, false)]);
    // Den ausgeblendeten Körper per Häkchen dazunehmen.
    rig.click_text(TITLE, "Quader 2");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, _) = rig.last_feature();
    let o = options(&kind);
    assert_eq!(o.op, BodyOp::Cut);
    assert_eq!(o.participants, Participants::Fixed(vec![b1, b2]));
}

/// 4444, in Fusion gemessen: Ein Schnitt, der mit einem ausgeblendeten Körper entsteht, lässt ihn
/// stehen, auch wenn man den Körper wieder einblendet und alles neu berechnet.
#[test]
fn a_new_cut_leaves_a_hidden_body_alone_for_good() {
    let (w, q1, q2, _) = two_boxes_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.choose(TITLE, "Verbinden", "Ausschneiden");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, kind, _) = rig.last_feature();
    let only = BodyRef {
        feature: q1,
        index: 0,
    };
    assert_eq!(options(&kind).participants, Participants::Fixed(vec![only]));
    let s = rig.st();
    let second = |s: &AppState| {
        s.bodies
            .iter()
            .position(|b| b.source.feature == q2)
            .unwrap()
    };
    let j = second(s);
    let faces = s.bodies[j].solid.faces.len();
    s.set_body_hidden(j, false);
    s.document.recompute();
    s.refresh();
    assert_eq!(s.bodies[second(s)].solid.faces.len(), faces);
    assert_eq!(faces, 6);
}

/// 4444, in Fusion gemessen: Beim Bearbeiten stehen nur sichtbare Körper in der Liste. Ein
/// inzwischen eingeblendeter kommt ohne Haken dazu und bleibt nach OK ungeschnitten.
#[test]
fn editing_a_cut_lists_a_body_shown_later_without_a_tick() {
    let (mut w, q1, q2, sk) = two_boxes_ws();
    let [b1, b2] = [q1, q2].map(|feature| BodyRef { feature, index: 0 });
    let s = &mut w.active_tab_mut().state;
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let e = s
        .create_extrude(ExtrudeSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            height: 7.0,
            taper: 0.0,
            options: ExtrudeOptions {
                op: BodyOp::Cut,
                participants: Participants::Fixed(vec![b1]),
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    let faces = |rig: &mut Rig| rig.st().document.body(b2).unwrap().faces.iter().count();
    let list = |rig: &mut Rig| {
        let tab = rig.tab();
        let form = tab.feature_dialog.as_ref().unwrap().extrude_form().unwrap();
        form.body_list(&tab.state)
    };
    let hide = |rig: &mut Rig, on: bool| {
        let j = rig.st().body_index(b2).unwrap();
        rig.st().set_body_hidden(j, on);
    };
    hide(&mut rig, true);
    rig.tab().open_edit(e);
    rig.settle();
    assert_eq!(
        list(&mut rig),
        [(b1, true)],
        "ausgeblendet: nicht in der Liste"
    );
    rig.press(Key::Escape);
    hide(&mut rig, false);
    rig.tab().open_edit(e);
    let seen = rig.settle();
    assert!(has(&seen, "Objekte zum Ausschneiden") && has(&seen, "Quader 2"));
    assert_eq!(list(&mut rig), [(b1, true), (b2, false)]);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    assert_eq!(options(&kind).participants, Participants::Fixed(vec![b1]));
    assert_eq!(faces(&mut rig), 6, "bleibt ungeschnitten");
}

#[test]
fn edit_dialog_shows_saved_values_and_toggle_auto() {
    let (mut w, q1, _, sk) = two_boxes_ws();
    let s = &mut w.active_tab_mut().state;
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let b1 = BodyRef {
        feature: q1,
        index: 0,
    };
    let e = s
        .create_extrude(ExtrudeSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            height: 7.0,
            taper: 0.0,
            options: ExtrudeOptions {
                op: BodyOp::Cut,
                participants: Participants::Fixed(vec![b1]),
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    let steps = rig.tab().history().undo_len();
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap_or_else(|| panic!("Titel fehlt: {}", all(&seen)));
    for t in [
        "7",
        "Ausschneiden",
        "Automatisch auswählen",
        "Anz. Körper",
        "Quader 1",
    ] {
        assert!(has(&seen, t), "„{t}“ fehlt: {}", all(&seen));
    }
    // Ändert die Körperliste: Hinweis auf betroffene spätere Schritte (hier keine).
    assert!(!seen.iter().any(|s| s.text.contains("spätere")));
    rig.click_text(&title, "Automatisch auswählen");
    let auto = |rig: &mut Rig| {
        rig.tab()
            .feature_dialog
            .as_ref()
            .and_then(|d| d.extrude_form())
            .map(ExtrudeForm::is_auto)
    };
    assert_eq!(auto(&mut rig), Some(true));
    rig.click_text(&title, "Übernehmen");
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    assert_eq!(options(&kind).participants, Participants::Auto);
    assert_eq!(rig.tab().history().undo_len(), steps + 1, "ein Schritt");
}

#[test]
fn edit_dialog_names_affected_later_steps() {
    let (mut w, _) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s.selected_feature.unwrap();
    let e = s.extrude_sketch(sk, 0, 5.0).unwrap();
    // Ein späterer Schritt mit Körperbezug auf die Extrusion.
    let body = BodyRef {
        feature: e,
        index: 0,
    };
    s.document
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body,
                delta: DVec3::new(1.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.tab().open_edit(e);
    let seen = rig.settle();
    assert!(
        !seen.iter().any(|s| s.text.contains("spätere")),
        "unverändert"
    );
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap();
    rig.choose(&title, "Neuer Körper", "Verbinden");
    let seen = rig.settle();
    assert!(
        has(
            &seen,
            "1 späterer Schritt bezieht sich auf Körper dieser Extrusion und wird umgehängt."
        ),
        "{}",
        all(&seen)
    );
}

#[test]
fn escape_leaves_document_unchanged() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    let before = rig.st().document.features().len();
    let steps = rig.tab().history().undo_len();
    rig.press(Key::E);
    rig.choose(TITLE, "Profilebene", "Objekt");
    // Das Feld „Objekt“ wählt jetzt in der Ansicht.
    assert!(rig.st().plane_pick.is_some());
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert!(rig.st().plane_pick.is_none(), "Wahlmodus beendet");
    assert!(rig.st().profile_pick.is_none());
    assert_eq!(rig.st().document.features().len(), before);
    assert_eq!(rig.tab().history().undo_len(), steps);

    // Beim Bearbeiten: geänderte Felder verfallen, der Marker kehrt zurück.
    let sk = rig.st().selected_feature.unwrap();
    let e = rig.st().extrude_sketch(sk, 0, 5.0).unwrap();
    rig.app.ws_mut().observe_history(false);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    let steps = rig.tab().history().undo_len();
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap();
    rig.choose(&title, "Eine Seite", "Zwei Seiten");
    rig.press(Key::Escape);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.st().document.feature(e).unwrap().kind, kind);
    assert_eq!(rig.tab().history().undo_len(), steps);
}

#[test]
fn picking_whole_sketch_in_browser_takes_all_profiles() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = rect_sketch(
        s,
        &[
            (DVec2::ZERO, DVec2::new(4.0, 3.0)),
            (DVec2::new(10.0, 0.0), DVec2::new(14.0, 3.0)),
        ],
    );
    // Ohne Auswahl (eine gewählte Skizze nähme alle Profile, Handtest A3).
    s.selected_feature = None;
    w.observe_history(false);
    let mut rig = Rig::new(w);
    // Über das Menü (ohne Auswahl): die letzte Skizze, zwei Profile, keins vorgewählt.
    app::do_create(rig.app.ws_mut(), CreateKind::Extrusion);
    rig.settle();
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[][..])));
    // Klick auf die Skizze im Browser (links neben dem Fenster).
    let seen = rig.settle();
    let row = seen
        .iter()
        .filter(|s| s.text == "Skizze 1")
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .expect("Skizze im Browser")
        .rect;
    rig.click(row.center());
    rig.settle();
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[0usize, 1][..])));
    rig.press(Key::Enter);
    assert_eq!(
        rig.st().bodies.len(),
        2,
        "zwei getrennte Profile, zwei Körper"
    );
}

#[test]
fn english_labels_match_fusion_names() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.form().set_direction(DirectionKind::TwoSides);
    rig.form().set_thin(true);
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
            "Extrude",
            "Type",
            "Thin Extrude",
            "Profiles",
            "Tangent Chain",
            "Start",
            "Profile Plane",
            "Direction",
            "Two Sides",
            "Side 1",
            "Side 2",
            "Extent Type",
            "Distance",
            "Taper Angle",
            "Wall Thickness",
            "Wall Location",
            "Operation",
            "Cut",
            "Objects To Cut",
        ],
        &mut rig,
    );
    expect(
        german(),
        &[
            "Extrudieren",
            "Typ",
            "Dünne Extrusion",
            "Profile",
            "Tangentenkette",
            "Profilebene",
            "Richtung",
            "Zwei Seiten",
            "Seite 1",
            "Seite 2",
            "Grenztyp",
            "Abstand",
            "Konuswinkel",
            "Wandstärke",
            "Wandposition",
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
    let sk = rect_sketch(&mut s, &[(DVec2::ZERO, DVec2::new(4.0, 3.0))]);
    let create = ExtrudeForm::new_create(&s, sk, None);
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let edit = ExtrudeForm::edit(&s, e).unwrap();
    for f in [&create, &edit] {
        assert!(DIALOG_KEYS.contains(&f.dock_key()), "{}", f.dock_key());
    }
    assert_ne!(create.dock_key(), edit.dock_key());
    assert!(
        ExtrudeForm::edit(&s, sk).is_none(),
        "eine Skizze ist keine Extrusion"
    );
}

#[test]
fn spec_reads_formulas_only_for_shown_fields() {
    let mut s = AppState::new();
    param(&mut s, "Breite", "40");
    let sk = rect_sketch(&mut s, &[(DVec2::ZERO, DVec2::new(4.0, 3.0))]);
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    assert!(f.set_text(FieldKey::StartVersatz, "Breite/8"));
    // Start „Profilebene“: der Versatz gehört nicht zur Extrusion.
    let spec = f.spec(&s).unwrap();
    assert!(spec.formulas.is_empty(), "{:?}", spec.formulas);
    assert_eq!(spec.options.start, ExtrudeStart::ProfilePlane);
    f.set_start(planora_app::extrude_dialog::StartKind::Offset);
    let spec = f.spec(&s).unwrap();
    assert_eq!(spec.options.start, ExtrudeStart::Offset(5.0));
    assert_eq!(
        spec.formulas
            .get(&FieldKey::StartVersatz)
            .map(String::as_str),
        Some("Breite/8")
    );
    // Ohne Startobjekt: benannte Meldung statt eines Fehlers im Modell.
    f.set_start(planora_app::extrude_dialog::StartKind::Object);
    assert_eq!(
        f.spec(&s).unwrap_err().text(),
        planora_i18n::tr!("extrude-pick-start-object")
    );
}

// ---- Fix-Runde 1 ------------------------------------------------------------------------------

fn edit_form(rig: &mut Rig) -> ExtrudeForm {
    rig.tab()
        .feature_dialog
        .as_ref()
        .and_then(|d| d.extrude_form())
        .expect("Fenster „Extrudieren“ (Bearbeiten) offen")
        .clone()
}

/// Gespeichert `[b1, b2]`, die Hülle berührt nur `b2`: Öffnen und sofort Übernehmen ändert
/// Reihenfolge und Plätze der Beteiligten nicht.
#[test]
fn edit_keeps_stored_participant_order() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let q1 = quader(s, "Quader 1", DVec3::new(0.0, 0.0, -5.0));
    let q2 = quader(s, "Quader 2", DVec3::new(20.0, 0.0, -5.0));
    // Nur über dem zweiten Quader.
    let sk = rect_sketch(s, &[(DVec2::new(22.0, 2.0), DVec2::new(28.0, 6.0))]);
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let b1 = BodyRef {
        feature: q1,
        index: 0,
    };
    let b2 = BodyRef {
        feature: q2,
        index: 0,
    };
    let e = s
        .create_extrude(ExtrudeSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            height: 3.0,
            taper: 0.0,
            options: ExtrudeOptions {
                op: BodyOp::Cut,
                participants: Participants::Fixed(vec![b1, b2]),
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap_or_else(|| panic!("Titel fehlt: {}", all(&seen)));
    let form = edit_form(&mut rig);
    let state = &rig.tab().state;
    assert_eq!(
        form.body_list(state),
        vec![(b1, true), (b2, true)],
        "gespeicherte zuerst"
    );
    let spec = form.spec(state).unwrap();
    assert_eq!(spec.options.participants, Participants::Fixed(vec![b1, b2]));
    assert_eq!(affected_later_steps(state, e, &spec), 0);
    rig.click_text(&title, "Übernehmen");
    rig.settle();
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    assert_eq!(
        options(&kind).participants,
        Participants::Fixed(vec![b1, b2])
    );
}

/// Ein Zylinder (gewölbte Mantelfläche) und eine Skizze daneben.
fn cylinder_ws() -> (
    Workspace,
    FeatureId,
    usize,
    planora_kernel::Id<planora_kernel::Face>,
) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let c = s
        .document
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(40.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    let sk = rect_sketch(s, &[(DVec2::new(0.0, 0.0), DVec2::new(10.0, 5.0))]);
    let body = s.bodies.iter().position(|b| b.source.feature == c).unwrap();
    let solid = &s.bodies[body].solid;
    let curved = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| planora_sketch::plane_of_face(solid, *id).is_none())
        .expect("Mantelfläche");
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk, body, curved)
}

fn face_click(body: usize, face: planora_kernel::Id<planora_kernel::Face>) -> PlaneClick {
    PlaneClick::View(Pick::Face(planora_render::FaceRef { body, face }))
}

/// Ruling 10: Eine gewölbte Fläche als Ziel von „Auf Objekt“ wird benannt abgelehnt; als
/// Startobjekt ebenso („Die Fläche ist nicht eben.“).
#[test]
fn curved_face_as_target_or_start_object_is_refused() {
    let (w, sk, body, curved) = cylinder_ws();
    let s = &w.active_tab().state;
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_extent(0, ExtentKind::ToObject);
    f.set_active(ActiveField::Target(0));
    f.take_click(s, face_click(body, curved));
    let err = f.error().expect("abgelehnt");
    assert!(err.contains("Als Ziel ‚Auf Objekt‘"), "{err}");
    assert_eq!(f.active(), ActiveField::Target(0), "Feld bleibt aktiv");
    assert!(f.spec(s).is_err(), "kein Ziel übernommen");

    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_start(StartKind::Object);
    f.set_active(ActiveField::StartObject);
    f.take_click(s, face_click(body, curved));
    assert_eq!(f.error().as_deref(), Some("Die Fläche ist nicht eben."));
    assert!(f.spec(s).is_err(), "kein Startobjekt übernommen");
}

/// Ruling 10: Ein im Browser gewählter ganzer Körper bei aktivem Zielfeld wird abgelehnt; eine
/// Körperwahl von vor dem Umschalten auf „Auf Objekt“ löst keine Meldung aus.
#[test]
fn whole_body_as_target_is_refused_but_old_selection_is_not() {
    let (w, sk, _, _) = cylinder_ws();
    let mut rig = Rig::new(w);
    // Alte Wahl: Körper vor dem Öffnen gewählt.
    rig.st().selected_feature = Some(sk);
    rig.press(Key::E);
    rig.st().selected_body = Some(0);
    rig.settle();
    rig.form().set_extent(0, ExtentKind::ToObject);
    rig.form().set_active(ActiveField::Target(0));
    rig.settle();
    assert_eq!(rig.form().error(), None, "alte Wahl zählt nicht");
    assert_eq!(rig.st().selected_body, Some(0));
    // Neue Wahl eines ganzen Körpers bei aktivem Zielfeld.
    rig.st().selected_body = None;
    rig.settle();
    rig.st().selected_body = Some(0);
    rig.settle();
    let err = rig.form().error().expect("abgelehnt");
    assert!(err.contains("Als Ziel ‚Auf Objekt‘"), "{err}");
    assert_eq!(rig.st().selected_body, None, "Wahl verworfen");
}

/// Die Formeln aller übrigen Felder werden gespeichert, wenn ihr Feld gezeigt wird.
#[test]
fn formulas_of_all_fields_are_stored() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    param(s, "t", "2 mm");
    let s = &w.active_tab().state;
    // Zwei Seiten: Abstand 2 und Konus 2, Seite 1 auf eine Ebene mit Versatz, Seite 2 ebenso.
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_direction(DirectionKind::TwoSides);
    f.set_text(FieldKey::Abstand2, "t * 3");
    f.set_text(FieldKey::Verjuengung2, "2 * 3");
    let spec = f.spec(s).unwrap();
    assert_eq!(
        spec.formulas.get(&FieldKey::Abstand2).map(|t| t.as_str()),
        Some("t * 3")
    );
    assert_eq!(
        spec.formulas
            .get(&FieldKey::Verjuengung2)
            .map(|t| t.as_str()),
        Some("2 * 3")
    );
    for side in 0..2 {
        f.set_extent(side, ExtentKind::ToObject);
        f.set_target(
            side,
            planora_feature::ExtentTarget::Base(planora_feature::planes::PlaneBase::Standard(
                StandardPlane::XY,
            )),
        );
    }
    f.set_text(FieldKey::ZielVersatz, "t + 1");
    f.set_text(FieldKey::ZielVersatz2, "t + 2");
    let spec = f.spec(s).unwrap();
    assert_eq!(
        spec.formulas
            .get(&FieldKey::ZielVersatz)
            .map(|t| t.as_str()),
        Some("t + 1")
    );
    assert_eq!(
        spec.formulas
            .get(&FieldKey::ZielVersatz2)
            .map(|t| t.as_str()),
        Some("t + 2")
    );
    // Dünn: Wandstärke.
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_thin(true);
    f.set_text(FieldKey::Wandstaerke, "t / 2");
    let spec = f.spec(s).unwrap();
    assert_eq!(
        spec.formulas
            .get(&FieldKey::Wandstaerke)
            .map(|t| t.as_str()),
        Some("t / 2")
    );
    assert_eq!(spec.options.thin.map(|t| t.thickness), Some(1.0));
}

// ---- Handtest-Nacharbeit (Abschnitt C) -------------------------------------------------------

/// Fläche des Körpers 0 mit der Normalen +z.
fn top_pick(s: &AppState) -> Pick {
    let solid = &s.bodies[0].solid;
    let face = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|f| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .expect("Deckel");
    Pick::Face(planora_render::FaceRef { body: 0, face })
}

/// Fensterfläche des Extrudieren-Fensters und die Texte darin (ohne Aufklappmenüs).
fn window_and_texts(rig: &mut Rig, lang: &planora_i18n::Lang) -> (Rect, Vec<Seen>) {
    let seen = with_lang(lang, || {
        rig.settle();
        rig.settle()
    });
    let id = rig.form().window_id();
    let rect = rig
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("Fenster gezeichnet");
    let inside: Vec<Seen> = seen
        .into_iter()
        .filter(|s| rect.contains(s.rect.center()))
        .collect();
    (rect, inside)
}

/// Handtest D3: Das Fenster ist so breit wie sein Inhalt (keine leere rechte Hälfte), in beiden
/// Sprachen und in allen Zuständen; nichts ragt hinaus, die Felder stehen bündig.
#[test]
fn dialog_width_fits_its_content_in_both_languages_and_all_states() {
    let (mut w, _) = sketch_ws();
    // Ein Körper unter dem Profil: Körperliste bei „Verbinden“/„Ausschneiden“.
    quader(
        &mut w.active_tab_mut().state,
        "Quader 1",
        DVec3::new(-1.0, -1.0, -10.0),
    );
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    type Setup = fn(&mut ExtrudeForm);
    let states: [(&str, Setup); 4] = [
        ("Vorgabe", |_| {}),
        ("Dünn", |f| f.set_thin(true)),
        ("Zwei Seiten", |f| f.set_direction(DirectionKind::TwoSides)),
        ("Körperliste", |f| f.set_op(BodyOp::Cut)),
    ];
    for (lang, labels) in [
        (german(), ["Start", "Grenztyp", "Operation"]),
        (english(), ["Start", "Extent Type", "Operation"]),
    ] {
        for (name, setup) in states {
            setup(rig.form());
            let (rect, texts) = window_and_texts(&mut rig, &lang);
            assert!(
                rect.width() < 470.0,
                "{name}: Breite {} (früher fest 480)",
                rect.width()
            );
            let right = texts.iter().map(|t| t.rect.right()).fold(0.0, f32::max);
            assert!(right <= rect.right() + 0.5, "{name}: ragt hinaus");
            assert!(
                rect.right() - right < 90.0,
                "{name}: rechts {} px leer ({})",
                rect.right() - right,
                all(&texts)
            );
            // Felder bündig: Die Auswahllisten der Raster beginnen auf einer Linie.
            let starts: Vec<f32> = labels
                .iter()
                .filter_map(|l| {
                    let lr = texts.iter().find(|t| t.text == *l)?.rect;
                    texts
                        .iter()
                        .filter(|t| {
                            // Schriftsymbole (ein Zeichen) vor dem Text zählen nicht.
                            t.text.chars().count() > 1
                                && t.rect.left() > lr.right()
                                && (t.rect.center().y - lr.center().y).abs() < 6.0
                        })
                        .map(|t| t.rect.left())
                        .min_by(f32::total_cmp)
                })
                .collect();
            assert!(starts.len() >= 2, "{name}: {}", all(&texts));
            assert!(
                starts.windows(2).all(|w| (w[0] - w[1]).abs() < 1.0),
                "{name}: nicht bündig {starts:?}"
            );
        }
    }
}

/// Handtest A3: E auf eine Skizze mit mehreren Profilen (Skizze gewählt) nimmt alle Profile.
#[test]
fn e_on_selected_sketch_with_several_profiles_takes_all() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = rect_sketch(
        s,
        &[
            (DVec2::ZERO, DVec2::new(4.0, 3.0)),
            (DVec2::new(10.0, 0.0), DVec2::new(14.0, 3.0)),
        ],
    );
    s.selected_feature = Some(sk);
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    assert_eq!(rig.form().sketch_profiles(), Some((sk, &[0usize, 1][..])));
}

/// Handtest A1: Griff und Pfeil sitzen in der Mitte der gewählten Profile, nicht am
/// Skizzenursprung.
#[test]
fn grip_sits_at_the_profile_centroid() {
    let (w, sk) = sketch_ws();
    let s = &w.active_tab().state;
    let f = ExtrudeForm::new_create(s, sk, None);
    let g = f.grip().expect("Griff");
    assert!(
        (g.origin - DVec3::new(2.0, 1.5, 0.0)).length() < 1e-6,
        "{:?}",
        g.origin
    );
}

/// Handtest A5: Zwei Extrusionen derselben Skizze heißen verschieden; eine Extrusion von
/// Flächen einer Extrusion hat den Vorsatz nur einmal.
#[test]
fn extrusion_names_are_unique_without_doubled_prefix() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    let mut names = Vec::new();
    for _ in 0..2 {
        let f = ExtrudeForm::new_create(s, sk, None);
        let id = s.create_extrude(f.spec(s).unwrap()).unwrap();
        names.push(s.document.feature(id).unwrap().name.clone());
    }
    assert_ne!(names[0], names[1], "{names:?}");
    let n = extrusion_name(&s.document, &names[0]);
    assert_eq!(n.matches(&names[0]).count(), 1, "{n}");
    assert!(!n.contains(": Extrusion"), "doppelter Vorsatz: {n}");
    assert_ne!(n, names[0]);
    assert_ne!(n, names[1]);
}

/// Handtest A2: Die Kamera bleibt nach „Erzeugen“ und beim Öffnen von „Bearbeiten“.
#[test]
fn camera_stays_on_create_and_on_edit() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    let cam = *rig.st().camera();
    rig.press(Key::E);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(*rig.st().camera(), cam, "nach Erzeugen");
    let (id, _, _) = rig.last_feature();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(*rig.st().camera(), cam, "beim Öffnen von Bearbeiten");
}

/// Handtest A6: Bei Skizzenprofilen nimmt ein Klick auf eine ebene Fläche diese als Profil (mit
/// gewähltem Skizzenprofil: benannte Meldung statt Mischen); Startobjekt nach Zurückschalten auf
/// „Objekt“ ist leer.
#[test]
fn face_click_with_sketch_profiles_and_start_object_reset() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    quader(s, "Quader 1", DVec3::new(20.0, 0.0, 0.0));
    let s = &w.active_tab().state;
    let top = top_pick(s);
    let mut f = ExtrudeForm::new_create(s, sk, None);
    assert_eq!(f.sketch_profiles(), Some((sk, &[0usize][..])));
    f.take_click(s, PlaneClick::View(top));
    assert!(f.error().is_some(), "Mischen wird gemeldet");
    assert!(matches!(f.profiles(), ProfileInput::Sketch(_)));
    f.set_sketch_profiles(&[]);
    f.take_click(s, PlaneClick::View(top));
    assert!(
        matches!(f.profiles(), ProfileInput::Faces(v) if v.len() == 1),
        "{:?}",
        f.profiles()
    );
    // Startobjekt: gewählt, weg geschaltet, wieder „Objekt“ → leer und aktiv.
    f.set_start(StartKind::Object);
    f.set_start_object(planora_feature::planes::PlaneBase::Standard(
        StandardPlane::XY,
    ));
    f.set_start(StartKind::ProfilePlane);
    f.set_start(StartKind::Object);
    assert!(f.start_object().is_none());
    assert_eq!(f.active(), ActiveField::StartObject);
}

/// Handtest A7: „Verbinden“ ohne Körper sagt, dass ein neuer Körper entsteht.
#[test]
fn join_without_bodies_shows_new_body_hint() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.form().set_op(BodyOp::Join);
    let seen = rig.settle();
    let hint = planora_i18n::tr!("extrude-join-makes-new-body");
    assert!(has(&seen, &hint), "{}", all(&seen));
    rig.form().set_op(BodyOp::NewBody);
    assert!(!has(&rig.settle(), &hint));
}

/// Handtest D2: Bei „Symmetrisch“ gibt es keinen Grenztyp, nur den Abstand (wie Fusion).
#[test]
fn symmetric_offers_no_extent_type() {
    let (w, _) = sketch_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.form().set_extent(0, ExtentKind::All);
    rig.form().set_direction(DirectionKind::Symmetric);
    let seen = rig.settle();
    assert!(!has(&seen, "Grenztyp"), "{}", all(&seen));
    assert!(has(&seen, "Abstand"));
    let tab = rig.app.ws_mut().active_tab_mut();
    let Some(CreateDialog::Extrude(f)) = tab.dialog.as_ref() else {
        panic!("kein Fenster");
    };
    let spec = f.spec(&tab.state).unwrap();
    assert!(matches!(
        spec.options.extent,
        planora_feature::Extent::Distance
    ));
}

/// Handtest 2, H3: Die Meldung „lassen sich nicht mischen“ verschwindet, sobald keine
/// Skizzenprofile mehr gewählt sind (nichts wird mehr gemischt).
#[test]
fn mix_message_disappears_after_deselecting_the_sketch_profile() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    quader(s, "Quader 1", DVec3::new(20.0, 0.0, 0.0));
    let s = &w.active_tab().state;
    let top = top_pick(s);
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.take_click(s, PlaneClick::View(top));
    assert!(f.error().is_some(), "Mischen wird gemeldet");
    f.set_sketch_profiles(&[]);
    assert_eq!(f.error(), None);

    // Im laufenden Fenster: Klick auf die Fläche, dann das Skizzenprofil in der Ansicht abwählen.
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    let mix = planora_i18n::tr!("extrude-profile-mix");
    rig.st().plane_pick.as_mut().expect("Wahlmodus").clicked = Some(PlaneClick::View(top));
    assert!(has(&rig.settle(), &mix), "Mischen wird angezeigt");
    rig.st().profile_pick.as_mut().expect("Profilwahl").clicked = Some((0, Modifiers::NONE));
    let seen = rig.settle();
    assert!(
        matches!(rig.form().profiles(), ProfileInput::Sketch(v) if v.is_empty()),
        "{:?}",
        rig.form().profiles()
    );
    assert!(!has(&seen, &mix), "{}", all(&seen));
}

/// Liegt `p` im Material des Rings zwischen `outer` und `hole` (je kleinste und größte Ecke),
/// mindestens `margin` von beiden Rändern entfernt?
fn in_ring(p: DVec2, outer: (DVec2, DVec2), hole: (DVec2, DVec2), margin: f64) -> bool {
    let inside = |p: DVec2, (lo, hi): (DVec2, DVec2), m: f64| {
        p.x >= lo.x + m && p.y >= lo.y + m && p.x <= hi.x - m && p.y <= hi.y - m
    };
    inside(p, outer, margin) && !inside(p, hole, -margin)
}

const RING: [(DVec2, DVec2); 2] = [
    (DVec2::new(0.0, 0.0), DVec2::new(30.0, 20.0)),
    (DVec2::new(5.0, 5.0), DVec2::new(25.0, 15.0)),
];

/// Index des Ringprofils (das mit Loch) der Skizze `sk`.
fn ring_profile(s: &AppState, sk: FeatureId) -> usize {
    let sketch = s.document.sketch_of(sk).unwrap();
    let ex = s.profile_cache.get(sketch);
    ex.profiles
        .iter()
        .position(|p| !p.holes.is_empty())
        .unwrap()
}

/// Handtest 2, H4 a: Bei einem Ring (Profil mit Loch) sitzt der Griff im Ringmaterial, nicht im
/// Loch (Schwerpunkt) und nicht am Rand.
#[test]
fn grip_of_a_ring_profile_sits_in_the_ring_material() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = rect_sketch(s, &RING);
    let ring = ring_profile(s, sk);
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_sketch_profiles(&[ring]);
    f.publish_grip(s);
    let o = f.grip().expect("Griff").origin;
    assert!(o.z.abs() < 1e-9, "{o:?}");
    assert!(in_ring(o.truncate(), RING[0], RING[1], 2.4), "{o:?}");
}

/// Handtest 2, H4 a: dasselbe für eine Fläche mit Loch (Deckfläche eines Rings).
#[test]
fn grip_of_a_face_with_hole_sits_in_the_ring_material() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = rect_sketch(s, &RING);
    let ring = ring_profile(s, sk);
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_sketch_profiles(&[ring]);
    s.create_extrude(f.spec(s).unwrap()).unwrap();
    s.refresh();
    let top = top_pick(s);
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_sketch_profiles(&[]);
    f.take_click(s, PlaneClick::View(top));
    assert!(matches!(f.profiles(), ProfileInput::Faces(v) if v.len() == 1));
    f.publish_grip(s);
    let o = f.grip().expect("Griff").origin;
    let h = f.spec(s).unwrap().height;
    assert!((o.z - h).abs() < 1e-9, "{o:?}");
    assert!(in_ring(o.truncate(), RING[0], RING[1], 2.4), "{o:?}");
}

/// Handtest 2, H4 b: Bei einer offenen Kurve (L-Zug 20 + 10) sitzt der Griff in der Mitte des
/// Zugs (nach 15 von 30), nicht am Skizzenursprung.
#[test]
fn grip_of_an_open_chain_sits_at_its_middle() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    let a = sketch.add_point(10.0, 5.0).unwrap();
    let b = sketch.add_point(30.0, 5.0).unwrap();
    let c = sketch.add_point(30.0, 15.0).unwrap();
    // Absichtlich in umgekehrter Reihenfolge angelegt und gewählt.
    let second = sketch.add_line(c, b).unwrap();
    let first = sketch.add_line(a, b).unwrap();
    s.close_sketch();
    let mut f = ExtrudeForm::new_create(s, sk, None);
    for curve in [second, first] {
        f.take_click(s, PlaneClick::View(Pick::SketchCurve { sketch: sk, curve }));
    }
    assert!(matches!(f.profiles(), ProfileInput::Curves(v) if v.len() == 2));
    f.publish_grip(s);
    let o = f.grip().expect("Griff").origin;
    assert!((o - DVec3::new(25.0, 5.0, 0.0)).length() < 1e-6, "{o:?}");
}

/// Deckfläche (Normale +z) des Körpers `body`.
fn top_of_body(s: &AppState, body: usize) -> Pick {
    let solid = &s.bodies[body].solid;
    let face = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|f| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .expect("Deckel");
    Pick::Face(planora_render::FaceRef { body, face })
}

/// Review M4: Flächen in verschiedenen Ebenen; der Griff bleibt auf der ersten Fläche (in deren
/// Ebene er steht), statt verzerrt zwischen die Flächen projiziert zu werden.
#[test]
fn grip_of_faces_in_two_planes_stays_on_the_first_face() {
    let (mut w, sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
    quader(s, "Quader 1", DVec3::new(0.0, 0.0, 0.0));
    quader(s, "Quader 2", DVec3::new(20.0, 0.0, 5.0));
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_sketch_profiles(&[]);
    let (a, b) = (top_of_body(s, 0), top_of_body(s, 1));
    f.take_click(s, PlaneClick::View(a));
    f.take_click(s, PlaneClick::View(b));
    assert!(matches!(f.profiles(), ProfileInput::Faces(v) if v.len() == 2));
    f.publish_grip(s);
    let o = f.grip().expect("Griff").origin;
    assert!((o - DVec3::new(5.0, 5.0, 10.0)).length() < 1e-6, "{o:?}");
}

/// Skizze mit Linien (je Punktpaar) und der Form dazu.
fn lines_form(segments: &[(DVec2, DVec2)]) -> DVec3 {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    let mut curves = Vec::new();
    let mut pts: Vec<(DVec2, planora_sketch::model::PointId)> = Vec::new();
    for &(a, b) in segments {
        let mut point = |p: DVec2| match pts.iter().find(|(q, _)| q.distance(p) < 1e-9) {
            Some((_, id)) => *id,
            None => {
                let id = sketch.add_point(p.x, p.y).unwrap();
                pts.push((p, id));
                id
            }
        };
        let (pa, pb) = (point(a), point(b));
        curves.push(sketch.add_line(pa, pb).unwrap());
    }
    s.close_sketch();
    let mut f = ExtrudeForm::new_create(s, sk, None);
    f.set_sketch_profiles(&[]);
    for curve in curves {
        f.take_click(s, PlaneClick::View(Pick::SketchCurve { sketch: sk, curve }));
    }
    assert!(
        matches!(f.profiles(), ProfileInput::Curves(_)),
        "{:?}",
        f.profiles()
    );
    f.publish_grip(s);
    f.grip().expect("Griff").origin
}

/// Review M6: einzelne Linie, geschlossener Zug und T-Verzweigung.
#[test]
fn grip_of_single_closed_and_branched_curves() {
    let v = DVec2::new;
    // Einzelne Linie: ihre Mitte.
    let o = lines_form(&[(v(2.0, 1.0), v(12.0, 1.0))]);
    assert!((o - DVec3::new(7.0, 1.0, 0.0)).length() < 1e-6, "{o:?}");
    // Geschlossenes Rechteck 20 × 10: Mitte einer langen Seite (dem Schwerpunkt am nächsten).
    let o = lines_form(&[
        (v(0.0, 0.0), v(20.0, 0.0)),
        (v(20.0, 0.0), v(20.0, 10.0)),
        (v(20.0, 10.0), v(0.0, 10.0)),
        (v(0.0, 10.0), v(0.0, 0.0)),
    ]);
    assert!(
        (o.x - 10.0).abs() < 1e-6 && (o.y.abs() < 1e-6 || (o.y - 10.0).abs() < 1e-6),
        "{o:?}"
    );
    // T: zwei Arme auf der x-Achse, ein Stiel nach oben; der Griff liegt auf dem Stiel nahe dem
    // Längenschwerpunkt (10; 32/28).
    let o = lines_form(&[
        (v(0.0, 0.0), v(10.0, 0.0)),
        (v(10.0, 0.0), v(20.0, 0.0)),
        (v(10.0, 0.0), v(10.0, 8.0)),
    ]);
    assert!(
        (o - DVec3::new(10.0, 32.0 / 28.0, 0.0)).length() < 1e-6,
        "{o:?}"
    );
}

/// Review N3: Holt Rückgängig/Wiederholen bei offenem Fenster einen anderen Stand der Skizze
/// zurück (gleiche Kennungen, anderes Rechteck), rechnet der Griff neu, auch beim Zurückspringen
/// auf den ersten Stand. Der Schlüssel enthält `model_edit_count`, und `Document::restore`
/// erhöht ihn immer (nie Rückkehr zu einem früheren Wert).
#[test]
fn grip_follows_undo_and_redo_while_the_dialog_is_open() {
    let (w, _) = sketch_ws();
    let a = w.active_tab().state.document.snapshot();
    let mut w2 = ws();
    let s2 = &mut w2.active_tab_mut().state;
    rect_sketch(s2, &[(DVec2::new(10.0, 10.0), DVec2::new(14.0, 13.0))]);
    let b = s2.document.snapshot();

    let mut rig = Rig::new(w);
    rig.press(Key::E);
    rig.settle();
    let grip = |rig: &mut Rig| rig.form().grip().expect("Griff").origin;
    let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
    assert!(
        near(grip(&mut rig), DVec3::new(2.0, 1.5, 0.0)),
        "{:?}",
        grip(&mut rig)
    );
    let mut counts = vec![rig.st().document.model_edit_count()];
    for (snap, want) in [
        (b.clone(), DVec3::new(12.0, 11.5, 0.0)),
        (a, DVec3::new(2.0, 1.5, 0.0)),
        (b, DVec3::new(12.0, 11.5, 0.0)),
    ] {
        rig.st().restore_document(snap).unwrap();
        rig.settle();
        assert!(
            near(grip(&mut rig), want),
            "{:?} statt {want:?}",
            grip(&mut rig)
        );
        counts.push(rig.st().document.model_edit_count());
    }
    assert!(counts.windows(2).all(|w| w[0] < w[1]), "{counts:?}");
}

/// Handtest 2 (Drehen), Befund 1, auch hier: Ein Klick auf eine gewölbte Fläche bei gewähltem
/// Skizzenprofil ändert die Wahl nicht und meldet „keine ebene Fläche“ statt „mischen“; die
/// Meldung geht beim nächsten Klick ins Leere.
#[test]
fn a_curved_profile_face_changes_nothing_and_its_message_goes_on_an_empty_click() {
    let (mut w, _sk) = sketch_ws();
    let s = &mut w.active_tab_mut().state;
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
    let solid = &s.bodies[0].solid;
    let side = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| planora_sketch::plane_of_face(solid, *id).is_none())
        .expect("Mantelfläche");
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    let before = rig.form().profiles().clone();
    let not_planar = planora_i18n::tr!("extrude-face-not-planar");
    rig.st().plane_pick.as_mut().expect("Wahlmodus").clicked =
        Some(PlaneClick::View(Pick::Face(planora_render::FaceRef {
            body: 0,
            face: side,
        })));
    let seen = rig.settle();
    assert!(has(&seen, &not_planar), "{}", all(&seen));
    assert!(!has(&seen, &planora_i18n::tr!("extrude-profile-mix")));
    assert_eq!(rig.form().profiles(), &before, "Wahl unverändert");
    rig.st().plane_pick.as_mut().expect("Wahlmodus").missed = true;
    let seen = rig.settle();
    assert!(!has(&seen, &not_planar), "{}", all(&seen));
    assert_eq!(rig.form().error(), None);
}

// ---- TP 5c Task 4 -----------------------------------------------------------------------------

/// M3: Wer beim Bearbeiten auf „Neuer Körper“ umstellt, hinterlässt beim Übernehmen keine
/// feste Beteiligtenliste (sie bindet sonst an fremde Körper).
#[test]
fn switching_to_new_body_clears_the_participant_list_on_ok() {
    let (mut w, q1, _, sk) = two_boxes_ws();
    let s = &mut w.active_tab_mut().state;
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let b1 = BodyRef {
        feature: q1,
        index: 0,
    };
    let e = s
        .create_extrude(ExtrudeSpec {
            sketch: sk,
            profiles: ProfileSel::Refs(vec![refs[0].clone()]),
            height: 7.0,
            taper: 0.0,
            options: ExtrudeOptions {
                op: BodyOp::Join,
                participants: Participants::Fixed(vec![b1]),
                ..Default::default()
            },
            formulas: Formulas::new(),
        })
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.tab().open_edit(e);
    let seen = rig.settle();
    let title = seen
        .iter()
        .find(|s| s.text.ends_with("bearbeiten"))
        .map(|s| s.text.clone())
        .unwrap_or_else(|| panic!("Titel fehlt: {}", all(&seen)));
    rig.choose(&title, "Verbinden", "Neuer Körper");
    rig.click_text(&title, "Übernehmen");
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let kind = rig.st().document.feature(e).unwrap().kind.clone();
    let o = options(&kind);
    assert_eq!(o.op, BodyOp::NewBody);
    assert_eq!(o.participants, Participants::default());
}

/// Die Befehle heißen wie in Fusion: „Extrudieren“ und „Drehen“ (nur die Texte; die
/// Befehlskennungen bleiben).
#[test]
fn commands_are_named_like_fusion() {
    use planora_i18n::tr;
    with_lang(&german(), || {
        assert_eq!(tr!("action-extrude-sketch"), "Extrudieren");
        assert_eq!(tr!("action-revolve-sketch"), "Drehen");
        assert_eq!(tr!("menu-create-extrude"), "Extrudieren …");
        assert_eq!(tr!("menu-create-revolve"), "Drehen …");
        assert_eq!(tr!("create-revolve-title"), "Drehen");
    });
    with_lang(&english(), || {
        assert_eq!(tr!("action-extrude-sketch"), "Extrude");
        assert_eq!(tr!("action-revolve-sketch"), "Revolve");
        assert_eq!(tr!("menu-create-extrude"), "Extrude …");
        assert_eq!(tr!("menu-create-revolve"), "Revolve …");
        assert_eq!(tr!("create-revolve-title"), "Revolve");
    });
}

/// Die Einheit wechselt bei offenem Fenster: Alle Längen bleiben, die Texte folgen.
#[test]
fn changing_the_unit_keeps_the_lengths() {
    for (typed, formula) in [("5", None), ("2 mm + 3 mm", Some("2 mm + 3 mm"))] {
        let (w, _) = sketch_ws();
        let mut rig = Rig::new(w);
        rig.press(Key::E);
        rig.form().set_start(StartKind::Offset);
        rig.form().set_direction(DirectionKind::TwoSides);
        rig.form().set_thin(true);
        for (key, text) in [
            (FieldKey::Hoehe, typed),
            (FieldKey::Abstand2, "7"),
            (FieldKey::StartVersatz, "3"),
            (FieldKey::Wandstaerke, "0.5"),
            (FieldKey::Verjuengung, "2"),
        ] {
            assert!(rig.form().set_text(key, text));
        }
        rig.settle();
        planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
            rig.settle();
            assert_eq!(rig.form().text(FieldKey::Verjuengung), Some("2"), "Winkel");
            let spec = rig.with_spec();
            assert!((spec.height - 5.0).abs() < 1e-9, "{}", spec.height);
            let o = &spec.options;
            let ExtrudeStart::Offset(start) = o.start else {
                panic!("{:?}", o.start)
            };
            assert!((start - 3.0).abs() < 1e-9, "{start}");
            let ExtrudeDirection2::TwoSides(side) = &o.direction else {
                panic!("{:?}", o.direction)
            };
            assert!((side.distance - 7.0).abs() < 1e-9, "{}", side.distance);
            let wall = o.thin.as_ref().unwrap().thickness;
            assert!((wall - 0.5).abs() < 1e-9, "{wall}");
            let f = spec.formulas.get(&FieldKey::Hoehe).map(String::as_str);
            assert_eq!(f, formula);
        });
        // Zurück in Millimeter steht wieder die getippte Eingabe da.
        rig.settle();
        assert_eq!(rig.form().text(FieldKey::Hoehe), Some(typed));
    }
}
