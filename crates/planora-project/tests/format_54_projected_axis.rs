//! Format 54 (Restpunkte M-B1): eine mit „Projizieren“ in die Skizze geholte Achse. Nur eine
//! Skizze damit wird als Format 54 geschrieben; alles andere bleibt Byte für Byte bei seiner Nummer.

use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::*;
use planora_feature::planes::{PointRef, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::Tolerance;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_54, required_format,
};
use planora_sketch::Sketch;
use planora_sketch::helpers::ProjectStyle;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

/// Dokument mit der Ursprungsachse `axis`, in eine Skizze auf XY projiziert.
fn projected(axis: IncludeRef) -> (Document, FeatureId) {
    let mut d = Document::new();
    let frame = StandardPlane::XY.frame();
    let mut sketch = Sketch::new(frame, "Skizze1", Tolerance::default());
    let (c, t0, t1) = axis_piece(&d, 0, &frame, &axis).unwrap();
    let style = ProjectStyle {
        construction: false,
    };
    let line = sketch.add_projected_curve(&c, t0, t1, style).unwrap();
    let copies = vec![EdgeCopy::new(line, CopySource::Projected(axis))];
    let id = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies,
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    (d, id)
}

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn the_highest_number_is_54() {
    assert_eq!(FORMAT_VERSION, 54);
}

#[test]
fn old_files_stay_the_same() {
    for (name, text, exact) in old_files() {
        let snap = decode_version(&text, &name).unwrap();
        assert!(!needs_format_54(&snap), "{name}");
        let again = encode_version(&snap).unwrap();
        assert!(value(&again)["format"].as_u64().unwrap() <= 53, "{name}");
        if exact {
            assert_eq!(again, text, "{name}");
        }
    }
}

/// O-A7: ein in die Skizzenebene projizierter Punkt.
#[test]
fn a_projected_point_needs_it_and_comes_back() {
    let mut d = Document::new();
    let mut sketch = Sketch::new(StandardPlane::XY.frame(), "S", Tolerance::default());
    let p = sketch.add_point(0.0, 0.0).unwrap();
    let copies = vec![EdgeCopy {
        target: planora_feature::CopyTarget::Point(p),
        source: CopySource::Projected(IncludeRef::Origin),
        piece: 0,
        of: 1,
    }];
    d.add_feature(
        "S",
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies,
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 54);
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let FeatureKind::Sketch(sf) = &back.features[0].kind else {
        panic!("keine Skizze")
    };
    assert_eq!(
        sf.copies[0].source,
        CopySource::Projected(IncludeRef::Origin)
    );
    // Eine Achse unter dem Schlüssel des Punkts ist beschädigt.
    let wrong = text.replace("projizierter_punkt", "projizierte_achse");
    assert_ne!(wrong, text);
    assert!(decode_version(&wrong, "x.json").is_err());
}

#[test]
fn a_projected_axis_needs_it_and_comes_back() {
    let (d, id) = projected(IncludeRef::Axis(StdAxis::X));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 54);
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 54);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let FeatureKind::Sketch(sf) = &back.features[0].kind else {
        panic!("keine Skizze")
    };
    let want = CopySource::Projected(IncludeRef::Axis(StdAxis::X));
    assert_eq!(sf.copies[0].source, want);
    // Ohne die Verknüpfung bleibt eine gewöhnliche Skizze mit ihrer alten Nummer.
    let mut d = d;
    d.update(id, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.copies.clear();
        }
    })
    .unwrap();
    assert!(required_format(&d.snapshot()) < 54);
}

/// Setzt den Eintrag `projizierte_achse`, wo immer er in der Datei steht; `true`, wenn es ihn gab.
fn set_axis(v: &mut serde_json::Value, to: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => match m.get_mut("projizierte_achse") {
            Some(old) => {
                *old = to.clone();
                true
            }
            None => m.values_mut().any(|x| set_axis(x, to)),
        },
        serde_json::Value::Array(a) => a.iter_mut().any(|x| set_axis(x, to)),
        _ => false,
    }
}

#[test]
fn in_an_older_file_or_with_another_source_it_is_refused() {
    let (d, _) = projected(IncludeRef::Axis(StdAxis::X));
    let text = encode_version(&d.snapshot()).unwrap();
    let old = text.replacen("\"format\": 54", "\"format\": 53", 1);
    let want = tr!(
        "proj-since-format",
        what = tr!("proj-l-projected-axis"),
        format = "54"
    );
    match decode_version(&old, "x.json") {
        Err(e @ ProjectError::Corrupt { .. }) => {
            assert!(e.to_string().contains(&want), "{e}");
        }
        other => panic!("{other:?}"),
    }
    // Als projizierte Achse gilt nur eine Achse, nicht etwa der Ursprung.
    let mut v = value(&text);
    let origin = serde_json::json!({ "typ": "ursprung" });
    assert!(set_axis(&mut v, &origin), "Ort der Kopie");
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(
        e.to_string().contains(&tr!("proj-copy-source-count")),
        "{e}"
    );
}

