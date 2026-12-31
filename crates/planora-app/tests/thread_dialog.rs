//! Fenster „Gewinde“ (TP 11 Etappe 2, Task 7): Wahl der Flächen, Vorschlag, Teillänge, Warnung,
//! „Größe speichern“, eigene Gewinde, ein Rückgängig-Schritt, Bearbeiten. Eigene Gewinde liegen
//! hier nur in Temp-Ordnern.

mod common;

use common::window_rig::*;
use egui::{Event, Key};
use planora_app::app;
use planora_app::browser;
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_preview::PreviewSpec;
use planora_app::face_edit_step::FaceStep;
use planora_app::feedback::SystemOpen;
use planora_app::keymap::Action;
use planora_app::plane_dialog::PlaneClick;
use planora_app::selection::SelectMode;
use planora_app::state::*;
use planora_app::thread_dialog::ThreadForm;
use planora_app::workspace::{DocTab, Workspace};
use planora_feature::planes::PointRef;
use planora_feature::thread_library::{CustomClass, CustomThread, ThreadLibrary, ThreadStandard};
use planora_feature::{
    BodyRef, BodyScale, FeatureId, FeatureKind, FeatureStatus, FieldKey, ParamEdit, ParamUnit,
    ScaleFactors, ThreadEnd, ThreadFeature, ThreadPart,
};
use planora_i18n::{DisplayUnit, with_unit};
use planora_kernel::{BoolOp, Face, Id, Surface};
use planora_math::DVec3;
use planora_project::docstore::LockMode;
use planora_render::{FaceRef, Pick};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const TITLE: &str = "Gewinde";
const L: FieldKey = FieldKey::GewindeLaenge;
const V: FieldKey = FieldKey::GewindeVersatz;
const NOT_CYLINDER: &str = "Ein Gewinde geht nur an zylindrischen Flächen.";
const MIXED: &str = "Die gewählten Flächen passen nicht zusammen.";

trait ThreadRig {
    fn form(&mut self) -> &mut ThreadForm;
    fn step(&mut self) -> (FeatureId, ThreadFeature);
    fn thread_name(&mut self) -> (String, String);
    fn pick_at(&mut self, face: Id<Face>, at: DVec3);
    fn ok(&mut self);
}

fn form_of(tab: &mut DocTab) -> &mut ThreadForm {
    if let Some(CreateDialog::Thread(f)) = tab.dialog.as_mut() {
        return f;
    }
    let d = tab.feature_dialog.as_mut().expect("Fenster offen");
    d.thread_form_mut().expect("Gewinde")
}

impl ThreadRig for Rig {
    fn form(&mut self) -> &mut ThreadForm {
        form_of(self.tab())
    }

    fn step(&mut self) -> (FeatureId, ThreadFeature) {
        let f = self.st().document.features().last().unwrap().clone();
        assert_eq!(f.status, FeatureStatus::Ok);
        match f.kind {
            FeatureKind::Thread(t) => (f.id, *t),
            k => panic!("{k:?}"),
        }
    }

    fn thread_name(&mut self) -> (String, String) {
        let t = self.form().thread().expect("Gewinde aus der Bibliothek");
        (t.designation, t.class)
    }

    /// Klick auf `face` des ersten Körpers an der Stelle `at`.
    fn pick_at(&mut self, face: Id<Face>, at: DVec3) {
        let pick = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        pick.clicked = Some(PlaneClick::View(Pick::Face(FaceRef { body: 0, face })));
        pick.hit = Some(at);
        self.settle();
    }

    fn ok(&mut self) {
        wait_ready(self);
        self.press(Key::Enter);
    }
}

fn add(s: &mut AppState, kind: FeatureKind) -> BodyRef {
    let feature = s.document.add_feature("Körper", kind).unwrap();
    s.refresh();
    BodyRef { feature, index: 0 }
}

fn cylinder(s: &mut AppState, diameter: f64, height: f64, z: f64) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height,
        origin: DVec3::new(0.0, 0.0, z),
    };
    add(s, kind)
}

/// Rohr Ø `outer` × 30 mit Durchgangsloch Ø `inner`.
fn tube(s: &mut AppState, outer: f64, inner: f64) {
    let target = cylinder(s, outer, 30.0, 0.0);
    let tool = cylinder(s, inner, 50.0, -10.0);
    let op = BoolOp::Difference;
    add(s, FeatureKind::Boolean { target, tool, op });
}

/// Die Zylinderfläche Ø `diameter` des Körpers `body`.
fn round(s: &AppState, body: usize, diameter: f64) -> Id<Face> {
    let faces = &s.bodies[body].solid.faces;
    let fits = |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if (2.0 * radius - diameter).abs() < 1e-6);
    faces.iter().find(|(_, f)| fits(f)).expect("Zylinder").0
}

fn rig_with(build: impl FnOnce(&mut AppState)) -> Rig {
    let mut w = ws();
    build(&mut w.active_tab_mut().state);
    w.active_tab_mut().state.set_selection(None);
    w.active_tab_mut().state.selected_body = None;
    w.observe_history(false);
    Rig::new(w)
}

fn open(rig: &mut Rig) {
    run_action(rig, Action::Thread);
}

/// Bolzen Ø `diameter` × 30 mit offenem Fenster und gewählter Mantelfläche.
fn bolt(diameter: f64) -> Rig {
    let mut rig = rig_with(|s| {
        cylinder(s, diameter, 30.0, 0.0);
    });
    open(&mut rig);
    let side = round(rig.st(), 0, diameter);
    rig.pick(0, side);
    rig
}

fn edit(rig: &mut Rig) -> FeatureId {
    let id = rig.step().0;
    browser::open_editor(rig.st(), id);
    rig.settle();
    id
}

fn names(designation: &str, class: &str) -> (String, String) {
    (designation.to_string(), class.to_string())
}

fn has_part(seen: &[Seen], text: &str) -> bool {
    seen.iter().any(|s| s.text.contains(text))
}

// ---- Wahl und Vorschlag ---------------------------------------------------------------------

#[test]
fn fields_in_order_with_defaults() {
    let mut rig = bolt(10.0);
    let seen = rig.settle();
    let order = [
        "Flächen",
        "Modelliert",
        "Volle Länge",
        "Gewindetyp",
        "Eigene Gewinde …",
        "Größe",
        "Bezeichnung",
        "Klasse",
        "Richtung",
        "Größe speichern",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.is_sorted(), "{tops:?}");
    for hidden in ["Länge", "Versatz", "Ende umkehren"] {
        assert!(!has(&seen, hidden), "{hidden} nur bei Teillänge");
    }
    let f = rig.form();
    assert!(!f.remember());
    assert!(f.thread().unwrap().right_handed);
    f.set_full(false);
    let seen = rig.settle();
    let order = [
        "Volle Länge",
        "Länge",
        "Versatz",
        "Ende umkehren",
        "Gewindetyp",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.is_sorted(), "{tops:?}");
}

