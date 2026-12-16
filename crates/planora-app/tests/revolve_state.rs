//! Drehen im App-Zustand (TP 5b, Task 7, Spec §6 und §6.1): Anlegen und Bearbeiten als je ein
//! Rückgängig-Schritt, Umhängen späterer Bezüge über die Körperkennung, Vorschlag der Operation
//! und Rechnen auf einer Kopie für die Vorschau.

mod common;

use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::{
    BodyOp, BodyRef, Document, FeatureId, FeatureKind, FeatureStatus, Formulas, Participants,
    ProfileSel, RevolveAxisRef, RevolveDirection, RevolveExtent, RevolveOptions, RevolveSide2,
    SketchPlane, StandardPlane,
};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_sketch::model::CurveId;

const PI: f64 = std::f64::consts::PI;

fn ws() -> Workspace {
    let root = common::temp_root("planora-revolve-state");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn status(s: &AppState, id: FeatureId) -> FeatureStatus {
    s.document.feature(id).unwrap().status.clone()
}

fn volume(doc: &Document, r: BodyRef) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(doc.body(r).unwrap(), &options).unwrap()).volume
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

fn xy() -> SketchPlane {
    SketchPlane::Standard(StandardPlane::XY)
}

/// Skizze mit einem Rechteck `a`–`b` auf `plane` und der Konstruktionslinie von (`line.0`) nach
/// (`line.1`) als Achse; liefert Skizze, Profilwahl (Profil 0) und Achse.
fn skizze(
    s: &mut AppState,
    plane: SketchPlane,
    (a, b): (DVec2, DVec2),
    line: (DVec2, DVec2),
) -> (FeatureId, ProfileSel, CurveId) {
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    let axis = {
        let sketch = s.session_sketch_mut().unwrap().1;
        sketch.add_rectangle(a, b).unwrap();
        let p = sketch.add_point(line.0.x, line.0.y).unwrap();
        let q = sketch.add_point(line.1.x, line.1.y).unwrap();
        let axis = sketch.add_line(p, q).unwrap();
        sketch.set_construction(axis, true).unwrap();
        axis
    };
    s.close_sketch();
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    (sk, ProfileSel::Refs(vec![refs[0].clone()]), axis)
}

/// Achse: die y-Achse von y = −2 bis 12.
fn y_axis() -> (DVec2, DVec2) {
    (DVec2::new(0.0, -2.0), DVec2::new(0.0, 12.0))
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> (DVec2, DVec2) {
    (DVec2::new(x0, y0), DVec2::new(x1, y1))
}

fn spec(sk: FeatureId, profiles: ProfileSel, axis: CurveId, o: RevolveOptions) -> RevolveSpec {
    RevolveSpec {
        sketch: sk,
        profiles,
        axis,
        options: o,
        formulas: Formulas::new(),
    }
}

fn ring(s: &mut AppState) -> (FeatureId, ProfileSel, CurveId) {
    skizze(s, xy(), rect(10.0, 0.0, 20.0, 10.0), y_axis())
}

fn angle(deg: f64) -> RevolveOptions {
    RevolveOptions {
        extent: RevolveExtent::Angle,
        angle: deg,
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

fn options_of(s: &AppState, r: FeatureId) -> Option<RevolveOptions> {
    match &s.document.feature(r).unwrap().kind {
        FeatureKind::Revolve { options, .. } => options.as_deref().cloned(),
        k => panic!("{k:?}"),
    }
}

fn top_face(s: &AppState, q: FeatureId) -> planora_feature::FaceRef {
    let solid = s.document.body(body(q, 0)).unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    planora_feature::FaceRef::from_face(solid, id, &planora_math::Tolerance::default()).unwrap()
}

#[test]
fn create_revolve_default_spec_writes_the_old_kind() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let r = s
        .create_revolve(spec(sk, profiles.clone(), axis, RevolveOptions::default()))
        .unwrap();
    assert_eq!(status(&s, r), FeatureStatus::Ok);
    assert_eq!(
        s.document.feature(r).unwrap().kind,
        FeatureKind::Revolve {
            sketch: sk,
            profiles,
            axis,
            options: None
        }
    );
    let want = 3000.0 * PI;
    let v = volume(&s.document, body(r, 0));
    assert!((v - want).abs() / want < 1e-3, "{v}");
}

#[test]
fn revolve_on_copy_leaves_the_document_untouched() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let sp = spec(sk, profiles, axis, RevolveOptions::default());
    let features = s.document.features().len();
    let edits = s.document.model_edit_count();
    let (copy, id) = revolve_on_copy(&s.document, 0.01, &sp, None, &|| false).unwrap();
    assert_eq!(s.document.features().len(), features);
    assert_eq!(s.document.model_edit_count(), edits);
    assert_eq!(copy.features().len(), features + 1);
    assert!(matches!(
        copy.feature(id).unwrap().kind,
        FeatureKind::Revolve { .. }
    ));
}

#[test]
fn revolve_on_copy_edit_gives_the_same_body_as_apply() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let r = s
        .create_revolve(spec(sk, profiles.clone(), axis, RevolveOptions::default()))
        .unwrap();
    let edit = spec(sk, profiles, axis, angle(90.0));
    let (copy, id) = revolve_on_copy(&s.document, 0.01, &edit, Some(r), &|| false).unwrap();
    assert_eq!(id, r);
    assert_eq!(options_of(&s, r), None, "das Dokument bleibt unberührt");
    let on_copy = volume(&copy, body(r, 0));
    s.apply_revolve_edit(r, edit).unwrap();
    let applied = volume(&s.document, body(r, 0));
    assert_eq!(on_copy, applied);
    let want = 750.0 * PI;
    assert!((applied - want).abs() / want < 1e-3, "{applied}");
}

