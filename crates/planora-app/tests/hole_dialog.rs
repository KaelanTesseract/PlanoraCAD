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
    DEFAULT_DIAMETER, HoleExtentKind, HoleForm, HolePlacementKind, HoleShapeKind, HoleTapKind,
    start_size,
};
use planora_app::hole_state::HoleSpec;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_app::{fonts, theme};
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{
    CustomClass, CustomThread, TaperDims, ThreadDims, ThreadLibrary, ThreadStandard,
};
use planora_feature::*;
use planora_i18n::{DisplayUnit, english, tr, with_lang, with_unit};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_sketch::model::Sketch;
use std::sync::Arc;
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
    /// der Oberseite, Ø 10 und 20 tief (die Startwerte hängen vom Ausschnitt ab).
    fn placed() -> Rig {
        let (w, q) = box_ws();
        let mut rig = Rig::new(w);
        let at = placement(rig.st(), q);
        rig.st().request_hole_dialog();
        rig.settle();
        rig.with(|f, s| {
            f.set_value(s, FieldKey::Durchmesser, 10.0);
            f.set_value(s, FieldKey::Tiefe, 20.0);
        });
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

    /// Der Text rechts neben der Beschriftung `label`: was die Auswahlliste gerade zeigt.
    fn beside(&mut self, label: &str) -> Seen {
        let at = self.rect_of(label);
        let seen = self.settle();
        let row = |s: &&Seen| {
            s.rect.y_range().contains(at.center().y)
                && s.rect.left() > at.right()
                && s.text != label
        };
        let near = |a: &&Seen, b: &&Seen| a.rect.left().total_cmp(&b.rect.left());
        let found = seen.iter().filter(row).min_by(near);
        found
            .unwrap_or_else(|| panic!("nichts neben „{label}“"))
            .clone()
    }

    /// Wählt in der Auswahlliste neben `label` den Eintrag `choice` und rollt sie dafür, soweit
    /// nötig. Steht er schon da, bleibt sie zu.
    fn pick_beside(&mut self, label: &str, choice: &str) {
        let shown = self.beside(label);
        if shown.text == choice {
            return;
        }
        let closed = self.settle();
        let new = |seen: Vec<Seen>| -> Vec<Seen> {
            let same = |a: &Seen, b: &Seen| a.text == b.text && a.rect == b.rect;
            let old = |s: &Seen| closed.iter().any(|c| same(c, s));
            seen.into_iter()
                .filter(|s| !s.text.is_empty() && !old(s))
                .collect()
        };
        self.click(shown.rect.center());
        // Die Liste steht noch, wo sie beim letzten Mal stand: zuerst an den Anfang.
        let list = new(self.settle());
        let middle = list[list.len() / 2].rect.center();
        self.frame(vec![Event::PointerMoved(middle)]);
        self.wheel(5000.0);
        for _ in 0..40 {
            let list = new(self.settle());
            let last = list.iter().map(|s| s.rect.bottom()).fold(0.0, f32::max);
            let hit = list.iter().find(|s| s.text == choice).cloned();
            // Der unterste Eintrag kann angeschnitten sein: noch ein Stück rollen.
            let step = match &hit {
                Some(s) if s.rect.bottom() < last => 0.0,
                Some(_) => -12.0,
                None => -60.0,
            };
            if step != 0.0 {
                let moved = self.wheel(step);
                if hit.is_none() || moved {
                    continue;
                }
            }
            self.click(hit.expect("Eintrag").rect.center());
            self.settle();
            assert_eq!(self.beside(label).text, choice, "{label}");
            return;
        }
        panic!("„{choice}“ fehlt neben „{label}“");
    }

    /// Dreht das Mausrad; `true`, wenn sich dabei etwas bewegt hat.
    fn wheel(&mut self, dy: f32) -> bool {
        let rects = |seen: Vec<Seen>| seen.into_iter().map(|s| s.rect).collect::<Vec<_>>();
        let before = rects(self.settle());
        // Wie auf einem Touchpad: Der ganze Weg gilt sofort, ohne Nachlauf über mehrere Bilder.
        let event = |phase, dy| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![event(egui::TouchPhase::Start, 0.0)]);
        self.frame(vec![event(egui::TouchPhase::Move, dy)]);
        self.frame(vec![event(egui::TouchPhase::End, 0.0)]);
        before != rects(self.settle())
    }

    /// Wählt das Gewinde über „Größe“ und „Bezeichnung“.
    fn pick_thread(&mut self, size: &str, designation: &str) {
        self.pick_beside("Größe", size);
        self.pick_beside("Bezeichnung", designation);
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
        kept: Vec::new(),
    }
}

// ---- Anlegen --------------------------------------------------------------------------------

#[test]
fn opens_with_the_start_values_and_esc_leaves_nothing() {
    let (w, _) = box_ws();
    let mut rig = Rig::new(w);
    let (steps, n) = (rig.steps(), rig.st().document.features().len());
    show_edge(&mut rig, 243.4);
    rig.open();
    let seen = rig.settle();
    for text in [
        TITLE,
        "Platzierung",
        "Aus Skizze (mehrere Bohrungen)",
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
    assert_eq!(rig.text(FieldKey::Durchmesser), "40");
    assert_eq!(rig.text(FieldKey::Tiefe), "40");
    assert_eq!(rig.text(FieldKey::SpitzenWinkel), "118");
    // Ohne Fläche und Punkt fehlt noch etwas: Eingabe legt nichts an.
    assert_eq!(rig.form().placement_kind(), HolePlacementKind::FromSketch);
    assert!(rig.with(|f, s| f.spec(s)).is_err());
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.st().document.features().len(), n);
    assert_eq!(rig.steps(), steps);
}

/// Wie viele Flankenflächen modellierter Gewinde der erste Körper hat.
fn flanks(s: &AppState) -> usize {
    let faces = s.bodies[0].solid.faces.iter();
    faces
        .filter(|(_, f)| {
            let tag = f.tag.as_ref();
            tag.is_some_and(|t| t.role.starts_with("gewinde:flanke"))
        })
        .count()
}

fn is_modeled(h: &HoleFeature) -> bool {
    match h.tap {
        HoleTap::Tapped { modeled, .. } => modeled,
        _ => panic!("{:?}", h.tap),
    }
}

/// Gewindebohrung M12, 7 tief (vier Gänge), im offenen Fenster.
fn low_tapped() -> Rig {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_tap(s, HoleTapKind::Tapped));
    rig.set(FieldKey::Tiefe, "7");
    rig
}

#[test]
fn modeled_is_off_and_can_be_switched() {
    let mut rig = low_tapped();
    let before = rig.st().document.snapshot();
    let steps = rig.steps();
    assert!(!is_modeled(&rig.feature()), "ab Werk aus");
    let seen = rig.hover("Modelliert");
    let hint = "Echte Gewindegänge im Körper. Rechnet länger.";
    assert!(has(&seen, hint), "{}", all(&seen));
    rig.click_text("Modelliert");
    assert!(is_modeled(&rig.feature()));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (id, h, _) = rig.last();
    assert!(is_modeled(&h) && flanks(rig.st()) > 0);
    assert_eq!(rig.steps(), steps + 1);
    let edit = |rig: &mut Rig| {
        rig.st().edit_request = Some(id);
        rig.settle();
        assert!(rig.tab().feature_dialog.is_some());
    };

    // Unverändert übernehmen behält die Gänge und ergibt keinen Schritt.
    edit(&mut rig);
    assert!(is_modeled(&rig.feature()));
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert!(is_modeled(&rig.last().1) && flanks(rig.st()) > 0);
    assert_eq!(rig.steps(), steps + 1);

    // Esc verwirft, Enter übernimmt.
    for (key, on, more) in [(Key::Escape, true, 1), (Key::Enter, false, 2)] {
        edit(&mut rig);
        rig.click_text("Modelliert");
        assert!(!is_modeled(&rig.feature()));
        rig.press(key);
        assert!(rig.tab().feature_dialog.is_none());
        assert_eq!(is_modeled(&rig.last().1), on);
        assert_eq!(flanks(rig.st()) > 0, on);
        assert_eq!(rig.steps(), steps + more);
    }
    let undo = planora_app::keymap::Action::Undo;
    for _ in 0..2 {
        planora_app::commands::run_action(rig.app.ws_mut(), undo);
        rig.settle();
    }
    assert!(rig.st().document.snapshot().same_content(&before));
}

/// Der Haken gehört zu den zuletzt benutzten Werten; Esc merkt nichts.
#[test]
fn modeled_is_remembered_like_the_other_values() {
    let mut rig = low_tapped();
    let before = rig.st().document.snapshot();
    let steps = rig.steps();
    rig.click_text("Modelliert");
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none() && clean(rig.st()));
    assert!(rig.st().document.snapshot().same_content(&before));
    assert_eq!(rig.steps(), steps);
    assert!(rig.st().hole_last.get().is_none());

    let mut rig = low_tapped();
    rig.click_text("Modelliert");
    rig.press(Key::Enter);
    rig.open();
    let q = rig.st().document.features()[0].id;
    let at = placement(rig.st(), q);
    rig.with(|f, _| f.set_placement(at));
    rig.settle();
    assert!(is_modeled(&rig.feature()));
}

