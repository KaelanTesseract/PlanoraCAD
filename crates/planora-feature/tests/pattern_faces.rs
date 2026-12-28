//! Flächen anordnen und spiegeln, und „Optimiert“ (TP 12 E4). Zahlen aus der Nachmessung in
//! Fusion; Platte und Schritte wie in `pattern_features`.

use crate::pattern_features::*;
use planora_feature::extrude_options::BodyOp;
use planora_feature::pattern::features::Compute;
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_math::{DVec3, Tolerance};

const OPT: Compute = Compute::Optimized;

fn step_plate(d: &mut Document, z: f64) {
    plate(d);
    let op = if z > 10.0 { BodyOp::Join } else { BodyOp::Cut };
    let (lo, hi) = if z > 10.0 { (10.0, z) } else { (z, 10.0) };
    let size = DVec3::new(50.0, 40.0, hi - lo);
    let origin = DVec3::new(50.0, 0.0, lo);
    let tool = d
        .add_feature("Stufe", FeatureKind::Box { size, origin })
        .unwrap();
    let body = |feature| BodyRef { feature, index: 0 };
    let op = if op == BodyOp::Join {
        planora_kernel::BoolOp::Union
    } else {
        planora_kernel::BoolOp::Difference
    };
    let target = body(d.features()[0].id);
    let kind = FeatureKind::Boolean {
        target,
        tool: body(tool),
        op,
    };
    d.add_feature("Platte mit Stufe", kind).unwrap();
}

/// Alle Flächen, deren Prüfpunkt `fits` erfüllt, als Auswahl am einzigen passenden Körper.
fn pick(d: &Document, body: BodyRef, fits: impl Fn(DVec3) -> bool) -> FacePick {
    let solid = d.body(body).unwrap();
    let faces = solid.faces.iter().filter_map(|(f, _)| {
        let r = FaceRef::from_face(solid, f, &Tolerance::default()).ok()?;
        fits(r.hint).then_some(r)
    });
    let faces: Vec<_> = faces.collect();
    assert!(!faces.is_empty());
    FacePick { body, faces }
}

fn near(x: f64, y: f64, r: f64) -> impl Fn(DVec3) -> bool {
    move |p| (p.x - x).hypot(p.y - y) < r + 1e-3
}

fn faces(picks: Vec<FacePick>, count: f64, value: f64) -> FeatureKind {
    FeatureKind::Pattern(Box::new(PatternStep {
        objects: PlacedObjects::Faces(picks),
        layout: along_x(count, value),
        suppressed: vec![],
        names: Default::default(),
    }))
}

fn mirror(d: &mut Document, objects: PlacedObjects, x: f64) -> FeatureId {
    let plane = PlaneFeature {
        def: PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::YZ),
            distance: x,
            to: None,
        },
        offset: 0.0,
        size: Default::default(),
    };
    let plane = d.add_feature("Ebene", FeatureKind::Plane(plane)).unwrap();
    let step = MirrorStep {
        objects,
        plane: PlaneBase::Plane(plane),
        join: false,
        names: Default::default(),
    };
    d.add_feature("Spiegeln", FeatureKind::Mirror(Box::new(step)))
        .unwrap()
}

fn change(d: &mut Document, id: FeatureId, new: FeatureKind) {
    d.update(id, |k| *k = new).unwrap();
}

fn first(d: &Document) -> BodyRef {
    d.visible_bodies()[0].body
}

#[test]
fn faces_of_a_boss_and_a_hole() {
    let mut d = Document::new();
    plate(&mut d);
    boss(&mut d);
    pin(&mut d, (10.0, 20.0), 2.0, 0.0, 15.0, BodyOp::Cut);
    let b = first(&d);
    let on = |p: DVec3| near(20.0, 20.0, 4.0)(p) && p.z > 10.01 || near(10.0, 20.0, 2.0)(p);
    let p = pick(&d, b, on);
    assert_eq!(p.faces.len(), 3);
    let kind = faces(vec![p.clone()], 2.0, 50.0);
    let id = add(&mut d, kind);
    ok(&d, id);
    expect(&d, &[(40000.0 + 2.0 * 251.327 - 2.0 * 125.664, 12)]);
    // Der Körper bleibt derselbe.
    assert_eq!(d.visible_bodies().len(), 1);
    // Zapfen halb über der Kante: Nur er fällt weg (e9b).
    change(&mut d, id, faces(vec![p], 2.0, 78.0));
    ok(&d, id);
    expect(&d, &[(40000.0 + 251.327 - 2.0 * 125.664, 10)]);
}

