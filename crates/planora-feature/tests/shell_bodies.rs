//! „Schale“ zusammen mit den Körperbefehlen: ausgehöhlte Körper verschieben, kopieren, ausrichten
//! und entfernen; verschobene und kopierte Körper aushöhlen; Bezüge und Kette je Körper.

use planora_feature::planes::PointRef;
use planora_feature::*;
use planora_kernel::blend::topo::face_name;
use planora_kernel::{Solid, base_role, validate};
use planora_math::{DVec3, Tolerance};

/// Quader 40×30×20, oben offen, innen 2.
const OPEN: f64 = 24000.0 - 36.0 * 26.0 * 18.0;

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    ok(d, id);
    id
}

#[track_caller]
fn ok(d: &Document, id: FeatureId) {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
}

/// Quader 40×30×20 ab `x`.
fn block(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    body(add(d, name, kind), 0)
}

fn volume(s: &Solid) -> f64 {
    validate(s).unwrap();
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

#[track_caller]
fn is(d: &Document, r: BodyRef, want: f64, min: DVec3) {
    let s = d.body(r).unwrap();
    let got = volume(s);
    assert!((got - want).abs() < 1e-6 * want, "{got}, erwartet {want}");
    let low = s
        .vertices
        .iter()
        .fold(DVec3::INFINITY, |m, (_, v)| m.min(v.point));
    assert!(low.distance(min) < 1e-9, "{low}, erwartet {min}");
}

/// Die Oberseite: die Fläche mit der Herkunft „Deckel“, auch an einer Kopie.
fn top(d: &Document, r: BodyRef) -> FaceRef {
    let s = d.body(r).unwrap();
    let (id, _) = s
        .faces
        .iter()
        .find(|(id, _)| base_role(&face_name(s, *id)) == "Deckel")
        .expect("Deckel");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Schale innen 2; `open` öffnet die Oberseite.
fn shell(d: &mut Document, bodies: &[(BodyRef, bool)]) -> FeatureId {
    let target = |&(body, open): &(BodyRef, bool)| ShellTarget {
        body,
        faces: if open { vec![top(d, body)] } else { vec![] },
    };
    let spec = ShellSpec {
        targets: bodies.iter().map(target).collect(),
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 2.0,
        outside: 0.0,
    };
    add(d, "Schale 1", FeatureKind::Shell(spec))
}

fn moved(d: &mut Document, bodies: &[BodyRef], motion: Motion) -> FeatureId {
    let bodies = bodies.to_vec();
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    add(d, "Verschieben 1", kind)
}

fn by(delta: DVec3) -> Motion {
    Motion::Translate {
        space: Space::Component,
        delta,
    }
}

fn set_height(d: &mut Document, r: BodyRef, height: f64) {
    d.update(r.feature, |k| match k {
        FeatureKind::Box { size, .. } => size.z = height,
        _ => unreachable!(),
    })
    .unwrap();
}

#[test]
fn a_shelled_body_moves_copies_and_goes() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let s = shell(&mut d, &[(a, true)]);
    let m = moved(&mut d, &[body(s, 0)], by(DVec3::new(100.0, 0.0, 5.0)));
    is(&d, body(m, 0), OPEN, DVec3::new(100.0, 0.0, 5.0));
    assert_eq!(d.body_key(body(m, 0)), d.body_key(a));

    let c = d.add_body_copy("Kopie", &[body(m, 0)]).unwrap();
    ok(&d, c);
    is(&d, body(c, 0), OPEN, DVec3::new(100.0, 0.0, 5.0));
    assert_ne!(d.body_key(body(c, 0)), d.body_key(a));

    let name = d.removal_name(body(m, 0));
    add(&mut d, &name, FeatureKind::RemoveBody { body: body(m, 0) });
    let left: Vec<_> = d.visible_bodies().iter().map(|b| b.body).collect();
    assert_eq!(left, [body(c, 0)]);
}

/// Der Bezug sitzt am inneren Boden, den erst die Schale erzeugt.
#[test]
fn a_shelled_body_aligns_by_its_inner_face() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let s = shell(&mut d, &[(a, true)]);
    let solid = d.body(body(s, 0)).unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(id, _)| face_name(solid, *id).ends_with("/Boden"))
        .expect("innerer Boden");
    let inner = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let motion = Motion::Align {
        from: AlignRef::Face(inner),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let m = moved(&mut d, &[body(s, 0)], motion);
    let got = volume(d.body(body(m, 0)).unwrap());
    assert!((got - OPEN).abs() < 1e-6 * OPEN);
    // Der Bezug überlebt eine Änderung davor.
    set_height(&mut d, a, 30.0);
    ok(&d, s);
    ok(&d, m);
}

/// Die geöffnete Fläche liegt am verschobenen bzw. am kopierten Körper und folgt dem Quader.
#[test]
fn moved_and_copied_bodies_can_be_shelled() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let m = moved(&mut d, &[a], by(DVec3::new(100.0, 0.0, 0.0)));
    let c = d.add_body_copy("Kopie", &[body(m, 0)]).unwrap();
    let s = shell(&mut d, &[(body(c, 0), true), (body(m, 0), true)]);
    let at = DVec3::new(100.0, 0.0, 0.0);
    for i in 0..2 {
        is(&d, body(s, i), OPEN, at);
    }
    assert_eq!(d.body_key(body(s, 0)), d.body_key(body(c, 0)));
    assert_eq!(d.body_key(body(s, 1)), d.body_key(a));

    set_height(&mut d, a, 30.0);
    ok(&d, s);
    for i in 0..2 {
        is(&d, body(s, i), 36000.0 - 36.0 * 26.0 * 28.0, at);
    }
}