/// Nur ein zylindrisches Gewinde lässt sich modellieren.
#[test]
fn only_a_tapped_hole_offers_modeled() {
    let mut rig = Rig::placed();
    for (tap, offered) in [
        (HoleTapKind::Simple, false),
        (HoleTapKind::Clearance, false),
        (HoleTapKind::Tapped, true),
        (HoleTapKind::Tapered, false),
    ] {
        rig.with(|f, s| f.set_tap(s, tap));
        let seen = rig.settle();
        assert_eq!(has(&seen, "Modelliert"), offered, "{tap:?}");
    }
}

/// Auch die Bohrung zeigt ihre Gänge aus dem Hintergrund; das Fenster zeichnet derweil weiter.
#[test]
fn preview_shows_the_turns_in_the_background() {
    let mut rig = low_tapped();
    let seams = |rig: &mut Rig| {
        let pv = rig.st().extrude_preview.as_ref().unwrap();
        pv.result()
            .iter()
            .map(|m| m.seam_lines.len())
            .sum::<usize>()
    };
    assert_eq!(seams(&mut rig), 0);
    rig.click_text("Modelliert");
    rig.settle();
    let short = seams(&mut rig);
    assert!(short > 0);
    let n = rig.st().document.features().len();
    for depth in ["12", "9"] {
        assert!(rig.with(|f, _| f.set_text(FieldKey::Tiefe, depth)));
        rig.frame(vec![]);
        assert!(rig.busy(), "{depth}: der Auftrag läuft");
        let live = rig.st().extrude_preview.as_ref().unwrap().live_jobs();
        assert!(live <= 1);
    }
    rig.settle();
    // Bei 9 mm sind es weniger Nähte als bei 12 mm, aber mehr als bei 7 mm.
    let last = seams(&mut rig);
    assert!(last > short && last < 2 * short, "{short} → {last}");
    assert_eq!(rig.st().document.features().len(), n);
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
        "M12",
        "Bezeichnung",
        "M12x1.75",
        "Klasse",
        "6H",
        "Richtung",
        "Rechts",
        "Volle Länge",
        "Modelliert",
        "Kerndurchmesser",
        "10,27 mm",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", all(&seen));
    }
    assert!(!has(&seen, "Durchmesser"), "{}", all(&seen));
    assert!(!has(&seen, "Gewindelänge") && !has(&seen, "Gewindeversatz"));
    let h = rig.feature();
    let HoleTap::Tapped { thread, range, .. } = &h.tap else {
        panic!("{:?}", h.tap)
    };
    assert!(thread.right_handed);
    assert_eq!(*range, None);
    // Ohne volle Länge gelten Länge und Versatz.
    rig.click_text("Volle Länge");
    let seen = rig.settle();
    assert!(has(&seen, "Gewindelänge") && has(&seen, "Gewindeversatz"));
    let HoleTap::Tapped { range, .. } = rig.feature().tap else {
        panic!()
    };
    assert_eq!(
        range,
        Some(ThreadRange {
            length: 10.0,
            offset: 0.0
        })
    );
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
    assert_eq!(thread(&mut rig), want("M10x1.5", "6H"));
    rig.pick_thread("M10", "M10x1");
    assert_eq!(thread(&mut rig), want("M10x1", "6H"));
    // Andere Norm: die nächste Größe zum Nenndurchmesser, Klasse 2B.
    rig.with(|f, _| f.set_thread_standard(ThreadStandard::Unified));
    assert_eq!(thread(&mut rig).1, "2B");
    rig.pick_beside("Größe", "1/4");
    rig.pick_beside("Klasse", "1B");
    assert_eq!(thread(&mut rig), want("1/4-20 UNC", "1B"));
    // UNEF kennt 1B nicht: zurück zur üblichen Klasse.
    let unef = planora_app::thread_choice::thread_designations(
        &ThreadLibrary::default(),
        ThreadStandard::Unified,
        "1/4",
        true,
    );
    rig.pick_beside("Bezeichnung", unef.last().unwrap());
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

fn screw(fastener: Fastener, size: &str, fit: Fit) -> HoleTap {
    HoleTap::Clearance {
        standard: ClearanceStandard::Iso,
        fastener,
        size: size.into(),
        fit,
    }
}

const GREY: [FieldKey; 4] = [
    FieldKey::Durchmesser,
    FieldKey::SenkDurchmesser,
    FieldKey::SenkTiefe,
    FieldKey::SenkWinkel,
];

/// Der Durchgang beginnt mit der kleinsten Größe; seine Maße kommen nur aus der Norm.
#[test]
fn clearance_starts_small_and_its_sizes_are_grey() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Durchmesser, "20");
    rig.choose("Einfach", "Durchgang");
    let h = rig.feature();
    assert_eq!(h.tap, screw(Fastener::SocketHead, "M1", Fit::Normal));
    assert_eq!(h.diameter, 1.2);
    rig.with(iso("M10"));
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    let want = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 10.6,
    };
    assert_eq!((rig.feature().diameter, rig.feature().shape), (11.0, want));
    let seen = rig.settle();
    for text in ["Durchmesser", "Senkdurchmesser", "Senktiefe", "18", "10,6"] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", all(&seen));
    }
    // Grau: Weder Klick und Tippen noch ein gesetzter Text ändern etwas.
    for k in GREY {
        assert!(!rig.with(|f, _| f.set_text(k, "5")), "{k:?}");
    }
    rig.click_text("18");
    rig.frame(vec![Event::Text("7".into())]);
    rig.settle();
    assert_eq!(rig.feature().shape, want);
    // Die Tiefe bleibt frei, und Enter legt an.
    rig.set(FieldKey::Tiefe, "25");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.last().1.shape, want);
}

/// Jede Größe, Schraube und Passung ergibt eine gültige Senkung, auch ohne belegtes Normmaß.
#[test]
fn every_screw_has_a_valid_sink() {
    use planora_feature::clearance::{clearance, clearance_sizes};
    let mut rig = Rig::placed();
    rig.with(|f, s| {
        f.set_tap(s, HoleTapKind::Clearance);
        for (shape, fasteners) in [
            (
                HoleShapeKind::Counterbore,
                &[Fastener::SocketHead, Fastener::HexHead][..],
            ),
            (HoleShapeKind::Countersink, &[Fastener::Countersunk]),
        ] {
            f.set_shape(s, shape);
            for std in [ClearanceStandard::Iso, ClearanceStandard::Asme] {
                for &head in fasteners {
                    for size in clearance_sizes(std, head) {
                        for fit in [Fit::Close, Fit::Normal, Fit::Loose] {
                            f.set_clearance(s, std, head, size, fit);
                            // Fehlt der Größe die Passung, gilt die, die es gibt.
                            let norm = clearance(std, head, size, fit)
                                .or_else(|| clearance(std, head, size, Fit::Normal))
                                .unwrap();
                            // Grau genau dann, wenn die Norm das Maß hat.
                            let has = match shape {
                                HoleShapeKind::Counterbore => norm.counterbore.is_some(),
                                _ => norm.countersink.is_some(),
                            };
                            assert!(!f.set_text(FieldKey::Durchmesser, "5"));
                            let text = f.text(FieldKey::SenkDurchmesser).unwrap().to_string();
                            let free = f.set_text(FieldKey::SenkDurchmesser, &text);
                            assert_eq!(free, !has, "{std:?} {head:?} {size}");
                            let h = f.spec(s).unwrap().feature;
                            let (d, second) = match h.shape {
                                HoleShape::Counterbore { diameter, depth } => (diameter, depth),
                                HoleShape::Countersink { diameter, angle } => (diameter, angle),
                                HoleShape::Simple => panic!(),
                            };
                            assert!(d > h.diameter && second > 0.0, "{std:?} {size} {h:?}");
                        }
                    }
                }
            }
        }
    });
}

fn bore(diameter: f64, depth: f64) -> HoleShape {
    HoleShape::Counterbore { diameter, depth }
}

fn pick(rig: &mut Rig, head: Fastener, size: &str, fit: Fit) {
    rig.with(|f, s| f.set_clearance(s, ClearanceStandard::Iso, head, size, fit));
    rig.settle();
}