#[test]
fn revolve_on_copy_cancelled_gives_the_empty_message() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let sp = spec(sk, profiles, axis, RevolveOptions::default());
    let r = revolve_on_copy(&s.document, 0.01, &sp, None, &|| true);
    assert_eq!(r.err(), Some(String::new()));
}

#[test]
fn create_revolve_with_angle_is_one_undo_step() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let (sk, profiles, axis) = ring(s);
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    let n = w.active_tab().state.document.features().len();

    let s = &mut w.active_tab_mut().state;
    let r = s
        .create_revolve(spec(sk, profiles, axis, angle(90.0)))
        .unwrap();
    assert_eq!(status(s, r), FeatureStatus::Ok);
    assert_eq!(options_of(s, r).unwrap().angle, 90.0);
    assert_eq!(s.bodies.len(), 1);
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some(&*tr!("undo-revolve"))
    );
    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert_eq!(s.document.features().len(), n);
    assert!(s.bodies.is_empty());
}

#[test]
fn failing_create_leaves_no_undo_step() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let (sk, profiles, axis) = skizze(s, xy(), rect(-10.0, 0.0, 20.0, 10.0), y_axis());
    w.observe_history(false);
    let steps = w.active_tab().history().undo_len();
    let n = w.active_tab().state.document.features().len();

    let s = &mut w.active_tab_mut().state;
    let err = s
        .create_revolve(spec(sk, profiles, axis, RevolveOptions::default()))
        .unwrap_err();
    assert!(err.contains(&tr!("kernel-revolve-both-sides")), "{err}");
    assert_eq!(s.document.features().len(), n);
    assert_eq!(s.message.as_deref(), Some(err.as_str()));
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps);
}

#[test]
fn suggest_op_new_body_when_nothing_touches() {
    let mut s = AppState::new();
    quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles, axis) = skizze(&mut s, xy(), rect(50.0, 0.0, 60.0, 10.0), y_axis());
    let sp = spec(sk, profiles, axis, RevolveOptions::default());
    assert_eq!(suggest_op_revolve(&s, &sp, None), BodyOp::NewBody);
}

