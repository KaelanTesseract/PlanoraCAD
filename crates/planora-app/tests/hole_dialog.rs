//! Fenster „Bohrung“ (TP 11, Task 11, Spec §3 und §6): Startwerte und zuletzt benutzte Werte,
//! Felder je Bohrungs- und Gewindetyp, Durchgangslöcher, Fehler am Feld, Bearbeiten aus der
//! Zeitleiste und Esc ohne Spuren. Mit der ganzen App und echten Tasten.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::create_dialog::CreateDialog;
use planora_app::detach::DIALOG_KEYS;
use planora_app::hole_dialog::{
    HoleExtentKind, HoleForm, HolePlacementKind, HoleShapeKind, HoleTapKind,
};
use planora_app::hole_state::HoleSpec;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{TaperDims, ThreadDims, ThreadStandard};
use planora_feature::*;
use planora_i18n::{DisplayUnit, english, tr, with_lang, with_unit};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_sketch::model::Sketch;
use std::time::Duration;

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const TITLE: &str = "Bohrung";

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

fn has(seen: &[Seen], text: &str) -> bool {
    seen.iter().any(|s| s.text == text)
}

fn all(seen: &[Seen]) -> String {
    let texts: Vec<&str> = seen.iter().map(|s| s.text.as_str()).collect();
    texts.join(" | ")
}

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
    /// Wann egui nach dem letzten Bild das nächste will.
    delay: Duration,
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
            delay: Duration::MAX,
        };
        rig.settle();
        rig
    }

    /// Arbeitsbereich mit einem Quader; das Fenster ist offen und die Bohrung liegt mitten auf
    /// der Oberseite.
    fn placed() -> Rig {
        let (w, q) = box_ws();
        let mut rig = Rig::new(w);
        rig.open();
        let at = placement(rig.st(), q);
        rig.form().set_placement(at);
        rig.settle();
        rig
    }

    fn open(&mut self) {
        self.st().request_hole_dialog();
        self.settle();
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        // Zeit genug, dass Hinweise beim Überfahren erscheinen.
        self.time += 0.2;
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
        self.delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        out.drop_without_applying_deltas();
        seen
    }

    fn busy(&mut self) -> bool {
        self.st().extrude_preview.as_ref().is_some_and(|p| p.busy())
    }

    /// Bilder ohne Eingaben, bis egui keines mehr verlangt.
    fn assert_quiet(&mut self) {
        for _ in 0..20 {
            self.frame(vec![]);
            if self.delay == Duration::MAX {
                return;
            }
        }
        panic!("zeichnet ohne Änderung weiter: {:?}", self.delay);
    }

    /// Zeichnet, bis auch die Vorschau fertig gerechnet hat (ihre Meldung steht dann im Fenster).
    fn settle(&mut self) -> Vec<Seen> {
        for _ in 0..2 {
            self.frame(vec![]);
            let st = self.st();
            if let Some(mut pv) = st.extrude_preview.take() {
                pv.settle(st);
                st.extrude_preview = Some(pv);
            }
        }
        self.frame(vec![]);
        self.frame(vec![])
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k)]);
        self.settle();
    }

    fn click(&mut self, p: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![]);
    }

    /// Der oberste Text `text` unterhalb des Fenstertitels.
    fn rect_of(&mut self, text: &str) -> Rect {
        let seen = self.settle();
        let top = seen
            .iter()
            .rfind(|s| s.text == TITLE || s.text.ends_with("bearbeiten"))
            .map_or(0.0, |t| t.rect.top());
        seen.iter()
            .rfind(|s| s.text == text && s.rect.top() >= top)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", all(&seen)))
            .rect
    }

    fn click_text(&mut self, text: &str) {
        let at = self.rect_of(text).center();
        self.click(at);
    }

    /// Wählt in der Liste, die gerade `current` zeigt, den Eintrag `choice`.
    fn choose(&mut self, current: &str, choice: &str) {
        self.click_text(current);
        self.click_text(choice);
        self.settle();
    }

    /// Alles, was beim Überfahren von `text` zu lesen ist.
    fn hover(&mut self, text: &str) -> Vec<Seen> {
        let at = self.rect_of(text).center();
        self.frame(vec![Event::PointerMoved(at)]);
        for _ in 0..8 {
            self.frame(vec![]);
        }
        self.frame(vec![])
    }

    fn form(&mut self) -> &mut HoleForm {
        match self.tab().dialog.as_mut() {
            Some(CreateDialog::Hole(f)) => f,
            d => panic!("kein Fenster „Bohrung“: {d:?}"),
        }
    }

    /// Fenster samt Zustand der App (für Aufrufe, die beides brauchen).
    fn with<R>(&mut self, f: impl FnOnce(&mut HoleForm, &AppState) -> R) -> R {
        let tab = self.tab();
        let form = match (tab.dialog.as_mut(), tab.feature_dialog.as_mut()) {
            (Some(CreateDialog::Hole(form)), _) => form,
            (None, Some(d)) => d.hole_form_mut().expect("Fenster „Bohrung“ (Bearbeiten)"),
            (d, _) => panic!("kein Fenster „Bohrung“: {d:?}"),
        };
        f(form, &tab.state)
    }

    fn feature(&mut self) -> HoleFeature {
        self.with(|f, s| f.spec(s)).expect("vollständig").feature
    }

    fn text(&mut self, k: FieldKey) -> String {
        self.with(|f, _| f.text(k).map(str::to_string))
            .expect("Feld")
    }

    fn set(&mut self, k: FieldKey, text: &str) {
        assert!(self.with(|f, _| f.set_text(k, text)), "{k:?}");
        self.settle();
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    fn last(&mut self) -> (FeatureId, HoleFeature, Formulas) {
        let f = self.st().document.features().last().unwrap().clone();
        let FeatureKind::Hole(h) = &f.kind else {
            panic!("keine Bohrung: {:?}", f.kind)
        };
        (f.id, (**h).clone(), f.formulas().clone())
    }
}

/// Quader 60×60×`height` ab der Höhe `z`.
fn quader(s: &mut AppState, name: &str, z: f64, height: f64) -> FeatureId {
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, height),
        origin: DVec3::new(0.0, 0.0, z),
    };
    let id = s.document.add_feature(name, kind).unwrap();
    s.refresh();
    id
}

fn box_ws() -> (Workspace, FeatureId) {
    let root = common::temp_root("planora-hole-dialog");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let q = quader(&mut w.active_tab_mut().state, "Quader", 0.0, 40.0);
    w.observe_history(false);
    (w, q)
}

