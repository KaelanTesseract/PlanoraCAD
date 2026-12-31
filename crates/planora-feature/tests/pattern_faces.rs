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

/// Großer Zapfen, später geändert, dann „Optimiert“ um 60 kopiert.
fn later(z: f64, foot: bool, change: impl FnOnce(&mut Document)) -> (Document, FeatureId) {
    let mut d = Document::new();
    if z == 10.0 {
        plate(&mut d);
    } else {
        step_plate(&mut d, z);
    }
    let mut steps = vec![pin(&mut d, (20.0, 20.0), 6.0, 10.0, 10.0, BodyOp::Join)];
    if foot {
        let f = blend(&mut d, steps[0], 10.0, round(2.0));
        steps.push(f);
    }
    change(&mut d);
    let id = add(&mut d, pattern(&steps, 2.0, 60.0, OPT));
    (d, id)
}

fn cut(d: &mut Document, r: f64, z: f64, h: f64) {
    pin(d, (20.0, 20.0), r, z, h, BodyOp::Cut);
}

/// k1 bis k5, h3: Ein späteres Loch bis in die Platte kommt mit, auch mit Fußrundung und auf einer
/// anderen Stufe.
#[test]
fn optimized_bosses_keep_a_later_bore() {
    let bore = |d: &mut Document| cut(d, 2.5, 0.0, 20.0);
    let deep = |d: &mut Document| cut(d, 2.0, 5.0, 15.0);
    let check = |(d, id): (Document, FeatureId), want: (f64, usize)| {
        ok(&d, id);
        expect(&d, &[want]);
    };
    check(later(10.0, true, bore), (41742.439, 15));
    check(later(6.0, true, bore), (34116.289, 17));
    // k2: Vom kopierten Zapfen bleibt genau die Höhe der Fußrundung, sein Mantel entfällt. Fusion
    // hat 16 Flächen; hier drei mehr, weil die aufgesetzte Stufe (anders als dort) bündige
    // Seiten behält: 11 statt 8 Flächen schon an der leeren Platte.
    let mut d = Document::new();
    step_plate(&mut d, 18.0);
    expect(&d, &[(56000.0, 11)]);
    let (d, id) = later(18.0, true, bore);
    ok(&d, id);
    let all = d.visible_bodies();
    // `expect` misst am Netz (0,1 mm³ daneben), hier genau.
    let v = planora_measure::mass_properties(all[0].solid, 1e-9, &|| false)
        .unwrap()
        .volume;
    assert!((v - 56994.741).abs() < 0.002, "{v}");
    expect(&d, &[(56994.741, 16 + 3)]);
    check(later(10.0, true, deep), (42017.329, 16));
    check(later(6.0, false, bore), (34046.748, 15));
    check(later(10.0, false, deep), (41947.787, 14));
}

/// h1, h2, h6, h8, i3: Ein Loch, das im Zapfen endet, bildet mit ihm kein Objekt; was später
/// obendrauf kam oder im Boden einer Tasche fehlt, bleibt weg.
#[test]
fn optimized_shapes_with_later_details() {
    for foot in [false, true] {
        let (d, id) = later(10.0, foot, |d| cut(d, 2.0, 14.0, 6.0));
        error(&d, id, "kernel-face-op-not-patternable");
    }
    let (d, id) = later(10.0, false, |d| {
        cut(d, 2.0, 0.0, 20.0);
        cut(d, 4.0, 16.0, 4.0);
    });
    error(&d, id, "kernel-face-op-not-patternable");
    let (d, id) = later(10.0, false, |d| {
        pin(d, (20.0, 20.0), 3.0, 20.0, 4.0, BodyOp::Join);
    });
    ok(&d, id);
    expect(&d, &[(42375.044, 12)]);
    let mut d = Document::new();
    plate(&mut d);
    let pocket = pin(&mut d, (20.0, 20.0), 6.0, 4.0, 6.0, BodyOp::Cut);
    cut(&mut d, 2.0, 0.0, 4.0);
    let id = add(&mut d, pattern(&[pocket], 2.0, 60.0, OPT));
    ok(&d, id);
    expect(&d, &[(38592.566, 11)]);
}

