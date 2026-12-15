//! Körper, die sich nur an geraden Kanten oder Ecken berühren (nicht-mannigfaltige Kanten):
//! Export wie Fusion je Volumen ein `MANIFOLD_SOLID_BREP`, Import einer Datei mit einer
//! `CLOSED_SHELL` und vierfach benutzter Kante als ein Körper.

mod common;

use common::export;
use planora_exchange::Progress;
use planora_kernel::boolean::BoolOp;
use planora_kernel::{AnalyticKernel, Kernel, Solid, validate};
use planora_math::{DMat4, DQuat, DVec3};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_step::{ImportOptions, ImportedBody, StepFile, import_bodies};
use std::collections::HashMap;
use std::fmt::Write as _;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn union(a: &Solid, b: &Solid) -> Solid {
    let s = k().boolean(a, b, BoolOp::Union).unwrap();
    validate(&s).unwrap_or_else(|e| panic!("Prüfung: {e}"));
    s
}

/// Zwei Würfel 10, die sich nur an der Kante x = y = 10 berühren: ein Körper, eine Schale.
fn edge_on_edge() -> Solid {
    let s = union(
        &cube(10.0),
        &moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
    );
    assert_eq!(s.shells.len(), 1);
    assert_eq!(validate(&s).unwrap().nonmanifold_edges, 1);
    s
}

/// Würfel 10 mit Schlitz: ein um 45° gedrehtes Prisma (Seite 5, z = 2 … 7) berührt die Fläche
/// x = 10 nur mit einer Kante.
fn slit_body() -> Solid {
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let b = k().make_box(DVec3::new(5.0, 5.0, 5.0)).unwrap();
    let c = k().transform(&b, &r).unwrap();
    let corner = r.transform_point3(DVec3::new(0.0, 5.0, 0.0));
    union(&cube(10.0), &moved(&c, DVec3::new(10.0, 5.0, 2.0) - corner))
}

/// Würfel 10 und ein Würfel 10, dessen Ecke die Fläche x = 10 in (10, 5, 5) berührt
/// (Eckenschleife).
fn apex_body() -> Solid {
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let c = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    let s = union(&cube(10.0), &moved(&c, DVec3::new(10.0, 5.0, 5.0)));
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| f.inner.iter().any(|l| s.is_vertex_loop(l)))
    );
    s
}

fn volume(s: &Solid) -> f64 {
    let mesh = tessellate(
        s,
        &TessellationOptions {
            chord_tolerance: 0.01,
        },
    )
    .unwrap();
    mass_properties(&mesh).volume
}

fn import_all(text: &str) -> Vec<ImportedBody> {
    let file = StepFile::parse(
        text.as_bytes().to_vec(),
        &planora_step::ReadLimits::DEFAULT,
        &Progress::new(),
    )
    .expect("Datei lädt");
    import_bodies(&file, &ImportOptions::default(), &Progress::new())
        .expect("Import")
        .bodies
}

fn import(text: &str) -> Vec<Solid> {
    import_all(text)
        .iter()
        .map(|b| match &b.outcome {
            Ok(n) => n.solid.clone(),
            Err(e) => panic!("„{}“ ausgelassen: {e}", b.name),
        })
        .collect()
}

#[test]
fn export_nm_body_writes_two_manifold_solids() {
    let s = edge_on_edge();
    let (text, report) = export(&[("Zwei", &s)]);
    assert_eq!(report.bodies, 1);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    assert_eq!(text.matches("CLOSED_SHELL(").count(), 2);
    assert_eq!(report.faces, 12);
}

#[test]
fn roundtrip_gives_two_bodies() {
    let (text, _) = export(&[("Zwei", &edge_on_edge())]);
    let bodies = import(&text);
    assert_eq!(bodies.len(), 2);
    for b in &bodies {
        let r = validate(b).unwrap();
        assert_eq!((r.faces, r.nonmanifold_edges), (6, 0));
        assert!((volume(b) - 1000.0).abs() < 1e-6, "{}", volume(b));
    }
}

/// Ecke auf Ecke: zwei Volumen, je 1000 mm³.
#[test]
fn corner_on_corner_exports_two_solids() {
    let s = union(&cube(10.0), &moved(&cube(10.0), DVec3::splat(10.0)));
    assert_eq!(validate(&s).unwrap().nonmanifold_vertices, 1);
    let (text, _) = export(&[("Ecke", &s)]);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    let bodies = import(&text);
    assert_eq!(bodies.len(), 2);
    assert!(bodies.iter().all(|b| (volume(b) - 1000.0).abs() < 1e-6));
}

