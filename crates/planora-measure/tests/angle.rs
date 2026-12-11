//! Richtungen, Winkel (Spec §12.6) und Kreispaare (Spec §12.7).

use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{Curve, Edge, Face, Id, Solid, Surface};
use planora_math::{DVec3, Frame, PI, Tolerance};
use planora_measure::{Center, Direction, Element, angle, center, circle_pair, direction};
use std::sync::Arc;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn deg(d: f64) -> f64 {
    d.to_radians()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{a} statt {b}");
}

fn cube() -> Arc<Solid> {
    Arc::new(make_box(DVec3::splat(10.0), &tol()).unwrap())
}

fn edge_along(s: &Arc<Solid>, axis: DVec3, nth: usize) -> Element {
    let id: Id<Edge> = s
        .edges
        .iter()
        .filter(|(_, e)| matches!(&e.curve, Curve::Line { dir, .. } if dir.cross(axis).length() < 1e-12))
        .map(|(id, _)| id)
        .nth(nth)
        .expect("Kante");
    Element::Edge {
        solid: s.clone(),
        edge: id,
    }
}

/// Fläche des Würfels, deren Außennormale `n` ist.
fn face_with_normal(s: &Arc<Solid>, n: DVec3) -> Element {
    let id: Id<Face> = s
        .faces
        .iter()
        .find(|(_, f)| match &f.surface {
            Surface::Plane { frame } => {
                let out = if f.same_sense { frame.z } else { -frame.z };
                (out - n).length() < 1e-12
            }
            _ => false,
        })
        .map(|(id, _)| id)
        .expect("Fläche");
    Element::Face {
        solid: s.clone(),
        face: id,
    }
}

fn dir_of(e: &Element) -> Direction {
    direction(e).expect("Richtung")
}

#[test]
fn cube_edges_perpendicular_and_parallel() {
    let s = cube();
    let x0 = dir_of(&edge_along(&s, DVec3::X, 0));
    let x1 = dir_of(&edge_along(&s, DVec3::X, 1));
    let y0 = dir_of(&edge_along(&s, DVec3::Y, 0));
    close(angle(x0.clone(), y0), PI / 2.0);
    assert!(angle(x0.clone(), x1) < 1e-12);
    // entgegengesetzte Richtung zählt als parallel (Linien: spitzer Winkel)
    if let Direction::Line(d) = x0.clone() {
        assert!(angle(x0, Direction::Line(-d)) < 1e-12);
    } else {
        panic!("Linie erwartet");
    }
}

#[test]
fn line_at_thirty_degrees_to_a_plane() {
    let line = Direction::Line(DVec3::new(deg(30.0).cos(), 0.0, deg(30.0).sin()));
    let plane = dir_of(&Element::Plane {
        frame: Frame::WORLD,
    });
    close(angle(line.clone(), plane.clone()), deg(30.0));
    close(angle(plane, line), deg(30.0));
}

#[test]
fn cube_faces_use_outward_normals() {
    let s = cube();
    let top = dir_of(&face_with_normal(&s, DVec3::Z));
    let bottom = dir_of(&face_with_normal(&s, -DVec3::Z));
    let right = dir_of(&face_with_normal(&s, DVec3::X));
    close(angle(top.clone(), right), PI / 2.0);
    close(angle(top.clone(), bottom), PI);
    assert!(angle(top.clone(), top) < 1e-12);
}

#[test]
fn face_directions_are_oriented_planes() {
    let s = cube();
    match dir_of(&face_with_normal(&s, DVec3::Z)) {
        Direction::Plane { normal, oriented } => {
            assert!(oriented);
            assert!((normal - DVec3::Z).length() < 1e-12);
        }
        other => panic!("{other:?}"),
    }
    match dir_of(&Element::Plane {
        frame: Frame::WORLD,
    }) {
        Direction::Plane { oriented, .. } => assert!(!oriented),
        other => panic!("{other:?}"),
    }
}

#[test]
fn construction_plane_to_tilted_plane_is_acute() {
    // Normale der gekippten Ebene liegt 150° von z entfernt.
    let n = DVec3::new(deg(150.0).sin(), 0.0, deg(150.0).cos());
    let tilted = Direction::Plane {
        normal: n,
        oriented: true,
    };
    let construction = dir_of(&Element::Plane {
        frame: Frame::WORLD,
    });
    close(angle(construction.clone(), tilted.clone()), deg(30.0));
    close(angle(tilted.clone(), construction), deg(30.0));
    // zwei Flächen mit Außenseite behalten die 150°
    let face = Direction::Plane {
        normal: DVec3::Z,
        oriented: true,
    };
    close(angle(face, tilted), deg(150.0));
}

