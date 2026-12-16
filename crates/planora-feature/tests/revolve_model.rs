//! Datenmodell der Drehoptionen (TP 5b, Task 4): `options: None` rechnet wie bisher, die
//! harten Bezüge der Optionen, die Normalisierung und die Formelfelder.

use planora_feature::planes::{AxisRef, PlaneBase, StdAxis};
use planora_feature::*;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::CurveId;
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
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

fn revolve(options: Option<RevolveOptions>) -> FeatureKind {
    FeatureKind::Revolve {
        sketch: FeatureId(1),
        profiles: ProfileSel::Index(0),
        axis: CurveId::from_index(0),
        options: options.map(Box::new),
    }
}

fn deps(o: RevolveOptions) -> Vec<FeatureId> {
    revolve(Some(o)).dependencies()
}

#[test]
fn options_none_is_todays_revolve() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, -1.0).unwrap(),
        sk.add_point(0.0, 11.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 10.0))
        .unwrap();
    let s = d
        .add_feature(
            "S",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let r = d
        .add_feature(
            "Rotation 1",
            FeatureKind::Revolve {
                sketch: s,
                profiles: ProfileSel::Index(0),
                axis,
                options: None,
            },
        )
        .unwrap();
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    let bodies = d.visible_bodies();
    assert_eq!(bodies.len(), 1);
    let want = 4000.0 * std::f64::consts::PI;
    let got = volume(bodies[0].solid);
    // Die Netzprobe sitzt knapp unter dem Kreis (Sehnentoleranz).
    assert!((got - want).abs() < want * 1e-3, "{got} statt {want}");
    d.check_invariants().unwrap();
}

#[test]
fn default_options_normalize_to_none() {
    let o = RevolveOptions::default();
    assert!(o.is_default());
    assert_eq!(o.axis, None);
    assert!(o.project_axis);
    assert_eq!(o.extent, RevolveExtent::Full);
    assert_eq!(o.angle, 360.0);
    assert_eq!(o.direction, RevolveDirection::OneSide);
    assert_eq!(o.op, BodyOp::NewBody);
    assert_eq!(o.participants, Participants::default());
    // Eine echte Abweichung bleibt eine.
    let changed = RevolveOptions {
        project_axis: false,
        ..Default::default()
    };
    assert!(!changed.is_default());
    assert!(!changed.normalized().is_default());
}

#[test]
fn full_ignores_direction_and_angle_when_normalized() {
    let ghost = RevolveOptions {
        extent: RevolveExtent::Full,
        direction: RevolveDirection::Symmetric,
        angle: 90.0,
        ..Default::default()
    };
    assert!(!ghost.is_default());
    assert_eq!(ghost.normalized(), RevolveOptions::default());
    let two = RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::Angle,
            angle: 30.0,
        }),
        angle: -10.0,
        ..Default::default()
    };
    assert!(two.normalized().is_default());
    // Bei einem Winkel bleibt alles, wie es ist.
    let kept = RevolveOptions {
        extent: RevolveExtent::Angle,
        direction: RevolveDirection::Symmetric,
        angle: 90.0,
        ..Default::default()
    };
    assert_eq!(kept.clone().normalized(), kept);
}

#[test]
fn dependencies_cover_axis_target_and_participants() {
    // Der Platzhalter `axis` zählt nicht; ohne Optionen nur die Skizze.
    assert_eq!(revolve(None).dependencies(), vec![FeatureId(1)]);
    assert_eq!(deps(RevolveOptions::default()), vec![FeatureId(1)]);

    let mk = |axis| RevolveOptions {
        axis: Some(axis),
        ..Default::default()
    };
    assert_eq!(
        deps(mk(RevolveAxisRef::Axis(AxisRef::Standard(StdAxis::Z)))),
        vec![FeatureId(1)]
    );
    assert_eq!(
        deps(mk(RevolveAxisRef::Axis(AxisRef::Edge(edge(4, 5))))),
        vec![FeatureId(1), FeatureId(4), FeatureId(5)]
    );
    assert_eq!(
        deps(mk(RevolveAxisRef::Axis(AxisRef::SketchLine {
            sketch: FeatureId(3),
            curve: CurveId::from_index(2),
        }))),
        vec![FeatureId(1), FeatureId(3)]
    );
    assert_eq!(
        deps(mk(RevolveAxisRef::CylinderFace(face(6)))),
        vec![FeatureId(1), FeatureId(6)]
    );

    // Ziel von „Bis Objekt“ auf Seite 1 (Ebene) und Seite 2 (Eckpunkt).
    let to_plane = RevolveOptions {
        extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Plane(FeatureId(7)))),
        ..Default::default()
    };
    assert_eq!(deps(to_plane), vec![FeatureId(1), FeatureId(7)]);
    let side2 = RevolveOptions {
        extent: RevolveExtent::Angle,
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent: RevolveExtent::ToObject(ExtentTarget::Vertex(VertexRef {
                edge: edge(8, 9),
                end: true,
            })),
            angle: 0.0,
        }),
        ..Default::default()
    };
    assert_eq!(deps(side2), vec![FeatureId(1), FeatureId(8), FeatureId(9)]);

    // Fester Körper; bei Auto kein Bezug.
    let fixed = RevolveOptions {
        op: BodyOp::Join,
        participants: Participants::Fixed(vec![BodyRef {
            feature: FeatureId(2),
            index: 0,
        }]),
        ..Default::default()
    };
    assert_eq!(deps(fixed), vec![FeatureId(1), FeatureId(2)]);
    let auto = RevolveOptions {
        op: BodyOp::Join,
        participants: Participants::Auto,
        ..Default::default()
    };
    assert_eq!(deps(auto), vec![FeatureId(1)]);
}

