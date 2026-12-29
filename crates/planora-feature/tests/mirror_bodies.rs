//! Schritt „Spiegeln“ mit Körpern (TP 12 E1).

use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::{BoolOp, Solid, validate};
use planora_math::{DVec3, Frame, Tolerance};

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add_box(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(10.0, 8.0, 6.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    body(d.add_feature(name, kind).unwrap(), 0)
}

/// Spiegelt an der YZ-Ebene (x → −x).
fn mirror(d: &mut Document, bodies: &[BodyRef], join: bool) -> FeatureId {
    let s = MirrorStep {
        objects: bodies.to_vec().into(),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join,
        names: Default::default(),
    };
    let id = d
        .add_feature("Spiegeln1", FeatureKind::Mirror(Box::new(s)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

fn span(d: &Document, r: BodyRef) -> (f64, f64) {
    d.body(r)
        .unwrap()
        .vertices
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (_, v)| {
            (a.min(v.point.x), b.max(v.point.x))
        })
}

fn volume(d: &Document, r: BodyRef) -> f64 {
    let s = d.body(r).unwrap();
    assert!(validate(s).is_ok());
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} statt {b}");
}

#[test]
fn a_new_body_is_the_mirror_image() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 5.0);
    let id = mirror(&mut d, &[a], false);
    let m = body(id, 0);
    assert_eq!(span(&d, m), (-15.0, -5.0));
    close(volume(&d, m), 480.0, 1e-6);
    assert_eq!(d.visible_bodies().len(), 2);
    assert_eq!(d.body_display_name(m).unwrap(), "Klotz (1)");
    assert_eq!(d.shape_origin(m), a);
}

#[test]
fn round_bodies_stay_valid() {
    let mut d = Document::new();
    let c = d
        .add_feature(
            "Kegel",
            FeatureKind::Cone {
                radius: 5.0,
                height: 9.0,
                origin: DVec3::new(12.0, 3.0, 0.0),
            },
        )
        .unwrap();
    let before = volume(&d, body(c, 0));
    let id = mirror(&mut d, &[body(c, 0)], false);
    close(volume(&d, body(id, 0)), before, 1e-3);
}

#[test]
fn join_replaces_the_original() {
    let mut d = Document::new();
    // Die eigene Seitenfläche liegt auf der Spiegelebene.
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = mirror(&mut d, &[a], true);
    let r = body(id, 0);
    assert_eq!(d.visible_bodies().len(), 1);
    assert_eq!(span(&d, r), (-10.0, 10.0));
    close(volume(&d, r), 960.0, 1e-6);
    assert_eq!(d.body_key(r), d.body_key(a));
    assert_eq!(d.body_display_name(r).unwrap(), "Klotz");
    assert_eq!(d.feature(id).unwrap().warning(), None);
    // Gemessen in Fusion (Handtest E1): keine Naht, 6 Flächen und 12 Kanten.
    let s = d.body(r).unwrap();
    assert_eq!((s.faces.len(), s.edges.len()), (6, 12));
}

#[test]
fn join_without_contact_leaves_two_bodies_and_warns() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 5.0);
    let b = add_box(&mut d, "Keil", 0.0);
    let id = mirror(&mut d, &[a, b], true);
    assert_eq!(d.visible_bodies().len(), 3);
    assert!(d.feature(id).unwrap().warning().is_some());
    let mut names: Vec<_> = (0..3)
        .map(|i| d.body_display_name(body(id, i)).unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["Keil", "Klotz", "Klotz (1)"]);
    // Überlappung verschiedener Körper verbindet sie nicht miteinander.
    close(volume(&d, body(id, 1)), 960.0, 1e-6);
}

#[test]
fn two_unconnected_bodies_get_their_own_keys() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 5.0);
    let b = add_box(&mut d, "Keil", 30.0);
    let id = mirror(&mut d, &[a, b], true);
    let keys: std::collections::HashSet<_> = (0..4).map(|i| d.body_key(body(id, i))).collect();
    assert_eq!(keys.len(), 4);
}

