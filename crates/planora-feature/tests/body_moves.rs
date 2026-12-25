//! Schritte „Verschieben“ und „Entfernen“ für Körper (TP 9 E1).

use std::sync::Arc;

use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_feature::planes::{AxisRef, PointRef, StdAxis};
use planora_feature::*;
use planora_kernel::Curve;
use planora_math::{DQuat, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

const EPS: f64 = 1e-9;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add_box(d: &mut Document, name: &str, origin: DVec3) -> BodyRef {
    let size = v(40.0, 30.0, 20.0);
    let id = d
        .add_feature(name, FeatureKind::Box { size, origin })
        .unwrap();
    body(id, 0)
}

/// „Platte“ (0, 0, 0)–(40, 30, 20) und „Klotz“, um 100 in X daneben.
fn two_boxes() -> (Document, BodyRef, BodyRef) {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", DVec3::ZERO);
    let b = add_box(&mut d, "Klotz", v(100.0, 0.0, 0.0));
    (d, a, b)
}

fn translate(delta: DVec3) -> Motion {
    Motion::Translate {
        space: Space::Component,
        delta,
    }
}

fn moved(bodies: &[BodyRef], motion: Motion) -> FeatureKind {
    FeatureKind::MoveBodies(BodyMove {
        bodies: bodies.to_vec(),
        motion,
    })
}

fn add_move(d: &mut Document, bodies: &[BodyRef], motion: Motion) -> FeatureId {
    d.add_feature("Verschieben 1", moved(bodies, motion))
        .unwrap()
}

fn remove(d: &mut Document, r: BodyRef) -> FeatureId {
    let name = d.removal_name(r);
    d.add_feature(name, FeatureKind::RemoveBody { body: r })
        .unwrap()
}

fn fillet(d: &mut Document, r: BodyRef) -> FeatureId {
    let s = d.body(r).unwrap();
    let id = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }))
        .unwrap()
        .0;
    let edge = EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap();
    d.add_feature(
        "Rundung 1",
        FeatureKind::Verrunden {
            body: r,
            edges: vec![edge],
            art: BlendArt::Rundung { radius: 2.0 },
            tangentenkette: false,
        },
    )
    .unwrap()
}

/// Ecke `p` des Körpers `r` als Fangpunkt.
fn corner(d: &Document, r: BodyRef, p: DVec3) -> SnapRef {
    let s = d.body(r).unwrap();
    let hit = |v| s.vertices[v].point.distance(p) < EPS;
    let (id, e) = s
        .edges
        .iter()
        .find(|(_, e)| hit(e.start) || hit(e.end))
        .unwrap();
    SnapRef::Point(PointRef::EdgeEnd {
        edge: EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap(),
        end: hit(e.end),
    })
}

fn lo(d: &Document, r: BodyRef) -> DVec3 {
    let s = d.body(r).unwrap();
    s.vertices
        .iter()
        .fold(DVec3::INFINITY, |m, (_, p)| m.min(p.point))
}

fn hi(d: &Document, r: BodyRef) -> DVec3 {
    let s = d.body(r).unwrap();
    s.vertices
        .iter()
        .fold(DVec3::NEG_INFINITY, |m, (_, p)| m.max(p.point))
}

#[track_caller]
fn at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < EPS, "{got}, erwartet {want}");
}

#[track_caller]
fn ok(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
}

#[track_caller]
fn error(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(e) => e.clone(),
        s => panic!("Fehler erwartet, war {s:?}"),
    }
}

fn visible(d: &Document) -> Vec<BodyRef> {
    d.visible_bodies().iter().map(|b| b.body).collect()
}

fn invalid(text: String) -> String {
    FeatureError::InvalidInput(text).to_string()
}

#[test]
fn two_bodies_move_in_one_step() {
    let (mut d, a, b) = two_boxes();
    let m = add_move(&mut d, &[a, b], translate(v(5.0, 0.0, 0.0)));
    ok(&d, m);
    assert_eq!(visible(&d), vec![body(m, 0), body(m, 1)]);
    at(lo(&d, body(m, 0)), v(5.0, 0.0, 0.0));
    at(hi(&d, body(m, 0)), v(45.0, 30.0, 20.0));
    at(lo(&d, body(m, 1)), v(105.0, 0.0, 0.0));
    at(hi(&d, body(m, 1)), v(145.0, 30.0, 20.0));
}

