//! Schritt „Kombinieren“ (TP 13 Etappe 3). Sollwerte aus Fusion: Entwurf §9, Fälle C.

use planora_feature::*;
use planora_kernel::blend::topo::face_name;
use planora_kernel::{BoolOp, Kernel, Solid};
use planora_math::{DVec3, Tolerance};

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

type Triple = (f64, f64, f64);

fn block(d: &mut Document, name: &str, size: Triple, at: Triple) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::from(size),
        origin: DVec3::from(at),
    };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

fn quader(d: &mut Document) -> BodyRef {
    block(d, "Ziel", (40.0, 30.0, 20.0), (0.0, 0.0, 0.0))
}

fn spec(target: BodyRef, tools: &[BodyRef], op: BoolOp, keep_tools: bool) -> FeatureKind {
    FeatureKind::Combine(CombineSpec {
        target,
        tools: tools.to_vec(),
        op,
        keep_tools,
    })
}

fn at(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

/// Volumen aller Körper des Schritts, der erste zuerst.
fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    (0..)
        .map_while(|index| d.body(at(id, index)))
        .map(volume)
        .collect()
}

fn assert_close(name: &str, got: &[f64], want: &[f64]) {
    let near = |(g, w): (&f64, &f64)| (g - w).abs() <= 1e-6 * w;
    let same = got.len() == want.len() && got.iter().zip(want).all(near);
    assert!(same, "{name}: {got:?}, erwartet {want:?}");
}

/// Boxen als Werkzeuge; Ergebnis des Schritts und alle Körper, die danach zu sehen sind.
fn run(tools: &[(Triple, Triple)], op: BoolOp, keep: bool) -> Result<(Vec<f64>, usize), String> {
    let mut d = Document::new();
    let q = quader(&mut d);
    let tools: Vec<_> = tools
        .iter()
        .enumerate()
        .map(|(n, (size, pos))| block(&mut d, &format!("Werkzeug {n}"), *size, *pos))
        .collect();
    let id = d
        .add_feature("Kombinieren", spec(q, &tools, op, keep))
        .unwrap();
    if let FeatureStatus::Error(e) = &d.feature(id).unwrap().status {
        return Err(e.to_string());
    }
    Ok((volumes(&d, id), d.visible_bodies().len()))
}

const POST: (Triple, Triple) = ((10.0, 10.0, 30.0), (-5.0, -5.0, 0.0));
const POST_2: (Triple, Triple) = ((10.0, 10.0, 30.0), (35.0, 25.0, 0.0));
const FAR: (Triple, Triple) = ((5.0, 5.0, 5.0), (100.0, 0.0, 0.0));

#[test]
fn values_from_fusion() {
    use BoolOp::{Difference as Cut, Intersection as Common, Union as Join};
    let check = |name: &str, tools: &[_], op, keep, want: &[f64], visible: usize| {
        let (got, n) = run(tools, op, keep).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_close(name, &got, want);
        assert_eq!(n, visible, "{name}: sichtbare Körper");
    };
    let posts = [POST, POST_2];
    check("C verbinden", &posts, Join, false, &[29000.0], 1);
    check("C verbinden, behalten", &posts, Join, true, &[29000.0], 3);
    check("C ausschneiden", &posts, Cut, false, &[23000.0], 1);
    check("C ausschneiden, behalten", &posts, Cut, true, &[23000.0], 3);
    check("C gemeinsam", &posts, Common, false, &[500.0, 500.0], 2);
    check(
        "C gemeinsam, behalten",
        &posts,
        Common,
        true,
        &[500.0; 2],
        4,
    );
    check("C1 verbinden", &[FAR], Join, false, &[24000.0, 125.0], 2);
    check("C1 ausschneiden", &[FAR], Cut, false, &[24000.0], 1);
    let two = [POST, FAR];
    check("C2 verbinden", &two, Join, false, &[26500.0, 125.0], 2);
    check("C2 ausschneiden", &two, Cut, false, &[23500.0], 1);
    check("C2 gemeinsam", &two, Common, false, &[500.0], 1);
    let wall = ((10.0, 40.0, 40.0), (10.0, -5.0, -10.0));
    check("C4", &[wall], Cut, false, &[12000.0, 6000.0], 2);
    check("C4b", &[wall], Cut, true, &[12000.0, 6000.0], 3);
    let overlap = [
        ((20.0, 30.0, 20.0), (0.0, 0.0, 0.0)),
        ((20.0, 10.0, 20.0), (10.0, 0.0, 0.0)),
    ];
    check("C7", &overlap, Common, false, &[14000.0], 1);
    let pin = |x: f64| ((10.0, 10.0, 30.0), (x, 10.0, 5.0));
    let three = [pin(0.0), pin(15.0), pin(30.0)];
    check("C8", &three, Cut, true, &[19500.0], 4);
    let all = ((60.0, 60.0, 60.0), (-10.0, -10.0, -10.0));
    assert!(run(&[FAR], Common, false).is_err(), "C1 gemeinsam");
    assert!(run(&[all], Cut, false).is_err(), "C3");
}

