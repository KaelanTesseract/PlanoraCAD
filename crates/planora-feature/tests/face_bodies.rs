//! „Fläche versetzen“ und „Fläche ersetzen“ zusammen mit den Körperbefehlen: bewegte, kopierte,
//! ausgerichtete und skalierte Körper an ihren Flächen ändern; geänderte Körper bewegen, skalieren,
//! kopieren und entfernen; Bezüge, Ende und Kette je Körper.

use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::blend::topo::face_name;
use planora_kernel::{Solid, base_role, validate};
use planora_math::{DVec3, Tolerance};

const BASE: f64 = 40.0 * 30.0;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

#[track_caller]
fn ok(d: &Document, id: FeatureId) {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
}

#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    ok(d, id);
    id
}

/// Quader 40×30×20 ab `x`.
fn block(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(40.0, 30.0, 20.0),
        origin: v(x, 0.0, 0.0),
    };
    body(add(d, name, kind), 0)
}

fn volume(s: &Solid) -> f64 {
    validate(s).unwrap();
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Der Körper hat dieses Volumen und diese kleinste Ecke.
#[track_caller]
fn is(d: &Document, r: BodyRef, want: f64, min: DVec3) {
    let s = d.body(r).unwrap();
    let got = volume(s);
    assert!((got - want).abs() < 1e-6 * want, "{got}, erwartet {want}");
    let low = s
        .vertices
        .iter()
        .fold(DVec3::INFINITY, |m, (_, p)| m.min(p.point));
    assert!(low.distance(min) < 1e-9, "{low}, erwartet {min}");
}

/// Die Oberseite: die Fläche mit der Herkunft „Deckel“, auch an einer Kopie.
fn top(d: &Document, r: BodyRef) -> FaceRef {
    let s = d.body(r).unwrap();
    let is_top = |id| base_role(&face_name(s, id)) == "Deckel";
    let (id, _) = s.faces.iter().find(|(id, _)| is_top(*id)).expect("Deckel");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn picks(d: &Document, bodies: &[BodyRef]) -> Vec<FacePick> {
    let pick = |&body: &BodyRef| FacePick {
        body,
        faces: vec![top(d, body)],
    };
    bodies.iter().map(pick).collect()
}

/// Oberseiten um `distance` versetzt.
fn offset(d: &mut Document, bodies: &[BodyRef], distance: f64) -> FeatureId {
    let picks = picks(d, bodies);
    let spec = OffsetFacesSpec { picks, distance };
    add(d, "Fläche versetzen 1", FeatureKind::OffsetFaces(spec))
}

fn replace(d: &mut Document, bodies: &[BodyRef], target: ReplaceWith) -> FeatureId {
    let spec = ReplaceFacesSpec {
        picks: picks(d, bodies),
        tangent_chain: false,
        target,
    };
    add(d, "Fläche ersetzen 1", FeatureKind::ReplaceFaces(spec))
}

fn moved(d: &mut Document, bodies: &[BodyRef], motion: Motion) -> FeatureId {
    let bodies = bodies.to_vec();
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    add(d, "Verschieben 1", kind)
}

fn by(delta: DVec3) -> Motion {
    let space = Space::Component;
    Motion::Translate { space, delta }
}

fn scaled(d: &mut Document, r: BodyRef, factors: ScaleFactors) -> FeatureId {
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![r],
        point: PointRef::Origin,
        factors,
    });
    add(d, "Maßstab 1", kind)
}

fn set_height(d: &mut Document, r: BodyRef, height: f64) {
    d.update(r.feature, |k| match k {
        FeatureKind::Box { size, .. } => size.z = height,
        _ => unreachable!(),
    })
    .unwrap();
}

/// Verschoben, kopiert, ausgerichtet und skaliert: Danach lässt sich die Oberseite versetzen und
/// ersetzen, und der Bezug folgt dem Quader.
#[test]
fn placed_and_scaled_bodies_take_face_steps() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let m = body(moved(&mut d, &[a], by(v(100.0, 0.0, 0.0))), 0);
    let c = body(d.add_body_copy("Kopie", &[m]).unwrap(), 0);
    let align = Motion::Align {
        from: AlignRef::Face(top(&d, c)),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let al = body(moved(&mut d, &[c], align), 0);
    let s = body(scaled(&mut d, m, ScaleFactors::Axes(v(1.0, 2.0, 0.5))), 0);

    let o = offset(&mut d, &[al, s], 5.0);
    assert_eq!(d.body_key(body(o, 0)), d.body_key(c));
    assert_eq!(d.body_key(body(o, 1)), d.body_key(a));
    let vol = |d: &Document, i| volume(d.body(body(o, i)).unwrap());
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-6 * want, "{got} {want}");
    near(vol(&d, 0), BASE * 25.0);
    near(vol(&d, 1), 2.0 * BASE * 15.0);

    let level = ReplaceWith::Plane(PlaneBase::Face(top(&d, body(o, 0))));
    let r = replace(&mut d, &[body(o, 1)], level);
    // Die Oberseite der ausgerichteten Kopie liegt nach dem Versatz bei z = 5.
    is(&d, body(r, 0), 2.0 * BASE * 5.0, v(100.0, 0.0, 0.0));

    set_height(&mut d, a, 30.0);
    for id in [o, r] {
        ok(&d, id);
    }
    near(vol(&d, 0), BASE * 35.0);
    near(vol(&d, 1), 2.0 * BASE * 20.0);
}

