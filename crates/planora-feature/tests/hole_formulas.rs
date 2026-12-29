//! Formeln der Bohrung (TP 11, Task 8): Feldschlüssel je Art, Parameter treiben die Maße,
//! Einheiten, Wertprüfung und Namen.

use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::{english, german, with_lang};
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};

use FieldKey::{
    Abstand1, Abstand2, Durchmesser, GewindeLaenge, GewindeVersatz, SenkDurchmesser, SenkTiefe,
    SenkWinkel, SpitzenWinkel, Tiefe,
};
use ParamUnit::{Angle, Length};

fn formulas(pairs: &[(FieldKey, &str)]) -> Formulas {
    pairs.iter().map(|(k, t)| (*k, t.to_string())).collect()
}

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-5,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Dokument mit dem Quader 60×60×40.
fn quader() -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(60.0, 60.0, 40.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, q)
}

fn oberseite(d: &Document, q: FeatureId) -> FaceRef {
    let solid = d
        .body(BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    FaceRef::from_face(solid, top, &Tolerance::default()).unwrap()
}

fn kante(d: &Document, q: FeatureId) -> EdgeRef {
    let solid = d
        .body(BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (id, _) = solid.edges.iter().next().unwrap();
    EdgeRef::from_edge(solid, id, &Tolerance::default()).unwrap()
}

/// Einfache Bohrung Ø 10, Tiefe 25, flach, frei auf der Oberseite.
fn bohrung(d: &Document, q: FeatureId) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(oberseite(d, q)),
            point: HolePoint::Free(DVec2::ZERO),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: None,
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }
}

fn keys(h: &HoleFeature) -> Vec<FieldKey> {
    field_keys(&FeatureKind::Hole(Box::new(h.clone())))
}

fn gewinde(range: Option<ThreadRange>) -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(
            &ThreadLibrary::default(),
            ThreadStandard::IsoMetric,
            "M10x1.5",
            "6H",
            true,
            true,
        )
        .unwrap(),
        range,
        modeled: false,
    }
}

fn kegel() -> HoleTap {
    HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap()
}

fn bezug(edge: EdgeRef, distance: f64) -> HoleEdge {
    HoleEdge {
        edge,
        distance,
        opposite: false,
    }
}

#[test]
fn field_keys_follow_the_kind_of_hole() {
    let (d, q) = quader();
    let base = bohrung(&d, q);
    assert_eq!(keys(&base), vec![Durchmesser, Tiefe]);

    let mut h = base.clone();
    h.extent = HoleExtent::All;
    assert_eq!(keys(&h), vec![Durchmesser]);
    // Der Winkel der Spitze ist bei „Alle“ grau: keine Formel, die Zahl bleibt.
    h.tip_angle = Some(118.0);
    assert_eq!(keys(&h), vec![Durchmesser]);
    h.tip_angle = None;
    h.extent = HoleExtent::To {
        target: HoleTarget::Base(PlaneBase::Face(oberseite(&d, q))),
    };
    assert_eq!(keys(&h), vec![Durchmesser]);

    let mut h = base.clone();
    h.shape = HoleShape::Counterbore {
        diameter: 16.0,
        depth: 5.0,
    };
    h.tip_angle = Some(118.0);
    assert_eq!(
        keys(&h),
        vec![
            Durchmesser,
            Tiefe,
            SenkDurchmesser,
            SenkTiefe,
            SpitzenWinkel
        ]
    );
    h.shape = HoleShape::Countersink {
        diameter: 16.0,
        angle: 90.0,
    };
    h.tip_angle = None;
    assert_eq!(
        keys(&h),
        vec![Durchmesser, Tiefe, SenkDurchmesser, SenkWinkel]
    );

    let mut h = base.clone();
    h.tap = HoleTap::Clearance {
        standard: ClearanceStandard::Iso,
        fastener: Fastener::HexHead,
        size: "M6".into(),
        fit: Fit::Normal,
    };
    assert_eq!(keys(&h), vec![Durchmesser, Tiefe]);
    h.tap = gewinde(None);
    assert_eq!(keys(&h), vec![Tiefe]);
    h.tap = gewinde(Some(ThreadRange {
        length: 10.0,
        offset: 1.0,
    }));
    assert_eq!(keys(&h), vec![Tiefe, GewindeLaenge, GewindeVersatz]);
    h.tap = kegel();
    assert_eq!(keys(&h), vec![Tiefe]);

    let e = kante(&d, q);
    let mut h = base.clone();
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    edges.push(bezug(e.clone(), 3.0));
    assert_eq!(keys(&h), vec![Durchmesser, Tiefe, Abstand1]);
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    edges.push(bezug(e, 4.0));
    assert_eq!(keys(&h), vec![Durchmesser, Tiefe, Abstand1, Abstand2]);

    h.placement = HolePlacement::FromSketch(vec![]);
    assert_eq!(keys(&h), vec![Durchmesser, Tiefe]);
}