#[test]
fn cylinder_axis_against_a_plane_and_a_line() {
    let s = Arc::new(make_cylinder(5.0, 10.0, &tol()).unwrap());
    let side = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .map(|(id, _)| id)
        .unwrap();
    let axis = dir_of(&Element::Face {
        solid: s.clone(),
        face: side,
    });
    assert!(matches!(axis, Direction::Line(_)));
    let ground = dir_of(&Element::Plane {
        frame: Frame::WORLD,
    });
    close(angle(axis.clone(), ground), PI / 2.0);
    let tilted = Direction::Plane {
        normal: DVec3::new(deg(60.0).sin(), 0.0, deg(60.0).cos()),
        oriented: true,
    };
    // Achse z, Ebene mit Normale 60° von z: Winkel Linie–Ebene 30°
    close(angle(axis.clone(), tilted), deg(30.0));
    close(
        angle(axis, Direction::Line(DVec3::new(1.0, 0.0, 1.0))),
        PI / 4.0,
    );
}

#[test]
fn elements_without_a_direction() {
    let sphere = Arc::new(make_sphere(7.0, &tol()).unwrap());
    let f = sphere.faces.iter().next().map(|(id, _)| id).unwrap();
    assert!(
        direction(&Element::Face {
            solid: sphere,
            face: f
        })
        .is_none()
    );
    assert!(direction(&Element::Point(DVec3::ZERO)).is_none());
    // krumme Kante (Kreis) hat keine Richtung
    let c = Arc::new(make_cylinder(5.0, 10.0, &tol()).unwrap());
    let circle = c
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(id, _)| id)
        .unwrap();
    assert!(
        direction(&Element::Edge {
            solid: c,
            edge: circle
        })
        .is_none()
    );
    // gerade Skizzenkurve hat eine
    let line = Element::Curve {
        curve: Curve::Line {
            origin: DVec3::ZERO,
            dir: DVec3::Y,
        },
        t0: 0.0,
        t1: 4.0,
    };
    assert!(matches!(direction(&line), Some(Direction::Line(_))));
}

#[test]
fn circle_pair_with_parallel_axes() {
    let a = (Center::Axis(DVec3::ZERO, DVec3::Z), 2.0);
    let b = (Center::Axis(DVec3::new(10.0, 0.0, 7.0), DVec3::Z), 3.0);
    let p = circle_pair(a, b);
    close(p.center_distance, 10.0);
    close(p.min, 5.0);
    close(p.max, 15.0);
}

#[test]
fn min_distance_of_circles_is_never_negative() {
    // Rohr: Kreis R 5 liegt mittig in Kreis R 20
    let p = circle_pair(
        (Center::Point(DVec3::ZERO), 20.0),
        (Center::Point(DVec3::ZERO), 5.0),
    );
    close(p.center_distance, 0.0);
    close(p.min, 15.0);
    close(p.max, 25.0);
    // innen versetzt: 3 - 1 - 1 = 1, auch in umgekehrter Reihenfolge
    let q = circle_pair(
        (Center::Point(DVec3::new(1.0, 0.0, 0.0)), 1.0),
        (Center::Point(DVec3::ZERO), 3.0),
    );
    close(q.min, 1.0);
    close(q.max, 5.0);
    // innen berührend
    let t = circle_pair(
        (Center::Point(DVec3::ZERO), 2.0),
        (Center::Point(DVec3::new(1.0, 0.0, 0.0)), 3.0),
    );
    close(t.min, 0.0);
    close(t.max, 6.0);
    // schneidend
    let x = circle_pair(
        (Center::Point(DVec3::ZERO), 2.0),
        (Center::Point(DVec3::new(4.0, 0.0, 0.0)), 3.0),
    );
    close(x.min, 0.0);
    close(x.max, 9.0);
}

#[test]
fn circle_to_axis_and_skew_axes() {
    // Kreismitte zu Zylinderachse
    let p = circle_pair(
        (Center::Point(DVec3::new(3.0, 4.0, 9.0)), 1.0),
        (Center::Axis(DVec3::ZERO, DVec3::Z), 2.0),
    );
    close(p.center_distance, 5.0);
    close(p.min, 2.0);
    // windschiefe Achsen: Abstand der Geraden
    let q = circle_pair(
        (Center::Axis(DVec3::ZERO, DVec3::X), 1.0),
        (Center::Axis(DVec3::new(0.0, 0.0, 6.0), DVec3::Y), 1.0),
    );
    close(q.center_distance, 6.0);
    close(q.max, 8.0);
}