fn erster(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn placement(s: &AppState, q: FeatureId) -> HolePlacement {
    let solid = s.document.body(erster(q)).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    HolePlacement::AtPoint {
        plane: PlaneBase::Face(FaceRef::from_face(solid, top, &Tolerance::default()).unwrap()),
        point: HolePoint::Free(DVec2::ZERO),
        edges: Vec::new(),
    }
}

/// Zwei gerade Kanten der Oberseite, die nicht parallel sind.
fn top_edges(s: &AppState, q: FeatureId) -> [EdgeRef; 2] {
    let solid = s.document.body(erster(q)).unwrap();
    let find = |axis: DVec3| {
        let (id, _) = solid
            .edges
            .iter()
            .find(|(_, e)| {
                let (a, b) = (e.curve.point(e.t0), e.curve.point(e.t1));
                a.z > 39.0 && b.z > 39.0 && (b - a).normalize().dot(axis).abs() > 0.999
            })
            .unwrap();
        EdgeRef::from_edge(solid, id, &Tolerance::default()).unwrap()
    };
    [find(DVec3::X), find(DVec3::Y)]
}

fn edge(e: &EdgeRef, distance: f64) -> HoleEdge {
    HoleEdge {
        edge: e.clone(),
        distance,
        opposite: false,
    }
}

fn simple(at: HolePlacement) -> HoleFeature {
    HoleFeature {
        placement: at,
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(20.0),
        flip: false,
        participants: Participants::Auto,
    }
}

// ---- Anlegen --------------------------------------------------------------------------------

#[test]
fn opens_with_the_start_values_and_esc_leaves_nothing() {
    let (w, _) = box_ws();
    let mut rig = Rig::new(w);
    let (steps, n) = (rig.steps(), rig.st().document.features().len());
    rig.open();
    let seen = rig.settle();
    for text in [
        TITLE,
        "Platzierung",
        "An Punkt (einzelne Bohrung)",
        "Grenzen",
        "Abstand",
        "Richtung umkehren",
        "Bohrungstyp",
        "Gewindetyp",
        "Einfach",
        "Bohrungspunkt",
        "Winkel",
        "Winkel der Spitze",
        "Tiefe",
        "Durchmesser",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", all(&seen));
    }
    assert_eq!(rig.text(FieldKey::Durchmesser), "10");
    assert_eq!(rig.text(FieldKey::Tiefe), "20");
    assert_eq!(rig.text(FieldKey::SpitzenWinkel), "118");
    // Ohne Fläche und Punkt fehlt noch etwas: Eingabe legt nichts an.
    assert_eq!(rig.form().placement_kind(), HolePlacementKind::AtPoint);
    assert!(rig.with(|f, s| f.spec(s)).is_err());
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.st().document.features().len(), n);
    assert_eq!(rig.steps(), steps);
}

#[test]
fn enter_creates_one_step_and_the_next_window_starts_with_the_last_values() {
    let mut rig = Rig::placed();
    let steps = rig.steps();
    let want = rig.feature();
    assert_eq!(want, simple(want.placement.clone()));
    rig.set(FieldKey::Durchmesser, "12");
    rig.set(FieldKey::Tiefe, "10+15");
    rig.with(|f, _| f.set_flat(true));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.steps(), steps + 1);
    let (_, h, formulas) = rig.last();
    assert_eq!((h.diameter, h.tip_angle), (12.0, None));
    assert_eq!(h.extent, HoleExtent::Distance(25.0));
    assert_eq!(formulas[&FieldKey::Tiefe], "10+15");
    // Der zuletzt benutzte Wert zählt, nicht seine Formel; die Lage beginnt leer.
    rig.open();
    assert_eq!(rig.text(FieldKey::Durchmesser), "12");
    assert_eq!(rig.text(FieldKey::Tiefe), "25");
    assert_eq!(rig.text(FieldKey::SpitzenWinkel), "118");
    assert!(rig.with(|f, _| f.is_flat()));
    assert!(rig.with(|f, s| f.spec(s)).is_err());
}

#[test]
fn tapped_shows_the_thread_fields_and_the_core_size() {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapped));
    let seen = rig.settle();
    for text in [
        "Norm",
        "ISO metrisch (ISO 261, ISO 965)",
        "Größe",
        "M10",
        "Bezeichnung",
        "M10x1.5",
        "Klasse",
        "6H",
        "Richtung",
        "Rechts",
        "Volle Länge",
        "Gewindelänge",
        "Gewindeversatz",
        "Modelliert",
        "Kerndurchmesser",
        "8,53 mm",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", all(&seen));
    }
    assert!(!has(&seen, "Durchmesser"), "{}", all(&seen));
    let h = rig.feature();
    let HoleTap::Tapped { thread, range } = &h.tap else {
        panic!("{:?}", h.tap)
    };
    assert!(thread.right_handed);
    assert_eq!(
        *range,
        Some(ThreadRange {
            length: 10.0,
            offset: 0.0
        })
    );
    // „Modelliert“ ist grau und nennt den Grund.
    let reason = tr!("hole-modeled-later");
    let seen = rig.hover("Modelliert");
    assert!(has(&seen, &reason), "{}", all(&seen));
    rig.click_text("Modelliert");
    assert_eq!(rig.feature(), h);
    // Volle Länge blendet Länge und Versatz aus.
    rig.click_text("Volle Länge");
    let seen = rig.settle();
    assert!(!has(&seen, "Gewindelänge") && !has(&seen, "Gewindeversatz"));
    assert!(matches!(
        rig.feature().tap,
        HoleTap::Tapped { range: None, .. }
    ));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
}

#[test]
fn thread_choices_follow_each_other() {
    let mut rig = Rig::placed();
    let thread = |rig: &mut Rig| match rig.feature().tap {
        HoleTap::Tapped { thread, .. } => (thread.designation, thread.class),
        t => panic!("{t:?}"),
    };
    let want = |a: &str, b: &str| (a.to_string(), b.to_string());
    rig.set(FieldKey::Durchmesser, "8.5");
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapped));
    assert_eq!(thread(&mut rig), want("M8x1.25", "6H"));
    rig.with(|f, _| f.set_thread_size("M10"));
    rig.with(|f, _| f.set_thread_designation("M10x1"));
    assert_eq!(thread(&mut rig), want("M10x1", "6H"));
    // Andere Norm: die nächste Größe zum Nenndurchmesser, Klasse 2B.
    rig.with(|f, _| f.set_thread_standard(ThreadStandard::Unified));
    assert_eq!(thread(&mut rig).1, "2B");
    rig.with(|f, _| f.set_thread_size("1/4"));
    rig.with(|f, _| f.set_thread_class("1B"));
    assert_eq!(thread(&mut rig), want("1/4-20 UNC", "1B"));
    // UNEF kennt 1B nicht: zurück zur üblichen Klasse.
    let unef = planora_app::hole_state::thread_designations(ThreadStandard::Unified, "1/4");
    rig.with(|f, _| f.set_thread_designation(unef.last().unwrap()));
    assert_eq!(thread(&mut rig).1, "2B");
    // G hat innen keine Klasse zur Wahl.
    rig.with(|f, _| f.set_thread_standard(ThreadStandard::PipeParallel));
    assert_eq!(thread(&mut rig).1, "");
    let seen = rig.settle();
    assert!(!has(&seen, "Klasse"), "{}", all(&seen));
    // Links- statt Rechtsgewinde über die Liste.
    rig.choose("Rechts", "Links");
    assert!(matches!(
        rig.feature().tap,
        HoleTap::Tapped { thread, .. } if !thread.right_handed
    ));
}

