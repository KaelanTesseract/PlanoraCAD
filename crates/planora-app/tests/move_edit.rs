//! „Verschieben“ nachträglich bearbeiten (TP 9 E1, O11): Das Fenster „Verschieben/Kopieren“ öffnet
//! mit den Werten des Schritts, zeigt die Körper davor und ändert den Schritt an seiner Stelle.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};
use planora_app::app::{self, PlanoraApp};
use planora_app::browser;
use planora_app::commands::{self, Origin};
use planora_app::feature_dialog::FeatureDialog;
use planora_app::history_bar;
use planora_app::keymap::Action;
use planora_app::move_dialog::{MoveDialog, MoveDirection, MoveField, MoveSlot, MoveType};
use planora_app::plane_dialog::PlaneClick;
use planora_app::snap_pick::snap_candidates;
use planora_app::state::AppState;
use planora_app::theme;
use planora_app::workspace::Workspace;
use planora_feature::axes::{AxisDef, AxisFeature};
use planora_feature::planes::{AxisRef, PlaneBase, StdAxis};
use planora_feature::{
    BlendArt, BodyMove, BodyRef, DirRef, EdgeRef, FeatureId, FeatureKind, FeatureStatus, FieldKey,
    Formulas, LineRef, Motion, SnapRef, Space, StandardPlane,
};
use planora_kernel::Curve;
use planora_math::{DQuat, DVec3, Tolerance};
use planora_project::config::Config;
use planora_project::convert::encode_version;
use planora_render::{FaceRef, Pick};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Quader „A“ (0–40, 0–30, 0–20), „B“ (ab x = 100) und „C“ (ab x = 200).
fn boxes() -> (Workspace, [BodyRef; 3]) {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let bodies = [("A", 0.0), ("B", 100.0), ("C", 200.0)].map(|(name, x)| {
        let kind = FeatureKind::Box {
            size: v(40.0, 30.0, 20.0),
            origin: v(x, 0.0, 0.0),
        };
        body(s.document.add_feature(name, kind).unwrap(), 0)
    });
    settled(&mut w);
    (w, bodies)
}

/// Übernimmt eine Änderung am Dokument als Schritt.
fn settled(w: &mut Workspace) {
    st(w).refresh();
    w.observe_history(false);
}

fn add(w: &mut Workspace, kind: FeatureKind) -> FeatureId {
    let id = st(w).document.add_feature("Verschieben 1", kind).unwrap();
    settled(w);
    id
}

fn add_move(w: &mut Workspace, bodies: &[BodyRef], motion: Motion) -> FeatureId {
    let bodies = bodies.to_vec();
    add(w, FeatureKind::MoveBodies(BodyMove { bodies, motion }))
}

fn old_move(w: &mut Workspace, body: BodyRef) -> FeatureId {
    let delta = v(5.0, 0.0, 0.0);
    add(w, FeatureKind::Move { body, delta })
}

fn by_x(x: f64) -> Motion {
    Motion::Translate {
        space: Space::Component,
        delta: v(x, 0.0, 0.0),
    }
}

fn z_axis() -> LineRef {
    LineRef::Axis(AxisRef::Standard(StdAxis::Z))
}

/// Rundung einer geraden Kante von `r`.
fn fillet(w: &mut Workspace, r: BodyRef) -> FeatureId {
    let s = st(w).document.body(r).unwrap();
    let line = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }));
    let edge = EdgeRef::from_edge(s, line.unwrap().0, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Verrunden {
        body: r,
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: false,
    };
    let id = st(w).document.add_feature("Rundung 1", kind).unwrap();
    settled(w);
    id
}

/// Doppelklick in der Zeitleiste.
fn open(w: &mut Workspace, id: FeatureId) {
    history_bar::open_step(w, id);
    w.observe_history(false);
    assert_eq!(dialog(w).editing(), Some(id));
}

fn dialog(w: &mut Workspace) -> &mut MoveDialog {
    st(w).move_dialog.as_mut().expect("Fenster")
}

/// Führt `f` mit dem offenen Fenster und dem Zustand aus.
fn with<R>(w: &mut Workspace, f: impl FnOnce(&mut MoveDialog, &mut AppState) -> R) -> R {
    let s = st(w);
    let mut d = s.move_dialog.take().expect("Fenster");
    let out = f(&mut d, s);
    s.move_dialog = Some(d);
    out
}

/// „OK“ wie im Programm: Das Fenster schließt, das Bild endet.
fn confirm(w: &mut Workspace) {
    with(w, |d, s| {
        assert!(d.ready(s), "{:?}", d.preview(s));
        d.ok(s).unwrap();
        MoveDialog::finish(s);
    });
    st(w).move_dialog = None;
    w.observe_history(false);
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn kind(w: &mut Workspace, id: FeatureId) -> FeatureKind {
    st(w).document.feature(id).unwrap().kind.clone()
}

fn min_of(s: &AppState, r: BodyRef) -> DVec3 {
    let j = s.body_index(r).expect("Körper sichtbar");
    s.body_extent(j).unwrap().min
}

#[track_caller]
fn at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 1e-9, "{got}, erwartet {want}");
}

#[track_caller]
fn all_ok(w: &mut Workspace) {
    for f in st(w).document.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
}