/// Achsen, die nur bis auf Rauschen von 1e-10 rad parallel sind (etwa nach Transformationen):
/// Die Formel für windschiefe Achsen wäre hier schlecht gestellt.
#[test]
fn nearly_parallel_axes_are_treated_as_parallel() {
    let tilt = DVec3::new(1e-10, -0.5e-10, 1.0).normalize();
    let p = circle_pair(
        (Center::Axis(DVec3::ZERO, DVec3::Z), 2.0),
        (Center::Axis(DVec3::new(10.0, 0.0, 7.0), tilt), 3.0),
    );
    assert!(
        (p.center_distance - 10.0).abs() < 1e-8,
        "{}",
        p.center_distance
    );
    assert!((p.min - 5.0).abs() < 1e-8);
    assert!((p.max - 15.0).abs() < 1e-8);
}

/// Mitte für das Kreispaar (Spec §12.7): Kreiskante und Kreisfläche als Punkt, Zylinderfläche
/// als Achse, Skizzenkreis und Kreisprofil als Punkt; gerade Kanten und Kreisbögen als Profil
/// haben keine.
#[test]
fn center_of_circles_axes_and_profiles() {
    let s = Arc::new(make_cylinder(5.0, 10.0, &tol()).unwrap());
    let side = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .map(|(id, _)| id)
        .unwrap();
    let Some((Center::Axis(p, d), r)) = center(&Element::Face {
        solid: s.clone(),
        face: side,
    }) else {
        panic!("Zylinder ohne Achse");
    };
    close(r, 5.0);
    assert!(d.cross(DVec3::Z).length() < 1e-12, "{d}");
    assert!(p.truncate().length() < 1e-9, "{p}");
    let cap = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Plane { frame } if frame.origin.z > 5.0))
        .map(|(id, _)| id)
        .unwrap();
    let Some((Center::Point(c), r)) = center(&Element::Face {
        solid: s.clone(),
        face: cap,
    }) else {
        panic!("Deckel ohne Mitte");
    };
    close(r, 5.0);
    assert!(c.distance(DVec3::new(0.0, 0.0, 10.0)) < 1e-9, "{c}");
    let rim = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(id, _)| id)
        .unwrap();
    assert!(matches!(
        center(&Element::Edge {
            solid: s.clone(),
            edge: rim,
        }),
        Some((Center::Point(_), r)) if (r - 5.0).abs() < 1e-12
    ));
    let circle = Curve::Circle {
        frame: Frame {
            origin: DVec3::new(1.0, 2.0, 3.0),
            ..Frame::WORLD
        },
        radius: 4.0,
    };
    assert_eq!(
        center(&Element::Curve {
            curve: circle.clone(),
            t0: 0.0,
            t1: 1.0,
        }),
        Some((Center::Point(DVec3::new(1.0, 2.0, 3.0)), 4.0))
    );
    assert_eq!(
        center(&Element::Profile {
            loops: vec![vec![(circle.clone(), 0.0, 2.0 * PI)]],
            frame: Frame::WORLD,
        }),
        Some((Center::Point(DVec3::new(1.0, 2.0, 3.0)), 4.0))
    );
    assert_eq!(
        center(&Element::Profile {
            loops: vec![vec![(circle, 0.0, PI)]],
            frame: Frame::WORLD,
        }),
        None,
        "Halbkreis ist kein Kreisprofil"
    );
    assert_eq!(center(&edge_along(&cube(), DVec3::X, 0)), None);
}

/// Zwei Zylinderachsen, die nicht parallel sind (x und y), heißen gekreuzt; dann ist `min` nur
/// genähert. Parallele Achsen und Kreismitten sind es nicht.
#[test]
fn crossed_cylinder_axes_are_flagged() {
    let x = (Center::Axis(DVec3::ZERO, DVec3::X), 2.0);
    let y = (Center::Axis(DVec3::new(20.0, 0.0, 10.0), DVec3::Y), 2.0);
    assert!(circle_pair(x, y).crossed);
    let x2 = (Center::Axis(DVec3::new(0.0, 5.0, 0.0), -DVec3::X), 1.0);
    assert!(!circle_pair(x, x2).crossed);
    let point = (Center::Point(DVec3::new(0.0, 0.0, 3.0)), 1.0);
    assert!(!circle_pair(x, point).crossed);
    assert!(!circle_pair(point, point).crossed);
}