#[test]
fn a_preselected_cylinder_fills_the_form() {
    for (outer, inner, chosen, want, internal) in [
        (10.0, 4.0, 10.0, names("M10x1.5", "6g"), false),
        (20.0, 8.5, 8.5, names("M8x1.25", "6H"), true),
    ] {
        let mut rig = rig_with(|s| tube(s, outer, inner));
        let side = round(rig.st(), 0, chosen);
        let top = face(rig.st(), 0, DVec3::Z);
        let faces = [top, side].map(|face| Pick::Face(FaceRef { body: 0, face }));
        rig.st().apply_selection(&faces, SelectMode::Replace);
        open(&mut rig);
        assert_eq!(rig.form().pick_count(), 1, "die Ebene bleibt weg");
        assert_eq!((rig.thread_name(), rig.form().internal()), (want, internal));
        assert_eq!(rig.form().end(), ThreadEnd::Low);
        wait_ready(&mut rig);
        let pv = rig.st().extrude_preview.as_ref().expect("Vorschau");
        assert_eq!(pv.error(), None);
        assert!(pv.result_triangles() > 0);
        assert_eq!(pv.threads().expect("Gewindelinien").lines.len(), 1);
        assert!(!pv.marks().is_empty(), "gewählte Fläche hervorgehoben");
    }
}

#[test]
fn only_cylinders_can_be_picked() {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 30.0, 0.0);
        let origin = DVec3::new(50.0, 0.0, 0.0);
        add(
            s,
            FeatureKind::Sphere {
                radius: 8.0,
                origin,
            },
        );
        let origin = DVec3::new(100.0, 0.0, 0.0);
        let (radius, height) = (8.0, 20.0);
        add(
            s,
            FeatureKind::Cone {
                radius,
                height,
                origin,
            },
        );
    });
    open(&mut rig);
    let before = rig.form().picks();
    let plane = face(rig.st(), 0, DVec3::Z);
    let mut wrong = vec![(0, plane)];
    for body in [1, 2] {
        let faces = &rig.st().bodies[body].solid.faces;
        let odd = |f: &Face| matches!(f.surface, Surface::Sphere { .. } | Surface::Cone { .. });
        wrong.push((body, faces.iter().find(|(_, f)| odd(f)).unwrap().0));
    }
    for (body, face) in wrong {
        rig.pick(body, face);
        assert_eq!(rig.form().picks(), before);
        assert!(has(&rig.settle(), NOT_CYLINDER));
    }
}

/// Ein ungleich gestreckter Bolzen oder Kegel (TP 9) ist kein Zylinder: Seine Mantelfläche lässt sich
/// nicht wählen, die eines einheitlich skalierten schon.
#[test]
fn oval_faces_cannot_be_picked() {
    let mut rig = rig_with(|s| {
        let scaled = |s: &mut AppState, r: BodyRef, factors| {
            let kind = FeatureKind::ScaleBodies(BodyScale {
                bodies: vec![r],
                point: PointRef::Origin,
                factors,
            });
            add(s, kind);
        };
        let round = cylinder(s, 5.0, 15.0, 0.0);
        scaled(s, round, ScaleFactors::Uniform(2.0));
        let oval = cylinder(s, 10.0, 30.0, 50.0);
        scaled(s, oval, ScaleFactors::Axes(DVec3::new(2.0, 1.0, 1.0)));
        let cone = FeatureKind::Cone {
            radius: 8.0,
            height: 20.0,
            origin: DVec3::new(100.0, 0.0, 0.0),
        };
        let cone = add(s, cone);
        scaled(s, cone, ScaleFactors::Axes(DVec3::new(1.0, 2.0, 1.0)));
    });
    open(&mut rig);
    let mut found = [0; 3];
    for (body, found) in found.iter_mut().enumerate() {
        let faces = &rig.st().bodies[body].solid.faces;
        let side = |f: &Face| !matches!(f.surface, Surface::Plane { .. });
        let sides: Vec<_> = faces.iter().filter(|(_, f)| side(f)).map(|x| x.0).collect();
        *found = sides.len();
        let before = rig.form().picks();
        for face in sides {
            rig.pick(body, face);
            if body == 0 {
                assert_ne!(rig.form().picks(), before);
            } else {
                assert_eq!(rig.form().picks(), before);
                assert!(has(&rig.settle(), NOT_CYLINDER));
            }
        }
    }
    assert!(found.iter().all(|n| *n > 0), "{found:?}");
}

/// G3: Die erste Fläche legt die Seite fest, erst eine leere Liste gibt sie wieder frei.
#[test]
fn the_first_face_fixes_the_side() {
    let mut rig = rig_with(|s| tube(s, 20.0, 8.5));
    open(&mut rig);
    let (outer, inner) = (round(rig.st(), 0, 20.0), round(rig.st(), 0, 8.5));
    rig.pick(0, outer);
    assert_eq!(rig.thread_name(), names("M20x2.5", "6g"));
    rig.pick(0, inner);
    assert_eq!((rig.form().pick_count(), rig.form().internal()), (1, false));
    assert!(has_part(&rig.settle(), MIXED));
    rig.pick(0, outer);
    assert_eq!(rig.form().pick_count(), 0, "zweiter Klick nimmt sie heraus");
    rig.pick(0, inner);
    assert_eq!((rig.form().pick_count(), rig.form().internal()), (1, true));
    assert_eq!(rig.thread_name(), names("M8x1.25", "6H"));
}

/// Eine selbst gewählte Größe bleibt bei einer anderen Fläche, die Klasse folgt der Seite.
#[test]
fn a_chosen_size_stays_on_the_other_side() {
    let mut rig = rig_with(|s| tube(s, 20.0, 8.5));
    open(&mut rig);
    let (outer, inner) = (round(rig.st(), 0, 20.0), round(rig.st(), 0, 8.5));
    rig.pick(0, outer);
    rig.choose(TITLE, "M20x2.5", "M20x2");
    assert_eq!(rig.thread_name(), names("M20x2", "6g"));
    rig.pick(0, outer);
    rig.pick(0, inner);
    assert_eq!(rig.thread_name(), names("M20x2", "6H"));
}

