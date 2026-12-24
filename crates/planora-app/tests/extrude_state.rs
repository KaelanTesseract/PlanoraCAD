//! Extrusion im App-Zustand (TP 5a, Task 7, Spec §6 und §6.1): Anlegen und Bearbeiten als je
//! ein Rückgängig-Schritt, Umhängen späterer Bezüge über die Körperkennung und Vorschlag der
//! Operation beim Öffnen.

mod common;

use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::{
    BodyOp, BodyRef, Document, ExtrudeOptions, ExtrudeStart, FaceRef, FeatureId, FeatureKind,
    FeatureStatus, Formulas, Participants, ProfileSel, SketchPlane, StandardPlane,
};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-extrude-state");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn status(s: &AppState, id: FeatureId) -> FeatureStatus {
    s.document.feature(id).unwrap().status.clone()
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

/// Skizze mit einem Rechteck auf `plane`; liefert Skizze und Profilwahl (Profil 0).
fn skizze(s: &mut AppState, plane: SketchPlane, a: DVec2, b: DVec2) -> (FeatureId, ProfileSel) {
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(a, b)
        .unwrap();
    s.close_sketch();
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    (sk, ProfileSel::Refs(vec![refs[0].clone()]))
}

fn xy() -> SketchPlane {
    SketchPlane::Standard(StandardPlane::XY)
}

fn spec(
    sketch: FeatureId,
    profiles: ProfileSel,
    height: f64,
    options: ExtrudeOptions,
) -> ExtrudeSpec {
    ExtrudeSpec {
        sketch,
        profiles,
        height,
        taper: 0.0,
        options,
        formulas: Formulas::new(),
    }
}

/// Werkzeug von z = −5 um 30 mm (durch einen Quader bei z = 0…10).
fn through(op: BodyOp, participants: Participants) -> ExtrudeOptions {
    ExtrudeOptions {
        start: ExtrudeStart::Offset(-5.0),
        op,
        participants,
        ..Default::default()
    }
}

fn move_of(s: &mut AppState, of: BodyRef) -> FeatureId {
    let id = s
        .document
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: of,
                delta: DVec3::new(0.0, 0.0, 100.0),
            },
        )
        .unwrap();
    s.refresh();
    id
}

fn move_body(s: &AppState, m: FeatureId) -> BodyRef {
    match &s.document.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => *body,
        k => panic!("{k:?}"),
    }
}

fn top_face(s: &AppState, q: FeatureId) -> FaceRef {
    let solid = s.document.body(body(q, 0)).unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
}

fn options_of(s: &AppState, e: FeatureId) -> Option<ExtrudeOptions> {
    match &s.document.feature(e).unwrap().kind {
        FeatureKind::Extrude { options, .. } => options.as_deref().cloned(),
        k => panic!("{k:?}"),
    }
}

#[test]
fn create_extrude_is_one_undo_step() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let q = quader(s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    let n = w.active_tab().state.document.features().len();

    let s = &mut w.active_tab_mut().state;
    let e = s
        .create_extrude(spec(
            sk,
            profiles,
            30.0,
            through(BodyOp::Cut, Participants::Fixed(vec![body(q, 0)])),
        ))
        .unwrap();
    assert_eq!(status(s, e), FeatureStatus::Ok);
    assert_eq!(options_of(s, e).unwrap().op, BodyOp::Cut);
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some(&*tr!("undo-extrude"))
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(w.active_tab().state.document.features().len(), n);

    // Nur Vorgaben: kein `options` im Feature (altes Dateiformat).
    let s = &mut w.active_tab_mut().state;
    let (sk, profiles) = skizze(s, xy(), DVec2::new(50.0, 0.0), DVec2::new(60.0, 10.0));
    let e = s
        .create_extrude(spec(sk, profiles, 5.0, ExtrudeOptions::default()))
        .unwrap();
    assert_eq!(options_of(s, e), None);
    // Ein unmögliches Ergebnis hinterlässt nichts.
    let n = s.document.features().len();
    let (sk, profiles) = skizze(s, xy(), DVec2::new(80.0, 0.0), DVec2::new(90.0, 10.0));
    let n = n + 1;
    assert!(
        s.create_extrude(spec(
            sk,
            profiles,
            5.0,
            ExtrudeOptions {
                op: BodyOp::Cut,
                participants: Participants::Auto,
                ..Default::default()
            },
        ))
        .is_err()
    );
    assert_eq!(s.document.features().len(), n);
    assert!(s.message.is_some());
}

