//! Dateien im Stil von OpenCASCADE (FreeCAD): Sie nennen 1.E-07 als Genauigkeit, halten sie aber
//! je Kante und Ecke nicht immer ein. Gelesen werden sie bis 0,001 mm Abweichung
//! ([`planora_step::read::heal`]), in jeder Längeneinheit, ohne dass kleine Teile verfallen.
//!
//! Alle Texte entstehen hier selbst.

use std::fmt::Write as _;

use planora_exchange::Progress;
use planora_kernel::{Solid, validate};
use planora_math::PI;
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};

/// Längeneinheit des Textes.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Mm,
    Inch,
    Metre,
}

impl Unit {
    fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Inch => 25.4,
            Unit::Metre => 1000.0,
        }
    }
}

/// Zylinder, wie OpenCASCADE ihn schreibt: Nahtkante (`SEAM_CURVE`), Kanten mit Kurven auf den
/// Flächen (`SURFACE_CURVE` mit `PCURVE`). Maße und Abweichungen in mm.
#[derive(Clone, Copy)]
struct Can {
    unit: Unit,
    r: f64,
    h: f64,
    /// So viel größer ist der Kreis oben als der Zylinder.
    rim_off: f64,
    /// So weit liegt die obere Ecke radial außerhalb.
    corner_off: f64,
    uncertainty: &'static str,
}

impl Can {
    const EXACT: Can = Can {
        unit: Unit::Mm,
        r: 10.0,
        h: 20.0,
        rim_off: 0.0,
        corner_off: 0.0,
        uncertainty: "1.E-07",
    };