/// Ohne Normmaß ist die Senkung frei und beginnt mit den Startmaßen; mit Normmaß gilt es wieder.
#[test]
fn a_sink_without_a_standard_size_is_free() {
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    // Der Anfang: Zylinderschraube M1, Loch 1,2.
    assert_eq!(rig.feature().shape, bore(1.32, 1.0));
    rig.set(FieldKey::SenkDurchmesser, "2.5");
    rig.set(FieldKey::SenkTiefe, "1.5");
    assert_eq!(rig.feature().shape, bore(2.5, 1.5));
    assert!(!rig.with(|f, _| f.set_text(FieldKey::Durchmesser, "5")));

    pick(&mut rig, Fastener::HexHead, "M7", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(8.36, 1.0));
    // Echtes Tippen im Feld.
    rig.click_text("8,36");
    rig.frame(vec![Event::Key {
        key: Key::A,
        physical_key: Some(Key::A),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    rig.frame(vec![Event::Text("30".into())]);
    rig.settle();
    rig.set(FieldKey::SenkTiefe, "8");
    assert_eq!(rig.feature().shape, bore(30.0, 8.0));
    // Dieselbe Schraube mit anderer Passung behält die Eingabe.
    pick(&mut rig, Fastener::HexHead, "M7", Fit::Loose);
    assert_eq!(rig.feature().shape, bore(30.0, 8.0));
    assert_eq!(rig.feature().diameter, 8.0);
    // Mit Normmaß gilt es, bei beiden Schrauben.
    pick(&mut rig, Fastener::HexHead, "M12", Fit::Loose);
    assert_eq!(rig.feature().shape, bore(33.0, 8.6));
    assert!(!rig.with(|f, _| f.set_text(FieldKey::SenkTiefe, "5")));
    pick(&mut rig, Fastener::SocketHead, "M12", Fit::Loose);
    assert_eq!(rig.feature().shape, bore(20.0, 12.6));
    assert!(!rig.with(|f, _| f.set_text(FieldKey::SenkTiefe, "5")));
    pick(&mut rig, Fastener::HexHead, "M7", Fit::Loose);
    assert_eq!(rig.feature().shape, bore(8.8, 1.0));
    // Unberührt folgt sie der Passung.
    pick(&mut rig, Fastener::HexHead, "M7", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(8.36, 1.0));
    // Ein Fehler im freien Feld sperrt wie sonst auch.
    rig.set(FieldKey::SenkDurchmesser, "x+");
    assert!(rig.with(|f, s| f.spec(s)).is_err());
    // Konisch: M7 hat kein Normmaß.
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Countersink));
    rig.set(FieldKey::SenkDurchmesser, "24");
    let sink = HoleShape::Countersink {
        diameter: 24.0,
        angle: 90.0,
    };
    assert_eq!(rig.feature().shape, sink);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.last().1.shape, sink);
}

/// Eine gespeicherte Senkung ohne Normmaß bleibt beim Öffnen und lässt sich ändern.
#[test]
fn a_stored_free_sink_stays_and_can_change() {
    let formulas = Formulas::from([(FieldKey::SenkDurchmesser, "20+8".to_string())]);
    let (mut rig, id) = edited(
        |h| {
            h.tap = screw(Fastener::HexHead, "M7", Fit::Normal);
            h.diameter = 7.6;
            h.shape = bore(28.0, 8.0);
        },
        formulas,
    );
    let steps = rig.steps();
    rig.press(Key::Enter);
    assert_eq!(rig.steps(), steps);
    rig.st().edit_request = Some(id);
    rig.settle();
    rig.set(FieldKey::SenkTiefe, "9");
    rig.press(Key::Enter);
    let (_, h, f) = rig.last();
    assert_eq!(h.shape, bore(28.0, 9.0));
    assert_eq!(f[&FieldKey::SenkDurchmesser], "20+8");
}

/// Eigene Senkmaße aus einer Datei bleiben auch bei einer Größe mit Normmaß, bis die Schraube wechselt.
#[test]
fn a_stored_sink_stays_until_the_screw_changes() {
    let (mut rig, id) = edited(
        |h| {
            h.tap = screw(Fastener::HexHead, "M12", Fit::Normal);
            h.diameter = 13.5;
            h.shape = bore(28.0, 8.0);
        },
        Formulas::new(),
    );
    assert_eq!(rig.feature().shape, bore(28.0, 8.0));
    let steps = rig.steps();
    rig.press(Key::Enter);
    assert_eq!(rig.steps(), steps);
    assert_eq!(rig.last().1.shape, bore(28.0, 8.0));
    rig.st().edit_request = Some(id);
    rig.settle();
    pick(&mut rig, Fastener::HexHead, "M10", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(28.0, 7.5));
    pick(&mut rig, Fastener::HexHead, "M12", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(33.0, 8.6));
}

/// Die Schrauben zum Bohrungstyp; eine unpassende weicht der Vorgabe.
#[test]
fn the_screw_list_follows_the_hole_type() {
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    let names = [
        tr!("hole-fastener-socket-iso"),
        tr!("hole-fastener-countersunk-iso"),
        tr!("hole-fastener-hex-iso"),
    ];
    let listed = |rig: &mut Rig, current: &str| {
        rig.click_text(current);
        let seen = rig.settle();
        // Das Feld selbst zeigt die Wahl, die Liste noch einmal.
        let found = names.each_ref().map(|n| {
            let n_seen = seen.iter().filter(|s| s.text == *n).count();
            n_seen > usize::from(n == current)
        });
        rig.click_text(current);
        rig.settle();
        found
    };
    let head = |rig: &mut Rig| match rig.feature().tap {
        HoleTap::Clearance { fastener, .. } => fastener,
        t => panic!("{t:?}"),
    };
    let shape = |rig: &mut Rig, k| {
        rig.with(|f, s| f.set_shape(s, k));
        rig.settle();
    };
    let set = |rig: &mut Rig, h| {
        rig.with(|f, s| f.set_clearance(s, ClearanceStandard::Iso, h, "M8", Fit::Normal));
        rig.settle();
    };
    assert_eq!(listed(&mut rig, &names[0]), [true; 3]);
    set(&mut rig, Fastener::Countersunk);
    shape(&mut rig, HoleShapeKind::Counterbore);
    assert_eq!(head(&mut rig), Fastener::SocketHead);
    assert_eq!(listed(&mut rig, &names[0]), [true, false, true]);
    // Die Sechskantschraube passt weiter, auch zurück bei „Einfach“.
    set(&mut rig, Fastener::HexHead);
    shape(&mut rig, HoleShapeKind::Simple);
    shape(&mut rig, HoleShapeKind::Counterbore);
    assert_eq!(head(&mut rig), Fastener::HexHead);
    shape(&mut rig, HoleShapeKind::Countersink);
    assert_eq!(head(&mut rig), Fastener::Countersunk);
    assert_eq!(listed(&mut rig, &names[1]), [false, true, false]);
    assert_eq!(
        rig.feature().shape,
        HoleShape::Countersink {
            diameter: 17.3,
            angle: 90.0
        }
    );
    // Der Bohrungstyp wechselt, während ein anderer Gewindetyp gewählt ist.
    to(&mut rig, HoleTapKind::Simple);
    shape(&mut rig, HoleShapeKind::Counterbore);
    to(&mut rig, HoleTapKind::Clearance);
    let h = rig.feature();
    assert_eq!(h.tap, screw(Fastener::SocketHead, "M8", Fit::Normal));
    assert_eq!(
        h.shape,
        HoleShape::Counterbore {
            diameter: 15.0,
            depth: 8.6
        }
    );
}

/// Gespeicherte Maße, die nicht zur Norm passen, überstehen Öffnen und Übernehmen, auch neben
/// einer Änderung an einem freien Feld.
#[test]
fn stored_clearance_sizes_stay_until_the_screw_changes() {
    for size in ["M10", "M8 Werk"] {
        let shape = HoleShape::Counterbore {
            diameter: 21.0,
            depth: 7.0,
        };
        // Auch eine Schraube, die zum Bohrungstyp nicht wählbar wäre.
        let tap = screw(Fastener::Countersunk, size, Fit::Normal);
        let formulas = Formulas::from([(FieldKey::SenkDurchmesser, "20+1".to_string())]);
        let (mut rig, id) = edited(
            |h| {
                h.tap = tap.clone();
                h.shape = shape;
                h.diameter = 11.3;
            },
            formulas.clone(),
        );
        let steps = rig.steps();
        rig.press(Key::Enter);
        assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
        assert_eq!(rig.steps(), steps);
        rig.st().edit_request = Some(id);
        rig.settle();
        rig.set(FieldKey::Tiefe, "24");
        rig.press(Key::Enter);
        let (_, h, f) = rig.last();
        assert_eq!((h.tap, h.shape, h.diameter), (tap, shape, 11.3));
        assert_eq!(h.extent, HoleExtent::Distance(24.0));
        assert_eq!(f, formulas);
        // Ein anderer Bohrungstyp bekommt gültige Maße.
        rig.st().edit_request = Some(id);
        rig.settle();
        rig.with(|f, s| f.set_shape(s, HoleShapeKind::Countersink));
        rig.press(Key::Enter);
        assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    }
}