/// Gibt es das gemerkte Gewinde auf dieser Seite nicht, ist der Ersatz nur ein Vorschlag: Die
/// nächste Fläche bekommt ihren eigenen.
#[test]
fn a_replacement_still_follows_the_face() {
    let mut rig = rig_with(|s| {
        tube(s, 30.0, 8.5);
        cylinder(s, 10.0, 30.0, 40.0);
        cylinder(s, 20.0, 30.0, 80.0);
    });
    rig.st().thread_library = library(vec![custom("Test innen", &[], &["a"])]);
    open(&mut rig);
    let inner = round(rig.st(), 0, 8.5);
    rig.pick(0, inner);
    rig.form().set_standard(ThreadStandard::Custom);
    rig.form().set_remember(true);
    rig.ok();
    open(&mut rig);
    let (small, large) = (round(rig.st(), 1, 10.0), round(rig.st(), 2, 20.0));
    rig.pick(1, small);
    assert_eq!(rig.thread_name(), names("M10x1.5", "6g"));
    rig.pick(1, small);
    rig.pick(2, large);
    assert_eq!(rig.thread_name(), names("M20x2.5", "6g"));
    // Selbst gewählt gilt ab da wieder.
    rig.form().set_size("M12");
    rig.pick(2, large);
    rig.pick(1, small);
    assert_eq!(rig.thread_name(), names("M12x1.75", "6g"));
}

#[test]
fn a_half_cylinder_can_be_picked() {
    // Halber Zylinder: Bolzen, von dem ein Quader die Hälfte abschneidet.
    let mut rig = rig_with(|s| {
        let target = cylinder(s, 10.0, 30.0, 0.0);
        let kind = FeatureKind::Box {
            size: DVec3::new(20.0, 40.0, 60.0),
            origin: DVec3::new(0.0, -20.0, -10.0),
        };
        let tool = add(s, kind);
        let op = BoolOp::Difference;
        add(s, FeatureKind::Boolean { target, tool, op });
    });
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.ok();
    assert_eq!(rig.step().1.thread.designation, "M10x1.5");
}

#[test]
fn changing_the_standard_keeps_the_diameter_choice() {
    let mut rig = bolt(10.0);
    rig.choose(
        TITLE,
        "ISO metrisch (ISO 261, ISO 965)",
        "Unified (UNC, UNF, UNEF; ASME B1.1)",
    );
    assert_eq!(rig.form().size(), "3/8");
    assert_eq!(rig.thread_name(), names("3/8-16 UNC", "2A"));
    rig.ok();
    assert_eq!(rig.step().1.thread.standard, ThreadStandard::Unified);
}

/// Die lange Größenliste klappt bei der gewählten Größe auf, nicht bei M1. Danach rollt sie frei.
#[test]
fn the_size_list_opens_at_the_chosen_size() {
    let mut rig = bolt(10.0);
    let entries = |seen: &[Seen], text: &str| seen.iter().filter(|s| s.text == text).count();
    rig.click_text(TITLE, "M10");
    let seen = rig.settle();
    // Einmal im Feld, einmal in der Liste.
    assert_eq!(entries(&seen, "M10"), 2, "{}", all(&seen));
    assert!(has(&seen, "M9") && has(&seen, "M11") && !has(&seen, "M1"));

    let list = label_of(&seen, "M9").center();
    rig.frame(vec![Event::PointerMoved(list)]);
    for _ in 0..40 {
        rig.frame(vec![common::wheel_event(60.0)]);
    }
    let seen = rig.settle();
    assert!(has(&seen, "M1"), "{}", all(&seen));
    assert_eq!(entries(&seen, "M10"), 1);
}

/// Die Norm allein legt keine Größe fest: Die Fläche bestimmt sie noch.
#[test]
fn a_standard_chosen_first_still_follows_the_face() {
    let mut rig = rig_with(|s| {
        cylinder(s, 19.0, 30.0, 0.0);
    });
    open(&mut rig);
    rig.form().set_standard(ThreadStandard::Unified);
    let side = round(rig.st(), 0, 19.0);
    rig.pick(0, side);
    assert_eq!(rig.form().size(), "3/4");
}

// ---- Modelliert -----------------------------------------------------------------------------

/// Kurzer Bolzen Ø 10 mit vier Gängen, sonst wie [`bolt`].
fn low_bolt() -> Rig {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 6.0, 0.0);
    });
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig
}

/// Wie viele Flankenflächen eines modellierten Gewindes der Körper `body` hat.
fn flanks(s: &AppState, body: usize) -> usize {
    let faces = s.bodies[body].solid.faces.iter();
    faces
        .filter(|(_, f)| {
            let tag = f.tag.as_ref();
            tag.is_some_and(|t| t.role.starts_with("gewinde:flanke"))
        })
        .count()
}

#[test]
fn modeled_is_off_and_can_be_switched() {
    let mut rig = low_bolt();
    rig.ok();
    assert!(!rig.step().1.modeled, "ab Werk aus");
    assert_eq!(flanks(rig.st(), 0), 0);

    let mut rig = low_bolt();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.click_text(TITLE, "Modelliert");
    rig.ok();
    assert!(rig.tab().dialog.is_none());
    assert!(rig.step().1.modeled);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert!(flanks(rig.st(), 0) > 0);
    // Eine kosmetische Linie gibt es dann nicht.
    assert!(planora_app::thread_strokes::thread_lines(&rig.st().document).is_empty());

    // Unverändert übernehmen behält die Gänge und ergibt keinen Schritt.
    let id = edit(&mut rig);
    rig.ok();
    assert!(rig.tab().feature_dialog.is_none());
    let (same, step) = rig.step();
    assert!(same == id && step.modeled);
    assert!(flanks(rig.st(), 0) > 0);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);

    // Das Fenster zeigt den Haken: Ein Klick nimmt ihn weg.
    edit(&mut rig);
    rig.click_text("„Gewinde 1“ bearbeiten", "Modelliert");
    rig.ok();
    assert!(!rig.step().1.modeled);
    assert_eq!(flanks(rig.st(), 0), 0);
    assert_eq!(rig.tab().history().undo_len(), steps + 2);
    run_action(&mut rig, Action::Undo);
    assert!(rig.step().1.modeled && flanks(rig.st(), 0) > 0);
    run_action(&mut rig, Action::Undo);
    assert!(rig.st().document.snapshot().same_content(&before));
}

#[test]
fn escape_after_modeled_leaves_nothing() {
    let mut rig = low_bolt();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.click_text(TITLE, "Modelliert");
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    // Auch beim Bearbeiten.
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.click_text(TITLE, "Modelliert");
    rig.ok();
    let (before, steps) = (rig.st().document.snapshot(), rig.tab().history().undo_len());
    edit(&mut rig);
    rig.click_text("„Gewinde 1“ bearbeiten", "Modelliert");
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert!(rig.step().1.modeled && flanks(rig.st(), 0) > 0);
}