    fn text(self) -> String {
        let len = |mm: f64| format!("{:.15E}", mm / self.unit.mm());
        let (r, h) = (len(self.r), len(self.h));
        let rim = len(self.r + self.rim_off);
        let corner = len(self.r + self.corner_off);
        let mut s = String::from(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Probe im Stil von OpenCASCADE'),'2;1');\n\
             FILE_NAME('probe','2026-12-30T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n",
        );
        let _ = write!(
            s,
            "#1 = APPLICATION_PROTOCOL_DEFINITION('international standard',
  'automotive_design',2000,#2);
#2 = APPLICATION_CONTEXT(
  'core data for automotive mechanical design processes');
#3 = SHAPE_DEFINITION_REPRESENTATION(#4,#10);
#4 = PRODUCT_DEFINITION_SHAPE('','',#5);
#5 = PRODUCT_DEFINITION('design','',#6,#9);
#6 = PRODUCT_DEFINITION_FORMATION('','',#7);
#7 = PRODUCT('Probe','Probe','',(#8));
#8 = PRODUCT_CONTEXT('',#2,'mechanical');
#9 = PRODUCT_DEFINITION_CONTEXT('part definition',#2,'design');
#10 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#11,#15),#200);
#11 = AXIS2_PLACEMENT_3D('',#12,#13,#14);
#12 = CARTESIAN_POINT('',(0.,0.,0.));
#13 = DIRECTION('',(0.,0.,1.));
#14 = DIRECTION('',(1.,0.,-0.));
#15 = MANIFOLD_SOLID_BREP('',#16);
#16 = CLOSED_SHELL('',(#17,#80,#90));
#17 = ADVANCED_FACE('',(#18),#30,.T.);
#18 = FACE_BOUND('',#19,.F.);
#19 = EDGE_LOOP('',(#20,#21,#22,#23));
#20 = ORIENTED_EDGE('',*,*,#40,.F.);
#21 = ORIENTED_EDGE('',*,*,#50,.T.);
#22 = ORIENTED_EDGE('',*,*,#60,.T.);
#23 = ORIENTED_EDGE('',*,*,#50,.F.);
#30 = CYLINDRICAL_SURFACE('',#11,{r});
#33 = CARTESIAN_POINT('',(0.,0.,{h}));
#34 = AXIS2_PLACEMENT_3D('',#33,#13,#14);
#35 = PLANE('',#11);
#36 = PLANE('',#34);
#40 = EDGE_CURVE('',#41,#41,#43,.T.);
#41 = VERTEX_POINT('',#42);
#42 = CARTESIAN_POINT('',({r},0.,0.));
#43 = SURFACE_CURVE('',#44,(#45,#46),.PCURVE_S1.);
#44 = CIRCLE('',#11,{r});
#45 = PCURVE('',#30,#100);
#46 = PCURVE('',#35,#110);
#50 = EDGE_CURVE('',#41,#61,#51,.T.);
#51 = SEAM_CURVE('',#52,(#55,#56),.PCURVE_S1.);
#52 = LINE('',#42,#53);
#53 = VECTOR('',#13,1.);
#55 = PCURVE('',#30,#120);
#56 = PCURVE('',#30,#130);
#60 = EDGE_CURVE('',#61,#61,#63,.T.);
#61 = VERTEX_POINT('',#62);
#62 = CARTESIAN_POINT('',({corner},0.,{h}));
#63 = SURFACE_CURVE('',#64,(#65,#66),.PCURVE_S1.);
#64 = CIRCLE('',#34,{rim});
#65 = PCURVE('',#30,#140);
#66 = PCURVE('',#36,#110);
#80 = ADVANCED_FACE('',(#81),#35,.F.);
#81 = FACE_BOUND('',#82,.F.);
#82 = EDGE_LOOP('',(#83));
#83 = ORIENTED_EDGE('',*,*,#40,.T.);
#90 = ADVANCED_FACE('',(#91),#36,.T.);
#91 = FACE_BOUND('',#92,.T.);
#92 = EDGE_LOOP('',(#93));
#93 = ORIENTED_EDGE('',*,*,#60,.T.);
"
        );
        // Kurven auf den Flächen: (Winkel, Höhe) auf dem Mantel, ein Kreis auf den Deckeln.
        for (id, from, dir) in [
            (100, "0.,0.".to_string(), "1.,0."),
            (120, "0.,0.".to_string(), "0.,1."),
            (130, "6.28318530718,0.".to_string(), "0.,1."),
            (140, format!("0.,{h}"), "1.,0."),
        ] {
            let (a, b, c, d, e) = (id + 1, id + 2, id + 3, id + 4, id + 5);
            let _ = write!(
                s,
                "#{id} = DEFINITIONAL_REPRESENTATION('',(#{a}),#{e});
#{a} = LINE('',#{b},#{c});
#{b} = CARTESIAN_POINT('',({from}));
#{c} = VECTOR('',#{d},1.);
#{d} = DIRECTION('',({dir}));
#{e} = ( GEOMETRIC_REPRESENTATION_CONTEXT(2)
PARAMETRIC_REPRESENTATION_CONTEXT() REPRESENTATION_CONTEXT('2D SPACE',''
  ) );
"
            );
        }
        let _ = write!(
            s,
            "#110 = DEFINITIONAL_REPRESENTATION('',(#111),#105);
#111 = CIRCLE('',#112,{r});
#112 = AXIS2_PLACEMENT_2D('',#113,#114);
#113 = CARTESIAN_POINT('',(0.,0.));
#114 = DIRECTION('',(1.,0.));
#200 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3)
GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#204)) GLOBAL_UNIT_ASSIGNED_CONTEXT
((#201,#202,#203)) REPRESENTATION_CONTEXT('Context #1',
  '3D Context with UNIT and UNCERTAINTY') );
#202 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#203 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#204 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#201,
  'distance_accuracy_value','confusion accuracy');
{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.uncertainty,
            match self.unit {
                Unit::Mm => "#201 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n",
                Unit::Metre => "#201 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n",
                Unit::Inch =>
                    "#201 = ( CONVERSION_BASED_UNIT('INCH',#205) LENGTH_UNIT() NAMED_UNIT(#207) );
#205 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#206);
#206 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#207 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n",
            }
        );
        s
    }
}

/// Liest den einzigen Körper: Ergebnis und Warnungen.
fn read(text: &str) -> (Result<Solid, String>, Vec<String>) {
    let progress = Progress::new();
    let file = StepFile::parse(text.as_bytes().to_vec(), &ReadLimits::DEFAULT, &progress).unwrap();
    let mut import = import_bodies(&file, &ImportOptions::default(), &progress).unwrap();
    assert_eq!(import.bodies.len(), 1);
    let b = import.bodies.remove(0);
    (b.outcome.map(|n| n.solid.clone()), b.warnings)
}

