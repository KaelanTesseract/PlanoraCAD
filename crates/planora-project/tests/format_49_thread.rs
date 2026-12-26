//! Dateiformat 49 (TP 11 Etappe 2): Schritt „Gewinde“ und eigene Gewinde. Nur ein Dokument damit
//! wird mit Format 49 geschrieben, alle anderen bleiben bytegleich im alten Format.

use planora_feature::thread_library::{MAX_THREAD_NAME_CHARS, TaperDims, ThreadDims};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::{english, german, t, tr, with_lang};
use planora_kernel::{BoolOp, Surface};
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_47, needs_format_48,
    needs_format_49, required_format,
};
use serde_json::{Value, json};

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(s: &Snapshot) -> u64 {
    let n = value(&encode_version(s).unwrap())["format"]
        .as_u64()
        .unwrap();
    assert_eq!(n, u64::from(required_format(s)));
    n
}

fn add(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let feature = d.add_feature(name, kind).unwrap();
    assert_eq!(d.feature(feature).unwrap().status, FeatureStatus::Ok);
    BodyRef { feature, index: 0 }
}

fn cylinder(d: &mut Document, radius: f64, height: f64, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius,
        height,
        origin,
    };
    add(d, "Zylinder", kind)
}

/// Bolzen Ø 10 oder Quader mit Loch Ø 9, beide um eine Achse in z.
fn part_with(internal: bool) -> (Document, BodyRef) {
    let mut d = Document::new();
    if !internal {
        let b = cylinder(&mut d, 5.0, 30.0, DVec3::ZERO);
        return (d, b);
    }
    let kind = FeatureKind::Box {
        size: DVec3::splat(40.0),
        origin: DVec3::ZERO,
    };
    let target = add(&mut d, "Quader", kind);
    let tool = cylinder(&mut d, 4.5, 60.0, DVec3::new(20.0, 20.0, -10.0));
    let op = BoolOp::Difference;
    let b = add(&mut d, "Loch", FeatureKind::Boolean { target, tool, op });
    (d, b)
}

fn round_faces(d: &Document, body: BodyRef) -> FacePick {
    let s = d.body(body).unwrap();
    let round = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
    let faces = s.faces.iter().filter(|(_, f)| round(f));
    let faces = faces
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    FacePick { body, faces }
}

fn m10(internal: bool, right_handed: bool) -> ThreadSpec {
    ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        if internal { "6H" } else { "6g" },
        internal,
        right_handed,
    )
    .unwrap()
}

fn custom(right_handed: bool) -> ThreadSpec {
    ThreadSpec {
        standard: ThreadStandard::Custom,
        designation: "Test 10x2".into(),
        class: "a".into(),
        right_handed,
        dims: ThreadDims {
            major: 9.75,
            pitch_diameter: 8.5,
            minor: 7.25,
            pitch: 2.0,
        },
    }
}

fn part(end: ThreadEnd, length: f64, offset: f64) -> Option<ThreadPart> {
    Some(ThreadPart {
        end,
        length,
        offset,
    })
}

fn thread(
    d: &Document,
    body: BodyRef,
    thread: ThreadSpec,
    internal: bool,
    part: Option<ThreadPart>,
) -> FeatureKind {
    FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![round_faces(d, body)],
        thread,
        internal,
        part,
        modeled: false,
    }))
}

/// Bolzen mit Teilgewinde und der Kennung des Schritts.
fn bolt() -> (Document, FeatureId) {
    let (mut d, b) = part_with(false);
    let kind = thread(
        &d,
        b,
        m10(false, true),
        false,
        part(ThreadEnd::Low, 8.0, 1.5),
    );
    let g = add(&mut d, "Gewinde 1", kind).feature;
    (d, g)
}

/// Schreibt, liest und rechnet neu: gleiche Schritte, Bytes, Körper und Gewindelinien.
#[track_caller]
fn assert_comes_back(d: &Document) {
    assert_comes_back_as(d, 49);
}