/// Klick auf eine Fläche von `r` im gerade gezeigten Stand.
fn click(s: &AppState, r: BodyRef) -> PlaneClick {
    let body = s.body_index(r).expect("Körper sichtbar");
    let face = s.bodies[body].solid.faces.iter().next().unwrap().0;
    PlaneClick::View(Pick::Face(FaceRef { body, face }))
}

/// Ecke von `r` als Fangpunkt.
fn corner(s: &AppState, r: BodyRef) -> SnapRef {
    let body = s.body_index(r).unwrap();
    let edge = s.bodies[body].solid.edges.iter().next().unwrap().0;
    let pick = Pick::Vertex {
        body,
        edge,
        end: false,
    };
    snap_candidates(s, &pick)[0].snap.clone()
}

/// Klick auf die Ecke, die [`corner`] liefert.
fn corner_click(s: &AppState, r: BodyRef) -> PlaneClick {
    let body = s.body_index(r).unwrap();
    let edge = s.bodies[body].solid.edges.iter().next().unwrap().0;
    PlaneClick::View(Pick::Vertex {
        body,
        edge,
        end: false,
    })
}

#[test]
fn editing_shows_no_copy_field_and_a_fixed_object_type() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    open(&mut w, m);
    let d = dialog(&mut w);
    assert!(d.object_locked());
    assert!(!d.fields().contains(&MoveField::Copy));
    d.set_copy(true);
    assert!(!d.copy());
    assert_eq!(d.title(), "„Verschieben 1“ bearbeiten");
    // Ein neuer Aufruf hat das Feld wieder.
    app::open_move(&mut w);
    let s = st(&mut w);
    let bodies = [body(m, 0)];
    assert_eq!(s.move_dialog.as_ref().unwrap().bodies(), []);
    let d = MoveDialog::after_paste(s, bodies.to_vec());
    assert!(!d.object_locked() && d.fields().contains(&MoveField::Copy));
}

#[test]
fn free_edits_add_to_the_old_pose() {
    let (mut w, [a, b, _]) = boxes();
    // Drehung um 90° um Z, dann 10 in X: A liegt bei x −20…10, y 0…40.
    let motion = Motion::Free {
        rotation: DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        translation: v(10.0, 0.0, 0.0),
    };
    let m = add_move(&mut w, &[a, b], motion);
    at(min_of(st(&mut w), body(m, 0)), v(-20.0, 0.0, 0.0));
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert_eq!(d.move_type(), MoveType::Free);
        for key in [FieldKey::X, FieldKey::Y, FieldKey::Z, FieldKey::WinkelZ] {
            assert!(d.text(s, key).starts_with('0'), "{}", d.text(s, key));
        }
        // Der Drehpunkt sitzt an der bewegten Ecke des ersten Körpers.
        at(d.triad().shown().origin, v(10.0, 0.0, 0.0));
        d.set_text(s, FieldKey::X, "7");
    });
    confirm(&mut w);
    at(min_of(st(&mut w), body(m, 0)), v(-13.0, 0.0, 0.0));
    let FeatureKind::MoveBodies(BodyMove {
        motion: Motion::Free { translation, .. },
        ..
    }) = kind(&mut w, m)
    else {
        panic!("freie Verschiebung")
    };
    at(translation, v(17.0, 0.0, 0.0));
}

#[test]
fn type_and_selection_can_change() {
    let (mut w, [a, b, c]) = boxes();
    let m = add_move(&mut w, &[a, b], by_x(5.0));
    let (on_a, on_b, on_c) = (
        fillet(&mut w, body(m, 0)),
        fillet(&mut w, body(m, 1)),
        fillet(&mut w, c),
    );
    let steps = undo_len(&w);
    open(&mut w, m);
    with(&mut w, |d, s| {
        // A heraus, C dazu.
        for r in [a, c] {
            let click = click(s, r);
            assert!(d.take_click(s, click), "{:?}", d.error());
        }
        assert_eq!(d.bodies(), [b, c]);
        d.set_type(s, MoveType::Rotate);
        d.set_active(MoveSlot::Axis);
        assert!(!d.ready(s));
    });
    with(&mut w, |d, s| {
        assert!(d.take_click(s, axis_click(s, b)), "{:?}", d.error());
        d.set_text(s, FieldKey::Winkel, "90");
    });
    confirm(&mut w);
    let refs = |w: &mut Workspace, id| st(w).document.body_refs_of(id)[0];
    assert_eq!(refs(&mut w, on_a), a);
    assert_eq!(refs(&mut w, on_b), body(m, 0));
    assert_eq!(refs(&mut w, on_c), body(m, 1));
    all_ok(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
}

/// Eine gerade Kante von `r`.
fn axis_click(s: &AppState, r: BodyRef) -> PlaneClick {
    let body = s.body_index(r).unwrap();
    let line = s.bodies[body]
        .solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }));
    let edge = line.unwrap().0;
    PlaneClick::View(Pick::Edge(planora_render::EdgeRef { body, edge }))
}