#[test]
fn field_keys_follow_the_chosen_options() {
    let keys = |o: RevolveOptions| field_keys(&revolve(Some(o)));
    assert_eq!(keys(RevolveOptions::default()), vec![]);
    assert_eq!(field_keys(&revolve(None)), vec![]);
    let angle = RevolveOptions {
        extent: RevolveExtent::Angle,
        angle: 90.0,
        ..Default::default()
    };
    assert_eq!(keys(angle.clone()), vec![FieldKey::Winkel]);
    let two = |extent| RevolveOptions {
        direction: RevolveDirection::TwoSides(RevolveSide2 {
            extent,
            angle: 45.0,
        }),
        ..angle.clone()
    };
    assert_eq!(
        keys(two(RevolveExtent::Angle)),
        vec![FieldKey::Winkel, FieldKey::Winkel2]
    );
    // Bei einem Ziel der Seite 2 gibt es nur den Winkel der Seite 1.
    let target = RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Plane(FeatureId(7))));
    assert_eq!(keys(two(target)), vec![FieldKey::Winkel]);
    let sym = RevolveOptions {
        direction: RevolveDirection::Symmetric,
        ..angle.clone()
    };
    assert_eq!(keys(sym), vec![FieldKey::Winkel]);

    // Lesen und Schreiben über die Formelfelder.
    let mut kind = revolve(Some(two(RevolveExtent::Angle)));
    assert_eq!(field_value(&kind, FieldKey::Winkel), Some(90.0));
    assert_eq!(field_value(&kind, FieldKey::Winkel2), Some(45.0));
    assert!(set_field_value(&mut kind, FieldKey::Winkel2, -30.0));
    assert!(set_field_value(&mut kind, FieldKey::Winkel, 120.0));
    assert_eq!(field_value(&kind, FieldKey::Winkel), Some(120.0));
    assert_eq!(field_value(&kind, FieldKey::Winkel2), Some(-30.0));
    assert_eq!(field_value(&revolve(None), FieldKey::Winkel), None);
    assert!(!set_field_value(&mut revolve(None), FieldKey::Winkel, 5.0));
    assert_eq!(FieldKey::from_file_key("winkel2"), Some(FieldKey::Winkel2));
}

#[test]
fn only_revolves_with_an_operation_have_combine_data() {
    // Mit Operation ≠ „Neuer Körper“ verrechnet das Drehen Körper (Task 6).
    let join = revolve(Some(RevolveOptions {
        op: BodyOp::Join,
        participants: Participants::Auto,
        ..Default::default()
    }));
    assert!(join.combines_bodies());
    let (op, parts) = join.combine_data().unwrap();
    assert_eq!(op, BodyOp::Join);
    assert_eq!(*parts, Participants::Auto);
    assert!(revolve(None).combine_data().is_none());
    assert!(!revolve(None).combines_bodies());
    assert!(
        revolve(Some(RevolveOptions::default()))
            .combine_data()
            .is_none()
    );
}

#[test]
fn new_body_does_not_depend_on_a_stored_participant_list() {
    let list = Participants::Fixed(vec![BodyRef {
        feature: FeatureId(2),
        index: 0,
    }]);
    // Neuer Körper: die gespeicherte Liste bindet nicht an Feature 2.
    let new_body = RevolveOptions {
        op: BodyOp::NewBody,
        participants: list.clone(),
        ..Default::default()
    };
    assert_eq!(deps(new_body), vec![FeatureId(1)]);
    // Verbinden mit derselben Liste: Feature 2 ist ein harter Bezug.
    let join = RevolveOptions {
        op: BodyOp::Join,
        participants: list,
        ..Default::default()
    };
    assert_eq!(deps(join), vec![FeatureId(1), FeatureId(2)]);
}