#[track_caller]
fn assert_comes_back_as(d: &Document, format: u32) {
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], format);
    let back = decode_version(&text, "x.json").unwrap();
    for (x, y) in snap.features.iter().zip(&back.features) {
        assert_eq!(x.kind, y.kind);
        assert_eq!(x.formulas, y.formulas);
    }
    assert_eq!(encode_version(&back).unwrap(), text);
    let e = Document::from_snapshot(back, 0.01).unwrap();
    for (x, y) in d.features().iter().zip(e.features()) {
        assert_eq!(x.status, y.status);
        let body = |d: &Document, index| {
            let feature = x.id;
            d.body(BodyRef { feature, index }).map(|s| format!("{s:?}"))
        };
        for index in 0..2 {
            assert_eq!(body(d, index), body(&e, index), "{}", x.name);
        }
    }
    assert_eq!(cosmetic_threads(d), cosmetic_threads(&e));
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 52);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_49(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() <= 46, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn only_threads_need_it() {
    let (mut d, b) = part_with(false);
    let before = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&d.snapshot()), 1);
    let kind = thread(&d, b, m10(false, true), false, None);
    let g = add(&mut d, "Gewinde 1", kind).feature;
    assert!(needs_format_49(&d.snapshot()));
    assert_eq!(format_of(&d.snapshot()), 49);
    d.set_suppressed(g, true).unwrap();
    assert_eq!(format_of(&d.snapshot()), 49);
    d.set_suppressed(g, false).unwrap();
    // Hinter der Verlaufsmarke steht der Schritt weiter in der Datei.
    d.set_marker(1).unwrap();
    assert_eq!(format_of(&d.snapshot()), 49);
    d.set_marker(2).unwrap();
    d.delete(g).unwrap();
    assert_eq!(format_of(&d.snapshot()), 1);
    // Nur der Zähler der Kennungen ist weiter.
    let (mut after, mut old) = (
        value(&encode_version(&d.snapshot()).unwrap()),
        value(&before),
    );
    for v in [&mut after, &mut old] {
        v.as_object_mut().unwrap().remove("naechste_id");
    }
    assert_eq!(after, old);
}

/// Die Schritte aus TP 9 am Körper `b`: kopieren, bewegen, skalieren und `b` entfernen. Liefert den
/// Körper am Ende.
fn with_body_steps(d: &mut Document, b: BodyRef) -> BodyRef {
    let feature = d.add_body_copy("Kopie", &[b]).unwrap();
    let motion = Motion::Free {
        rotation: DQuat::from_rotation_x(0.5),
        translation: DVec3::X,
    };
    let bodies = vec![BodyRef { feature, index: 0 }];
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    let bodies = vec![add(d, "Verschieben 1", kind)];
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies,
        point: planes::PointRef::Origin,
        factors: ScaleFactors::Axes(DVec3::new(2.0, 1.0, 3.0)),
    });
    let end = add(d, "Maßstab 1", kind);
    add(d, "Entfernen 1", FeatureKind::RemoveBody { body: b });
    end
}

/// Zusammen mit TP 9: Bohrung allein 46, mit Körperschritten 47, mit „Gewinde“ immer 49. Alles kommt
/// gleich zurück, auch die Linien am gestreckten Körper.
#[test]
fn body_steps_with_a_thread_need_it() {
    let iso = || tapped(m10(true, true));
    let mut d = with_hole(iso());
    assert_eq!(format_of(&d.snapshot()), 46);
    let hole = d.visible_bodies()[0].body;
    with_body_steps(&mut d, hole);
    assert!(!needs_format_49(&d.snapshot()));
    assert_eq!(format_of(&d.snapshot()), 47);

    let (mut d, g) = bolt();
    let body = BodyRef {
        feature: g,
        index: 0,
    };
    let end = with_body_steps(&mut d, body);
    assert!(needs_format_47(&d.snapshot()));
    assert_comes_back(&d);
    let lines = cosmetic_threads(&d);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].body, end);

    let mut d = with_hole(tapped(custom(true)));
    let hole = d.visible_bodies()[0].body;
    with_body_steps(&mut d, hole);
    assert_comes_back(&d);
    assert_eq!(cosmetic_threads(&d).len(), 1);
}