fn on_a_micron(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Hin und zurück über „Gewinde“: Vorschlag nach dem Kern, Rückweg mit dem Kern.
#[test]
fn threads_follow_the_core_size() {
    use HoleTapKind::*;
    let mut rig = Rig::placed();
    for (d, size) in [
        ("10", "M12x1.75"),
        ("20", "M22x2.5"),
        ("8.5", "M10x1.5"),
        ("10", "M12x1.75"),
    ] {
        rig.set(FieldKey::Durchmesser, d);
        to(&mut rig, Tapped);
        assert_eq!(choice(&mut rig), size);
        let HoleTap::Tapped { thread, range, .. } = rig.feature().tap else {
            panic!()
        };
        assert_eq!(range, None);
        to(&mut rig, Simple);
        assert_eq!(rig.feature().diameter, on_a_micron(thread.dims.minor));
    }
    // Auch eine eigene Wahl weicht beim nächsten Wechsel von „Einfach“.
    to(&mut rig, Tapped);
    rig.pick_thread("M12", "M12x1");
    to(&mut rig, Simple);
    rig.set(FieldKey::Durchmesser, "10");
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M12x1.75");
    // Kegelig ebenso.
    to(&mut rig, Tapered);
    let HoleTap::Tapered { dims, .. } = rig.feature().tap else {
        panic!()
    };
    to(&mut rig, Simple);
    assert_eq!(rig.feature().diameter, on_a_micron(dims.drill));
}

/// Startmaße der Senkung: 1,1 × Bohrung, 1 mm tief bzw. 90°.
#[test]
fn a_sink_starts_from_the_drill_size() {
    let mut rig = Rig::placed();
    let shape = |rig: &mut Rig, k| {
        rig.with(|f, s| f.set_shape(s, k));
        rig.feature().shape
    };
    let bore = |diameter| HoleShape::Counterbore {
        diameter,
        depth: 1.0,
    };
    let sink = |diameter| HoleShape::Countersink {
        diameter,
        angle: 90.0,
    };
    assert_eq!(shape(&mut rig, HoleShapeKind::Counterbore), bore(11.0));
    assert_eq!(shape(&mut rig, HoleShapeKind::Countersink), sink(11.0));
    assert_eq!(rig.text(FieldKey::SenkDurchmesser), "11");
    shape(&mut rig, HoleShapeKind::Simple);
    // Unberührt folgen sie einem neuen Durchmesser, auch einem kleineren und bei offener Senkung.
    rig.set(FieldKey::Durchmesser, "6");
    assert_eq!(shape(&mut rig, HoleShapeKind::Counterbore), bore(6.6));
    // Ein eigenes Maß bleibt, solange es passt.
    rig.set(FieldKey::SenkDurchmesser, "15");
    shape(&mut rig, HoleShapeKind::Countersink);
    assert_eq!(shape(&mut rig, HoleShapeKind::Counterbore), bore(15.0));
    // Angefasst bleibt angefasst, auch wenn wieder das Startmaß dasteht.
    rig.set(FieldKey::SenkDurchmesser, "6.6");
    rig.set(FieldKey::Durchmesser, "5");
    assert_eq!(rig.feature().shape, bore(6.6));
    // Gewinde: Ausgang ist der Kern.
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Tapped);
    let minor = rig.with(|f, s| match f.spec(s).unwrap().feature.tap {
        HoleTap::Tapped { thread, .. } => thread.dims.minor,
        _ => panic!(),
    });
    let HoleShape::Countersink { diameter, angle } = shape(&mut rig, HoleShapeKind::Countersink)
    else {
        panic!()
    };
    assert!((diameter - 1.1 * minor).abs() < 5.1e-4, "{diameter}");
    assert_eq!(angle, 90.0);
}

fn sink_of(rig: &mut Rig) -> (f64, f64) {
    match rig.feature().shape {
        HoleShape::Counterbore { diameter, depth } => (diameter, depth),
        s => panic!("{s:?}"),
    }
}

/// Bei offener Senkung folgt ihr unberührter Durchmesser der Bohrung, auch der Gewindegröße.
#[test]
fn an_untouched_sink_follows_the_hole() {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.set(FieldKey::Durchmesser, "12");
    assert_eq!(sink_of(&mut rig), (13.2, 1.0));
    // Eine eigene Tiefe hält den Durchmesser nicht fest.
    rig.set(FieldKey::SenkTiefe, "3");
    rig.set(FieldKey::Durchmesser, "20");
    assert_eq!(sink_of(&mut rig), (22.0, 3.0));
    to(&mut rig, HoleTapKind::Tapped);
    type Change = fn(&mut Rig);
    let sizes: [(&str, Change); 3] = [
        ("Größe", |r| r.pick_beside("Größe", "M16")),
        ("Bezeichnung", |r| r.pick_beside("Bezeichnung", "M16x1")),
        ("Norm", |r| {
            r.with(|f, _| f.set_thread_standard(ThreadStandard::Unified))
        }),
    ];
    for (what, change) in sizes {
        change(&mut rig);
        rig.settle();
        let HoleTap::Tapped { thread, .. } = rig.feature().tap else {
            panic!()
        };
        let (d, _) = sink_of(&mut rig);
        assert!((d - 1.1 * thread.dims.minor).abs() < 5.1e-4, "{what}: {d}");
        assert_eq!(rig.with(|f, s| f.error(s)), None, "{what}");
    }
    // Ein eigenes Maß bleibt.
    rig.set(FieldKey::SenkDurchmesser, "30");
    rig.pick_beside("Größe", "1/4");
    rig.settle();
    assert_eq!(sink_of(&mut rig).0, 30.0);
    // Aus der Datei ebenso.
    let (mut rig, _) = edited(|h| h.shape = bore(11.0, 1.0), Formulas::new());
    rig.set(FieldKey::Durchmesser, "8");
    assert_eq!(sink_of(&mut rig), (11.0, 1.0));
    // Und zuletzt benutzt.
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    let at = rig.feature().placement;
    rig.press(Key::Enter);
    rig.open();
    rig.form().set_placement(at);
    rig.set(FieldKey::Durchmesser, "8");
    assert_eq!(sink_of(&mut rig), (11.0, 1.0));
}

/// „Einfach“ und zurück behält die gewählte Klasse, wenn es sie zur Größe gibt.
#[test]
fn the_thread_class_survives_simple() {
    use HoleTapKind::*;
    for (size, designation, class) in [
        ("1/4", "1/4-20 UNC", "1B"),
        ("1/4", "1/4-20 UNC", "3B"),
        ("1/2", "1/2-13 UNC", "3B"),
    ] {
        let mut rig = Rig::placed();
        to(&mut rig, Tapped);
        rig.with(|f, _| f.set_thread_standard(ThreadStandard::Unified));
        rig.pick_thread(size, designation);
        rig.pick_beside("Klasse", class);
        to(&mut rig, Simple);
        to(&mut rig, Tapped);
        let HoleTap::Tapped { thread, .. } = rig.feature().tap else {
            panic!()
        };
        assert_eq!((&*thread.designation, &*thread.class), (designation, class));
    }
}

/// Durchmesser und Senkung gehören beim Rückweg auf „Einfach“ zur zuletzt gezeigten Schraube.
#[test]
fn a_stored_clearance_hole_leaves_with_its_last_screw() {
    use HoleTapKind::*;
    let open = || {
        edited(
            |h| {
                h.tap = screw(Fastener::SocketHead, "M10", Fit::Normal);
                h.diameter = 11.0;
                h.shape = bore(18.0, 10.6);
            },
            Formulas::new(),
        )
        .0
    };
    let now = |rig: &mut Rig| (rig.feature().diameter, rig.feature().shape);
    let mut rig = open();
    to(&mut rig, Simple);
    assert_eq!(now(&mut rig), (11.0, bore(18.0, 10.6)));
    let mut rig = open();
    rig.with(iso("M20"));
    to(&mut rig, Simple);
    assert_eq!(now(&mut rig), (22.0, bore(33.0, 20.6)));
    to(&mut rig, Clearance);
    rig.with(iso("M16"));
    to(&mut rig, Simple);
    assert_eq!(now(&mut rig), (17.5, bore(26.0, 16.6)));
    // Eigene Maße bei „Einfach“ bleiben dort.
    rig.set(FieldKey::Durchmesser, "9");
    to(&mut rig, Clearance);
    rig.with(iso("M8"));
    to(&mut rig, Simple);
    assert_eq!(now(&mut rig), (9.0, bore(26.0, 16.6)));
}