/// Die Gänge der Vorschau rechnet ein Auftrag im Hintergrund; neue Eingaben brechen ihn ab, und nur
/// die letzten erscheinen.
#[test]
fn preview_shows_the_turns_in_the_background() {
    let mut rig = low_bolt();
    rig.click_text(TITLE, "Modelliert");
    wait_ready(&mut rig);
    let top = |rig: &mut Rig| {
        let pv = rig.st().extrude_preview.as_ref().unwrap();
        assert!(pv.threads().is_none_or(|t| t.lines.is_empty()));
        let seams = pv.result().iter().flat_map(|m| &m.seam_lines);
        let points = seams.flat_map(|l| &l.points);
        points.map(|p| p.z).fold(f64::NEG_INFINITY, f64::max)
    };
    let full = top(&mut rig);
    assert!(full > 5.0, "Gänge bis oben: {full}");

    rig.form().set_full(false);
    rig.form().set_text(L, "5");
    rig.frame(vec![]);
    assert!(planora_app::extrude_preview::busy(rig.st()), "läuft noch");
    // Ein Auftrag, der bis zum Abbruch rechnet, steht für den langen.
    let (stopped, seen) = std::sync::mpsc::channel();
    let pv = rig.st().extrude_preview.as_mut().unwrap();
    let key = pv.key().expect("Wunsch").clone();
    pv.request_with(key, planora_feature::BodyOp::Cut, move |p| {
        while !p.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        stopped.send(()).unwrap();
        Err("abgebrochen".to_string())
    });
    rig.form().set_text(L, "3");
    rig.frame(vec![]);
    let limit = std::time::Duration::from_secs(20);
    seen.recv_timeout(limit).expect("abgebrochen");
    assert!(rig.st().extrude_preview.as_ref().unwrap().live_jobs() <= 1);
    wait_ready(&mut rig);
    let short = top(&mut rig);
    assert!(short > 2.0 && short <= 3.0 + 1e-6, "{short}");
    assert_eq!(rig.st().document.features().len(), 1, "nur Vorschau");
}

/// Der Kernel lehnt mehr als 200 Gänge ab; sein Grund steht im Fenster, und nichts entsteht.
#[test]
fn a_refused_modeled_thread_names_its_reason() {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 310.0, 0.0);
    });
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.click_text(TITLE, "Modelliert");
    wait_ready(&mut rig);
    let seen = rig.settle();
    let advice = "Kürze das Gewinde oder wähle eine größere Steigung.";
    assert!(has_part(&seen, advice), "{}", all(&seen));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 1);
}

/// Bearbeitet das modellierte Gewinde auf 3 mm Teillänge, wartet auf die Vorschau und liefert deren
/// Eingaben samt dem Schritt.
fn shortened(rig: &mut Rig) -> (FeatureId, FaceStep) {
    rig.click_text(TITLE, "Modelliert");
    rig.ok();
    let id = edit(rig);
    rig.form().set_full(false);
    rig.form().set_text(L, "3");
    wait_ready(rig);
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    match &pv.key().expect("Wunsch").spec {
        PreviewSpec::Faces(step) => (id, step.clone()),
        other => panic!("{other:?}"),
    }
}

