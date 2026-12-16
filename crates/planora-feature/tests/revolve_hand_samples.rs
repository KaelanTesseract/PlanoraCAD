//! Proben für den Handtest des Drehens (TP 5b): je Fall eine STEP-Datei mit den sichtbaren
//! Ergebniskörpern, dazu `ERWARTUNG.txt` mit dem, was gebaut wurde, dem erwarteten Volumen
//! (einfache Formel, nicht aus der Bibliothek), dem Volumen der Bibliothek und dem, was man in
//! Fusion prüft.
//!
//! Der Test `write_revolve_samples_for_the_hand_test` ist ausgeschaltet (er schreibt Dateien)
//! und wird so gestartet:
//!
//! `cargo nextest run -p planora-feature -E 'test(/revolve_hand_samples/)' --run-ignored all`
//!
//! Der Zielordner ist `$PLANORA_SAMPLES_DIR`, sonst `D:\Testumgebung\drehen-proben`.
//!
//! Standardprofil: Rechteck x 10..20, y 0..10 mm auf XY, Achse = y-Achse. Das Volumen der
//! Bibliothek wird vor dem Schreiben gegen die Formel geprüft.

use planora_exchange::Progress;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::*;
use planora_kernel::{Kernel, Solid};
use planora_math::{DVec2, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::CurveId;
use planora_sketch::model::Sketch;
use planora_step::{StepBody, StepOptions, export_step_file};
use std::fmt::Write as _;
use std::path::PathBuf;

const PI: f64 = std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

/// Eine Skizze auf XY mit der Achse (0,0)–(0,10) als Konstruktionslinie; `f` zeichnet das
/// Profil und liefert, welches der Profile (Index in `refs`) gewählt wird.
fn skizze(
    d: &mut Document,
    f: impl FnOnce(&mut Sketch) -> Option<usize>,
) -> (FeatureId, Vec<planora_sketch::ProfileRef>, CurveId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(0.0, 10.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    let pick = f(&mut sk);
    let extracted = sk.profiles();
    let refs = match pick {
        Some(i) => vec![extracted.refs[i].clone()],
        None => extracted.refs,
    };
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
    (s, refs, axis)
}

/// Skizze mit einem Rechteck `x0..x1` × `y0..y1`.
fn rechteck(
    d: &mut Document,
    r: (f64, f64, f64, f64),
) -> (FeatureId, Vec<planora_sketch::ProfileRef>, CurveId) {
    skizze(d, |sk| {
        sk.add_rectangle(DVec2::new(r.0, r.2), DVec2::new(r.1, r.3))
            .unwrap();
        None
    })
}

fn drehen(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    axis: CurveId,
    options: Option<RevolveOptions>,
) -> FeatureId {
    let e = d
        .add_feature(
            "Drehen 1",
            FeatureKind::Revolve {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                axis,
                options: options.map(Box::new),
            },
        )
        .unwrap();
    assert_eq!(
        d.feature(e).unwrap().status,
        FeatureStatus::Ok,
        "Drehen fehlgeschlagen"
    );
    e
}

fn winkel(a: f64) -> RevolveOptions {
    RevolveOptions {
        extent: RevolveExtent::Angle,
        angle: a,
        ..Default::default()
    }
}

/// Eine Probe: Dokument, Beschreibung und erwartetes Volumen aller sichtbaren Körper.
struct Sample {
    file: &'static str,
    title: &'static str,
    built: &'static str,
    formula: &'static str,
    expected: f64,
    check: &'static str,
    doc: Document,
}

/// Standardprofil, Drehung mit `options` (None = volle Drehung, neuer Körper).
fn ring_probe(
    file: &'static str,
    title: &'static str,
    built: &'static str,
    formula: &'static str,
    expected: f64,
    check: &'static str,
    options: Option<RevolveOptions>,
) -> Sample {
    let mut doc = Document::new();
    let (s, refs, axis) = rechteck(&mut doc, (10.0, 20.0, 0.0, 10.0));
    drehen(&mut doc, s, refs, axis, options);
    Sample {
        file,
        title,
        built,
        formula,
        expected,
        check,
        doc,
    }
}

fn s1() -> Sample {
    ring_probe(
        "01_Vollstaendig",
        "Ring, volle Drehung",
        "Skizze auf XY: Rechteck x 10..20, y 0..10 mm. Drehen um die y-Achse, Vollständig (360°).",
        "π (20² − 10²) · 10 = 3000 π",
        3000.0 * PI,
        "Ein Ring (Rohr) mit Außenradius 20, Innenradius 10, Höhe 10.",
        None,
    )
}

fn s2() -> Sample {
    ring_probe(
        "02_Teilweise_90",
        "Teilweise 90°",
        "Wie 01, aber Teilweise mit 90°.",
        "3000 π · 90/360 = 750 π",
        750.0 * PI,
        "Ein Viertelring.",
        Some(winkel(90.0)),
    )
}

fn s3() -> Sample {
    ring_probe(
        "03_Teilweise_minus_90",
        "Teilweise −90°",
        "Wie 01, aber Teilweise mit −90°.",
        "750 π (Gegenrichtung, gleiches Volumen)",
        750.0 * PI,
        "Ein Viertelring auf der anderen Seite der Profilebene als bei 02.",
        Some(winkel(-90.0)),
    )
}

fn s4() -> Sample {
    ring_probe(
        "04_Symmetrisch_90",
        "Symmetrisch, 90° je Seite",
        "Wie 01, Richtung Symmetrisch, Winkel 90° (je Seite, zusammen 180°).",
        "3000 π · 180/360 = 1500 π",
        1500.0 * PI,
        "Ein Halbring, die Profilebene liegt in seiner Mitte.",
        Some(RevolveOptions {
            direction: RevolveDirection::Symmetric,
            ..winkel(90.0)
        }),
    )
}

fn s5() -> Sample {
    ring_probe(
        "05_Zwei_Seiten_90_45",
        "Zwei Seiten, 90° und 45°",
        "Wie 01, Richtung Zwei Seiten: Seite 1 90°, Seite 2 45°.",
        "3000 π · 135/360 = 1125 π",
        1125.0 * PI,
        "Ein 135°-Ring, 90° auf der einen und 45° auf der anderen Seite der Profilebene.",
        Some(RevolveOptions {
            direction: RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::Angle,
                angle: 45.0,
            }),
            ..winkel(90.0)
        }),
    )
}