#[test]
fn suggest_cut_when_pushing_into_face() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let face = top_face(&s, q);
    let (sk, profiles) = skizze(
        &mut s,
        SketchPlane::OnFace(face.clone()),
        DVec2::new(1.0, 1.0),
        DVec2::new(3.0, 3.0),
    );
    let sp = spec(sk, profiles, -3.0, ExtrudeOptions::default());
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Cut);
    // Fläche als Profil: ebenso nach der Außennormale.
    let sp = spec(
        q,
        ProfileSel::Faces(vec![face]),
        -3.0,
        ExtrudeOptions::default(),
    );
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Cut);
}

#[test]
fn suggest_join_when_pulling_out_of_face() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let face = top_face(&s, q);
    let (sk, profiles) = skizze(
        &mut s,
        SketchPlane::OnFace(face.clone()),
        DVec2::new(1.0, 1.0),
        DVec2::new(3.0, 3.0),
    );
    let sp = spec(sk, profiles, 3.0, ExtrudeOptions::default());
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Join);
    let sp = spec(
        q,
        ProfileSel::Faces(vec![face]),
        3.0,
        ExtrudeOptions::default(),
    );
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Join);
}

#[test]
fn suggest_new_body_in_free_space() {
    let mut s = AppState::new();
    quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(50.0, 0.0), DVec2::new(60.0, 10.0));
    assert_eq!(
        suggest_op(
            &s,
            &spec(sk, profiles, 5.0, ExtrudeOptions::default()),
            None
        ),
        BodyOp::NewBody
    );
    // Freie Skizze, deren Werkzeug den Quader schneidet: Verbinden.
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    assert_eq!(
        suggest_op(
            &s,
            &spec(sk, profiles, 5.0, ExtrudeOptions::default()),
            None
        ),
        BodyOp::Join
    );
    // Ein mit dem Auge ausgeblendeter Körper zählt nicht.
    let q = s.document.features()[0].id;
    let mut v = s.document.visibility().clone();
    v.bodies.insert(s.document.body_key(body(q, 0)));
    s.document.set_visibility(v);
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    assert_eq!(
        suggest_op(
            &s,
            &spec(sk, profiles, 5.0, ExtrudeOptions::default()),
            None
        ),
        BodyOp::NewBody
    );
}

#[test]
fn edit_op_new_to_cut_never_retargets_silently() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    let new_body = spec(
        sk,
        profiles,
        30.0,
        through(BodyOp::NewBody, Participants::default()),
    );
    let e = s.create_extrude(new_body.clone()).unwrap();
    let m = move_of(&mut s, body(e, 0));
    assert_eq!(status(&s, m), FeatureStatus::Ok);
    let cut = ExtrudeSpec {
        options: through(BodyOp::Cut, Participants::Fixed(vec![body(q, 0)])),
        ..new_body
    };
    assert_eq!(affected_later_steps(&s, e, &cut), 1);
    let out = s.apply_extrude_edit(e, cut).unwrap();
    assert_eq!(
        out,
        EditOutcome {
            remapped: 0,
            lost: 1
        }
    );
    assert_eq!(status(&s, e), FeatureStatus::Ok);
    match status(&s, m) {
        FeatureStatus::Error(msg) => assert!(
            msg.contains(&tr!("feature-body-key-lost", name = "Extrusion: Skizze 1")),
            "{msg}"
        ),
        st => panic!("Verschieben darf den Quader nicht still nehmen: {st:?}"),
    }
    assert_eq!(move_body(&s, m), body(e, 0));
}

/// Zwei Quader A, B; Ausschneiden mit fester Liste [A, B], späteres Verschieben auf B (Platz 1).
fn two_box_cut(s: &mut AppState) -> (FeatureId, FeatureId, FeatureId, ExtrudeSpec) {
    let a = quader(s, "Quader 1", DVec3::new(0.0, 20.0, 0.0));
    let b = quader(s, "Quader 2", DVec3::ZERO);
    let (sk, profiles) = skizze(s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 24.0));
    let sp = spec(
        sk,
        profiles,
        30.0,
        through(
            BodyOp::Cut,
            Participants::Fixed(vec![body(a, 0), body(b, 0)]),
        ),
    );
    let e = s.create_extrude(sp.clone()).unwrap();
    let m = move_of(s, body(e, 1));
    assert_eq!(status(s, m), FeatureStatus::Ok);
    let only_b = ExtrudeSpec {
        options: through(BodyOp::Cut, Participants::Fixed(vec![body(b, 0)])),
        ..sp
    };
    (b, e, m, only_b)
}