/// Ersetzt das Ergebnis der Vorschau durch `error`, zu denselben Eingaben.
fn preview_says(rig: &mut Rig, error: &str) {
    let error = error.to_string();
    let mut pv = rig.st().extrude_preview.take().unwrap();
    let key = pv.key().expect("Wunsch").clone();
    pv.request_with(key, planora_feature::BodyOp::Join, move |_| Err(error));
    while pv.busy() {
        pv.tick(rig.st(), false);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    rig.st().extrude_preview = Some(pv);
}

/// Übernehmen rechnet nicht noch einmal, was die Vorschau zu denselben Eingaben schon weiß.
#[test]
fn applying_uses_the_finished_preview() {
    use planora_math::nurbs::evaluations;
    // Auswertungen beim Übernehmen und, zum Vergleich, einer Rechnung des Schritts auf einer Kopie.
    let work = |preview: bool| {
        let mut rig = low_bolt();
        let (id, step) = shortened(&mut rig);
        let mut copy = rig.st().document.clone();
        let (kind, formulas) = (step.kind.clone(), step.formulas.clone());
        let before = evaluations();
        copy.update_with_formulas(id, |k| *k = kind, formulas)
            .unwrap();
        // Im Fenster steht der Marker vor dem Schritt; erst dahinter wird er gerechnet.
        copy.set_marker(copy.index_of(id).unwrap() + 1).unwrap();
        let once = evaluations() - before;
        if !preview {
            rig.st().extrude_preview = None;
        }
        let before = evaluations();
        rig.st().apply_face_step_edit(id, step, &[]).unwrap();
        let used = evaluations() - before;
        assert!(rig.step().1.part.is_some() && flanks(rig.st(), 0) > 0);
        (used, once)
    };
    let ((with, once), (without, _)) = (work(true), work(false));
    assert!(
        once > 0 && with + once <= without,
        "{with} + {once} statt {without}"
    );
}

/// Was die Vorschau ablehnt, wird mit ihrem Grund nicht übernommen.
#[test]
fn applying_reports_the_reason_of_the_preview() {
    let mut rig = low_bolt();
    let (id, step) = shortened(&mut rig);
    let before = rig.st().document.snapshot();
    preview_says(&mut rig, "Grund der Vorschau");
    let refused = rig.st().apply_face_step_edit(id, step, &[]);
    assert_eq!(refused.unwrap_err(), "Grund der Vorschau");
    assert!(rig.st().document.snapshot().same_content(&before));
}

/// Andere Eingaben und neu gewählte Körper kennt die Vorschau nicht: Dann rechnet das Übernehmen
/// selbst.
#[test]
fn applying_ignores_a_preview_of_something_else() {
    for other_length in [true, false] {
        let mut rig = low_bolt();
        let (id, mut step) = shortened(&mut rig);
        preview_says(&mut rig, "Grund der Vorschau");
        let mut repicked = Vec::new();
        if other_length {
            let FeatureKind::Thread(t) = &mut step.kind else {
                panic!("Gewinde")
            };
            t.part.as_mut().unwrap().length = 4.0;
            step.formulas = Default::default();
        } else {
            repicked.push(rig.st().bodies[0].source);
        }
        rig.st().apply_face_step_edit(id, step, &repicked).unwrap();
        assert!(flanks(rig.st(), 0) > 0);
    }
}

/// Ein anderer Modellstand und eine Vorschau, die noch läuft, zählen auch nicht.
#[test]
fn applying_ignores_a_preview_of_another_model_or_still_running() {
    for running in [true, false] {
        let mut rig = low_bolt();
        let (id, step) = shortened(&mut rig);
        preview_says(&mut rig, "Grund der Vorschau");
        if running {
            let pv = rig.st().extrude_preview.as_mut().unwrap();
            let key = pv.key().expect("Wunsch").clone();
            pv.request_with(key, planora_feature::BodyOp::Join, |progress| {
                while !progress.is_cancelled() {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err("abgebrochen".into())
            });
            assert!(pv.busy());
        } else {
            let before = rig.st().document.model_edit_count();
            rig.st().document.add_parameter_default().unwrap();
            assert_ne!(rig.st().document.model_edit_count(), before);
        }
        rig.st().apply_face_step_edit(id, step, &[]).unwrap();
        assert!(flanks(rig.st(), 0) > 0);
    }
}

#[test]
fn a_copied_body_keeps_the_turns() {
    let mut rig = low_bolt();
    rig.click_text(TITLE, "Modelliert");
    rig.ok();
    let s = rig.st();
    let turns = flanks(s, 0);
    s.select_single_body(Some(0));
    assert_eq!(s.copy_bodies(), 1);
    assert_eq!(s.paste_bodies().unwrap().len(), 1);
    assert_eq!(s.bodies.len(), 2);
    assert!(turns > 0);
    assert_eq!(flanks(s, 1), turns);
    let seams = |i: usize| s.bodies[i].mesh.seam_lines.len();
    assert!(seams(0) > 0 && seams(1) == seams(0));
}

// ---- Länge und Versatz ----------------------------------------------------------------------

#[test]
fn a_part_starts_with_the_whole_face() {
    let mut rig = bolt(10.0);
    rig.click_text(TITLE, "Volle Länge");
    assert_eq!(rig.form().text(L), Some("30"));
    assert_eq!(rig.form().text(V), Some("0"));
    rig.ok();
    let part = ThreadPart {
        end: ThreadEnd::Low,
        length: 30.0,
        offset: 0.0,
    };
    assert_eq!(rig.step().1.part, Some(part));
}

/// Die unberührte Länge folgt der kürzesten Fläche, eine getippte bleibt.
#[test]
fn the_untouched_length_follows_the_faces() {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 30.0, 0.0);
        let kind = FeatureKind::Cylinder {
            radius: 5.0,
            height: 12.0,
            origin: DVec3::new(40.0, 0.0, 0.0),
        };
        add(s, kind);
    });
    open(&mut rig);
    rig.form().set_full(false);
    let (long, short) = (round(rig.st(), 0, 10.0), round(rig.st(), 1, 10.0));
    rig.pick(0, long);
    assert_eq!(rig.form().text(L), Some("30"));
    rig.pick(1, short);
    assert_eq!(rig.form().text(L), Some("12"));
    rig.form().set_text(L, "7");
    rig.pick(1, short);
    assert_eq!(rig.form().text(L), Some("7"));
}

#[test]
fn the_nearer_end_counts_and_can_be_flipped() {
    for (z, want, other) in [
        (4.0, ThreadEnd::Low, ThreadEnd::High),
        (26.0, ThreadEnd::High, ThreadEnd::Low),
    ] {
        let mut rig = rig_with(|s| {
            cylinder(s, 10.0, 30.0, 0.0);
        });
        open(&mut rig);
        let side = round(rig.st(), 0, 10.0);
        rig.pick_at(side, DVec3::new(5.0, 0.0, z));
        rig.form().set_full(false);
        rig.form().set_text(L, "10");
        assert_eq!(rig.form().end(), want);
        rig.click_text(TITLE, "Ende umkehren");
        rig.ok();
        assert_eq!(rig.step().1.part.unwrap().end, other);
    }
}

#[test]
fn bad_lengths_block_ok_at_the_field() {
    let too_long = "Länge: Gewindelänge und Versatz sind zusammen länger als die Fläche.";
    for (length, offset, message) in [
        ("-1", "0", "Länge: Die Gewindelänge darf nicht negativ"),
        ("0 - 1", "0", "Länge: Die Gewindelänge darf nicht negativ"),
        ("5", "-1", "Versatz: Der Gewindeversatz darf nicht negativ"),
        ("31", "0", too_long),
        ("28", "5", too_long),
    ] {
        let mut rig = bolt(10.0);
        rig.form().set_full(false);
        rig.form().set_text(L, length);
        rig.form().set_text(V, offset);
        wait_ready(&mut rig);
        assert!(has_part(&rig.settle(), message), "{length} {offset}");
        let steps = rig.st().document.features().len();
        rig.press(Key::Enter);
        assert_eq!(rig.st().document.features().len(), steps, "OK gesperrt");
        assert!(rig.tab().dialog.is_some());
    }
}

#[test]
fn formulas_are_kept() {
    let mut rig = bolt(10.0);
    rig.form().set_full(false);
    rig.form().set_text(L, "2 * 5");
    rig.form().set_text(V, "10 / 2");
    rig.ok();
    let (id, spec) = rig.step();
    let part = spec.part.unwrap();
    assert_eq!((part.length, part.offset), (10.0, 5.0));
    let f = rig.st().document.feature(id).unwrap();
    let texts = [L, V].map(|k| f.formulas().get(&k).map(String::as_str));
    assert_eq!(texts, [Some("2 * 5"), Some("10 / 2")]);
    edit(&mut rig);
    assert_eq!(rig.form().text(L), Some("2 * 5"));
}

/// Eine andere Anzeigeeinheit ändert den Text der Felder, nicht ihr Maß.
#[test]
fn another_unit_keeps_the_lengths() {
    for (typed, want) in [
        (None, (30.0, 0.0)),
        (Some(("7", "2")), (7.0, 2.0)),
        (Some(("2 * 5", "10 / 2")), (10.0, 5.0)),
    ] {
        let mut rig = bolt(10.0);
        rig.form().set_full(false);
        if let Some((length, offset)) = typed {
            rig.form().set_text(L, length);
            rig.form().set_text(V, offset);
        }
        rig.settle();
        let part = with_unit(DisplayUnit::Zoll, || {
            rig.settle();
            rig.ok();
            assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
            rig.step().1.part.unwrap()
        });
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(
            near(part.length, want.0) && near(part.offset, want.1),
            "{typed:?}: {part:?}"
        );
    }
}