/// Wie i3, aber die Tasche ist auch zur Seite offen.
#[test]
fn optimized_side_pocket_with_a_later_bore() {
    let make = |bore: bool| {
        let mut d = Document::new();
        plate(&mut d);
        let pocket = pin(&mut d, (20.0, 3.0), 6.0, 4.0, 6.0, BodyOp::Cut);
        if bore {
            pin(&mut d, (20.0, 4.0), 1.0, 0.0, 4.0, BodyOp::Cut);
        }
        let id = add(&mut d, pattern(&[pocket], 2.0, 60.0, OPT));
        ok(&d, id);
        bodies(&d)[0]
    };
    let (plain, with) = (make(false), make(true));
    assert!(
        (plain.0 - with.0 - 4.0 * std::f64::consts::PI).abs() < 0.01,
        "{plain:?} {with:?}"
    );
    assert_eq!(with.1, plain.1 + 1);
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
        kept: Vec::new(),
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

/// Teilt vor dem Schritt `before` die Flächen `faces` des Körpers `body` an der Ebene `base` im
/// Abstand `at`; der Schritt danach rechnet neu.
fn split_before(
    d: &mut Document,
    before: FeatureId,
    faces: FacePick,
    (base, at): (StandardPlane, f64),
) -> FeatureId {
    let index = d.features().iter().position(|f| f.id == before).unwrap();
    d.set_marker(index).unwrap();
    let plane = PlaneFeature {
        def: PlaneDef::Offset {
            base: PlaneBase::Standard(base),
            distance: at,
            to: None,
        },
        offset: 0.0,
        size: Default::default(),
    };
    let plane = d.add_feature("Ebene", FeatureKind::Plane(plane)).unwrap();
    let kind = FeatureKind::SplitFace(SplitFaceSpec {
        faces: vec![faces],
        tools: vec![SplitTool::Plane(PlaneBase::Plane(plane))],
        kind: FaceSplitKind::Surface { extend: true },
    });
    let split = d.add_feature("Fläche teilen", kind).unwrap();
    ok(d, split);
    d.set_marker(d.features().len()).unwrap();
    split
}

/// M-F5: Eine gewählte Fläche, die ein früherer Schritt nachträglich teilt, kommt ganz mit: Alle ihre
/// Stücke zählen, nicht nur das nächste.
#[test]
fn a_picked_face_split_later_comes_along_with_all_its_pieces() {
    let hole = near(10.0, 20.0, 2.0);
    let wall = |p: DVec3| near(20.0, 20.0, 4.0)(p) && p.z > 10.01 && p.z < 14.9;
    let top = |p: DVec3| near(20.0, 20.0, 4.0)(p) && p.z > 14.9;
    let cases: [(&str, &dyn Fn(DVec3) -> bool, _); 4] = [
        ("Lochwand quer", &hole, (StandardPlane::XY, 5.0)),
        ("Lochwand längs", &hole, (StandardPlane::XZ, -20.0)),
        ("Zapfenwand", &wall, (StandardPlane::XY, 12.0)),
        ("Zapfendeckel", &top, (StandardPlane::YZ, 21.0)),
    ];
    for (name, on, plane) in cases {
        let mut d = Document::new();
        plate(&mut d);
        boss(&mut d);
        pin(&mut d, (10.0, 20.0), 2.0, 0.0, 15.0, BodyOp::Cut);
        let b = first(&d);
        let all = |p: DVec3| near(20.0, 20.0, 4.0)(p) && p.z > 10.01 || near(10.0, 20.0, 2.0)(p);
        let picks = pick(&d, b, all);
        let id = add(&mut d, faces(vec![picks], 2.0, 50.0));
        ok(&d, id);
        let part = pick(&d, b, on);
        split_before(&mut d, id, part, plane);
        ok(&d, id);
        let v: f64 = d
            .visible_bodies()
            .iter()
            .map(|v| exact(d.body(v.body).unwrap()))
            .sum();
        assert!(
            (v - (40000.0 + 2.0 * 251.327 - 2.0 * 125.664)).abs() < 0.5,
            "{name}: {v}"
        );
    }
}

// --- M-F3: Kegelloch, dessen Kopie höher oder tiefer sitzt ---

/// Platte 50 × 40 × 10, daneben (x 50…100) um `dz` höher oder tiefer.
fn uneven_plate(d: &mut Document, dz: f64) {
    if dz == 0.0 {
        plate(d);
    } else {
        step_plate(d, 10.0 + dz);
    }
}

/// Dreht das Halbprofil `half` (Abstand von der Achse, Höhe) um die Achse (20 | 20) und zieht es ab.
fn turned_cut(d: &mut Document, half: &[(f64, f64)]) -> FeatureId {
    spun_cut(d, half, 0.0, 360.0)
}

/// Wie [`turned_cut`], nur um `angle` Grad gedreht.
fn turned_cut_by(d: &mut Document, half: &[(f64, f64)], angle: f64) -> FeatureId {
    spun_cut(d, half, 0.0, angle)
}

/// Wie [`turned_cut`], die Achse aber um `tilt` Grad gegen die Senkrechte geneigt.
fn tilted_cut(d: &mut Document, half: &[(f64, f64)], tilt: f64) -> FeatureId {
    spun_cut(d, half, tilt, 360.0)
}

fn spun_cut(d: &mut Document, half: &[(f64, f64)], tilt: f64, angle: f64) -> FeatureId {
    use planora_feature::revolve_options::{RevolveExtent, RevolveOptions};
    use planora_sketch::model::Sketch;
    let plane = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XZ),
        distance: -20.0,
        to: None,
    };
    let plane = d
        .add_feature("Ebene", FeatureKind::Plane(PlaneFeature::new(plane)))
        .unwrap();
    let frame = d.plane_frame(plane).unwrap();
    let mut sk = Sketch::new(frame, "Kegel", Tolerance::default());
    let points: Vec<_> = half
        .iter()
        .map(|(r, z)| {
            let (sin, cos) = tilt.to_radians().sin_cos();
            let (x, z) = (r * cos + z * sin, z * cos - r * sin);
            let p = frame.to_local(DVec3::new(20.0 + x, 20.0, z));
            sk.add_point(p.x, p.y).unwrap()
        })
        .collect();
    let n = points.len();
    let lines: Vec<_> = (0..n)
        .map(|i| sk.add_line(points[i], points[(i + 1) % n]).unwrap())
        .collect();
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::OnPlane(plane),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Kegel", sketch).unwrap();
    let kind = FeatureKind::Revolve {
        sketch,
        profiles: ProfileSel::Index(0),
        // Die letzte Linie schließt das Profil auf der Achse.
        axis: lines[n - 1],
        options: Some(Box::new(RevolveOptions {
            op: BodyOp::Cut,
            participants: planora_feature::extrude_options::Participants::Auto,
            extent: if angle == 360.0 {
                RevolveExtent::Full
            } else {
                RevolveExtent::Angle
            },
            angle,
            ..Default::default()
        })),
    };
    let id = d.add_feature("Kegelloch", kind).unwrap();
    ok(d, id);
    id
}