#[test]
fn confirming_an_old_move_changes_nothing() {
    let (mut w, [a, ..]) = boxes();
    let m = old_move(&mut w, a);
    st(&mut w)
        .document
        .update_with_formulas(
            m,
            |_| {},
            Formulas::from([(FieldKey::Y, "2*3".to_string())]),
        )
        .unwrap();
    settled(&mut w);
    let (before, steps) = (st(&mut w).snapshot(), undo_len(&w));
    let version = st(&mut w).document.feature(m).unwrap().version();
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert_eq!(d.move_type(), MoveType::Translate);
        assert_eq!(d.text(s, FieldKey::Y), "2*3");
    });
    confirm(&mut w);
    let after = st(&mut w).snapshot();
    assert!(after.same_content(&before));
    let now = st(&mut w).document.feature(m).unwrap().version();
    assert_eq!(now, version, "nicht geschrieben");
    assert_eq!(
        encode_version(&after).unwrap(),
        encode_version(&before).unwrap()
    );
    assert_eq!(undo_len(&w), steps);
}

/// Jede Art der Bewegung kommt unverändert wieder heraus, auch mit Formel und krummer Drehung.
#[test]
fn confirming_any_motion_changes_nothing() {
    let (mut w, [a, b, _]) = boxes();
    let s = st(&mut w);
    let motions = [
        Motion::Free {
            rotation: DQuat::from_euler(planora_math::EulerRot::XYZ, 0.3, 1.1, -2.0),
            translation: v(1.0 / 3.0, -7.7, 1e-3),
        },
        Motion::Translate {
            space: Space::Design,
            delta: v(1.0 / 3.0, 0.0, -2.0),
        },
        Motion::Along {
            dir: DirRef::Axis(AxisRef::Standard(StdAxis::Y)),
            distance: 1.0 / 7.0,
        },
        Motion::Rotate {
            axis: z_axis(),
            angle_deg: 100.0 / 3.0,
        },
        Motion::PointToPoint {
            from: corner(s, a),
            to: corner(s, b),
        },
        Motion::PointToPosition {
            point: corner(s, b),
            space: Space::Design,
            position: v(0.1, 1.0 / 3.0, 9.0),
        },
    ];
    for motion in motions {
        let m = add_move(&mut w, &[a, b], motion.clone());
        let (before, steps) = (st(&mut w).snapshot(), undo_len(&w));
        let version = |w: &mut Workspace| st(w).document.feature(m).unwrap().version();
        let old = version(&mut w);
        open(&mut w, m);
        confirm(&mut w);
        assert_eq!(version(&mut w), old, "nicht geschrieben: {motion:?}");
        assert!(st(&mut w).snapshot().same_content(&before), "{motion:?}");
        assert_eq!(undo_len(&w), steps, "{motion:?}");
        st(&mut w).document.delete(m).unwrap();
        settled(&mut w);
    }
}

#[test]
fn an_old_move_keeps_its_kind_with_a_new_distance_or_body() {
    let (mut w, [a, b, _]) = boxes();
    let m = old_move(&mut w, a);
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.set_text(s, FieldKey::X, "8");
        for r in [a, b] {
            assert!(d.take_click(s, click(s, r)));
        }
    });
    confirm(&mut w);
    let want = FeatureKind::Move {
        body: b,
        delta: v(8.0, 0.0, 0.0),
    };
    assert_eq!(kind(&mut w, m), want);
}

#[test]
fn an_old_move_with_a_rotation_becomes_a_new_step_in_place() {
    let (mut w, [a, ..]) = boxes();
    let m = old_move(&mut w, a);
    let f = fillet(&mut w, body(m, 0));
    let steps = undo_len(&w);
    let before = st(&mut w).snapshot();
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.set_type(s, MoveType::Free);
        d.set_text(s, FieldKey::WinkelZ, "90");
    });
    confirm(&mut w);
    let doc = &st(&mut w).document;
    assert_eq!(doc.index_of(m), Some(3));
    let step = doc.feature(m).unwrap();
    assert_eq!(step.name, "Verschieben 1");
    assert!(matches!(&step.kind, FeatureKind::MoveBodies(b) if b.bodies == [a]));
    assert_eq!(doc.body_refs_of(f), [body(m, 0)]);
    all_ok(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    let tab = w.active_tab_mut();
    assert_eq!(tab.undo_label(), Some("Verschieben".to_string()));
    tab.undo().unwrap();
    assert!(st(&mut w).snapshot().same_content(&before));
}

#[test]
fn editing_hides_the_result_and_shows_the_input() {
    let (mut w, [a, b, _]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let f = fillet(&mut w, body(m, 0));
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.sync(s).unwrap();
        // Wie beim Anlegen: der Körper davor, die Bewegung nur als Vorschau.
        assert!(s.body_index(body(m, 0)).is_none() && s.body_index(body(f, 0)).is_none());
        at(min_of(s, a), DVec3::ZERO);
        let moved = s.moved_bodies().expect("Vorschau");
        assert_eq!(moved.bodies, [s.body_index(a).unwrap()]);
        assert!(!moved.keep_original);
        at(
            s.move_preview.as_ref().unwrap().matrix.w_axis.truncate(),
            v(5.0, 0.0, 0.0),
        );
    });
    confirm(&mut w);
    let s = st(&mut w);
    assert!(s.body_index(body(f, 0)).is_some() && s.body_index(a).is_none());
    assert!(s.body_index(b).is_some() && s.move_preview.is_none());
}