#[test]
fn each_shelled_body_has_its_own_end_and_chain() {
    let mut d = Document::new();
    let [a, b] = [("A", 0.0), ("B", 100.0)].map(|(n, x)| block(&mut d, n, x));
    let s = shell(&mut d, &[(a, true), (b, false)]);
    let m = moved(&mut d, &[body(s, 1)], by(DVec3::new(0.0, 50.0, 0.0)));
    let ends = d.body_ends();
    assert_eq!(ends.end(a), body(s, 0));
    assert_eq!(ends.end(b), body(m, 0));
    let chain = |r| {
        let mut c = d.body_chain(r);
        c.sort();
        c
    };
    assert_eq!(chain(body(s, 0)), [a.feature, s]);
    assert_eq!(chain(body(m, 0)), [b.feature, s, m]);
}

/// Eine Schale, die vor einem Verschieben eingefügt wird, nimmt dessen Körper mit.
#[test]
fn a_shell_inserted_before_a_move_is_taken_along() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let b = block(&mut d, "B", 100.0);
    let m = moved(&mut d, &[a, b], by(DVec3::new(0.0, 50.0, 0.0)));
    d.set_marker(2).unwrap();
    let s = shell(&mut d, &[(b, true), (a, false)]);
    d.set_marker(4).unwrap();
    ok(&d, m);
    let FeatureKind::MoveBodies(step) = &d.feature(m).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(step.bodies, [body(s, 1), body(s, 0)]);
    is(&d, body(m, 1), OPEN, DVec3::new(100.0, 50.0, 0.0));
}

/// B kommt nachträglich in die Schale und wieder heraus: Verschieben, Kopie und Entfernen dahinter
/// bleiben bei ihrem Körper.
#[test]
fn later_body_steps_keep_a_body_taken_in_and_out() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let b = block(&mut d, "B", 100.0);
    let s = shell(&mut d, &[(a, true)]);
    let at = DVec3::new(100.0, 50.0, 0.0);
    let m = moved(&mut d, &[b], by(DVec3::new(0.0, 50.0, 0.0)));
    let c = d.add_body_copy("Kopie", &[body(m, 0)]).unwrap();
    let name = d.removal_name(body(m, 0));
    let r = add(&mut d, &name, FeatureKind::RemoveBody { body: body(m, 0) });
    let start = d.snapshot();
    let edits = d.model_edit_count();
    let bodies = |d: &Document, id| match &d.feature(id).unwrap().kind {
        FeatureKind::MoveBodies(m) => m.bodies.clone(),
        FeatureKind::CopyBodies(c) => c.bodies().collect(),
        FeatureKind::RemoveBody { body } => vec![*body],
        _ => unreachable!(),
    };
    let set = |d: &mut Document, with_b: bool| {
        d.update(s, |k| {
            let FeatureKind::Shell(spec) = k else {
                unreachable!()
            };
            spec.targets.truncate(1);
            if with_b {
                spec.targets.push(ShellTarget {
                    body: b,
                    faces: vec![],
                });
            }
        })
        .unwrap();
        for id in [s, m, c, r] {
            ok(d, id);
        }
    };
    set(&mut d, true);
    assert_eq!(d.model_edit_count(), edits + 1, "ein Rückgängig-Schritt");
    assert_eq!(bodies(&d, m), [body(s, 1)]);
    assert_eq!(bodies(&d, c), [body(m, 0)]);
    assert_eq!(bodies(&d, r), [body(m, 0)]);
    is(&d, body(c, 0), 24000.0 - 36.0 * 26.0 * 16.0, at);
    let left: Vec<_> = d.visible_bodies().iter().map(|b| b.body).collect();
    assert_eq!(left, [body(s, 0), body(c, 0)]);

    set(&mut d, false);
    assert_eq!(bodies(&d, m), [b]);
    is(&d, body(c, 0), 24000.0, at);
    assert!(d.snapshot().same_content(&start), "wie vor dem Aufnehmen");
}

/// Ebenso, wenn Kopie und Entfernen den Körper selbst nennen.
#[test]
fn a_copy_and_a_removal_of_the_body_itself_follow_too() {
    for remove in [false, true] {
        let mut d = Document::new();
        let a = block(&mut d, "A", 0.0);
        let b = block(&mut d, "B", 100.0);
        let s = shell(&mut d, &[(a, true)]);
        let last = if remove {
            let name = d.removal_name(b);
            add(&mut d, &name, FeatureKind::RemoveBody { body: b })
        } else {
            d.add_body_copy("Kopie", &[b]).unwrap()
        };
        for (with_b, want) in [(true, body(s, 1)), (false, b)] {
            d.update(s, |k| {
                let FeatureKind::Shell(spec) = k else {
                    unreachable!()
                };
                spec.targets.truncate(1);
                if with_b {
                    spec.targets.push(ShellTarget {
                        body: b,
                        faces: vec![],
                    });
                }
            })
            .unwrap();
            ok(&d, last);
            let got = match &d.feature(last).unwrap().kind {
                FeatureKind::RemoveBody { body } => *body,
                FeatureKind::CopyBodies(c) => c.bodies().next().unwrap(),
                _ => unreachable!(),
            };
            assert_eq!(got, want, "{remove} {with_b}");
        }
    }
}
