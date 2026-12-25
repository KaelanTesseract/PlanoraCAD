//! Schritt „Körper kopieren/einfügen“ (TP 9 E1).

use std::collections::HashSet;
use std::sync::Arc;

use planora_drawing::parts::BodyKey;
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Curve;
use planora_kernel::blend::topo::role_label;
use planora_material::{builtin, builtin_appearance, library};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

const EPS: f64 = 1e-9;

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add_box(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    body(d.add_feature(name, kind).unwrap(), 0)
}

fn copy(d: &mut Document, bodies: &[BodyRef]) -> FeatureId {
    let id = d.add_body_copy("Kopie", bodies).unwrap();
    ok(d, id);
    id
}

fn move_x(d: &mut Document, r: BodyRef, x: f64) -> BodyRef {
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![r],
        motion: Motion::Translate {
            space: Space::Component,
            delta: DVec3::new(x, 0.0, 0.0),
        },
    });
    body(d.add_feature("Verschieben 1", kind).unwrap(), 0)
}

fn remove(d: &mut Document, r: BodyRef) -> FeatureId {
    let name = d.removal_name(r);
    d.add_feature(name, FeatureKind::RemoveBody { body: r })
        .unwrap()
}

fn fillet(d: &mut Document, r: BodyRef) -> BodyRef {
    let s = d.body(r).unwrap();
    let id = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }))
        .unwrap()
        .0;
    let edge = EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Verrunden {
        body: r,
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: false,
    };
    let f = d.add_feature("Rundung 1", kind).unwrap();
    ok(d, f);
    body(f, 0)
}

fn sketch_on(d: &mut Document, plane: SketchPlane, sketch: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane,
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

/// Ein Schritt mit zwei Körpern: zwei getrennte Quadrate (x 0–10 und 20–30), 10 hoch.
fn two_from_one_step(d: &mut Document) -> [BodyRef; 2] {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for x in [0.0, 20.0] {
        sk.add_rectangle(DVec2::new(x, 0.0), DVec2::new(x + 10.0, 10.0))
            .unwrap();
    }
    let refs = sk.profiles().refs;
    let sketch = sketch_on(d, SketchPlane::Standard(StandardPlane::XY), sk);
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 10.0,
        taper: 0.0,
        options: None,
    };
    let e = d.add_feature("Extrusion 1", kind).unwrap();
    assert_eq!(visible(d), [body(e, 0), body(e, 1)]);
    [body(e, 0), body(e, 1)]
}

fn bounds(d: &Document, r: BodyRef) -> (DVec3, DVec3) {
    let points = d.body(r).unwrap().vertices.iter().map(|(_, v)| v.point);
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

#[track_caller]
fn same_place(d: &Document, a: BodyRef, b: BodyRef) {
    let ((alo, ahi), (blo, bhi)) = (bounds(d, a), bounds(d, b));
    assert!(alo.distance(blo) < EPS && ahi.distance(bhi) < EPS);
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

fn name(d: &Document, r: BodyRef) -> String {
    d.body_display_name(r).unwrap()
}

/// Oberseite des Körpers `r` als stabiler Bezug.
fn top(d: &Document, r: BodyRef) -> FaceRef {
    let s = d.body(r).unwrap();
    let id = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().unwrap().role.starts_with("Deckel"))
        .unwrap()
        .0;
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn set_height(d: &mut Document, r: BodyRef, height: f64) {
    d.update(r.feature, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = height;
        }
    })
    .unwrap();
}

#[test]
fn the_copy_stands_beside_the_original() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let b = add_box(&mut d, "Klotz", 100.0);
    let edits = d.edit_count();
    let c = copy(&mut d, &[a, b]);
    assert_eq!(d.edit_count(), edits + 1, "ein Schritt");
    assert_eq!(visible(&d), [a, b, body(c, 0), body(c, 1)]);
    same_place(&d, a, body(c, 0));
    same_place(&d, b, body(c, 1));
    assert!(d.consumed_by(c).is_empty());
}

#[test]
fn the_copy_follows_the_original() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = body(copy(&mut d, &[a]), 0);
    assert_eq!(bounds(&d, c).1.z, 20.0);
    set_height(&mut d, a, 30.0);
    assert_eq!(bounds(&d, c).1.z, 30.0);
}