/// Die unberührte Länge folgt den Flächen auch nach dem Umstellen der Einheit und zurück.
#[test]
fn the_untouched_length_survives_another_unit() {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 30.0, 0.0);
        cylinder(s, 10.0, 12.0, 40.0);
        cylinder(s, 10.0, 8.0, 80.0);
    });
    open(&mut rig);
    rig.form().set_full(false);
    let faces: Vec<_> = (0..3).map(|b| round(rig.st(), b, 10.0)).collect();
    rig.pick(0, faces[0]);
    with_unit(DisplayUnit::Zentimeter, || {
        rig.settle();
        assert_eq!(rig.form().text(L), Some("3"));
        rig.pick(1, faces[1]);
        assert_eq!(rig.form().text(L), Some("1,2"));
    });
    rig.settle();
    assert_eq!(rig.form().text(L), Some("12"));
    rig.pick(2, faces[2]);
    assert_eq!(rig.form().text(L), Some("8"));
}

#[test]
fn a_length_from_a_parameter_follows_it() {
    let set_n = |s: &mut AppState, value: &str| {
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
    };
    let mut rig = bolt(10.0);
    set_n(rig.st(), "2");
    rig.form().set_full(false);
    rig.form().set_text(L, "n * 5");
    rig.ok();
    assert_eq!(rig.step().1.part.unwrap().length, 10.0);
    set_n(rig.st(), "3");
    assert_eq!(rig.step().1.part.unwrap().length, 15.0);
    edit(&mut rig);
    assert_eq!(rig.form().text(L), Some("n * 5"));
}

// ---- Warnung --------------------------------------------------------------------------------

#[test]
fn a_far_diameter_warns() {
    const WARNING: &str = "Die Fläche hat";
    for (diameter, warns) in [(12.0, true), (11.3, false)] {
        let mut rig = bolt(diameter);
        rig.form().set_size("M10");
        assert_eq!(rig.thread_name().0, "M10x1.5");
        assert_eq!(has_part(&rig.settle(), WARNING), warns, "Ø {diameter}");
        rig.ok();
        assert_eq!(rig.step().1.thread.designation, "M10x1.5");
    }
    // Innen zählt das Kernmaß: Ein gewöhnliches Kernloch warnt nicht.
    let mut rig = rig_with(|s| tube(s, 20.0, 8.5));
    open(&mut rig);
    let inner = round(rig.st(), 0, 8.5);
    rig.pick(0, inner);
    rig.form().set_size("M10");
    assert!(!has_part(&rig.settle(), WARNING));
    rig.form().set_size("M16");
    assert!(has_part(&rig.settle(), WARNING));
}

// ---- „Größe speichern“ ----------------------------------------------------------------------

#[test]
fn remember_size_counts_across_documents() {
    let mut rig = bolt(10.0);
    rig.form().set_size("M12");
    rig.click_text(TITLE, "Größe speichern");
    rig.ok();
    // Ein anderes Dokument.
    rig.app.ws_mut().new_tab();
    cylinder(rig.st(), 20.0, 30.0, 0.0);
    rig.settle();
    open(&mut rig);
    let side = round(rig.st(), 0, 20.0);
    rig.pick(0, side);
    assert!(rig.form().remember());
    assert_eq!(rig.thread_name(), names("M12x1.75", "6g"));
    // Abbrechen vergisst nichts, OK ohne Haken schon.
    rig.form().set_remember(false);
    rig.press(Key::Escape);
    open(&mut rig);
    assert!(rig.form().remember());
    rig.form().set_remember(false);
    rig.pick(0, side);
    rig.ok();
    rig.app.ws_mut().new_tab();
    cylinder(rig.st(), 20.0, 30.0, 0.0);
    rig.settle();
    open(&mut rig);
    let side = round(rig.st(), 0, 20.0);
    rig.pick(0, side);
    assert_eq!(rig.thread_name(), names("M20x2.5", "6g"));
}

// ---- Eigene Gewinde -------------------------------------------------------------------------

fn custom(designation: &str, external: &[&str], internal: &[&str]) -> CustomThread {
    let class = |name: &&str| CustomClass {
        name: name.to_string(),
        major: 9.9,
        pitch_diameter: 9.0,
        minor: 8.2,
    };
    CustomThread {
        size: "10".into(),
        designation: designation.into(),
        nominal: 10.0,
        pitch: 1.4,
        external: external.iter().map(class).collect(),
        internal: internal.iter().map(class).collect(),
    }
}

fn library(list: Vec<CustomThread>) -> Arc<ThreadLibrary> {
    let (library, faults) = ThreadLibrary::new(list);
    assert_eq!(faults, []);
    Arc::new(library)
}

fn threads_file(text: &str) -> PathBuf {
    let dir = common::temp_root("planora-threads");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("threads.json");
    std::fs::write(&path, text).unwrap();
    path
}

fn entry(designation: &str) -> String {
    format!(
        r#"{{ "size": "10", "designation": "{designation}", "nominal": 10.0, "pitch": 1.4,
        "external": [{{ "class": "a", "major": 9.9, "pitch_diameter": 9.0, "minor": 8.2 }}] }}"#
    )
}