#[test]
fn every_key_reads_and_writes_its_own_value() {
    let (d, q) = quader();
    let e = kante(&d, q);
    let mut h = bohrung(&d, q);
    h.placement = HolePlacement::AtPoint {
        plane: PlaneBase::Face(oberseite(&d, q)),
        point: HolePoint::Free(DVec2::ZERO),
        edges: vec![bezug(e.clone(), 3.0), bezug(e, 4.0)],
    };
    h.shape = HoleShape::Counterbore {
        diameter: 16.0,
        depth: 5.0,
    };
    h.tip_angle = Some(118.0);
    h.extent = HoleExtent::To {
        target: HoleTarget::Base(PlaneBase::Face(oberseite(&d, q))),
    };
    let mut sink = h.clone();
    sink.shape = HoleShape::Countersink {
        diameter: 17.0,
        angle: 90.0,
    };
    sink.extent = HoleExtent::Distance(25.0);
    sink.tap = gewinde(Some(ThreadRange {
        length: 11.0,
        offset: 1.5,
    }));

    for (h, expected) in [
        (
            h,
            vec![
                (Durchmesser, 10.0),
                (Abstand1, 3.0),
                (Abstand2, 4.0),
                (SenkDurchmesser, 16.0),
                (SenkTiefe, 5.0),
                (SpitzenWinkel, 118.0),
            ],
        ),
        (
            sink,
            vec![
                (Tiefe, 25.0),
                (Abstand1, 3.0),
                (Abstand2, 4.0),
                (SenkDurchmesser, 17.0),
                (SenkWinkel, 90.0),
                (SpitzenWinkel, 118.0),
                (GewindeLaenge, 11.0),
                (GewindeVersatz, 1.5),
            ],
        ),
    ] {
        let mut kind = FeatureKind::Hole(Box::new(h));
        assert_eq!(
            field_keys(&kind),
            expected.iter().map(|(k, _)| *k).collect::<Vec<_>>()
        );
        for (i, (k, v)) in expected.iter().enumerate() {
            assert_eq!(field_value(&kind, *k), Some(*v), "{k:?}");
            assert!(set_field_value(&mut kind, *k, 100.0 + i as f64), "{k:?}");
        }
        for (i, (k, _)) in expected.iter().enumerate() {
            assert_eq!(field_value(&kind, *k), Some(100.0 + i as f64), "{k:?}");
        }
    }
}

#[test]
fn units_and_labels() {
    let (d, q) = quader();
    let kind = FeatureKind::Hole(Box::new(bohrung(&d, q)));
    for k in [SenkWinkel, SpitzenWinkel] {
        assert_eq!(field_unit(&kind, k), Angle, "{k:?}");
    }
    for k in [
        Durchmesser,
        SenkDurchmesser,
        SenkTiefe,
        GewindeLaenge,
        GewindeVersatz,
    ] {
        assert_eq!(field_unit(&kind, k), Length, "{k:?}");
    }
    let labels = || {
        [
            Durchmesser,
            SenkDurchmesser,
            SenkTiefe,
            SenkWinkel,
            SpitzenWinkel,
            GewindeLaenge,
            GewindeVersatz,
        ]
        .map(|k| field_label(&kind, k))
    };
    assert_eq!(
        with_lang(&german(), labels),
        [
            "Durchmesser",
            "Senkdurchmesser",
            "Senktiefe",
            "Senkwinkel",
            "Winkel der Spitze",
            "Gewindelänge",
            "Gewindeversatz"
        ]
    );
    assert_eq!(
        with_lang(&english(), labels),
        [
            "Diameter",
            "Counterbore/Countersink Diameter",
            "Counterbore Depth",
            "Countersink Angle",
            "Tip Angle",
            "Thread Length",
            "Thread Offset"
        ]
    );
}

