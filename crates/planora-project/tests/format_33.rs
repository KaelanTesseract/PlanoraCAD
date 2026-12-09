//! Dateiformat 33 (Plug-in-Schnittstelle 1.1, Tasks 6 und 8): das Feld `verjuengung` einer
//! Extrusion und die Anleitung `verbund` eines Plug-in-Körpers. Nur ein Dokument mit einer
//! Extrusion mit Verjüngungswinkel ≠ 0 (oder einer Formel dafür) oder mit einem Verbund-Körper
//! wird mit Format 33 geschrieben; alle anderen Dokumente bleiben bytegleich im alten Format.

use planora_compound::{
    BlendStep, CompoundRecipe, Copies, Direction, EdgePick, FaceKind, FacePick, Shape, ShapeStep,
    Step, StepOp,
};
use planora_feature::*;
use planora_kernel::{Profile, ProfileLoop, Solid};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::model::Sketch;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

/// Dokument mit einem Quadrat und einer Extrusion mit Winkel `taper`.
fn document(taper: f64) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 5.0,
                taper,
            },
        )
        .unwrap();
    (d, e)
}

/// Die Extrusion in der Datei (JSON).
fn extrusion(v: &serde_json::Value) -> &serde_json::Value {
    v["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["art"]["typ"] == "extrusion" || f["art"].get("hoehe").is_some())
        .map(|f| &f["art"])
        .unwrap()
}

#[test]
fn newest_format_is_32() {
    assert_eq!(FORMAT_VERSION, 33);
}

#[test]
fn an_extrusion_without_taper_keeps_the_old_format_and_has_no_field() {
    let (d, _) = document(0.0);
    let snap = d.snapshot();
    assert!(required_format(&snap) < 33);
    let text = encode_version(&snap).unwrap();
    assert!(format_of(&text) < 33);
    assert!(!text.contains("verjuengung"), "{text}");
    // Rundreise bytegleich.
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn an_extrusion_with_taper_is_format_33_and_round_trips() {
    let (d, e) = document(-7.5);
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 33);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 33);
    assert_eq!(extrusion(&value(&text))["verjuengung"], -7.5);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let d2 = Document::from_snapshot(back, 0.01).unwrap();
    match &d2.feature(e).unwrap().kind {
        FeatureKind::Extrude { taper, .. } => assert_eq!(*taper, -7.5),
        k => panic!("{k:?}"),
    }
}

#[test]
fn a_formula_for_the_angle_needs_format_33_even_when_it_gives_zero() {
    let (mut d, e) = document(0.0);
    d.update_with_formulas(e, |_| {}, [(FieldKey::Verjuengung, "0".to_string())].into())
        .unwrap();
    assert_eq!(required_format(&d.snapshot()), 33);
}

#[test]
fn files_before_33_read_taper_zero() {
    let (d, e) = document(0.0);
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let d2 = Document::from_snapshot(back, 0.01).unwrap();
    match &d2.feature(e).unwrap().kind {
        FeatureKind::Extrude { taper, .. } => assert_eq!(*taper, 0.0),
        k => panic!("{k:?}"),
    }
}

#[test]
fn an_old_file_with_the_new_field_is_refused() {
    let (d, _) = document(10.0);
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 32.into();
    assert!(
        matches!(load_err(&v), ProjectError::Corrupt { .. }),
        "{:?}",
        load_err(&v)
    );
}

#[test]
fn a_non_finite_angle_is_refused() {
    let (d, _) = document(10.0);
    let text = encode_version(&d.snapshot()).unwrap();
    assert!(text.contains("\"verjuengung\": 10.0"), "{text}");
    for bad in ["1e999", "null", "\"x\""] {
        let broken = text.replace("\"verjuengung\": 10.0", &format!("\"verjuengung\":{bad}"));
        assert!(decode_version(&broken, "x.json").is_err(), "{bad}");
    }
}

// ---- Task 6, Nachtrag aus der Review: echte alte Dateien ----------------------------------