#[test]
fn copy_names_append_one() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Neu", 0.0);
    let first = body(copy(&mut d, &[a]), 0);
    assert_eq!(name(&d, first), "Neu (1)");
    // Noch einmal das Original: „Neu (1)“ ist vergeben.
    let second = body(copy(&mut d, &[a]), 0);
    assert_eq!(name(&d, second), "Neu (1) (1)");
    let third = body(copy(&mut d, &[first]), 0);
    assert_eq!(name(&d, third), "Neu (1) (1) (1)");

    d.rename(a.feature, "Alt").unwrap();
    d.delete(second.feature).unwrap();
    assert_eq!(name(&d, first), "Neu (1)");
    assert_eq!(name(&d, third), "Neu (1) (1) (1)");
    assert_eq!(d.copy_name(a), "Alt (1)");
}

#[test]
fn names_within_one_step_are_distinct() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Neu", 0.0);
    let b = add_box(&mut d, "Neu", 100.0);
    let c = copy(&mut d, &[a, b]);
    assert_eq!(name(&d, body(c, 0)), "Neu (1)");
    assert_eq!(name(&d, body(c, 1)), "Neu (1) (1)");
}

#[test]
fn a_moved_copy_keeps_its_name_and_key() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Neu", 0.0);
    let c = body(copy(&mut d, &[a]), 0);
    let m = move_x(&mut d, c, 50.0);
    assert_eq!(name(&d, m), "Neu (1)");
    assert_eq!(d.naming_origin(m), c);
    assert_eq!(d.body_key(m), d.body_key(c));
    assert_ne!(d.body_key(c), d.body_key(a));
    assert_eq!(visible(&d), [a, m]);
}

#[test]
fn renaming_one_copy_leaves_the_others() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let c = copy(&mut d, &[a, b]);
    let moved = move_x(&mut d, body(c, 1), 5.0);
    let step = d.feature(c).unwrap().name.clone();
    let before = d.snapshot();
    let edits = d.edit_count();

    d.rename_body(moved, "Deckplatte").unwrap();
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(name(&d, moved), "Deckplatte");
    assert_eq!(name(&d, body(c, 0)), "A (1)");
    assert_eq!(name(&d, b), "B");
    assert_eq!(d.feature(c).unwrap().name, step);
    // Derselbe Name ist keine Änderung, ein leerer ist ungültig.
    d.rename_body(moved, "Deckplatte").unwrap();
    assert_eq!(d.edit_count(), edits + 1);
    assert!(d.rename_body(moved, "  ").is_err());

    d.restore(before).unwrap();
    assert_eq!(name(&d, moved), "B (1)");

    // Der Schritt behält seinen eigenen Namen; ein anderer Körper heißt wie sein Feature.
    d.rename(c, "Kopien").unwrap();
    assert_eq!(name(&d, body(c, 0)), "A (1)");
    d.rename_body(a, "Platte").unwrap();
    assert_eq!(d.feature(a.feature).unwrap().name, "Platte");
}

#[test]
fn material_and_appearance_are_taken_once() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let steel = builtin("steel").unwrap().clone();
    let other = library().iter().find(|m| m.id != steel.id).unwrap().clone();
    let [red, blue, green] = ["paint-red", "paint-blue", "paint-green"]
        .map(|id| builtin_appearance(id).unwrap().clone());
    let key = d.body_key(a);
    let face = top(&d, a);
    d.assign_material(&[key], &steel);
    d.assign_appearance(&[key], &red);
    d.assign_face_appearance(&[(key, face.clone())], &blue);

    let edits = d.edit_count();
    let c = body(copy(&mut d, &[a]), 0);
    assert_eq!(d.edit_count(), edits + 1, "ein Rückgängig-Schritt");
    let copied = d.body_key(c);
    let check = |d: &Document| {
        assert_eq!(d.body_material(copied).unwrap().id, steel.id);
        assert_eq!(d.body_appearance(copied).unwrap().id, red.id);
        let looks = d.body_face_appearances(copied, d.body(c).unwrap());
        assert_eq!(looks.len(), 1);
        assert_eq!(looks[0].1.id, blue.id);
        let role = &d.body(c).unwrap().faces[looks[0].0]
            .tag
            .as_ref()
            .unwrap()
            .role;
        assert!(role.starts_with("Deckel"), "{role}");
    };
    check(&d);

    // Danach sind beide unabhängig.
    d.assign_material(&[key], &other);
    d.assign_appearance(&[key], &green);
    d.assign_face_appearance(&[(key, face)], &green);
    check(&d);
    // Das Ergebnis lässt sich als Bild sichern und zurückholen.
    let s = d.snapshot();
    d.delete(c.feature).unwrap();
    d.restore(s).unwrap();
    check(&d);
}