fn volume(d: &Document) -> f64 {
    bodies(d).iter().map(|b| b.0).sum()
}

/// Senkung von oben, Rand r 4 bei z 10, Spitze bei z 4. In Fusion gemessen (M-F3): „Optimiert“
/// wächst bis zur neuen Oberseite, sonst bleibt der Kegel gleich groß, auch als Hohlraum im
/// Material. Trifft die Kopie nichts, ist das ein Fehler.
#[test]
fn a_countersink_keeps_its_copy_with_the_tip_in_the_material() {
    let sink = [(0.0, 10.0), (4.0, 10.0), (0.0, 4.0)];
    let one = 100.531;
    for (dz, optimized, same) in [(0.0, one, one), (5.0, 619.475, one), (-3.0, 12.566, 12.566)] {
        for (compute, gone) in [
            (OPT, optimized),
            (Compute::Identical, same),
            (Compute::Adjusted, same),
        ] {
            let mut d = Document::new();
            uneven_plate(&mut d, dz);
            let c = turned_cut(&mut d, &sink);
            let before = volume(&d);
            let p = add(&mut d, pattern(&[c], 2.0, 55.0, compute));
            ok(&d, p);
            let got = before - volume(&d);
            assert!((got - gone).abs() < 0.1, "{dz} {compute:?}: {got}");
        }
    }
    for compute in [OPT, Compute::Identical, Compute::Adjusted] {
        let mut d = Document::new();
        uneven_plate(&mut d, -7.0);
        let c = turned_cut(&mut d, &sink);
        let p = add(&mut d, pattern(&[c], 2.0, 55.0, compute));
        error(&d, p, "pattern-error-no-instance-hits");
    }
}

