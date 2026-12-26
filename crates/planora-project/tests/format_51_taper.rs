//! Dateiformat 51 (TP 13 Etappe 4): Verjüngung. Alle anderen Dokumente bleiben bytegleich im alten
//! Format.

use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::face_ops::MovingSide;
use planora_math::{DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_51, required_format,
};
use planora_sketch::Sketch;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// Ein Würfel mit jeder Art von Verjüngung und jedem Trennwerkzeug. Ob ein Schritt gelingt, ist
/// hier gleich: Der Zustand muss nach dem Laden derselbe sein.
fn with_steps() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::ZERO,
    };
    let cube = d.add_feature("Würfel", kind).unwrap();
    let body = BodyRef {
        feature: cube,
        index: 0,
    };
    let tol = Tolerance::default();
    let plane = StandardPlane::XZ;
    let mut sketch = Sketch::new(plane.frame(), "Skizze", tol);
    let (a, b) = (DVec3::new(0.0, 0.0, 8.0), DVec3::new(20.0, 0.0, 8.0));
    let [a, b] = [a, b].map(|p| {
        let p = plane.frame().to_local(p);
        sketch.add_point(p.x, p.y).unwrap()
    });
    let curve = sketch.add_line(a, b).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(plane),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze 1", kind).unwrap();
    let s = d.body(body).unwrap();
    let face = |n: DVec3| {
        let out =
            |f: &planora_kernel::Face| f.surface.frame().z * if f.same_sense { 1.0 } else { -1.0 };
        let (id, _) = s.faces.iter().find(|(_, f)| out(f).dot(n) > 0.9).unwrap();
        FaceRef::from_face(s, id, &tol).unwrap()
    };
    let edge = |z: f64| {
        let on = |v| {
            let p: DVec3 = s.vertices[v].point;
            (p.x - 20.0).abs() < 1e-9 && (p.z - z).abs() < 1e-9
        };
        let mut edges = s.edges.iter();
        let (id, _) = edges.find(|(_, e)| on(e.start) && on(e.end)).unwrap();
        EdgeRef::from_edge(s, id, &tol).unwrap()
    };
    let line = || {
        PartingTool::Tool(SplitTool::Curve {
            sketch,
            curve,
            chain: true,
        })
    };
    let picks = vec![FacePick {
        body,
        faces: vec![face(DVec3::X)],
    }];
    let base = PlaneBase::Standard(StandardPlane::XY);
    let tools = vec![
        line(),
        PartingTool::Tool(SplitTool::Plane(base.clone())),
        PartingTool::Tool(SplitTool::Face(face(DVec3::Z))),
        PartingTool::Edge(edge(0.0)),
    ];
    let kinds = [
        TaperType::Plane {
            absolute: false,
            sides: TaperExtent::One,
        },
        TaperType::Plane {
            absolute: true,
            sides: TaperExtent::Symmetric,
        },
        TaperType::Fixed {
            tools: vec![line()],
            sides: TaperExtent::Two,
        },
        TaperType::Fixed {
            tools,
            sides: TaperExtent::One,
        },
        TaperType::Moving {
            tools: vec![line()],
            side: MovingSide::Above,
            fixed: vec![],
        },
        TaperType::Moving {
            tools: vec![line()],
            side: MovingSide::Below,
            fixed: vec![],
        },
        TaperType::Moving {
            tools: vec![line()],
            side: MovingSide::Both,
            fixed: vec![edge(0.0)],
        },
    ];
    let top = PlaneBase::Face(face(DVec3::Z));
    let specs: Vec<_> = kinds
        .into_iter()
        .enumerate()
        .map(|(n, kind)| TaperSpec {
            picks: picks.clone(),
            tangent_chain: n % 2 == 1,
            pull: if n % 2 == 0 {
                base.clone()
            } else {
                top.clone()
            },
            flip: n % 3 == 1,
            kind,
            angle: 5.0,
            angle2: -2.5,
        })
        .collect();
    // Alle am Würfel; nur der erste Schritt liest ihn sichtbar, die übrigen dürfen scheitern.
    let ids: Vec<_> = specs
        .into_iter()
        .map(|s| d.add_feature("Verjüngung", FeatureKind::Taper(s)).unwrap())
        .collect();
    assert_eq!(d.feature(ids[0]).unwrap().status, FeatureStatus::Ok);
    (d, ids)
}

#[test]
fn round_trip_keeps_every_type() {
    let (d, ids) = with_steps();
    let snap = d.snapshot();
    assert!(needs_format_51(&snap));
    assert_eq!(required_format(&snap), 51);
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 51);
    let back = decode_version(&text, "x").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.01).unwrap();
    for id in ids {
        let (a, b) = (loaded.feature(id).unwrap(), d.feature(id).unwrap());
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.status, b.status);
    }
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 52);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_51(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 51, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn deleting_the_steps_restores_the_old_format() {
    let (mut d, ids) = with_steps();
    for id in ids.into_iter().rev() {
        assert_eq!(required_format(&d.snapshot()), 51);
        d.delete(id).unwrap();
    }
    assert!(required_format(&d.snapshot()) < 51);
}

/// Eine ältere Nummer mit diesem Schritt ist eine kaputte Datei, eine höhere zu neu.
#[test]
fn other_numbers_are_refused() {
    let (d, _) = with_steps();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 53.into();
    let got = decode_version(&v.to_string(), "x");
    assert!(matches!(got, Err(ProjectError::TooNew { found: 53, .. })));
    for format in [49, 50] {
        v["format"] = format.into();
        assert!(corrupt(&v).contains("51"), "Format {format}");
    }
}

fn corrupt(v: &serde_json::Value) -> String {
    match decode_version(&v.to_string(), "x") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("geladen"),
    }
}

/// Ein Winkel über 89° (aus einer Formel) ist ein Fehler des Schritts; speichern und öffnen geht.
#[test]
fn too_steep_angles_are_saved_and_loaded() {
    let (mut d, ids) = with_steps();
    d.update(ids[0], |k| {
        if let FeatureKind::Taper(s) = k {
            (s.angle, s.angle2) = (100.0, -95.0);
        }
    })
    .unwrap();
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "x").unwrap();
    let e = Document::from_snapshot(back, 0.01).unwrap();
    let step = e.feature(ids[0]).unwrap();
    assert!(matches!(&step.kind, FeatureKind::Taper(s) if (s.angle, s.angle2) == (100.0, -95.0)));
    assert!(matches!(step.status, FeatureStatus::Error(_)));
}

#[test]
fn bad_values_are_a_clear_error() {
    let (d, _) = with_steps();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let bad = |field: &str, new: serde_json::Value| {
        let mut v = good.clone();
        let steps = v["features"].as_array_mut().unwrap();
        let step = steps
            .iter_mut()
            .find(|f| f.to_string().contains("verjuengungstyp"));
        let step = step.unwrap();
        let old = step.to_string();
        let kind = step.as_object_mut().unwrap();
        let hit = kind.values_mut().find(|v| v.get("winkel2").is_some());
        let kind = match hit {
            Some(k) => k,
            None => step,
        };
        *kind.pointer_mut(field).unwrap() = new;
        assert_ne!(step.to_string(), old);
        corrupt(&v)
    };
    assert!(bad("/verjuengungstyp/seiten", "drei".into()).contains("drei"));
}