/// Umgekehrt: Der geänderte Körper lässt sich bewegen, skalieren, kopieren und entfernen; ein
/// späterer Bezug auf die versetzte Fläche hält.
#[test]
fn changed_bodies_move_scale_copy_and_go() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let o = body(offset(&mut d, &[a], 5.0), 0);
    let m = body(moved(&mut d, &[o], by(v(100.0, 0.0, 5.0))), 0);
    is(&d, m, BASE * 25.0, v(100.0, 0.0, 5.0));
    let s = body(scaled(&mut d, m, ScaleFactors::Uniform(2.0)), 0);
    is(&d, s, 8.0 * BASE * 25.0, v(200.0, 0.0, 10.0));
    assert_eq!(d.body_key(s), d.body_key(a));
    let c = body(d.add_body_copy("Kopie", &[s]).unwrap(), 0);
    assert_ne!(d.body_key(c), d.body_key(a));
    let name = d.removal_name(s);
    add(&mut d, &name, FeatureKind::RemoveBody { body: s });
    let last = offset(&mut d, &[c], -10.0);
    is(&d, body(last, 0), 4.0 * BASE * 40.0, v(200.0, 0.0, 10.0));
    let left: Vec<_> = d.visible_bodies().iter().map(|b| b.body).collect();
    assert_eq!(left, [body(last, 0)]);

    set_height(&mut d, a, 30.0);
    ok(&d, last);
    is(&d, body(last, 0), 4.0 * BASE * 60.0, v(200.0, 0.0, 10.0));
}

/// Ende und Kette zählen je Körper, auch solange der Schritt kein Ergebnis hat.
#[test]
fn each_changed_body_has_its_own_end_and_chain() {
    for replaced in [false, true] {
        let mut d = Document::new();
        let [a, b] = [("A", 0.0), ("B", 100.0)].map(|(n, x)| block(&mut d, n, x));
        let f = if replaced {
            let xy = PlaneBase::Standard(StandardPlane::XY);
            let def = planes::PlaneDef::Offset {
                base: xy,
                distance: 12.0,
                to: None,
            };
            let kind = FeatureKind::Plane(planes::PlaneFeature::new(def));
            let p = add(&mut d, "Ebene 1", kind);
            replace(&mut d, &[a, b], ReplaceWith::Plane(PlaneBase::Plane(p)))
        } else {
            offset(&mut d, &[a, b], 5.0)
        };
        let m = moved(&mut d, &[body(f, 1)], by(v(0.0, 50.0, 0.0)));
        let chain = |d: &Document, r| {
            let mut c = d.body_chain(r);
            c.sort();
            // Die Ebene gehört zu beiden Körpern.
            c.retain(|id| !matches!(d.feature(*id).unwrap().kind, FeatureKind::Plane(_)));
            c
        };
        let plane_in = |d: &Document, r| {
            let c = d.body_chain(r);
            c.iter()
                .any(|id| matches!(d.feature(*id).unwrap().kind, FeatureKind::Plane(_)))
        };
        assert_eq!(chain(&d, body(f, 0)), [a.feature, f]);
        assert_eq!(chain(&d, body(m, 0)), [b.feature, f, m]);
        assert_eq!(plane_in(&d, body(f, 0)), replaced);
        assert_eq!(plane_in(&d, body(m, 0)), replaced);
        assert_ne!(d.chain_key(body(f, 0)), d.chain_key(body(f, 1)));
        for marker in [d.features().len(), 2] {
            d.set_marker(marker).unwrap();
            let ends = d.body_ends();
            assert_eq!(ends.end(a), body(f, 0), "{marker}");
            assert_eq!(ends.end(b), body(m, 0), "{marker}");
        }
        d.set_marker(d.features().len()).unwrap();
        d.set_suppressed(f, true).unwrap();
        assert_eq!(d.body_ends().end(a), body(f, 0), "unterdrückt");
        assert_eq!(d.ends_of_step(f), [body(f, 0), body(m, 0)]);
    }
}

