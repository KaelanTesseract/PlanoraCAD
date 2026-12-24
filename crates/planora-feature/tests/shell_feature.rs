//! Schritt „Schale“ (TP 13 Etappe 1): Ergebnis, verbrauchte Körper, Namen, Prüfungen.
//! Sollwerte: Entwurf TP 13 §9.

use planora_feature::*;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{Solid, validate};
use planora_math::{DVec3, Tolerance};

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn block(d: &mut Document, name: &str, size: DVec3, x: f64) -> BodyRef {
    let origin = DVec3::new(x, 0.0, 0.0);
    let feature = d
        .add_feature(name, FeatureKind::Box { size, origin })
        .unwrap();
    BodyRef { feature, index: 0 }
}

/// Quader 40×30×20.
fn quader(d: &mut Document) -> BodyRef {
    block(d, "Quader 1", DVec3::new(40.0, 30.0, 20.0), 0.0)
}

fn face(d: &Document, body: BodyRef, role: &str) -> FaceRef {
    let s = d.body(body).unwrap();
    let (id, _) = s
        .faces
        .iter()
        .find(|(id, _)| face_name(s, *id) == role)
        .unwrap_or_else(|| panic!("keine Fläche {role}"));
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn target(d: &Document, body: BodyRef, roles: &[&str]) -> ShellTarget {
    ShellTarget {
        body,
        faces: roles.iter().map(|r| face(d, body, r)).collect(),
    }
}

fn spec(targets: Vec<ShellTarget>, t: f64) -> ShellSpec {
    ShellSpec {
        targets,
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: t,
        outside: 0.0,
    }
}

fn add(d: &mut Document, s: ShellSpec) -> FeatureId {
    d.add_feature("Schale 1", FeatureKind::Shell(s)).unwrap()
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

/// Volumen der Ergebniskörper des Schritts.
fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    assert_eq!(status(d, id), FeatureStatus::Ok);
    let bodies = (0..).map_while(|index| d.body(BodyRef { feature: id, index }));
    bodies
        .map(|b| {
            validate(b).unwrap();
            volume(b)
        })
        .collect()
}

fn assert_close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?}, erwartet {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 1e-6 * w, "{got:?}, erwartet {want:?}");
    }
}

#[test]
fn one_body() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let s = spec(vec![target(&d, b, &["Deckel"])], 2.0);
    let f = add(&mut d, s);
    assert_close(&volumes(&d, f), &[7152.0]);
    assert_eq!(d.feature(f).unwrap().kind.label(), "Schale");
    assert_eq!(d.feature(f).unwrap().kind.dependencies(), vec![b.feature]);
    // Der Quader ist ersetzt, neue Flächen tragen die Herkunft des Schritts.
    let visible = d.visible_bodies();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].body.feature, f);
    let inner = face(&d, visible[0].body, "innen/1/Boden");
    assert_eq!(inner.origin, f.0);
}

/// S11b: ein Würfel als ganzer Körper, einer mit offener Oberseite.
#[test]
fn two_bodies_mixed() {
    let mut d = Document::new();
    let a = block(&mut d, "A", DVec3::splat(20.0), 0.0);
    let b = block(&mut d, "B", DVec3::splat(20.0), 50.0);
    let s = spec(vec![target(&d, a, &[]), target(&d, b, &["Deckel"])], 2.0);
    let f = add(&mut d, s);
    assert_close(&volumes(&d, f), &[3904.0, 3392.0]);
    let name = |index| d.body_display_name(BodyRef { feature: f, index }).unwrap();
    assert_eq!((name(0).as_str(), name(1).as_str()), ("A", "B"));
}

