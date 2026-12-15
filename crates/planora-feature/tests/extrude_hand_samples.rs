//! Proben für den Handtest der Extrusion (TP 5a, Task 11): je Fall eine STEP-Datei mit den
//! sichtbaren Ergebniskörpern, dazu `ERWARTUNG.txt` mit dem, was gebaut wurde, dem erwarteten
//! Volumen (einfache Formel, nicht aus der Bibliothek), dem Volumen der Bibliothek und dem, was
//! man in Fusion prüft.
//!
//! Der Test `write_extrude_samples_for_the_hand_test` ist ausgeschaltet (er schreibt Dateien,
//! besser mit `--release`) und wird so gestartet:
//!
//! `cargo test --release -p planora-feature --test all extrude_hand_samples -- --ignored`
//!
//! Der Zielordner ist `$PLANORA_SAMPLES_DIR`, sonst `D:\Testumgebung\extrude-proben`.
//!
//! Das Volumen der Bibliothek wird vor dem Schreiben gegen die Formel geprüft.

use planora_exchange::Progress;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::{Kernel, Solid};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;
use planora_step::{StepBody, StepOptions, export_step_file};
use std::fmt::Write as _;
use std::path::PathBuf;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn quader(d: &mut Document, name: &str, size: DVec3, origin: DVec3) -> FeatureId {
    d.add_feature(name, FeatureKind::Box { size, origin })
        .unwrap()
}

fn sketch_feature(sk: Sketch) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

/// Skizze auf XY mit einem Rechteck von `a` bis `b`.
fn rechteck(
    d: &mut Document,
    a: (f64, f64),
    b: (f64, f64),
) -> (FeatureId, Vec<planora_sketch::ProfileRef>) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = d.add_feature("Skizze 1", sketch_feature(sk)).unwrap();
    (s, refs)
}

fn extrude(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    height: f64,
    taper: f64,
    options: ExtrudeOptions,
) -> FeatureId {
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height,
                taper,
                options: Some(Box::new(options)),
            },
        )
        .unwrap();
    assert_eq!(
        d.feature(e).unwrap().status,
        FeatureStatus::Ok,
        "Extrusion fehlgeschlagen"
    );
    e
}

/// Eine Probe: Dokument, Beschreibung und erwartetes Volumen aller sichtbaren Körper.
struct Sample {
    file: &'static str,
    title: &'static str,
    built: String,
    formula: String,
    expected: f64,
    check: String,
    doc: Document,
}

#[allow(clippy::too_many_arguments)]
fn simple(
    file: &'static str,
    title: &'static str,
    built: &str,
    formula: &str,
    expected: f64,
    check: &str,
    mut doc: Document,
    make: impl FnOnce(&mut Document),
) -> Sample {
    make(&mut doc);
    Sample {
        file,
        title,
        built: built.into(),
        formula: formula.into(),
        expected,
        check: check.into(),
        doc,
    }
}

const SKETCH_40_20: &str =
    "Skizze auf der Ebene XY (Grundebene): Rechteck 40 x 20 mm, Ecke bei (0, 0).";

fn s1_abstand() -> Sample {
    simple(
        "01_Abstand_eine_Seite",
        "Abstand, eine Seite",
        &format!("{SKETCH_40_20} Extrusion: Abstand 10 mm, Operation Neuer Körper."),
        "40 x 20 x 10",
        8000.0,
        "Ein Quader steht auf der Skizzenebene (z von 0 bis +10). Maße 40 x 20 x 10.",
        Document::new(),
        |d| {
            let (s, r) = rechteck(d, (0.0, 0.0), (40.0, 20.0));
            extrude(d, s, r, 10.0, 0.0, ExtrudeOptions::default());
        },
    )
}

fn s2_negativ() -> Sample {
    simple(
        "02_Abstand_negativ",
        "Abstand negativ",
        &format!("{SKETCH_40_20} Extrusion: Abstand -10 mm, Neuer Körper."),
        "40 x 20 x 10",
        8000.0,
        "Der Quader liegt UNTER der Skizzenebene (z von -10 bis 0), nicht darüber. Sonst gleich wie Probe 1.",
        Document::new(),
        |d| {
            let (s, r) = rechteck(d, (0.0, 0.0), (40.0, 20.0));
            extrude(d, s, r, -10.0, 0.0, ExtrudeOptions::default());
        },
    )
}