/// Abbrechen stellt alles genau wieder her, gleich wo der Marker steht.
#[test]
fn cancel_restores_marker_and_visibility() {
    for marker in [1, 3, 4, 5] {
        let (mut w, [a, b, _]) = boxes();
        let m = add_move(&mut w, &[a, b], by_x(5.0));
        fillet(&mut w, body(m, 1));
        let s = st(&mut w);
        let mut eyes = s.document.visibility().clone();
        eyes.bodies.insert(s.document.body_key(body(m, 0)));
        s.document.set_visibility(eyes);
        s.document.set_marker(marker).unwrap();
        settled(&mut w);
        let (before, steps) = (st(&mut w).snapshot(), undo_len(&w));
        open(&mut w, m);
        assert!(
            st(&mut w).snapshot().same_content(&before),
            "Bild beim Bearbeiten"
        );
        with(&mut w, |d, s| {
            d.clear_bodies();
            d.take_click(s, click(s, b));
            d.set_text(s, FieldKey::X, "77");
            let _ = d.sync(s);
        });
        w.active_tab_mut().close_construct_dialog();
        w.observe_history(false);
        let s = st(&mut w);
        assert_eq!(s.document.marker(), marker);
        assert!(s.edit_marker.is_none() && s.construct_editing.is_none());
        assert!(s.document.snapshot().same_content(&before), "{marker}");
        assert_eq!(undo_len(&w), steps);
    }
}

/// Der Schritt dreht um eine Kante von B; B ist danach unterdrückt.
fn lost_axis() -> (Workspace, FeatureId, BodyRef) {
    let (mut w, [a, b, c]) = boxes();
    let s = &st(&mut w).document;
    let solid = s.body(b).unwrap();
    let line = solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }));
    let edge = EdgeRef::from_edge(solid, line.unwrap().0, &Tolerance::default()).unwrap();
    let motion = Motion::Rotate {
        axis: LineRef::Axis(AxisRef::Edge(edge)),
        angle_deg: 90.0,
    };
    let m = add_move(&mut w, &[a], motion);
    st(&mut w).document.set_suppressed(b.feature, true).unwrap();
    settled(&mut w);
    let status = &st(&mut w).document.feature(m).unwrap().status;
    assert!(!matches!(status, FeatureStatus::Ok), "{status:?}");
    (w, m, c)
}

#[test]
fn a_lost_axis_locks_ok_until_it_is_chosen_again() {
    let (mut w, m, c) = lost_axis();
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert_eq!(d.move_type(), MoveType::Rotate);
        assert_eq!(d.active(), MoveSlot::Axis);
        let e = d.preview(s).unwrap_err().text();
        assert!(
            e.starts_with("„Achse“ lässt sich nicht mehr bestimmen"),
            "{e}"
        );
        assert!(!d.ready(s));
        assert!(d.take_click(s, axis_click(s, c)), "{:?}", d.error());
        assert!(d.ready(s));
    });
    confirm(&mut w);
    let s = st(&mut w);
    assert_eq!(s.document.feature(m).unwrap().status, FeatureStatus::Ok);
}

#[test]
fn a_lost_axis_does_not_matter_after_changing_the_type() {
    let (mut w, m, _) = lost_axis();
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.set_type(s, MoveType::Translate);
        d.set_text(s, FieldKey::X, "3");
        assert!(d.ready(s));
    });
    confirm(&mut w);
    let s = st(&mut w);
    assert_eq!(s.document.feature(m).unwrap().status, FeatureStatus::Ok);
}

/// Entfernt `body` vor dem Schritt an Platz 3.
fn remove_before(w: &mut Workspace, body: BodyRef) {
    let doc = &mut st(w).document;
    doc.set_marker(3).unwrap();
    let name = "Körper entfernen 1";
    doc.add_feature(name, FeatureKind::RemoveBody { body })
        .unwrap();
    doc.set_marker(5).unwrap();
    settled(w);
}

/// Ein entfernter Körper fällt nicht still aus dem Schritt.
#[test]
fn a_lost_body_is_named_and_can_be_replaced() {
    let (mut w, [a, b, c]) = boxes();
    let m = add_move(&mut w, &[a, b], by_x(5.0));
    remove_before(&mut w, b);
    open(&mut w, m);
    with(&mut w, |d, s| {
        let _ = d.sync(s);
        assert_eq!(d.bodies(), [a, b]);
        let e = d.preview(s).unwrap_err().text();
        assert!(e.contains("„B“"), "{e}");
        assert!(!d.ready(s));
        assert!(d.take_click(s, click(s, c)));
        assert_eq!(d.bodies(), [a, c]);
    });
    confirm(&mut w);
    all_ok(&mut w);
}