#[test]
fn edit_participants_remaps_by_body_key() {
    let mut s = AppState::new();
    let (b, e, m, only_b) = two_box_cut(&mut s);
    assert_eq!(affected_later_steps(&s, e, &only_b), 1);
    let out = s.apply_extrude_edit(e, only_b.clone()).unwrap();
    assert_eq!(
        out,
        EditOutcome {
            remapped: 1,
            lost: 0
        }
    );
    assert_eq!(status(&s, m), FeatureStatus::Ok);
    assert_eq!(move_body(&s, m), body(e, 0));
    assert_eq!(
        s.document.body_key(body(m, 0)),
        s.document.body_key(body(b, 0))
    );
    // Dieselben Eingaben noch einmal: nichts betroffen.
    assert_eq!(affected_later_steps(&s, e, &only_b), 0);
}

/// Aufnehmen und Herausnehmen wie im Bearbeiten-Fenster (Marker springt hinter die Extrusion):
/// Das spätere Verschieben bleibt heil, je ein Rückgängig-Schritt, Rückgängig und Wiederholen
/// stellen Umhängen und Bearbeiten zusammen her.
#[test]
fn taking_a_body_in_and_out_is_one_undo_step_each() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let a = quader(s, "Quader 1", DVec3::new(0.0, 20.0, 0.0));
    let b = quader(s, "Quader 2", DVec3::ZERO);
    let (sk, profiles) = skizze(s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 24.0));
    let with = |list: Vec<BodyRef>| {
        let options = through(BodyOp::Cut, Participants::Fixed(list));
        spec(sk, profiles.clone(), 30.0, options)
    };
    let only_a = with(vec![body(a, 0)]);
    let both = with(vec![body(a, 0), body(b, 0)]);
    let e = s.create_extrude(only_a.clone()).unwrap();
    let m = move_of(s, body(b, 0));
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    for (n, (sp, target)) in [(both, body(e, 1)), (only_a, body(b, 0))]
        .into_iter()
        .enumerate()
    {
        let s = &mut w.active_tab_mut().state;
        assert_eq!(affected_later_steps(s, e, &sp), 1);
        s.begin_edit_marker(e).unwrap();
        let out = s.apply_extrude_edit(e, sp).unwrap();
        assert_eq!(out.lost, 0);
        s.end_edit_marker();
        w.observe_history(false);
        let s = &w.active_tab().state;
        assert_eq!(status(s, m), FeatureStatus::Ok);
        assert_eq!(move_body(s, m), target);
        assert_eq!(w.active_tab().history().undo_len(), steps + n + 1);
    }
    for target in [body(e, 1), body(b, 0)] {
        w.active_tab_mut().undo().unwrap();
        let s = &w.active_tab().state;
        assert_eq!(status(s, m), FeatureStatus::Ok);
        assert_eq!(move_body(s, m), target);
    }
    w.active_tab_mut().redo().unwrap();
    let s = &w.active_tab().state;
    assert_eq!(status(s, m), FeatureStatus::Ok);
    assert_eq!(move_body(s, m), body(e, 1));
}

#[test]
fn edit_is_one_undo_step_and_undo_restores_refs() {
    let mut w = ws();
    let (_, e, m, only_b) = two_box_cut(&mut w.active_tab_mut().state);
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    let before = options_of(&w.active_tab().state, e);

    w.active_tab_mut()
        .state
        .apply_extrude_edit(e, only_b)
        .unwrap();
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some(&*tr!("undo-extrude-edit"))
    );
    assert_eq!(move_body(&w.active_tab().state, m), body(e, 0));

    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert_eq!(move_body(s, m), body(e, 1));
    assert_eq!(options_of(s, e), before);
    assert_eq!(status(s, m), FeatureStatus::Ok);
    assert_eq!(w.active_tab().history().undo_len(), steps);
}

