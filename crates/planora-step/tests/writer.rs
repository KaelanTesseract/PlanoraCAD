//! Schreiber für ebene Körper: Kopf, Kontext, Teile, Topologie (Teilprojekt 10, Task 3).

use planora_exchange::Progress;
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Kernel, Solid, validate};
use planora_math::DVec3;
use planora_step::*;
use std::time::{Duration, UNIX_EPOCH};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

/// Feste Einstellungen (gleiche Datei bei gleichem Inhalt).
fn opts() -> StepOptions {
    StepOptions {
        time: UNIX_EPOCH + Duration::from_secs(1_791_981_296),
        ..StepOptions::new("probe.step")
    }
}

fn export(bodies: &[StepBody]) -> (String, StepReport) {
    let mut out = Vec::new();
    let report = write_step(bodies, &opts(), &mut out, &Progress::new()).unwrap();
    (String::from_utf8(out).unwrap(), report)
}

fn body<'a>(name: &str, solid: &'a Solid) -> StepBody<'a> {
    StepBody {
        name: name.to_string(),
        solid,
    }
}

/// Einträge `#n=…;` (Zeilenumbrüche entfernt) in Reihenfolge.
fn entities(text: &str) -> Vec<(u64, String)> {
    let data = text.split("DATA;").nth(1).unwrap();
    let data = data.split("ENDSEC;").next().unwrap().replace('\n', "");
    data.split(';')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (id, body) = s.split_once('=').unwrap();
            (
                id.trim_start_matches('#').parse().unwrap(),
                body.to_string(),
            )
        })
        .collect()
}

fn count(text: &str, name: &str) -> usize {
    entities(text)
        .iter()
        .filter(|(_, b)| b.starts_with(&format!("{name}(")))
        .count()
}

#[test]
fn a_cube_becomes_one_part_with_shared_edges_and_vertices() {
    let s = cube(10.0);
    let (text, report) = export(&[body("Quader 1", &s)]);
    assert_eq!(
        (report.bodies, report.faces, report.edges),
        (1, 6, 12),
        "{report:?}"
    );
    assert!(report.rejected.is_empty() && report.shortened_names.is_empty());
    for (name, n) in [
        ("ADVANCED_FACE", 6),
        ("PLANE", 6),
        ("FACE_OUTER_BOUND", 6),
        ("FACE_BOUND", 0),
        ("EDGE_LOOP", 6),
        ("ORIENTED_EDGE", 24),
        ("EDGE_CURVE", 12),
        ("LINE", 12),
        ("VERTEX_POINT", 8),
        ("CLOSED_SHELL", 1),
        ("MANIFOLD_SOLID_BREP", 1),
        ("ADVANCED_BREP_SHAPE_REPRESENTATION", 1),
        ("PRODUCT", 1),
        ("PRODUCT_DEFINITION", 1),
        ("SHAPE_DEFINITION_REPRESENTATION", 1),
        ("APPLICATION_CONTEXT", 1),
    ] {
        assert_eq!(count(&text, name), n, "{name}");
    }
    assert!(text.contains("MANIFOLD_SOLID_BREP('Quader 1',"));
    assert!(text.contains("PRODUCT('Quader 1','Quader 1','',("));
    assert_eq!(report.entities, entities(&text).len() as u64);
}

#[test]
fn the_header_names_schema_time_and_units() {
    let s = cube(1.0);
    let (text, _) = export(&[body("Würfel", &s)]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "ISO-10303-21;");
    assert_eq!(lines[1], "HEADER;");
    assert_eq!(lines[2], "FILE_DESCRIPTION(('PlanoraCAD Export'),'2;1');");
    assert_eq!(
        lines[3],
        "FILE_NAME('probe.step','2026-10-14T12:34:56',(''),(''),'PlanoraCAD','PlanoraCAD','');"
    );
    assert_eq!(
        lines[4],
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));"
    );
    assert_eq!(lines[5], "ENDSEC;");
    assert_eq!(lines[6], "DATA;");
    assert_eq!(lines[lines.len() - 2], "ENDSEC;");
    assert_eq!(lines[lines.len() - 1], "END-ISO-10303-21;");
    assert!(text.ends_with("END-ISO-10303-21;\n"));
    assert!(text.contains("SI_UNIT(.MILLI.,.METRE.)"));
    assert!(text.contains("SI_UNIT($,.RADIAN.)"));
    assert!(text.contains("SI_UNIT($,.STERADIAN.)"));
    assert!(
        text.contains("LENGTH_MEASURE(1.E-6)"),
        "Unsicherheit = Kernel-Toleranz"
    );
    assert!(text.contains("'W\\X2\\00FC\\X0\\rfel'"));
}

