//! Datenmodell der Extrusionsoptionen (TP 5a, Task 2): `options: None` rechnet wie bisher, die
//! harten Bezüge der Optionen, die neuen Formelfelder und die vorläufige Ablehnung von Flächen
//! und Kurven als Profil.

use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Dokument: Quader (Feature 1), Skizze mit Quadrat 10 × 10 (Feature 2).
fn base_document() -> (
    Document,
    FeatureId,
    FeatureId,
    Vec<planora_sketch::ProfileRef>,
) {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 5.0),
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    let refs = sk.profiles().refs;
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
    (d, cube, sketch, refs)
}

fn extrude(
    sketch: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    options: Option<ExtrudeOptions>,
) -> FeatureKind {
    FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 5.0,
        taper: 0.0,
        options: options.map(Box::new),
    }
}

fn face(origin: u64) -> FaceRef {
    FaceRef {
        origin,
        role: "top".into(),
        hint: DVec3::new(1.0, 2.0, 3.0),
    }
}

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef {
        a: face(a),
        b: FaceRef {
            origin: b,
            role: "front".into(),
            hint: DVec3::ZERO,
        },
        hint: DVec3::new(0.5, 0.0, 10.0),
    }
}

#[test]
fn options_none_is_todays_extrude() {
    let (mut d, _, sketch, refs) = base_document();
    let e = d
        .add_feature("Extrusion 1", extrude(sketch, refs, None))
        .unwrap();
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let bodies: Vec<_> = d
        .visible_bodies()
        .into_iter()
        .filter(|b| b.body.feature == e)
        .collect();
    assert_eq!(bodies.len(), 1);
    // Fester Wert der heutigen Probe: Quader 10 × 10 × 5, sechs Flächen.
    let got = volume(bodies[0].solid);
    assert!((got - 500.0).abs() < 1e-9, "{got}");
    assert_eq!(
        bodies[0]
            .solid
            .shells
            .iter()
            .map(|s| s.faces.len())
            .sum::<usize>(),
        6
    );
    d.check_invariants().unwrap();
}

#[test]
fn default_options_compute_like_none() {
    let (mut d, _, sketch, refs) = base_document();
    let e = d
        .add_feature(
            "Extrusion 1",
            extrude(sketch, refs, Some(ExtrudeOptions::default())),
        )
        .unwrap();
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let b = d
        .visible_bodies()
        .into_iter()
        .find(|b| b.body.feature == e)
        .unwrap();
    assert!((volume(b.solid) - 500.0).abs() < 1e-9);
}

#[test]
fn the_default_options_are_the_documented_ones() {
    let o = ExtrudeOptions::default();
    assert_eq!(o.start, ExtrudeStart::ProfilePlane);
    assert_eq!(o.extent, Extent::Distance);
    assert_eq!(o.direction, ExtrudeDirection2::OneSide);
    assert_eq!(o.thin, None);
    assert_eq!(o.op, BodyOp::NewBody);
    assert_eq!(o.participants, Participants::Fixed(vec![]));
    assert!(o.is_default());
    assert_eq!(BodyRef::LOST_INDEX, usize::MAX);
}

#[test]
fn fixed_participants_are_hard_dependencies() {
    let (mut d, cube, sketch, refs) = base_document();
    let cube_ref = BodyRef {
        feature: cube,
        index: 0,
    };
    let kind = extrude(
        sketch,
        refs.clone(),
        Some(ExtrudeOptions {
            op: BodyOp::Join,
            participants: Participants::Fixed(vec![cube_ref]),
            ..Default::default()
        }),
    );
    assert!(kind.dependencies().contains(&cube_ref.feature));
    assert!(kind.dependencies().contains(&sketch));
    // Automatisch: kein gespeicherter Verweis, also nur die Skizze.
    let auto = extrude(
        sketch,
        refs,
        Some(ExtrudeOptions {
            op: BodyOp::Join,
            participants: Participants::Auto,
            ..Default::default()
        }),
    );
    assert_eq!(auto.dependencies(), vec![sketch]);
    // Das Feature lässt sich mit dem harten Bezug anlegen.
    d.add_feature("Extrusion 1", kind).unwrap();
}