fn s3_symmetrisch() -> Sample {
    simple(
        "03_Symmetrisch",
        "Symmetrisch",
        &format!(
            "{SKETCH_40_20} Extrusion: Richtung Symmetrisch, Maß Gesamtlänge, Abstand 20 mm, Neuer Körper."
        ),
        "40 x 20 x 20 (Gesamthöhe)",
        16000.0,
        "Der Quader reicht gleich weit nach oben und unten (z von -10 bis +10), Gesamthöhe 20.",
        Document::new(),
        |d| {
            let (s, r) = rechteck(d, (0.0, 0.0), (40.0, 20.0));
            let o = ExtrudeOptions {
                direction: ExtrudeDirection2::Symmetric { full_length: true },
                ..Default::default()
            };
            extrude(d, s, r, 20.0, 0.0, o);
        },
    )
}

fn s4_zwei_seiten() -> Sample {
    let t = 15.0 * 5.0_f64.to_radians().tan();
    // Querschnitt in Höhe z: (40 + 2s)(20 + 2s) mit s = z tan 5°, über z = 0..15 integriert.
    // (Die Pyramidenstumpf-Formel gilt nur für ähnliche Flächen; ein aufgeweitetes Rechteck ist keine.)
    let expected = 15.0 * (800.0 + 120.0 * t / 2.0 + 4.0 * t * t / 3.0) + 40.0 * 20.0 * 5.0;
    simple(
        "04_Zwei_Seiten",
        "Zwei Seiten",
        &format!(
            "{SKETCH_40_20} Extrusion: Richtung Zwei Seiten. Seite 1: Abstand 15 mm, Konuswinkel 5 Grad (positiver Winkel, Planora macht den Körper nach oben breiter). Seite 2: Abstand 5 mm, Konuswinkel 0. Neuer Körper."
        ),
        "Seite 1: Querschnitt (40 + 2s) x (20 + 2s) mit s = z tan 5 Grad, über die Höhe 15 aufsummiert = 15 x (800 + 60 t + 4/3 t²), t = 15 tan 5 Grad (ca. 1,312 mm); Seite 2 Quader 40 x 20 x 5.",
        expected,
        "EIN Körper: unten (z -5 bis 0) ein gerader Quader 40 x 20, darüber (z 0 bis 15) ein sich nach oben aufweitender Stumpf; die Deckfläche misst etwa 42,62 x 22,62 mm (oben breiter). Macht Fusion bei +5 Grad den Stumpf stattdessen schmaler (Deckfläche etwa 37,38 x 17,38 mm), bitte melden: dann ist das Vorzeichen des Konuswinkels anders als in Fusion.",
        Document::new(),
        |d| {
            let (s, r) = rechteck(d, (0.0, 0.0), (40.0, 20.0));
            let o = ExtrudeOptions {
                direction: ExtrudeDirection2::TwoSides(Side2 {
                    extent: Extent::Distance,
                    distance: 5.0,
                    taper: 0.0,
                }),
                ..Default::default()
            };
            extrude(d, s, r, 15.0, 5.0, o);
        },
    )
}

fn s5_auf_objekt() -> Sample {
    simple(
        "05_Auf_Objekt",
        "Auf Objekt",
        &format!(
            "Zielkörper: Quader 30 x 20 x 18 mm mit Ecke bei (60, 0, 0). {SKETCH_40_20} Extrusion: Abstand bis Objekt = Deckfläche des Quaders (z = 18), Neuer Körper."
        ),
        "Extrusion 40 x 20 x 18 plus Zielquader 30 x 20 x 18",
        40.0 * 20.0 * 18.0 + 30.0 * 20.0 * 18.0,
        "Zwei Körper. Der Extrusionskörper endet genau auf der Höhe der Quaderdeckfläche (z = 18) und ist damit 18 hoch; der Zielquader ist unverändert 30 x 20 x 18.",
        Document::new(),
        |d| {
            let cube = quader(
                d,
                "Zielquader",
                DVec3::new(30.0, 20.0, 18.0),
                DVec3::new(60.0, 0.0, 0.0),
            );
            let (s, r) = rechteck(d, (0.0, 0.0), (40.0, 20.0));
            let face = FaceRef {
                origin: cube.0,
                role: "Deckel".into(),
                hint: DVec3::new(75.0, 10.0, 18.0),
            };
            let o = ExtrudeOptions {
                extent: Extent::ToObject {
                    target: ExtentTarget::Base(PlaneBase::Face(face)),
                    extend: ExtendMode::SelectedFace,
                    offset: 0.0,
                },
                ..Default::default()
            };
            extrude(d, s, r, 10.0, 0.0, o);
        },
    )
}