/// Eine echte Datei mit Format 1 und Extrusionen (nicht aus einer Rundreise): Jede Extrusion
/// liest den Winkel 0, und die Datei wird bytegleich im alten Format geschrieben.
#[test]
fn an_old_real_file_reads_taper_zero() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/format1_profile_numbers.json");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let text = text.trim_end_matches('\n');
    assert!(format_of(text) < 33);
    let snap = decode_version(text, "x.json").unwrap();
    let mut extrusions = 0;
    for f in &snap.features {
        if let FeatureKind::Extrude { taper, .. } = &f.kind {
            assert_eq!(*taper, 0.0, "{}", f.name);
            extrusions += 1;
        }
    }
    assert!(extrusions >= 2, "zu wenige Extrusionen: {extrusions}");
    assert_eq!(encode_version(&snap).unwrap(), text);
}

/// Eine Formel auf `verjuengung` in einer Datei vor Format 33 ist kein gültiger Stand.
#[test]
fn a_taper_formula_in_an_old_file_is_refused() {
    let (mut d, e) = document(0.0);
    d.update_with_formulas(e, |_| {}, [(FieldKey::Verjuengung, "0".to_string())].into())
        .unwrap();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    assert_eq!(v["format"], 33);
    // Mit Format 33 liest die Datei.
    assert!(decode_version(&v.to_string(), "x.json").is_ok());
    v["format"] = 32.into();
    let err = load_err(&v);
    assert!(matches!(err, ProjectError::Corrupt { .. }), "{err:?}");
    assert!(
        err.to_string().contains("33"),
        "die Meldung nennt das Format: {err}"
    );
}

// ---- Task 8: Verbund-Körper (`AnleitungDto::Verbund`) --------------------------------------

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1)),
        holes: vec![],
    }
}

fn circle(cx: f64, cy: f64, r: f64) -> Profile {
    Profile {
        outer: ProfileLoop::circle(DVec2::new(cx, cy), r),
        holes: vec![],
    }
}