/// Handtest I2-Rest: Am Platz eines verlorenen Körpers liegt ein anderer. Nur die ausdrückliche
/// Wahl macht ihn zum Ziel, auch wenn es derselbe Platz ist.
#[test]
fn another_body_in_the_same_place_needs_an_explicit_choice() {
    use planora_feature::{
        BodyOp, ExtrudeOptions, ExtrudeStart, Participants, ProfileSel, SketchFeature, SketchPlane,
    };
    use planora_math::{DVec2, Frame};
    let mut w = Workspace::new(None, Config::default());
    let doc = &mut st(&mut w).document;
    let mut boxed = |name: &str, origin: DVec3| {
        let size = DVec3::splat(10.0);
        let kind = FeatureKind::Box { size, origin };
        doc.add_feature(name, kind).unwrap()
    };
    let a = boxed("Quader 1", v(0.0, 20.0, 0.0));
    let b = boxed("Quader 2", DVec3::ZERO);
    let mut sk = planora_sketch::model::Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(4.0, 24.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = doc.add_feature("Skizze 1", sketch).unwrap();
    let options = |on: FeatureId| {
        Some(Box::new(ExtrudeOptions {
            start: ExtrudeStart::Offset(-5.0),
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body(on, 0)]),
            ..Default::default()
        }))
    };
    let cut = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 30.0,
        taper: 0.0,
        options: options(b),
    };
    let e = doc.add_feature("Extrusion 1", cut).unwrap();
    let slot = body(e, 0);
    let delta = v(0.0, 0.0, 50.0);
    let m = doc
        .add_feature("Verschieben 1", FeatureKind::Move { body: slot, delta })
        .unwrap();
    doc.set_suppressed(b, true).unwrap();
    doc.update(e, |kind| {
        if let FeatureKind::Extrude { options: o, .. } = kind {
            *o = options(a);
        }
    })
    .unwrap();
    settled(&mut w);
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert!(!d.ready(s), "anderer Körper am selben Platz");
        let click = click(s, slot);
        assert!(d.take_click(s, click));
        assert_eq!(d.bodies(), [slot]);
        assert!(d.ready(s));
    });
    confirm(&mut w);
    let doc = &st(&mut w).document;
    assert_eq!(doc.feature(m).unwrap().status, FeatureStatus::Ok);
    assert_eq!(kind(&mut w, m), FeatureKind::Move { body: slot, delta });
    let doc = &st(&mut w).document;
    assert_eq!(
        doc.remembered_body_key(m, slot),
        Some(doc.body_key(body(a, 0)))
    );
}

#[test]
fn a_move_that_cannot_be_computed_changes_nothing() {
    let (mut w, [a, ..]) = boxes();
    let motion = Motion::Free {
        rotation: DQuat::IDENTITY,
        translation: v(5.0, 0.0, 0.0),
    };
    let m = add_move(&mut w, &[a], motion);
    let (before, steps) = (st(&mut w).snapshot(), undo_len(&w));
    open(&mut w, m);
    with(&mut w, |d, s| {
        // Das Feld ist im Bereich, mit der alten Lage zusammen ist es zu weit.
        d.set_text(s, FieldKey::X, "1000000000");
        assert!(d.ok(s).is_err());
        assert!(d.error().is_some());
        assert!(s.edit_marker.is_some(), "Fenster bleibt offen");
        assert!(s.snapshot().same_content(&before));
        assert_eq!(s.document.marker(), 3, "weiter der Stand davor");
        d.set_text(s, FieldKey::X, "10");
    });
    w.observe_history(false);
    assert_eq!(undo_len(&w), steps);
    // Mit einem gültigen Wert geht es im selben Fenster weiter.
    confirm(&mut w);
    assert_eq!(undo_len(&w), steps + 1);
    at(min_of(st(&mut w), body(m, 0)), v(15.0, 0.0, 0.0));
}

/// Ein Fangpunkt an einem Körper, der inzwischen unterdrückt ist.
#[test]
fn a_lost_point_is_named_and_can_be_chosen_again() {
    let slots = [
        (MoveSlot::From, "Ursprungspunkt"),
        (MoveSlot::To, "Zielpunkt"),
        (MoveSlot::Point, "Punkt"),
    ];
    for (slot, label) in slots {
        let (mut w, [a, b, c]) = boxes();
        let s = st(&mut w);
        let (from, to) = (corner(s, b), corner(s, c));
        let motion = match slot {
            MoveSlot::Point => Motion::PointToPosition {
                point: from,
                space: Space::Design,
                position: v(1.0, 2.0, 3.0),
            },
            _ => Motion::PointToPoint { from, to },
        };
        let m = add_move(&mut w, &[a], motion);
        let lost = if slot == MoveSlot::To { c } else { b };
        let doc = &mut st(&mut w).document;
        doc.set_suppressed(lost.feature, true).unwrap();
        settled(&mut w);
        open(&mut w, m);
        with(&mut w, |d, s| {
            assert_eq!(d.active(), slot);
            let e = d.preview(s).unwrap_err().text();
            let want = format!("„{label}“ lässt sich nicht mehr bestimmen");
            assert!(e.starts_with(&want), "{e}");
            assert!(!d.ready(s));
            assert!(d.take_click(s, corner_click(s, a)), "{:?}", d.error());
            if slot == MoveSlot::Point {
                // Wie beim Anlegen zeigen die Felder jetzt, wo der neue Punkt liegt.
                assert!(!d.ready(s));
                d.set_text(s, FieldKey::X, "50");
            }
            assert!(d.ready(s), "{slot:?}: {:?}", d.preview(s));
        });
        confirm(&mut w);
        let f = st(&mut w).document.feature(m).unwrap();
        assert_eq!(f.status, FeatureStatus::Ok);
    }
}

/// Vierteldrehung um Z mit Verschiebung.
fn turned() -> Motion {
    Motion::Free {
        rotation: DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        translation: v(10.0, 0.0, 0.0),
    }
}