fn s6_alle() -> Sample {
    simple(
        "06_Alle",
        "Alle (Ausschneiden durch alles)",
        "Quader 60 x 40 x 20 mm im Ursprung. Skizze auf XY: Rechteck 20 x 15 mm von (10, 10) bis (30, 25). Extrusion: Start 5 mm unter der Skizzenebene, Maß Alle, Operation Ausschneiden, Beteiligter Körper: der Quader.",
        "60 x 40 x 20 - 20 x 15 x 20",
        60.0 * 40.0 * 20.0 - 20.0 * 15.0 * 20.0,
        "Ein Quader mit einem rechteckigen Durchbruch 20 x 15, der von oben bis unten ganz durchgeht (Loch an beiden Seiten offen).",
        Document::new(),
        |d| {
            let cube = quader(d, "Quader 1", DVec3::new(60.0, 40.0, 20.0), DVec3::ZERO);
            let (s, r) = rechteck(d, (10.0, 10.0), (30.0, 25.0));
            let o = ExtrudeOptions {
                start: ExtrudeStart::Offset(-5.0),
                extent: Extent::All { flip: false },
                op: BodyOp::Cut,
                participants: Participants::Fixed(vec![body(cube, 0)]),
                ..Default::default()
            };
            extrude(d, s, r, 10.0, 0.0, o);
        },
    )
}

fn s7_verbinden() -> Sample {
    simple(
        "07_Verbinden",
        "Verbinden",
        "Quader 40 x 20 x 10 mm im Ursprung. Skizze auf XY: Rechteck 20 x 10 mm von (10, 5) bis (30, 15). Extrusion: Start 5 mm über der Skizzenebene, Abstand 20 mm (z von 5 bis 25), Operation Verbinden, Beteiligter Körper: der Quader.",
        "Quader 40 x 20 x 10 + Aufsatz 20 x 10 x 15 (der Teil über dem Quader, z von 10 bis 25)",
        40.0 * 20.0 * 10.0 + 20.0 * 10.0 * 15.0,
        "EIN Körper (keine Trennlinie zwischen Quader und Aufsatz): flache Platte mit einem Block 20 x 10, der 15 mm darüber hinausragt (Gesamthöhe 25).",
        Document::new(),
        |d| {
            let cube = quader(d, "Quader 1", DVec3::new(40.0, 20.0, 10.0), DVec3::ZERO);
            let (s, r) = rechteck(d, (10.0, 5.0), (30.0, 15.0));
            let o = ExtrudeOptions {
                start: ExtrudeStart::Offset(5.0),
                op: BodyOp::Join,
                participants: Participants::Fixed(vec![body(cube, 0)]),
                ..Default::default()
            };
            extrude(d, s, r, 20.0, 0.0, o);
        },
    )
}

fn s8_ausschneiden() -> Sample {
    simple(
        "08_Ausschneiden",
        "Ausschneiden (Tasche)",
        "Quader 40 x 20 x 10 mm im Ursprung. Skizze auf XY: Rechteck 20 x 10 mm von (10, 5) bis (30, 15). Extrusion: Start 5 mm über der Skizzenebene, Abstand 10 mm (z von 5 bis 15), Operation Ausschneiden, Beteiligter Körper: der Quader.",
        "40 x 20 x 10 - 20 x 10 x 5 (Tasche von z = 5 bis 10)",
        40.0 * 20.0 * 10.0 - 20.0 * 10.0 * 5.0,
        "Quader mit einer Tasche 20 x 10, 5 mm tief, von oben (Boden der Tasche bei z = 5). Nicht durchgehend.",
        Document::new(),
        |d| {
            let cube = quader(d, "Quader 1", DVec3::new(40.0, 20.0, 10.0), DVec3::ZERO);
            let (s, r) = rechteck(d, (10.0, 5.0), (30.0, 15.0));
            let o = ExtrudeOptions {
                start: ExtrudeStart::Offset(5.0),
                op: BodyOp::Cut,
                participants: Participants::Fixed(vec![body(cube, 0)]),
                ..Default::default()
            };
            extrude(d, s, r, 10.0, 0.0, o);
        },
    )
}