#[test]
fn suggest_op_join_when_the_tool_touches_a_body() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    // Scheibe r 5…15 um die y-Achse durchsetzt den Quader (x, z = 0…10).
    let (sk, profiles, axis) = skizze(&mut s, xy(), rect(5.0, 0.0, 15.0, 10.0), y_axis());
    let sp = spec(sk, profiles, axis, RevolveOptions::default());
    assert_eq!(suggest_op_revolve(&s, &sp, None), BodyOp::Join);
    // Ein mit dem Auge ausgeblendeter Körper zählt nicht.
    let mut v = s.document.visibility().clone();
    v.bodies.insert(s.document.body_key(body(q, 0)));
    s.document.set_visibility(v);
    assert_eq!(suggest_op_revolve(&s, &sp, None), BodyOp::NewBody);
}

#[test]
fn suggest_op_from_a_face_follows_the_start_direction_like_extrude() {
    // Wie beim Extrudieren: Profil auf einer Körperfläche, eine Seite mit Winkel – die
    // Anfangsrichtung der Drehung entscheidet (aus dem Körper heraus Verbinden, hinein
    // Ausschneiden). Voll gedreht geht es in beide Richtungen: Berührung ⇒ Verbinden.
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let face = top_face(&s, q);
    let (sk, profiles, axis) = skizze(
        &mut s,
        SketchPlane::OnFace(face),
        rect(1.0, 1.0, 3.0, 3.0),
        y_axis(),
    );
    let full = spec(sk, profiles.clone(), axis, RevolveOptions::default());
    assert_eq!(suggest_op_revolve(&s, &full, None), BodyOp::Join);
    let plus = suggest_op_revolve(&s, &spec(sk, profiles.clone(), axis, angle(90.0)), None);
    let minus = suggest_op_revolve(&s, &spec(sk, profiles, axis, angle(-90.0)), None);
    let mut both = [plus, minus];
    both.sort_by_key(|o| format!("{o:?}"));
    assert_eq!(both, [BodyOp::Cut, BodyOp::Join], "{plus:?} / {minus:?}");
}

/// Ring 270° um die y-Achse (Profil x 10..20, y 0..10 auf XY) und die Stirnfläche an der Lücke
/// als Flächenprofil (ihre Außennormale zeigt in die Lücke).
fn ring_gap(s: &mut AppState) -> (FeatureId, CurveId, planora_feature::FaceRef) {
    let (sk, profiles, axis) = ring(s);
    let r = s
        .create_revolve(spec(sk, profiles, axis, angle(270.0)))
        .unwrap();
    let solid = s.document.body(body(r, 0)).unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            // Die Stirnfläche bei 270° liegt in der Ebene x = 0.
            planora_sketch::plane_of_face(solid, *f)
                .is_some_and(|fr| fr.z.dot(DVec3::X).abs() > 0.999)
        })
        .unwrap();
    let face = planora_feature::FaceRef::from_face(solid, id, &planora_math::Tolerance::default())
        .unwrap();
    (sk, axis, face)
}

#[test]
fn suggest_op_filling_the_gap_of_a_ring_is_join() {
    // Handtest Befund 2: Die Lücke eines 270°-Rings füllen schlug „Ausschneiden“ vor.
    let mut s = AppState::new();
    let (sk, axis, face) = ring_gap(&mut s);
    let y = RevolveAxisRef::Axis(planora_feature::planes::AxisRef::Standard(
        planora_feature::planes::StdAxis::Y,
    ));
    let with = |o: RevolveOptions| {
        spec(
            sk,
            ProfileSel::Faces(vec![face.clone()]),
            axis,
            RevolveOptions {
                axis: Some(y.clone()),
                ..o
            },
        )
    };
    // +90° dreht aus der Stirnfläche heraus in die Lücke, −90° in den Ring hinein.
    assert_eq!(
        suggest_op_revolve(&s, &with(angle(90.0)), None),
        BodyOp::Join
    );
    assert_eq!(
        suggest_op_revolve(&s, &with(angle(-90.0)), None),
        BodyOp::Cut
    );
    assert_eq!(
        suggest_op_revolve(&s, &with(RevolveOptions::default()), None),
        BodyOp::Join
    );
}