/// Ledger-Entscheidung 19 im App-Zustand: Verschieben auf den neuen Körper ist unterdrückt, das
/// Dokument kommt aus dem Bild (wie nach dem Laden); danach wird die Extrusion zu Ausschneiden.
#[test]
fn suppressed_consumer_after_load_never_takes_the_cut_body() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    let sp = spec(
        sk,
        profiles,
        30.0,
        through(BodyOp::NewBody, Participants::default()),
    );
    let e = s.create_extrude(sp.clone()).unwrap();
    let m = move_of(&mut s, body(e, 0));
    s.document.set_suppressed(m, true).unwrap();
    s.document = Document::from_snapshot(s.document.snapshot(), 0.05).unwrap();
    s.refresh();
    let out = s
        .apply_extrude_edit(
            e,
            ExtrudeSpec {
                options: through(BodyOp::Cut, Participants::Fixed(vec![body(q, 0)])),
                ..sp
            },
        )
        .unwrap();
    assert_eq!(out.lost, 1, "unterdrückt, aber schon jetzt gezählt");
    s.document.set_suppressed(m, false).unwrap();
    assert!(
        matches!(status(&s, m), FeatureStatus::Error(ref msg) if msg.contains(&tr!("feature-body-key-lost", name = "Extrusion: Skizze 1")))
    );
}

#[test]
fn old_extrude_api_still_works() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let (sk, _) = skizze(s, xy(), DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0));
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    let s = &mut w.active_tab_mut().state;
    let e = s
        .extrude_profiles_tapered(sk, &[0], 10.0, 5.0, Formulas::new())
        .unwrap();
    match &s.document.feature(e).unwrap().kind {
        FeatureKind::Extrude {
            height,
            taper,
            options,
            profiles: ProfileSel::Refs(refs),
            ..
        } => {
            assert_eq!((*height, *taper), (10.0, 5.0));
            assert!(options.is_none());
            assert_eq!(refs.len(), 1);
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(s.document.feature(e).unwrap().name, "Extrusion: Skizze 1");
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some(&*tr!("undo-extrude"))
    );
    // Wie bisher: Höhe ≤ 0 wird abgelehnt, nichts angelegt.
    let s = &mut w.active_tab_mut().state;
    let n = s.document.features().len();
    assert_eq!(
        s.extrude_profiles(sk, &[0], -2.0, Formulas::new()),
        Err(tr!("state-height-positive"))
    );
    assert_eq!(s.document.features().len(), n);
}

/// Fix-Runde 1: Beim Bearbeiten zählt das eigene Ergebnis der Extrusion nicht.
#[test]
fn editing_a_free_extrusion_does_not_suggest_join_with_itself() {
    let mut s = AppState::new();
    quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(50.0, 0.0), DVec2::new(60.0, 10.0));
    let sp = spec(sk, profiles, 5.0, ExtrudeOptions::default());
    let e = s.create_extrude(sp.clone()).unwrap();
    assert_eq!(
        suggest_op(&s, &sp, None),
        BodyOp::Join,
        "am Marker: sie selbst"
    );
    assert_eq!(suggest_op(&s, &sp, Some(e)), BodyOp::NewBody);
}

/// Fix-Runde 1: Rückgängig und Wiederholen des Wechsels Neuer Körper → Ausschneiden.
#[test]
fn undo_redo_of_new_body_to_cut() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let q = quader(s, "Quader 1", DVec3::ZERO);
    let (sk, profiles) = skizze(s, xy(), DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0));
    let sp = spec(
        sk,
        profiles,
        30.0,
        through(BodyOp::NewBody, Participants::default()),
    );
    let e = s.create_extrude(sp.clone()).unwrap();
    let m = move_of(s, body(e, 0));
    w.observe_history(false);
    let cut = ExtrudeSpec {
        options: through(BodyOp::Cut, Participants::Fixed(vec![body(q, 0)])),
        ..sp
    };
    w.active_tab_mut().state.apply_extrude_edit(e, cut).unwrap();
    w.observe_history(false);
    let is_lost = |s: &AppState| matches!(status(s, m), FeatureStatus::Error(ref msg) if msg.contains(&tr!("feature-body-key-lost", name = "Extrusion: Skizze 1")));
    assert!(is_lost(&w.active_tab().state));

    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert_eq!(status(s, m), FeatureStatus::Ok);
    assert_eq!(move_body(s, m), body(e, 0));
    assert_eq!(options_of(s, e).unwrap().op, BodyOp::NewBody);

    w.active_tab_mut().redo().unwrap();
    let s = &w.active_tab().state;
    assert!(is_lost(s), "{:?}", status(s, m));
    assert_eq!(move_body(s, m), body(e, 0));
}

// ---- Abschluss-Fixwelle I1: negativer Abstand bei Vorgaben ------------------------------------

fn z_range_of(s: &AppState, e: FeatureId) -> (f64, f64) {
    let solid = s.document.body(body(e, 0)).unwrap();
    solid
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)))
}

