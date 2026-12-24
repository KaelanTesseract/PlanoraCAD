//! Elliptische Zylinder und Kegel (TP 9 E3): gezogene Ellipse und rationale Freiformfläche, geprüft
//! mit dem eigenen Leser der Tests und mit dem Import.

mod common;

use common::{checked, export};
use planora_exchange::Progress;
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Solid, SurfaceKind, validate};
use planora_math::{DMat4, DVec3};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies, read_normal_body};
use std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn squeezed(s: &Solid, factors: DVec3) -> Solid {
    s.scaled(DVec3::ZERO, factors).unwrap()
}

fn cut(a: &Solid, b: &Solid, op: BoolOp) -> Solid {
    k().boolean(a, b, op).unwrap()
}

/// Ganze, gelochte, angeschnittene und geschlitzte Mäntel; die Naht liegt je nach Streckung am Ende
/// der großen oder der kleinen Halbachse. Dazu eine elliptische Bohrung (Fläche nach innen).
fn bodies() -> Vec<(String, Solid)> {
    let tilt = at(4.0, -3.0, 2.0) * DMat4::from_rotation_x(0.6) * DMat4::from_rotation_y(0.4);
    let (wide, narrow) = (DVec3::new(1.0, 0.4, 1.0), DVec3::new(1.0, 2.5, 1.2));
    let post = k().make_cylinder(5.0, 12.0).unwrap();
    let cone = k().make_cone(5.0, 12.0).unwrap();
    let drill = k()
        .make_cylinder(1.0, 40.0)
        .unwrap()
        .transformed(&(at(0.7, 20.0, 4.0) * DMat4::from_rotation_x(0.5 * PI)))
        .unwrap();
    let block = |lo: DVec3, hi: DVec3| {
        k().make_box(hi - lo)
            .unwrap()
            .transformed(&DMat4::from_translation(lo))
            .unwrap()
    };
    let slice = block(DVec3::new(-20.0, -20.0, 3.0), DVec3::new(20.0, 20.0, 8.0));
    let part = block(DVec3::new(-3.0, -20.0, -1.0), DVec3::new(20.0, 0.7, 20.0));
    let plate = block(DVec3::new(-15.0, -15.0, 2.0), DVec3::new(15.0, 15.0, 6.0));
    let mut out = vec![
        ("Zylinder quer", squeezed(&post, wide)),
        ("Zylinder längs", squeezed(&post, narrow)),
        ("Kegel quer", squeezed(&cone, wide)),
        ("Kegel längs", squeezed(&cone, narrow)),
        (
            "Bohrung",
            cut(&plate, &squeezed(&post, wide), BoolOp::Difference),
        ),
        (
            "Trichter",
            cut(&plate, &squeezed(&cone, narrow), BoolOp::Difference),
        ),
        (
            "Kegelstumpf",
            cut(&squeezed(&cone, narrow), &slice, BoolOp::Intersection),
        ),
        (
            "Zylinder gelocht",
            cut(&squeezed(&post, wide), &drill, BoolOp::Difference),
        ),
        (
            "Kegel gelocht",
            cut(&squeezed(&cone, wide), &drill, BoolOp::Difference),
        ),
        (
            "Zylinderteil",
            cut(&squeezed(&post, wide), &part, BoolOp::Intersection),
        ),
        (
            "Kegelteil",
            cut(&squeezed(&cone, wide), &part, BoolOp::Intersection),
        ),
        (
            "Kegelteil über der Naht",
            cut(&squeezed(&cone, narrow), &part, BoolOp::Difference),
        ),
    ];
    let turned: Vec<_> = out
        .iter()
        .map(|(n, s)| (*n, s.transformed(&tilt).unwrap()))
        .collect();
    out.extend(turned);
    let mut out: Vec<(String, Solid)> = out.into_iter().map(|(n, s)| (n.into(), s)).collect();
    out.extend(oblique_cuts());
    out
}