fn at_z(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

fn shape_step(key: &str, op: StepOp, shape: Shape, copies: Copies) -> Step {
    Step::Shape(ShapeStep {
        key: key.into(),
        op,
        shape,
        copies,
    })
}

fn extrude(frame: Frame, profile: Profile, depth: f64, direction: Direction, taper: f64) -> Shape {
    Shape::Extrude {
        frame,
        profile,
        depth,
        direction,
        taper_deg: taper,
    }
}

fn pick(key: &str, instance: Option<u32>, face: FaceKind) -> FacePick {
    FacePick {
        key: key.into(),
        instance,
        face,
    }
}

/// Ein Verbund mit jeder Fallart der Datei: alle Verknüpfungen, beide Formen, alle Richtungen,
/// Verjüngung 0 und ≠ 0, Profil mit Loch und Bogen, alle Kopienarten, Verrunden und Fase,
/// jede Flächenart, mit und ohne Kopie-Nummer. Er muss nicht baubar sein.
fn all_cases() -> CompoundRecipe {
    let mut holed = rect(0.0, 0.0, 30.0, 20.0);
    holed
        .holes
        .push(ProfileLoop::circle(DVec2::new(15.0, 10.0), 3.0));
    let tilted = Frame {
        origin: DVec3::new(1.5, -2.25, 3.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    CompoundRecipe {
        steps: vec![
            shape_step(
                "korpus",
                StepOp::New,
                extrude(Frame::WORLD, holed, 10.0, Direction::OneSide, 0.0),
                Copies::Once,
            ),
            shape_step(
                "rippe",
                StepOp::Join,
                extrude(
                    at_z(10.0),
                    rect(2.0, 2.0, 4.0, 18.0),
                    3.0,
                    Direction::Symmetric,
                    -7.25,
                ),
                Copies::Grid {
                    count1: 3,
                    count2: 2,
                    step1: 8.5,
                    step2: 0.5,
                },
            ),
            shape_step(
                "magnete",
                StepOp::Cut,
                extrude(
                    Frame::WORLD,
                    circle(5.0, 5.0, 3.0),
                    2.4,
                    Direction::Reverse,
                    12.5,
                ),
                Copies::At(vec![
                    DVec3::ZERO,
                    DVec3::new(20.0, 0.0, 0.0),
                    DVec3::new(20.0, 10.0, -0.125),
                ]),
            ),
            shape_step(
                "dreh",
                StepOp::Intersect,
                Shape::Revolve {
                    frame: tilted,
                    profile: rect(0.0, 0.0, 40.0, 25.0),
                    axis: (DVec2::new(0.0, -1.0), DVec2::new(0.0, 1.0)),
                    angle_deg: 270.0,
                },
                Copies::Once,
            ),
            Step::Fillet(BlendStep {
                key: "rund".into(),
                edges: vec![
                    EdgePick {
                        a: pick("korpus", None, FaceKind::Top),
                        b: pick("korpus", None, FaceKind::AllSides),
                    },
                    EdgePick {
                        a: pick("rippe", Some(2), FaceKind::Side(3)),
                        b: pick("korpus", None, FaceKind::Bottom),
                    },
                ],
                size: 0.75,
            }),
            Step::Chamfer(BlendStep {
                key: "fase_1".into(),
                edges: vec![EdgePick {
                    a: pick("korpus", None, FaceKind::HoleSide(1, 4)),
                    b: pick("magnete", Some(3), FaceKind::Any),
                }],
                size: 0.25,
            }),
        ],
    }
}

fn compound_body(r: CompoundRecipe) -> PluginBody {
    PluginBody {
        owner: "dev.example.verbund".into(),
        owner_name: "Beispiel-Verbund".into(),
        recipe: PluginRecipe::Compound(r),
        color: Some(0x10_20_30_ff),
        folder: Some("Behälter".into()),
        note: None,
        user_set: UserSet {
            name: false,
            color: true,
            folder: false,
            note: false,
        },
        params: Arc::from(&b"{\"n\":2}"[..]),
        user_pose: None,
    }
}

/// Stand mit einem Verbund-Körper (Kennung 1).
fn compound_snapshot(r: CompoundRecipe, suppressed: bool) -> Snapshot {
    let mut s = Document::new().snapshot();
    s.features = vec![SnapshotFeature {
        id: FeatureId(1),
        name: "Verbund".into(),
        suppressed,
        kind: FeatureKind::PluginBody(Box::new(compound_body(r))),
        formulas: Default::default(),
    }];
    s.marker = 1;
    s.next_id = 2;
    s
}

fn recipe_of(s: &Snapshot) -> &CompoundRecipe {
    match &s.features[0].kind {
        FeatureKind::PluginBody(b) => match &b.recipe {
            PluginRecipe::Compound(r) => r,
            r => panic!("{r:?}"),
        },
        k => panic!("{k:?}"),
    }
}

/// Die Anleitung des ersten Features in der Datei (JSON).
fn anleitung(v: &Value) -> &Value {
    &v["features"][0]["art"]["anleitung"]
}

fn expect_corrupt(v: &Value, what: &str) -> String {
    match decode_version(&v.to_string(), "x.json") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        other => panic!("{what}: {other:?}"),
    }
}

#[test]
fn a_compound_round_trips_every_case() {
    let snap = compound_snapshot(all_cases(), false);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 33);
    let v = value(&text);
    let a = anleitung(&v);
    assert_eq!(a["typ"], "verbund");
    let schritte = a["schritte"].as_array().unwrap();
    assert_eq!(schritte.len(), 6);
    // Deutsche Feldnamen, wie bei den übrigen DTOs.
    assert_eq!(schritte[0]["typ"], "form");
    assert_eq!(schritte[0]["schluessel"], "korpus");
    assert_eq!(schritte[0]["op"], "neu");
    assert_eq!(schritte[0]["form"]["typ"], "extrudieren");
    assert_eq!(schritte[0]["form"]["richtung"], "einseitig");
    assert_eq!(schritte[0]["kopien"], json!({"typ": "einmal"}));
    // Verjüngung 0 steht nicht in der Datei, ≠ 0 schon.
    assert!(schritte[0]["form"].get("verjuengung").is_none(), "{text}");
    assert_eq!(schritte[1]["op"], "verbinden");
    assert_eq!(schritte[1]["form"]["verjuengung"], -7.25);
    assert_eq!(schritte[1]["form"]["richtung"], "symmetrisch");
    assert_eq!(
        schritte[1]["kopien"],
        json!({"typ": "raster", "anzahl1": 3, "anzahl2": 2, "abstand1": 8.5, "abstand2": 0.5})
    );
    assert_eq!(schritte[2]["op"], "ausschneiden");
    assert_eq!(schritte[2]["form"]["richtung"], "umgekehrt");
    assert_eq!(schritte[2]["kopien"]["typ"], "an");
    assert_eq!(schritte[3]["op"], "schnittmenge");
    assert_eq!(schritte[3]["form"]["typ"], "drehen");
    assert_eq!(schritte[4]["typ"], "verrunden");
    assert_eq!(schritte[4]["groesse"], 0.75);
    assert_eq!(
        schritte[4]["kanten"][0]["a"],
        json!({"schluessel": "korpus", "flaeche": {"typ": "deckel"}})
    );
    assert_eq!(
        schritte[4]["kanten"][1]["a"],
        json!({"schluessel": "rippe", "kopie": 2, "flaeche": {"typ": "wand", "nr": 3}})
    );
    assert_eq!(
        schritte[4]["kanten"][0]["b"]["flaeche"]["typ"],
        "alle_waende"
    );
    assert_eq!(schritte[4]["kanten"][1]["b"]["flaeche"]["typ"], "boden");
    assert_eq!(schritte[5]["typ"], "fase");
    assert_eq!(
        schritte[5]["kanten"][0]["a"]["flaeche"],
        json!({"typ": "loch_wand", "loch": 1, "wand": 4})
    );
    assert_eq!(schritte[5]["kanten"][0]["b"]["flaeche"]["typ"], "beliebig");
    // Zurück: dieselbe Anleitung, dieselben Bytes.
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(recipe_of(&back), &all_cases());
    assert_eq!(back.features, snap.features);
    assert_eq!(encode_version(&back).unwrap(), text);
}

/// Behälter: Korpus 84 × 42 × 20, Innenraum mit Verjüngung ausgeschnitten, vier Magnetlöcher im
/// Raster, Fase an den oberen Außenkanten und Rundung an den unteren.
fn container() -> CompoundRecipe {
    CompoundRecipe {
        steps: vec![
            shape_step(
                "korpus",
                StepOp::New,
                extrude(
                    Frame::WORLD,
                    rect(0.0, 0.0, 84.0, 42.0),
                    20.0,
                    Direction::OneSide,
                    0.0,
                ),
                Copies::Once,
            ),
            shape_step(
                "innen",
                StepOp::Cut,
                extrude(
                    at_z(20.0),
                    rect(10.0, 10.0, 74.0, 32.0),
                    15.0,
                    Direction::Reverse,
                    -2.0,
                ),
                Copies::Once,
            ),
            shape_step(
                "magnete",
                StepOp::Cut,
                extrude(
                    Frame::WORLD,
                    circle(5.0, 5.0, 3.0),
                    2.4,
                    Direction::OneSide,
                    0.0,
                ),
                Copies::Grid {
                    count1: 2,
                    count2: 2,
                    step1: 74.0,
                    step2: 32.0,
                },
            ),
            Step::Chamfer(BlendStep {
                key: "fase".into(),
                edges: vec![EdgePick {
                    a: pick("korpus", None, FaceKind::Top),
                    b: pick("korpus", None, FaceKind::AllSides),
                }],
                size: 1.0,
            }),
        ],
    }
}

fn roles(s: &Solid) -> BTreeSet<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect()
}