/// Vor einem Verschieben eingefügt, nimmt der Schritt dessen Körper mit.
#[test]
fn a_face_step_inserted_before_a_move_is_taken_along() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let b = block(&mut d, "B", 100.0);
    let m = moved(&mut d, &[a, b], by(v(0.0, 50.0, 0.0)));
    d.set_marker(2).unwrap();
    let o = offset(&mut d, &[b, a], 5.0);
    d.set_marker(4).unwrap();
    ok(&d, m);
    let FeatureKind::MoveBodies(step) = &d.feature(m).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(step.bodies, [body(o, 1), body(o, 0)]);
    is(&d, body(m, 1), BASE * 25.0, v(100.0, 50.0, 0.0));
}

/// B kommt nachträglich dazu und wieder heraus: Die Körperschritte dahinter bleiben bei ihrem
/// Körper.
#[test]
fn later_body_steps_keep_a_body_taken_in_and_out() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let b = block(&mut d, "B", 100.0);
    let o = offset(&mut d, &[a], 5.0);
    let m = moved(&mut d, &[b], by(v(0.0, 50.0, 0.0)));
    let s = scaled(&mut d, body(m, 0), ScaleFactors::Uniform(2.0));
    let c = d.add_body_copy("Kopie", &[b]).unwrap_err();
    assert!(!c.to_string().is_empty(), "B ist verbraucht");
    let start = d.snapshot();
    let b_pick = {
        let mut early = d.clone();
        early.set_marker(3).unwrap();
        picks(&early, &[b])
    };
    let set = |d: &mut Document, with_b: bool| {
        d.update(o, |k| {
            let FeatureKind::OffsetFaces(spec) = k else {
                unreachable!()
            };
            spec.picks.truncate(1);
            if with_b {
                spec.picks.extend(b_pick.clone());
            }
        })
        .unwrap();
        for id in [o, m, s] {
            ok(d, id);
        }
    };
    set(&mut d, true);
    is(&d, body(s, 0), 8.0 * BASE * 25.0, v(200.0, 100.0, 0.0));
    set(&mut d, false);
    is(&d, body(s, 0), 8.0 * BASE * 20.0, v(200.0, 100.0, 0.0));
    assert!(d.snapshot().same_content(&start), "wie vor dem Aufnehmen");
}

/// Der Zielkörper wird nur gelesen. Ein Schritt, der ihn verbraucht, rückt deshalb nicht davor.
#[test]
fn the_target_body_is_read_by_the_replace_step() {
    let mut d = Document::new();
    let a = block(&mut d, "A", 0.0);
    let b = block(&mut d, "B", 100.0);
    let target = ReplaceWith::Plane(PlaneBase::Face(top(&d, b)));
    let r = replace(&mut d, &[a], target);
    let m = moved(&mut d, &[b], by(v(0.0, 0.0, 7.0)));
    let got = d.check_move(&[m], DropTarget::Before(r), DropGroup::Outside);
    assert!(
        matches!(got, Err(MoveRefusal::BodyConsumed { reader, consumer }) if reader == r && consumer == m),
        "{got:?}"
    );
}

/// Ungleichmäßig gestreckte Rolle: Ihr Deckel lässt sich versetzen und ersetzen wie in Fusion. Der
/// ovale Mantel selbst nicht; dieser Schritt nennt ihn.
#[test]
fn an_oval_body_names_its_face() {
    let mut d = Document::new();
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::ZERO,
    };
    let roll = body(add(&mut d, "Rolle", kind), 0);
    let s = body(
        scaled(&mut d, roll, ScaleFactors::Axes(v(2.0, 1.0, 1.0))),
        0,
    );
    let surface = tr!("kernel-surface-elliptic-cylinder");
    let detail = tr!("kernel-elliptic-unsupported", surface = surface);
    let want = tr!("feature-err-kernel", detail = detail);
    let side = {
        let solid = d.body(s).unwrap();
        let mut faces = solid.faces.iter();
        let (id, _) = faces.find(|(_, f)| f.surface.is_elliptic()).unwrap();
        FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
    };
    let spec = OffsetFacesSpec {
        picks: vec![FacePick {
            body: s,
            faces: vec![side],
        }],
        distance: 1.0,
    };
    let kind = FeatureKind::OffsetFaces(spec);
    let id = d.add_feature("Fläche 1", kind).unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Error(want));
    d.delete(id).unwrap();

    let area = 50.0 * std::f64::consts::PI;
    let r = offset(&mut d, &[s], 1.0);
    ok(&d, r);
    let got = volume(d.body(body(r, 0)).unwrap());
    assert!((got - 11.0 * area).abs() < 1e-3, "{got}");
    d.delete(r).unwrap();
    let b = block(&mut d, "B", 100.0);
    let target = ReplaceWith::Plane(PlaneBase::Face(top(&d, b)));
    let height = d.body(b).unwrap().vertices.iter();
    let height = height.map(|(_, v)| v.point.z).fold(f64::MIN, f64::max);
    let r = replace(&mut d, &[s], target);
    ok(&d, r);
    let got = volume(d.body(body(r, 0)).unwrap());
    assert!((got - height * area).abs() < 1e-3, "{got}");
}
