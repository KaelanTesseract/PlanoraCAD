//! Elliptische Zylinder und Kegel (TP 9 E3): Netz, Volumen und Oberfläche; was noch fehlt, wird
//! als „nicht messbar“ gemeldet.

use planora_kernel::primitives::{make_cone, make_cylinder};
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, PI, Tolerance};
use planora_measure::{Element, MeasureError, closest, face_area, mass_properties};
use planora_mesh::{TessellationOptions, tessellate};
use std::sync::Arc;

/// `solid` (Zylinder oder Kegel um die Weltachse z) entlang y auf `k` gestaucht: Kreise werden
/// Ellipsen, die Mantelfläche elliptisch. Naht und Ecken liegen bei y = 0 und bleiben.
fn squashed(solid: &Solid, k: f64) -> Solid {
    let mut out = solid.clone();
    for (id, e) in solid.edges.iter() {
        if let Curve::Circle { frame, radius } = &e.curve {
            assert!(frame.x.cross(DVec3::X).length() < 1e-12, "{frame:?}");
            out.edges[id].curve = Curve::Ellipse {
                frame: *frame,
                major: *radius,
                minor: k * radius,
            };
        }
    }
    for (id, f) in solid.faces.iter() {
        out.faces[id].surface = match &f.surface {
            Surface::Cylinder { frame, radius } => Surface::EllipticCylinder {
                frame: *frame,
                major: *radius,
                minor: k * radius,
            },
            Surface::Cone {
                frame,
                radius,
                slope,
            } => Surface::EllipticCone {
                frame: *frame,
                radius: *radius,
                slope: *slope,
                ratio: k,
            },
            s => s.clone(),
        };
    }
    out
}

/// Körper mit Stauchung und genauem Volumen.
fn bodies() -> Vec<(Solid, f64)> {
    let tol = Tolerance::default();
    let mut out = Vec::new();
    for k in [0.4, 0.01] {
        let full = PI * 25.0 * 12.0 * k;
        out.push((squashed(&make_cylinder(5.0, 12.0, &tol).unwrap(), k), full));
        out.push((
            squashed(&make_cone(5.0, 12.0, &tol).unwrap(), k),
            full / 3.0,
        ));
    }
    out
}

/// Das Netz ist geschlossen, liegt innerhalb der Sehnentoleranz und trifft das Volumen.
#[test]
fn the_mesh_is_closed_and_close_to_the_surface() {
    let options = TessellationOptions {
        chord_tolerance: 0.001,
    };
    for (s, volume) in bodies() {
        let mesh = tessellate(&s, &options).unwrap();
        let mut sum = 0.0;
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            sum += a.dot(b.cross(c)) / 6.0;
        }
        // Umfang · Höhe · Sehnenhöhe als grobe Schranke.
        assert!((sum - volume).abs() < 0.4, "{sum} statt {volume}");
        for r in &mesh.face_ranges {
            let surface = &s.faces[r.face].surface;
            if !surface.is_elliptic() {
                continue;
            }
            let (first, end) = (
                r.first_index as usize,
                (r.first_index + r.index_count) as usize,
            );
            for t in mesh.indices[first..end].as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                for p in [a, b, c, (a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5] {
                    let d = surface.implicit(p).abs();
                    assert!(d < 0.001 + 1e-9, "{d}");
                }
            }
        }
    }
}

#[test]
fn volume_and_centroid_are_exact() {
    for (s, volume) in bodies() {
        let m = mass_properties(&s, 1e-8, &|| false).unwrap();
        assert!(
            (m.volume - volume).abs() < 1e-7 * volume,
            "{} statt {volume}",
            m.volume
        );
        assert!(m.centroid.x.abs() < 1e-7 && m.centroid.y.abs() < 1e-7);
    }
}

/// Oberfläche gegen die Trapezregel über den Umlauf (dort sehr genau): Mantel aus `|∂u × ∂v|`,
/// das beim Kegel linear in der Höhe ist, dazu die Deckel.
#[test]
fn the_surface_area_is_exact() {
    let tol = Tolerance::default();
    let (a, h, n) = (5.0, 12.0, 20_000);
    for k in [0.4, 0.05] {
        for (round, slope, caps, share) in [
            (make_cylinder(a, h, &tol).unwrap(), 0.0, 2.0, 1.0),
            (make_cone(a, h, &tol).unwrap(), a / h, 1.0, 0.5),
        ] {
            let around: f64 = (0..n)
                .map(|i| {
                    let (sin, cos) = (2.0 * PI * i as f64 / n as f64).sin_cos();
                    DVec3::new(k * cos, sin, k * slope).length()
                })
                .sum::<f64>()
                * (2.0 * PI / n as f64);
            let want = share * a * h * around + caps * PI * a * a * k;
            let got = mass_properties(&squashed(&round, k), 1e-8, &|| false)
                .unwrap()
                .area;
            assert!((got - want).abs() < 1e-7 * want, "{got} statt {want}");
        }
    }
}

#[test]
fn missing_measurements_are_reported() {
    let (s, _) = bodies().remove(0);
    let s = Arc::new(s);
    let face = s
        .faces
        .iter()
        .find(|(_, f)| f.surface.is_elliptic())
        .map(|(id, _)| id)
        .unwrap();
    assert!(face_area(&s, face).is_nan());
    let point = Element::Point(DVec3::new(20.0, 0.0, 3.0));
    for e in [
        Element::Face {
            solid: s.clone(),
            face,
        },
        Element::Body { solid: s.clone() },
    ] {
        for (a, b) in [(&e, &point), (&point, &e)] {
            assert!(matches!(
                closest(a, b, &|| false),
                Err(MeasureError::Unsupported)
            ));
        }
    }
}