#[test]
fn faces_start_object_and_targets_are_hard_dependencies() {
    let (_, cube, sketch, refs) = base_document();
    let plane = FeatureId(77);
    let opts = ExtrudeOptions {
        start: ExtrudeStart::Object(PlaneBase::Face(face(cube.0))),
        extent: Extent::ToObject {
            target: ExtentTarget::Base(PlaneBase::Plane(plane)),
            extend: ExtendMode::AdjacentFaces,
            offset: 1.0,
        },
        direction: ExtrudeDirection2::TwoSides(Side2 {
            extent: Extent::ToObject {
                target: ExtentTarget::Vertex(VertexRef {
                    edge: edge(40, 41),
                    end: true,
                }),
                extend: ExtendMode::SelectedFace,
                offset: 0.0,
            },
            distance: 3.0,
            taper: 2.0,
        }),
        ..Default::default()
    };
    let deps = extrude(sketch, refs, Some(opts)).dependencies();
    for want in [cube, plane, FeatureId(40), FeatureId(41), sketch] {
        assert!(deps.contains(&want), "{want:?} fehlt in {deps:?}");
    }
    let mut sorted = deps.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(deps, sorted, "aufsteigend, ohne Doppelte");

    let faces = FeatureKind::Extrude {
        sketch: cube,
        profiles: ProfileSel::Faces(vec![face(cube.0), face(9)]),
        height: 1.0,
        taper: 0.0,
        options: None,
    };
    assert_eq!(faces.dependencies(), vec![cube, FeatureId(9)]);
}

#[test]
fn the_new_formula_fields_follow_the_options() {
    let (_, cube, sketch, refs) = base_document();
    let plain = extrude(sketch, refs.clone(), None);
    assert_eq!(
        field_keys(&plain),
        vec![FieldKey::Hoehe, FieldKey::Verjuengung]
    );
    let mut kind = extrude(
        sketch,
        refs,
        Some(ExtrudeOptions {
            start: ExtrudeStart::Offset(2.5),
            extent: Extent::ToObject {
                target: ExtentTarget::Base(PlaneBase::Face(face(cube.0))),
                extend: ExtendMode::SelectedFace,
                offset: 0.75,
            },
            direction: ExtrudeDirection2::TwoSides(Side2 {
                extent: Extent::Distance,
                distance: 4.0,
                taper: 6.0,
            }),
            thin: Some(Thin {
                thickness: 1.5,
                location: WallLocation::Center,
                tangent_chain: true,
            }),
            ..Default::default()
        }),
    );
    let keys = field_keys(&kind);
    for k in [
        FieldKey::Hoehe,
        FieldKey::Verjuengung,
        FieldKey::StartVersatz,
        FieldKey::ZielVersatz,
        FieldKey::Abstand2,
        FieldKey::Verjuengung2,
        FieldKey::Wandstaerke,
    ] {
        assert!(keys.contains(&k), "{k:?}");
    }
    assert_eq!(field_value(&kind, FieldKey::StartVersatz), Some(2.5));
    assert_eq!(field_value(&kind, FieldKey::ZielVersatz), Some(0.75));
    assert_eq!(field_value(&kind, FieldKey::Abstand2), Some(4.0));
    assert_eq!(field_value(&kind, FieldKey::Verjuengung2), Some(6.0));
    assert_eq!(field_value(&kind, FieldKey::Wandstaerke), Some(1.5));
    for (k, v) in [
        (FieldKey::StartVersatz, -1.0),
        (FieldKey::ZielVersatz, 9.0),
        (FieldKey::Abstand2, 8.0),
        (FieldKey::Verjuengung2, -3.0),
        (FieldKey::Wandstaerke, 0.5),
    ] {
        assert!(set_field_value(&mut kind, k, v), "{k:?}");
        assert_eq!(field_value(&kind, k), Some(v));
    }
    // Ohne Optionen gibt es die Felder nicht.
    let mut plain = plain;
    assert_eq!(field_value(&plain, FieldKey::Wandstaerke), None);
    assert!(!set_field_value(&mut plain, FieldKey::StartVersatz, 1.0));
    // Dateischlüssel der neuen Felder.
    for k in [
        FieldKey::StartVersatz,
        FieldKey::ZielVersatz,
        FieldKey::Wandstaerke,
        FieldKey::Verjuengung2,
    ] {
        assert_eq!(FieldKey::from_file_key(k.file_key()), Some(k));
    }
}