#[test]
fn numbers_run_from_one_and_references_point_backwards() {
    let a = cube(2.0);
    let b = k()
        .transform(
            &cube(3.0),
            &planora_math::DMat4::from_translation(DVec3::X * 10.0),
        )
        .unwrap();
    let (text, report) = export(&[body("A", &a), body("B", &b)]);
    assert_eq!(report.bodies, 2);
    let list = entities(&text);
    for (i, (id, body)) in list.iter().enumerate() {
        assert_eq!(*id, i as u64 + 1);
        for part in body.split('#').skip(1) {
            let n: u64 = part
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap();
            assert!(n < *id, "#{id} verweist auf #{n}");
        }
    }
    assert_eq!(count(&text, "PRODUCT"), 2);
    assert_eq!(count(&text, "APPLICATION_CONTEXT"), 1, "Kontext gemeinsam");
}

#[test]
fn the_same_bodies_give_the_same_bytes() {
    let s = cube(5.0);
    assert_eq!(export(&[body("Q", &s)]).0, export(&[body("Q", &s)]).0);
}

#[test]
fn invalid_bodies_are_left_out_by_name_and_the_rest_is_written() {
    let good = cube(1.0);
    let mut open = cube(1.0);
    let first = open.faces.iter().next().unwrap().0;
    open.faces[first].outer.half_edges.pop();
    let mut nan = cube(1.0);
    let v = nan.vertices.iter().next().unwrap().0;
    nan.vertices[v].point.x = f64::NAN;
    validate(&nan).unwrap();
    let (text, report) = export(&[body("Offen", &open), body("Gut", &good), body("NaN", &nan)]);
    assert_eq!(report.bodies, 1);
    assert_eq!(report.rejected.len(), 2, "{report:?}");
    match &report.rejected[0] {
        StepError::InvalidBody { name, reason } => {
            assert_eq!(name, "Offen");
            assert!(!reason.is_empty());
        }
        other => panic!("{other:?}"),
    }
    match &report.rejected[1] {
        StepError::InvalidBody { name, reason } => {
            assert_eq!(name, "NaN");
            assert!(reason.contains("keine gültige Zahl"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert!(!text.contains("NaN") && !text.contains("inf"));
    assert_eq!(count(&text, "PRODUCT"), 1);
    let mut out = Vec::new();
    assert_eq!(
        write_step(&[body("Offen", &open)], &opts(), &mut out, &Progress::new()),
        Err(StepError::NothingToExport)
    );
    assert!(out.is_empty(), "nichts geschrieben");
}

#[test]
fn dangling_references_are_refused_without_a_crash() {
    let mut s = cube(1.0);
    let first = s.faces.iter().next().unwrap().0;
    s.faces[first].outer.half_edges[0].edge = planora_kernel::Id::from_index(999);
    let err = check_body(&body("Kaputt", &s), &opts(), &Progress::new()).unwrap_err();
    assert!(
        matches!(&err, StepError::InvalidBody { name, .. } if name == "Kaputt"),
        "{err:?}"
    );
}

#[test]
fn check_body_counts_faces_edges_and_entities() {
    let s = cube(1.0);
    let stats = check_body(&body("Q", &s), &opts(), &Progress::new()).unwrap();
    assert_eq!((stats.faces, stats.edges), (6, 12));
    // 8 Punkte + 8 Eckpunkte, 12 × (Punkt, Richtung, Vektor, Gerade, Kante), 24 orientierte
    // Kanten, 6 × (Schleife, Rand, 4 Einträge Ebene, Fläche), Schale, Körper.
    assert_eq!(stats.entities, 16 + 60 + 24 + 48 + 2);
}

#[test]
fn empty_names_become_numbered_bodies() {
    assert_eq!(display_name("  ", 2), "Körper 3");
    assert_eq!(display_name("Quader 1", 0), "Quader 1");
    let s = cube(1.0);
    let (text, _) = export(&[body("", &s)]);
    assert!(text.contains("PRODUCT('K\\X2\\00F6\\X0\\rper 1'"), "{text}");
}

#[test]
fn timestamps_are_utc() {
    assert_eq!(utc_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00");
    assert_eq!(
        utc_timestamp(UNIX_EPOCH + Duration::from_secs(1_709_251_199)),
        "2024-02-29T23:59:59"
    );
    assert_eq!(
        utc_timestamp(UNIX_EPOCH + Duration::from_secs(1_791_981_296)),
        "2026-10-14T12:34:56"
    );
    assert_eq!(
        utc_timestamp(UNIX_EPOCH - Duration::from_secs(10)),
        "1970-01-01T00:00:00"
    );
}

#[test]
fn bodies_without_faces_are_refused_and_nothing_is_written() {
    let empty = Solid::new();
    let mut hollow = Solid::new();
    hollow.shells = vec![planora_kernel::Shell { faces: vec![] }];
    for (name, solid) in [("Leer", &empty), ("Hülle ohne Flächen", &hollow)] {
        match check_body(&body(name, solid), &opts(), &Progress::new()) {
            Err(StepError::InvalidBody { name: n, reason }) => {
                assert_eq!(n, name);
                assert!(reason.contains("keine Flächen"), "{reason}");
            }
            other => panic!("{name}: {other:?}"),
        }
        let mut out = Vec::new();
        assert_eq!(
            write_step(&[body(name, solid)], &opts(), &mut out, &Progress::new()),
            Err(StepError::NothingToExport)
        );
        assert!(out.is_empty(), "nichts geschrieben");
    }
}

/// Schreibstrom, der den Fortschritt vor jedem Eintrag festhält.
struct Spy<'a> {
    progress: &'a Progress,
    seen: Vec<f32>,
}

impl std::io::Write for Spy<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.first() == Some(&b'#') {
            self.seen.push(self.progress.fraction());
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn progress_reaches_exactly_one_only_at_the_end() {
    let a = cube(1.0);
    let b = cube(2.0);
    let p = Progress::new();
    let mut spy = Spy {
        progress: &p,
        seen: Vec::new(),
    };
    let report = write_step(&[body("A", &a), body("B", &b)], &opts(), &mut spy, &p).unwrap();
    assert_eq!(spy.seen.len() as u64, report.entities);
    assert!(spy.seen.iter().all(|f| *f < 1.0), "vor dem letzten Eintrag");
    assert_eq!(p.fraction(), 1.0);
}

/// Schreibstrom, der nach `limit` Bytes den Abbruch auslöst.
struct CancelAfter<'a> {
    progress: &'a Progress,
    written: usize,
    limit: usize,
}

impl std::io::Write for CancelAfter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.written += buf.len();
        if self.written >= self.limit {
            self.progress.cancel();
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn cancelling_in_the_middle_of_writing_is_a_named_error() {
    let s = cube(1.0);
    // Mehr als zwei Prüfintervalle (4096 Einträge) an Einträgen.
    let bodies: Vec<StepBody> = (0..60).map(|_| body("Q", &s)).collect();
    let p = Progress::new();
    let mut out = CancelAfter {
        progress: &p,
        written: 0,
        limit: 50_000,
    };
    assert_eq!(
        write_step(&bodies, &opts(), &mut out, &p),
        Err(StepError::Cancelled)
    );
    assert!(out.written >= 50_000, "erst nach dem Start abgebrochen");
}

#[test]
fn cancelling_before_writing_is_a_named_error() {
    let s = cube(1.0);
    let bodies: Vec<StepBody> = (0..40).map(|_| body("Q", &s)).collect();
    let p = Progress::new();
    p.cancel();
    let mut out = Vec::new();
    assert_eq!(
        write_step(&bodies, &opts(), &mut out, &p),
        Err(StepError::Cancelled)
    );
}

// ---- TP 10 Zweig 2 (Z-10h-1) ----

/// Halbe Spindel von Hand als STEP: Boden-Scheibe R 25 (Normale −z) und die Torusfläche
/// 10/15 vom Kreis R 25 (v = 0) bis zum Pol bei (0, 0, 11,18). Der Rand ist ein voller Kreis ohne
/// Naht; der Pol liegt im Inneren der Fläche.
fn half_spindle_step() -> String {
    "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('halbe Spindel'),'2;1');\n\
FILE_NAME('spindel.step','2026-12-13T00:00:00',('PlanoraCAD'),(''),'von Hand','von Hand','');\n\
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n\
#9=ADVANCED_BREP_SHAPE_REPRESENTATION('Spindel',(#20),#105);\n\
#100=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
#101=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
#102=(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT());\n\
#103=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#100,'distance_accuracy_value','');\n\
#105=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#103))\n\
GLOBAL_UNIT_ASSIGNED_CONTEXT((#100,#101,#102))REPRESENTATION_CONTEXT('',''));\n\
#901=DIRECTION('',(1.,0.,0.));\n#903=DIRECTION('',(0.,0.,1.));\n\
#20=MANIFOLD_SOLID_BREP('Spindel',#21);\n#21=CLOSED_SHELL('',(#71,#72));\n\
#31=CARTESIAN_POINT('',(0.,0.,0.));\n#34=CARTESIAN_POINT('',(25.,0.,0.));\n\
#41=VERTEX_POINT('',#34);\n#51=AXIS2_PLACEMENT_3D('',#31,#903,#901);\n\
#56=CIRCLE('',#51,25.);\n#61=EDGE_CURVE('',#41,#41,#56,.T.);\n\
#66=PLANE('',#51);\n#69=TOROIDAL_SURFACE('',#51,10.,15.);\n\
#71=ADVANCED_FACE('',(#75),#66,.F.);\n#75=FACE_OUTER_BOUND('',#76,.T.);\n\
#76=EDGE_LOOP('',(#77));\n#77=ORIENTED_EDGE('',*,*,#61,.F.);\n\
#72=ADVANCED_FACE('',(#78),#69,.T.);\n#78=FACE_OUTER_BOUND('',#79,.T.);\n\
#79=EDGE_LOOP('',(#80));\n#80=ORIENTED_EDGE('',*,*,#61,.T.);\n\
ENDSEC;\nEND-ISO-10303-21;\n"
        .to_string()
}

/// Gedrehter Körper mit Spindel- oder Horntorus: Profil in der XZ-Ebene wie in den Kerntests.
fn spindle_solid(which: &str) -> Solid {
    use planora_kernel::{ProfileLoop, Segment};
    use planora_math::{DVec2, Frame, PI};
    let pv = (-10.0f64 / 15.0).acos();
    let h = 15.0 * pv.sin();
    let centre = DVec2::new(10.0, 0.0);
    let profile = match which {
        "apple" => ProfileLoop {
            start: DVec2::new(0.0, -h),
            segments: vec![Segment::Arc {
                center: centre,
                sweep: 2.0 * pv,
            }],
        },
        "half_spindle" => ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(25.0, 0.0),
                },
                Segment::Arc {
                    center: centre,
                    sweep: pv,
                },
            ],
        },
        _ => ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(20.0, 0.0),
                },
                Segment::Arc {
                    center: centre,
                    sweep: PI,
                },
            ],
        },
    };
    k().revolve(&profile, &Frame::WORLD).unwrap()
}

#[test]
fn revolved_spindle_body_export_is_unchanged() {
    // Gedrehte Körper mit Spindel-/Horntorus-Fläche schreibt der Schreiber heute nicht: Jeder
    // wird mit dem Grund „Torus mit kleinem Radius ≥ großem“ abgelehnt, `write_step` ergibt
    // `NothingToExport`. Muss nach Task 2 gleich bleiben. gemessen auf master b43afdaa
    for name in ["apple", "half_spindle", "horn"] {
        let s = spindle_solid(name);
        validate(&s).unwrap();
        let list = [body(name, &s)];
        match check_body(&list[0], &opts(), &Progress::new()) {
            Err(StepError::InvalidBody { name: n, reason }) => {
                assert_eq!(n, name);
                assert_eq!(reason, tr!("step-w-torus-self-intersecting"), "{name}");
            }
            other => panic!("{name}: {other:?}"),
        }
        let mut out = Vec::new();
        assert!(matches!(
            write_step(&list, &opts(), &mut out, &Progress::new()),
            Err(StepError::NothingToExport)
        ));
        assert!(out.is_empty(), "{name}: nichts geschrieben");
    }
    // Ein Ring-Torus (minor < major) mit Pol-freier Fläche wird weiter geschrieben: fester
    // Zeitpunkt, feste Namen, Zahl der Einträge, Länge und Schlüsselzeilen. Das fängt jede
    // Änderung am Torusweg des Schreibers (Task 2 darf ihn nicht berühren).
    // gemessen auf master b43afdaa
    let ring = {
        use planora_kernel::{ProfileLoop, Segment};
        use planora_math::{DVec2, Frame};
        // Boden R 8, Rundung r 2 um (8, 2) (Torus 8/2), Wand R 10, Deckel: ein Ring-Torus.
        let profile = ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(8.0, 0.0),
                },
                Segment::Arc {
                    center: DVec2::new(8.0, 2.0),
                    sweep: std::f64::consts::FRAC_PI_2,
                },
                Segment::Line {
                    to: DVec2::new(10.0, 8.0),
                },
                Segment::Line {
                    to: DVec2::new(0.0, 8.0),
                },
            ],
        };
        k().revolve(&profile, &Frame::WORLD).unwrap()
    };
    let (text, report) = export(&[body("Ring", &ring)]);
    let tori: Vec<String> = entities(&text)
        .into_iter()
        .filter(|(_, b)| b.starts_with("TOROIDAL_SURFACE("))
        .map(|(_, b)| b)
        .collect();
    // FNV-1a 64 über den ganzen Text (keine Abhängigkeit nötig).
    let fnv = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    assert_eq!(report.entities, 99);
    assert_eq!(text.len(), 4089);
    assert_eq!(count(&text, "ADVANCED_FACE"), 4);
    assert_eq!(tori, ["TOROIDAL_SURFACE('',#30,8.,2.)"]);
    assert_eq!(fnv, 0x98bf_ce95_bd5c_9811);
}