fn s6() -> Sample {
    ring_probe(
        "06_Teilweise_432",
        "Teilweise 432° (voller Ring)",
        "Wie 01, Teilweise mit 432° (mindestens 360° gibt den vollen Ring).",
        "3000 π",
        3000.0 * PI,
        "Derselbe Ring wie 01. Fusion kann 432° ablehnen: dann nur das Verhalten der App prüfen.",
        Some(winkel(432.0)),
    )
}

fn s7() -> Sample {
    let mut doc = Document::new();
    let (s, refs, axis) = rechteck(&mut doc, (0.0, 20.0, 0.0, 10.0));
    drehen(&mut doc, s, refs, axis, Some(winkel(90.0)));
    Sample {
        file: "07_Profil_an_der_Achse",
        title: "Profil berührt die Achse, 90°",
        built: "Skizze auf XY: Rechteck x 0..20, y 0..10 mm (eine Kante liegt auf der Achse). \
                Teilweise 90°.",
        formula: "π · 20² · 10 · 90/360 = 1000 π",
        expected: 1000.0 * PI,
        check: "Ein Viertel-Zylinder ohne Loch (Radius 20, Höhe 10).",
        doc,
    }
}

fn s8() -> Sample {
    let mut doc = Document::new();
    let (s, refs, axis) = skizze(&mut doc, |sk| {
        sk.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(40.0, 10.0))
            .unwrap();
        sk.add_rectangle(DVec2::new(20.0, 2.0), DVec2::new(30.0, 8.0))
            .unwrap();
        let ex = sk.profiles();
        Some(
            ex.profiles
                .iter()
                .position(|p| !p.holes.is_empty())
                .unwrap(),
        )
    });
    drehen(&mut doc, s, refs, axis, Some(winkel(180.0)));
    Sample {
        file: "08_Profil_mit_Loch_180",
        title: "Profil mit Loch, 180°",
        built: "Skizze auf XY: Rechteck x 10..40, y 0..10 mm mit Loch x 20..30, y 2..8 mm \
                (Profil mit Loch gewählt). Teilweise 180°.",
        formula: "π (40² − 10²) · 10 / 2 − π (30² − 20²) · 6 / 2 = 6000 π",
        expected: 6000.0 * PI,
        check: "Ein Halbring mit einer ringförmigen Höhlung im Inneren.",
        doc,
    }
}