/// „Neuer Körper, Eine Seite, Abstand −5“ (nur Vorgaben): Der Körper wächst nach unten, die
/// Datei bleibt im alten Format (keine Optionen).
#[test]
fn negative_distance_with_defaults_reverses_direction() {
    let mut s = AppState::new();
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::ZERO, DVec2::new(4.0, 3.0));
    let sp = spec(sk, profiles, -5.0, ExtrudeOptions::default());
    assert_eq!(check_extrude(&sp, Tolerance::default().linear), Ok(()));
    let e = s.create_extrude(sp).expect("negativer Abstand geht");
    assert_eq!(status(&s, e), FeatureStatus::Ok);
    match &s.document.feature(e).unwrap().kind {
        FeatureKind::Extrude {
            height, options, ..
        } => {
            assert_eq!(*height, -5.0);
            assert!(options.is_none(), "altes Format");
        }
        k => panic!("{k:?}"),
    }
    let (lo, hi) = z_range_of(&s, e);
    assert!((lo + 5.0).abs() < 1e-9 && hi.abs() < 1e-9, "[{lo}, {hi}]");
}

/// Negativer Abstand der Seite 1 mit Zwei Seiten: Seite 2 hängt nur an ihrem eigenen Abstand
/// (Handtest S2, wie in Fusion gemessen) und läuft ebenfalls nach unten; es bleibt die Strecke
/// zwischen den Enden, z −5..−3.
#[test]
fn negative_distance_with_two_sides() {
    let mut s = AppState::new();
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::ZERO, DVec2::new(4.0, 3.0));
    let o = ExtrudeOptions {
        direction: planora_feature::ExtrudeDirection2::TwoSides(planora_feature::Side2 {
            extent: planora_feature::Extent::Distance,
            distance: 3.0,
            taper: 0.0,
        }),
        ..Default::default()
    };
    let e = s.create_extrude(spec(sk, profiles, -5.0, o)).unwrap();
    assert_eq!(status(&s, e), FeatureStatus::Ok);
    let (lo, hi) = z_range_of(&s, e);
    assert!(
        (lo + 5.0).abs() < 1e-9 && (hi + 3.0).abs() < 1e-9,
        "[{lo}, {hi}]"
    );
}

/// Abstand 0 bleibt ein Fehler: auf Seite 1 (auch mit Vorgaben) und auf Seite 2.
#[test]
fn zero_distance_is_refused_on_both_sides() {
    let mut s = AppState::new();
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::ZERO, DVec2::new(4.0, 3.0));
    let tol = Tolerance::default().linear;
    let zero = spec(sk, profiles.clone(), 0.0, ExtrudeOptions::default());
    assert_eq!(
        check_extrude(&zero, tol),
        Err(tr!("state-extrude-distance-zero"))
    );
    let o = ExtrudeOptions {
        direction: planora_feature::ExtrudeDirection2::TwoSides(planora_feature::Side2 {
            extent: planora_feature::Extent::Distance,
            distance: 0.0,
            taper: 0.0,
        }),
        ..Default::default()
    };
    let side2 = spec(sk, profiles, -5.0, o);
    assert_eq!(
        check_extrude(&side2, tol),
        Err(tr!("state-extrude-distance-zero"))
    );
    let n = s.document.features().len();
    assert!(s.create_extrude(side2).is_err());
    assert_eq!(s.document.features().len(), n, "nichts angelegt");
}

// ---- Abschluss-Fixwelle I3: Vorschlag und Liste nur aus echter Berührung ----------------------

/// Ring (30 × 30 × 10 mit Loch 10 × 10) und eine Skizze mit dem Rechteck `a`–`b`.
fn ring_state(a: DVec2, b: DVec2) -> (AppState, BodyRef, FeatureId, ProfileSel) {
    let mut s = AppState::new();
    let q = s
        .document
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(30.0, 30.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.refresh();
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::new(10.0, 10.0), DVec2::new(20.0, 20.0));
    let hole = s
        .create_extrude(spec(
            sk,
            profiles,
            30.0,
            through(BodyOp::Cut, Participants::Fixed(vec![body(q, 0)])),
        ))
        .unwrap();
    let (sk2, profiles2) = skizze(&mut s, xy(), a, b);
    (s, body(hole, 0), sk2, profiles2)
}