/// Fehlt der erste Körper, sitzt der Drehpunkt an der bewegten Ecke des ersten, den es gibt.
#[test]
fn the_pivot_skips_a_lost_first_body() {
    // B liegt noch im Schritt; seine Ecke (100, 0, 0) kommt nach (10, 100, 0).
    let (mut w, [a, b, _]) = boxes();
    let m = add_move(&mut w, &[a, b], turned());
    remove_before(&mut w, a);
    open(&mut w, m);
    with(&mut w, |d, s| {
        let _ = d.sync(s);
        at(d.triad().shown().origin, v(10.0, 100.0, 0.0));
    });
    // Der einzige Körper fehlt: Der neu gewählte setzt ihn.
    let (mut w, [a, _, c]) = boxes();
    let m = add_move(&mut w, &[a], turned());
    remove_before(&mut w, a);
    open(&mut w, m);
    with(&mut w, |d, s| {
        assert!(d.take_click(s, click(s, c)));
        at(d.triad().shown().origin, v(10.0, 200.0, 0.0));
        // Nach einer Eingabe bleibt er stehen.
        d.set_text(s, FieldKey::X, "4");
        let _ = d.sync(s);
        d.clear_bodies();
        assert!(d.take_click(s, click(s, body(st_box(s), 0))));
        at(d.triad().triad.origin, v(10.0, 200.0, 0.0));
    });
}

/// Das Feature von Quader „B“.
fn st_box(s: &AppState) -> FeatureId {
    s.document.features()[1].id
}

/// Ein anderer Typ und zurück: Die alte Lage gilt wieder, Eingaben kommen dazu (O11).
#[test]
fn back_to_the_free_type_restores_the_old_pose() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], turned());
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.set_type(s, MoveType::Rotate);
        d.set_type(s, MoveType::Translate);
        at(d.triad().total().w_axis.truncate(), DVec3::ZERO);
        d.set_type(s, MoveType::Free);
        at(d.triad().shown().origin, v(10.0, 0.0, 0.0));
        assert!(d.ready(s));
        assert_eq!(d.motion(s).unwrap().0, turned());
        d.set_text(s, FieldKey::X, "7");
    });
    confirm(&mut w);
    at(min_of(st(&mut w), body(m, 0)), v(-13.0, 0.0, 0.0));
}

/// Verschwindet der Schritt, schließt das Fenster.
#[test]
fn the_window_closes_when_its_step_disappears() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    open(&mut w, m);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    theme::apply(&ctx, true);
    let kept = |w: &mut Workspace| {
        with(w, |d, s| {
            let mut keep = false;
            let out = ctx.run_ui(egui::RawInput::default(), |ui| keep = d.show(ui.ctx(), s));
            out.drop_without_applying_deltas();
            keep
        })
    };
    assert!(kept(&mut w));
    st(&mut w).document.delete(m).unwrap();
    st(&mut w).refresh();
    assert!(!kept(&mut w));
}

/// Zeitleiste, Baum und direkter Aufruf öffnen dasselbe Fenster; Werte aus dem Fenster
/// „Parameter“ stehen darin und umgekehrt.
#[test]
fn every_way_opens_the_same_window_with_the_same_values() {
    let (mut w, [a, b, _]) = boxes();
    let new = add_move(&mut w, &[b], by_x(5.0));
    let old = old_move(&mut w, a);
    for id in [new, old] {
        let formulas = Formulas::from([(FieldKey::X, "3+4".to_string())]);
        let doc = &mut st(&mut w).document;
        doc.update_with_formulas(id, |_| {}, formulas).unwrap();
        settled(&mut w);
        let mut shown = Vec::new();
        for way in 0..3 {
            match way {
                0 => history_bar::open_step(&mut w, id),
                1 => {
                    let tab = w.active_tab_mut();
                    browser::edit(&mut tab.state, id);
                    let id = tab.state.edit_request.take().unwrap();
                    tab.open_edit(id);
                }
                _ => w.active_tab_mut().open_edit(id),
            }
            w.observe_history(false);
            let tab = w.active_tab();
            assert!(tab.feature_dialog.is_none() && tab.edit_window_open());
            shown.push(with(&mut w, |d, s| {
                assert_eq!(d.editing(), Some(id));
                (d.text(s, FieldKey::X), s.document.marker())
            }));
            assert!(w.active_tab_mut().cancel_edit_window());
        }
        let at = st(&mut w).document.index_of(id).unwrap();
        assert_eq!(shown, vec![("3+4".to_string(), at); 3]);
        assert!(FeatureDialog::new(st(&mut w), id).is_none());
        // Ein neuer Text im Fenster wird die Formel des Schritts.
        open(&mut w, id);
        with(&mut w, |d, s| d.set_text(s, FieldKey::X, "2*8"));
        confirm(&mut w);
        let f = st(&mut w).document.feature(id).unwrap();
        assert_eq!(f.formulas()[&FieldKey::X], "2*8");
        assert_eq!(
            planora_feature::formulas::field_value(&f.kind, FieldKey::X),
            Some(16.0)
        );
    }
}

/// Eine Änderung im Fenster „Parameter“ schließt das Fenster: Seine Werte wären veraltet.
#[test]
fn a_parameter_change_closes_the_window() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    open(&mut w, m);
    w.active_tab_mut().after_parameter_change();
    let s = st(&mut w);
    assert!(s.move_dialog.is_none() && s.edit_marker.is_none());
}