/// Nach dem Rückweg aus dem Gewinde zeigen die Felder genau, was gerechnet wird.
#[test]
fn the_core_size_is_stored_as_shown() {
    for (unit, most) in [
        (DisplayUnit::Millimeter, 3),
        (DisplayUnit::Zentimeter, 4),
        (DisplayUnit::Meter, 6),
        (DisplayUnit::Zoll, 5),
    ] {
        with_unit(unit, || {
            let mut rig = Rig::placed();
            rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
            for tap in [HoleTapKind::Tapped, HoleTapKind::Tapered] {
                rig.with(|f, s| f.set_shape(s, HoleShapeKind::Countersink));
                to(&mut rig, tap);
                to(&mut rig, HoleTapKind::Simple);
                let h = rig.feature();
                let HoleShape::Countersink { diameter, .. } = h.shape else {
                    panic!()
                };
                for (key, v) in [
                    (FieldKey::Durchmesser, h.diameter),
                    (FieldKey::SenkDurchmesser, diameter),
                ] {
                    let text = rig.text(key);
                    let places = text.split_once([',', '.']).map_or(0, |(_, d)| d.len());
                    assert!(places <= most, "{unit:?} {key:?}: {text}");
                    let shown = unit.from_display(planora_i18n::parse_num(&text).unwrap());
                    assert!((shown - v).abs() < 1e-12, "{unit:?} {key:?}: {text} {v}");
                }
            }
        });
    }
}

/// „Richtung umkehren“ ist bei „Bis“ nicht zu sehen und übersteht dort Öffnen und Übernehmen.
#[test]
fn a_hidden_flip_survives_an_unchanged_apply() {
    let (mut rig, _) = edited(
        |h| {
            h.extent = HoleExtent::To {
                target: HoleTarget::Base(PlaneBase::Standard(StandardPlane::XY)),
            };
            h.flip = true;
        },
        Formulas::new(),
    );
    assert!(!has(&rig.settle(), "Richtung umkehren"));
    let steps = rig.steps();
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.steps(), steps);
    assert!(rig.last().1.flip);
}

/// Ein neues Fenster nach einem Durchgang: Bei „Einfach“ gelten wieder die Startmaße.
#[test]
fn a_new_window_after_a_clearance_hole_starts_its_sinks() {
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(iso("M8"));
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    let at = rig.feature().placement;
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    rig.open();
    rig.form().set_placement(at);
    assert_eq!(choice(&mut rig), "M8");
    to(&mut rig, HoleTapKind::Simple);
    let h = rig.feature();
    let want = HoleShape::Counterbore {
        diameter: 11.0,
        depth: 1.0,
    };
    assert_eq!((h.diameter, h.shape), (10.0, want));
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
    rig.with(|f, _| f.set_full_length(false));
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
fn all_hides_the_tip_and_hidden_fields_keep_no_formula() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Tiefe, "10+15");
    rig.set(FieldKey::SpitzenWinkel, "300");
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    let spec: HoleSpec = rig.with(|f, s| f.spec(s)).unwrap();
    assert_eq!(spec.feature.extent, HoleExtent::All);
    // Der Winkel wirkt hier nicht; ein ungültiger Text darf darum nichts sperren.
    assert_eq!(spec.feature.tip_angle, Some(118.0));
    assert!(spec.formulas.is_empty(), "{:?}", spec.formulas);
    let seen = rig.settle();
    for text in ["Bohrungspunkt", "Winkel der Spitze"] {
        assert!(!has(&seen, text), "„{text}“ steht noch da: {}", all(&seen));
    }
    assert!(has(&seen, "Richtung umkehren"));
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
    assert_eq!(rig.feature().extent, HoleExtent::To { target });
    let seen = rig.settle();
    assert!(!has(&seen, "Versatz") && !has(&seen, "Tiefe"));
    assert!(!has(&seen, "Richtung umkehren"), "{}", all(&seen));
    assert!(has(&seen, "Bohrungspunkt") && has(&seen, "Winkel der Spitze"));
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
        modeled: false,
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
            thread: ThreadSpec::from_library(
                &ThreadLibrary::default(),
                ThreadStandard::Unified,
                "1/4-20 UNC",
                "3B",
                true,
                false,
            )
            .unwrap(),
            range: Some(ThreadRange {
                length: 11.0,
                offset: 1.0,
            }),
            modeled: false,
        },
    ];
    let extents = [
        HoleExtent::Distance(21.0),
        HoleExtent::All,
        HoleExtent::To {
            target: HoleTarget::Base(PlaneBase::Standard(StandardPlane::XY)),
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
                thread: ThreadSpec::from_library(
                    &ThreadLibrary::default(),
                    ThreadStandard::IsoMetric,
                    "M10x1.5",
                    "6H",
                    true,
                    true,
                )
                .unwrap(),
                range: None,
                modeled: false,
            }
        },
        Formulas::new(),
    );
    let state = rig.st();
    let mut kind = state.document.feature(id).unwrap().kind.clone();
    let rows = planora_app::properties::parameter_rows(state, &kind);
    if let FeatureKind::Hole(h) = &mut kind
        && let HoleTap::Tapped { modeled, .. } = &mut h.tap
    {
        *modeled = true;
    }
    let modeled = planora_app::properties::parameter_rows(state, &kind);
    assert!(
        modeled.contains(&("Modelliert".into(), "an".into())),
        "{modeled:?}"
    );
    let value = |label: &str| {
        let row = rows.iter().find(|(l, _)| l == label);
        row.map(|(_, v)| v.as_str())
    };
    assert_eq!(value("Bohrungstyp"), Some("Einfach"), "{rows:?}");
    assert_eq!(value("Gewinde"), Some("M10x1.5 6H"), "{rows:?}");
    assert_eq!(value("Modelliert"), Some("aus"), "{rows:?}");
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
        assert_eq!(choice(&mut rig), "#0");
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
    // Die Liste klappt bei M8 auf, die eigene Schraube steht ganz oben.
    rig.click_text("M8");
    let at = rig.rect_of("M7").center();
    rig.frame(vec![Event::PointerMoved(at)]);
    for _ in 0..40 {
        rig.frame(vec![common::wheel_event(60.0)]);
    }
    rig.click_text("M8 Werk");
    rig.settle();
    assert_eq!(choice(&mut rig), "M8 Werk");
    assert_eq!(rig.feature().diameter, 8.2);
}

fn tapped(standard: ThreadStandard, designation: &str, class: &str) -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(
            &ThreadLibrary::default(),
            standard,
            designation,
            class,
            true,
            true,
        )
        .unwrap(),
        range: None,
        modeled: false,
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
        modeled: false,
    }
}