#[test]
fn edit_full_to_partial_later_fillet_stays_or_errors() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let r = s
        .create_revolve(spec(sk, profiles.clone(), axis, RevolveOptions::default()))
        .unwrap();
    let solid = &s.bodies[0].solid;
    let edge = solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| planora_kernel::blend::topo::edge_uses(solid, id).len() == 2)
        .unwrap();
    let f = s
        .add_blend(
            0,
            &[edge],
            planora_feature::BlendArt::Rundung { radius: 0.5 },
            true,
        )
        .unwrap();
    assert_eq!(status(&s, f), FeatureStatus::Ok);
    let out = s
        .apply_revolve_edit(r, spec(sk, profiles, axis, angle(90.0)))
        .unwrap();
    assert_eq!(status(&s, r), FeatureStatus::Ok);
    // Der Bezug bleibt am Körper der Drehung; was sich nicht halten lässt, ist ein Fehler am
    // späteren Schritt, nie ein anderer Körper.
    assert_eq!(out.lost, 0, "{out:?}");
    assert_eq!(s.document.body_refs_of(f), vec![body(r, 0)]);
    match status(&s, f) {
        FeatureStatus::Ok | FeatureStatus::Error(_) => {}
        st => panic!("{st:?}"),
    }
}

#[test]
fn edit_op_never_retargets_silently() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles, axis) = skizze(&mut s, xy(), rect(5.0, 0.0, 15.0, 10.0), y_axis());
    let new_body = spec(sk, profiles, axis, RevolveOptions::default());
    let r = s.create_revolve(new_body.clone()).unwrap();
    let m = move_of(&mut s, body(r, 0));
    assert_eq!(status(&s, m), FeatureStatus::Ok);
    let cut = RevolveSpec {
        options: RevolveOptions {
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(q, 0)]),
            ..Default::default()
        },
        ..new_body
    };
    assert_eq!(affected_later_steps_revolve(&s, r, &cut), 1);
    let out = s.apply_revolve_edit(r, cut).unwrap();
    assert_eq!(
        out,
        EditOutcome {
            remapped: 0,
            lost: 1
        }
    );
    assert_eq!(status(&s, r), FeatureStatus::Ok);
    match status(&s, m) {
        FeatureStatus::Error(msg) => assert!(
            msg.contains(&tr!("feature-body-key-lost", name = "Rotation: Skizze 1")),
            "{msg}"
        ),
        st => panic!("Verschieben darf den Quader nicht still nehmen: {st:?}"),
    }
    assert_eq!(move_body(&s, m), body(r, 0));
}

/// Zwei Quader A (y 0…10) und B (y 20…30); Ausschneiden mit fester Liste [A, B] durch einen Ring
/// um die y-Achse, späteres Verschieben auf B (Platz 1).
fn two_box_cut(s: &mut AppState) -> (FeatureId, FeatureId, FeatureId, RevolveSpec) {
    let a = quader(s, "Quader 1", DVec3::ZERO);
    let b = quader(s, "Quader 2", DVec3::new(0.0, 20.0, 0.0));
    let (sk, profiles, axis) = skizze(s, xy(), rect(5.0, 2.0, 8.0, 28.0), y_axis());
    let sp = spec(
        sk,
        profiles,
        axis,
        RevolveOptions {
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(a, 0), body(b, 0)]),
            ..Default::default()
        },
    );
    let r = s.create_revolve(sp.clone()).unwrap();
    let m = move_of(s, body(r, 1));
    assert_eq!(status(s, m), FeatureStatus::Ok);
    let only_b = RevolveSpec {
        options: RevolveOptions {
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(b, 0)]),
            ..Default::default()
        },
        ..sp
    };
    (r, m, b, only_b)
}