#[test]
fn faces_that_miss_are_an_error() {
    let mut d = Document::new();
    plate(&mut d);
    boss(&mut d);
    let b = first(&d);
    let p = pick(&d, b, |p| p.z > 10.01);
    let id = add(&mut d, faces(vec![p.clone()], 2.0, 80.0));
    error(&d, id, "pattern-error-no-instance-hits");
    // Nur ein Deckel ist kein Zapfen.
    let top = pick(&d, b, |p| p.z > 14.99);
    change(&mut d, id, faces(vec![top], 2.0, 60.0));
    assert!(matches!(
        d.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
}

/// e10, e10b: Jeder Körper bekommt nur seine eigenen Flächen.
#[test]
fn every_body_keeps_its_own_faces() {
    let mut d = Document::new();
    plate(&mut d);
    let other = block(&mut d, 200.0, DVec3::new(100.0, 40.0, 10.0));
    pin(&mut d, (20.0, 20.0), 4.0, 0.0, 10.0, BodyOp::Cut);
    pin(&mut d, (220.0, 20.0), 4.0, 0.0, 10.0, BodyOp::Cut);
    let all: Vec<BodyRef> = d.visible_bodies().iter().map(|b| b.body).collect();
    let a = pick(&d, all[0], near(20.0, 20.0, 4.0));
    let b = pick(&d, all[1], near(220.0, 20.0, 4.0));
    let id = add(&mut d, faces(vec![a.clone(), b], 2.0, 60.0));
    ok(&d, id);
    expect(&d, &[(38994.69, 8), (38994.69, 8)]);
    change(&mut d, id, faces(vec![a], 2.0, 200.0));
    error(&d, id, "pattern-error-no-instance-hits");
    let _ = other;
}

/// e11: Alle Flächen eines Körpers ergeben einen neuen.
#[test]
fn all_faces_make_a_new_body() {
    let mut d = Document::new();
    let cube = block(&mut d, 0.0, DVec3::splat(10.0));
    let body = BodyRef {
        feature: cube,
        index: 0,
    };
    let p = pick(&d, body, |_| true);
    let id = add(&mut d, faces(vec![p], 3.0, 30.0));
    ok(&d, id);
    expect(&d, &[(1000.0, 6), (1000.0, 6), (1000.0, 6)]);
}

/// e12: Sackloch und Zapfen an x = 50 gespiegelt; danach lässt sich die Kopie runden.
#[test]
fn mirrored_faces_are_ready_for_more() {
    let mut d = Document::new();
    plate(&mut d);
    pin(&mut d, (20.0, 20.0), 4.0, 4.0, 6.0, BodyOp::Cut);
    pin(&mut d, (35.0, 20.0), 3.0, 10.0, 5.0, BodyOp::Join);
    let b = first(&d);
    let on = |p: DVec3| {
        near(20.0, 20.0, 4.0)(p) && p.z < 9.99 && p.z > 3.0
            || near(35.0, 20.0, 3.0)(p) && p.z > 10.01
    };
    let p = pick(&d, b, on);
    assert_eq!(p.faces.len(), 4);
    let id = mirror(&mut d, PlacedObjects::Faces(vec![p]), 50.0);
    ok(&d, id);
    let volume = 40000.0 - 2.0 * 301.593 + 2.0 * 141.372;
    expect(&d, &[(volume, 14)]);
    blend(&mut d, id, 15.0, round(1.0));
    assert_eq!(bodies(&d)[0].1, 15);
}

/// Q2a, Q2 und Q3b „Optimiert“: Die Fußrundung kommt mit; halb über der Kante trifft nichts.
#[test]
fn optimized_fillets() {
    let make = |step: f64, count: f64| {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let f = blend(&mut d, b, 10.0, round(1.0));
        // Die Reihenfolge der Auswahl ist egal.
        let id = add(&mut d, pattern(&[f, b], count, step, OPT));
        (d, id)
    };
    for (step, count) in [(30.0, 2.0), (60.0, 3.0)] {
        let (d, id) = make(step, count);
        ok(&d, id);
        expect(&d, &[(40514.044, 12)]);
    }
    let (d, id) = make(80.0, 2.0);
    error(&d, id, "pattern-error-no-instance-hits");
}

/// g4d, a6 und g10: Auf einer tieferen Stufe wächst der Zapfen hinunter.
#[test]
fn optimized_bosses_grow_to_the_step() {
    let mut d = Document::new();
    step_plate(&mut d, 6.0);
    let b = boss(&mut d);
    let id = add(&mut d, pattern(&[b], 2.0, 60.0, OPT));
    ok(&d, id);
    expect(&d, &[(32703.717, 12)]);
    d.delete(id).unwrap();
    let id = mirror(&mut d, set(&[b], OPT), 50.0);
    ok(&d, id);
    expect(&d, &[(32703.717, 12)]);
    d.delete(id).unwrap();
    let f = blend(&mut d, b, 10.0, round(1.0));
    let id = add(&mut d, pattern(&[b, f], 2.0, 60.0, OPT));
    ok(&d, id);
    expect(&d, &[(32715.106, 14)]);
}

/// g1, g2: Ein späteres Loch kommt im Zapfen mit, beide zusammen bilden kein Objekt.
#[test]
fn optimized_copies_the_finished_faces() {
    let mut d = Document::new();
    plate(&mut d);
    let b = boss(&mut d);
    let h = hole(&mut d, 20.0);
    let id = add(&mut d, pattern(&[b], 2.0, 60.0, OPT));
    ok(&d, id);
    expect(&d, &[(40251.327, 13)]);
    change(&mut d, id, pattern(&[b, h], 2.0, 60.0, OPT));
    error(&d, id, "kernel-face-op-not-patternable");
}

/// g6: Ein neuer Körper wird kopiert.
#[test]
fn optimized_new_bodies() {
    let mut d = Document::new();
    let n = block(&mut d, 0.0, DVec3::splat(10.0));
    let id = add(&mut d, pattern(&[n], 2.0, 30.0, OPT));
    ok(&d, id);
    expect(&d, &[(1000.0, 6), (1000.0, 6)]);
    d.delete(id).unwrap();
    // g6b: Eine Rundung, die nicht gewählt ist.
    blend(&mut d, n, 10.0, round(1.0));
    let id = add(&mut d, pattern(&[n], 2.0, 30.0, OPT));
    assert!(matches!(
        d.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
}

/// Eine Fläche an Exemplar 2 behält ihren Bezug, wenn die Anzahl 3 → 2 → 3 wechselt.
#[test]
fn references_stay_at_their_instance() {
    let mut d = Document::new();
    plate(&mut d);
    boss(&mut d);
    let b = first(&d);
    let p = pick(&d, b, |p| p.z > 10.01);
    let id = add(&mut d, faces(vec![p.clone()], 3.0, 30.0));
    ok(&d, id);
    let there = |p: DVec3| near(80.0, 20.0, 4.0)(p) && p.z > 14.0;
    let r = pick(&d, first(&d), there);
    let spec = OffsetFacesSpec {
        picks: vec![r],
        distance: 2.0,
    };
    let up = add(&mut d, FeatureKind::OffsetFaces(spec));
    ok(&d, up);
    let volume = 40000.0 + 3.0 * 251.327 + 100.531;
    expect(&d, &[(volume, 12)]);
    change(&mut d, id, faces(vec![p.clone()], 2.0, 30.0));
    assert!(matches!(
        d.feature(up).unwrap().status,
        FeatureStatus::Error(_)
    ));
    change(&mut d, id, faces(vec![p], 3.0, 30.0));
    ok(&d, up);
    expect(&d, &[(volume, 12)]);
}

/// Ein Muster aus Flächen lässt sich selbst wiederholen, in jeder Rechenart.
#[test]
fn a_pattern_of_faces_is_a_step() {
    for mode in [Compute::Identical, Compute::Adjusted, OPT] {
        let mut d = Document::new();
        plate(&mut d);
        let h = pin(&mut d, (10.0, 20.0), 2.0, 0.0, 10.0, BodyOp::Cut);
        let p = pick(&d, first(&d), near(10.0, 20.0, 2.0));
        let inner = add(&mut d, faces(vec![p], 2.0, 20.0));
        ok(&d, inner);
        let id = add(&mut d, pattern(&[h, inner], 2.0, 50.0, mode));
        ok(&d, id);
        expect(&d, &[(40000.0 - 4.0 * 125.664, 10)]);
    }
}

#[test]
fn a_suppressed_source_rests_the_faces() {
    let mut d = Document::new();
    plate(&mut d);
    let b = boss(&mut d);
    let p = pick(&d, first(&d), |p| p.z > 10.01);
    let id = add(&mut d, faces(vec![p], 2.0, 60.0));
    let opt = add(&mut d, pattern(&[b], 2.0, 30.0, OPT));
    ok(&d, id);
    ok(&d, opt);
    d.set_suppressed(b, true).unwrap();
    for id in [id, opt] {
        assert_ne!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    }
    d.set_suppressed(b, false).unwrap();
    ok(&d, id);
    ok(&d, opt);
    // Vor die Quelle lässt sich keiner der beiden schieben.
    let to = DropTarget::Before(b);
    assert!(d.move_steps(&[id], to, DropGroup::Outside).is_err());
}

/// Ein eingelesener STEP-Körper hat keine Arbeitsschritte, seine Flächen gehen trotzdem.
#[test]
fn faces_of_a_step_body() {
    let mut source = Document::new();
    plate(&mut source);
    boss(&mut source);
    pin(&mut source, (10.0, 20.0), 2.0, 0.0, 10.0, BodyOp::Cut);
    let solid = source.body(first(&source)).unwrap();
    let n = planora_step::normalize(solid, "Q").unwrap();
    let shape = std::sync::Arc::new(StepShape::with_solid(n.text, 1e-6, n.solid));
    let mut d = Document::new();
    let name = "Q".into();
    d.add_step_bodies(vec![NewStepBody { name, shape }])
        .unwrap();
    let on = |p: DVec3| near(20.0, 20.0, 4.0)(p) && p.z > 10.01 || near(10.0, 20.0, 2.0)(p);
    let p = pick(&d, first(&d), on);
    let id = add(&mut d, faces(vec![p], 2.0, 50.0));
    ok(&d, id);
    expect(&d, &[(40000.0 + 2.0 * 251.327 - 2.0 * 125.664, 12)]);
}

/// Die Flächen einer Bohrung mit Spitze, auch wenn der Schritt selbst noch nicht geht.
#[test]
fn faces_of_a_drilled_hole() {
    let mut d = Document::new();
    plate(&mut d);
    let top = face_at(&d, first(&d), |p| p.z > 9.99);
    let mut frame = planora_math::Frame::WORLD;
    frame.origin.z = 10.0;
    let mut sketch = planora_sketch::Sketch::new(frame, "Skizze", Tolerance::default());
    let at = sketch.add_point(20.0, 20.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::OnFace(top),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let s = d.add_feature("Skizze", kind).unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::FromSketch(vec![(s, at)]),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 6.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(5.0),
        flip: false,
        participants: Participants::Auto,
    };
    let h = add(&mut d, FeatureKind::Hole(Box::new(hole)));
    ok(&d, h);
    let one = 40000.0 - bodies(&d)[0].0;
    assert!(one > 100.0);
    let p = pick(&d, first(&d), |p| {
        near(20.0, 20.0, 3.0)(p) && p.z < 9.99 && p.z > 0.01
    });
    assert_eq!(p.faces.len(), 2);
    let id = add(&mut d, faces(vec![p], 3.0, 30.0));
    ok(&d, id);
    expect(&d, &[(40000.0 - 3.0 * one, 12)]);
}