/// Eine Richtung der Länge 0 (entartete Linie oder Ebene) ist keine Richtung: `None` statt
/// 0°/90°/NaN. Bis 1e-12 · Lage gilt als 0.
#[test]
fn zero_length_direction_is_none() {
    let line = |origin: DVec3, dir: DVec3| Element::Curve {
        curve: Curve::Line { origin, dir },
        t0: 0.0,
        t1: 1.0,
    };
    assert_eq!(direction(&line(DVec3::ZERO, DVec3::ZERO)), None);
    assert_eq!(
        direction(&line(DVec3::splat(1e6), DVec3::new(1e-7, 0.0, 0.0))),
        None
    );
    assert_eq!(
        direction(&line(DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0))),
        None
    );
    assert!(direction(&line(DVec3::ZERO, DVec3::X)).is_some());
    let flat = Element::Plane {
        frame: Frame {
            z: DVec3::ZERO,
            ..Frame::WORLD
        },
    };
    assert_eq!(direction(&flat), None);
}

/// Entgegengesetzte und fast entgegengesetzte Richtungen: Der Winkel bleibt immer zwischen 0 und
/// 180° (nie negativ, nie über 180°) und folgt den Regeln je Paar (Linien spitz, Linie–Ebene bis
/// 90°, Flächen mit Außenseite bis 180°, Ebene ohne Außenseite spitz).
#[test]
fn angles_of_opposite_directions_stay_between_0_and_180() {
    let plane = |n: DVec3, oriented| Direction::Plane {
        normal: n,
        oriented,
    };
    let dirs: Vec<DVec3> = [
        DVec3::X,
        DVec3::new(1.0, 1e-9, 0.0),
        DVec3::new(1.0, 1.0, 0.0),
        DVec3::new(0.3, -0.4, 0.8),
    ]
    .into_iter()
    .map(DVec3::normalize)
    .collect();
    for &d in &dirs {
        for &e in &dirs {
            for (a, b) in [(d, e), (d, -e), (-d, e), (-d, -e)] {
                let line_line = angle(Direction::Line(a), Direction::Line(b));
                let line_plane = angle(Direction::Line(a), plane(b, true));
                let faces = angle(plane(a, true), plane(b, true));
                let construction = angle(plane(a, false), plane(b, true));
                for (w, max) in [
                    (line_line, PI / 2.0),
                    (line_plane, PI / 2.0),
                    (faces, PI),
                    (construction, PI / 2.0),
                ] {
                    assert!(w.is_finite() && w >= 0.0, "{w} for {a} / {b}");
                    assert!(w <= max + 1e-12, "{w} > {max} for {a} / {b}");
                }
                // Umdrehen einer Richtung: Linien bleiben gleich, Flächen ergänzen sich zu 180°.
                close(angle(Direction::Line(a), Direction::Line(-b)), line_line);
                close(angle(plane(a, true), plane(-b, true)), PI - faces);
            }
        }
    }
    // Genau entgegengesetzt: Linien 0°, Flächen 180°.
    assert!(angle(Direction::Line(DVec3::X), Direction::Line(-DVec3::X)) < 1e-12);
    close(angle(plane(DVec3::Z, true), plane(-DVec3::Z, true)), PI);
    assert!(angle(plane(DVec3::Z, false), plane(-DVec3::Z, true)) < 1e-12);
}

/// Die Richtung einer Kegelfläche ist ihre Achse (eine Linie): senkrecht zur Grundebene,
/// parallel zur Achse eines Zylinders mit derselben Achse.
#[test]
fn cone_face_direction_is_its_axis() {
    let cone = Arc::new(planora_kernel::primitives::make_cone(5.0, 10.0, &tol()).unwrap());
    let face = cone
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .map(|(id, _)| id)
        .expect("Kegelfläche");
    let dir = dir_of(&Element::Face {
        solid: cone.clone(),
        face,
    });
    let Direction::Line(axis) = dir.clone() else {
        panic!("Achse als Linie erwartet: {dir:?}");
    };
    assert!(axis.cross(DVec3::Z).length() < 1e-12, "{axis}");
    let xy = dir_of(&Element::Plane {
        frame: Frame::WORLD,
    });
    close(angle(dir.clone(), xy), PI / 2.0);
    let cyl = Arc::new(make_cylinder(3.0, 4.0, &tol()).unwrap());
    let mantle = cyl
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .map(|(id, _)| id)
        .unwrap();
    let cyl_dir = dir_of(&Element::Face {
        solid: cyl,
        face: mantle,
    });
    assert!(angle(dir, cyl_dir) < 1e-12);
}