#[test]
fn names_and_keys_survive_for_each_body() {
    let (mut d, a, b) = two_boxes();
    let keys = [d.body_key(a), d.body_key(b)];
    // Reihenfolge der Auswahl, nicht der Zeitleiste.
    let m = add_move(&mut d, &[b, a], translate(v(5.0, 0.0, 0.0)));
    let (nb, na) = (body(m, 0), body(m, 1));
    assert_eq!(d.body_display_name(na).as_deref(), Some("Platte"));
    assert_eq!(d.body_display_name(nb).as_deref(), Some("Klotz"));
    assert_eq!([d.body_key(na), d.body_key(nb)], keys);
    assert_eq!((d.naming_origin(na), d.naming_origin(nb)), (a, b));
    assert_eq!(d.body_creator(nb), b.feature);
    let kind = &d.feature(m).unwrap().kind;
    assert_eq!(
        [0, 1, 2].map(|i| kind.carried_body(i)),
        [Some(b), Some(a), None]
    );
}

#[test]
fn carried_body_covers_the_old_steps() {
    let (mut d, a, b) = two_boxes();
    let old = FeatureKind::Move {
        body: a,
        delta: DVec3::X,
    };
    assert_eq!(old.carried_body(0), Some(a));
    let f = fillet(&mut d, b);
    assert_eq!(d.feature(f).unwrap().kind.carried_body(0), Some(b));
    let gone = FeatureKind::RemoveBody { body: a };
    assert_eq!(gone.carried_body(0), None);
}

#[test]
fn later_steps_follow_each_moved_body() {
    let (mut d, a, b) = two_boxes();
    let f = fillet(&mut d, b);
    d.set_marker(2).unwrap();
    let m = add_move(&mut d, &[a, b], translate(v(5.0, 0.0, 0.0)));
    d.set_marker(d.features().len()).unwrap();
    match &d.feature(f).unwrap().kind {
        FeatureKind::Verrunden { body: r, .. } => assert_eq!(*r, body(m, 1)),
        k => panic!("{k:?}"),
    }
    ok(&d, f);
    at(hi(&d, body(f, 0)), v(145.0, 30.0, 20.0));
    assert_eq!(visible(&d), vec![body(m, 0), body(f, 0)]);
}

#[test]
fn a_reference_on_another_body_drives_the_motion() {
    let (mut d, a, b) = two_boxes();
    let to = corner(&d, b, v(100.0, 0.0, 0.0));
    let from = SnapRef::Point(PointRef::Origin);
    let m = add_move(&mut d, &[a], Motion::PointToPoint { from, to });
    ok(&d, m);
    at(lo(&d, body(m, 0)), v(100.0, 0.0, 0.0));
    // Der gelesene Körper bleibt stehen; ändert er sich, rechnet der Schritt neu.
    d.update(b.feature, |k| {
        if let FeatureKind::Box { origin, .. } = k {
            *origin = v(200.0, 0.0, 0.0);
        }
    })
    .unwrap();
    at(lo(&d, body(m, 0)), v(200.0, 0.0, 0.0));
}

#[test]
fn a_missing_body_names_itself() {
    let (mut d, a, b) = two_boxes();
    add_move(&mut d, &[a], translate(DVec3::X));
    let want = invalid(planora_i18n::tr!(
        "move-error-body-missing",
        name = "Platte"
    ));
    let m = add_move(&mut d, &[b, a], translate(DVec3::X));
    assert_eq!(error(&d, m), want);
    assert!(want.contains("Platte"));
    let r = remove(&mut d, a);
    assert_eq!(error(&d, r), want);
}

#[test]
fn a_huge_body_index_is_an_error_not_a_crash() {
    let (mut d, a, _) = two_boxes();
    let bad = body(a.feature, usize::MAX);
    let m = add_move(&mut d, &[bad], translate(DVec3::X));
    assert!(error(&d, m).contains("Platte"));
    let r = remove(&mut d, bad);
    assert!(error(&d, r).contains("Platte"));
}