/// Zylinder, schräg zur Achse angeschnitten: Der höchste und der tiefste Punkt der Schnittellipse
/// liegt mitten in der Kante, nicht an einer Ecke.
fn oblique_cuts() -> Vec<(String, Solid)> {
    let post = k().make_cylinder(5.0, 12.0).unwrap();
    let mut out = Vec::new();
    for factor in [0.4, 0.8, 2.0] {
        let oval = squeezed(&post, DVec3::new(1.0, factor, 1.0));
        for turn in 0..12 {
            let angle = f64::from(turn) * 0.52 + 0.1;
            for offset in [-1.5, 0.7] {
                let corner = DVec3::new(offset * factor.min(1.0), -20.0, -20.0);
                let size = DVec3::new(20.0 - corner.x, 40.0, 50.0);
                let pose = DMat4::from_rotation_x(0.3)
                    * DMat4::from_rotation_z(angle)
                    * DMat4::from_translation(corner);
                let block = k().make_box(size).unwrap().transformed(&pose).unwrap();
                for op in [BoolOp::Difference, BoolOp::Intersection] {
                    if let Ok(s) = k().boolean(&oval, &block, op) {
                        out.push((format!("{op:?} y {factor} {turn} {offset}"), s));
                    }
                }
            }
        }
    }
    assert!(out.len() > 120, "{}", out.len());
    out
}

fn has(s: &Solid, kind: SurfaceKind) -> bool {
    s.faces.iter().any(|(_, f)| f.surface.kind() == kind)
}

/// Volumen aus den Flächen selbst, ohne Netz.
fn volume(s: &Solid) -> f64 {
    let m = planora_measure::mass_properties(s, 1e-10, &|| false).unwrap();
    m.volume
}

#[test]
fn step_writes_an_extruded_ellipse() {
    for (name, s) in bodies() {
        let (text, _) = export(&[("Körper", &s)]);
        let elliptic = has(&s, SurfaceKind::EllipticCylinder);
        assert_eq!(
            text.contains("SURFACE_OF_LINEAR_EXTRUSION("),
            elliptic,
            "{name}"
        );
        assert!(!elliptic || text.contains("ELLIPSE("), "{name}");
        if has(&s, SurfaceKind::EllipticCone) {
            assert!(text.contains("RATIONAL_B_SPLINE_SURFACE("), "{name}");
        }
        // Eigener Leser: Aufbau, Ränder auf den Flächen, Richtung jeder Fläche wie im Kernel.
        checked(&text, &[&s]);
    }
}

#[test]
fn step_roundtrip_keeps_volume_and_closes() {
    for (name, s) in bodies() {
        let (text, _) = export(&[("Körper", &s)]);
        let back = read_normal_body(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        validate(&back).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back.faces.len(), s.faces.len(), "{name}");
        assert!(
            !has(&back, SurfaceKind::EllipticCylinder) && !has(&back, SurfaceKind::EllipticCone)
        );
        let (a, b) = (volume(&s), volume(&back));
        assert!((a - b).abs() < 1e-7 * a, "{name}: {b} statt {a}");
        // Der gelesene Körper hat auch ein geschlossenes Netz.
        let options = planora_mesh::TessellationOptions {
            chord_tolerance: 0.02,
        };
        let mesh =
            planora_mesh::tessellate(&back, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(planora_mesh::is_watertight(&mesh, 1e-5), "{name}");
    }
}

/// Mehrere Körper in einer Datei: Namen bleiben, jeder wird ganz gelesen.
#[test]
fn names_stay_with_their_bodies() {
    let list = bodies();
    let named: Vec<(&str, &Solid)> = list.iter().take(4).map(|(n, s)| (n.as_str(), s)).collect();
    let (text, _) = export(&named);
    let quiet = Progress::new();
    let file = StepFile::parse(text.into_bytes(), &ReadLimits::DEFAULT, &quiet).unwrap();
    let got = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    let names: Vec<&str> = got.bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Zylinder quer",
            "Zylinder längs",
            "Kegel quer",
            "Kegel längs"
        ]
    );
    for b in &got.bodies {
        assert!(b.outcome.is_ok(), "{}", b.name);
    }
}