/// Schlitz und Eckenschleife hängen nur an der Berührung: Sie fallen beim Trennen weg, jedes
/// Teil ist ein gewöhnlicher Körper (der Würfel wieder mit sechs Flächen ohne innere Schleifen).
#[test]
fn slits_and_vertex_loops_vanish_in_the_exported_pieces() {
    for (label, s) in [("Schlitz", slit_body()), ("Ecke", apex_body())] {
        let (text, _) = export(&[(label, &s)]);
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2, "{label}");
        assert!(!text.contains("VERTEX_LOOP("), "{label}");
        assert!(!text.contains("FACE_BOUND('',"), "{label}: innere Schleife");
        let bodies = import(&text);
        assert_eq!(bodies.len(), 2, "{label}");
        let cube = bodies
            .iter()
            .find(|b| (volume(b) - 1000.0).abs() < 1e-6)
            .unwrap_or_else(|| panic!("{label}: kein Würfel"));
        let r = validate(cube).unwrap();
        assert_eq!(r.faces, 6, "{label}");
        assert!(
            cube.faces.iter().all(|(_, f)| f.inner.is_empty()),
            "{label}"
        );
        let total: f64 = bodies.iter().map(volume).sum();
        assert!((total - volume(&s)).abs() < 1e-6, "{label}: {total}");
    }
}

/// Wie Fusion: Jeder `MANIFOLD_SOLID_BREP` einer Darstellung wird ein eigener Körper, auch ohne
/// Berührung; die Namen werden eindeutig („Name“, „Name (2)“).
#[test]
fn separate_pieces_without_contact_become_two_bodies() {
    let s = union(&cube(4.0), &moved(&cube(3.0), DVec3::X * 10.0));
    assert_eq!(s.shells.len(), 2);
    let (text, _) = export(&[("Zwei", &s)]);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    let imported = import_all(&text);
    let names: Vec<&str> = imported.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Zwei", "Zwei (2)"]);
    let volumes: Vec<f64> = imported
        .iter()
        .map(|b| volume(&b.outcome.as_ref().unwrap().solid).round())
        .collect();
    assert_eq!(volumes, [64.0, 27.0], "Reihenfolge der Datei");
}

/// Ein Körper mit Hohlraum bleibt ein Körper (`BREP_WITH_VOIDS` ist ein Eintrag).
#[test]
fn a_brep_with_voids_stays_one_body() {
    let s = k()
        .boolean(
            &cube(10.0),
            &moved(&cube(2.0), DVec3::splat(4.0)),
            BoolOp::Difference,
        )
        .unwrap();
    let (text, _) = export(&[("Hohl", &s)]);
    let bodies = import(&text);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].shells.len(), 2);
}

/// Viele Volumen in einer Darstellung: je eines ein Körper, ohne paarweise Prüfung.
#[test]
fn many_pieces_become_many_bodies() {
    let mut s = cube(1.0);
    for i in 1..12 {
        s = union(&s, &moved(&cube(1.0), DVec3::X * (2.0 * i as f64)));
    }
    assert_eq!(s.shells.len(), 12);
    let (text, _) = export(&[("Reihe", &s)]);
    assert_eq!(import(&text).len(), 12);
}

/// Gewöhnliche Körper bleiben ein `MANIFOLD_SOLID_BREP` (der Text ändert sich nicht).
#[test]
fn an_ordinary_body_stays_one_solid() {
    let (text, _) = export(&[("Würfel", &cube(10.0))]);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
}