#[test]
fn side_2_offers_distance_or_target_offset_depending_on_its_extent() {
    let (_, cube, sketch, refs) = base_document();
    let side2 = |extent: Extent| {
        extrude(
            sketch,
            refs.clone(),
            Some(ExtrudeOptions {
                direction: ExtrudeDirection2::TwoSides(Side2 {
                    extent,
                    distance: 4.0,
                    taper: 6.0,
                }),
                ..Default::default()
            }),
        )
    };
    let to_object = Extent::ToObject {
        target: ExtentTarget::Base(PlaneBase::Face(face(cube.0))),
        extend: ExtendMode::SelectedFace,
        offset: 1.25,
    };
    let mut k = side2(to_object);
    let keys = field_keys(&k);
    assert!(keys.contains(&FieldKey::ZielVersatz2) && keys.contains(&FieldKey::Verjuengung2));
    assert!(!keys.contains(&FieldKey::Abstand2) && !keys.contains(&FieldKey::ZielVersatz));
    assert_eq!(field_value(&k, FieldKey::ZielVersatz2), Some(1.25));
    assert_eq!(field_value(&k, FieldKey::Abstand2), None);
    assert!(set_field_value(&mut k, FieldKey::ZielVersatz2, -2.0));
    assert_eq!(field_value(&k, FieldKey::ZielVersatz2), Some(-2.0));
    assert!(!set_field_value(&mut k, FieldKey::Abstand2, 1.0));

    let all = side2(Extent::All { flip: false });
    let keys = field_keys(&all);
    assert!(keys.contains(&FieldKey::Verjuengung2));
    assert!(!keys.contains(&FieldKey::Abstand2) && !keys.contains(&FieldKey::ZielVersatz2));

    let dist = side2(Extent::Distance);
    let keys = field_keys(&dist);
    assert!(keys.contains(&FieldKey::Abstand2) && !keys.contains(&FieldKey::ZielVersatz2));
    assert_eq!(
        FieldKey::from_file_key("zielversatz2"),
        Some(FieldKey::ZielVersatz2)
    );
}

#[test]
fn faces_and_curves_as_profile_are_not_computed_yet() {
    let (mut d, cube, _, _) = base_document();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![face(cube.0)]),
                height: 1.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(!m.is_empty()),
        s => panic!("{s:?}"),
    }
}

#[test]
fn new_body_does_not_depend_on_a_stored_participant_list() {
    let (_, cube, sketch, refs) = base_document();
    let list = Participants::Fixed(vec![BodyRef {
        feature: cube,
        index: 0,
    }]);
    // Neuer Körper: die gespeicherte Liste bindet nicht an den Quader.
    let new_body = extrude(
        sketch,
        refs.clone(),
        Some(ExtrudeOptions {
            op: BodyOp::NewBody,
            participants: list.clone(),
            ..Default::default()
        }),
    );
    assert_eq!(new_body.dependencies(), vec![sketch]);
    // Verbinden mit derselben Liste: der Quader ist ein harter Bezug.
    let join = extrude(
        sketch,
        refs,
        Some(ExtrudeOptions {
            op: BodyOp::Join,
            participants: list,
            ..Default::default()
        }),
    );
    assert!(join.dependencies().contains(&cube));
}
