//! Dateiformat 34 (Isokurven 10h, Task 5): die Listen `isokurven` und `kruemmungskaemme`.
//! Nur ein Dokument mit einer Isokurven- oder Krümmungskamm-Analyse wird mit Format 34
//! geschrieben; alle anderen bleiben bytegleich im alten Format. Beide Arten teilen sich
//! Kennungen und Zähler mit den übrigen Analysen. Ungültige Einträge der beiden neuen Listen
//! werden beim Lesen mit einem Hinweis verworfen, Strukturfehler lehnen die Datei ab.

use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::*;
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use std::sync::Mutex;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn document() -> (Document, Vec<BodyKey>) {
    let mut d = Document::new();
    let id = d
        .add_feature(
            "Quader1",
            FeatureKind::Box {
                size: DVec3::new(40.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let keys = vec![BodyKey {
        feature: id.0,
        index: 0,
    }];
    (d, keys)
}

fn face(origin: u64, role: &str) -> FaceRef {
    FaceRef {
        origin,
        role: role.into(),
        hint: DVec3::new(1.0, 2.0, 3.0),
    }
}

fn edge(origin: u64) -> EdgeRef {
    EdgeRef {
        a: face(origin, "top"),
        b: face(origin, "front"),
        hint: DVec3::new(0.5, 0.0, 10.0),
    }
}

fn body_target(keys: &[BodyKey]) -> SurfaceTarget {
    SurfaceTarget::Body(keys[0])
}

/// Gespeicherter Stand mit einer Vorgabe-Isokurven-Analyse als JSON.
fn one_iso_value() -> serde_json::Value {
    let (mut d, keys) = document();
    assert_eq!(
        d.add_isocurve(IsocurveDef::new(vec![body_target(&keys)])),
        1
    );
    value(&encode_version(&d.snapshot()).unwrap())
}

/// Gespeicherter Stand mit einer Vorgabe-Krümmungskamm-Analyse als JSON.
fn one_comb_value() -> serde_json::Value {
    let (mut d, _) = document();
    assert_eq!(d.add_curvature_comb(CombAnalysisDef::new(vec![edge(1)])), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

#[test]
fn newest_format_is_34() {
    assert_eq!(FORMAT_VERSION, 39);
}

#[test]
fn isocurve_bumps_to_34() {
    let (mut d, keys) = document();
    d.add_isocurve(IsocurveDef::new(vec![body_target(&keys)]));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 34);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 34);
    let m = &value(&text)["materialien"];
    let list = m["isokurven"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    for other in ["analysen", "zugaenglichkeiten", "kruemmungskaemme"] {
        assert!(m.get(other).is_none(), "{other} written: {m}");
    }
    let e = list[0].as_object().unwrap();
    assert!(!e.contains_key("aus"));
    assert!(!e.contains_key("kamm"), "no comb, no key: {e:?}");
    assert_eq!(e["typ"], "uv");
    assert_eq!(e["anzahl"], 5);
    assert_eq!(
        e["ziele"],
        serde_json::json!([{"koerper": [keys[0].feature, 0]}])
    );
}

#[test]
fn comb_bumps_to_34() {
    let (mut d, _) = document();
    d.add_curvature_comb(CombAnalysisDef::new(vec![edge(1)]));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 34);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 34);
    let m = &value(&text)["materialien"];
    let list = m["kruemmungskaemme"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert!(m.get("isokurven").is_none());
    let e = list[0].as_object().unwrap();
    assert!(!e.contains_key("aus"));
    // Dichte nach Fusion (F7, Task 12), Maßstab eigene Vorgabe 1.
    assert_eq!(e["dichte"], 50);
    assert_eq!(e["massstab"], 1.0);
    assert_eq!(e["kanten"].as_array().unwrap().len(), 1);
}

/// Ohne Isokurven oder Krümmungskamm bleibt die Datei im alten Format, bytegleich.
#[test]
fn format_32_file_writes_byte_identical() {
    let (mut d, keys) = document();
    d.add_draft(DraftDef::new(
        keys.clone(),
        PullDirection {
            reference: DirectionRef::Axis(StdAxis::Z),
            flip: false,
        },
    ));
    d.add_accessibility(AccessibilityDef::new(keys, DirectionRef::Axis(StdAxis::X)));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 32);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 32);
    let m = &value(&text)["materialien"];
    assert!(m.get("isokurven").is_none() && m.get("kruemmungskaemme").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    // Ein Dokument ganz ohne Analysen auch.
    let (d, _) = document();
    let text = encode_version(&d.snapshot()).unwrap();
    assert!(format_of(&text) < 34);
}

#[test]
fn format_34_roundtrip_both_kinds() {
    let (mut d, keys) = document();
    let mut ids = Vec::new();
    for (n, uv) in [IsoUv::Both, IsoUv::U, IsoUv::V].into_iter().enumerate() {
        let def = IsocurveDef {
            targets: vec![
                body_target(&keys),
                SurfaceTarget::Face(face(2 + n as u64, "side")),
                SurfaceTarget::Face(face(9, "bottom")),
            ],
            uv,
            count: 1 + 9 * n as u8,
            comb: (n != 0).then_some(CombDef {
                density: 2 + 49 * n as u32,
                scale: 0.01 + 40.0 * n as f64,
            }),
        };
        ids.push(d.add_isocurve(def));
        let comb = CombAnalysisDef {
            edges: vec![edge(1), edge(2 + n as u64)],
            comb: CombDef {
                density: 100 - n as u32,
                scale: 100.0 / (1 + n) as f64,
            },
        };
        ids.push(d.add_curvature_comb(comb));
    }
    assert!(ids.iter().all(|&i| i != 0));
    // Nur Körper, nur Fläche, ohne Ziel.
    ids.push(d.add_isocurve(IsocurveDef::new(vec![SurfaceTarget::Face(face(5, "top"))])));
    ids.push(d.add_isocurve(IsocurveDef::new(vec![])));
    ids.push(d.add_curvature_comb(CombAnalysisDef::new(vec![])));
    d.set_analysis_visible(ids[1], false);
    d.set_analysis_visible(ids[2], false);
    d.rename_analysis(ids[2], "Haube".into());
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let v = value(&text);
    // Typ U steht als "u", Typ V als "v", der Kamm als eigenes Objekt.
    assert_eq!(v["materialien"]["isokurven"][1]["typ"], "u");
    assert_eq!(v["materialien"]["isokurven"][2]["typ"], "v");
    assert!(v["materialien"]["isokurven"][0].get("kamm").is_none());
    assert_eq!(v["materialien"]["isokurven"][1]["kamm"]["dichte"], 51);
    assert_eq!(v["materialien"]["isokurven"][1]["aus"], true);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    assert_eq!(back.materials.analyses.len(), 9);
    let order: Vec<u32> = back.materials.analyses.iter().map(|a| a.id).collect();
    assert_eq!(order, (1..=9).collect::<Vec<u32>>());
    assert!(!back.materials.analyses[1].visible);
    assert_eq!(back.materials.analyses[2].name, "Haube");
    assert_eq!(encode_version(&back).unwrap(), text);
}

static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Tests, die Hinweise zählen, laufen nacheinander (die Senke ist für den Prozess gemeinsam).
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn record_warning(text: &dyn Fn() -> String) {
    WARNINGS.lock().unwrap().push(text());
}

fn analyses_of(v: &serde_json::Value) -> Vec<Analysis> {
    decode_version(&v.to_string(), "x.json")
        .unwrap()
        .materials
        .analyses
}

#[test]
fn invalid_ranges_are_dropped() {
    let _g = serial();
    planora_project::protokoll::set_sink(record_warning);
    // Isokurven: ein gültiger Eintrag (Kennung 1) und je eine Kopie mit einem Fehler.
    let base = one_iso_value();
    let good = base["materialien"]["isokurven"][0].clone();
    let with = |id: u64, f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = good.clone();
        x["kennung"] = id.into();
        f(&mut x);
        x
    };
    let comb = |d: u64, m: f64| serde_json::json!({"dichte": d, "massstab": m});
    let mut v = base.clone();
    v["materialien"]["isokurven"] = serde_json::json!([
        good,
        with(2, &|x| x["anzahl"] = 0.into()),
        with(3, &|x| x["anzahl"] = 21.into()),
        // 261 wäre als u8 gleich 5: darf nicht umbrechen.
        with(4, &|x| x["anzahl"] = 261.into()),
        with(5, &|x| x["kamm"] = comb(1, 1.0)),
        with(6, &|x| x["kamm"] = comb(20, 0.0)),
        with(7, &|x| x["kamm"] = comb(101, 1.0)),
        with(8, &|x| x["kamm"] = comb(20, 100.5)),
        with(9, &|x| x["anzahl"] = 20.into()),
        with(10, &|x| x["kamm"] = comb(2, 0.01)),
    ]);
    // Krümmungskamm: gültig, Dichte 1, Maßstab 0, Name zu lang.
    let comb_good = one_comb_value()["materialien"]["kruemmungskaemme"][0].clone();
    let cwith = |id: u64, f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = comb_good.clone();
        x["kennung"] = id.into();
        f(&mut x);
        x
    };
    v["materialien"]["kruemmungskaemme"] = serde_json::json!([
        cwith(11, &|_| {}),
        cwith(12, &|x| x["dichte"] = 1.into()),
        cwith(13, &|x| x["massstab"] = 0.0.into()),
        cwith(14, &|x| x["name"] = "n".repeat(100_000).into()),
        cwith(15, &|x| x["dichte"] = 100.into()),
    ]);
    WARNINGS.lock().unwrap().clear();
    let list = analyses_of(&v);
    let ids: Vec<u32> = list.iter().map(|a| a.id).collect();
    // Maßstab 0 ist gültig (Fusion, F7: ab 0; Task 12): 6 und 13 bleiben.
    assert_eq!(
        ids,
        vec![1, 6, 9, 10, 11, 13, 15],
        "only valid entries stay"
    );
    assert_eq!(list[1].isocurve().unwrap().comb.unwrap().scale, 0.0);
    let got = list[2].isocurve().unwrap();
    assert_eq!(got.count, 20);
    assert_eq!(list[3].isocurve().unwrap().comb.unwrap().density, 2);
    // Eine Warnung je verworfenem Eintrag: sechs Isokurven-, zwei Krümmungskamm-Analysen.
    assert_eq!(WARNINGS.lock().unwrap().len(), 8);
}