fn s9_schnittmenge() -> Sample {
    simple(
        "09_Schnittmenge",
        "Schnittmenge",
        "Quader 40 x 20 x 10 mm im Ursprung. Skizze auf XY: Rechteck 40 x 10 mm von (20, 5) bis (60, 15). Extrusion: Start 5 mm unter der Skizzenebene, Abstand 10 mm (z von -5 bis 5), Operation Schnittmenge, Beteiligter Körper: der Quader.",
        "Überlappung: x 20 bis 40 (20) x y 5 bis 15 (10) x z 0 bis 5 (5)",
        20.0 * 10.0 * 5.0,
        "Nur ein kleiner Quader 20 x 10 x 5 bleibt übrig (x von 20 bis 40, y von 5 bis 15, z von 0 bis 5); vom großen Quader und vom Werkzeug ist sonst nichts mehr da.",
        Document::new(),
        |d| {
            let cube = quader(d, "Quader 1", DVec3::new(40.0, 20.0, 10.0), DVec3::ZERO);
            let (s, r) = rechteck(d, (20.0, 5.0), (60.0, 15.0));
            let o = ExtrudeOptions {
                start: ExtrudeStart::Offset(-5.0),
                op: BodyOp::Intersect,
                participants: Participants::Fixed(vec![body(cube, 0)]),
                ..Default::default()
            };
            extrude(d, s, r, 10.0, 0.0, o);
        },
    )
}

fn s10_duenn() -> Sample {
    simple(
        "10_Duenn",
        "Dünn (Rahmen)",
        "Skizze auf XY: vier Linien als Rechteck-Rahmen 40 x 20 mm, gegen den Uhrzeigersinn gezeichnet ((0,0), (40,0), (40,20), (0,20)). Extrusion: Kurven, Dünn, Wandstärke 2 mm, Wand Seite 1 (links der Linienrichtung, also innen), Abstand 10 mm, Neuer Körper.",
        "(40 x 20 - 36 x 16) x 10 (Rahmen mit Wand 2 nach innen)",
        (40.0 * 20.0 - 36.0 * 16.0) * 10.0,
        "Ein Rahmen (ein Körper, oben und unten offen) mit Außenmaß 40 x 20, Höhe 10 und Wandstärke 2 nach innen; Innenmaß 36 x 16. Setzt Fusion die Wand stattdessen nach außen, bitte melden.",
        Document::new(),
        |d| {
            let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
            let pts = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
            let ids: Vec<_> = pts
                .iter()
                .map(|p| sk.add_point(p.0, p.1).unwrap())
                .collect();
            let curves: Vec<_> = (0..4)
                .map(|i| sk.add_line(ids[i], ids[(i + 1) % 4]).unwrap())
                .collect();
            let s = d.add_feature("Skizze 1", sketch_feature(sk)).unwrap();
            let o = ExtrudeOptions {
                thin: Some(Thin {
                    thickness: 2.0,
                    location: WallLocation::Side1,
                    tangent_chain: false,
                }),
                ..Default::default()
            };
            let e = d
                .add_feature(
                    "Extrusion 1",
                    FeatureKind::Extrude {
                        sketch: s,
                        profiles: ProfileSel::Curves(curves),
                        height: 10.0,
                        taper: 0.0,
                        options: Some(Box::new(o)),
                    },
                )
                .unwrap();
            assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
        },
    )
}