/// Zusammen mit TP 13: Körper teilen, dann ein Stück mit einem neuen Quader kombinieren. Mit einer
/// Bohrung bleibt es bei 48, mit „Gewinde“ oder eigenem Gewinde gilt 49; ohne die neuen Schritte
/// kommt die alte Nummer zurück.
#[test]
fn split_and_combine_with_a_thread_need_it() {
    let steps = |d: &mut Document| {
        let body = d.visible_bodies()[0].body;
        let cut = planes::PlaneDef::Offset {
            base: planes::PlaneBase::Standard(StandardPlane::XY),
            distance: 25.0,
            to: None,
        };
        let cut = FeatureKind::Plane(planes::PlaneFeature::new(cut));
        let cut = add(d, "Ebene 1", cut);
        let kind = FeatureKind::SplitBody(SplitBodySpec {
            bodies: vec![body],
            tools: vec![SplitTool::Plane(planes::PlaneBase::Plane(cut.feature))],
            extend: true,
        });
        let first = add(d, "Körper teilen 1", kind);
        let kind = FeatureKind::Box {
            size: DVec3::splat(500.0),
            origin: DVec3::splat(-250.0),
        };
        let tool = add(d, "Quader", kind);
        let kind = FeatureKind::Combine(CombineSpec {
            target: first,
            tools: vec![tool],
            op: BoolOp::Intersection,
            keep_tools: true,
        });
        [add(d, "Kombinieren 1", kind), tool, first, cut]
    };
    let mut d = with_hole(tapped(m10(true, true)));
    let kinds = steps(&mut d);
    let snap = d.snapshot();
    assert!(needs_format_48(&snap) && !needs_format_49(&snap));
    assert_eq!(format_of(&snap), 48);
    for r in kinds {
        d.delete(r.feature).unwrap();
    }
    assert_eq!(format_of(&d.snapshot()), 46);

    let (mut bolt, _) = bolt();
    let mut own = with_hole(tapped(custom(true)));
    for d in [&mut bolt, &mut own] {
        let kinds = steps(d);
        assert!(needs_format_48(&d.snapshot()));
        assert_comes_back(d);
        assert!(!cosmetic_threads(d).is_empty());
        for r in kinds {
            d.delete(r.feature).unwrap();
        }
        assert_eq!(format_of(&d.snapshot()), 49);
    }
}

/// „Flächen verschieben“ (Format 50) nach einem Gewinde: 50, ohne den Schritt wieder 49. Die
/// Gewindelinie übersteht Speichern und Laden.
#[test]
fn moved_faces_after_a_thread_need_format_50() {
    let (mut d, g) = bolt();
    let body = BodyRef {
        feature: g,
        index: 0,
    };
    let s = d.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (top, _) = s.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let faces = vec![FaceRef::from_face(s, top, &Tolerance::default()).unwrap()];
    let kind = FeatureKind::MoveFaces(MoveFacesSpec {
        picks: vec![FacePick { body, faces }],
        motion: Motion::Translate {
            space: Space::Component,
            delta: DVec3::new(0.0, 0.0, 5.0),
        },
    });
    let moved = add(&mut d, "Verschieben 1", kind);
    assert_comes_back_as(&d, 50);
    assert!(!cosmetic_threads(&d).is_empty());
    d.delete(moved.feature).unwrap();
    assert_comes_back(&d);
}

/// Quader mit einer Bohrung in der Deckfläche.
fn with_hole(tap: HoleTap) -> Document {
    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: DVec3::splat(40.0),
        origin: DVec3::ZERO,
    };
    let body = add(&mut d, "Quader", kind);
    let s = d.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (top, _) = s.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let top = FaceRef::from_face(s, top, &Tolerance::default()).unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: planes::PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::new(5.0, 5.0)),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap,
        diameter: 8.0,
        tip_angle: None,
        extent: HoleExtent::Distance(20.0),
        flip: false,
        participants: Participants::Auto,
    };
    add(&mut d, "Bohrung 1", FeatureKind::Hole(Box::new(hole)));
    d
}

fn tapped(thread: ThreadSpec) -> HoleTap {
    let range = None;
    HoleTap::Tapped {
        thread,
        range,
        modeled: false,
    }
}

#[test]
fn a_hole_with_a_custom_thread_needs_it() {
    for tap in [HoleTap::None, tapped(m10(true, true))] {
        let s = with_hole(tap).snapshot();
        assert!(!needs_format_49(&s));
        assert_eq!(format_of(&s), 46);
    }
    let d = with_hole(tapped(custom(false)));
    assert!(needs_format_49(&d.snapshot()));
    assert!(
        encode_version(&d.snapshot())
            .unwrap()
            .contains("\"eigene\"")
    );
    assert_comes_back(&d);
    // Das kegelige Gewinde trägt die Norm an anderer Stelle.
    let mut s = d.snapshot();
    let FeatureKind::Hole(h) = &mut s.features[1].kind else {
        panic!("keine Bohrung");
    };
    h.tap = HoleTap::Tapered {
        standard: ThreadStandard::Custom,
        designation: "Test".into(),
        dims: TaperDims {
            drill: 8.5,
            useful_length: 10.0,
            pitch: 1.5,
            half_angle: 1.75,
        },
    };
    assert!(needs_format_49(&s));
    let back = decode_version(&encode_version(&s).unwrap(), "x.json").unwrap();
    assert_eq!(back.features[1].kind, s.features[1].kind);
}