#[test]
fn spindle_torus_step_import_is_skipped_as_today() {
    // Der Import sieht heute keine Spindeltori: Die halbe Spindel von Hand (Torus 10/15,
    // Pol im Inneren der Fläche) wird mit dem Grund „Torus mit kleinem Radius ≥ großem“
    // ausgelassen; `seam.rs`, `topo.rs` und `weld.rs` kommen mit ihr nicht in Berührung.
    // Muss nach Task 2 gleich bleiben. gemessen auf master b43afdaa
    let file = StepFile::parse(
        half_spindle_step().into_bytes(),
        &ReadLimits::DEFAULT,
        &Progress::new(),
    )
    .expect("Datei lädt");
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).expect("Import");
    assert_eq!(imp.bodies.len(), 1);
    let b = &imp.bodies[0];
    assert_eq!((b.name.as_str(), b.faces), ("Spindel", 2));
    assert!(b.bounds.is_none());
    assert!(b.warnings.is_empty());
    assert_eq!(
        b.outcome.as_ref().err().map(String::as_str),
        Some(tr!("step-r-torus-self-intersecting").as_str())
    );
}

#[test]
fn step_test_files_read_as_today() {
    // Alle STEP-Testdateien lesen heute so (Körper, Flächen, Kanten, Ecken, Geschlecht); der
    // Validator ist grün. Muss nach Task 2 gleich bleiben (die Pole des Torus dürfen nichts
    // ändern, weil keine Datei einen Spindeltorus enthält). gemessen auf master b43afdaa
    let want: [(&str, &[&str]); 15] = [
        ("bore_halves.step", &["Ring:ok f6 e12 v8 g1"]),
        ("bore_seam.step", &["Ring:ok f4 e6 v4 g1"]),
        ("box_ap214.step", &["Würfel:ok f6 e12 v8 g0"]),
        (
            "freiform_platte_500.step",
            &["Freiformplatte:ok f490 e1464 v976 g484"],
        ),
        (
            "inch_assembly.step",
            &[
                "Block:ok f6 e12 v8 g0",
                "Block (2):ok f6 e12 v8 g0",
                "Stift:ok f3 e3 v2 g0",
            ],
        ),
        (
            "mapped_item.step",
            &["Teil:ok f6 e12 v8 g0", "Teil (2):ok f6 e12 v8 g0"],
        ),
        (
            "rational_bspline.step",
            &["Viertelzylinder:ok f5 e9 v6 g0", "Flansch:ok f3 e3 v2 g0"],
        ),
        (
            "revolution_extrusion.step",
            &[
                "Welle:ok f3 e3 v2 g0",
                "Kegelstumpf:ok f3 e3 v2 g0",
                "Profil:ok f6 e12 v8 g0",
            ],
        ),
        (
            "seamless.step",
            &[
                "Zylinder:ok f3 e5 v4 g0",
                "Kugel:ok f1 e1 v2 g0",
                "Ring:ok f1 e2 v1 g1",
                "Kegel:ok f2 e2 v2 g0",
                "Kappe:ok f2 e2 v2 g0",
                "Haube:ok f2 e2 v2 g0",
                "Schale:ok f2 e2 v2 g0",
            ],
        ),
        (
            "seamless_torus.step",
            &[
                "Welle:ok f4 e7 v5 g0",
                "Kehle:ok f4 e8 v6 g1",
                "Bogen:ok f3 e3 v2 g0",
            ],
        ),
        (
            "seamless_torus_reverse.step",
            &[
                "Fuss:ok f6 e11 v8 g0",
                "Rohr:ok f4 e6 v4 g1",
                "Hohl:ok f2 e3 v3 g1",
                "Meridian:ok f1 e2 v1 g1",
            ],
        ),
        (
            "sphere_vertex_loop.step",
            &["Kugel:ok f1 e1 v2 g0", "Kuppel:ok f3 e4 v3 g0"],
        ),
        ("split_vertices.step", &["Quader:ok f6 e12 v8 g0"]),
        (
            "void_box.step",
            &[
                "Hohlquader:ok f7 e13 v10 g0",
                "Zwei Quader:ok f6 e12 v8 g0",
                "Zwei Quader (2):ok f6 e12 v8 g0",
                "Ringhöhle:ok f7 e14 v9 g1",
            ],
        ),
        // Eigener normalisierter Text (c914784e) mit zwei Stücken: beim Import je MSB ein Körper.
        (
            "zwei_quader_normal_c914784e.step",
            &[
                "Zwei Quader:ok f6 e12 v8 g0",
                "Zwei Quader (2):ok f6 e12 v8 g0",
            ],
        ),
    ];
    let dir: std::path::PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "data"]
        .iter()
        .collect();
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort();
    let listed: Vec<&str> = want.iter().map(|(n, _)| *n).collect();
    assert_eq!(on_disk, listed, "Liste der Testdateien");
    for (name, bodies) in want {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let file = StepFile::parse(bytes, &ReadLimits::DEFAULT, &Progress::new())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let got: Vec<String> = imp
            .bodies
            .iter()
            .map(|b| {
                let n = b.outcome.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
                let r = validate(&n.solid).unwrap_or_else(|e| panic!("{name}: {e}"));
                format!(
                    "{}:ok f{} e{} v{} g{}",
                    b.name, r.faces, r.edges, r.vertices, r.genus
                )
            })
            .collect();
        assert_eq!(got, bodies, "{name}");
    }
}

