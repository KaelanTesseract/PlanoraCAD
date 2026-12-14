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