#[test]
fn a_plain_body_gives_a_plain_copy() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    copy(&mut d, &[a]);
    assert!(d.materials().assigned.is_empty());
    assert!(d.appearances().is_default());
}

#[test]
fn a_sketch_on_the_copy_stays_on_the_copy() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = body(copy(&mut d, &[a]), 0);
    let face = top(&d, c);
    assert_eq!(face.origin, c.feature.0);
    let sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let on_copy = sketch_on(&mut d, SketchPlane::OnFace(face), sketch.clone());
    let face = top(&d, a);
    let on_original = sketch_on(&mut d, SketchPlane::OnFace(face), sketch);
    // Vor den Skizzen fährt die Kopie weg: Nur ihre Skizze fährt mit.
    d.set_marker(2).unwrap();
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![c],
        motion: Motion::Translate {
            space: Space::Component,
            delta: DVec3::new(0.0, 0.0, 70.0),
        },
    });
    d.add_feature("Verschieben 1", kind).unwrap();
    d.set_marker(d.features().len()).unwrap();
    let height = |id| {
        ok(&d, id);
        d.sketch_of(id).unwrap().frame().origin.z
    };
    assert!((height(on_copy) - 90.0).abs() < EPS);
    assert!((height(on_original) - 20.0).abs() < EPS);
}

#[test]
fn face_tags_of_original_and_copy_never_collide() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let f = fillet(&mut d, a);
    let first = copy(&mut d, &[f, b]);
    let again = copy(&mut d, &[body(first, 0), body(first, 1), f]);
    let bodies = visible(&d);
    assert_eq!(bodies.len(), 7);
    let mut seen = HashSet::new();
    for r in bodies {
        for (_, face) in d.body(r).unwrap().faces.iter() {
            let tag = face.tag.as_ref().unwrap();
            if [first, again].contains(&r.feature) {
                assert_eq!(tag.origin, r.feature.0);
            }
            assert!(seen.insert((tag.origin, tag.role.clone())), "{tag:?}");
        }
    }
    // Bei jeder Neuberechnung gleich.
    let roles = |d: &Document| -> Vec<String> {
        let s = d.body(body(again, 0)).unwrap();
        let tags = s.faces.iter().map(|(_, f)| f.tag.clone().unwrap().role);
        tags.collect()
    };
    let before = roles(&d);
    set_height(&mut d, a, 25.0);
    ok(&d, again);
    assert_eq!(roles(&d), before);
}

#[test]
fn a_fillet_on_a_copy_is_still_a_fillet() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let f = fillet(&mut d, a);
    let role = |d: &Document, r: BodyRef| {
        let s = d.body(r).unwrap();
        let mut tags = s.faces.iter().map(|(_, f)| f.tag.clone().unwrap().role);
        tags.find(|r| r.starts_with("Rundung")).unwrap()
    };
    let original = role(&d, f);
    let first = body(copy(&mut d, &[f]), 0);
    let second = body(copy(&mut d, &[first]), 0);
    for r in [first, second] {
        let copied = role(&d, r);
        assert_ne!(copied, original);
        assert_eq!(role_label(&copied), role_label(&original));
    }
}

#[test]
fn a_copy_can_be_worked_on() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = body(copy(&mut d, &[a]), 0);
    let f = fillet(&mut d, c);
    assert_eq!(name(&d, f), "Platte (1)");
    assert_eq!(visible(&d), [a, f]);
}