/// Jedes Öffnen liest die Datei neu, auch bei „Bohrung“ und in einem anderen Tab.
#[test]
fn custom_threads_show_up() {
    let path = threads_file(r#"{ "version": 1, "threads": [] }"#);
    let mut rig = bolt(10.0);
    rig.press(Key::Escape);
    rig.st().thread_memory.set_file(Some(path.clone()));
    let text = format!(r#"{{ "version": 1, "threads": [{}] }}"#, entry("Test 10"));
    std::fs::write(&path, text).unwrap();
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.choose(TITLE, "ISO metrisch (ISO 261, ISO 965)", "Eigene Gewinde");
    assert_eq!(rig.thread_name(), names("Test 10", "a"));
    rig.ok();
    let id = rig.step().0;
    // Beim Bearbeiten und bei der Bohrung gilt schon der nächste Stand der Datei.
    let text = format!(r#"{{ "version": 1, "threads": [{}] }}"#, entry("Test neu"));
    std::fs::write(&path, &text).unwrap();
    browser::open_editor(rig.st(), id);
    rig.settle();
    let sizes = |s: &AppState| s.thread_library.designations(ThreadStandard::Custom, "10");
    assert_eq!(sizes(rig.st()), ["Test neu"]);
    rig.press(Key::Escape);
    rig.app.ws_mut().new_tab();
    cylinder(rig.st(), 20.0, 30.0, 0.0);
    rig.settle();
    run_action(&mut rig, Action::Hole);
    assert_eq!(sizes(rig.st()), ["Test neu"]);
}

/// Alle Tabs lesen dieselbe threads.json: geöffnete Dokumente, die Ansicht einer Version und ein
/// Tab, dessen Stand ersetzt wurde.
#[test]
fn every_tab_knows_the_threads_file() {
    let path = threads_file(&format!(
        r#"{{ "version": 1, "threads": [{}] }}"#,
        entry("Test 10")
    ));
    let mut w = ws();
    w.active_tab()
        .state
        .thread_memory
        .set_file(Some(path.clone()));
    let project = w.library.as_ref().unwrap().create_project("P").unwrap();
    cylinder(&mut w.active_tab_mut().state, 10.0, 30.0, 0.0);
    let doc = w.save_as(&project, "Bolzen", "").unwrap();
    cylinder(&mut w.active_tab_mut().state, 20.0, 30.0, 40.0);
    w.save_active("zwei", None).unwrap();
    w.close_tab(w.tab_for_path(&doc).unwrap());
    let i = w.open_document(&doc, LockMode::Acquire).unwrap().tab;
    let file = |w: &Workspace, i: usize| w.tabs[i].state.thread_memory.file();
    assert_eq!(file(&w, i), Some(path.clone()), "geöffnetes Dokument");
    w.activate(i);
    app::open_thread(&mut w);
    let read = w.tabs[i].state.thread_library.clone();
    assert_eq!(read.designations(ThreadStandard::Custom, "10"), ["Test 10"]);
    let v = w.open_version(&doc, 1).unwrap();
    assert!(w.tabs[v].read_only);
    assert_eq!(file(&w, v), Some(path.clone()), "Ansicht der Version");
    w.restore_version(v, 1).unwrap();
    let i = w.tab_for_path(&doc).unwrap();
    assert_eq!(w.tabs[i].state.bodies.len(), 1, "Stand ersetzt");
    assert_eq!(file(&w, i), Some(path), "ersetzter Stand");
}

#[test]
fn file_problems_are_shown() {
    let bad: Vec<String> = (0..30).map(|_| "7".to_string()).collect();
    let path = threads_file(&format!(
        r#"{{ "version": 1, "threads": [{}] }}"#,
        bad.join(",")
    ));
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 30.0, 0.0);
    });
    let height = |seen: &[Seen]| {
        let top = label_of(seen, "Flächen").top();
        label_of(seen, "Abbrechen").top() - top
    };
    open(&mut rig);
    let plain = height(&rig.settle());
    rig.press(Key::Escape);
    rig.st().thread_memory.set_file(Some(path));
    open(&mut rig);
    assert_eq!(rig.form().problems().len(), 21);
    let seen = rig.settle();
    assert!(has(&seen, "Hinweise zu threads.json"));
    assert!(has_part(&seen, "Eintrag 1:"));
    let grown = height(&seen) - plain;
    assert!(grown > 0.0 && grown < 200.0, "{grown}");
    // Meldungen zur Datei sperren das Fenster nicht.
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.ok();
    assert_eq!(rig.step().1.thread.designation, "M10x1.5");
}

struct FakeOpen(Arc<Mutex<Vec<PathBuf>>>, bool);

impl SystemOpen for FakeOpen {
    fn open_folder(&self, dir: &Path) -> bool {
        self.0.lock().unwrap().push(dir.to_path_buf());
        self.1
    }
}

#[test]
fn the_button_creates_the_template_and_opens_the_folder() {
    const FAILED: &str = "Der Ordner mit threads.json lässt sich nicht öffnen.";
    let mut rig = bolt(10.0);
    let dir = common::temp_root("planora-threads").join("neu");
    let path = dir.join("threads.json");
    rig.st().thread_memory.set_file(Some(path.clone()));
    let opened = Arc::new(Mutex::new(Vec::new()));
    rig.app
        .set_system_open(Box::new(FakeOpen(opened.clone(), true)));
    rig.click_text(TITLE, "Eigene Gewinde …");
    assert_eq!(*opened.lock().unwrap(), std::slice::from_ref(&dir));
    assert!(std::fs::read_to_string(&path).unwrap().contains("Beispiel"));
    assert!(!has(&rig.settle(), FAILED));
    // Eine vorhandene Datei bleibt; ein Fehler steht im Fenster.
    std::fs::write(&path, "eigenes").unwrap();
    rig.app
        .set_system_open(Box::new(FakeOpen(opened.clone(), false)));
    rig.click_text(TITLE, "Eigene Gewinde …");
    assert_eq!(opened.lock().unwrap().len(), 2);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "eigenes");
    assert!(has(&rig.settle(), FAILED));
    // Lässt sich die Vorlage nicht anlegen, öffnet sich nichts.
    let blocked = path.join("threads.json");
    rig.st().thread_memory.set_file(Some(blocked));
    rig.click_text(TITLE, "Eigene Gewinde …");
    assert_eq!(opened.lock().unwrap().len(), 2);
    assert!(rig.form().error().is_some());
}

#[test]
fn an_unknown_designation_stays() {
    let mut rig = bolt(10.0);
    rig.press(Key::Escape);
    rig.st().thread_library = library(vec![custom("Test 10", &["a"], &["a"])]);
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.form().set_standard(ThreadStandard::Custom);
    rig.ok();
    let stored = rig.step().1;
    assert_eq!(stored.thread.dims.major, 9.9);
    rig.st().thread_library = Default::default();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    edit(&mut rig);
    let seen = rig.settle();
    for text in ["Eigene Gewinde", "Test 10", "a"] {
        assert!(has(&seen, text), "{text}: {}", all(&seen));
    }
    assert_eq!(rig.thread_name(), names("Test 10", "a"));
    rig.ok();
    assert!(rig.tab().feature_dialog.is_none());
    assert!(rig.st().document.snapshot().same_content(&before));
    assert_eq!(rig.tab().history().undo_len(), steps);
}

/// Die gespeicherten Maße gelten nur auf ihrer Seite, auch wenn die Klassen dort gleich heißen.
#[test]
fn stored_dimensions_belong_to_their_side() {
    let mut rig = rig_with(|s| tube(s, 10.0, 4.0));
    rig.st().thread_library = library(vec![custom("Test 10", &["a"], &["a"])]);
    open(&mut rig);
    let (outer, inner) = (round(rig.st(), 0, 10.0), round(rig.st(), 0, 4.0));
    rig.pick(0, outer);
    rig.form().set_standard(ThreadStandard::Custom);
    rig.ok();
    rig.st().thread_library = Default::default();
    edit(&mut rig);
    rig.pick(0, outer);
    rig.pick(0, inner);
    let t = rig.form().thread().unwrap();
    assert_eq!((t.designation.as_str(), t.class.as_str()), ("M4x0.7", "6H"));
}