#[test]
fn a_missing_sketch_reference_names_the_sketch() {
    let (mut d, a, _) = two_boxes();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = sk.add_point(0.0, 0.0).unwrap();
    let q = sk.add_point(10.0, 0.0).unwrap();
    sk.add_line(p, q).unwrap();
    let sketch = d
        .add_feature(
            "Bahn",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let curve = planora_sketch::CurveId::from_index(99);
    let line = AxisRef::SketchLine { sketch, curve };
    let on_curve = SnapRef::Curve {
        curve: axes::AxisEdgeRef::Sketch { sketch, curve },
        at: ucs::CurveAt::Start,
    };
    let to_origin = |from| Motion::PointToPoint {
        from,
        to: SnapRef::Point(PointRef::Origin),
    };
    let want = invalid(planora_i18n::tr!("move-error-curve-missing", name = "Bahn"));
    for motion in [
        Motion::Rotate {
            axis: LineRef::Axis(line.clone()),
            angle_deg: 10.0,
        },
        Motion::Along {
            dir: DirRef::Axis(line),
            distance: 5.0,
        },
        to_origin(on_curve),
    ] {
        let m = add_move(&mut d, &[a], motion);
        assert_eq!(error(&d, m), want);
        d.delete(m).unwrap();
    }
    let point = PointRef::SketchPoint {
        sketch,
        point: planora_sketch::PointId::from_index(99),
    };
    let m = add_move(&mut d, &[a], to_origin(SnapRef::Point(point)));
    assert_eq!(
        error(&d, m),
        invalid(planora_i18n::tr!("move-error-point-missing", name = "Bahn"))
    );
    d.delete(m).unwrap();
    // Profil einer anderen Skizze: In „Bahn“ gibt es seine Kurven nicht.
    let mut other = Sketch::new(Frame::WORLD, "Andere", Tolerance::default());
    other.add_rectangle(DVec2::ZERO, DVec2::splat(5.0)).unwrap();
    let profile = SnapRef::Profile {
        sketch,
        profile: ProfileSel::Refs(other.profiles().refs),
    };
    let m = add_move(&mut d, &[a], to_origin(profile));
    assert_eq!(
        error(&d, m),
        invalid(planora_i18n::tr!(
            "move-error-profile-missing",
            name = "Bahn"
        ))
    );
}

#[test]
fn the_same_body_twice_is_rejected() {
    let (mut d, a, b) = two_boxes();
    let m = add_move(&mut d, &[a, b, a], translate(DVec3::X));
    assert_eq!(
        error(&d, m),
        invalid(planora_i18n::tr!("move-error-body-twice", name = "Platte"))
    );
    assert_eq!(visible(&d), vec![a, b]);
}

#[test]
fn joining_two_moved_bodies_earlier_names_the_joined_body() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", DVec3::ZERO);
    let b = add_box(&mut d, "Klotz", v(20.0, 0.0, 0.0));
    let m = add_move(&mut d, &[a, b], translate(DVec3::X));
    d.set_marker(2).unwrap();
    let u = d
        .add_feature(
            "Vereinigen 1",
            FeatureKind::Boolean {
                target: a,
                tool: b,
                op: planora_kernel::BoolOp::Union,
            },
        )
        .unwrap();
    d.set_marker(d.features().len()).unwrap();
    ok(&d, u);
    // Beide Plätze bleiben stehen, damit sich spätere Bezüge nicht verschieben.
    match &d.feature(m).unwrap().kind {
        FeatureKind::MoveBodies(k) => assert_eq!(k.bodies, vec![body(u, 0); 2]),
        k => panic!("{k:?}"),
    }
    let want = planora_i18n::tr!("move-error-body-twice", name = "Vereinigen 1");
    assert_eq!(error(&d, m), invalid(want));
}

#[test]
fn an_empty_selection_is_rejected() {
    let (mut d, a, b) = two_boxes();
    let m = add_move(&mut d, &[], translate(DVec3::X));
    assert_eq!(
        error(&d, m),
        invalid(planora_i18n::tr!("move-error-no-body"))
    );
    assert_eq!(visible(&d), vec![a, b]);
}

#[test]
fn the_result_stays_inside_the_range() {
    let (mut d, a, _) = two_boxes();
    // Der Betrag selbst ist erlaubt, die verschobene Ecke nicht mehr.
    let m = add_move(&mut d, &[a], translate(v(MAX_COORD_MM, 0.0, 0.0)));
    let body_out = FeatureError::OutOfRange(planora_i18n::tr!("feature-what-body"));
    assert_eq!(error(&d, m), body_out.to_string());
    let move_out = FeatureError::OutOfRange(planora_i18n::tr!("feature-what-move")).to_string();
    for motion in [
        translate(v(0.0, 2.0 * MAX_COORD_MM, 0.0)),
        Motion::Free {
            rotation: DQuat::IDENTITY,
            translation: v(0.0, 0.0, f64::NAN),
        },
        Motion::Along {
            dir: DirRef::Axis(AxisRef::Standard(StdAxis::X)),
            distance: f64::INFINITY,
        },
        Motion::PointToPosition {
            point: SnapRef::Point(PointRef::Origin),
            space: Space::Design,
            position: v(-2.0 * MAX_COORD_MM, 0.0, 0.0),
        },
    ] {
        let m = add_move(&mut d, &[a], motion);
        assert_eq!(error(&d, m), move_out);
    }
}

