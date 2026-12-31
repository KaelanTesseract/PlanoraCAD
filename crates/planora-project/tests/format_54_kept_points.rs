//! Format 54 (T-A4): Bohrungen behalten die letzte Lage eines gelöschten Skizzenpunkts. Nur ein
//! Dokument mit so einem Punkt braucht die neue Nummer.

use planora_feature::{
    Document, FeatureId, FeatureKind, HoleExtent, HoleFeature, HolePlacement, HoleShape, HoleTap,
    KeptPoint, Participants, SketchFeature, SketchPlane, StandardPlane,
};
use planora_math::{DVec3, Tolerance};
use planora_project::{decode_version, encode_version, required_format};
use planora_sketch::Sketch;

fn drilled() -> (Document, FeatureId) {
    let mut d = Document::new();
    let size = DVec3::new(40.0, 40.0, 10.0);
    let origin = DVec3::new(-20.0, -20.0, -10.0);
    d.add_feature("Quader", FeatureKind::Box { size, origin })
        .unwrap();
    let mut sketch = Sketch::new(StandardPlane::XY.frame(), "S", Tolerance::default());
    let points = [sketch.add_point(-5.0, 3.0), sketch.add_point(5.0, 0.0)].map(Result::unwrap);
    let kind = FeatureKind::Sketch(SketchFeature {
        plane: SketchPlane::Standard(StandardPlane::XY),
        sketch,
        copies: Vec::new(),
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let s = d.add_feature("Skizze", kind).unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::FromSketch(points.map(|p| (s, p)).to_vec()),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 4.0,
        tip_angle: None,
        extent: HoleExtent::Distance(5.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    d.add_feature("Bohrung", FeatureKind::Hole(Box::new(hole)))
        .unwrap();
    d.update(s, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.sketch.remove_point(points[0]).unwrap();
        }
    })
    .unwrap();
    (d, s)
}

fn kept(d: &Document) -> Vec<KeptPoint> {
    let holes = d.features().iter().filter_map(|f| match &f.kind {
        FeatureKind::Hole(h) => Some(h.kept.clone()),
        _ => None,
    });
    holes.flatten().collect()
}

#[test]
fn a_kept_point_survives_and_needs_format_54() {
    let (d, _) = drilled();
    let [k] = kept(&d)[..] else {
        panic!("{:?}", kept(&d))
    };
    assert!(k.at.distance(DVec3::new(-5.0, 3.0, 0.0)) < 1e-9);
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 54);
    let written = encode_version(&snap).unwrap();
    let back = decode_version(&written, "neu").unwrap();
    let read = back.features.iter().find_map(|f| match &f.kind {
        FeatureKind::Hole(h) => Some(h.kept.clone()),
        _ => None,
    });
    assert_eq!(read, Some(vec![k]));
    assert_eq!(encode_version(&back).unwrap(), written);

    // Eine niedrigere Nummer mit so einem Punkt ist beschädigt.
    let mut file: serde_json::Value = serde_json::from_str(&written).unwrap();
    file["format"] = 53.into();
    assert!(decode_version(&file.to_string(), "alt").is_err());
}

#[test]
fn a_hole_with_all_points_writes_nothing_new() {
    let (mut d, _) = drilled();
    let id = d.features().last().unwrap().id;
    d.update(id, |k| {
        if let FeatureKind::Hole(h) = k {
            h.kept.clear();
        }
    })
    .unwrap();
    assert!(required_format(&d.snapshot()) < 54);
    assert!(
        !encode_version(&d.snapshot())
            .unwrap()
            .contains("verlorene_punkte")
    );
}