#[test]
fn contact_is_enough_to_join() {
    let faces = |size: Triple, pos: Triple| {
        let mut d = Document::new();
        let q = quader(&mut d);
        let t = block(&mut d, "Werkzeug", size, pos);
        let id = d
            .add_feature("Kombinieren", spec(q, &[t], BoolOp::Union, false))
            .unwrap();
        assert_close("V", &volumes(&d, id), &[25000.0]);
        d.kernel().counts(d.body(at(id, 0)).unwrap()).0
    };
    let size = (10.0, 10.0, 10.0);
    assert_eq!(faces(size, (40.0, 10.0, 0.0)), 10, "C5, Boden bündig");
    assert_eq!(
        faces(size, (40.0, 0.0, 0.0)),
        9,
        "C5, Boden und Seite bündig"
    );
    assert_eq!(faces(size, (40.0, 10.0, 20.0)), 12, "C6");
}

/// Eine Kette: Das zweite Werkzeug berührt nur das erste, auch in umgekehrter Reihenfolge.
#[test]
fn tools_join_through_each_other() {
    let near = ((10.0, 10.0, 10.0), (40.0, 0.0, 0.0));
    let next = ((10.0, 10.0, 10.0), (50.0, 0.0, 0.0));
    for tools in [[near, next], [next, near]] {
        let (got, _) = run(&tools, BoolOp::Union, false).unwrap();
        assert_close("Kette", &got, &[26000.0]);
    }
}

#[test]
fn warns_about_tools_without_contact() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let far = block(&mut d, "Weit weg", FAR.0, FAR.1);
    let id = d
        .add_feature("Kombinieren", spec(q, &[far], BoolOp::Difference, false))
        .unwrap();
    let warning = d.feature(id).unwrap().warning().unwrap().to_owned();
    assert!(warning.contains("Weit weg"), "{warning}");
}

#[test]
fn rejects_bad_picks() {
    for case in 0..3 {
        let mut d = Document::new();
        let q = quader(&mut d);
        let p = block(&mut d, "Werkzeug", POST.0, POST.1);
        let tools = [vec![], vec![q], vec![p, p]][case].clone();
        let kind = spec(q, &tools, BoolOp::Union, false);
        let bad = match d.add_feature("Kombinieren", kind) {
            Err(_) => true,
            Ok(id) => matches!(d.feature(id).unwrap().status, FeatureStatus::Error(_)),
        };
        assert!(bad, "{tools:?}");
    }
}

