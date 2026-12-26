//! Dateiformat 48 (TP 13 Etappe 3): Kombinieren, Körper teilen, Fläche teilen, Silhouette geteilt.
//! Alle anderen Dokumente bleiben bytegleich im alten Format.

use planora_feature::planes::{PlaneBase, StdAxis};
use planora_feature::*;
use planora_kernel::BoolOp;
use planora_kernel::blend::topo::face_name;
use planora_kernel::face_ops::SilhouetteKind;
use planora_math::{DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_48, required_format,
};
use planora_sketch::Sketch;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn cuboid(d: &mut Document, name: &str, size: f64, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::splat(size),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

/// Je ein Schritt an eigenen Körpern, mit allen Werkzeug- und Teilungsarten.
fn with_steps() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let plane = StandardPlane::XY;
    let mut sketch = Sketch::new(plane.frame(), "Skizze 1", Tolerance::default());
    let a = sketch.add_point(10.0, -5.0).unwrap();
    let b = sketch.add_point(10.0, 25.0).unwrap();
    let curve = sketch.add_line(a, b).unwrap();
    let line = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane: SketchPlane::Standard(plane),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let by_curve = |chain| SplitTool::Curve {
        sketch: line,
        curve,
        chain,
    };
    let q = cuboid(&mut d, "A", 20.0, 0.0);
    let post = cuboid(&mut d, "B", 5.0, -2.0);
    let far = cuboid(&mut d, "C", 20.0, 100.0);
    let s = d.body(q).unwrap();
    let top = |s: &planora_kernel::Solid| {
        let (f, _) = s
            .faces
            .iter()
            .find(|(f, _)| face_name(s, *f) == "Deckel")
            .unwrap();
        FaceRef::from_face(s, f, &Tolerance::default()).unwrap()
    };
    let (deck, far_deck) = (top(s), top(d.body(far).unwrap()));
    let mut ids = Vec::new();
    let mut add = |d: &mut Document, name: &str, kind| {
        let id = d.add_feature(name, kind).unwrap();
        ids.push(id);
        BodyRef {
            feature: id,
            index: 0,
        }
    };
    let faces = |body| {
        vec![FacePick {
            body,
            faces: vec![deck.clone()],
        }]
    };
    let mut body = q;
    for kind in [
        FaceSplitKind::Surface { extend: false },
        FaceSplitKind::Vector(DirectionRef::Axis(StdAxis::Z)),
        FaceSplitKind::Closest,
    ] {
        body = add(
            &mut d,
            "Fläche teilen",
            FeatureKind::SplitFace(SplitFaceSpec {
                faces: faces(body),
                tools: vec![by_curve(false)],
                kind,
            }),
        );
    }
    let spec = CombineSpec {
        target: body,
        tools: vec![post],
        op: BoolOp::Difference,
        keep_tools: true,
    };
    body = add(&mut d, "Kombinieren", FeatureKind::Combine(spec));
    let spec = SplitBodySpec {
        bodies: vec![body, far],
        tools: vec![
            SplitTool::Plane(PlaneBase::Standard(StandardPlane::YZ)),
            SplitTool::Face(far_deck),
            SplitTool::Body(post),
            by_curve(true),
        ],
        extend: true,
    };
    body = add(&mut d, "Körper teilen", FeatureKind::SplitBody(spec));
    let spec = SilhouetteSpec {
        body,
        view: DirectionRef::Axis(StdAxis::Z),
        kind: SilhouetteKind::Solid,
    };
    add(&mut d, "Silhouette", FeatureKind::SilhouetteSplit(spec));
    (d, ids)
}

#[test]
fn round_trip_keeps_every_field() {
    let (d, ids) = with_steps();
    let snap = d.snapshot();
    assert!(needs_format_48(&snap));
    assert_eq!(required_format(&snap), 48);
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 48);
    let back = decode_version(&text, "x").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.01).unwrap();
    for id in ids {
        assert_eq!(
            loaded.feature(id).unwrap().kind,
            d.feature(id).unwrap().kind
        );
    }
}

#[test]
fn every_operation_is_written() {
    let (mut d, ids) = with_steps();
    for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
        for kind in [
            SilhouetteKind::Faces,
            SilhouetteKind::Shell,
            SilhouetteKind::Solid,
        ] {
            d.update(ids[3], |k| {
                if let FeatureKind::Combine(s) = k {
                    s.op = op;
                }
            })
            .unwrap();
            d.update(ids[5], |k| {
                if let FeatureKind::SilhouetteSplit(s) = k {
                    s.kind = kind;
                }
            })
            .unwrap();
            let snap = d.snapshot();
            let back = decode_version(&encode_version(&snap).unwrap(), "x").unwrap();
            for (a, b) in snap.features.iter().zip(&back.features) {
                // Eine Skizze vergleicht auch innere Werte des Lösers; hier zählen die Schritte.
                if !matches!(a.kind, FeatureKind::Sketch(_)) {
                    assert_eq!(a.kind, b.kind);
                }
            }
        }
    }
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 52);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_48(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 48, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

/// Ohne die neuen Schritte fällt das Dokument auf sein altes Format zurück.
#[test]
fn deleting_the_steps_restores_the_old_format() {
    let (mut d, ids) = with_steps();
    for id in ids.into_iter().rev() {
        assert_eq!(required_format(&d.snapshot()), 48);
        d.delete(id).unwrap();
    }
    assert!(required_format(&d.snapshot()) < 48);
}

fn corrupt(text: &str) -> String {
    match decode_version(text, "x") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("geladen"),
    }
}

#[test]
fn bad_values_are_a_clear_error() {
    let (d, _) = with_steps();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let step = |art: &str| {
        let list = good["features"].as_array().unwrap();
        list.iter().position(|f| f["art"]["typ"] == art).unwrap()
    };
    let with = |art: &str, key: &str, v: serde_json::Value| {
        let mut all = good.clone();
        let field = &mut all["features"][step(art)]["art"][key];
        assert!(!field.is_null(), "{art}/{key}");
        *field = v;
        corrupt(&all.to_string())
    };
    let none = || serde_json::json!([]);
    with("kombinieren", "werkzeuge", none());
    with("kombinieren", "operation", "falten".into());
    with("koerper_teilen", "koerper", none());
    with("koerper_teilen", "werkzeuge", none());
    with("flaeche_teilen", "werkzeuge", none());
    with("flaeche_teilen", "auswahl", none());
    with("silhouette_teilen", "vorgang", "falten".into());
    let one = good["features"][step("kombinieren")]["art"]["werkzeuge"][0].clone();
    let many = vec![one; MAX_SPLIT_PICKS + 1];
    let e = with("kombinieren", "werkzeuge", many.into());
    assert!(e.contains(&MAX_SPLIT_PICKS.to_string()), "{e}");
    let mut old = good.clone();
    old["format"] = 46.into();
    assert!(corrupt(&old.to_string()).contains("48"));
}
