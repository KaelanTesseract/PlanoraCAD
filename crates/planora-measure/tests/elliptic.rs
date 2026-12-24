//! Elliptische Zylinder und Kegel (TP 9 E3) messen: Volumen, Fläche, Schwerpunkt, Abstand, Winkel.

use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere};
use planora_kernel::{AnalyticKernel, BoolOp, Face, Id, Kernel, Solid};
use planora_math::{DMat4, DVec3, PI, Tolerance};
use planora_measure::{
    Direction, Element, center, closest, direction, face_area, face_circle, face_radius,
    has_direction, mass_properties, testing::point_to_triangle,
};
use planora_mesh::{TessellationOptions, tessellate};
use std::sync::Arc;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};

/// `solid` entlang y auf `k` gestaucht.
fn squashed(solid: &Solid, k: f64) -> Solid {
    solid.scaled(DVec3::ZERO, DVec3::new(1.0, k, 1.0)).unwrap()
}

fn block(lo: DVec3, hi: DVec3) -> Solid {
    make_box(hi - lo, &TOL)
        .unwrap()
        .transformed(&DMat4::from_translation(lo))
        .unwrap()
}

fn elliptic_face(s: &Solid) -> Id<Face> {
    s.faces
        .iter()
        .find(|(_, f)| f.surface.is_elliptic())
        .map(|(id, _)| id)
        .unwrap()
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
    let (a, h, n) = (5.0, 12.0, 200_000);
    for k in [0.4, 0.05, 0.001] {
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
            let body = squashed(&round, k);
            let got = mass_properties(&body, 1e-8, &|| false).unwrap().area;
            assert!((got - want).abs() < 1e-7 * want, "{k}: {got} statt {want}");
            let (got, want) = (
                face_area(&body, elliptic_face(&body)),
                share * a * h * around,
            );
            assert!((got - want).abs() < 1e-7 * want, "{k}: {got} statt {want}");
        }
    }
}

/// Ein schräg angeschnittener Zylinder und ein Kegel mit Bohrung: beschnittene elliptische Flächen.
fn trimmed_bodies() -> Vec<(&'static str, Solid)> {
    let kernel = AnalyticKernel { tolerance: TOL };
    let tilt = DMat4::from_rotation_x(0.4) * DMat4::from_rotation_y(0.3);
    let half = block(DVec3::new(-20.0, -20.0, 5.0), DVec3::new(20.0, 20.0, 30.0))
        .transformed(&tilt)
        .unwrap();
    let post = squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), 0.4);
    let cone = squashed(&make_cone(5.0, 12.0, &TOL).unwrap(), 0.6);
    let drill = make_cylinder(1.0, 20.0, &TOL)
        .unwrap()
        .transformed(
            &(DMat4::from_translation(DVec3::new(0.5, 10.0, 4.0))
                * DMat4::from_rotation_x(0.5 * PI)),
        )
        .unwrap();
    // Offene Schale: nur ein Teil des Umlaufs bleibt.
    let part = block(DVec3::new(-3.0, -20.0, -1.0), DVec3::new(20.0, 0.7, 20.0));
    let cut = |a: &Solid, b: &Solid, op| kernel.boolean(a, b, op).unwrap();
    vec![
        ("schräg", cut(&post, &half, BoolOp::Difference)),
        ("gebohrt", cut(&cone, &drill, BoolOp::Difference)),
        ("Teil", cut(&post, &part, BoolOp::Intersection)),
        ("Kegelteil", cut(&cone, &part, BoolOp::Intersection)),
    ]
}

#[test]
fn volume_area_and_centroid_match_the_mesh() {
    let options = TessellationOptions {
        chord_tolerance: 1e-4,
    };
    for (name, s) in trimmed_bodies() {
        let mesh = tessellate(&s, &options).unwrap();
        let rough = planora_mesh::mass_properties(&mesh);
        let m = mass_properties(&s, 1e-8, &|| false).unwrap();
        assert!(m.reached, "{name}");
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4 * b.abs();
        assert!(
            near(m.volume, rough.volume),
            "{name}: {} {}",
            m.volume,
            rough.volume
        );
        assert!(m.centroid.distance(rough.centroid) < 1e-3, "{name}");
        let area = planora_measure::mesh_area(&mesh);
        assert!(near(m.area, area), "{name}: {} {area}", m.area);
        let sum: f64 = s.faces.iter().map(|(id, _)| face_area(&s, id)).sum();
        assert!(
            (sum - m.area).abs() < 1e-7 * m.area,
            "{name}: {sum} {}",
            m.area
        );
    }
}