#[test]
fn keep_tools_keeps_key() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let p = block(&mut d, "Werkzeug", POST.0, POST.1);
    let key = d.body_key(p);
    let id = d
        .add_feature("Kombinieren", spec(q, &[p], BoolOp::Difference, true))
        .unwrap();
    assert!(d.visible_bodies().iter().any(|b| b.body == p));
    assert_eq!(d.body_key(p), key);
    assert_eq!(d.body_key(at(id, 0)), d.body_key(q));
    assert_eq!(d.body_display_name(at(id, 0)).as_deref(), Some("Ziel"));
    // Schnittflächen und Werkzeug haben verschiedene Namen, ein Bezug ist eindeutig.
    let names = |r: BodyRef| -> Vec<(u64, String)> {
        let s = d.body(r).unwrap();
        let tag = |f: &planora_kernel::Face| f.tag.clone().unwrap();
        s.faces
            .iter()
            .map(|(_, f)| (tag(f).origin, tag(f).role))
            .collect()
    };
    let tool = names(p);
    assert!(names(at(id, 0)).iter().all(|n| !tool.contains(n)));
}

/// Ein späterer Schritt am Ziel überlebt eine Änderung des Werkzeugs.
#[test]
fn later_steps_follow_the_target() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let p = block(&mut d, "Werkzeug", POST.0, POST.1);
    let id = d
        .add_feature("Kombinieren", spec(q, &[p], BoolOp::Difference, false))
        .unwrap();
    let body = at(id, 0);
    let s = d.body(body).unwrap();
    let (top, _) = s
        .faces
        .iter()
        .find(|(f, _)| face_name(s, *f) == "Deckel")
        .unwrap();
    let picks = vec![FacePick {
        body,
        faces: vec![FaceRef::from_face(s, top, &Tolerance::default()).unwrap()],
    }];
    let raise = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks,
        distance: 5.0,
    });
    let raised = d.add_feature("Fläche versetzen", raise).unwrap();
    assert_close("erst", &volumes(&d, raised), &[25.0 * (1200.0 - 25.0)]);
    let deeper = FeatureKind::Box {
        size: DVec3::new(15.0, 15.0, 30.0),
        origin: DVec3::new(-5.0, -5.0, 0.0),
    };
    d.update(p.feature, |k| *k = deeper).unwrap();
    assert_close("danach", &volumes(&d, raised), &[25.0 * (1200.0 - 100.0)]);
}

/// Das alte Feature „Boolesche Operation“ ergibt weiter genau einen Körper.
#[test]
fn old_boolean_unchanged() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let wall = block(&mut d, "Wand", (10.0, 40.0, 40.0), (10.0, -5.0, -10.0));
    let kind = FeatureKind::Boolean {
        target: q,
        tool: wall,
        op: BoolOp::Difference,
    };
    let id = d.add_feature("Abziehen", kind).unwrap();
    assert_close("alt", &volumes(&d, id), &[18000.0]);
}

fn drum(d: &mut Document, name: &str, radius: f64, at: Triple) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius,
        height: 40.0,
        origin: DVec3::new(at.0, at.1, at.2),
    };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

/// Ein Werkzeug, das im Ziel steckt und seine Wand von innen berührt, wird nie stillschweigend
/// übergangen: Entweder stimmt das Ergebnis, oder der Schritt meldet einen Fehler.
#[test]
fn a_tool_touching_from_inside_is_never_skipped() {
    use std::f64::consts::PI;
    for (x, y) in [(25.0, 0.0), (-25.0, 0.0), (0.0, 25.0), (15.0, 20.0)] {
        for (op, want) in [
            (BoolOp::Difference, 875.0),
            (BoolOp::Intersection, 25.0),
            (BoolOp::Union, 900.0),
        ] {
            let mut d = Document::new();
            let target = drum(&mut d, "Ziel", 30.0, (0.0, 0.0, 0.0));
            let tool = drum(&mut d, "Werkzeug", 5.0, (x, y, 0.0));
            let id = d
                .add_feature("Kombinieren", spec(target, &[tool], op, false))
                .unwrap();
            let f = d.feature(id).unwrap();
            if matches!(f.status, FeatureStatus::Error(_)) {
                continue;
            }
            let v = volumes(&d, id);
            let near = (v[0] - want * PI * 40.0).abs() < 1e-3;
            assert!(near && f.warning().is_none(), "{op:?} {x} {y}: {v:?}");
        }
    }
}

