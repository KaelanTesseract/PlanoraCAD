//! Dateiformat 26 (Plug-ins Etappe 6, Task 4): Körper von Plug-ins samt Anleitung, Eigenschaften
//! und `params` in der Versionsdatei. Format 26 nur mit Plug-in-Körper (auch unterdrückt), alle
//! anderen Dateien bleiben bytegleich; kaputte Körper melden einen Lesefehler mit Text.

use planora_exchange::ExchangeMesh;
use planora_feature::plugin_bodies::MAX_NAME_CHARS;
use planora_feature::{
    Document, ExtrudeDirection, FeatureId, FeatureKind, MAX_PARAMS_BYTES, MAX_PROFILE_POINTS,
    MeshId, PluginBody, PluginRecipe, Snapshot, SnapshotFeature, StepShape, StepShapeId, UserPose,
    UserSet,
};
use planora_kernel::{Profile, ProfileLoop, Segment};
use planora_math::{DQuat, DVec2, DVec3, Frame};
use planora_project::{
    FORMAT_VERSION, ProjectError, base64, decode_version, encode_version, required_format,
};
use serde_json::{Value, json};
use std::f64::consts::FRAC_1_SQRT_2;
use std::sync::Arc;

fn format_of(text: &str) -> u64 {
    let v: Value = serde_json::from_str(text).unwrap();
    v["format"].as_u64().unwrap()
}

// ---- Bausteine ----------------------------------------------------------------------------

/// Quadrat mit Bogen-Ecke und rundem Loch: deckt Linie, Bogen und Loch ab.
fn profile() -> Profile {
    Profile {
        outer: ProfileLoop {
            start: DVec2::new(0.0, 0.0),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(20.0, 0.0),
                },
                Segment::Line {
                    to: DVec2::new(20.0, 10.0),
                },
                Segment::Arc {
                    center: DVec2::new(10.0, 10.0),
                    sweep: std::f64::consts::PI,
                },
                Segment::Line {
                    to: DVec2::new(0.0, 0.0),
                },
            ],
        },
        holes: vec![ProfileLoop::circle(DVec2::new(10.0, 5.0), 2.0)],
    }
}

fn frame() -> Frame {
    Frame {
        origin: DVec3::new(1.5, -2.25, 3.0),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

fn body(recipe: PluginRecipe) -> PluginBody {
    PluginBody {
        owner: "dev.example.plug".into(),
        owner_name: "Beispiel-Plug-in".into(),
        recipe,
        color: Some(0x11_22_33_ff),
        folder: Some("Ordner".into()),
        note: Some("Bemerkung".into()),
        user_set: UserSet {
            name: true,
            color: false,
            folder: true,
            note: true,
        },
        params: Arc::from(&b"{\"a\":[1,2,3]}"[..]),
        user_pose: None,
    }
}

fn feature(id: u64, name: &str, suppressed: bool, kind: PluginBody) -> SnapshotFeature {
    SnapshotFeature {
        id: FeatureId(id),
        name: name.into(),
        suppressed,
        kind: FeatureKind::PluginBody(Box::new(kind)),
        formulas: Default::default(),
        body_keys: Vec::new(),
    }
}

/// Minimaler STEP-Text mit gültigem Kopf (die Form wird erst beim Rechnen gebaut).
fn step_text() -> String {
    "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('x'),'2;1');\n\
     FILE_NAME('x.step','2026-11-29T00:00:00',(''),(''),'t','t','');\n\
     FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\nENDSEC;\n\
     END-ISO-10303-21;\n"
        .to_string()
}

fn shape() -> Arc<StepShape> {
    Arc::new(StepShape::new(step_text(), 0.0005).unwrap())
}

fn mesh() -> Arc<ExchangeMesh> {
    Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    })
}

fn rot() -> DQuat {
    DQuat::from_xyzw(0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2)
}