#[test]
fn edit_participants_list_a_b_to_b_keeps_index_zero_on_b() {
    let mut s = AppState::new();
    let (r, m, b, only_b) = two_box_cut(&mut s);
    let key_b = s.document.body_key(body(r, 1));
    let out = s.apply_revolve_edit(r, only_b.clone()).unwrap();
    assert_eq!(
        out,
        EditOutcome {
            remapped: 1,
            lost: 0
        }
    );
    assert_eq!(move_body(&s, m), body(r, 0));
    assert_eq!(s.document.body_key(body(r, 0)), key_b);
    assert_eq!(status(&s, m), FeatureStatus::Ok);
    let _ = b;
    assert_eq!(affected_later_steps_revolve(&s, r, &only_b), 0);
}

#[test]
fn affected_later_steps_counts_the_steps_that_use_the_body() {
    let mut s = AppState::new();
    let q = quader(&mut s, "Quader 1", DVec3::ZERO);
    let (sk, profiles, axis) = skizze(&mut s, xy(), rect(5.0, 0.0, 15.0, 10.0), y_axis());
    let new_body = spec(sk, profiles, axis, RevolveOptions::default());
    let r = s.create_revolve(new_body.clone()).unwrap();
    move_of(&mut s, body(r, 0));
    move_of(&mut s, body(r, 0));
    let cut = RevolveSpec {
        options: RevolveOptions {
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(q, 0)]),
            ..Default::default()
        },
        ..new_body.clone()
    };
    assert_eq!(affected_later_steps_revolve(&s, r, &cut), 2);
    // Nur der Winkel ändert Operation und Plätze nicht.
    let partial = RevolveSpec {
        options: angle(90.0),
        ..new_body
    };
    assert_eq!(affected_later_steps_revolve(&s, r, &partial), 0);
}

#[test]
fn check_revolve_rejects_symmetric_with_target_and_bad_angles() {
    let mut s = AppState::new();
    let (sk, profiles, axis) = ring(&mut s);
    let with = |o: RevolveOptions| spec(sk, profiles.clone(), axis, o);
    let ok = |o: RevolveOptions| check_revolve(&with(o), 0.01);
    assert!(ok(angle(90.0)).is_ok());
    assert!(ok(RevolveOptions::default()).is_ok());
    for bad in [0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(ok(angle(bad)).is_err(), "{bad}");
    }
    // Symmetrisch nur mit Winkel.
    let target = RevolveOptions {
        extent: RevolveExtent::ToObject(planora_feature::ExtentTarget::Base(
            planora_feature::planes::PlaneBase::Standard(StandardPlane::XZ),
        )),
        direction: RevolveDirection::Symmetric,
        ..Default::default()
    };
    assert_eq!(
        ok(target).unwrap_err(),
        tr!("revolve-symmetric-needs-angle")
    );
    assert!(
        ok(RevolveOptions {
            direction: RevolveDirection::Symmetric,
            ..angle(90.0)
        })
        .is_ok()
    );
    // Seite 2: nur Winkel oder Bis Objekt, der Winkel gültig.
    let two = |extent, a| RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 { extent, angle: a }),
        ..angle(90.0)
    };
    assert!(ok(two(RevolveExtent::Angle, 45.0)).is_ok());
    assert!(ok(two(RevolveExtent::Angle, 0.0)).is_err());
    assert!(ok(two(RevolveExtent::Full, 45.0)).is_err());
    // Ohne Profil.
    let none = spec(
        sk,
        ProfileSel::Refs(vec![]),
        axis,
        RevolveOptions::default(),
    );
    assert!(check_revolve(&none, 0.01).is_err());
}

#[test]
fn revolve_profiles_short_form_still_works() {
    let mut s = AppState::new();
    let (sk, _, axis) = ring(&mut s);
    let r = s.revolve_profiles(sk, &[0], axis).unwrap();
    match &s.document.feature(r).unwrap().kind {
        FeatureKind::Revolve { options, .. } => assert_eq!(*options, None),
        k => panic!("{k:?}"),
    }
    assert_eq!(s.document.feature(r).unwrap().name, "Rotation: Skizze 1");
    assert_eq!(s.bodies.len(), 1);
}