/// Von außen berührt: nichts wegzunehmen, die Warnung nennt das Werkzeug.
#[test]
fn a_tool_touching_from_outside_takes_nothing() {
    let mut d = Document::new();
    let target = drum(&mut d, "Ziel", 30.0, (0.0, 0.0, 0.0));
    let tool = drum(&mut d, "Daneben", 5.0, (35.0, 0.0, 0.0));
    let id = d
        .add_feature(
            "Kombinieren",
            spec(target, &[tool], BoolOp::Difference, false),
        )
        .unwrap();
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert!(f.warning().unwrap().contains("Daneben"));
    let v = volumes(&d, id);
    assert!(
        (v[0] - 900.0 * std::f64::consts::PI * 40.0).abs() < 1e-3,
        "{v:?}"
    );
}

/// Ein behaltener Werkzeugkörper wird später geändert: Das Ziel rechnet neu, seine Kennung bleibt.
#[test]
fn a_kept_tool_can_change_later() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let post = block(&mut d, "Pfosten", POST.0, POST.1);
    let id = d
        .add_feature("Kombinieren", spec(q, &[post], BoolOp::Difference, true))
        .unwrap();
    assert_close("vorher", &volumes(&d, id), &[23500.0]);
    let key = d.body_key(post);
    d.update(post.feature, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.x = 15.0;
        }
    })
    .unwrap();
    assert_close("nachher", &volumes(&d, id), &[23000.0]);
    assert_eq!(d.body_key(post), key);
    assert!(d.visible_bodies().iter().any(|b| b.body == post));
}

/// Dasselbe mit einer Kugel, die den Mantel oder den Deckel von innen berührt.
#[test]
fn a_ball_touching_from_inside_is_never_skipped() {
    use std::f64::consts::PI;
    let (body, ball) = (900.0 * PI * 40.0, 500.0 / 3.0 * PI);
    for at in [
        (25.0, 0.0, 20.0),
        (15.0, 20.0, 12.0),
        (0.0, 0.0, 35.0),
        (25.0, 0.0, 5.0),
    ] {
        for (op, want) in [
            (BoolOp::Difference, body - ball),
            (BoolOp::Intersection, ball),
            (BoolOp::Union, body),
        ] {
            let mut d = Document::new();
            let target = drum(&mut d, "Ziel", 30.0, (0.0, 0.0, 0.0));
            let kind = FeatureKind::Sphere {
                radius: 5.0,
                origin: DVec3::new(at.0, at.1, at.2),
            };
            let feature = d.add_feature("Kugel", kind).unwrap();
            let tool = BodyRef { feature, index: 0 };
            let id = d
                .add_feature("Kombinieren", spec(target, &[tool], op, false))
                .unwrap();
            let f = d.feature(id).unwrap();
            if matches!(f.status, FeatureStatus::Error(_)) {
                continue;
            }
            let v = volumes(&d, id);
            let near = (v[0] - want).abs() < 1e-2;
            assert!(
                near && f.warning().is_none(),
                "{op:?} {at:?}: {v:?}, {want}"
            );
        }
    }
}

/// Ein alter Schritt „Vereinigen/Abziehen“ wird beim Bearbeiten zu „Kombinieren“; andere Wechsel
/// der Art bleiben verboten.
#[test]
fn an_old_boolean_may_become_combine() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let a = block(&mut d, "A", POST.0, POST.1);
    let b = block(&mut d, "B", POST_2.0, POST_2.1);
    let old = FeatureKind::Boolean {
        target: q,
        tool: a,
        op: BoolOp::Difference,
    };
    let id = d.add_feature("Alt", old.clone()).unwrap();
    let key = d.body_key(at(id, 0));
    d.update(id, |k| *k = spec(q, &[a, b], BoolOp::Difference, false))
        .unwrap();
    assert_close("zwei Werkzeuge", &volumes(&d, id), &[23000.0]);
    assert_eq!(d.body_key(at(id, 0)), key);
    assert!(d.update(id, |k| *k = old).is_err());
}