/// Vier Körper, je eine Anleitung; Form 1 und Netz 1 in den Tabellen.
fn snapshot_with_all() -> Snapshot {
    let mut s = Document::new().snapshot();
    s.features = vec![
        feature(
            1,
            "Extrusion",
            false,
            body(PluginRecipe::Extrude {
                frame: frame(),
                profile: profile(),
                depth: 7.5,
                direction: ExtrudeDirection::Symmetric,
            }),
        ),
        feature(
            2,
            "Drehteil",
            false,
            body(PluginRecipe::Revolve {
                frame: frame(),
                profile: profile(),
                axis: (DVec2::new(0.0, -1.0), DVec2::new(0.0, 1.0)),
                angle_deg: 270.0,
            }),
        ),
        feature(
            3,
            "Importiert",
            false,
            body(PluginRecipe::Step {
                shape: StepShapeId(1),
                rotation: rot(),
                offset: DVec3::new(5.0, 6.0, 7.0),
            }),
        ),
        feature(
            4,
            "Netz",
            true,
            body(PluginRecipe::Mesh {
                mesh: MeshId(1),
                rotation: rot(),
                offset: DVec3::new(-1.0, 0.5, 2.0),
            }),
        ),
    ];
    s.next_id = 5;
    s.step_shapes.insert(StepShapeId(1), shape());
    s.meshes.insert(MeshId(1), mesh());
    s
}

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn load_err(v: &Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

// ---- Tests --------------------------------------------------------------------------------

/// Jede vorhandene Testdatei lädt, wird mit derselben Formatnummer (unter 26) und Byte für Byte
/// wieder geschrieben.
#[test]
fn alte_dateien_bleiben_bytegleich() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut count = 0;
    for dir in [
        "data",
        "fixtures",
        "fixtures_format18",
        "fixtures_format21",
        "fixtures_format22",
        "fixtures_old_smooth",
    ] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        let mut files: Vec<_> = entries
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for p in files {
            let name = p.display().to_string();
            let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            let text = text.trim_end_matches('\n');
            let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
            let back = encode_version(&snap).unwrap();
            assert!(format_of(&back) < 26, "{name}");
            assert_eq!(format_of(&back), format_of(text), "{name}");
            assert_eq!(back, text, "{name}");
            count += 1;
        }
    }
    assert!(count >= 12, "zu wenige Musterdateien: {count}");
}