/// Eckenschleife (TP 5a, Ecke eines Körpers im Inneren einer Fläche): Im eigenen
/// normalisierten Text (eine Schale, Klemmecke erhalten) bekommt die Fläche einen `FACE_BOUND`
/// mit `VERTEX_LOOP` statt einer Kante der Länge 0. Der Export trennt den Körper dagegen wie
/// Fusion in zwei Volumen (siehe `nonmanifold.rs`).
#[test]
fn a_vertex_loop_is_written_as_vertex_loop() {
    use planora_kernel::BoolOp;
    use planora_math::{DMat4, DQuat};
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let tip = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    let tip = k()
        .transform(&tip, &DMat4::from_translation(DVec3::new(10.0, 5.0, 5.0)))
        .unwrap();
    let s = k().boolean(&cube(10.0), &tip, BoolOp::Union).unwrap();
    let n = normalize(&s, "Spitze").unwrap_or_else(|e| panic!("{e}"));
    let text = n.text;
    assert_eq!(text.matches("ADVANCED_FACE(").count(), 12);
    let es = entities(&text);
    let vl: Vec<u64> = es
        .iter()
        .filter(|(_, t)| t.starts_with("VERTEX_LOOP("))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(vl.len(), 1, "{text}");
    assert!(
        es.iter()
            .any(|(_, t)| t.starts_with("FACE_BOUND(") && t.contains(&format!("#{},", vl[0])))
    );
    // Keine Kante der Länge 0 in der Datei: 24 Kanten der beiden Würfel.
    assert_eq!(text.matches("EDGE_CURVE(").count(), 24);
    // Zurückgelesen: wieder ein Körper mit einer Schale und der Eckenschleife.
    let back = read_normal_body(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (back.faces.len(), back.edges.len(), back.shells.len()),
        (12, 25, 1)
    );
    assert!(validate(&back).is_ok());
}

