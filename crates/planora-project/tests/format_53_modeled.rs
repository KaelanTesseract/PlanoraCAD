//! Dateiformat 53 (TP 11 Etappe 3): modellierte Gewinde. Nur ein Dokument mit einem modellierten
//! Gewinde (Schritt „Gewinde“ oder Bohrung) wird mit Format 53 geschrieben; alle anderen bleiben
//! bytegleich in ihrer bisherigen Nummer.

use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::{english, german, tr, with_lang};
use planora_math::{DVec2, DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_49, needs_format_53,
    required_format,
};
use serde_json::Value;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[track_caller]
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

/// Bolzen Ø 10 mit Schritt „Gewinde“ (kosmetisch) und die Kennung des Schritts.
fn bolt(part: Option<ThreadPart>) -> (Document, FeatureId) {
    let mut d = Document::new();
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    let body = add(&mut d, "Zylinder", kind);
    let s = d.body(body).unwrap();
    let round =
        |f: &planora_kernel::Face| matches!(f.surface, planora_kernel::Surface::Cylinder { .. });
    let faces = s
        .faces
        .iter()
        .filter(|(_, f)| round(f))
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread: m10(false, true),
        internal: false,
        part,
        modeled: false,
    }));
    let g = add(&mut d, "Gewinde 1", kind).feature;
    (d, g)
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

fn tapped(modeled: bool, range: Option<ThreadRange>) -> HoleTap {
    HoleTap::Tapped {
        thread: m10(true, true),
        range,
        modeled,
    }
}

/// Setzt „Modelliert“ im letzten Schritt des Stands.
fn model(s: &mut Snapshot, on: bool) {
    match &mut s.features.last_mut().unwrap().kind {
        FeatureKind::Thread(t) => t.modeled = on,
        FeatureKind::Hole(h) => {
            let HoleTap::Tapped { modeled, .. } = &mut h.tap else {
                panic!("kein Gewinde")
            };
            *modeled = on;
        }
        _ => panic!("kein Gewinde"),
    }
}

/// Steht „Modelliert“ am letzten Gewinde des Stands?
fn modeled_flag(s: &Snapshot) -> bool {
    let flag = |kind: &FeatureKind| match kind {
        FeatureKind::Thread(t) => Some(t.modeled),
        FeatureKind::Hole(h) => Some(matches!(h.tap, HoleTap::Tapped { modeled: true, .. })),
        _ => None,
    };
    let mut kinds = s.features.iter().rev().map(|f| &f.kind);
    kinds.find_map(flag).expect("kein Gewinde")
}

/// Beide Schritte, kosmetisch und modelliert.
fn both() -> Vec<(&'static str, Snapshot)> {
    let part = Some(ThreadPart {
        end: ThreadEnd::High,
        length: 8.0,
        offset: 1.5,
    });
    let range = Some(ThreadRange {
        length: 10.0,
        offset: 2.0,
    });
    vec![
        ("Schritt", bolt(part).0.snapshot()),
        ("Schritt voll", bolt(None).0.snapshot()),
        ("Bohrung", with_hole(tapped(false, range)).snapshot()),
        ("Bohrung voll", with_hole(tapped(false, None)).snapshot()),
    ]
}

#[test]
fn the_highest_number_is_53() {
    assert_eq!(FORMAT_VERSION, 53);
}