#[test]
fn a_changed_step_is_not_overwritten() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    open(&mut w, m);
    with(&mut w, |d, s| {
        let new = BodyMove {
            bodies: vec![a],
            motion: by_x(9.0),
        };
        s.document.edit_move(m, new, Formulas::new(), &[]).unwrap();
        d.set_text(s, FieldKey::X, "1");
        assert!(d.ok(s).is_err());
    });
    assert!(matches!(kind(&mut w, m), FeatureKind::MoveBodies(b) if b.motion == by_x(9.0)));
}

/// Was im Verlauf erst danach kommt, ist keine Achse, auch nicht aus dem Baum.
#[test]
fn later_geometry_is_rejected() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let [xy, xz] = [StandardPlane::XY, StandardPlane::XZ].map(PlaneBase::Standard);
    let def = AxisDef::TwoPlanes(xy, xz);
    let later = add(&mut w, FeatureKind::Axis(AxisFeature { def }));
    open(&mut w, m);
    with(&mut w, |d, s| {
        for (kind, slot) in [
            (MoveType::Rotate, MoveSlot::Axis),
            (MoveType::Translate, MoveSlot::Direction),
        ] {
            d.set_type(s, kind);
            d.set_direction(MoveDirection::Pick);
            d.set_active(slot);
            assert!(!d.take_click(s, PlaneClick::View(Pick::Axis(later))));
            assert!(d.error().is_some());
        }
    });
}

#[test]
fn editing_leaves_the_remembered_type_alone() {
    let (mut w, [a, ..]) = boxes();
    let motion = Motion::Along {
        dir: DirRef::Axis(AxisRef::Standard(StdAxis::Y)),
        distance: 4.0,
    };
    let m = add_move(&mut w, &[a], motion);
    let memory = st(&mut w).move_memory;
    open(&mut w, m);
    with(&mut w, |d, s| {
        d.sync(s).unwrap();
        assert_eq!(d.direction(), MoveDirection::Pick);
        d.set_text(s, FieldKey::Abstand, "6");
    });
    confirm(&mut w);
    assert_eq!(st(&mut w).move_memory, memory);
}

/// Neue Befehle arbeiten nicht mit dem Stand vor dem Schritt.
#[test]
fn move_paste_and_remove_end_the_edit_first() {
    let (mut w, [a, b, _]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let begin = |w: &mut Workspace| {
        open(w, m);
        with(w, |d, s| d.sync(s).map(|_| ())).unwrap();
    };
    begin(&mut w);
    app::open_move(&mut w);
    let s = st(&mut w);
    assert_eq!(s.document.marker(), 4);
    let d = s.move_dialog.as_ref().unwrap();
    assert_eq!((d.editing(), d.bodies()), (None, &[body(m, 0)][..]));
    w.active_tab_mut().close_construct_dialog();

    begin(&mut w);
    assert_eq!(st(&mut w).copy_bodies(), 1);
    app::paste_bodies(&mut w);
    w.observe_history(false);
    let doc = &st(&mut w).document;
    let last = doc.features().last().unwrap();
    assert!(matches!(&last.kind, FeatureKind::CopyBodies(c) if c.bodies().eq([body(m, 0)])));
    w.active_tab_mut().close_construct_dialog();

    begin(&mut w);
    commands::run_action_from(&mut w, Action::RemoveBody, Origin::Menu);
    w.observe_history(false);
    let doc = &st(&mut w).document;
    let last = doc.features().last().unwrap();
    assert_eq!(last.kind, FeatureKind::RemoveBody { body: body(m, 0) });
    assert!(st(&mut w).body_index(b).is_some());
    all_ok(&mut w);
}

/// Anlegen, freie Verschiebung ohne Bewegung: Ein ungültiges Feld kostet die anderen nicht.
#[test]
fn a_first_body_click_keeps_the_fields_while_one_is_invalid() {
    let (mut w, [a, ..]) = boxes();
    let s = st(&mut w);
    s.set_body_selection(vec![0]);
    let mut d = MoveDialog::new(s);
    d.set_text(s, FieldKey::X, "5");
    d.set_text(s, FieldKey::Y, "5+");
    d.clear_bodies();
    let first = |d: &mut MoveDialog, s: &mut AppState| {
        let _ = d.sync(s);
        let click = click(s, a);
        let p = s.plane_pick.as_mut().unwrap();
        (p.clicked, p.hit) = (Some(click), Some(v(7.0, 0.0, 20.0)));
        let _ = d.sync(s);
        assert_eq!(d.bodies(), [a]);
    };
    first(&mut d, s);
    assert_eq!(d.text(s, FieldKey::X), "5");
    assert_eq!(d.text(s, FieldKey::Y), "5+");
    assert_eq!(d.triad().triad.origin, v(7.0, 0.0, 20.0));
    // Sind alle gültig und ruht der Körper, beginnen sie bei 0.
    d.set_text(s, FieldKey::X, "0");
    d.set_text(s, FieldKey::Y, "0*4");
    d.clear_bodies();
    first(&mut d, s);
    assert_ne!(d.text(s, FieldKey::Y), "0*4");
}

/// Die ganze App ohne Fenster: Doppelklick-Weg, Esc und Enter.
#[test]
fn escape_cancels_and_enter_confirms_in_the_app() {
    let (mut w, [a, ..]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    theme::apply(&ctx, true);
    PlanoraApp::setup_context(&ctx);
    let mut app = PlanoraApp::for_tests(w);
    let mut time = 0.0;
    let mut frames = |app: &mut PlanoraApp, key: Option<Key>| {
        let mut texts = String::new();
        for n in 0..4 {
            time += 1.0 / 60.0;
            let events = key.filter(|_| n == 0).map(|key| Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::default(),
            });
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
                time: Some(time),
                events: events.into_iter().collect(),
                ..Default::default()
            };
            let mut f = eframe::Frame::_new_kittest();
            let out = ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
            texts = common::join(&common::collect_seen(&out.shapes));
            out.drop_without_applying_deltas();
        }
        texts
    };
    frames(&mut app, None);
    let steps = undo_len(app.ws_mut());
    for (key, x, undo) in [(Key::Escape, 5.0, 0), (Key::Enter, 12.0, 1)] {
        browser::edit(st(app.ws_mut()), m);
        let texts = frames(&mut app, None);
        assert!(texts.contains("„Verschieben 1“ bearbeiten"), "{texts}");
        assert!(!texts.contains("Kopie erstellen"));
        assert_eq!(st(app.ws_mut()).construct_editing, Some(m));
        with(app.ws_mut(), |d, s| d.set_text(s, FieldKey::X, "12"));
        frames(&mut app, Some(key));
        let s = st(app.ws_mut());
        assert!(s.move_dialog.is_none() && s.move_preview.is_none());
        assert!(s.construct_editing.is_none() && s.edit_marker.is_none());
        at(min_of(s, body(m, 0)), v(x, 0.0, 0.0));
        assert_eq!(undo_len(app.ws_mut()), steps + undo, "{key:?}");
    }
}