#[test]
fn a_later_step_follows_the_join() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = mirror(&mut d, &[a], false);
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![a],
        motion: Motion::Translate {
            space: Space::Component,
            delta: DVec3::new(0.0, 0.0, 50.0),
        },
    });
    let m = d.add_feature("Verschieben1", kind).unwrap();
    d.update(id, |k| {
        if let FeatureKind::Mirror(s) = k {
            s.join = true;
        }
    })
    .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    close(volume(&d, body(m, 0)), 960.0, 1e-6);
}

#[test]
fn each_joined_body_keeps_its_own_line() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 40.0);
    let id = mirror(&mut d, &[a, b], true);
    // A berührt sein Spiegelbild, B nicht: A, B und die Kopie von B.
    for (i, from) in [a, b, b].into_iter().enumerate() {
        let chain = d.body_origin_chain(body(id, i));
        assert_eq!(chain, [from.feature, id], "{i}");
    }
}

/// Die Oberseite von `r` (z nach außen).
fn top(s: &Solid) -> (FaceRef, Frame) {
    let up = |f| planora_sketch::plane_of_face(s, f).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999);
    let face = s.faces.iter().map(|(id, _)| id).find(|f| up(*f)).unwrap();
    let at = planora_sketch::plane_of_face(s, face).unwrap();
    (
        FaceRef::from_face(s, face, &Tolerance::default()).unwrap(),
        at,
    )
}

/// Rundung und Bohrung am Spiegelbild tragen ab wie am Original.
#[test]
fn a_mirror_image_can_be_rounded_and_drilled() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 5.0);
    let id = mirror(&mut d, &[a], false);
    let copy = body(id, 0);
    let s = d.body(copy).unwrap();
    let (face, frame) = top(s);
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            let [p, q] = [e.start, e.end].map(|v| s.vertices.get(v).unwrap().point);
            (q - p).normalize().dot(DVec3::Z).abs() > 0.999
        })
        .unwrap();
    let edge = EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap();

    let middle = DVec3::new(-10.0, 4.0, 6.0) - frame.origin;
    let (u, v) = (middle.dot(frame.x), middle.dot(frame.y));
    let mut sketch = planora_sketch::Sketch::new(frame, "Skizze", Tolerance::default());
    let p = sketch.add_point(u, v).unwrap();
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::OnFace(face),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sk = d.add_feature("Skizze 1", sketch).unwrap();
    let hole = FeatureKind::Hole(Box::new(HoleFeature {
        placement: HolePlacement::FromSketch(vec![(sk, p)]),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 2.0,
        tip_angle: None,
        extent: HoleExtent::Distance(3.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }));
    let h = d.add_feature("Bohrung 1", hole).unwrap();
    assert_eq!(d.feature(h).unwrap().status, FeatureStatus::Ok);
    let bored = 480.0 - std::f64::consts::PI * 3.0;
    close(volume(&d, body(h, 0)), bored, 0.1);

    let round = FeatureKind::Verrunden {
        body: body(h, 0),
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 1.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", round).unwrap();
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    let cut = (1.0 - std::f64::consts::FRAC_PI_4) * 6.0;
    close(volume(&d, body(r, 0)), bored - cut, 0.1);
}

/// Halbes Teil mit halber Bohrung: „Verbinden“ macht wie Fusion eine runde Fläche daraus, ohne Naht
/// in den ebenen Flächen.
#[test]
fn halves_join_to_whole_round_faces() {
    let origin = DVec3::new(0.0, 4.0, 0.0);
    let radius = 2.0;
    let round = FeatureKind::Cylinder {
        radius,
        height: 6.0,
        origin,
    };
    let sharp = FeatureKind::Cone {
        radius,
        height: 9.0,
        origin,
    };
    for kind in [round, sharp] {
        let mut d = Document::new();
        let target = add_box(&mut d, "Klotz", 0.0);
        let tool = body(d.add_feature("Werkzeug", kind).unwrap(), 0);
        let kind = FeatureKind::Boolean {
            target,
            tool,
            op: BoolOp::Difference,
        };
        let part = body(d.add_feature("Abziehen", kind).unwrap(), 0);
        let half = volume(&d, part);
        let whole = body(mirror(&mut d, &[part], true), 0);
        close(volume(&d, whole), 2.0 * half, 1e-6);
        assert_eq!(d.body(whole).unwrap().faces.len(), 7);
    }
}