#[test]
fn format_26_nur_mit_plugin_koerper() {
    assert_eq!(FORMAT_VERSION, 36);
    // Ohne Plug-in-Körper bleibt es bei dem, was die Inhalte verlangen (unter 26).
    let empty = Document::new().snapshot();
    assert_eq!(required_format(&empty), 1);
    let mut doc = Document::new();
    doc.add_feature(
        "Quader",
        FeatureKind::Box {
            size: DVec3::new(1.0, 2.0, 3.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap();
    let plain = doc.snapshot();
    assert!(required_format(&plain) < 26);
    assert_eq!(format_of(&encode_version(&plain).unwrap()), 1);

    // Mit Plug-in-Körper: 26, auch unterdrückt.
    let mut s = snapshot_with_all();
    assert_eq!(required_format(&s), 26);
    assert_eq!(format_of(&encode_version(&s).unwrap()), 26);
    s.features.truncate(1);
    s.features[0].suppressed = true;
    assert_eq!(required_format(&s), 26);
    assert_eq!(format_of(&encode_version(&s).unwrap()), 26);

    // Eine Datei mit Format unter 26 darf keinen Plug-in-Körper enthalten.
    let mut v = value(&encode_version(&snapshot_with_all()).unwrap());
    v["format"] = json!(25);
    let msg = load_err(&v).to_string();
    assert!(msg.contains("26"), "{msg}");
}

#[test]
fn plugin_koerper_rundreise() {
    let s = snapshot_with_all();
    let text = encode_version(&s).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features.len(), 4);
    for (a, b) in s.features.iter().zip(&back.features) {
        assert_eq!(a, b, "Feature {} nach der Rundreise anders", a.name);
    }
    // params, Flags und Eigenschaften im Einzelnen
    for f in &back.features {
        let FeatureKind::PluginBody(b) = &f.kind else {
            panic!("kein Plug-in-Körper");
        };
        assert_eq!(&*b.params, &b"{\"a\":[1,2,3]}"[..]);
        assert_eq!(
            b.user_set,
            UserSet {
                name: true,
                color: false,
                folder: true,
                note: true
            }
        );
        assert_eq!(b.color, Some(0x11_22_33_ff));
        assert_eq!(b.folder.as_deref(), Some("Ordner"));
        assert_eq!(b.note.as_deref(), Some("Bemerkung"));
        assert_eq!(b.owner, "dev.example.plug");
        assert_eq!(b.owner_name, "Beispiel-Plug-in");
    }
    assert!(back.features[3].suppressed);
    assert!(back.step_shapes.contains_key(&StepShapeId(1)));
    assert!(back.meshes.contains_key(&MeshId(1)));
    // Wieder schreiben ergibt dieselben Bytes.
    assert_eq!(encode_version(&back).unwrap(), text);
    // Fehlende Flags und Felder: `vom_nutzer` fehlt, wenn nichts gesetzt ist.
    let mut plain = snapshot_with_all();
    for f in &mut plain.features {
        if let FeatureKind::PluginBody(b) = &mut f.kind {
            b.user_set = UserSet::default();
            b.color = None;
            b.folder = None;
            b.note = None;
        }
    }
    let v = value(&encode_version(&plain).unwrap());
    let art = &v["features"][0]["art"];
    assert!(art.get("vom_nutzer").is_none());
    assert!(art.get("farbe").is_none());
    let again = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(again.features, plain.features);
}

#[test]
fn geteilte_step_form_einmal_in_der_datei() {
    let mut s = Document::new().snapshot();
    let shared = shape();
    for (id, fid) in [(1u64, 10u64), (2, 11)] {
        s.step_shapes.insert(StepShapeId(id), shared.clone());
        s.features.push(feature(
            fid,
            &format!("Körper {fid}"),
            false,
            body(PluginRecipe::Step {
                shape: StepShapeId(id),
                rotation: DQuat::IDENTITY,
                offset: DVec3::new(id as f64, 0.0, 0.0),
            }),
        ));
    }
    s.next_id = 12;
    let text = encode_version(&s).unwrap();
    let v = value(&text);
    assert_eq!(v["step_formen"].as_array().unwrap().len(), 1);
    // Beide Körper zeigen auf die eine Form.
    assert_eq!(v["features"][0]["art"]["anleitung"]["form"], json!(1));
    assert_eq!(v["features"][1]["art"]["anleitung"]["form"], json!(1));
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.step_shapes.len(), 1);
    for f in &back.features {
        assert_eq!(f.kind.step_shape_ref(), Some(StepShapeId(1)));
    }
}

/// Review-Schwerpunkt: Kaputte Plug-in-Körper in der Datei geben einen Lesefehler mit Text, nie
/// eine Panik.
#[test]
fn kaputter_plugin_koerper_in_datei() {
    let good = encode_version(&snapshot_with_all()).unwrap();
    let expect_corrupt = |v: &Value, what: &str| -> String {
        let e = load_err(v);
        assert!(matches!(e, ProjectError::Corrupt { .. }), "{what}: {e:?}");
        let msg = e.to_string();
        assert!(!msg.trim().is_empty(), "{what}");
        msg
    };
    // Die unveränderte Datei lädt.
    assert!(decode_version(&good, "x.json").is_ok());

    // params genau 1 MiB lädt, 1 MiB + 1 nicht.
    let mut v = value(&good);
    v["features"][0]["art"]["params"] = json!(base64::encode(&vec![7u8; MAX_PARAMS_BYTES]));
    let ok = decode_version(&v.to_string(), "x.json").unwrap();
    let FeatureKind::PluginBody(b) = &ok.features[0].kind else {
        panic!()
    };
    assert_eq!(b.params.len(), MAX_PARAMS_BYTES);
    v["features"][0]["art"]["params"] = json!(base64::encode(&vec![7u8; MAX_PARAMS_BYTES + 1]));
    let msg = expect_corrupt(&v, "params zu groß");
    assert!(msg.contains("Extrusion"), "{msg}");
    assert!(msg.contains(&MAX_PARAMS_BYTES.to_string()), "{msg}");

    // params ist kein Base64
    let mut v = value(&good);
    v["features"][0]["art"]["params"] = json!("!!!kein base64");
    expect_corrupt(&v, "params kaputt");

    // Name mit 201 Zeichen (Umlaute zählen als je ein Zeichen)
    let mut v = value(&good);
    v["features"][0]["name"] = json!("ä".repeat(MAX_NAME_CHARS + 1));
    let msg = expect_corrupt(&v, "Name zu lang");
    assert!(msg.contains(&MAX_NAME_CHARS.to_string()), "{msg}");
    // 200 Zeichen sind noch erlaubt.
    v["features"][0]["name"] = json!("ä".repeat(MAX_NAME_CHARS));
    assert!(decode_version(&v.to_string(), "x.json").is_ok());

    // Verweis auf fehlende STEP-Form
    let mut v = value(&good);
    v["features"][2]["art"]["anleitung"]["form"] = json!(99);
    let msg = expect_corrupt(&v, "Form fehlt");
    assert!(msg.contains("99") && msg.contains("Importiert"), "{msg}");

    // Verweis auf fehlendes Netz
    let mut v = value(&good);
    v["features"][3]["art"]["anleitung"]["netz"] = json!(77);
    let msg = expect_corrupt(&v, "Netz fehlt");
    assert!(msg.contains("77") && msg.contains("Netz"), "{msg}");

    // Unbekannte Anleitung
    let mut v = value(&good);
    v["features"][0]["art"]["anleitung"] = json!({"typ": "schwingen", "x": 1});
    expect_corrupt(&v, "Anleitung unbekannt");

    // Unbekannte Richtung
    let mut v = value(&good);
    v["features"][0]["art"]["anleitung"]["richtung"] = json!("quer");
    let msg = expect_corrupt(&v, "Richtung");
    assert!(msg.contains("quer"), "{msg}");

    // Zu viele Profilpunkte (Linie zählt 2): mehr als MAX_PROFILE_POINTS
    let mut v = value(&good);
    let lines: Vec<Value> = (0..MAX_PROFILE_POINTS / 2 + 1)
        .map(|_| json!({"typ": "linie", "bis": [1.0, 1.0]}))
        .collect();
    v["features"][0]["art"]["anleitung"]["profil"]["aussen"]["segmente"] = json!(lines);
    let msg = expect_corrupt(&v, "Profil zu groß");
    assert!(msg.contains(&MAX_PROFILE_POINTS.to_string()), "{msg}");

    // Nicht endliche oder ungeheure Zahl in der Anleitung
    let mut v = value(&good);
    v["features"][0]["art"]["anleitung"]["tiefe"] = json!(1e300);
    expect_corrupt(&v, "Tiefe");

    // Besitzer fehlt
    let mut v = value(&good);
    v["features"][0]["art"]["besitzer"] = json!("  ");
    expect_corrupt(&v, "Besitzer leer");

    // Ordner und Bemerkung zu lang
    let mut v = value(&good);
    v["features"][0]["art"]["ordner"] = json!("o".repeat(201));
    expect_corrupt(&v, "Ordner");
    let mut v = value(&good);
    v["features"][0]["art"]["bemerkung"] = json!("b".repeat(1001));
    expect_corrupt(&v, "Bemerkung");
}

#[test]
fn freiform_im_profil_laesst_sich_nicht_speichern() {
    use planora_math::nurbs::NurbsCurve;
    let curve = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(5.0, 5.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
        ],
        vec![1.0, 1.0, 1.0],
    );
    let curve = curve.expect("Freiformkurve baubar");
    let mut s = Document::new().snapshot();
    s.features.push(feature(
        1,
        "Frei",
        false,
        body(PluginRecipe::Extrude {
            frame: frame(),
            profile: Profile {
                outer: ProfileLoop {
                    start: DVec2::ZERO,
                    segments: vec![Segment::Nurbs {
                        curve: Arc::new(curve),
                    }],
                },
                holes: vec![],
            },
            depth: 1.0,
            direction: ExtrudeDirection::OneSide,
        }),
    ));
    s.next_id = 2;
    let e = encode_version(&s).unwrap_err();
    assert!(matches!(e, ProjectError::Invalid(_)), "{e:?}");
    assert!(e.to_string().contains("Freiform"), "{e}");
}