fn built(s: Snapshot) -> (Document, Solid) {
    let mut d = Document::from_snapshot(s, 0.01).unwrap();
    d.recompute();
    let f = d.feature(FeatureId(1)).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    let body = d
        .body(BodyRef {
            feature: FeatureId(1),
            index: 0,
        })
        .unwrap()
        .clone();
    (d, body)
}

#[test]
fn a_compound_from_the_file_builds_the_same_body_and_roles() {
    let snap = compound_snapshot(container(), false);
    let (_, before) = built(snap.clone());
    let text = encode_version(&snap).unwrap();
    let (_, after) = built(decode_version(&text, "x.json").unwrap());
    assert_eq!(roles(&before), roles(&after));
    assert!(
        roles(&after).contains("korpus/Deckel"),
        "{:?}",
        roles(&after)
    );
    assert!(
        roles(&after).contains("magnete#4/Wand 1"),
        "{:?}",
        roles(&after)
    );
    assert_eq!(before.faces.len(), after.faces.len());
    assert_eq!(before.edges.len(), after.edges.len());
    assert_eq!(before.vertices.len(), after.vertices.len());
}

#[test]
fn a_document_with_a_compound_is_format_33() {
    // Ohne jede Verjüngung, auch unterdrückt: Die Anleitung muss in der Datei stehen.
    let mut r = container();
    if let Step::Shape(ShapeStep {
        shape: Shape::Extrude { taper_deg, .. },
        ..
    }) = &mut r.steps[1]
    {
        *taper_deg = 0.0;
    }
    for suppressed in [false, true] {
        let snap = compound_snapshot(r.clone(), suppressed);
        assert_eq!(required_format(&snap), 33);
        let text = encode_version(&snap).unwrap();
        assert_eq!(format_of(&text), 33);
        assert!(!text.contains("verjuengung"), "{text}");
    }
}