/// Bis das Format modellierte Gewinde kennt, ist Speichern ein Fehler: Sie kämen sonst still als
/// kosmetische zurück.
#[test]
fn a_modeled_thread_is_never_saved_as_a_cosmetic_one() {
    for d in [bolt().0, with_hole(tapped(m10(true, true)))] {
        let mut s = d.snapshot();
        encode_version(&s).unwrap();
        match &mut s.features.last_mut().unwrap().kind {
            FeatureKind::Thread(t) => t.modeled = true,
            FeatureKind::Hole(h) => {
                let HoleTap::Tapped { modeled, .. } = &mut h.tap else {
                    panic!("kein Gewinde")
                };
                *modeled = true;
            }
            _ => panic!("kein Gewinde"),
        }
        let want = ProjectError::Invalid(planora_i18n::t("proj-thread-modeled"));
        assert_eq!(
            encode_version(&s).unwrap_err().to_string(),
            want.to_string()
        );
    }
}

#[test]
fn everything_comes_back() {
    for internal in [false, true] {
        for part in [
            None,
            part(ThreadEnd::Low, 8.0, 1.5),
            part(ThreadEnd::High, 6.25, 0.0),
        ] {
            for spec in [
                m10(internal, true),
                m10(internal, false),
                custom(true),
                custom(false),
            ] {
                let (mut d, b) = part_with(internal);
                let kind = thread(&d, b, spec, internal, part);
                add(&mut d, "Gewinde 1", kind);
                assert_eq!(cosmetic_threads(&d).len(), 1);
                assert_comes_back(&d);
            }
        }
    }
}

#[test]
fn formulas_come_back() {
    let (mut d, g) = bolt();
    let formulas = |length: &str, offset: &str| -> Formulas {
        [
            (FieldKey::GewindeLaenge, length.to_string()),
            (FieldKey::GewindeVersatz, offset.to_string()),
        ]
        .into()
    };
    d.update_with_formulas(g, |_| {}, formulas("4 mm * 2", "1 mm + 2 mm"))
        .unwrap();
    assert_comes_back(&d);
    // Ein negatives Ergebnis ist ein Fehler am Schritt; das Projekt bleibt speicherbar.
    d.update_with_formulas(g, |_| {}, formulas("1 mm - 2 mm", "0 mm"))
        .unwrap();
    let status = &d.feature(g).unwrap().status;
    assert!(matches!(status, FeatureStatus::Error(_)), "{status:?}");
    assert_comes_back(&d);
}

fn set(d: &mut Document, id: ParamId, name: &str, formula: &str) {
    let edit = ParamEdit {
        name: name.into(),
        formula: formula.into(),
        unit: ParamUnit::Length,
        comment: String::new(),
    };
    d.set_parameter(id, edit).unwrap();
}