/// Gibt es nichts einzufügen oder lässt sich eine offene Skizze nicht beenden, läuft die
/// Bearbeitung weiter.
#[test]
fn a_paste_that_cannot_happen_keeps_the_edit() {
    let (mut w, [a, b, _]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let s = st(&mut w);
    s.set_body_selection(vec![s.body_index(b).unwrap()]);
    assert_eq!(s.copy_bodies(), 1);
    s.remove_bodies().unwrap();
    open(&mut w, m);
    app::paste_bodies(&mut w);
    let s = st(&mut w);
    assert_eq!(s.info, Some(planora_i18n::tr!("body-paste-gone")));
    assert_eq!(s.editing_body_step(), Some(m));
}

/// Ein späterer Schritt hätte den kopierten Körper verbraucht, scheitert aber: Der Körper steht am
/// Ende des Verlaufs, und „Einfügen“ beendet die Bearbeitung wie sonst auch.
#[test]
fn a_paste_ignores_a_later_step_that_fails() {
    let (mut w, [a, b, c]) = boxes();
    let m = add_move(&mut w, &[a], by_x(5.0));
    let s = st(&mut w);
    // Die Schnittmenge zweier getrennter Quader ist leer.
    let kind = FeatureKind::Boolean {
        target: b,
        tool: c,
        op: planora_kernel::BoolOp::Intersection,
    };
    let fails = s.document.add_feature("Kombinieren 1", kind).unwrap();
    settled(&mut w);
    let s = st(&mut w);
    let status = &s.document.feature(fails).unwrap().status;
    assert!(matches!(status, FeatureStatus::Error(_)), "{status:?}");
    s.set_body_selection(vec![s.body_index(c).unwrap()]);
    assert_eq!(s.copy_bodies(), 1);
    let steps = s.document.features().len();
    open(&mut w, m);
    app::paste_bodies(&mut w);
    let s = st(&mut w);
    assert_eq!(s.info, None);
    assert!(s.edit_marker.is_none());
    assert_eq!(s.document.features().len(), steps + 1);
    let last = s.document.features().last().unwrap();
    let FeatureKind::CopyBodies(copy) = &last.kind else {
        panic!("{:?}", last.kind)
    };
    assert_eq!(copy.bodies().collect::<Vec<_>>(), [c]);
}

/// Lässt sich die bearbeitete Skizze nicht beenden, bleibt sie offen, und nichts entsteht.
#[test]
fn a_paste_waits_for_a_sketch_that_cannot_close() {
    use planora_app::state::StandardPlane;
    let (mut w, [_, b, _]) = boxes();
    let s = st(&mut w);
    let xy = planora_feature::SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(xy).unwrap();
    s.try_close_sketch().unwrap();
    s.create_box(DVec3::splat(3.0)).unwrap();
    s.set_body_selection(vec![s.body_index(b).unwrap()]);
    assert_eq!(s.copy_bodies(), 1);
    history_bar::open_step(&mut w, sketch);
    let s = st(&mut w);
    let steps = s.document.features().len();
    let edit = s.edit_marker;
    assert!(edit.is_some());
    let dim = {
        let sk = s.session_sketch_mut().unwrap().1;
        let p = sk.add_point(0.0, 0.0).unwrap();
        let q = sk.add_point(1.0, 0.0).unwrap();
        sk.add_line(p, q).unwrap();
        sk.add_constraint(planora_sketch::ConstraintKind::Distance(p, q, 1.0))
            .unwrap()
    };
    let draft = s.sketch_draft.as_mut().unwrap();
    draft.formulas.insert(dim, "gibt_es_nicht * 2".to_string());
    app::paste_bodies(&mut w);
    let s = st(&mut w);
    assert_eq!(s.open_sketch_id(), Some(sketch));
    assert_eq!(s.edit_marker, edit);
    assert_eq!(s.document.features().len(), steps);
}