#[test]
fn taper_is_only_for_simple_and_countersink() {
    let mut rig = Rig::placed();
    let tap = |rig: &mut Rig| rig.with(|f, _| f.tap());
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapered));
    assert_eq!(tap(&mut rig), HoleTapKind::Simple);
    for shape in [HoleShapeKind::Simple, HoleShapeKind::Countersink] {
        rig.with(|f, s| f.set_tap(s, HoleTapKind::Simple));
        rig.with(|f, s| f.set_shape(s, shape));
        rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapered));
        assert_eq!(tap(&mut rig), HoleTapKind::Tapered, "{shape:?}");
        // Umgekehrt lässt das kegelige Gewinde keine zylindrische Senkung zu.
        rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
        assert_eq!(rig.with(|f, _| f.shape()), shape);
    }
    let seen = rig.settle();
    assert!(has(&seen, "Kernlochdurchmesser"), "{}", all(&seen));
    assert!(!has(&seen, "Modelliert") && !has(&seen, "Durchmesser"));
    assert!(matches!(rig.feature().tap, HoleTap::Tapered { .. }));
}

#[test]
fn clearance_fills_the_sizes_and_they_stay_editable() {
    let mut rig = Rig::placed();
    rig.choose("Einfach", "Durchgang");
    assert_eq!(rig.with(|f, _| f.tap()), HoleTapKind::Clearance);
    let m10 = HoleTap::Clearance {
        standard: ClearanceStandard::Iso,
        fastener: Fastener::SocketHead,
        size: "M10".into(),
        fit: Fit::Normal,
    };
    assert_eq!(rig.feature().tap, m10);
    assert_eq!(rig.text(FieldKey::Durchmesser), "11");
    rig.set(FieldKey::Durchmesser, "11.5");
    let h = rig.feature();
    assert_eq!((h.diameter, h.tap), (11.5, m10));
    // Die zylindrische Senkung zur Schraube steht bereit; die Bohrung selbst bleibt einfach.
    assert_eq!(h.shape, HoleShape::Simple);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    let sunk = rig.feature().shape;
    assert_eq!(
        sunk,
        HoleShape::Counterbore {
            diameter: 18.0,
            depth: 10.6,
        }
    );
    // Sechskantschrauben haben keine belegte Senkung: Die Maße bleiben.
    rig.with(|f, s| {
        f.set_clearance(
            s,
            ClearanceStandard::Iso,
            Fastener::HexHead,
            "M12",
            Fit::Loose,
        );
    });
    let h = rig.feature();
    assert_eq!(h.shape, sunk);
    assert_eq!(h.diameter, 14.5);
}

#[test]
fn an_error_names_its_field_and_blocks_ok() {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.set(FieldKey::SenkDurchmesser, "18");
    rig.set(FieldKey::SenkTiefe, "30");
    let want = format!("Tiefe: {}", tr!("hole-error-counterbore-depth"));
    let seen = rig.settle();
    assert!(has(&seen, &want), "{}", all(&seen));
    let n = rig.st().document.features().len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    // Auch der direkte Weg legt nichts an.
    let mut form = rig.form().clone();
    assert!(!form.run(rig.st()));
    assert_eq!(rig.st().message.clone(), Some(want.clone()));
    assert_eq!(rig.st().document.features().len(), n);
    // Die Statuszeile behält die Meldung; hier zählt das Fenster.
    rig.st().message = None;
    rig.set(FieldKey::SenkTiefe, "6");
    assert!(!has(&rig.settle(), &want));
    // Gewinde länger als die Bohrung: erst das Rechnen am Körper weiß es.
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapped));
    rig.set(FieldKey::GewindeLaenge, "30");
    let want = format!("Gewindelänge: {}", tr!("hole-error-thread-length"));
    let seen = rig.settle();
    assert!(has(&seen, &want), "{}", all(&seen));
    // Ein unlesbarer Text ebenso.
    rig.set(FieldKey::GewindeLaenge, "x+");
    let seen = rig.settle();
    assert!(
        seen.iter().any(|s| s.text.starts_with("Gewindelänge: ")),
        "{}",
        all(&seen)
    );
}

#[test]
fn all_greys_the_tip_and_hidden_fields_keep_no_formula() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Tiefe, "10+15");
    rig.set(FieldKey::SpitzenWinkel, "300");
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    let spec: HoleSpec = rig.with(|f, s| f.spec(s)).unwrap();
    assert_eq!(spec.feature.extent, HoleExtent::All);
    // Der Winkel wirkt hier nicht; ein ungültiger Text darf darum nichts sperren.
    assert_eq!(spec.feature.tip_angle, Some(118.0));
    assert!(spec.formulas.is_empty(), "{:?}", spec.formulas);
    let seen = rig.hover("Winkel der Spitze");
    assert!(has(&seen, &tr!("hole-tip-no-effect")), "{}", all(&seen));
    assert_eq!(rig.with(|f, s| f.error(s)), None);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
}

#[test]
fn to_needs_a_target() {
    let mut rig = Rig::placed();
    rig.choose("Abstand", "Bis");
    assert!(rig.with(|f, s| f.spec(s)).is_err());
    let target = HoleTarget::Base(PlaneBase::Standard(StandardPlane::XY));
    rig.with(|f, _| f.set_target(target.clone()));
    assert_eq!(
        rig.feature().extent,
        HoleExtent::To {
            target,
            offset: 0.0
        }
    );
    let seen = rig.settle();
    assert!(has(&seen, "Versatz") && !has(&seen, "Tiefe"));
}

/// Eine ausgeblendete Körperhälfte wird nicht mitgebohrt; sonst bleibt die Wahl automatisch.
#[test]
fn hidden_bodies_make_the_choice_fixed() {
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    let unten = quader(s, "Unten", -20.0, 20.0);
    let mut rig = Rig::new(w);
    rig.open();
    let at = placement(rig.st(), q);
    rig.form().set_placement(at);
    rig.set(FieldKey::Tiefe, "50");
    let same = |rig: &mut Rig| {
        let h = rig.feature();
        assert_eq!(
            h.participants,
            default_participants(&rig.st().document, &h, None)
        );
        h.participants
    };
    assert_eq!(same(&mut rig), Participants::Auto);
    let seen = rig.settle();
    assert!(has(&seen, "Objekte zum Ausschneiden"), "{}", all(&seen));
    // Haken weg: feste Liste; wieder dran: wie zuvor.
    rig.with(|f, _| f.set_body_checked(erster(unten), false));
    assert_eq!(
        rig.feature().participants,
        Participants::Fixed(vec![erster(q)])
    );
    rig.with(|f, _| f.set_body_checked(erster(unten), true));
    assert_eq!(rig.feature().participants, Participants::Auto);
    // Neu geöffnet mit ausgeblendetem unteren Quader.
    rig.press(Key::Escape);
    let j = |s: &AppState| {
        s.bodies
            .iter()
            .position(|b| b.source.feature == unten)
            .unwrap()
    };
    let j = j(rig.st());
    rig.st().set_body_hidden(j, true);
    rig.open();
    let at = placement(rig.st(), q);
    rig.form().set_placement(at);
    rig.set(FieldKey::Tiefe, "50");
    assert_eq!(same(&mut rig), Participants::Fixed(vec![erster(q)]));
}

// ---- Bezugskanten ---------------------------------------------------------------------------