/// Quader mit Bohrung, deren Durchmesser am Parameter `d` = 8 hängt.
fn mit_parameter() -> (Document, ParamId, FeatureId) {
    let (mut d, q) = quader();
    let p = d.add_parameter("d", "8", Length, "").unwrap();
    let mut h = bohrung(&d, q);
    // Die Mitte der Oberseite, damit die Bohrung ganz im Quader liegt.
    let HolePlacement::AtPoint { point, .. } = &mut h.placement else {
        unreachable!()
    };
    let solid = d
        .body(BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let frame = solid
        .faces
        .iter()
        .find_map(|(f, _)| {
            planora_sketch::plane_of_face(solid, f).filter(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let mid = DVec3::new(30.0, 30.0, 40.0) - frame.origin;
    *point = HolePoint::Free(DVec2::new(mid.dot(frame.x), mid.dot(frame.y)));
    let id = d
        .add_feature_with_formulas(
            "Bohrung 1",
            FeatureKind::Hole(Box::new(h)),
            formulas(&[(Durchmesser, "d")]),
        )
        .unwrap();
    (d, p, id)
}

fn assert_bore(d: &Document, id: FeatureId, diameter: f64) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert_eq!(
        field_value(&d.feature(id).unwrap().kind, Durchmesser),
        Some(diameter)
    );
    let body = d
        .body(BodyRef {
            feature: id,
            index: 0,
        })
        .unwrap();
    let expected = 144000.0 - std::f64::consts::PI * (diameter / 2.0).powi(2) * 25.0;
    let v = volume(body);
    assert!((v - expected).abs() < 0.05, "{v} statt {expected}");
}

fn edit(d: &Document, id: ParamId, formula: &str) -> ParamEdit {
    let p = d.parameter(id).unwrap();
    ParamEdit {
        name: p.name.clone(),
        formula: formula.into(),
        unit: p.unit,
        comment: p.comment.clone(),
    }
}

#[test]
fn a_parameter_drives_the_diameter_and_can_be_renamed() {
    let (mut d, p, id) = mit_parameter();
    assert_bore(&d, id, 8.0);
    d.set_parameter(p, edit(&d, p, "6")).unwrap();
    assert_bore(&d, id, 6.0);

    let mut e = edit(&d, p, "6");
    e.name = "Loch".into();
    d.set_parameter(p, e).unwrap();
    assert_eq!(
        d.feature(id).unwrap().formulas(),
        &formulas(&[(Durchmesser, "Loch")])
    );
    assert_eq!(d.parameter_users(p), vec!["Bohrung 1".to_string()]);
    d.check_invariants().unwrap();
}

#[test]
fn a_diameter_of_zero_is_reported_by_name() {
    let (mut d, p, id) = mit_parameter();
    with_lang(&german(), || {
        d.set_parameter(p, edit(&d, p, "0")).unwrap();
        match &d.feature(id).unwrap().status {
            FeatureStatus::Error(e) => {
                let e = e.to_string();
                assert!(e.contains("Durchmesser") && e.contains("größer"), "{e}");
            }
            other => panic!("Fehler erwartet, aber {other:?}"),
        }
    });
    d.set_parameter(p, edit(&d, p, "8")).unwrap();
    assert_bore(&d, id, 8.0);
}

#[test]
fn a_reference_distance_of_zero_is_not_a_value_error() {
    let (mut d, q) = quader();
    let e = kante(&d, q);
    let mut h = bohrung(&d, q);
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    edges.push(bezug(e, 5.0));
    // Ob der Abstand zur Kante passt, entscheidet die Rechnung, nicht die Wertprüfung.
    let kind = FeatureKind::Hole(Box::new(h));
    with_lang(&german(), || {
        let id = d
            .add_feature_with_formulas("Bohrung 1", kind, formulas(&[(Abstand1, "0 mm")]))
            .unwrap();
        let f = d.feature(id).unwrap();
        assert_eq!(field_value(&f.kind, Abstand1), Some(0.0));
        if let FeatureStatus::Error(e) = &f.status {
            assert!(!e.to_string().contains("Abstand 1"), "{e}");
        }
    });
}

#[test]
fn diameter_has_no_formula_at_a_threaded_hole() {
    for tap in [gewinde(None), kegel()] {
        let (mut d, q) = quader();
        let mut h = bohrung(&d, q);
        h.tap = tap;
        assert!(!keys(&h).contains(&Durchmesser));
        assert!(
            d.add_feature_with_formulas(
                "Bohrung 1",
                FeatureKind::Hole(Box::new(h)),
                formulas(&[(Durchmesser, "8")]),
            )
            .is_err()
        );
    }
}

/// Wechselt die Art der Bohrung, hat ein Feld, das es nicht mehr gibt, keine Formel mehr. Die
/// alte Formeltabelle mitzugeben ist ein Fehler, der nichts ändert.
#[test]
fn a_change_of_kind_drops_the_formula_of_the_missing_field() {
    let (mut d, p, id) = mit_parameter();
    let zum_gewinde = |k: &mut FeatureKind| {
        let FeatureKind::Hole(h) = k else {
            unreachable!()
        };
        h.tap = gewinde(None);
    };
    let old = formulas(&[(Durchmesser, "d")]);
    assert!(
        d.update_with_formulas(id, zum_gewinde, old.clone())
            .is_err()
    );
    assert_bore(&d, id, 8.0);
    assert_eq!(d.feature(id).unwrap().formulas(), &old);

    let tief = formulas(&[(Tiefe, "3 * d")]);
    d.update_with_formulas(id, zum_gewinde, tief).unwrap();
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert_eq!(field_value(&f.kind, Tiefe), Some(24.0));
    // Der Parameter treibt nur noch die Tiefe.
    d.set_parameter(p, edit(&d, p, "5")).unwrap();
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert_eq!(field_value(&f.kind, Tiefe), Some(15.0));
    d.check_invariants().unwrap();
}