/// S6: Seite samt runden Kanten weg; vorn und hinten bleibt je eine Wand.
fn split(d: &mut Document) -> (BodyRef, FeatureId) {
    let b = quader(d);
    let s = d.body(b).unwrap();
    let upright = s.edges.iter().map(|(id, _)| id).filter(|&id| {
        edge_uses(s, id)
            .iter()
            .all(|u| face_name(s, u.face).starts_with("Wand"))
    });
    let edges = upright
        .map(|e| EdgeRef::from_edge(s, e, &Tolerance::default()).unwrap())
        .collect();
    let rounded = d
        .add_feature(
            "Rundung 1",
            FeatureKind::Verrunden {
                body: b,
                edges,
                art: BlendArt::Rundung { radius: 5.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    let r = BodyRef {
        feature: rounded,
        index: 0,
    };
    let s = spec(vec![target(d, r, &["Wand 2"])], 2.0);
    (b, add(d, s))
}

#[test]
fn splits_into_two() {
    let mut d = Document::new();
    let (b, f) = split(&mut d);
    assert_close(&volumes(&d, f), &[2357.0796, 2357.0796]);
    // Gleich groß: Das Stück mit dem kleineren Schwerpunkt behält Platz und Namen (Boden, z = 0).
    let at = |index| BodyRef { feature: f, index };
    let low = |i| {
        let s = d.body(at(i)).unwrap();
        s.vertices
            .iter()
            .map(|(_, v)| v.point.z)
            .fold(f64::MAX, f64::min)
    };
    assert!(low(0) < low(1), "{} {}", low(0), low(1));
    assert_eq!(d.body_display_name(at(0)).as_deref(), Some("Quader 1"));
    assert_ne!(d.body_display_name(at(1)).as_deref(), Some("Quader 1"));
    assert_eq!(d.body_key(at(0)), d.body_key(b));
    assert_ne!(d.body_key(at(1)), d.body_key(b));
    assert_eq!(d.body_creator(at(0)), b.feature);
    assert_eq!(d.body_creator(at(1)), f);
}

#[test]
fn consumes_like_fillet() {
    let mut d = Document::new();
    let a = block(&mut d, "A", DVec3::splat(20.0), 0.0);
    let b = block(&mut d, "B", DVec3::splat(20.0), 50.0);
    let s = spec(vec![target(&d, a, &[]), target(&d, b, &[])], 2.0);
    let kind = FeatureKind::Shell(s.clone());
    assert_eq!(kind.consumed_bodies(), vec![a, b]);
    let f = add(&mut d, s);
    assert_eq!(d.consumed_by(f), vec![a, b]);
    // Scheitert der Schritt, bleiben seine Eingangskörper seine Eingangskörper.
    d.update(f, |k| {
        if let FeatureKind::Shell(s) = k {
            s.inside = 15.0;
        }
    })
    .unwrap();
    assert!(matches!(status(&d, f), FeatureStatus::Error(_)));
    assert_eq!(d.consumed_by(f), vec![a, b]);
}

#[test]
fn body_name_survives() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let s = spec(vec![target(&d, b, &["Deckel"])], 2.0);
    let f = add(&mut d, s);
    let r = BodyRef {
        feature: f,
        index: 0,
    };
    assert_eq!(d.body_display_name(r).as_deref(), Some("Quader 1"));
    assert_eq!(d.naming_origin(r), b);
    assert_eq!(d.body_key(r), d.body_key(b));
    assert_eq!(d.body_creator(r), b.feature);
}

#[test]
fn rejects_zero_negative_empty() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let open = target(&d, b, &["Deckel"]);
    let mut texts = Vec::new();
    let bad = [
        spec(vec![open.clone()], 0.0),
        spec(vec![open.clone()], -1.0),
        spec(vec![open.clone()], f64::NAN),
        spec(vec![], 2.0),
        spec(vec![open.clone(), open.clone()], 2.0),
        ShellSpec {
            direction: ShellDirection::Both,
            ..spec(vec![open.clone()], 2.0)
        },
    ];
    for s in bad {
        let f = add(&mut d, s);
        match status(&d, f) {
            FeatureStatus::Error(e) => texts.push(e.to_string()),
            other => panic!("{other:?}"),
        }
        assert!(
            d.body(BodyRef {
                feature: f,
                index: 0
            })
            .is_none()
        );
        d.delete(f).unwrap();
    }
    assert!(texts.iter().all(|t| !t.is_empty()), "{texts:?}");
    // Null und kleiner als null, kein Körper und doppelter Körper sind drei verschiedene Fehler.
    assert_eq!(texts[0], texts[1]);
    assert_eq!(texts[0], texts[5]);
    assert_ne!(texts[0], texts[3]);
    assert_ne!(texts[3], texts[4]);
}

#[test]
fn unused_thickness_may_be_zero() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let open = target(&d, b, &["Deckel"]);
    let mut s = spec(vec![open], 2.0);
    let f = add(&mut d, s.clone());
    assert_close(&volumes(&d, f), &[7152.0]);
    d.delete(f).unwrap();
    s.direction = ShellDirection::Outside;
    (s.inside, s.outside) = (0.0, 2.0);
    let f = add(&mut d, s);
    assert_close(&volumes(&d, f), &[8912.0]);
}