#[test]
fn edge_formulas_follow_their_edge() {
    let mut rig = Rig::placed();
    let q = rig.st().document.features()[0].id;
    let [x, y] = top_edges(rig.st(), q);
    rig.with(|f, s| f.add_edge(s, edge(&x, 20.0)));
    rig.with(|f, s| f.add_edge(s, edge(&y, 20.0)));
    rig.set(FieldKey::Abstand1, "10+5");
    rig.set(FieldKey::Abstand2, "10+15");
    let edges = |rig: &mut Rig| {
        let s = rig.with(|f, s| f.spec(s)).unwrap();
        let HolePlacement::AtPoint { edges, .. } = s.feature.placement else {
            panic!()
        };
        (edges, s.formulas)
    };
    let (list, formulas) = edges(&mut rig);
    assert_eq!(list, [edge(&x, 15.0), edge(&y, 25.0)]);
    assert_eq!(formulas.len(), 2);
    // Eine dritte Kante ersetzt die zweite samt ihrer Formel.
    rig.with(|f, s| f.add_edge(s, edge(&y, 22.0)));
    let (list, formulas) = edges(&mut rig);
    assert_eq!(list, [edge(&x, 15.0), edge(&y, 22.0)]);
    assert_eq!(
        formulas,
        Formulas::from([(FieldKey::Abstand1, "10+5".into())])
    );
    // Die erste geht: Die zweite rückt mit ihrer Formel auf.
    rig.set(FieldKey::Abstand2, "10+15");
    rig.with(|f, _| f.remove_edge(0));
    let (list, formulas) = edges(&mut rig);
    assert_eq!(list, [edge(&y, 25.0)]);
    assert_eq!(
        formulas,
        Formulas::from([(FieldKey::Abstand1, "10+15".into())])
    );
    let seen = rig.settle();
    assert!(has(&seen, "Abstand 1") && !has(&seen, "Abstand 2"));
}

// ---- Bearbeiten -----------------------------------------------------------------------------

/// Legt `h` an und öffnet sein Fenster wie der Doppelklick in der Zeitleiste.
fn edited(change: impl FnOnce(&mut HoleFeature), formulas: Formulas) -> (Rig, FeatureId) {
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    let mut feature = simple(placement(s, q));
    change(&mut feature);
    let id = s.create_hole(HoleSpec { feature, formulas }).unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.st().edit_request = Some(id);
    rig.settle();
    assert!(rig.tab().feature_dialog.is_some());
    (rig, id)
}

#[test]
fn timeline_opens_the_stored_values_and_keeps_formulas() {
    let formulas = Formulas::from([
        (FieldKey::Durchmesser, "4+4".to_string()),
        (FieldKey::Tiefe, "30/2".to_string()),
    ]);
    let (mut rig, id) = edited(|_| {}, formulas);
    let steps = rig.steps();
    let seen = rig.settle();
    for text in ["4+4", "30/2", "Übernehmen", "Automatisch auswählen"] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", all(&seen));
    }
    // Unverändert übernehmen ergibt keinen Schritt.
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.steps(), steps);
    // Ändern: ein Schritt, die unberührte Formel bleibt.
    rig.st().edit_request = Some(id);
    rig.settle();
    rig.set(FieldKey::Tiefe, "22");
    rig.press(Key::Enter);
    let (_, h, formulas) = rig.last();
    assert_eq!((h.diameter, h.extent), (8.0, HoleExtent::Distance(22.0)));
    assert_eq!(
        formulas,
        Formulas::from([(FieldKey::Durchmesser, "4+4".into())])
    );
    assert_eq!(rig.steps(), steps + 1);
    // Esc verwirft.
    rig.st().edit_request = Some(id);
    rig.settle();
    rig.set(FieldKey::Tiefe, "5");
    rig.press(Key::Escape);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.last().1.extent, HoleExtent::Distance(22.0));
    assert_eq!(rig.steps(), steps + 1);
}

/// Was die Bibliothek nicht kennt, steht im Fenster und bleibt mit seinen Maßen erhalten.
#[test]
fn unknown_threads_stay_as_stored() {
    let dims = ThreadDims {
        major: 9.8,
        pitch_diameter: 9.0,
        minor: 8.4,
        pitch: 1.4,
    };
    let thread = |standard, designation: &str, class: &str| HoleTap::Tapped {
        thread: ThreadSpec {
            standard,
            designation: designation.into(),
            class: class.into(),
            right_handed: true,
            dims,
        },
        range: None,
    };
    let taper = HoleTap::Tapered {
        standard: ThreadStandard::IsoMetric,
        designation: "Kegel 7".into(),
        dims: TaperDims {
            drill: 9.0,
            useful_length: 6.0,
            pitch: 1.0,
            half_angle: 1.79,
        },
    };
    let unknown = HoleTap::Clearance {
        standard: ClearanceStandard::Iso,
        fastener: Fastener::SocketHead,
        size: "M11".into(),
        fit: Fit::Normal,
    };
    for (tap, shown) in [
        (thread(ThreadStandard::IsoMetric, "M10 Werk", "9Z"), "9Z"),
        (thread(ThreadStandard::Npt, "1/8-27 NPT", "k"), "1/8-27 NPT"),
        (taper, "Kegel 7"),
        (unknown, "M11"),
    ] {
        let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
        let seen = rig.settle();
        assert!(has(&seen, shown), "„{shown}“ fehlt: {}", all(&seen));
        rig.set(FieldKey::Tiefe, "24");
        rig.press(Key::Enter);
        assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
        let (_, h, _) = rig.last();
        assert_eq!(h.tap, tap);
        assert_eq!(h.extent, HoleExtent::Distance(24.0));
    }
}

/// Öffnen ohne Änderung gibt genau das gespeicherte Feature zurück.
#[test]
fn unchanged_window_returns_the_stored_feature() {
    let shapes = [
        HoleShape::Simple,
        HoleShape::Counterbore {
            diameter: 17.123456789,
            depth: 5.0,
        },
        HoleShape::Countersink {
            diameter: 20.0,
            angle: 82.0,
        },
    ];
    let taps = [
        HoleTap::None,
        HoleTap::Tapped {
            thread: ThreadSpec::from_library(ThreadStandard::Unified, "1/4-20 UNC", "3B", false)
                .unwrap(),
            range: Some(ThreadRange {
                length: 11.0,
                offset: 1.0,
            }),
        },
    ];
    let extents = [
        HoleExtent::Distance(21.0),
        HoleExtent::All,
        HoleExtent::To {
            target: HoleTarget::Base(PlaneBase::Standard(StandardPlane::XY)),
            offset: 5.0,
        },
    ];
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    for shape in shapes {
        for tap in &taps {
            for extent in &extents {
                let feature = HoleFeature {
                    shape,
                    tap: tap.clone(),
                    extent: extent.clone(),
                    tip_angle: (shape != HoleShape::Simple).then_some(135.0),
                    participants: Participants::Fixed(vec![erster(q)]),
                    ..simple(placement(s, q))
                };
                let spec = HoleSpec {
                    feature,
                    formulas: Formulas::new(),
                };
                let id = s.create_hole(spec.clone()).unwrap();
                let form = HoleForm::edit(s, id).unwrap();
                assert_eq!(form.spec(s), Ok(spec));
                s.delete_feature(id).unwrap();
            }
        }
    }
}

// ---- Fenster --------------------------------------------------------------------------------