/// Hin und zurück ändert die Wahl nicht, auch nicht über mehrere Gewindetypen. Nur der Wechsel
/// von „Einfach“ schlägt immer neu vor.
#[test]
fn a_thread_survives_other_tap_types() {
    use HoleTapKind::*;
    for tap in [
        tapped(ThreadStandard::IsoMetric, "M10x1", "6H"),
        tapped(ThreadStandard::Unified, "1/2-20 UNF", "1B"),
        own_thread(),
    ] {
        let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
        for way in [
            &[Clearance][..],
            &[Tapered, Clearance],
            &[Tapered, Simple, Clearance],
        ] {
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
    rig.pick_thread("M10", "M10x1");
    to(&mut rig, Clearance);
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M10x1");
    // Kegelig ebenso.
    to(&mut rig, Tapered);
    rig.with(|f, _| f.set_taper_size("1/2"));
    let picked = choice(&mut rig);
    assert!(picked.starts_with("1/2"), "{picked}");
    to(&mut rig, Clearance);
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
    assert_eq!(choice(&mut rig), "M7x1");
    // Der Durchgang bekommt keinen Vorschlag und behält danach seine Wahl.
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M1");
    rig.with(iso("M16"));
    to(&mut rig, Simple);
    assert_eq!(rig.feature().diameter, 6.0);
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M7x1");
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M16");
    // Eine andere Schraube schlägt dem Gewinde ihr Nennmaß vor.
    rig.with(iso("M20"));
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M20x2.5");
    to(&mut rig, Clearance);
    assert_eq!(choice(&mut rig), "M20");
}

/// „Einfach“ und „Durchgang“ haben je ihren Durchmesser samt Formel; die Senkung bleibt.
#[test]
fn simple_and_clearance_keep_their_own_diameter() {
    use HoleTapKind::*;
    let formulas = Formulas::from([(FieldKey::Durchmesser, "4+6".to_string())]);
    let (mut rig, _) = edited(|_| {}, formulas);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.set(FieldKey::SenkDurchmesser, "10+3");
    let own = rig.with(|f, s| f.spec(s)).unwrap();
    to(&mut rig, Clearance);
    rig.with(iso("M10"));
    let spec = rig.with(|f, s| f.spec(s)).unwrap();
    assert_eq!(spec.feature.diameter, 11.0);
    assert!(spec.formulas.is_empty(), "{:?}", spec.formulas);
    to(&mut rig, Simple);
    assert_eq!(rig.text(FieldKey::Durchmesser), "4+6");
    assert_eq!(rig.with(|f, s| f.spec(s)), Ok(own));
    to(&mut rig, Clearance);
    assert_eq!(rig.with(|f, s| f.spec(s)), Ok(spec.clone()));
    // Der Normwechsel hin und zurück behält die Schraube.
    rig.choose(ISO_SCREWS, INCH_SCREWS);
    assert_ne!(rig.feature().diameter, 11.0);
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
        rig.pick_thread("1/2", "1/2-20 UNF");
        rig.with(|f, _| f.set_thread_standard(IsoMetric));
        assert_eq!(rig.feature().tap, tap);
        rig.with(|f, _| f.set_thread_standard(Unified));
        assert_eq!(choice(&mut rig), "1/2-20 UNF");
    }
    // Eine unbekannte Bezeichnung lässt sich wieder wählen und behält ihre Maße.
    let (mut rig, _) = edited(|h| h.tap = own_thread(), Formulas::new());
    rig.pick_beside("Größe", "M12");
    assert_eq!(choice(&mut rig), "M12x1.75");
    rig.pick_beside("Größe", "M10 Werk");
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
    to(&mut rig, Clearance);
    rig.with(iso("M8"));
    to(&mut rig, Tapped);
    rig.pick_thread("M10", "M10x1");
    to(&mut rig, Simple);
    rig.set(FieldKey::Durchmesser, "10");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    rig.open();
    to(&mut rig, Clearance);
    rig.with(|f, _| {
        f.set_placement(HolePlacement::AtPoint {
            plane: PlaneBase::Standard(StandardPlane::XY),
            point: HolePoint::Free(DVec2::ZERO),
            edges: Vec::new(),
        });
    });
    assert_eq!(choice(&mut rig), "M1");
    to(&mut rig, Simple);
    to(&mut rig, Tapped);
    assert_eq!(choice(&mut rig), "M12x1.75");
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

/// Eine geänderte Schraube, auch nur ihre Passung, zeigt wieder die Normmaße.
#[test]
fn a_changed_screw_shows_the_standard_sizes() {
    let own = HoleShape::Counterbore {
        diameter: 21.0,
        depth: 7.0,
    };
    let (mut rig, _) = edited(
        |h| {
            h.tap = screw(Fastener::SocketHead, "M10", Fit::Normal);
            h.shape = own;
            h.diameter = 11.3;
        },
        Formulas::from([(FieldKey::SenkDurchmesser, "20+1".to_string())]),
    );
    assert_eq!((rig.feature().shape, rig.feature().diameter), (own, 11.3));
    rig.with(|f, s| {
        f.set_clearance(
            s,
            ClearanceStandard::Iso,
            Fastener::SocketHead,
            "M10",
            Fit::Loose,
        )
    });
    let spec = rig.with(|f, s| f.spec(s)).unwrap();
    assert_eq!(spec.feature.diameter, 12.0);
    let norm = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 10.6,
    };
    assert_eq!(spec.feature.shape, norm);
    assert!(spec.formulas.is_empty());
}

/// Eine nicht mehr lesbare Formel in einem grauen Feld sperrt das Übernehmen nicht.
#[test]
fn a_broken_formula_in_a_grey_field_does_not_block() {
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    param_n(s, "2");
    let mut feature = simple(placement(s, q));
    feature.tap = screw(Fastener::SocketHead, "M10", Fit::Normal);
    feature.diameter = 11.0;
    let formulas = Formulas::from([(FieldKey::Durchmesser, "22/n".to_string())]);
    let id = s.create_hole(HoleSpec { feature, formulas }).unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.st().edit_request = Some(id);
    rig.settle();
    // Der Parameter heißt bei offenem Fenster plötzlich anders.
    let p = rig.st().document.parameters()[0].id;
    let edit = ParamEdit {
        name: "m".into(),
        formula: "2".into(),
        unit: ParamUnit::Number,
        comment: String::new(),
    };
    rig.st().edit_parameter(p, edit).unwrap();
    rig.settle();
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let (_, h, formulas) = rig.last();
    assert_eq!((h.diameter, formulas), (11.0, Formulas::new()));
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

// ---- Startwerte aus dem Ausschnitt, zuletzt benutzte Werte, Esc (Angleich an Fusion) -----------

#[test]
fn start_size_follows_the_measured_rule() {
    for (visible, want) in [
        (121.7, 18.0),
        (243.4, 40.0),
        (12.17, 1.8),
        (0.6, 0.09),
        (1000.0, 150.0),
        (24000.0, 4000.0),
    ] {
        assert_eq!(start_size(visible), want, "{visible}");
    }
    // Ohne brauchbare Ansicht gilt die Vorgabe.
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-30] {
        assert_eq!(start_size(bad), DEFAULT_DIAMETER, "{bad}");
    }
    // Nie außerhalb des Zahlenbereichs.
    assert!(start_size(1e30) <= planora_feature::MAX_COORD_MM);
}

/// Stellt die Kamera so, dass die kleinere sichtbare Kante `mm` lang ist.
fn show_edge(rig: &mut Rig, mm: f32) {
    rig.settle();
    let cam = rig.st().camera_mut();
    cam.distance *= mm / cam.visible_extent();
    rig.settle();
    let now = rig.st().camera().visible_extent();
    assert!((now - mm).abs() < 1e-3 * mm, "{now}");
}

/// Tiefe und Durchmesser starten mit dem Wert aus dem Ausschnitt; die Senkung folgt mit dem
/// 1,1-Fachen, solange niemand sie anfasst.
#[test]
fn the_first_window_starts_from_the_visible_area() {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    show_edge(&mut rig, 121.7);
    rig.st().request_hole_dialog();
    rig.settle();
    let at = placement(rig.st(), q);
    rig.form().set_placement(at);
    assert_eq!(rig.text(FieldKey::Durchmesser), "18");
    assert_eq!(rig.text(FieldKey::Tiefe), "18");
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    assert_eq!(rig.feature().shape, bore(19.8, 1.0));
    rig.set(FieldKey::Durchmesser, "20");
    assert_eq!(rig.feature().shape, bore(22.0, 1.0));
    rig.press(Key::Escape);
    // Zoomen im offenen Fenster ändert nichts, erst das nächste Öffnen; Abbrechen merkt nichts.
    show_edge(&mut rig, 243.4);
    rig.st().request_hole_dialog();
    rig.settle();
    assert_eq!(rig.text(FieldKey::Durchmesser), "40");
    show_edge(&mut rig, 121.7);
    assert_eq!(rig.text(FieldKey::Durchmesser), "40");
    assert_eq!(rig.text(FieldKey::Tiefe), "40");
}

/// Die Werte nach OK gelten in allen Tabs, auch in später geöffneten; Abbrechen merkt nichts.
#[test]
fn the_last_values_count_in_every_tab() {
    let mut rig = Rig::placed();
    let other = rig.app.ws_mut().new_tab();
    rig.app.ws_mut().active = 0;
    rig.settle();
    rig.set(FieldKey::Durchmesser, "12");
    rig.set(FieldKey::Tiefe, "33");
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    assert_eq!(rig.feature().shape, bore(13.2, 1.0));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let late = rig.app.ws_mut().new_tab();
    for tab in [other, late] {
        rig.app.ws_mut().active = tab;
        show_edge(&mut rig, 121.7);
        rig.st().request_hole_dialog();
        rig.settle();
        assert_eq!(rig.text(FieldKey::Durchmesser), "12");
        assert_eq!(rig.text(FieldKey::Tiefe), "33");
        // Zuletzt benutzt gilt als angefasst: Die Senkung bleibt.
        rig.set(FieldKey::Durchmesser, "10");
        assert_eq!(rig.text(FieldKey::SenkDurchmesser), "13,2");
        rig.press(Key::Escape);
        rig.st().request_hole_dialog();
        rig.settle();
        assert_eq!(
            rig.text(FieldKey::Durchmesser),
            "12",
            "Abbrechen merkt nichts"
        );
        rig.press(Key::Escape);
    }
}

/// Ein ersetzter Stand (Version wiederhergestellt) vergisst die zuletzt benutzten Werte nicht.
#[test]
fn the_last_values_survive_a_replaced_state() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Durchmesser, "12");
    rig.press(Key::Enter);
    rig.tab().replace_state(AppState::new());
    rig.settle();
    rig.st().request_hole_dialog();
    rig.settle();
    assert_eq!(rig.text(FieldKey::Durchmesser), "12");
}

/// Esc schließt zuerst nur die offene Auswahlliste, erst das nächste Esc das Fenster.
#[test]
fn esc_closes_an_open_list_before_the_window() {
    let mut rig = Rig::placed();
    rig.click_text("Abstand");
    assert!(egui::Popup::is_any_open(&rig.ctx), "Liste offen");
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    assert!(!egui::Popup::is_any_open(&rig.ctx), "Liste zu");
    assert!(rig.tab().dialog.is_some(), "das Fenster bleibt");
    assert_eq!(rig.form().extent(), HoleExtentKind::Distance);
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
}