/// Ein negativer Wert bleibt an seiner Formel: Kein Weg nimmt sie weg und lässt ihn stehen, denn
/// ohne Formel ließe sich das Projekt nicht speichern.
#[test]
fn a_negative_value_never_loses_its_formula() {
    let fields = [
        (FieldKey::GewindeLaenge, "thread-error-length-value"),
        (FieldKey::GewindeVersatz, "thread-error-offset-value"),
    ];
    for (key, reason) in fields {
        let (mut d, g) = bolt();
        let l = d.add_parameter("L", "8", ParamUnit::Length, "").unwrap();
        let formulas: Formulas = [(key, "L - 6 mm".to_string())].into();
        d.update_with_formulas(g, |_| {}, formulas).unwrap();
        assert_comes_back(&d);
        let good = d.snapshot();
        set(&mut d, l, "L", "5");
        let failed = |d: &Document| {
            let want = FeatureStatus::Error(t(reason));
            assert_eq!(d.feature(g).unwrap().status, want);
            d.check_invariants().unwrap();
            assert_comes_back(d);
        };
        failed(&d);

        // Durch den Wert ersetzen, auch hinter der Verlaufsmarke.
        for marker in [2, 1] {
            d.set_marker(marker).unwrap();
            let before = d.snapshot();
            let e = d.replace_parameter_by_value(l).unwrap_err();
            let want = tr!(
                "feature-param-replace-blocked",
                name = "L",
                feature = "Gewinde 1"
            );
            assert_eq!(e.to_string(), want);
            assert!(d.snapshot().same_content(&before));
        }
        d.set_marker(2).unwrap();
        // Parameter löschen.
        let e = d.remove_parameter(l).unwrap_err();
        assert!(matches!(e, FeatureError::ParameterInUse { .. }), "{e:?}");
        // Formel im Feld entfernen, der Wert bleibt.
        let before = d.snapshot();
        let e = d.update_with_formulas(g, |_| {}, Formulas::new());
        assert!(e.unwrap_err().to_string().contains(&t(reason)));
        assert!(d.snapshot().same_content(&before));
        failed(&d);
        // Umbenennen: Die Formel geht mit.
        set(&mut d, l, "Länge", "5");
        assert_eq!(d.feature(g).unwrap().formulas()[&key], "Länge - 6 mm");
        failed(&d);
        // Zurück und wieder vor.
        let bad = d.snapshot();
        d.restore(good).unwrap();
        assert_eq!(d.feature(g).unwrap().status, FeatureStatus::Ok);
        assert_comes_back(&d);
        d.restore(bad).unwrap();
        failed(&d);

        // 0 ist erlaubt, positiv ist der Schritt wieder heil; dann lässt sich auch ersetzen.
        for value in ["6", "7"] {
            set(&mut d, l, "Länge", value);
            assert_eq!(d.feature(g).unwrap().status, FeatureStatus::Ok);
            assert_comes_back(&d);
        }
        set(&mut d, l, "Länge", "6");
        d.replace_parameter_by_value(l).unwrap();
        assert!(d.feature(g).unwrap().formulas().is_empty());
        assert_eq!(field_value(&d.feature(g).unwrap().kind, key), Some(0.0));
        assert_eq!(d.feature(g).unwrap().status, FeatureStatus::Ok);
        assert_comes_back(&d);
    }
}

/// Eine negative Zahl ohne Formel nimmt das Dokument nicht an.
#[test]
fn a_plain_negative_value_is_refused_by_the_document() {
    let (mut d, g) = bolt();
    let before = d.snapshot();
    let kind = |length: f64, offset: f64| {
        let mut kind = d.feature(g).unwrap().kind.clone();
        set_field_value(&mut kind, FieldKey::GewindeLaenge, length);
        set_field_value(&mut kind, FieldKey::GewindeVersatz, offset);
        kind
    };
    let cases = [
        (kind(-1.0, 0.0), "thread-error-length-value"),
        (kind(1.0, -1.0), "thread-error-offset-value"),
    ];
    for (kind, reason) in cases {
        let e = d.add_feature("Gewinde 2", kind.clone()).unwrap_err();
        assert!(e.to_string().contains(&t(reason)), "{e}");
        let e = d.update(g, |k| *k = kind).unwrap_err();
        assert!(e.to_string().contains(&t(reason)), "{e}");
    }
    assert!(d.snapshot().same_content(&before));
}

#[track_caller]
fn corrupt(v: &Value) -> String {
    match decode_version(&v.to_string().replace("\"1e999\"", "1e999"), "x.json") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("geladen: {v}"),
    }
}

#[test]
fn older_numbers_are_refused() {
    let step = value(&encode_version(&bolt().0.snapshot()).unwrap());
    let hole = with_hole(tapped(custom(true))).snapshot();
    let hole = value(&encode_version(&hole).unwrap());
    for lang in [german(), english()] {
        with_lang(&lang, || {
            let what = tr!("proj-feat-threads");
            let want = tr!("proj-since-format", what = what, format = "49");
            for (good, formats) in [(&step, &[1, 45, 46, 47, 48][..]), (&hole, &[46, 47, 48])] {
                for n in formats {
                    let mut v = good.clone();
                    v["format"] = (*n).into();
                    let e = corrupt(&v);
                    assert!(e.contains(&want), "{n}: {e}");
                }
            }
        });
    }
    let mut v = step;
    v["format"] = 53.into();
    let e = decode_version(&v.to_string(), "x.json").map(|_| ());
    assert!(matches!(e, Err(ProjectError::TooNew { found: 53, .. })));
}

/// Die Stelle `at` in der Art des zweiten Schritts von `good` durch `bad` ersetzt.
fn changed(good: &Value, at: &str, bad: Value) -> Value {
    let mut v = good.clone();
    let art = &mut v["features"][1]["art"];
    *art.pointer_mut(at).unwrap_or_else(|| panic!("{at}")) = bad;
    v
}