#[test]
fn window_has_its_dock_key_and_english_names() {
    assert!(DIALOG_KEYS.contains(&"hole"));
    let mut rig = Rig::placed();
    assert_eq!(rig.form().dock_key(), "hole");
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapped));
    let seen = with_lang(&english(), || rig.settle());
    for text in [
        "Hole",
        "Placement",
        "At Point (Single Hole)",
        "Extents",
        "Distance",
        "Flip Direction",
        "Hole Type",
        "Hole Tap Type",
        "Tapped",
        "Drill Point",
        "Tip Angle",
        "Size",
        "Designation",
        "Class",
        "Full Length",
        "Modeled",
    ] {
        assert!(has(&seen, text), "“{text}” missing: {}", all(&seen));
    }
}

/// Wechselt die Anzeigeeinheit bei offenem Fenster, bleiben die Maße gleich.
#[test]
fn a_new_display_unit_keeps_the_sizes() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Tiefe, "25.4");
    with_unit(DisplayUnit::Zoll, || {
        rig.settle();
        assert_eq!(rig.text(FieldKey::Tiefe), "1");
        assert_eq!(rig.feature().extent, HoleExtent::Distance(25.4));
    });
}

/// Nur ein Fenster „Bohrung“ zur Zeit: Das neue schließt das Bearbeiten ohne Spuren.
#[test]
fn a_new_hole_closes_the_edit_window() {
    let (mut rig, _) = edited(|_| {}, Formulas::new());
    assert!(rig.tab().feature_dialog.is_some());
    let steps = rig.steps();
    rig.open();
    assert!(rig.tab().feature_dialog.is_none());
    assert!(matches!(rig.tab().dialog, Some(CreateDialog::Hole(_))));
    assert_eq!(rig.steps(), steps);
}

/// Die Eigenschaften nennen Art, Gewinde, Kernmaß und die Maße, die die Bohrung hat.
#[test]
fn properties_list_the_hole() {
    let (mut rig, id) = edited(
        |h| {
            h.tap = HoleTap::Tapped {
                thread: ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", true)
                    .unwrap(),
                range: None,
            }
        },
        Formulas::new(),
    );
    let state = rig.st();
    let kind = state.document.feature(id).unwrap().kind.clone();
    let rows = planora_app::properties::parameter_rows(state, &kind);
    let value = |label: &str| {
        let row = rows.iter().find(|(l, _)| l == label);
        row.map(|(_, v)| v.as_str())
    };
    assert_eq!(value("Bohrungstyp"), Some("Einfach"), "{rows:?}");
    assert_eq!(value("Gewinde"), Some("M10x1.5 6H"), "{rows:?}");
    assert_eq!(value("Kerndurchmesser"), Some("8,53 mm"), "{rows:?}");
    assert_eq!(value("Durchmesser"), None, "{rows:?}");
    assert!(value("Tiefe").is_some(), "{rows:?}");
}

// ---- Korrekturrunde 1: Wechsel von Gewindetyp und Norm ------------------------------------------

fn iso(size: &str) -> impl FnOnce(&mut HoleForm, &AppState) + '_ {
    move |f, s| {
        f.set_clearance(
            s,
            ClearanceStandard::Iso,
            Fastener::SocketHead,
            size,
            Fit::Normal,
        )
    }
}

fn to(rig: &mut Rig, k: HoleTapKind) {
    rig.with(|f, s| f.set_tap(s, k));
    rig.settle();
}

/// Bezeichnung des Gewindes bzw. Größe der Schraube.
fn choice(rig: &mut Rig) -> String {
    match rig.feature().tap {
        HoleTap::None => String::new(),
        HoleTap::Clearance { size, .. } => size,
        HoleTap::Tapped { thread, .. } => thread.designation,
        HoleTap::Tapered { designation, .. } => designation,
    }
}

const ISO_SCREWS: &str = "Metrisch (ISO 273)";
const INCH_SCREWS: &str = "Zoll (ASME B18.2.8)";

/// Der Vorschlag geht vom Nennmaß der Schraube aus, nicht vom größeren Durchgangsloch.
#[test]
fn clearance_hands_on_the_nominal_size_of_the_screw() {
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(iso("M10"));
    to(&mut rig, HoleTapKind::Tapped);
    assert_eq!(choice(&mut rig), "M10x1.5");

    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(iso("M12"));
    for _ in 0..3 {
        to(&mut rig, HoleTapKind::Simple);
        to(&mut rig, HoleTapKind::Clearance);
        assert_eq!(choice(&mut rig), "M12");
    }
    for _ in 0..3 {
        rig.choose(ISO_SCREWS, INCH_SCREWS);
        assert_eq!(choice(&mut rig), "1/2");
        rig.choose(INCH_SCREWS, ISO_SCREWS);
        assert_eq!(choice(&mut rig), "M12");
    }
}

/// Kennt die Bibliothek die Schraube nicht, gilt ersatzweise der Durchmesser.
#[test]
fn unknown_screws_hand_on_the_diameter() {
    let (mut rig, _) = edited(
        |h| {
            h.diameter = 8.2;
            h.tap = HoleTap::Clearance {
                standard: ClearanceStandard::Iso,
                fastener: Fastener::SocketHead,
                size: "M8 Werk".into(),
                fit: Fit::Normal,
            }
        },
        Formulas::new(),
    );
    to(&mut rig, HoleTapKind::Tapped);
    assert_eq!(choice(&mut rig), "M8x1.25");
    // Zurück steht wieder die gespeicherte Schraube mit ihrem Durchmesser da.
    to(&mut rig, HoleTapKind::Clearance);
    assert_eq!(choice(&mut rig), "M8 Werk");
    assert_eq!(rig.feature().diameter, 8.2);
    // Auch nach einem Wechsel der Norm und über die Liste.
    rig.choose(ISO_SCREWS, INCH_SCREWS);
    rig.choose(INCH_SCREWS, ISO_SCREWS);
    assert_eq!(choice(&mut rig), "M8 Werk");
    assert_eq!(rig.feature().diameter, 8.2);
    rig.with(iso("M8"));
    assert_eq!(rig.feature().diameter, 9.0);
    rig.choose("M8", "M8 Werk");
    assert_eq!(choice(&mut rig), "M8 Werk");
    assert_eq!(rig.feature().diameter, 8.2);
}

fn tapped(standard: ThreadStandard, designation: &str, class: &str) -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(standard, designation, class, true).unwrap(),
        range: None,
    }
}

/// Ein Gewinde, das nur in der Datei steht.
fn own_thread() -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec {
            standard: ThreadStandard::IsoMetric,
            designation: "M10 Werk".into(),
            class: "9Z".into(),
            right_handed: true,
            dims: ThreadDims {
                major: 9.8,
                pitch_diameter: 9.0,
                minor: 8.4,
                pitch: 1.4,
            },
        },
        range: None,
    }
}