/// Review Focus 5: Dateien mit einem Plug-in-Körper aus 1.0 (Format 26–31, geschrieben mit dem
/// Stand vor Task 8) laden und werden bytegleich in ihrem Format geschrieben.
#[test]
fn old_files_with_a_1_0_plugin_body_stay_byte_identical() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures_plugin_1_0");
    let mut seen = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for p in files {
        let name = p.display().to_string();
        let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            snap.features
                .iter()
                .any(|f| matches!(&f.kind, FeatureKind::PluginBody(b)
                    if matches!(b.recipe, PluginRecipe::Extrude { .. }))),
            "{name}"
        );
        assert_eq!(u64::from(required_format(&snap)), format_of(text), "{name}");
        let back = encode_version(&snap).unwrap();
        assert_eq!(back, text, "{name}");
        seen.push(format_of(text));
    }
    assert_eq!(seen, vec![26, 27, 28, 29, 30, 31]);
}

/// Ein Verbund in einer Datei vor Format 33 ist kein gültiger Stand; eine Datei mit einer
/// höheren Nummer als dieses Programm kennt, lehnt es ab (wie ein Programm mit 32 die 33).
#[test]
fn a_compound_needs_format_33_and_newer_files_are_refused() {
    let mut v = value(&encode_version(&compound_snapshot(all_cases(), false)).unwrap());
    v["format"] = 32.into();
    let msg = expect_corrupt(&v, "Verbund in 32");
    assert!(msg.contains("33"), "{msg}");
    v["format"] = (FORMAT_VERSION + 1).into();
    assert!(
        decode_version(&v.to_string(), "x.json").is_err(),
        "neuere Datei"
    );
}