/// Punkte innen, außen, nahe der Achse und an den schmalen Enden gegen ein feines Netz derselben
/// beschnittenen Fläche; bei beschnittenen Flächen ist oft nicht der Fußpunkt der nächste Punkt.
#[test]
fn distances_match_a_fine_mesh() {
    let options = TessellationOptions {
        chord_tolerance: 2e-4,
    };
    for (name, s) in trimmed_bodies() {
        let mesh = tessellate(&s, &options).unwrap();
        let solid = Arc::new(s);
        for (face, f) in solid.faces.iter().filter(|(_, f)| f.surface.is_elliptic()) {
            let range = mesh.face_ranges.iter().find(|r| r.face == face).unwrap();
            let first = range.first_index as usize;
            let tris: Vec<[DVec3; 3]> = mesh.indices[first..first + range.index_count as usize]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| mesh.positions[i as usize]))
                .collect();
            for i in 0..120 {
                let at = |k: f64| (f64::from(i) * k).fract();
                let p = DVec3::new(
                    14.0 * at(0.618_034) - 7.0,
                    8.0 * at(0.754_878) - 4.0,
                    16.0 * at(0.569_84) - 2.0,
                );
                let want = tris
                    .iter()
                    .map(|t| point_to_triangle(p, *t).distance)
                    .fold(f64::INFINITY, f64::min);
                let e = Element::Face {
                    solid: solid.clone(),
                    face,
                };
                let got = closest(&e, &Element::Point(p), &|| false).unwrap();
                assert!(
                    (got.distance - want).abs() < 5e-4,
                    "{name} {p}: {} statt {want}",
                    got.distance
                );
                // Schnittkanten liegen nur bis auf die Kerntoleranz auf der Fläche.
                assert!(f.surface.implicit(got.a).abs() < 1e-5);
            }
        }
    }
}

/// Flache Ellipsen: Der nächste Punkt liegt am schmalen Ende, wo das Grobnetz am gröbsten ist.
/// Nur die ferne Hälfte des Mantels ist da: Ihr nächster Punkt darf auch dicht neben der
/// Symmetrieebene nicht fehlen.
#[test]
fn the_far_half_is_found_next_to_a_symmetry_plane() {
    for k in [0.4, 0.1] {
        let whole = squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), k);
        let keep = block(
            DVec3::new(-20.0, -20.0, -10.0),
            DVec3::new(20.0, 0.3 * k, 30.0),
        );
        let half = AnalyticKernel::default()
            .boolean(&whole, &keep, BoolOp::Intersection)
            .unwrap();
        let face = elliptic_face(&half);
        let solid = Arc::new(half);
        for x in [0.0, 1e-13, 1e-11, 3e-11, 1e-10, 1e-9, 3e-9, 1e-8, 1e-7] {
            for x in [x, -x] {
                let p = Element::Point(DVec3::new(x, 1.0, 6.0));
                let on = Element::Face {
                    solid: solid.clone(),
                    face,
                };
                let d = closest(&on, &p, &|| false).unwrap().distance;
                assert!((d - 1.0 - 5.0 * k).abs() < 1e-6, "{k} {x:e}: {d}");
            }
        }
    }
}

#[test]
fn the_narrow_end_of_a_flat_ellipse_is_found() {
    for k in [0.4, 0.01, 0.001] {
        let flat = Arc::new(squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), k));
        let face = Element::Face {
            face: elliptic_face(&flat),
            solid: flat.clone(),
        };
        let ball = make_sphere(1.0, &TOL)
            .unwrap()
            .transformed(&DMat4::from_translation(DVec3::new(6.25, 0.0, 4.0)))
            .unwrap();
        let plate = block(DVec3::new(-9.0, -3.0, 2.0), DVec3::new(-5.25, 3.0, 9.0));
        for other in [ball, plate] {
            let other = Element::Body {
                solid: Arc::new(other),
            };
            for e in [
                &face,
                &Element::Body {
                    solid: flat.clone(),
                },
            ] {
                for (a, b) in [(e, &other), (&other, e)] {
                    let d = closest(a, b, &|| false).unwrap().distance;
                    assert!((d - 0.25).abs() < 1e-7, "{k}: {d}");
                }
            }
        }
    }
}

/// Richtung der Achse wie beim runden Zylinder, aber weder Radius noch Mittelpunkt.
#[test]
fn no_radius_is_offered() {
    for (s, _) in bodies() {
        let solid = Arc::new(s);
        let face = elliptic_face(&solid);
        let e = Element::Face {
            solid: solid.clone(),
            face,
        };
        assert!(has_direction(&e));
        match direction(&e) {
            Some(Direction::Line(d)) => assert!(d.cross(DVec3::Z).length() < 1e-12),
            other => panic!("{other:?}"),
        }
        assert!(center(&e).is_none());
        for (id, _) in solid.faces.iter() {
            assert!(face_radius(&solid, id).is_none());
            assert!(face_circle(&solid, id).is_none());
        }
    }
}