/// Hin und zurück ändert die Wahl nicht, auch nicht über mehrere Gewindetypen.
#[test]
fn a_thread_survives_other_tap_types() {
    use HoleTapKind::*;
    for tap in [
        tapped(ThreadStandard::IsoMetric, "M10x1", "6H"),
        tapped(ThreadStandard::Unified, "1/2-20 UNF", "1B"),
        own_thread(),
    ] {
        let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
        for way in [&[Simple][..], &[Clearance], &[Tapered, Simple, Clearance]] {
            for k in way {
                to(&mut rig, *k);
            }
            to(&mut rig, Tapped);
            assert_eq!(rig.feature().tap, tap, "{way:?}");
        }
    }
    // Im Fenster gewählt statt gespeichert.
    let mut rig = Rig::placed();
    to(&mut rig, Tapped);
    rig.with(|f, _| f.set_thread_designation("M10x1"));
    to(&mut rig, Simple);
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M10x1");
    // Kegelig ebenso.
    to(&mut rig, Tapered);
    rig.with(|f, _| f.set_taper_size("1/2"));
    let picked = choice(&mut rig);
    assert!(picked.starts_with("1/2"), "{picked}");
    to(&mut rig, Simple);
    to(&mut rig, Tapered);
    assert_eq!(choice(&mut rig), picked);
}

/// Ein seitdem geänderter Ausgangsdurchmesser schlägt neu vor.
#[test]
fn a_changed_diameter_proposes_again() {
    use HoleTapKind::*;
    let (mut rig, _) = edited(
        |h| h.tap = tapped(ThreadStandard::IsoMetric, "M10x1", "6H"),
        Formulas::new(),
    );
    to(&mut rig, Simple);
    rig.set(FieldKey::Durchmesser, "6");
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M6x1");
    // Die andere Schraube ändert den Ausgang von „Einfach“ nicht, wohl aber den vom Durchgang.
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M6");
    rig.with(iso("M16"));
    to(&mut rig, Simple);
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M6x1");
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M16");
    rig.with(iso("M20"));
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M20x2.5");
    // Auch über einen Typ dazwischen, der selbst neu vorschlägt.
    to(&mut rig, Simple);
    rig.set(FieldKey::Durchmesser, "8");
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M8");
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M8x1.25");
}

/// „Einfach“ und „Durchgang“ haben je ihren Durchmesser samt Formel; die Senkung bleibt.
#[test]
fn simple_and_clearance_keep_their_own_diameter() {
    use HoleTapKind::*;
    let formulas = Formulas::from([(FieldKey::Durchmesser, "4+6".to_string())]);
    let (mut rig, _) = edited(|_| {}, formulas);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    to(&mut rig, Clearance);
    assert_eq!(rig.text(FieldKey::Durchmesser), "11");
    rig.set(FieldKey::Durchmesser, "11+0.5");
    rig.set(FieldKey::SenkDurchmesser, "19");
    rig.set(FieldKey::SenkTiefe, "7+1");
    to(&mut rig, Simple);
    assert_eq!(rig.text(FieldKey::Durchmesser), "4+6");
    assert_eq!(rig.feature().diameter, 10.0);
    to(&mut rig, Clearance);
    let spec = rig.with(|f, s| f.spec(s)).unwrap();
    assert_eq!(spec.feature.diameter, 11.5);
    assert_eq!(
        spec.feature.shape,
        HoleShape::Counterbore {
            diameter: 19.0,
            depth: 8.0
        }
    );
    let keys: Vec<FieldKey> = spec.formulas.keys().copied().collect();
    assert_eq!(keys, [FieldKey::Durchmesser, FieldKey::SenkTiefe]);
    // Der Normwechsel hin und zurück verliert sie auch nicht.
    rig.choose(ISO_SCREWS, INCH_SCREWS);
    assert_ne!(rig.feature().diameter, 11.5);
    rig.choose(INCH_SCREWS, ISO_SCREWS);
    assert_eq!(rig.with(|f, s| f.spec(s)), Ok(spec));
}

/// Je Norm bleibt die letzte Wahl; die gespeicherte steht weiter in den Listen.
#[test]
fn each_thread_standard_keeps_its_choice() {
    use ThreadStandard::*;
    for tap in [tapped(IsoMetric, "M10x1", "6H"), own_thread()] {
        let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
        rig.with(|f, _| f.set_thread_standard(Unified));
        rig.with(|f, _| f.set_thread_designation("1/2-20 UNF"));
        rig.with(|f, _| f.set_thread_standard(IsoMetric));
        assert_eq!(rig.feature().tap, tap);
        rig.with(|f, _| f.set_thread_standard(Unified));
        assert_eq!(choice(&mut rig), "1/2-20 UNF");
    }
    // Eine unbekannte Bezeichnung lässt sich wieder wählen und behält ihre Maße.
    let (mut rig, _) = edited(|h| h.tap = own_thread(), Formulas::new());
    rig.with(|f, _| f.set_thread_size("M12"));
    assert_eq!(choice(&mut rig), "M12x1.75");
    rig.choose("M12", "M10 Werk");
    assert_eq!(rig.feature().tap, own_thread());

    let taper = HoleTap::tapered(Npt, "1/4 - 18 NPT").unwrap();
    let (mut rig, _) = edited(|h| h.tap = taper.clone(), Formulas::new());
    rig.with(|f, _| f.set_taper_standard(RcTaper));
    rig.with(|f, _| f.set_taper_size("1"));
    let rc = choice(&mut rig);
    rig.with(|f, _| f.set_taper_standard(Npt));
    assert_eq!(rig.feature().tap, taper);
    rig.with(|f, _| f.set_taper_standard(RcTaper));
    assert_eq!(choice(&mut rig), rc);
}

/// Eine gespeicherte Norm, die nicht zum Gewindetyp passt, bleibt wählbar.
#[test]
fn a_foreign_standard_stays_selectable() {
    let tap = HoleTap::Tapered {
        standard: ThreadStandard::IsoMetric,
        designation: "Kegel 7".into(),
        dims: TaperDims {
            drill: 9.0,
            useful_length: 6.0,
            pitch: 1.0,
            half_angle: 1.79,
        },
    };
    let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
    let (iso, npt) = (tr!("hole-thread-iso"), tr!("hole-thread-npt"));
    rig.choose(&iso, &npt);
    assert_ne!(rig.feature().tap, tap);
    rig.choose(&npt, &iso);
    assert_eq!(rig.feature().tap, tap);
    // Ein neuer Vorschlag nimmt eine Norm, die es zum Gewindetyp gibt.
    to(&mut rig, HoleTapKind::Simple);
    rig.set(FieldKey::Durchmesser, "20");
    to(&mut rig, HoleTapKind::Tapered);
    assert!(rig.with(|f, s| f.spec(s)).is_ok());
    assert_ne!(rig.feature().tap, tap);
}

/// Ein neues Fenster beginnt mit den letzten Werten, schlägt die übrigen Typen aber neu vor.
#[test]
fn a_new_window_proposes_the_other_types_again() {
    use HoleTapKind::*;
    let mut rig = Rig::placed();
    to(&mut rig, Tapped);
    rig.with(|f, _| f.set_thread_designation("M10x1"));
    to(&mut rig, Simple);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    rig.open();
    to(&mut rig, Tapped);
    rig.with(|f, _| assert_eq!(f.tap(), Tapped));
    rig.with(|f, s| {
        f.set_placement(HolePlacement::AtPoint {
            plane: PlaneBase::Standard(StandardPlane::XY),
            point: HolePoint::Free(DVec2::ZERO),
            edges: Vec::new(),
        });
        let HoleTap::Tapped { thread, .. } = f.spec(s).unwrap().feature.tap else {
            panic!()
        };
        assert_eq!(thread.designation, "M10x1.5");
    });
}