/// Der Startwert der Senkung gilt auch nach einem Einheitenwechsel als unberührt (Fund N1).
#[test]
fn an_untouched_free_sink_follows_the_fit_in_another_unit() {
    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Clearance);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    pick(&mut rig, Fastener::HexHead, "M7", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(8.36, 1.0));
    with_unit(DisplayUnit::Zoll, || {
        rig.settle();
        pick(&mut rig, Fastener::HexHead, "M7", Fit::Loose);
        let HoleShape::Counterbore { diameter, .. } = rig.feature().shape else {
            panic!("Senkung");
        };
        assert!((diameter - 8.8).abs() < 1e-3, "{diameter}");
    });
    // Zurück in mm folgt auch der in Zoll gerundete Wert.
    rig.settle();
    pick(&mut rig, Fastener::HexHead, "M7", Fit::Normal);
    assert_eq!(rig.feature().shape, bore(8.36, 1.0));
    // Ein eigenes Maß bleibt, auch in Zoll.
    rig.set(FieldKey::SenkDurchmesser, "30");
    with_unit(DisplayUnit::Zoll, || {
        rig.settle();
        pick(&mut rig, Fastener::HexHead, "M7", Fit::Loose);
        assert_eq!(rig.feature().shape, bore(30.0, 1.0));
    });
}