/// Durchgangsloch als Kegel, r 4 bei z 0, r 1 bei z 10. „Identisch“ und „Angepasst“ enden wie
/// gemessen bei z 10. „Optimiert“ läuft bei +5 in der Spitze (z 13,333) aus (gemessen: 223,403 mm³).
/// Ein geteilter Kegel kann das noch nicht und sagt es, statt die Kopie still wegzulassen.
#[test]
fn a_conical_through_hole_ends_in_the_material() {
    let through = [(0.0, 0.0), (4.0, 0.0), (1.0, 10.0), (0.0, 10.0)];
    for (dz, compute, gone) in [
        (2.0, OPT, 223.179),
        (2.0, Compute::Identical, 219.912),
        (2.0, Compute::Adjusted, 219.912),
        (5.0, OPT, 223.403),
        (5.0, Compute::Identical, 219.912),
        (5.0, Compute::Adjusted, 219.912),
    ] {
        let mut d = Document::new();
        uneven_plate(&mut d, dz);
        let c = turned_cut(&mut d, &through);
        let before = volume(&d);
        let p = add(&mut d, pattern(&[c], 2.0, 55.0, compute));
        ok(&d, p);
        let got = before - volume(&d);
        assert!((got - gone).abs() < 0.1, "{dz} {compute:?}: {got}");
    }
    // Auch schräg, um 5° geneigt (nachgerechnet: schiefer Kegel über einer Ellipse).
    let mut d = Document::new();
    uneven_plate(&mut d, 5.0);
    let tilted = [(0.0, -2.0), (4.6, -2.0), (0.7, 11.0), (0.0, 11.0)];
    let c = tilted_cut(&mut d, &tilted, 5.0);
    let p = add(&mut d, pattern(&[c], 2.0, 55.0, OPT));
    ok(&d, p);
    let exact = |feature| {
        let body = d.body(BodyRef { feature, index: 0 }).unwrap();
        planora_measure::mass_properties(body, 1e-9, &|| false)
            .unwrap()
            .volume
    };
    let got = exact(c) - exact(p);
    assert!((got - 223.633_190).abs() < 1e-4, "geneigt: {got}");
    // Ein Kegel aus zwei Hälften geht nicht; der Schritt sagt es.
    let mut d = Document::new();
    uneven_plate(&mut d, 5.0);
    let half = turned_cut_by(&mut d, &through, 180.0);
    let c = turned_cut(&mut d, &through);
    let p = add(&mut d, pattern(&[half, c], 2.0, 55.0, OPT));
    error(&d, p, "kernel-face-op-paste-gap");
}