/// Schreibt einen Körper aus ebenen Vielecken als STEP-Text mit EINER `CLOSED_SHELL`; jede
/// Kante (Paar von Punkten) wird einmal als `EDGE_CURVE` geschrieben und von allen Flächen
/// benutzt, die sie haben. Die Vielecke laufen von außen gesehen gegen den Uhrzeigersinn.
fn polygon_shell(points: &[DVec3], faces: &[Vec<usize>]) -> String {
    let mut out = String::new();
    let mut n = 100;
    let mut push = |out: &mut String, s: String| -> usize {
        n += 1;
        writeln!(out, "#{n}={s};").unwrap();
        n
    };
    let p = |v: DVec3| format!("({:.6},{:.6},{:.6})", v.x, v.y, v.z);
    let vertices: Vec<usize> = points
        .iter()
        .map(|&v| {
            let c = push(&mut out, format!("CARTESIAN_POINT('',{})", p(v)));
            push(&mut out, format!("VERTEX_POINT('',#{c})"))
        })
        .collect();
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    let mut face_ids = Vec::new();
    for f in faces {
        let mut oriented = Vec::new();
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            let key = (a.min(b), a.max(b));
            let ec = match edges.get(&key) {
                Some(&e) => e,
                None => {
                    let (s, t) = (points[key.0], points[key.1]);
                    let c = push(&mut out, format!("CARTESIAN_POINT('',{})", p(s)));
                    let d = push(
                        &mut out,
                        format!("DIRECTION('',{})", p((t - s).normalize())),
                    );
                    let v = push(&mut out, format!("VECTOR('',#{d},{:.6})", s.distance(t)));
                    let l = push(&mut out, format!("LINE('',#{c},#{v})"));
                    let e = push(
                        &mut out,
                        format!(
                            "EDGE_CURVE('',#{},#{},#{l},.T.)",
                            vertices[key.0], vertices[key.1]
                        ),
                    );
                    edges.insert(key, e);
                    e
                }
            };
            let dir = if a == key.0 { ".T." } else { ".F." };
            oriented.push(push(&mut out, format!("ORIENTED_EDGE('',*,*,#{ec},{dir})")));
        }
        let list: Vec<String> = oriented.iter().map(|o| format!("#{o}")).collect();
        let lp = push(&mut out, format!("EDGE_LOOP('',({}))", list.join(",")));
        let bound = push(&mut out, format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let (a, b, c) = (points[f[0]], points[f[1]], points[f[2]]);
        let normal = (b - a).cross(c - a).normalize();
        let x = (b - a).normalize();
        let o = push(&mut out, format!("CARTESIAN_POINT('',{})", p(a)));
        let z = push(&mut out, format!("DIRECTION('',{})", p(normal)));
        let xd = push(&mut out, format!("DIRECTION('',{})", p(x)));
        let ax = push(&mut out, format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{xd})"));
        let plane = push(&mut out, format!("PLANE('',#{ax})"));
        face_ids.push(push(
            &mut out,
            format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"),
        ));
    }
    let list: Vec<String> = face_ids.iter().map(|o| format!("#{o}")).collect();
    let shell = push(&mut out, format!("CLOSED_SHELL('',({}))", list.join(",")));
    let solid = push(&mut out, format!("MANIFOLD_SOLID_BREP('Klemme',#{shell})"));
    format!(
        "ISO-10303-21;\n/* Selbst geschrieben für die Tests von PlanoraCAD (GPL-3.0-only). */\n\
         HEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('x.step','2026-12-15T00:00:00',(''),(''),'','','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n\
         #9=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{solid}),#15);\n\
         #10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
         #15=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#10))\
         REPRESENTATION_CONTEXT('',''));\n{out}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// Punkte und Flächen eines achsparallelen Quaders (Flächen von außen gegen den Uhrzeigersinn),
/// Punktnummern ab `base`.
fn box_polygons(lo: DVec3, hi: DVec3, base: usize) -> (Vec<DVec3>, Vec<Vec<usize>>) {
    let pts = (0..8)
        .map(|i| {
            DVec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect();
    let faces = [
        [0, 2, 3, 1], // z = lo
        [4, 5, 7, 6], // z = hi
        [0, 1, 5, 4], // y = lo
        [2, 6, 7, 3], // y = hi
        [0, 4, 6, 2], // x = lo
        [1, 3, 7, 5], // x = hi
    ]
    .iter()
    .map(|f| f.iter().map(|i| i + base).collect())
    .collect();
    (pts, faces)
}

#[test]
fn import_single_closed_shell_with_pinch_edge() {
    let (mut pts, mut faces) = box_polygons(DVec3::ZERO, DVec3::splat(10.0), 0);
    let (pts_b, faces_b) =
        box_polygons(DVec3::new(10.0, 10.0, 0.0), DVec3::new(20.0, 20.0, 10.0), 8);
    pts.extend(pts_b);
    faces.extend(faces_b);
    // Die Kante x = y = 10 des zweiten Würfels ist die des ersten: Punkte 8 und 12 sind 3 und 7.
    let same = |i: usize| match i {
        8 => 3,
        12 => 7,
        i => i,
    };
    let faces: Vec<Vec<usize>> = faces
        .iter()
        .map(|f| f.iter().map(|&i| same(i)).collect())
        .collect();
    let text = polygon_shell(&pts, &faces);
    assert_eq!(text.matches("CLOSED_SHELL(").count(), 1);
    assert_eq!(text.matches("EDGE_CURVE(").count(), 23);
    let bodies = import(&text);
    assert_eq!(bodies.len(), 1);
    let r = validate(&bodies[0]).unwrap();
    assert_eq!((r.faces, r.nonmanifold_edges), (12, 1));
    assert!((volume(&bodies[0]) - 2000.0).abs() < 1e-6);
}