/// A4, in Fusion gemessen: Der Haken „Modelliert“ steht beim nächsten Gewinde wie zuletzt mit OK
/// bestätigt; Abbrechen merkt nichts.
#[test]
fn modeled_stays_as_last_confirmed() {
    let again = |rig: &mut Rig| {
        open(rig);
        let on = rig.st().thread_memory.modeled();
        rig.press(Key::Escape);
        on
    };
    let mut rig = low_bolt();
    rig.click_text(TITLE, "Modelliert");
    rig.press(Key::Escape);
    assert!(!again(&mut rig), "abgebrochen");
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.click_text(TITLE, "Modelliert");
    rig.ok();
    assert!(again(&mut rig));
}

#[test]
fn a_remembered_thread_that_is_gone_gives_way() {
    let mut rig = bolt(10.0);
    rig.press(Key::Escape);
    rig.st().thread_library = library(vec![custom("Test 10", &["a"], &[])]);
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    rig.form().set_standard(ThreadStandard::Custom);
    rig.form().set_remember(true);
    rig.ok();
    rig.st().thread_library = Default::default();
    open(&mut rig);
    let side = round(rig.st(), 0, 9.9);
    rig.pick(0, side);
    assert_eq!(rig.thread_name(), names("M10x1.5", "6g"));
}

// ---- Ablauf ---------------------------------------------------------------------------------

#[test]
fn one_undo_step() {
    let mut rig = bolt(10.0);
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.ok();
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().history().undo_label(), Some(TITLE));
    let major = rig.step().1.thread.dims.major;
    round(rig.st(), 0, major);
    run_action(&mut rig, Action::Undo);
    assert!(rig.st().document.snapshot().same_content(&before));
}

#[test]
fn escape_leaves_nothing() {
    let mut rig = rig_with(|s| {
        cylinder(s, 10.0, 30.0, 0.0);
    });
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    open(&mut rig);
    let side = round(rig.st(), 0, 10.0);
    rig.pick(0, side);
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
}

#[test]
fn editing_shows_the_face_before_the_step() {
    let mut rig = bolt(10.0);
    rig.ok();
    let steps = rig.tab().history().undo_len();
    let id = edit(&mut rig);
    // Ø 10 statt Ø 9,85: der Körper vor dem Schritt.
    let side = round(rig.st(), 0, 10.0);
    assert_eq!(rig.form().pick_count(), 1);
    rig.press(Key::Escape);
    assert_eq!(rig.tab().history().undo_len(), steps);
    assert_eq!(rig.step().0, id);
    edit(&mut rig);
    rig.pick(0, side);
    assert_eq!(rig.form().pick_count(), 0, "die gespeicherte Fläche");
    rig.pick(0, side);
    rig.form().set_size("M12");
    rig.ok();
    assert!(rig.tab().feature_dialog.is_none());
    let (same, spec) = rig.step();
    assert_eq!((same, spec.thread.designation.as_str()), (id, "M12x1.75"));
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
}

#[test]
fn one_command_at_a_time() {
    let mut rig = bolt(10.0);
    run_action(&mut rig, Action::OffsetFace);
    let offset = |rig: &mut Rig| matches!(rig.tab().dialog, Some(CreateDialog::OffsetFace(_)));
    assert!(offset(&mut rig));
    open(&mut rig);
    assert!(!offset(&mut rig) && matches!(rig.tab().dialog, Some(CreateDialog::Thread(_))));
    commands::run_action_from(rig.app.ws_mut(), Action::Fillet, commands::Origin::Menu);
    rig.settle();
    assert!(rig.tab().dialog.is_none());
    assert_eq!(marked(&mut rig), 0);
    // Auch das Bearbeiten weicht.
    let mut rig = bolt(10.0);
    rig.ok();
    edit(&mut rig);
    run_action(&mut rig, Action::OffsetFace);
    assert!(rig.tab().feature_dialog.is_none());
    let s = rig.st();
    assert_eq!(s.document.marker(), s.document.features().len());
}

/// In einem anderen Tab ist nichts vom Fenster zu sehen; zurück steht es samt Vorschau wieder da,
/// wie bei „Fläche versetzen“.
#[test]
fn another_tab_shows_nothing_of_the_window() {
    let offset = || {
        let mut rig = rig_with(|s| {
            cylinder(s, 10.0, 30.0, 0.0);
        });
        run_action(&mut rig, Action::OffsetFace);
        let side = round(rig.st(), 0, 10.0);
        rig.pick(0, side);
        match rig.tab().dialog.as_mut() {
            Some(CreateDialog::OffsetFace(f)) => f.set_text(FieldKey::Abstand, "1"),
            d => panic!("{d:?}"),
        };
        rig
    };
    for (title, mut rig) in [(TITLE, bolt(10.0)), ("Fläche versetzen", offset())] {
        let before = rig.st().document.snapshot();
        let steps = rig.tab().history().undo_len();
        wait_ready(&mut rig);
        rig.settle();
        let marks = marked(&mut rig);
        let old = rig.app.ws_mut().active;
        rig.app.ws_mut().new_tab();
        let seen = rig.settle();
        assert!(!has(&seen, title), "{title}: {}", all(&seen));
        assert!(rig.tab().dialog.is_none());
        rig.app.ws_mut().activate(old);
        wait_ready(&mut rig);
        assert!(has(&rig.settle(), title), "{title}");
        let shown = rig.st().extrude_preview.as_ref().map(|p| p.result_count());
        assert_eq!(shown, Some(1), "{title}");
        assert_eq!(marked(&mut rig), marks, "{title}");
        rig.press(Key::Escape);
        assert_clean(&mut rig, &before, steps);
    }
}

#[test]
fn the_preview_matches_the_result() {
    let mut rig = bolt(10.0);
    rig.form().set_full(false);
    rig.form().set_text(L, "10");
    wait_ready(&mut rig);
    let lines = |lines: &[planora_app::thread_strokes::ThreadLine]| -> Vec<(f64, f64)> {
        lines
            .iter()
            .map(|l| (l.thread.start, l.thread.end))
            .collect()
    };
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    let shown = lines(&pv.threads().expect("Gewindelinien").lines);
    rig.ok();
    let real = planora_app::thread_strokes::thread_lines(&rig.st().document);
    assert_eq!(shown, lines(&real));
    assert_eq!(real.len(), 1);
}