#[test]
fn bad_numbers_are_refused() {
    let step = value(&encode_version(&bolt().0.snapshot()).unwrap());
    let hole = with_hole(tapped(m10(true, true))).snapshot();
    let hole = value(&encode_version(&hole).unwrap());
    // `null` schreibt serde_json für NaN, `1e999` liegt jenseits von f64.
    // Diese lehnt nicht schon die allgemeine Zahlenprüfung ab.
    let small = |v: &Value| v.as_f64().is_some_and(|v| v <= 0.0);
    let never = [json!(null), json!("1e999"), json!(1e300), json!(-1.0)];
    for dim in ["aussen", "flanke", "kern", "steigung"] {
        for bad in never.iter().chain([&json!(0.0)]) {
            for (good, at, name) in [
                (&step, "/masse", "Gewinde 1"),
                (&hole, "/gewindetyp/masse", "Bohrung 1"),
            ] {
                let e = corrupt(&changed(good, &format!("{at}/{dim}"), bad.clone()));
                if small(bad) {
                    assert!(
                        e.contains(name) && e.contains(&t("thread-error-dims")),
                        "{e}"
                    );
                }
            }
        }
    }
    for (field, reason) in [
        ("laenge", "thread-error-length-value"),
        ("versatz", "thread-error-offset-value"),
    ] {
        let at = format!("/bereich/{field}");
        for bad in &never {
            let e = corrupt(&changed(&step, &at, bad.clone()));
            if small(bad) {
                assert!(e.contains("Gewinde 1") && e.contains(&t(reason)), "{e}");
            }
        }
        decode_version(&changed(&step, &at, json!(0.0)).to_string(), "x.json").unwrap();
    }
}

#[test]
fn bad_faces_and_names_are_refused() {
    let step = value(&encode_version(&bolt().0.snapshot()).unwrap());
    let hole = with_hole(tapped(m10(true, true))).snapshot();
    let hole = value(&encode_version(&hole).unwrap());
    let art = &step["features"][1]["art"];
    let many = |v: &Value| Value::Array(vec![v[0].clone(); MAX_FACE_PICKS + 1]);
    for at in ["/auswahl", "/auswahl/0/flaechen"] {
        corrupt(&changed(&step, at, json!([])));
        let e = corrupt(&changed(&step, at, many(art.pointer(at).unwrap())));
        assert!(e.contains(&MAX_FACE_PICKS.to_string()), "{e}");
    }
    corrupt(&changed(
        &step,
        "/auswahl/0/flaechen/0/hinweis/0",
        json!(null),
    ));
    for (good, at) in [
        (&step, "/norm"),
        (&step, "/bereich/ende"),
        (&hole, "/gewindetyp/norm"),
    ] {
        corrupt(&changed(good, at, json!("gibt_es_nicht")));
    }
    let name = |n: usize| json!("ü".repeat(n));
    for (good, at) in [
        (&step, "/bezeichnung"),
        (&step, "/klasse"),
        (&hole, "/gewindetyp/bezeichnung"),
        (&hole, "/gewindetyp/klasse"),
    ] {
        let v = changed(good, at, name(MAX_THREAD_NAME_CHARS));
        decode_version(&v.to_string(), "x.json").unwrap();
        let e = corrupt(&changed(good, at, name(MAX_THREAD_NAME_CHARS + 1)));
        assert!(e.contains(&MAX_THREAD_NAME_CHARS.to_string()), "{e}");
    }
}

/// Es gibt keine Lücke mehr in den Nummern: 46 bis 52 lesen, erst 53 ist zu neu.
#[test]
fn only_numbers_above_the_highest_are_too_new() {
    let (d, _) = bolt();
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(value(&text)["format"], 49);
    let with = |n: u32| text.replacen("\"format\": 49", &format!("\"format\": {n}"), 1);
    let e = decode_version(&with(53), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::TooNew { found: 53, .. }), "{e:?}");
    // 46 bis 48 kennen Gewinde nicht: Ein Schritt „Gewinde“ ist dort ein Fehler, aber keiner der Version.
    for n in [46, 47, 48, 49, 50, 51] {
        let e = decode_version(&with(n), "x.json");
        assert!(!matches!(e, Err(ProjectError::TooNew { .. })), "{n}: {e:?}");
    }
}