/// Ein Drehprofil um die projizierte Achse (M-B5) braucht Format 54; ohne den Schalter bleibt die
/// alte Nummer.
#[test]
fn a_spun_profile_about_the_projected_axis_needs_it_and_comes_back() {
    let text_of = |project: bool| {
        let (d, _) = projected(IncludeRef::Axis(StdAxis::X));
        let mut snap = d.snapshot();
        let FeatureKind::Sketch(sf) = &mut snap.features[0].kind else {
            panic!("keine Skizze")
        };
        sf.copies[0].source = CopySource::SpunProfile(SpunSpec {
            selection: SpunSelection::Bodies(vec![]),
            axis: SpunAxis::Ref(planora_feature::planes::AxisRef::Standard(StdAxis::Z)),
            tolerance: 0.01,
            flip: false,
            project,
        });
        assert_eq!(required_format(&snap) == 54, project);
        encode_version(&snap).unwrap()
    };
    assert!(!text_of(false).contains("achse_projiziert"));
    let text = text_of(true);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let mut v = value(&text);
    v["format"] = 53.into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
}

/// Eine exakt auf eine Fläche projizierte Achse (M-B7) braucht Format 54; ohne den Schalter bleibt
/// die alte Nummer.
#[test]
fn an_exact_axis_on_a_surface_needs_it_and_comes_back() {
    let text_of = |exact: bool| {
        let (d, _) = projected(IncludeRef::Axis(StdAxis::X));
        let mut snap = d.snapshot();
        let FeatureKind::Sketch(sf) = &mut snap.features[0].kind else {
            panic!("keine Skizze")
        };
        sf.copies[0].source = CopySource::OnSurface(SurfaceProjection {
            sources: vec![CurveSource::OriginAxis(StdAxis::X)],
            faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
            kind: ProjectType::ClosestPoint,
            exact,
        });
        assert_eq!(required_format(&snap) == 54, exact);
        encode_version(&snap).unwrap()
    };
    assert!(!text_of(false).contains("achsen_exakt"));
    let text = text_of(true);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let mut v = value(&text);
    v["format"] = 53.into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
}

/// Eine Anordnung auf einem geschlossenen Pfad (M-D6) braucht Format 54, auf einem offenen nicht.
#[test]
fn a_pattern_on_a_closed_path_needs_it_and_comes_back() {
    let text_of = |closed: bool| {
        let mut d = Document::new();
        let mut sk = Sketch::new(StandardPlane::XY.frame(), "Pfad", Tolerance::default());
        let c = sk.add_point(0.0, 0.0).unwrap();
        let curve = sk.add_circle(c, 20.0).unwrap();
        let sketch = d
            .add_feature(
                "Pfad",
                FeatureKind::Sketch(SketchFeature {
                    sketch: sk,
                    plane: SketchPlane::Standard(StandardPlane::XY),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                }),
            )
            .unwrap();
        let row = PathRow {
            edges: vec![AxisEdgeRef::Sketch { sketch, curve }],
            flip: false,
            closed,
            count: 3.0,
            spread: Spread::Spacing,
            value: 20.0,
            start: 0.0,
            way: Way::One,
            along: true,
        };
        let step = PatternStep {
            objects: PlacedObjects::Construction(ConstructionRef::Point(PointRef::Origin)),
            layout: PatternLayout::Path(row),
            suppressed: vec![],
            names: Default::default(),
        };
        d.add_feature("A", FeatureKind::Pattern(Box::new(step)))
            .unwrap();
        let snap = d.snapshot();
        assert_eq!(required_format(&snap) == 54, closed);
        encode_version(&snap).unwrap()
    };
    assert!(!text_of(false).contains("geschlossen"));
    let text = text_of(true);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let mut v = value(&text);
    v["format"] = 53.into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
}

/// Verbinden ohne Nähte (M-E4): neue Schritte brauchen 54, gespeicherte behalten Nummer und Text.
#[test]
fn joining_without_seams_needs_it() {
    use planora_feature::{BodyOp, ExtrudeOptions};
    let mut sk = Sketch::new(planora_math::Frame::WORLD, "Kreis", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_circle(c, 5.0).unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let sketch = SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    };
    let sketch = d.add_feature("Kreis", FeatureKind::Sketch(sketch)).unwrap();
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: planora_feature::ProfileSel::Refs(refs),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Join,
            merge_faces: true,
            ..Default::default()
        })),
    };
    let id = d.add_feature("Extrusion", kind).unwrap();
    let old = encode_version(&d.snapshot()).unwrap();
    assert!(value(&old)["format"].as_u64().unwrap() < 54);
    assert!(!old.contains("naehte_entfernen"));
    d.update(id, |k| {
        if let FeatureKind::Extrude { options, .. } = k {
            options.as_mut().unwrap().merge_whole = true;
        }
    })
    .unwrap();
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(value(&text)["format"], 54);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

/// Handtest dev.10, Teil 3: Punkt und Achsen des Ursprungs haben ein Auge. Nur eingeblendet stehen
/// sie in der Datei und brauchen Format 54.
#[test]
fn a_visible_origin_axis_needs_it_and_comes_back() {
    let mut d = Document::new();
    let plain = encode_version(&d.snapshot()).unwrap();
    assert!(!needs_format_54(&d.snapshot()));
    assert!(!plain.contains("ursprung"), "ohne Auge fehlt das Feld");
    let mut v = d.visibility().clone();
    v.origin_parts = [true, false, true, false];
    d.set_visibility(v.clone());
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 54);
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "v").unwrap();
    assert_eq!(back.visibility, v);
    assert_eq!(encode_version(&back).unwrap(), text);
    // In einer älteren Datei hat das Feld nichts zu suchen.
    let mut old = value(&text);
    old["format"] = 53.into();
    assert!(decode_version(&old.to_string(), "v").is_err());
    v.origin_parts = [false; 4];
    d.set_visibility(v);
    assert_eq!(
        encode_version(&d.snapshot()).unwrap(),
        plain,
        "wieder wie zuvor"
    );
}