/// Alles, was das Programm schreiben darf, lässt sich auch wieder öffnen: Grenzen werden auf
/// jedem Änderungsweg erzwungen (Name 200, Ordner 200, Bemerkung 1000, Zahlen im Bereich).
#[test]
fn grenzen_auf_jedem_weg_speichern_und_wieder_lesen() {
    use planora_feature::{NewPluginBody, NewRecipe, PluginBodyOp};
    let new_body = |frame: Frame| NewPluginBody {
        recipe: NewRecipe::Extrude {
            frame,
            profile: profile(),
            depth: 5.0,
            direction: ExtrudeDirection::OneSide,
        },
        color: None,
        folder: None,
        note: None,
        params: Arc::from(&b"{}"[..]),
        probe: None,
    };
    let mut d = Document::new();
    let id = FeatureId(d.next_id());
    let op = PluginBodyOp::Insert {
        id,
        name: "n".repeat(MAX_NAME_CHARS),
        body: new_body(Frame::WORLD),
    };
    d.apply_plugin_bodies("p", &"B".repeat(500), vec![op])
        .unwrap();
    // Name: 200 geht, 201 wird abgelehnt und ändert nichts.
    d.rename(id, "m".repeat(MAX_NAME_CHARS)).unwrap();
    assert!(d.rename(id, "m".repeat(MAX_NAME_CHARS + 1)).is_err());
    assert_eq!(d.feature(id).unwrap().name, "m".repeat(MAX_NAME_CHARS));
    // Ordner 200 und Bemerkung 1000 gehen, mehr nicht.
    d.set_plugin_body_look(id, None, Some("o".repeat(200)), Some("b".repeat(1000)))
        .unwrap();
    assert!(
        d.set_plugin_body_look(id, None, Some("o".repeat(201)), None)
            .is_err()
    );
    assert!(
        d.set_plugin_body_look(id, None, None, Some("b".repeat(1001)))
            .is_err()
    );
    // Die Dokumentzahl liegt hinter dem Bereich: abgelehnt, nichts angelegt.
    let far = Frame {
        origin: DVec3::new(1e9, 0.0, 0.0),
        ..Frame::WORLD
    };
    let id2 = FeatureId(d.next_id());
    let op = PluginBodyOp::Insert {
        id: id2,
        name: "weit".into(),
        body: new_body(far),
    };
    assert!(d.apply_plugin_bodies("p", "B", vec![op]).is_err());
    assert!(d.feature(id2).is_none());
    // Speichern und wieder lesen
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let FeatureKind::PluginBody(b) = &back.features[0].kind else {
        panic!()
    };
    assert_eq!(back.features[0].name, "m".repeat(MAX_NAME_CHARS));
    assert_eq!(b.owner_name.chars().count(), 500);
    assert_eq!(b.folder.as_deref(), Some("o".repeat(200).as_str()));
    assert_eq!(b.note.as_deref().map(str::len), Some(1000));
}