#[test]
fn a_lost_face_of_a_copy_is_named_without_the_suffix() {
    let e = FeatureError::FaceNotFound {
        origin: 7,
        role: planora_kernel::copy_role("Deckel", 0, 3),
    };
    let plain = FeatureError::FaceNotFound {
        origin: 7,
        role: "Deckel".into(),
    };
    assert_eq!(e.to_string(), plain.to_string());
}

#[test]
fn later_steps_stay_with_the_original() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let m = move_x(&mut d, a, 5.0);
    d.set_marker(1).unwrap();
    let c = body(copy(&mut d, &[a]), 0);
    d.set_marker(3).unwrap();
    assert_eq!(visible(&d), [m, c]);
    assert!(matches!(
        &d.feature(m.feature).unwrap().kind,
        FeatureKind::MoveBodies(k) if k.bodies == [a]
    ));
}

/// Ein Schritt, der vor der Kopie eingefügt wird, gehört auch zu ihrem Original.
#[test]
fn the_copy_reads_the_step_inserted_before_it() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = body(copy(&mut d, &[a]), 0);
    d.set_marker(1).unwrap();
    let m = move_x(&mut d, a, 5.0);
    d.set_marker(3).unwrap();
    ok(&d, c.feature);
    same_place(&d, c, m);
}

#[test]
fn a_consumer_never_moves_before_the_copy_it_would_break() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = copy(&mut d, &[a]);
    let m = move_x(&mut d, a, 5.0).feature;
    assert!(d.order_violations(&[a.feature, c, m]).is_empty());
    assert_eq!(d.order_violations(&[a.feature, m, c]).len(), 1);
}

#[test]
fn original_and_copy_both_have_a_tip() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = copy(&mut d, &[a]);
    assert_eq!(d.body_tips(), [a.feature, c]);
    let m = move_x(&mut d, body(c, 0), 5.0);
    assert_eq!(d.body_tips(), [a.feature, m.feature]);
}

/// Von zwei Körpern eines Schritts ist einer kopiert, der andere entfernt: Die Kopie führt das
/// Original nicht fort, es braucht eine eigene Spitze.
#[test]
fn a_copy_is_no_tip_for_its_original() {
    let mut d = Document::new();
    let [first, second] = two_from_one_step(&mut d);
    let c = copy(&mut d, &[first]);
    remove(&mut d, second);
    assert_eq!(visible(&d), [first, body(c, 0)]);
    assert_eq!(d.body_tips(), [first.feature, c]);
}

/// Von zwei Körpern eines Schritts ist einer kopiert, der andere verschoben: Das Original gehört
/// weder der Kopie noch dem Verschieben, auch nicht mit dem Marker vor dem Verschieben.
#[test]
fn each_body_of_a_step_has_its_own_end() {
    let mut d = Document::new();
    let [first, second] = two_from_one_step(&mut d);
    let c = body(copy(&mut d, &[first]), 0);
    let m = move_x(&mut d, second, 5.0);
    for marker in [d.features().len(), d.features().len() - 1] {
        d.set_marker(marker).unwrap();
        assert_eq!(d.body_tips(), [first.feature, c.feature, m.feature]);
        let ends = d.body_ends();
        assert_eq!(ends.open(), [first, c, m]);
        assert_eq!(ends.end(first), first);
        assert_eq!(ends.end(second), m);
        assert_eq!(ends.end(c), c);
        assert_eq!(d.end_of_step(first.feature), Some(first));
    }
}

/// Die Kette eines Körpers geht in Schritten mit mehreren Körpern nur seinen eigenen Weg.
#[test]
fn the_chain_of_a_body_skips_its_neighbours() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let b = add_box(&mut d, "Klotz", 100.0);
    let c = copy(&mut d, &[a, b]);
    assert_eq!(d.body_chain(body(c, 0)), [a.feature, c]);
    assert_eq!(d.body_chain(body(c, 1)), [b.feature, c]);
    let m = move_x(&mut d, body(c, 1), 5.0);
    assert_eq!(d.body_chain(m), [b.feature, c, m.feature]);
    assert_eq!(d.body_tips(), [a.feature, b.feature, c, m.feature]);
    // Ein kopierter und dann verschobener Körper führt zum Verschieben, nicht zur Kopie.
    let moved = move_x(&mut d, a, 5.0);
    assert_eq!(d.end_of_step(a.feature), Some(moved));
}