/// Schlitz (TP 5a, Kante eines Körpers strikt im Inneren einer Fläche): Im eigenen
/// normalisierten Text bekommt die Fläche x = 10 einen `FACE_BOUND` mit einem `EDGE_LOOP`, der
/// dieselbe Kante hin und zurück benutzt; das Zurücklesen ergibt wieder einen gültigen Körper
/// mit einer Schale. Der Export trennt den Körper wie Fusion (siehe `nonmanifold.rs`).
#[test]
fn a_slit_is_written_as_an_edge_loop_with_the_edge_twice() {
    use planora_kernel::BoolOp;
    use planora_math::DMat4;
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    for (h, z) in [(5.0, 2.0), (10.0, 5.0)] {
        let b = k().make_box(DVec3::new(5.0, 5.0, h)).unwrap();
        let c = k().transform(&b, &r).unwrap();
        let corner = r.transform_point3(DVec3::new(0.0, 5.0, 0.0));
        let p = k()
            .transform(
                &c,
                &DMat4::from_translation(DVec3::new(10.0, 5.0, z) - corner),
            )
            .unwrap();
        let s = k().boolean(&cube(10.0), &p, BoolOp::Union).unwrap();
        let (faces, edges) = (s.faces.len(), s.edges.len());
        let text = normalize(&s, "Schlitz")
            .unwrap_or_else(|e| panic!("{e}"))
            .text;
        assert_eq!(
            (
                text.matches("ADVANCED_FACE(").count(),
                text.matches("EDGE_CURVE(").count()
            ),
            (faces, edges)
        );
        let es = entities(&text);
        let twice = es.iter().any(|(_, t)| {
            t.starts_with("EDGE_LOOP(") && {
                let refs: Vec<&str> = t.split('#').skip(1).collect();
                refs.len() >= 2 && {
                    let oe = |r: &str| {
                        r.trim_end_matches(|ch: char| !ch.is_ascii_digit())
                            .to_string()
                    };
                    let ids: Vec<String> = refs.iter().map(|r| oe(r)).collect();
                    // Zwei orientierte Kanten derselben Kante (verschiedene ORIENTED_EDGE).
                    let edge_of = |id: &str| {
                        es.iter()
                            .find(|(n, _)| n.to_string() == id)
                            .and_then(|(_, t)| {
                                t.split('#')
                                    .nth(1)
                                    .map(|x| x.split(',').next().unwrap_or("").to_string())
                            })
                    };
                    let mut e: Vec<_> = ids.iter().filter_map(|i| edge_of(i)).collect();
                    let n = e.len();
                    e.sort();
                    e.dedup();
                    e.len() < n
                }
            }
        });
        assert!(twice, "{text}");
        let back = read_normal_body(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (back.faces.len(), back.edges.len(), back.shells.len()),
            (faces, edges, 1)
        );
        assert!(validate(&back).is_ok());
        // Folge-Boolean auf dem zurückgelesenen Körper: Prisma wieder weg, Schlitz weg (6/12/8).
        let cut = k().boolean(&back, &p, BoolOp::Difference).unwrap();
        let r = validate(&cut).unwrap();
        assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8), "h = {h}");
    }
}