#[test]
fn ring_around_the_tool_is_neither_suggested_nor_checked() {
    let (s, ring, sk, profiles) = ring_state(DVec2::new(12.0, 12.0), DVec2::new(18.0, 18.0));
    let sp = spec(
        sk,
        profiles,
        30.0,
        through(BodyOp::NewBody, Participants::default()),
    );
    assert!(s.document.body_shown(ring));
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::NewBody);
    let f = planora_app::extrude_dialog::ExtrudeForm::new_create(&s, sk, None);
    assert_eq!(f.op(), BodyOp::NewBody);
    assert!(f.body_list(&s).is_empty(), "{:?}", f.body_list(&s));
}

#[test]
fn touched_ring_is_suggested_and_checked() {
    let (s, ring, sk, profiles) = ring_state(DVec2::new(5.0, 12.0), DVec2::new(15.0, 18.0));
    let sp = spec(
        sk,
        profiles,
        30.0,
        through(BodyOp::NewBody, Participants::default()),
    );
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Join);
    let f = planora_app::extrude_dialog::ExtrudeForm::new_create(&s, sk, None);
    assert_eq!(f.op(), BodyOp::Join);
    assert_eq!(f.body_list(&s), vec![(ring, true)]);
}

/// Handtest 2, H1: Werkzeug Fläche an Fläche auf Quader 2, Quader 3 daneben (Deckfläche bündig)
/// nur an einer Kante. Wie Fusion: Vorschlag Verbinden, in der Liste beide Quader (angehakt).
#[test]
fn edge_touching_neighbour_is_in_the_list_too() {
    let mut s = AppState::new();
    let add = |s: &mut AppState, name: &str, x: f64| {
        s.document
            .add_feature(
                name,
                FeatureKind::Box {
                    size: DVec3::new(20.0, 20.0, 10.0),
                    origin: DVec3::new(x, 0.0, -10.0),
                },
            )
            .unwrap()
    };
    let q2 = add(&mut s, "Quader 2", 0.0);
    let q3 = add(&mut s, "Quader 3", 20.0);
    s.refresh();
    let (sk, profiles) = skizze(&mut s, xy(), DVec2::ZERO, DVec2::new(20.0, 20.0));
    let sp = spec(
        sk,
        profiles,
        10.0,
        ExtrudeOptions {
            op: BodyOp::NewBody,
            ..Default::default()
        },
    );
    assert_eq!(suggest_op(&s, &sp, None), BodyOp::Join);
    let f = planora_app::extrude_dialog::ExtrudeForm::new_create(&s, sk, None);
    assert_eq!(f.op(), BodyOp::Join);
    assert_eq!(
        f.body_list(&s),
        vec![(body(q2, 0), true), (body(q3, 0), true)]
    );
}

/// Handtest 3 K4: Quader 40×40×10, Skizze auf der Deckfläche mit zwei Quadraten 20×20, die sich
/// nur an der Ecke (20, 20) berühren, „Neuer Körper“ +10 mit sonst Vorgaben (die Optionen fallen
/// beim Anlegen weg). Fusion: ein Körper; getrennte Quadrate bleiben zwei.
#[test]
fn corner_touching_squares_on_a_face_extrude_to_one_new_body() {
    for (second, bodies) in [(20.0, 1), (25.0, 2)] {
        let mut w = ws();
        let s = &mut w.active_tab_mut().state;
        let q = s
            .document
            .add_feature(
                "Quader 1",
                FeatureKind::Box {
                    size: DVec3::new(40.0, 40.0, 10.0),
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        s.refresh();
        let sk = s.add_sketch(SketchPlane::OnFace(top_face(s, q))).unwrap();
        let frame = *s.document.sketch_of(sk).unwrap().frame();
        let local = |x: f64, y: f64| frame.to_local(DVec3::new(x, y, 10.0)).truncate();
        s.open_sketch(sk).unwrap();
        let skm = s.session_sketch_mut().unwrap().1;
        skm.add_rectangle(local(0.0, 0.0), local(20.0, 20.0))
            .unwrap();
        skm.add_rectangle(local(second, second), local(40.0, 40.0))
            .unwrap();
        s.close_sketch();
        let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
        assert_eq!(refs.len(), 2);
        let options = ExtrudeOptions {
            op: BodyOp::NewBody,
            ..Default::default()
        };
        let e = s
            .create_extrude(spec(sk, ProfileSel::Refs(refs), 10.0, options))
            .unwrap();
        assert_eq!(status(s, e), FeatureStatus::Ok);
        let mine = s
            .document
            .visible_bodies()
            .iter()
            .filter(|b| b.body.feature == e)
            .count();
        assert_eq!(mine, bodies, "zweites Quadrat ab {second}");
    }
}