/// Ruling 20: Die Lage, in die der Nutzer einen Plug-in-Netzkörper verschoben hat, steht als
/// `nutzer_lage` in der Datei und kommt gleich zurück; ohne sie fehlt das Feld ganz.
#[test]
fn nutzerlage_rundreise() {
    let mut s = snapshot_with_all();
    let pose = UserPose {
        offset: DVec3::new(12.5, -3.0, 0.25),
        rotation: rot(),
    };
    let FeatureKind::PluginBody(b) = &mut s.features[3].kind else {
        panic!("kein Plug-in-Körper");
    };
    b.user_pose = Some(pose);
    let text = encode_version(&s).unwrap();
    let v = value(&text);
    assert!(
        v["features"][3]["art"].get("nutzer_lage").is_some(),
        "{text}"
    );
    for i in 0..3 {
        assert!(v["features"][i]["art"].get("nutzer_lage").is_none());
    }
    let back = decode_version(&text, "x.json").unwrap();
    let FeatureKind::PluginBody(b) = &back.features[3].kind else {
        panic!("kein Plug-in-Körper");
    };
    assert_eq!(b.user_pose, Some(pose));
    assert_eq!(back.features, s.features);
    assert_eq!(encode_version(&back).unwrap(), text);
    // Eine Nutzerlage gibt es nur am Netz; eine kaputte Zahl ist ein Lesefehler mit Text.
    let mut w = v.clone();
    w["features"][0]["art"]["nutzer_lage"] = v["features"][3]["art"]["nutzer_lage"].clone();
    let e = load_err(&w);
    assert!(
        matches!(e, ProjectError::Corrupt { .. }) && !e.to_string().trim().is_empty(),
        "{e:?}"
    );
    let mut w = v.clone();
    w["features"][3]["art"]["nutzer_lage"]["versatz"] = json!([1e300, 0.0, 0.0]);
    let e = load_err(&w);
    assert!(
        matches!(e, ProjectError::Corrupt { .. }) && !e.to_string().trim().is_empty(),
        "{e:?}"
    );
}