/// Unverändert übernehmen: kein Schritt und genau das gespeicherte Feature, auch bei eigenem
/// Durchmesser im Durchgang, Bezugskanten, „Aus Skizze“ und kegeligem Gewinde.
#[test]
fn unchanged_apply_keeps_every_kind_of_hole() {
    let clearance = HoleTap::Clearance {
        standard: ClearanceStandard::Iso,
        fastener: Fastener::HexHead,
        size: "M10".into(),
        fit: Fit::Loose,
    };
    for case in 0..4 {
        let (mut w, q) = box_ws();
        let s = &mut w.active_tab_mut().state;
        let mut feature = simple(placement(s, q));
        let mut formulas = Formulas::new();
        match case {
            0 => {
                feature.tap = clearance.clone();
                feature.diameter = 11.3;
                formulas.insert(FieldKey::Durchmesser, "11+0.3".into());
            }
            1 => {
                let [a, b] = top_edges(s, q);
                let HolePlacement::AtPoint { edges, .. } = &mut feature.placement else {
                    panic!()
                };
                *edges = vec![edge(&a, 12.25), edge(&b, 15.0)];
                formulas.insert(FieldKey::Abstand2, "3*5".into());
            }
            2 => {
                let mut frame = Frame::WORLD;
                frame.origin.z = 40.0;
                let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
                let points = [(15.0, 30.0), (45.0, 30.0)];
                let ids = points.map(|(x, y)| sketch.add_point(x, y).unwrap());
                let HolePlacement::AtPoint { plane, .. } = &feature.placement else {
                    panic!()
                };
                let PlaneBase::Face(face) = plane.clone() else {
                    panic!()
                };
                let kind = FeatureKind::Sketch(SketchFeature {
                    sketch,
                    plane: SketchPlane::OnFace(face),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                });
                let id = s.document.add_feature("Skizze", kind).unwrap();
                s.refresh();
                feature.placement = HolePlacement::FromSketch(ids.map(|p| (id, p)).to_vec());
            }
            _ => feature.tap = HoleTap::tapered(ThreadStandard::Npt, "1/4 - 18 NPT").unwrap(),
        }
        let id = s.create_hole(HoleSpec { feature, formulas }).unwrap();
        w.observe_history(false);
        let mut rig = Rig::new(w);
        let (_, stored, formulas) = rig.last();
        rig.st().edit_request = Some(id);
        rig.settle();
        let spec = rig.with(|f, s| f.spec(s)).unwrap();
        assert_eq!((&spec.feature, &spec.formulas), (&stored, &formulas));
        let steps = rig.steps();
        rig.press(Key::Enter);
        assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
        assert_eq!(rig.steps(), steps, "Fall {case}");
        let (_, h, f) = rig.last();
        assert_eq!((h, f), (stored, formulas), "Fall {case}");
    }
}

// ---- Vorschau, Griffe und Wahl der Ansicht ----------------------------------------------------

/// Nichts vom Fenster steht noch in der Ansicht.
fn clean(s: &AppState) -> bool {
    s.extrude_preview.is_none()
        && s.hole_grip.is_none()
        && s.hole_pick.is_none()
        && s.plane_pick.is_none()
        && !s.extrude_view_pick
}

#[test]
fn esc_and_enter_clear_the_view() {
    let mut rig = Rig::placed();
    let n = rig.st().document.features().len();
    let shown = rig.st().extrude_preview.as_ref().map(|p| p.result_count());
    assert_eq!(shown, Some(1));
    assert!(rig.st().hole_grip.is_some() && rig.st().hole_pick.is_some());
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert!(clean(rig.st()));
    assert_eq!(rig.st().document.features().len(), n);
    let mut rig = Rig::placed();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    assert!(clean(rig.st()));
}

#[test]
fn another_tab_shows_nothing_of_the_window() {
    let mut rig = Rig::placed();
    let old = rig.app.ws_mut().active;
    let new = rig.app.ws_mut().new_tab();
    rig.app.ws_mut().active = new;
    let seen = rig.settle();
    assert!(!has(&seen, TITLE), "{}", all(&seen));
    // Zurück im Tab steht das Fenster samt Vorschau wieder da; Esc räumt auch dann auf.
    rig.app.ws_mut().active = old;
    rig.settle();
    assert!(rig.tab().dialog.is_some());
    let shown = rig.st().extrude_preview.as_ref().map(|p| p.result_count());
    assert_eq!(shown, Some(1));
    rig.press(Key::Escape);
    assert!(clean(rig.st()));
}

#[test]
fn undo_clears_the_view() {
    // Beim Anlegen: Der Sprung im Verlauf schließt das Fenster.
    let mut rig = Rig::placed();
    rig.tab().undo().unwrap();
    rig.settle();
    assert!(rig.tab().dialog.is_none());
    assert!(rig.st().document.features().is_empty());
    assert!(clean(rig.st()));
    // Beim Bearbeiten bricht Strg+Z nur das Fenster ab.
    let (mut rig, id) = edited(|_| {}, Formulas::new());
    let stored = rig.last();
    // Über die Zeitleiste, samt Sprung des Markers.
    rig.press(Key::Escape);
    planora_app::history_bar::open_step(rig.app.ws_mut(), id);
    rig.settle();
    rig.set(FieldKey::Durchmesser, "14");
    let old = BodyRef {
        feature: id,
        index: 0,
    };
    assert!(rig.st().extrude_preview.as_ref().unwrap().hides(old));
    let undo = Event::Key {
        key: Key::Z,
        physical_key: Some(Key::Z),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    // Mit der Tastatur in einem Feld gehört Strg+Z dem Feld.
    rig.ctx.memory_mut(|m| m.stop_text_input());
    rig.settle();
    rig.frame(vec![undo]);
    rig.settle();
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.last(), stored);
    assert!(clean(rig.st()));
}

/// Eine Änderung ohne fertige Vorschau (Enter kam schneller): Die Prüfung läuft beim Übernehmen.
#[test]
fn enter_before_the_preview_still_checks() {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.with(|f, _| f.set_text(FieldKey::SenkTiefe, "300"));
    let n = rig.st().document.features().len();
    let mut form = rig.form().clone();
    assert!(!form.run(rig.st()));
    assert_eq!(rig.st().document.features().len(), n);
    let want = format!("Tiefe: {}", tr!("hole-error-counterbore-depth"));
    assert_eq!(rig.st().message.clone(), Some(want));
}

/// Eine gültige Änderung und sofort Enter: Gespeichert ist die neue, nicht die der Vorschau.
#[test]
fn enter_right_after_a_change_stores_the_new_values() {
    let mut rig = Rig::placed();
    rig.with(|f, _| f.set_text(FieldKey::Durchmesser, "13.5"));
    rig.with(|f, _| f.set_text(FieldKey::Tiefe, "17"));
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, h, _) = rig.last();
    assert_eq!((h.diameter, h.extent), (13.5, HoleExtent::Distance(17.0)));
}