/// Die Enden eines Schritts folgen nur seinen eigenen Körpern, nicht Kopien und nicht Körpern,
/// die auf ihnen aufbauen.
#[test]
fn the_ends_of_a_step_follow_its_own_bodies() {
    let mut d = Document::new();
    let [first, second] = two_from_one_step(&mut d);
    let a = add_box(&mut d, "Platte", 0.0);
    let c = copy(&mut d, &[first, a]);
    let v = fillet(&mut d, second);
    let m = move_x(&mut d, body(c, 1), 5.0);
    let plane = SketchPlane::OnFace(top(&d, a));
    let empty = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let sk = sketch_on(&mut d, plane, empty);
    assert_eq!(d.ends_of_step(first.feature), [first, v]);
    assert_eq!(d.ends_of_step(a.feature), [a]);
    assert_eq!(d.ends_of_step(c), [body(c, 0), m]);
    assert_eq!(d.ends_of_step(v.feature), [v]);
    assert_eq!(d.ends_of_step(sk), []);
    // Unterdrückt führt das Verschieben den Körper weiter.
    d.set_suppressed(m.feature, true).unwrap();
    assert_eq!(d.ends_of_step(m.feature), [m]);
    assert_eq!(d.ends_of_step(c), [body(c, 0), m]);
}

/// Die Art eines Körpers kommt durch alle Kopien vom Original.
#[test]
fn the_shape_of_a_copy_comes_from_its_source() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let first = body(copy(&mut d, &[a]), 0);
    let moved = move_x(&mut d, first, 5.0);
    let second = body(copy(&mut d, &[moved]), 0);
    assert_eq!(d.naming_origin(second), second);
    assert_eq!(d.shape_origin(second), a);
    assert_eq!(d.shape_origin(a), a);
}

/// Wie oben ohne Kopie: Von zwei Körpern eines Schritts ist einer entfernt, auf dem anderen
/// entsteht aus einer Skizze ein neuer Körper. Beide brauchen ihre eigene Spitze.
#[test]
fn a_body_from_a_sketch_on_the_remaining_body_has_its_own_tip() {
    let mut d = Document::new();
    let [first, second] = two_from_one_step(&mut d);
    remove(&mut d, second);
    let face = top(&d, first);
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(5.0, 5.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let sketch = sketch_on(&mut d, SketchPlane::OnFace(face), sk);
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 5.0,
        taper: 0.0,
        options: None,
    };
    let new = d.add_feature("Extrusion 2", kind).unwrap();
    ok(&d, new);
    assert_eq!(visible(&d), [first, body(new, 0)]);
    assert_eq!(d.body_tips(), [first.feature, new]);
}

#[test]
fn a_missing_body_names_itself() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = copy(&mut d, &[a]);
    d.set_marker(1).unwrap();
    let r = remove(&mut d, a);
    d.set_marker(3).unwrap();
    let step = d.feature(r).unwrap().name.clone();
    let text = tr!("move-error-body-removed", name = "Platte", step = step);
    assert_eq!(error(&d, c), FeatureError::InvalidInput(text).to_string());

    // Schon beim Anlegen: Fehler mit Namen, das Dokument bleibt, wie es ist.
    let edits = d.edit_count();
    let step = d.feature(r).unwrap().name.clone();
    let removed = tr!("move-error-body-removed", name = "Platte", step = step);
    assert_eq!(
        d.add_body_copy("Kopie", &[a]).unwrap_err(),
        FeatureError::InvalidInput(removed)
    );
    assert_eq!(d.edit_count(), edits);
    let b = add_box(&mut d, "Klotz", 0.0);
    move_x(&mut d, b, 5.0);
    let missing = tr!("move-error-body-missing", name = "Klotz");
    assert_eq!(
        d.add_body_copy("Kopie", &[b]).unwrap_err(),
        FeatureError::InvalidInput(missing)
    );
}

#[test]
fn an_empty_selection_is_rejected() {
    let mut d = Document::new();
    let want = FeatureError::InvalidInput(tr!("move-error-no-body"));
    assert_eq!(d.add_body_copy("Kopie", &[]).unwrap_err(), want);
    assert!(d.features().is_empty());
}