#[test]
fn formulas_drive_distance_and_angle() {
    use FieldKey::{Abstand, Winkel, X, Y, Z};
    let x_axis = || AxisRef::Standard(StdAxis::X);
    let z_axis = || AxisRef::Standard(StdAxis::Z);
    let origin = || SnapRef::Point(PointRef::Origin);
    // Bewegung, Formeln und erwartete kleinste Ecke der Hüllbox.
    type Case = (Motion, Vec<(FieldKey, &'static str)>, DVec3);
    let cases: Vec<Case> = vec![
        (
            Motion::Along {
                dir: DirRef::Axis(x_axis()),
                distance: 0.0,
            },
            vec![(Abstand, "a")],
            v(7.0, 0.0, 0.0),
        ),
        (
            Motion::Rotate {
                axis: LineRef::Axis(z_axis()),
                angle_deg: 0.0,
            },
            vec![(Winkel, "w")],
            v(-30.0, 0.0, 0.0),
        ),
        (
            translate(DVec3::ZERO),
            vec![(X, "a"), (Y, "2*a"), (Z, "3*a")],
            v(7.0, 14.0, 21.0),
        ),
        (
            Motion::PointToPosition {
                point: origin(),
                space: Space::Design,
                position: DVec3::ZERO,
            },
            vec![(X, "a"), (Y, "2*a"), (Z, "3*a")],
            v(7.0, 14.0, 21.0),
        ),
    ];
    for (motion, formulas, want) in cases {
        let mut d = Document::new();
        d.add_parameter("a", "7", ParamUnit::Length, "").unwrap();
        d.add_parameter("w", "90", ParamUnit::Angle, "").unwrap();
        let a = add_box(&mut d, "Platte", DVec3::ZERO);
        let kind = moved(&[a], motion);
        let keys: Vec<FieldKey> = formulas.iter().map(|(k, _)| *k).collect();
        assert_eq!(field_keys(&kind), keys);
        let texts = formulas.iter().map(|(k, t)| (*k, t.to_string())).collect();
        let m = d.add_feature_with_formulas("V", kind, texts).unwrap();
        ok(&d, m);
        at(lo(&d, body(m, 0)), want);
    }
    for motion in [
        Motion::Free {
            rotation: DQuat::IDENTITY,
            translation: DVec3::X,
        },
        Motion::PointToPoint {
            from: origin(),
            to: origin(),
        },
    ] {
        assert!(field_keys(&moved(&[], motion)).is_empty());
    }
    let labels = [X, Y, Z].map(|k| field_label(&moved(&[], translate(DVec3::X)), k));
    assert_eq!(labels, ["Abstand X", "Abstand Y", "Abstand Z"]);
}

#[test]
fn removing_hides_the_body_and_deleting_brings_it_back() {
    let (mut d, a, b) = two_boxes();
    let r = remove(&mut d, a);
    ok(&d, r);
    assert_eq!(d.feature(r).unwrap().name, "Körper entfernen-Platte");
    assert_eq!(visible(&d), vec![b]);
    assert_eq!(d.body_tips(), vec![b.feature]);
    d.delete(r).unwrap();
    assert_eq!(visible(&d), vec![a, b]);
}

/// Jeder sichtbare Körper gehört zur Kette einer Spitze.
#[track_caller]
fn tips_cover_visible(d: &Document, tips: &[FeatureId]) {
    assert_eq!(d.body_tips(), tips);
    for r in visible(d) {
        assert!(tips.iter().any(|t| d.chain(*t).contains(&r.feature)));
    }
}

#[test]
fn the_other_moved_body_keeps_a_tip() {
    let (mut d, a, b) = two_boxes();
    let m = add_move(&mut d, &[a, b], translate(DVec3::X));
    tips_cover_visible(&d, &[m]);
    remove(&mut d, body(m, 1));
    assert_eq!(visible(&d), vec![body(m, 0)]);
    tips_cover_visible(&d, &[m]);
    remove(&mut d, body(m, 0));
    tips_cover_visible(&d, &[]);
}

#[test]
fn removing_a_filleted_body_keeps_the_tip_of_the_other() {
    let (mut d, a, b) = two_boxes();
    let m = add_move(&mut d, &[a, b], translate(DVec3::X));
    let f = fillet(&mut d, body(m, 1));
    tips_cover_visible(&d, &[m, f]);
    remove(&mut d, body(f, 0));
    assert_eq!(visible(&d), vec![body(m, 0)]);
    tips_cover_visible(&d, &[m]);
}

#[test]
fn removing_one_body_of_an_extrusion_keeps_its_tip() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for x in [0.0, 50.0] {
        let lo = DVec2::new(x, 0.0);
        sk.add_rectangle(lo, lo + DVec2::splat(10.0)).unwrap();
    }
    let profiles = ProfileSel::Refs(sk.profiles().refs);
    let sketch = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch,
                profiles,
                height: 5.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    assert_eq!(visible(&d), vec![body(e, 0), body(e, 1)]);
    remove(&mut d, body(e, 1));
    assert_eq!(visible(&d), vec![body(e, 0)]);
    tips_cover_visible(&d, &[e]);
}

#[test]
fn a_removal_without_effect_leaves_the_tip() {
    let (mut d, a, b) = two_boxes();
    let r = remove(&mut d, a);
    tips_cover_visible(&d, &[b.feature]);
    d.set_marker(2).unwrap();
    tips_cover_visible(&d, &[a.feature, b.feature]);
    d.set_marker(3).unwrap();
    d.set_suppressed(r, true).unwrap();
    tips_cover_visible(&d, &[a.feature, b.feature]);
}

#[test]
fn the_marker_before_remove_shows_the_body() {
    let (mut d, a, b) = two_boxes();
    remove(&mut d, a);
    d.set_marker(2).unwrap();
    assert_eq!(visible(&d), vec![a, b]);
    d.set_marker(3).unwrap();
    assert_eq!(visible(&d), vec![b]);
}

#[test]
fn using_a_removed_body_is_an_error() {
    let (mut d, a, _) = two_boxes();
    let f = fillet(&mut d, a);
    d.set_marker(2).unwrap();
    let r = remove(&mut d, a);
    d.set_marker(d.features().len()).unwrap();
    let step = d.feature(r).unwrap().name.clone();
    let want = invalid(planora_i18n::tr!(
        "move-error-body-removed",
        name = "Platte",
        step = step
    ));
    // Der spätere Schritt wird nicht umgehängt, sondern nennt den Grund.
    assert_eq!(error(&d, f), want);
    let m = add_move(&mut d, &[a], translate(DVec3::X));
    assert_eq!(error(&d, m), want);
    d.delete(m).unwrap();
    d.delete(r).unwrap();
    ok(&d, f);
}

#[test]
fn a_mesh_body_is_rejected_with_a_reason() {
    let (mut d, a, _) = two_boxes();
    let mesh = Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    let n = d
        .add_mesh_body("Netz", mesh, MeshTransform::default())
        .unwrap();
    let want = FeatureError::MeshBodyLocked.to_string();
    let m = add_move(&mut d, &[a, body(n, 0)], translate(DVec3::X));
    assert_eq!(error(&d, m), want);
    let r = remove(&mut d, body(n, 0));
    assert_eq!(error(&d, r), want);
    assert_eq!(d.visible_meshes().len(), 1);
}

#[test]
fn a_body_that_is_only_read_blocks_reordering() {
    let (mut d, a, b) = two_boxes();
    let c = add_box(&mut d, "Block", v(0.0, 100.0, 0.0));
    // `m` bewegt nur „Platte“, liest aber eine Ecke von „Klotz“; `free` liest nichts Fremdes.
    let to = corner(&d, b, v(100.0, 0.0, 0.0));
    let from = SnapRef::Point(PointRef::Origin);
    let m = add_move(&mut d, &[a], Motion::PointToPoint { from, to });
    let free = add_move(&mut d, &[c], translate(DVec3::X));
    let r = remove(&mut d, b);
    for id in [m, free, r] {
        ok(&d, id);
    }
    let check = d.move_check();
    let behind = |id| check.check(&d, &[id], DropTarget::End, DropGroup::Outside);
    assert!(behind(m).is_err());
    assert!(behind(free).is_ok());
}