fn s11_flaeche() -> Sample {
    simple(
        "11_Ebene_Flaeche_als_Profil",
        "Ebene Fläche als Profil",
        "Quader 40 x 20 x 10 mm im Ursprung. Extrusion ohne Skizze: Profil ist die Deckfläche des Quaders (z = 10), Abstand 5 mm nach oben, Operation Neuer Körper.",
        "Quader 40 x 20 x 10 + neuer Körper 40 x 20 x 5",
        40.0 * 20.0 * 10.0 + 40.0 * 20.0 * 5.0,
        "Zwei Körper übereinander: der Quader (z 0 bis 10) und ein zweiter Körper 40 x 20 x 5 direkt auf der Deckfläche (z 10 bis 15), gleiche Grundfläche.",
        Document::new(),
        |d| {
            let cube = quader(d, "Quader 1", DVec3::new(40.0, 20.0, 10.0), DVec3::ZERO);
            let face = FaceRef {
                origin: cube.0,
                role: "Deckel".into(),
                hint: DVec3::new(20.0, 10.0, 10.0),
            };
            let e = d
                .add_feature(
                    "Extrusion 1",
                    FeatureKind::Extrude {
                        sketch: cube,
                        profiles: ProfileSel::Faces(vec![face]),
                        height: 5.0,
                        taper: 0.0,
                        options: None,
                    },
                )
                .unwrap();
            assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
        },
    )
}

fn samples_dir() -> PathBuf {
    match std::env::var_os("PLANORA_SAMPLES_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(r"D:\Testumgebung\extrude-proben"),
    }
}

/// Schreibt alle Proben für den Handtest (siehe Kopf der Datei).
#[test]
#[ignore = "schreibt Dateien für den Handtest: --release -- --ignored"]
fn write_extrude_samples_for_the_hand_test() {
    let dir = samples_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let samples = [
        s1_abstand(),
        s2_negativ(),
        s3_symmetrisch(),
        s4_zwei_seiten(),
        s5_auf_objekt(),
        s6_alle(),
        s7_verbinden(),
        s8_ausschneiden(),
        s9_schnittmenge(),
        s10_duenn(),
        s11_flaeche(),
    ];
    let mut text = String::from(
        "PROBEN FÜR DEN HANDTEST: EXTRUDIEREN (TP 5a)\n\
         ============================================\n\n\
         Je Datei: was gebaut wurde, das erwartete Volumen (einfache Formel), das Volumen der\n\
         Bibliothek und was in Fusion zu prüfen ist. Alle Maße in Millimetern.\n\n\
         So öffnest du die Dateien in Fusion: Menü Datei -> Öffnen -> Von meinem Computer, oder\n\
         Einfügen -> Datei hochladen. Das Volumen steht unter Prüfen -> Eigenschaften (Körper\n\
         wählen, Anzeige in mm³; steht dort cm³, mit 1000 malnehmen).\n\
         Die Bibliothek und die Formel müssen auf etwa 0,1 % übereinstimmen; Fusion sollte\n\
         auf wenige Stellen genau denselben Wert zeigen.\n\n",
    );
    for s in &samples {
        let visible = s.doc.visible_bodies();
        assert!(!visible.is_empty(), "{}: keine Körper", s.file);
        let mut lib = 0.0;
        for v in &visible {
            s.doc.kernel().validate(v.solid).unwrap();
            lib += volume(v.solid);
        }
        assert!(
            (lib - s.expected).abs() <= 1e-3 * s.expected,
            "{}: Bibliothek {lib} statt Formel {}",
            s.file,
            s.expected
        );
        let bodies: Vec<StepBody> = visible
            .iter()
            .map(|v| StepBody {
                name: v.name.clone(),
                solid: v.solid,
            })
            .collect();
        let file_name = format!("{}.step", s.file);
        let opts = StepOptions::new(&file_name);
        let (report, _) =
            export_step_file(&dir.join(&file_name), &bodies, &opts, &Progress::new()).unwrap();
        assert_eq!(report.bodies, visible.len(), "{}: Körper abgelehnt", s.file);
        assert!(
            report.rejected.is_empty(),
            "{}: {:?}",
            s.file,
            report.rejected
        );
        let _ = writeln!(text, "{file_name}  ({})", s.title);
        let _ = writeln!(text, "  Gebaut:   {}", s.built);
        let _ = writeln!(text, "  Körper:   {}", visible.len());
        let _ = writeln!(text, "  Formel:   {}", s.formula);
        let _ = writeln!(text, "  Erwartet: {:.1} mm³", s.expected);
        let _ = writeln!(text, "  Bibliothek: {lib:.1} mm³");
        let _ = writeln!(text, "  In Fusion prüfen: {}\n", s.check);
    }
    std::fs::write(dir.join("ERWARTUNG.txt"), text).unwrap();
}