#[test]
fn unknown_typ_is_an_error() {
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["typ"] = "w".into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Auch ein unbekanntes Ziel ist ein Strukturfehler.
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["ziele"] = serde_json::json!([{"netz": [1, 0]}]);
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Ein Körperindex außerhalb von u32 ebenso.
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["ziele"] =
        serde_json::json!([{"koerper": [1, 4_294_967_296u64]}]);
    assert!(load_err(&v).to_string().contains("Körper"));
}

#[test]
fn duplicate_ids_across_lists_rejected() {
    let mut v = one_iso_value();
    v["materialien"]["kruemmungskaemme"] = serde_json::json!([{
        "kennung": 1, "name": "K1", "kanten": [],
        "dichte": 20, "massstab": 1.0
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    let mut v = one_comb_value();
    v["materialien"]["zugaenglichkeiten"] = serde_json::json!([{
        "kennung": 1, "name": "Z1", "richtung": {"achse": "x"},
        "seiten": "eins", "deckkraft": 100
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    let mut v = one_iso_value();
    let first = v["materialien"]["isokurven"][0].clone();
    v["materialien"]["isokurven"]
        .as_array_mut()
        .unwrap()
        .push(first);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
}

#[test]
fn discarded_analysis_ids_still_count_as_duplicates() {
    let _g = serial();
    planora_project::protokoll::set_sink(record_warning);
    // Zwei Isokurven mit Kennung 1, die zweite ungültig (Anzahl 0): Sie wird verworfen, ihre
    // Kennung zählt aber in der Doppelprüfung.
    let mut v = one_iso_value();
    let mut second = v["materialien"]["isokurven"][0].clone();
    second["anzahl"] = 0.into();
    v["materialien"]["isokurven"]
        .as_array_mut()
        .unwrap()
        .push(second);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    // Auch wenn alle Einträge verworfen werden (alle Listen danach leer).
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["anzahl"] = 0.into();
    let mut twin = v["materialien"]["isokurven"][0].clone();
    twin["anzahl"] = 21.into();
    v["materialien"]["isokurven"]
        .as_array_mut()
        .unwrap()
        .push(twin);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    // Über die Listen hinweg: verworfener Krümmungskamm mit der Kennung einer gültigen Isokurve.
    let mut v = one_iso_value();
    v["materialien"]["kruemmungskaemme"] = serde_json::json!([{
        "kennung": 1, "name": "K1", "kanten": [],
        "dichte": 1, "massstab": 1.0
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    // Ohne Doppel lädt der verworfene Eintrag weiter nur mit Hinweis.
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["anzahl"] = 0.into();
    assert!(analyses_of(&v).is_empty());
}

#[test]
fn too_many_analyses_counts_new_lists() {
    let max = 10_000;
    let iso = one_iso_value()["materialien"]["isokurven"][0].clone();
    let comb = one_comb_value()["materialien"]["kruemmungskaemme"][0].clone();
    let with_ids = |item: &serde_json::Value, from: u64, n: usize| -> Vec<serde_json::Value> {
        (0..n)
            .map(|i| {
                let mut x = item.clone();
                x["kennung"] = (from + i as u64).into();
                x
            })
            .collect()
    };
    // Jede Liste für sich unter der Grenze, zusammen darüber.
    let mut v = one_iso_value();
    v["materialien"]["isokurven"] = with_ids(&iso, 1, max / 2 + 1).into();
    v["materialien"]["kruemmungskaemme"] = with_ids(&comb, 20_000, max / 2).into();
    let e = load_err(&v).to_string();
    assert!(
        e.contains("Schwerpunkt-Analysen") && e.contains("zu viele"),
        "count must fail first: {e}"
    );
    // Eine einzelne Liste über der Grenze nennt ihre Bezeichnung.
    let mut v = one_iso_value();
    v["materialien"]["kruemmungskaemme"] = with_ids(&comb, 1, max + 1).into();
    v["materialien"]["isokurven"] = serde_json::json!([]);
    let e = load_err(&v).to_string();
    assert!(
        e.contains("Krümmungskamm-Analysen") && e.contains("zu viele"),
        "{e}"
    );
    let mut v = one_comb_value();
    v["materialien"]["isokurven"] = with_ids(&iso, 1, max + 1).into();
    v["materialien"]["kruemmungskaemme"] = serde_json::json!([]);
    let e = load_err(&v).to_string();
    assert!(
        e.contains("Isokurven-Analysen") && e.contains("zu viele"),
        "{e}"
    );
}

#[test]
fn older_files_with_new_kinds_are_rejected() {
    // Format 33 gehört dem Verbund-Körper und der Verjüngung; die Listen gibt es erst seit 34.
    for old in [32, 33] {
        let mut v = one_iso_value();
        v["format"] = old.into();
        let e = load_err(&v).to_string();
        assert!(e.contains("34"), "{e}");
        assert!(e.contains("Isokurven-Analysen"), "{e}");
        let mut v = one_comb_value();
        v["format"] = old.into();
        let e = load_err(&v).to_string();
        assert!(e.contains("34"), "{e}");
        assert!(e.contains("Krümmungskamm-Analysen"), "{e}");
    }
}

/// Gespeicherter Stand mit einer Isokurven-Analyse, deren Ziele durch `targets` ersetzt sind.
fn iso_with_targets(targets: Vec<serde_json::Value>) -> serde_json::Value {
    let mut v = one_iso_value();
    v["materialien"]["isokurven"][0]["ziele"] = targets.into();
    v
}

#[test]
fn too_many_face_targets_drop_the_entry_quickly() {
    // 1001 Flächenziele (über MAX_ANALYSIS_FACES): Der Eintrag entfällt mit Hinweis, die Datei
    // lädt, und es wird nichts quadratisch verglichen (Zeitgrenze großzügig).
    let _g = serial();
    planora_project::protokoll::set_sink(record_warning);
    let v = {
        let (mut d, _) = document();
        let r = face(1, "top");
        assert_eq!(
            d.add_isocurve(IsocurveDef::new(vec![SurfaceTarget::Face(r)])),
            1
        );
        value(&encode_version(&d.snapshot()).unwrap())
    };
    let one = v["materialien"]["isokurven"][0]["ziele"][0].clone();
    let v = {
        let mut v = v;
        v["materialien"]["isokurven"][0]["ziele"] = vec![one; MAX_ANALYSIS_FACES + 1].into();
        v
    };
    WARNINGS.lock().unwrap().clear();
    let start = std::time::Instant::now();
    let list = analyses_of(&v);
    assert!(start.elapsed().as_secs() < 5, "must not hang");
    assert!(list.is_empty(), "entry dropped");
    assert_eq!(WARNINGS.lock().unwrap().len(), 1);
}

#[test]
fn too_many_body_targets_drop_the_entry_quickly() {
    let _g = serial();
    planora_project::protokoll::set_sink(record_warning);
    let base = one_iso_value();
    let one = base["materialien"]["isokurven"][0]["ziele"][0].clone();
    // Verschiedene Körper (das Merkmal wird hochgezählt), mehr als MAX_ANALYSIS_BODIES.
    let first = one["koerper"][0].as_u64().unwrap();
    let many: Vec<serde_json::Value> = (0..=MAX_ANALYSIS_BODIES as u64)
        .map(|i| serde_json::json!({"koerper": [first + i, 0]}))
        .collect();
    let v = iso_with_targets(many);
    WARNINGS.lock().unwrap().clear();
    let start = std::time::Instant::now();
    let list = analyses_of(&v);
    assert!(start.elapsed().as_secs() < 5, "must not hang");
    assert!(list.is_empty(), "entry dropped");
    assert_eq!(WARNINGS.lock().unwrap().len(), 1);
}

#[test]
fn duplicate_body_targets_are_removed_by_hash() {
    // 100 000 gleiche Körperziele sind erlaubt und fallen auf eines zusammen (schnell).
    let base = one_iso_value();
    let one = base["materialien"]["isokurven"][0]["ziele"][0].clone();
    let v = iso_with_targets(vec![one; MAX_ANALYSIS_BODIES]);
    let start = std::time::Instant::now();
    let list = analyses_of(&v);
    assert!(start.elapsed().as_secs() < 5, "must not hang");
    assert_eq!(list[0].isocurve().unwrap().targets.len(), 1);
}

#[test]
fn too_many_comb_edges_drop_the_entry_quickly() {
    // 1001 Kanten (über MAX_ANALYSIS_EDGES, in der Reserve): Eintrag verworfen, Datei lädt.
    let _g = serial();
    planora_project::protokoll::set_sink(record_warning);
    let mut v = one_comb_value();
    let one = v["materialien"]["kruemmungskaemme"][0]["kanten"][0].clone();
    v["materialien"]["kruemmungskaemme"][0]["kanten"] =
        vec![one.clone(); MAX_ANALYSIS_EDGES + 1].into();
    WARNINGS.lock().unwrap().clear();
    let start = std::time::Instant::now();
    let list = analyses_of(&v);
    assert!(start.elapsed().as_secs() < 5, "must not hang");
    assert!(list.is_empty(), "entry dropped");
    assert_eq!(WARNINGS.lock().unwrap().len(), 1);
    // Weit darüber ist die Datei ein Strukturfehler (kein Ablaufen über 100 000 Kanten).
    v["materialien"]["kruemmungskaemme"][0]["kanten"] = vec![one; 100_000].into();
    let e = load_err(&v).to_string();
    assert!(e.contains("zu viele"), "{e}");
}