#[test]
fn a_mesh_body_is_rejected_with_a_reason() {
    let mut d = Document::new();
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
    let locked = FeatureError::MeshBodyLocked;
    assert_eq!(d.add_body_copy("Kopie", &[body(n, 0)]).unwrap_err(), locked);
    let items = vec![CopyItem {
        body: body(n, 0),
        name: "Netz (1)".into(),
    }];
    let kind = FeatureKind::CopyBodies(BodyCopy { items });
    let c = d.add_feature("Kopie", kind).unwrap();
    assert_eq!(error(&d, c), locked.to_string());
}

/// Wechselt das Original sein Profil, wandert ein Bezug auf die Kopie nie still auf die
/// gleichnamige Fläche des anderen Profils (auch bei der Kopie einer Kopie).
#[test]
fn profile_change_never_moves_a_reference_on_the_copy() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for x in [0.0, 20.0] {
        sk.add_rectangle(DVec2::new(x, 0.0), DVec2::new(x + 10.0, 10.0))
            .unwrap();
    }
    let refs = sk.profiles().refs;
    let sketch = sketch_on(&mut d, SketchPlane::Standard(StandardPlane::XY), sk);
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(vec![refs[0].clone()]),
        height: 10.0,
        taper: 0.0,
        options: None,
    };
    let e = body(d.add_feature("Extrusion 1", kind).unwrap(), 0);
    let first = body(copy(&mut d, &[e]), 0);
    let second = body(copy(&mut d, &[first]), 0);
    let on = [first, second].map(|r| {
        let empty = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        let face = top(&d, r);
        sketch_on(&mut d, SketchPlane::OnFace(face), empty)
    });
    d.update(e.feature, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![refs[1].clone()]);
        }
    })
    .unwrap();
    for (sketch, r) in on.into_iter().zip([first, second]) {
        let dropped = tr!(
            "feature-err-face-profile-dropped",
            role = "Deckel",
            origin = r.feature.0.to_string()
        );
        assert!(error(&d, sketch).contains(&dropped));
    }
}

#[test]
fn the_copy_is_its_own_row_in_the_parts_list() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Platte", 0.0);
    let c = copy(&mut d, &[a]);
    assert_eq!(d.parts_rows().len(), 2);
    let key = BodyKey {
        feature: c.0,
        index: 0,
    };
    assert_eq!(d.body_key(body(c, 0)), key);
}

/// Wird eine von zwei Kopien an ihrer eigenen Fläche ausgerichtet, gehört die Schwester nicht zu
/// ihrer Kette, obwohl beide aus demselben Schritt kommen.
#[test]
fn a_copy_aligned_by_its_own_face_keeps_its_own_chain() {
    let face = |d: &Document, r: BodyRef| {
        let s = d.body(r).unwrap();
        let id = s.faces.iter().next().unwrap().0;
        AlignRef::Face(FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
    };
    for to_sister in [false, true] {
        let mut d = Document::new();
        let a = add_box(&mut d, "Platte", 0.0);
        let b = add_box(&mut d, "Klotz", 100.0);
        let rounded = fillet(&mut d, b);
        let c = copy(&mut d, &[a, rounded]);
        let to = if to_sister {
            face(&d, body(c, 1))
        } else {
            AlignRef::Point(planora_feature::planes::PointRef::Origin)
        };
        let motion = Motion::Align {
            from: face(&d, body(c, 0)),
            to,
            flip: false,
            quarter_turns: 0,
        };
        let kind = FeatureKind::MoveBodies(BodyMove {
            bodies: vec![body(c, 0)],
            motion,
        });
        let m = d.add_feature("Ausrichten 1", kind).unwrap();
        ok(&d, m);
        let own = vec![a.feature, c, m];
        // „Nach“ an der Schwester braucht sie, zum Ursprung gehört sie trotzdem nicht.
        let all = vec![a.feature, b.feature, rounded.feature, c, m];
        assert_eq!(
            d.body_chain(body(m, 0)),
            if to_sister { all } else { own.clone() }
        );
        assert_eq!(d.body_origin_chain(body(m, 0)), own);
    }
}