/// Restpunkte Task 14: Die Summengrenze der Plug-in-Netze (`insert`/`replace`) gilt nicht beim
/// Lesen: Eine Datei mit mehr Netz, als die Grenze erlaubt, lädt und gibt dasselbe Dokument
/// zurück; das Format bleibt unverändert (gleiche Bytes beim erneuten Schreiben).
#[test]
fn existing_file_over_mesh_limit_still_loads() {
    use planora_feature::{NewPluginBody, NewRecipe, PluginBodyOp, limit_document_mesh_for_tests};
    let tetra = || {
        Arc::new(ExchangeMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        })
    };
    let mut d = Document::new();
    for i in 0..3 {
        let op = PluginBodyOp::Insert {
            id: FeatureId(d.next_id()),
            name: format!("Netz {i}"),
            body: NewPluginBody {
                recipe: NewRecipe::Mesh {
                    mesh: tetra(),
                    rotation: DQuat::IDENTITY,
                    offset: DVec3::new(20.0 * i as f64, 0.0, 0.0),
                },
                color: None,
                folder: None,
                note: None,
                params: Arc::from(&b"{}"[..]),
                probe: None,
            },
        };
        d.apply_plugin_bodies("p", "P", vec![op]).unwrap();
    }
    let text = encode_version(&d.snapshot()).unwrap();
    // Die Grenze liegt unter dem Bestand der Datei.
    let _g = limit_document_mesh_for_tests(96);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.meshes.len(), 3);
    let mut loaded = Document::new();
    loaded.restore(back).unwrap();
    assert_eq!(loaded.plugin_bodies().len(), 3);
    assert_eq!(loaded.plugin_mesh_table().len(), 3);
    // Wieder geschrieben: dieselben Bytes.
    assert_eq!(encode_version(&loaded.snapshot()).unwrap(), text);
}