#[test]
fn old_files_stay_the_same() {
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_53(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() <= 52, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

/// Ein kosmetisches Gewinde behält Nummer 49 und schreibt kein Feld „modelliert“; erst „Modelliert“
/// macht 53 daraus und kommt unverändert zurück.
#[test]
fn only_a_modeled_thread_needs_it() {
    for (name, mut s) in both() {
        assert!(!needs_format_53(&s), "{name}");
        let cosmetic = encode_version(&s).unwrap();
        assert_eq!(
            format_of(&s),
            if name.starts_with("Schritt") { 49 } else { 46 }
        );
        assert!(!cosmetic.contains("modelliert"), "{name}");

        model(&mut s, true);
        assert!(needs_format_53(&s), "{name}");
        assert_eq!(format_of(&s), 53, "{name}");
        let text = encode_version(&s).unwrap();
        assert!(text.contains("\"modelliert\": true"), "{name}");
        let back = decode_version(&text, "x.json").unwrap();
        assert!(modeled_flag(&back), "{name}");
        for (x, y) in s.features.iter().zip(&back.features) {
            assert_eq!(x.kind, y.kind, "{name}");
        }
        assert_eq!(encode_version(&back).unwrap(), text, "{name}");

        // Wieder kosmetisch: genau die alten Bytes.
        model(&mut s, false);
        assert_eq!(encode_version(&s).unwrap(), cosmetic, "{name}");
    }
}

/// Schreibt `s`, prüft Format 53 und das Häkchen nach dem Laden, und liefert das Geladene.
#[track_caller]
fn reloaded(s: &Snapshot) -> Snapshot {
    assert_eq!(format_of(s), 53);
    let back = decode_version(&encode_version(s).unwrap(), "x.json").unwrap();
    assert!(modeled_flag(&back), "„Modelliert“ ging verloren");
    assert_eq!(back.features.len(), s.features.len());
    for (x, y) in s.features.iter().zip(&back.features) {
        assert_eq!((&x.name, &x.kind), (&y.name, &y.kind));
        assert_eq!(x.suppressed, y.suppressed);
    }
    back
}

/// Die Nummer hängt am Schritt, nicht an seinem Zustand: unterdrückt oder hinter der Verlaufsmarke
/// bleibt er in der Datei, samt „Modelliert“.
#[test]
fn a_suppressed_or_rolled_back_thread_still_needs_it() {
    let (d, g) = bolt(None);
    let mut s = d.snapshot();
    model(&mut s, true);
    let mut d = Document::from_snapshot(s, 0.01).unwrap();
    reloaded(&d.snapshot());
    d.set_suppressed(g, true).unwrap();
    let back = reloaded(&d.snapshot());
    assert!(back.features.iter().any(|f| f.suppressed));
    d.set_suppressed(g, false).unwrap();
    d.set_marker(1).unwrap();
    let back = reloaded(&d.snapshot());
    assert_eq!(back.marker, d.snapshot().marker);
    d.set_marker(2).unwrap();
    d.delete(g).unwrap();
    assert_eq!(format_of(&d.snapshot()), 1);
}

/// Mit einem „Spiegeln“ (52) im selben Dokument gilt die höhere Nummer 53, und beide Schritte kommen
/// zurück.
#[test]
fn it_wins_over_a_mirror() {
    let (d, g) = bolt(None);
    let mut s = d.snapshot();
    model(&mut s, true);
    let mut d = Document::from_snapshot(s, 0.01).unwrap();
    let body = BodyRef {
        feature: g,
        index: 0,
    };
    let step = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: vec![body].into(),
        plane: planes::PlaneBase::Standard(StandardPlane::XY),
        join: false,
        names: Default::default(),
    }));
    d.add_feature("Spiegeln 1", step).unwrap();
    let s = d.snapshot();
    assert!(needs_format_53(&s));
    let back = reloaded(&s);
    let mirrored = |f: &SnapshotFeature| matches!(f.kind, FeatureKind::Mirror(_));
    assert!(back.features.iter().any(mirrored));
}

/// Eine Datei mit Gewinde unter 53 kann „modelliert“ nicht tragen: Ladefehler mit Grund.
#[test]
fn modeled_in_an_older_file_is_refused_with_a_reason() {
    for (name, mut s) in both() {
        model(&mut s, true);
        let good = value(&encode_version(&s).unwrap());
        for lang in [german(), english()] {
            with_lang(&lang, || {
                let want = tr!(
                    "proj-since-format",
                    what = tr!("proj-l-modeled-thread"),
                    format = "53"
                );
                // Ab dem Format, das den Schritt selbst kennt (Gewinde 49, Bohrung 46).
                let first = if name.starts_with("Schritt") { 49 } else { 46 };
                for n in first..53 {
                    let mut v = good.clone();
                    v["format"] = n.into();
                    match decode_version(&v.to_string(), "x.json") {
                        Err(e @ ProjectError::Corrupt { .. }) => {
                            assert!(e.to_string().contains(&want), "{name} {n}: {e}");
                        }
                        other => panic!("{name} {n}: {other:?}"),
                    }
                }
            });
        }
    }
}

/// 53 ist bekannt, erst 54 ist zu neu.
#[test]
fn only_numbers_above_53_are_too_new() {
    let mut s = bolt(None).0.snapshot();
    model(&mut s, true);
    let mut v = value(&encode_version(&s).unwrap());
    v["format"] = 54.into();
    let e = decode_version(&v.to_string(), "x.json").map(|_| ());
    assert!(matches!(e, Err(ProjectError::TooNew { found: 54, .. })));
    v["format"] = 53.into();
    decode_version(&v.to_string(), "x.json").unwrap();
}

#[test]
fn cosmetic_threads_do_not_need_it() {
    assert!(needs_format_49(&bolt(None).0.snapshot()));
    assert!(!needs_format_53(&bolt(None).0.snapshot()));
}