/// Eine manipulierte Datei bekommt dieselben Grenzen wie der Plug-in-Weg, bevor etwas gebaut
/// wird: Aufbau, Zahlenbereich, geschlossene Konturen und Punkte über alle Schritte.
#[test]
fn a_broken_compound_in_the_file_is_refused() {
    let good = value(&encode_version(&compound_snapshot(all_cases(), false)).unwrap());
    let schritte =
        |v: &mut Value| -> Vec<Value> { anleitung(v)["schritte"].as_array().unwrap().clone() };
    let set = |v: &mut Value, s: Vec<Value>| {
        v["features"][0]["art"]["anleitung"]["schritte"] = json!(s);
    };

    // Unbekannte Verknüpfung, Richtung und Flächenart
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["op"] = json!("kleben");
    assert!(expect_corrupt(&v, "op").contains("kleben"));
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["form"]["richtung"] = json!("quer");
    assert!(expect_corrupt(&v, "Richtung").contains("quer"));
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][4]["kanten"][0]["a"]["flaeche"] =
        json!({"typ": "dach"});
    assert!(decode_version(&v.to_string(), "x.json").is_err());

    // Leere Anleitung
    let mut v = good.clone();
    set(&mut v, vec![]);
    expect_corrupt(&v, "leer");

    // Aufbau: ein zweites `neu`, doppelter und ungültiger Schlüssel (Schritt n und Schlüssel)
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][2]["op"] = json!("neu");
    let msg = expect_corrupt(&v, "zweites neu");
    assert!(msg.contains('3') && msg.contains("magnete"), "{msg}");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][2]["schluessel"] = json!("korpus");
    expect_corrupt(&v, "doppelter Schlüssel");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][2]["schluessel"] = json!("Groß");
    expect_corrupt(&v, "Schlüssel");

    // Zahlen: außerhalb des Bereichs, Verjüngung ≥ 89°, Größe zu klein
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["form"]["tiefe"] = json!(1e300);
    expect_corrupt(&v, "Tiefe");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][2]["kopien"]["punkte"][1] =
        json!([1e300, 0.0, 0.0]);
    expect_corrupt(&v, "Kopie");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["form"]["verjuengung"] = json!(89.0);
    expect_corrupt(&v, "Verjüngung");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][4]["groesse"] = json!(0.0);
    expect_corrupt(&v, "Größe");

    // Kopien: zu viele über alle Schritte, Raster mit 0
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["kopien"]["anzahl1"] = json!(10_000);
    expect_corrupt(&v, "zu viele Kopien");
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["kopien"]["anzahl2"] = json!(0);
    expect_corrupt(&v, "Raster 0");

    // Zu viele Kantenwahlen in einem Schritt
    let mut v = good.clone();
    let kante = anleitung(&v)["schritte"][4]["kanten"][0].clone();
    v["features"][0]["art"]["anleitung"]["schritte"][4]["kanten"] =
        json!(vec![kante; planora_compound::MAX_EDGE_PICKS + 1]);
    expect_corrupt(&v, "Kantenwahlen");

    // Zu viele Schritte
    let mut v = good.clone();
    let mut s = schritte(&mut v);
    let rippe = s[1].clone();
    for i in 0..planora_compound::MAX_STEPS {
        let mut r = rippe.clone();
        r["schluessel"] = json!(format!("r{i}"));
        r["kopien"] = json!({"typ": "einmal"});
        s.push(r);
    }
    set(&mut v, s);
    expect_corrupt(&v, "zu viele Schritte");

    // Offene Kontur in Schritt 2
    let mut v = good.clone();
    v["features"][0]["art"]["anleitung"]["schritte"][1]["form"]["profil"]["aussen"]["segmente"]
        .as_array_mut()
        .unwrap()
        .pop();
    let msg = expect_corrupt(&v, "offen");
    assert!(msg.contains("rippe"), "{msg}");

    // Punkte über alle Schritte: jeder Schritt für sich unter der Grenze, zusammen darüber.
    let mut v = good.clone();
    // Je Schritt MAX/2 + 4 Punkte (Linie zählt 2).
    let half: Vec<Value> = (0..MAX_PROFILE_POINTS / 8 + 1)
        .flat_map(|_| {
            [
                json!({"typ": "linie", "bis": [1.0, 1.0]}),
                json!({"typ": "linie", "bis": [0.0, 0.0]}),
            ]
        })
        .collect();
    for i in [0, 1] {
        v["features"][0]["art"]["anleitung"]["schritte"][i]["form"]["profil"] = json!({
            "aussen": {"start": [0.0, 0.0], "segmente": half.clone()}
        });
    }
    let msg = expect_corrupt(&v, "Punkte");
    assert!(msg.contains(&MAX_PROFILE_POINTS.to_string()), "{msg}");
}