fn s9() -> Sample {
    let mut doc = Document::new();
    let (s, refs, axis) = rechteck(&mut doc, (10.0, 20.0, 0.0, 10.0));
    // Welche Halbebene zuerst kommt, hängt vom Vorzeichen der Drehrichtung ab: Gewählt wird die
    // Ebene, die 120° (nicht 60°) ergibt.
    let angle = if ROTATION_SIGN > 0.0 { -60.0 } else { 60.0 };
    let plane = doc
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Angle {
                    axis: AxisRef::Standard(StdAxis::Y),
                    angle,
                },
            }),
        )
        .unwrap();
    drehen(
        &mut doc,
        s,
        refs,
        axis,
        Some(RevolveOptions {
            extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Plane(plane))),
            ..Default::default()
        }),
    );
    Sample {
        file: "09_Auf_Objekt",
        title: "Auf Objekt: Ebene durch die Achse",
        built: "Wie 01, Grenztyp Auf Objekt mit einer Konstruktionsebene durch die y-Achse, \
                60° gegen die Profilebene geneigt. Gedreht wird bis zur Halbebene bei 120°.",
        formula: "3000 π · 120/360 = 1000 π",
        expected: 1000.0 * PI,
        check: "Ein 120°-Ring. In Fusion: gleiche Ebene durch die y-Achse (Winkel 60° zur \
                Skizzenebene) als Ziel wählen; die Drehrichtung bestimmt, welche Halbebene \
                zuerst erreicht wird.",
        doc,
    }
}

fn s10() -> Sample {
    let mut doc = Document::new();
    let (s, refs, axis) = skizze(&mut doc, |sk| {
        let c = sk.add_point(30.0, 0.0).unwrap();
        sk.add_circle(c, 10.0).unwrap();
        None
    });
    drehen(&mut doc, s, refs, axis, None);
    Sample {
        file: "10_Torus",
        title: "Torus aus Kreisprofil",
        built: "Skizze auf XY: Kreis Mitte (30, 0), Radius 10 mm; Achse = y-Achse. Vollständig.",
        formula: "2 π² · R · r² = 2 π² · 30 · 10² = 6000 π²",
        expected: 6000.0 * PI * PI,
        check: "Ein Torus (Ring-Donut) mit Hauptradius 30 und Rohrradius 10, eine einzige Fläche.",
        doc,
    }
}

/// Ring 01 plus eine zweite, ihn überlappende Drehung (x 15..25, y 5..15).
fn ring_und_zweite(op: BodyOp) -> Document {
    let mut doc = Document::new();
    let (s, refs, axis) = rechteck(&mut doc, (10.0, 20.0, 0.0, 10.0));
    let ring = drehen(&mut doc, s, refs, axis, None);
    let (s2, refs2, axis2) = rechteck(&mut doc, (15.0, 25.0, 5.0, 15.0));
    drehen(
        &mut doc,
        s2,
        refs2,
        axis2,
        Some(RevolveOptions {
            op,
            participants: Participants::Fixed(vec![body(ring, 0)]),
            ..Default::default()
        }),
    );
    doc
}

fn s11() -> Sample {
    Sample {
        file: "11_Verbinden",
        title: "Verbinden",
        built: "Ring 01 (x 10..20, y 0..10) und eine zweite volle Drehung (Rechteck x 15..25, \
                y 5..15), Operation Verbinden mit dem Ring.",
        formula: "Ring 3000 π + zweiter Ring π (25² − 15²) · 10 = 4000 π − Überlappung \
                  π (20² − 15²) · 5 = 875 π, zusammen 6125 π",
        expected: 6125.0 * PI,
        check: "Ein einziger Körper, an der Überlappung keine Naht.",
        doc: ring_und_zweite(BodyOp::Join),
    }
}

fn s12() -> Sample {
    Sample {
        file: "12_Ausschneiden",
        title: "Ausschneiden",
        built: "Ring 01 (x 10..20, y 0..10) als Ziel; eine volle Drehung (Rechteck x 15..25, \
                y 5..15), Operation Ausschneiden.",
        formula: "3000 π − Überlappung π (20² − 15²) · 5 = 875 π, bleibt 2125 π",
        expected: 2125.0 * PI,
        check: "Der Ring mit einer umlaufenden Stufe an der oberen Außenkante.",
        doc: ring_und_zweite(BodyOp::Cut),
    }
}

fn samples_dir() -> PathBuf {
    match std::env::var_os("PLANORA_SAMPLES_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(r"D:\Testumgebung\drehen-proben"),
    }
}

/// Schreibt alle Proben für den Handtest (siehe Kopf der Datei).
#[test]
#[ignore = "schreibt Dateien für den Handtest: --run-ignored all"]
fn write_revolve_samples_for_the_hand_test() {
    let dir = samples_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let samples = [
        s1(),
        s2(),
        s3(),
        s4(),
        s5(),
        s6(),
        s7(),
        s8(),
        s9(),
        s10(),
        s11(),
        s12(),
    ];
    let mut text = String::from(
        "PROBEN FÜR DEN HANDTEST: DREHEN (TP 5b)\n\
         =======================================\n\n\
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
        let _ = writeln!(text, "  Erwartet: {:.2} mm³", s.expected);
        let _ = writeln!(text, "  Bibliothek: {lib:.2} mm³");
        let _ = writeln!(text, "  In Fusion prüfen: {}\n", s.check);
    }
    std::fs::write(dir.join("ERWARTUNG.txt"), text).unwrap();
}