/// Esc im Zug nimmt nur den Zug zurück, das Fenster bleibt; erst das nächste Esc schließt.
#[test]
fn esc_while_dragging_a_grip_keeps_the_window() {
    use planora_app::hole_grip::{DEPTH, grip_point, screen_for};
    let mut rig = Rig::placed();
    rig.set(FieldKey::Tiefe, "10+5");
    let rect = rig.st().panes().active().rect;
    // Schräg von der Seite, so verschoben, dass das Fenster den Griff nicht verdeckt.
    let mut from = None;
    for x in [-120.0, -60.0, 0.0, 60.0, 120.0] {
        let target = glam::Vec3::new(x, -x, 40.0);
        *rig.st().camera_mut() =
            planora_render::OrbitCamera::from_yaw_pitch(target, 400.0, 0.6, 0.5);
        rig.settle();
        from = grip_point(rig.st(), rect, DEPTH).filter(|p| {
            let layer = rig.ctx.layer_id_at(*p);
            rect.contains(*p) && layer.is_none_or(|l| l.order == egui::Order::Background)
        });
        if from.is_some() {
            break;
        }
    }
    let from = from.expect("Griff frei im Bild");
    let to = screen_for(rig.st(), rect, DEPTH, from, 25.0).expect("Ziel im Bild");
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    rig.frame(vec![Event::PointerMoved(to)]);
    rig.frame(vec![]);
    let depth: f64 = rig.text(FieldKey::Tiefe).replace(',', ".").parse().unwrap();
    assert!((depth - 25.0).abs() < 0.2, "gezogen: {depth}");
    rig.frame(vec![key(Key::Escape)]);
    rig.frame(vec![Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    rig.settle();
    assert!(rig.tab().dialog.is_some(), "Fenster bleibt offen");
    assert_eq!(rig.text(FieldKey::Tiefe), "10+5");
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
}

// ---- Abschlussprüfung ---------------------------------------------------------------------------

/// Setzt den Parameter `n` (ohne Einheit) auf `value`; legt ihn beim ersten Mal an.
fn param_n(s: &mut AppState, value: &str) {
    let id = match s.document.parameters().first() {
        Some(p) => p.id,
        None => s.add_parameter().unwrap(),
    };
    let edit = ParamEdit {
        name: "n".into(),
        formula: value.into(),
        unit: ParamUnit::Number,
        comment: String::new(),
    };
    s.edit_parameter(id, edit).unwrap();
}

/// Bei „Alle“ ist der Winkel der Spitze grau: Eine Formel darin sperrt weder OK noch die fertige
/// Bohrung, wenn der Parameter später 0 wird.
#[test]
fn a_formula_in_the_grey_tip_has_no_effect() {
    let (mut w, q) = box_ws();
    param_n(&mut w.active_tab_mut().state, "2");
    let mut rig = Rig::new(w);
    rig.open();
    let at = placement(rig.st(), q);
    rig.form().set_placement(at);
    rig.set(FieldKey::SpitzenWinkel, "236/n");
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    param_n(rig.st(), "0");
    rig.settle();
    assert_eq!(rig.with(|f, s| f.error(s)), None);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (_, h, formulas) = rig.last();
    assert_eq!((h.tip_angle, formulas), (Some(118.0), Formulas::new()));

    param_n(rig.st(), "2");
    rig.open();
    let at = placement(rig.st(), q);
    let at = match at {
        HolePlacement::AtPoint { plane, edges, .. } => HolePlacement::AtPoint {
            plane,
            point: HolePoint::Free(DVec2::new(-15.0, 0.0)),
            edges,
        },
        other => other,
    };
    rig.form().set_placement(at);
    rig.set(FieldKey::SpitzenWinkel, "236/n");
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    rig.press(Key::Enter);
    let (id, ..) = rig.last();
    param_n(rig.st(), "0");
    let status = rig.st().document.feature(id).unwrap().status.clone();
    assert_eq!(status, FeatureStatus::Ok);
}

/// Eine andere Passung ändert nur das Durchgangsloch, nicht die eingetragene Senkung.
#[test]
fn another_fit_keeps_the_own_sink() {
    let mut rig = Rig::placed();
    let screw = |rig: &mut Rig, size: &str, fit| {
        rig.with(|f, s| {
            f.set_clearance(s, ClearanceStandard::Iso, Fastener::SocketHead, size, fit)
        });
        rig.settle();
    };
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    screw(&mut rig, "M10", Fit::Normal);
    rig.set(FieldKey::SenkDurchmesser, "20+1");
    rig.set(FieldKey::SenkTiefe, "7");
    let before = rig.feature().diameter;
    screw(&mut rig, "M10", Fit::Loose);
    let spec = rig.with(|f, s| f.spec(s)).unwrap();
    assert!(spec.feature.diameter > before);
    let own = HoleShape::Counterbore {
        diameter: 21.0,
        depth: 7.0,
    };
    assert_eq!(spec.feature.shape, own);
    let formula = spec.formulas.get(&FieldKey::SenkDurchmesser);
    assert_eq!(formula.map(String::as_str), Some("20+1"));
    // Eine andere Größe bringt ihre Senkung mit.
    screw(&mut rig, "M12", Fit::Loose);
    assert_ne!(rig.feature().shape, own);
    assert!(rig.with(|f, s| f.spec(s)).unwrap().formulas.is_empty());
}

/// Die fertige Vorschau erscheint ohne Mausbewegung: Im Bild, in dem das Ergebnis eintrifft,
/// verlangt das Fenster sofort ein weiteres; danach ist Ruhe.
#[test]
fn a_finished_preview_requests_the_next_frame_without_input() {
    let mut rig = Rig::placed();
    rig.assert_quiet();
    // Neue Eingabe ohne Ereignis: erst das Bild startet den Auftrag.
    assert!(rig.with(|f, _| f.set_text(FieldKey::Tiefe, "11")));
    rig.frame(vec![]);
    assert!(rig.busy(), "der Auftrag läuft");
    for _ in 0..5000 {
        std::thread::sleep(Duration::from_millis(5));
        rig.frame(vec![]);
        if !rig.busy() {
            break;
        }
    }
    assert!(!rig.busy());
    assert_eq!(rig.delay, Duration::ZERO, "Ergebnis da, aber kein Bild");
    rig.assert_quiet();
}

/// Auch ein Fehler und ein verlorener Auftrag verlangen das nächste Bild.
#[test]
fn a_failed_or_lost_preview_requests_the_next_frame() {
    for lost in [false, true] {
        let mut rig = Rig::placed();
        rig.assert_quiet();
        assert!(rig.with(|f, _| f.set_text(FieldKey::Tiefe, "11")));
        rig.frame(vec![]);
        // Denselben Wunsch mit eigener Rechnung: Das Fenster hält ihn für seinen.
        let pv = rig.st().extrude_preview.as_mut().expect("Vorschau");
        let key = pv.key().expect("Wunsch").clone();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        pv.request_with(key, BodyOp::Cut, move |_| {
            gate.recv().unwrap();
            assert!(!lost, "Auftrag geht absichtlich verloren");
            Err("Testfehler".to_string())
        });
        rig.frame(vec![]);
        assert!(rig.busy());
        release.send(()).unwrap();
        for _ in 0..5000 {
            std::thread::sleep(Duration::from_millis(5));
            rig.frame(vec![]);
            if !rig.busy() {
                break;
            }
        }
        assert!(!rig.busy());
        assert_eq!(rig.delay, Duration::ZERO, "verloren: {lost}");
        rig.assert_quiet();
    }
}