/// Ohne eigene Eingabe ergibt jede Wahl von Bohrungstyp und Gewinde eine gültige Bohrung, auch bei
/// sehr kleinem und großem Ausschnitt; die Senkung reicht nie tiefer als die Bohrung.
#[test]
fn untouched_start_values_always_make_a_valid_hole() {
    use HoleShapeKind::{Counterbore, Countersink};
    use HoleTapKind::*;
    let mut bad = Vec::new();
    for mm in [5.0, 7.0, 60.0] {
        for shape in [HoleShapeKind::Simple, Counterbore, Countersink] {
            for (tap, full) in [
                (Simple, true),
                (Clearance, true),
                (Tapped, true),
                (Tapped, false),
                (Tapered, true),
            ] {
                if shape == Counterbore && tap == Tapered {
                    continue;
                }
                let case = format!("{mm} mm, {shape:?}, {tap:?}, vollständig: {full}");
                let (w, q) = box_ws();
                let mut rig = Rig::new(w);
                show_edge(&mut rig, mm);
                rig.open();
                let at = placement(rig.st(), q);
                rig.form().set_placement(at);
                rig.with(|f, s| f.set_shape(s, shape));
                to(&mut rig, tap);
                rig.with(|f, _| f.set_full_length(full));
                rig.settle();
                let h = rig.feature();
                let HoleExtent::Distance(depth) = h.extent else {
                    panic!("{case}: {:?}", h.extent)
                };
                let sink = match h.shape {
                    HoleShape::Simple => 0.0,
                    HoleShape::Counterbore { depth, .. } => depth,
                    HoleShape::Countersink { diameter, angle } => {
                        let core = match &h.tap {
                            HoleTap::Tapped { thread, .. } => thread.dims.minor,
                            _ => h.diameter,
                        };
                        (diameter - core) / 2.0 / (angle / 2.0).to_radians().tan()
                    }
                };
                if tap != Tapered && sink >= depth {
                    bad.push(format!("{case}: Senkung {sink} bei Tiefe {depth}"));
                }
                rig.press(Key::Enter);
                if rig.tab().dialog.is_some() {
                    let error = rig.with(|f, s| f.error(s));
                    bad.push(format!("{case}: {error:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Unberührt folgen Senktiefe und Gewindelänge der Bohrungstiefe; angefasst bleiben sie stehen.
#[test]
fn untouched_depths_follow_the_hole_depth() {
    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    for (depth, sink) in [("0,8", "0,4"), ("1", "0,5"), ("1,5", "1"), ("20", "1")] {
        rig.set(FieldKey::Tiefe, depth);
        assert_eq!(rig.text(FieldKey::SenkTiefe), sink, "Tiefe {depth}");
    }
    rig.set(FieldKey::SenkTiefe, "2");
    rig.set(FieldKey::Tiefe, "1,5");
    assert_eq!(rig.text(FieldKey::SenkTiefe), "2", "angefasst");

    let mut rig = Rig::placed();
    to(&mut rig, HoleTapKind::Tapped);
    rig.with(|f, _| f.set_full_length(false));
    for (depth, length) in [("9", "9"), ("4", "4"), ("20", "10")] {
        rig.set(FieldKey::Tiefe, depth);
        assert_eq!(rig.text(FieldKey::GewindeLaenge), length, "Tiefe {depth}");
    }
    rig.set(FieldKey::GewindeLaenge, "6");
    rig.set(FieldKey::Tiefe, "4");
    assert_eq!(rig.text(FieldKey::GewindeLaenge), "6", "angefasst");
}

/// Der Durchgang gibt die Senktiefe vor: Eine unberührte Bohrungstiefe weicht ihr nach unten aus und
/// kommt danach zurück, eine angefasste bleibt.
#[test]
fn an_untouched_hole_depth_makes_room_for_the_screw_head() {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    show_edge(&mut rig, 5.0);
    rig.open();
    let at = placement(rig.st(), q);
    rig.form().set_placement(at);
    let start = rig.text(FieldKey::Tiefe);
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    to(&mut rig, HoleTapKind::Clearance);
    let h = rig.feature();
    let (HoleShape::Counterbore { depth: head, .. }, HoleExtent::Distance(depth)) =
        (&h.shape, &h.extent)
    else {
        panic!("{h:?}")
    };
    assert!((depth - 2.0 * head).abs() < 1e-9, "{depth} zu {head}");
    to(&mut rig, HoleTapKind::Simple);
    assert_eq!(rig.text(FieldKey::Tiefe), start);
    rig.set(FieldKey::Tiefe, "0,9");
    to(&mut rig, HoleTapKind::Clearance);
    assert_eq!(rig.text(FieldKey::Tiefe), "0,9", "angefasst");
}

/// Beim Bearbeiten und mit den zuletzt benutzten Werten gelten die benutzten Maße als angefasst.
#[test]
fn used_depths_stay_when_the_hole_gets_shallower() {
    let (mut rig, _) = edited(
        |h| {
            h.shape = bore(14.0, 1.0);
            h.extent = HoleExtent::Distance(20.0);
        },
        Formulas::default(),
    );
    rig.set(FieldKey::Tiefe, "0,8");
    assert_eq!(rig.text(FieldKey::SenkTiefe), "1", "gespeichert");

    let mut rig = Rig::placed();
    rig.with(|f, s| f.set_shape(s, HoleShapeKind::Counterbore));
    rig.settle();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    rig.open();
    rig.set(FieldKey::Tiefe, "0,8");
    assert_eq!(rig.text(FieldKey::SenkTiefe), "1", "zuletzt benutzt");
}

/// Bearbeiten merkt nichts: Das nächste neue Fenster beginnt mit den Werten der letzten neuen Bohrung.
#[test]
fn editing_a_hole_does_not_change_the_last_values() {
    let mut rig = Rig::placed();
    rig.set(FieldKey::Durchmesser, "12");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let (id, ..) = rig.last();
    rig.st().edit_request = Some(id);
    rig.settle();
    assert!(rig.tab().feature_dialog.is_some());
    rig.set(FieldKey::Durchmesser, "7");
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    assert_eq!(rig.last().1.diameter, 7.0);
    rig.open();
    assert_eq!(rig.text(FieldKey::Durchmesser), "12");
}

/// Ein beim Bearbeiten neu aufgenommener Körper zählt im Hinweis mit, denn seine späteren Schritte
/// hängen beim Übernehmen um (wie bei Extrudieren und Drehen).
#[test]
fn the_hint_counts_steps_of_a_newly_taken_body() {
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    let unten = quader(s, "Unten", -20.0, 20.0);
    let mut feature = simple(placement(s, q));
    feature.extent = HoleExtent::All;
    feature.participants = Participants::Fixed(vec![erster(q)]);
    let formulas = Formulas::default();
    let id = s.create_hole(HoleSpec { feature, formulas }).unwrap();
    let kind = FeatureKind::Move {
        body: erster(unten),
        delta: DVec3::new(100.0, 0.0, 0.0),
    };
    let later = s.document.add_feature("Verschieben", kind).unwrap();
    s.refresh();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.st().edit_request = Some(id);
    rig.settle();
    assert_eq!(rig.with(|f, s| f.later_steps(s)), 0);
    rig.with(|f, _| f.set_body_checked(erster(unten), true));
    assert_eq!(rig.with(|f, s| f.later_steps(s)), 1);
    rig.settle();
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.st().document.body_refs_of(later)[0].feature, id);
}

const ISO_THREADS: &str = "ISO metrisch (ISO 261, ISO 965)";
const CUSTOM_THREADS: &str = "Eigene Gewinde";

/// Ein eigenes Gewinde mit erfundenen Maßen; innen nur mit den Klassen `internal`.
fn custom(size: &str, designation: &str, nominal: f64, internal: &[&str]) -> CustomThread {
    let class = |name: &str, major: f64| CustomClass {
        name: name.into(),
        major,
        pitch_diameter: major - 1.3,
        minor: major - 2.5,
    };
    CustomThread {
        size: size.into(),
        designation: designation.into(),
        nominal,
        pitch: 2.0,
        external: vec![class("a", nominal - 0.1)],
        internal: internal.iter().map(|c| class(c, nominal + 0.1)).collect(),
    }
}

fn use_threads(rig: &mut Rig, list: Vec<CustomThread>) {
    let (library, faults) = ThreadLibrary::new(list);
    assert_eq!(faults, []);
    rig.st().thread_library = Arc::new(library);
}

fn tapped_with(rig: &mut Rig) -> ThreadSpec {
    match rig.feature().tap {
        HoleTap::Tapped { thread, .. } => thread,
        t => panic!("{t:?}"),
    }
}

/// Das Fenster nimmt eigene Gewinde aus der Bibliothek des Zustands; es liest sie beim Öffnen.
#[test]
fn custom_threads_can_be_chosen() {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    use_threads(
        &mut rig,
        vec![
            custom("12", "Test 12 Bolzen", 12.0, &[]),
            custom("12", "Test 12x2", 12.0, &["A", "B"]),
            custom("14", "Test 14 Bolzen", 14.0, &[]),
            custom("30", "Test 30x2", 30.0, &["B"]),
        ],
    );
    let at = placement(rig.st(), q);
    rig.open();
    rig.form().set_placement(at);
    rig.with(|f, s| f.set_value(s, FieldKey::Durchmesser, 11.8));
    to(&mut rig, HoleTapKind::Tapped);
    assert_eq!(tapped_with(&mut rig).designation, "M14x2");
    // Nennmaß 14: Dafür gibt es innen nichts, am nächsten liegt 12.
    rig.choose(ISO_THREADS, CUSTOM_THREADS);
    let t = tapped_with(&mut rig);
    assert_eq!(t.standard, ThreadStandard::Custom);
    assert_eq!(
        (t.designation.as_str(), t.class.as_str()),
        ("Test 12x2", "A")
    );
    assert_eq!(t.dims.minor, 12.0 + 0.1 - 2.5);
    rig.choose("A", "B");
    assert_eq!(tapped_with(&mut rig).class, "B");
    // Die Liste nennt nur Größen mit Innengewinde.
    // (Eine „14“ kann schon als Tiefe dastehen: Sie folgt dem Ausschnitt der Ansicht.)
    let fourteens = |seen: &[Seen]| seen.iter().filter(|s| s.text == "14").count();
    let before = fourteens(&rig.settle());
    rig.click_text("12");
    let seen = rig.frame(vec![]);
    assert!(has(&seen, "30"), "{}", all(&seen));
    assert_eq!(fourteens(&seen), before, "{}", all(&seen));
    rig.click_text("30");
    rig.settle();
    let t = tapped_with(&mut rig);
    assert_eq!(
        (t.designation.as_str(), t.class.as_str()),
        ("Test 30x2", "B")
    );
    // Zurück zur Norm und wieder her: Jede Norm behält ihre Wahl.
    rig.choose(CUSTOM_THREADS, ISO_THREADS);
    assert_eq!(tapped_with(&mut rig).designation, "M14x2");
    rig.choose(ISO_THREADS, CUSTOM_THREADS);
    assert_eq!(tapped_with(&mut rig).designation, "Test 30x2");
}

/// Ohne eigenes Innengewinde hat die Bohrung nichts zu bieten: Die Familie fehlt in der Liste.
#[test]
fn custom_threads_without_an_internal_class_are_not_offered() {
    for list in [vec![], vec![custom("12", "Test 12 Bolzen", 12.0, &[])]] {
        let (w, q) = box_ws();
        let mut rig = Rig::new(w);
        use_threads(&mut rig, list);
        let at = placement(rig.st(), q);
        rig.open();
        rig.form().set_placement(at);
        to(&mut rig, HoleTapKind::Tapped);
        rig.click_text(ISO_THREADS);
        let seen = rig.frame(vec![]);
        assert!(has(&seen, "Rohrgewinde G (ISO 228-1)"), "{}", all(&seen));
        assert!(!has(&seen, CUSTOM_THREADS), "{}", all(&seen));
    }
}

/// Ein gespeichertes eigenes Gewinde bleibt mit seinen Maßen, auch wenn es die Bibliothek auf
/// diesem Rechner nicht hat.
#[test]
fn a_stored_custom_thread_stays_without_the_library() {
    use HoleTapKind::*;
    let tap = HoleTap::Tapped {
        thread: ThreadSpec {
            standard: ThreadStandard::Custom,
            designation: "Test 12x2".into(),
            class: "A".into(),
            right_handed: false,
            dims: ThreadDims {
                major: 12.1,
                pitch_diameter: 10.8,
                minor: 9.6,
                pitch: 2.0,
            },
        },
        range: None,
        modeled: false,
    };
    let (mut rig, _) = edited(|h| h.tap = tap.clone(), Formulas::new());
    assert_eq!(rig.feature().tap, tap);
    for k in [Clearance, Tapered] {
        to(&mut rig, k);
        to(&mut rig, Tapped);
        assert_eq!(rig.feature().tap, tap);
    }
    rig.choose(CUSTOM_THREADS, ISO_THREADS);
    assert_eq!(tapped_with(&mut rig).designation, "M12x1.75");
    rig.choose(ISO_THREADS, CUSTOM_THREADS);
    assert_eq!(rig.feature().tap, tap);
}

/// Über „Einfach“ zurück: Der Durchmesser ist das Kernmaß des eigenen Gewindes und führt wieder
/// dorthin, auch wenn die erste Bezeichnung der Größe kein Innengewinde hat.
#[test]
fn a_custom_thread_survives_simple() {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    use_threads(
        &mut rig,
        vec![
            custom("12", "Test 12 Bolzen", 12.0, &[]),
            custom("12", "Test 12x2", 12.0, &["A", "B"]),
            custom("30", "Test 30x2", 30.0, &["B", "A"]),
        ],
    );
    let at = placement(rig.st(), q);
    rig.open();
    rig.form().set_placement(at);
    to(&mut rig, HoleTapKind::Tapped);
    rig.choose(ISO_THREADS, CUSTOM_THREADS);
    rig.pick_beside("Größe", "12");
    assert_eq!(tapped_with(&mut rig).designation, "Test 12x2");
    to(&mut rig, HoleTapKind::Simple);
    assert_eq!(rig.feature().diameter, 9.6);
    to(&mut rig, HoleTapKind::Tapped);
    assert_eq!(tapped_with(&mut rig).designation, "Test 12x2");
}

/// Bohrt ein Schritt nur einen Teil der Körper, sagt das Fenster es schon vor dem Übernehmen; der
/// Schritt trägt danach dieselbe Warnung.
#[test]
fn an_incomplete_hole_is_announced_before_creating_it() {
    let mut rig = Rig::placed();
    let text = tr!("hole-warning-partial", n = 1);
    let seen = rig.settle();
    assert!(!has(&seen, &text), "{}", all(&seen));
    // Die Bohrung (Ø 10) ließe vom Zylinder unter dem Quader nur eine Sichel von 0,02 mm stehen.
    let hole = rig.feature();
    let doc = &rig.st().document;
    let visible: Vec<BodyRef> = doc.visible_bodies().iter().map(|v| v.body).collect();
    let at = planora_feature::hole_axes(doc, &hole, &visible).unwrap()[0].origin;
    let kind = FeatureKind::Cylinder {
        radius: 5.01,
        height: 40.0,
        origin: DVec3::new(at.x - 0.01, at.y, -40.0),
    };
    rig.st().document.add_feature("Zylinder", kind).unwrap();
    rig.st().refresh();
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    let seen = rig.settle();
    let warning = |rig: &mut Rig| {
        let pv = rig.st().extrude_preview.as_ref().unwrap();
        pv.warning().map(str::to_string)
    };
    assert_eq!(warning(&mut rig), Some(text.clone()));
    assert!(has(&seen, &text), "{}", all(&seen));
    // Ohne den Zylinder darunter ist sie wieder weg.
    rig.with(|f, _| f.set_extent(HoleExtentKind::Distance));
    let seen = rig.settle();
    assert_eq!(warning(&mut rig), None);
    assert!(!has(&seen, &text));
    rig.with(|f, _| f.set_extent(HoleExtentKind::All));
    rig.settle();
    rig.press(Key::Enter);
    let (id, ..) = rig.last();
    let created = rig.st().document.feature(id).unwrap();
    assert_eq!(created.warning(), Some(text.as_str()));
}