fn healed(warnings: &[String]) -> bool {
    warnings.iter().any(|w| w.contains("nachgezogen"))
}

fn volume(s: &Solid, chord: f64) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: chord,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Der gelesene Zylinder: gültig, richtige Größe, Ecken und Kanten genau auf ihren Flächen.
fn check_can(can: Can, what: &str) -> Vec<String> {
    let (body, warnings) = read(&can.text());
    let body = body.unwrap_or_else(|e| panic!("{what}: {e}"));
    validate(&body).unwrap();
    let want = PI * can.r * can.r * can.h;
    let v = volume(&body, can.r * 1e-4);
    assert!((v - want).abs() < 2e-3 * want, "{what}: {v} statt {want}");
    for (_, f) in body.faces.iter() {
        for h in f
            .outer
            .half_edges
            .iter()
            .chain(f.inner.iter().flat_map(|l| &l.half_edges))
        {
            let e = &body.edges[h.edge];
            for i in 0..=20 {
                let p = e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 20.0);
                let d = f.surface.implicit(p).abs();
                assert!(d <= 1e-5, "{what}: Kante {d} neben der Fläche");
            }
            for (t, v) in [(e.t0, e.start), (e.t1, e.end)] {
                let d = e.curve.point(t).distance(body.vertices[v].point);
                assert!(d <= 1e-5, "{what}: Ecke {d} neben der Kante");
            }
        }
    }
    warnings
}

#[test]
fn an_exact_file_is_read_without_healing() {
    for unit in [Unit::Mm, Unit::Inch, Unit::Metre] {
        let w = check_can(Can { unit, ..Can::EXACT }, "genau");
        assert!(!healed(&w), "{w:?}");
    }
}

/// Der obere Kreis liegt neben dem Zylinder; die Datei nennt 1.E-07 in ihrer Einheit.
#[test]
fn edges_off_their_faces_are_healed_in_every_unit() {
    for (unit, name) in [
        (Unit::Mm, "mm"),
        (Unit::Inch, "Zoll"),
        (Unit::Metre, "Meter"),
    ] {
        for off in [1e-4, 9e-4] {
            let can = Can {
                unit,
                rim_off: off,
                ..Can::EXACT
            };
            let w = check_can(can, &format!("{name}, {off}"));
            assert!(healed(&w), "{name}, {off}: {w:?}");
        }
    }
}

/// Alle Kanten liegen genau, nur die Ecke sitzt daneben.
#[test]
fn corners_off_their_edges_are_healed() {
    for unit in [Unit::Mm, Unit::Inch, Unit::Metre] {
        for off in [2e-4, 9e-4] {
            let can = Can {
                unit,
                corner_off: off,
                ..Can::EXACT
            };
            let w = check_can(can, &format!("Ecke {off}"));
            assert!(healed(&w), "{off}: {w:?}");
        }
    }
}

/// Die Grenze bleibt in mm gleich, egal welche Einheit die Datei hat.
#[test]
fn more_than_a_micron_beyond_a_fine_accuracy_is_refused() {
    for unit in [Unit::Mm, Unit::Inch, Unit::Metre] {
        for can in [
            Can {
                unit,
                rim_off: 2e-3,
                ..Can::EXACT
            },
            Can {
                unit,
                corner_off: 2e-3,
                ..Can::EXACT
            },
        ] {
            let why = read(&can.text()).0.unwrap_err();
            assert!(why.contains("liegt nicht auf"), "{why}");
        }
    }
}

/// Ein Zylinder von 0,02 mm: Verschoben wird höchstens ein Zehntel seiner Kanten.
#[test]
fn a_tiny_part_keeps_its_shape() {
    let tiny = Can {
        r: 0.01,
        h: 0.02,
        ..Can::EXACT
    };
    assert!(!healed(&check_can(tiny, "winzig, genau")));
    let near = Can {
        rim_off: 1e-4,
        ..tiny
    };
    assert!(healed(&check_can(near, "winzig")));
    // 0,0009 mm sind auf 0,003 mm Radius ein anderes Teil, kein Rundungsfehler.
    let other = Can {
        r: 0.003,
        rim_off: 9e-4,
        ..tiny
    };
    read(&other.text()).0.unwrap_err();
}
