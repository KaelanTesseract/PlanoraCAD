//! Einzelwerte (Länge, Fläche, Randlänge, Radius, Kreise, Netzfläche) gegen Formeln.

use planora_kernel::boolean::BoolOp;
use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendKind, BlendRequest, Curve, Edge, Face, Id, Kernel, Profile,
    ProfileLoop, Segment, Solid, Surface, extrude, revolve,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_measure::{
    Circle, curve_length, edge_circle, edge_length, face_area, face_circle, face_radius,
    loop_length, mesh_area, profile_area, profile_length,
};
use planora_mesh::{TessellationOptions, tessellate};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn close(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-9 * b.abs().max(1.0),
        "{a} statt {b} (Abweichung {:e})",
        (a - b).abs() / b.abs().max(1.0)
    );
}

fn find_face(solid: &Solid, pred: impl Fn(&Surface) -> bool) -> Id<Face> {
    solid
        .faces
        .iter()
        .find(|(_, f)| pred(&f.surface))
        .map(|(id, _)| id)
        .expect("Fläche nicht gefunden")
}

fn faces_where(solid: &Solid, pred: impl Fn(&Surface) -> bool) -> Vec<Id<Face>> {
    solid
        .faces
        .iter()
        .filter(|(_, f)| pred(&f.surface))
        .map(|(id, _)| id)
        .collect()
}

/// Kreiskante auf Höhe `z` (Zylinder aus `make_cylinder`).
fn circle_edge_at(solid: &Solid, z: f64) -> Id<Edge> {
    solid
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - z).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Kreiskante nicht gefunden")
}

fn cylinder() -> Solid {
    make_cylinder(5.0, 10.0, &tol()).unwrap()
}

#[test]
fn cylinder_side_area_and_loop_length() {
    let s = cylinder();
    let side = find_face(&s, |f| matches!(f, Surface::Cylinder { .. }));
    close(face_area(&s, side), 314.1592653589793);
    // Nur die beiden Kreise; die Naht läuft doppelt und zählt nicht.
    close(loop_length(&s, side), 62.83185307179586);
}

#[test]
fn cylinder_caps_are_circle_faces() {
    let s = cylinder();
    let caps = faces_where(&s, |f| matches!(f, Surface::Plane { .. }));
    assert_eq!(caps.len(), 2);
    for cap in caps {
        close(face_area(&s, cap), 78.53981633974483);
        close(loop_length(&s, cap), 31.41592653589793);
        let c = face_circle(&s, cap).expect("Kreisfläche");
        close(c.radius, 5.0);
        assert!(c.full);
        assert!(c.axis.cross(DVec3::Z).length() < 1e-12);
        assert!(c.center.x.abs() < 1e-12 && c.center.y.abs() < 1e-12);
        assert!(c.center.z.abs() < 1e-12 || (c.center.z - 10.0).abs() < 1e-12);
    }
    let top = s
        .faces
        .iter()
        .find(|(_, f)| matches!(&f.surface, Surface::Plane { frame } if frame.origin.z > 5.0))
        .map(|(id, _)| id)
        .unwrap();
    let c = face_circle(&s, top).unwrap();
    assert!(c.center.distance(DVec3::new(0.0, 0.0, 10.0)) < 1e-12);
}

#[test]
fn circle_edge_values() {
    let s = cylinder();
    let e = circle_edge_at(&s, 10.0);
    close(edge_length(&s, e), 31.41592653589793);
    let c: Circle = edge_circle(&s, e).expect("Kreiskante");
    close(c.radius, 5.0);
    assert!(c.full);
    assert!(c.center.distance(DVec3::new(0.0, 0.0, 10.0)) < 1e-12);
}

#[test]
fn straight_edge_is_not_a_circle() {
    let s = make_box(DVec3::splat(10.0), &tol()).unwrap();
    let (e, _) = s.edges.iter().next().unwrap();
    close(edge_length(&s, e), 10.0);
    assert!(edge_circle(&s, e).is_none());
}

#[test]
fn quarter_arc_length() {
    let c = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    close(curve_length(&c, 0.0, PI / 2.0), PI * 5.0 / 2.0);
    // absteigender Parameter ändert die Länge nicht
    close(curve_length(&c, PI / 2.0, 0.0), PI * 5.0 / 2.0);
}

#[test]
fn nurbs_circle_has_the_analytic_length() {
    let n = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    let (a, b) = n.domain();
    let c = Curve::nurbs(n);
    close(curve_length(&c, a, b), 31.41592653589793);
}

#[test]
fn ellipse_length_matches_the_reference() {
    // Umfang der Ellipse 5 × 3 (AGM-Wert).
    let c = Curve::Ellipse {
        frame: Frame::WORLD,
        major: 5.0,
        minor: 3.0,
    };
    close(curve_length(&c, 0.0, TAU), 25.526998863398124);
}

#[test]
fn sphere_area() {
    let s = make_sphere(7.0, &tol()).unwrap();
    let f = find_face(&s, |f| matches!(f, Surface::Sphere { .. }));
    close(face_area(&s, f), 615.7521601035994);
}

#[test]
fn cone_side_area() {
    let s = make_cone(5.0, 10.0, &tol()).unwrap();
    let f = find_face(&s, |f| matches!(f, Surface::Cone { .. }));
    close(face_area(&s, f), 175.62036827601816);
    // Randlänge: nur der Grundkreis
    close(loop_length(&s, f), TAU * 5.0);
}

/// Halbes Rohr (Kreis um (10, 0), Radius 2) um die z-Achse gedreht: untere oder obere Hälfte.
fn tube_half(outer: bool) -> Solid {
    let (start, sign) = if outer {
        (DVec2::new(0.0, -2.0), 1.0)
    } else {
        (DVec2::new(0.0, 2.0), -1.0)
    };
    let chain = ProfileLoop {
        start,
        segments: vec![
            Segment::Line {
                to: DVec2::new(10.0, -2.0 * sign),
            },
            Segment::Arc {
                center: DVec2::new(10.0, 0.0),
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 2.0 * sign),
            },
        ],
    };
    revolve(&chain, &Frame::WORLD, &tol()).unwrap()
}

#[test]
fn torus_area_both_halves_make_the_full_torus() {
    let mut sum = 0.0;
    for outer in [true, false] {
        let s = tube_half(outer);
        let f = find_face(&s, |f| matches!(f, Surface::Torus { .. }));
        sum += face_area(&s, f);
    }
    // 4 π² R r mit R = 10, r = 2
    close(sum, 789.5683520871486);
}

#[test]
fn box_face_areas_and_loops() {
    let s = make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap();
    let mut areas: Vec<f64> = s.faces.iter().map(|(id, _)| face_area(&s, id)).collect();
    areas.sort_by(f64::total_cmp);
    for (a, b) in areas.iter().zip([200.0, 200.0, 300.0, 300.0, 600.0, 600.0]) {
        close(*a, b);
    }
    for (id, _) in s.faces.iter() {
        let l = loop_length(&s, id);
        assert!(
            [60.0, 80.0, 100.0].iter().any(|v| (l - v).abs() < 1e-9),
            "{l}"
        );
    }
}

#[test]
fn mesh_area_of_a_cube() {
    let s = make_box(DVec3::splat(10.0), &tol()).unwrap();
    let m = tessellate(&s, &TessellationOptions::default()).unwrap();
    close(mesh_area(&m), 600.0);
}

#[test]
fn face_radius_of_a_cylinder() {
    let s = cylinder();
    let f = find_face(&s, |f| matches!(f, Surface::Cylinder { .. }));
    let (r, p, d) = face_radius(&s, f).unwrap();
    close(r, 5.0);
    assert!(d.cross(DVec3::Z).length() < 1e-12);
    assert!(DVec3::new(p.x, p.y, 0.0).length() < 1e-12);
    // eine Ebene hat keinen Radius
    let plane = find_face(&s, |f| matches!(f, Surface::Plane { .. }));
    assert!(face_radius(&s, plane).is_none());
}

#[test]
fn face_radius_of_a_fillet_torus_is_the_small_radius() {
    let k = AnalyticKernel::default();
    let s = cylinder();
    let top = circle_edge_at(&s, 10.0);
    let blended = k
        .blend(
            &s,
            &BlendRequest {
                edges: vec![BlendEdge {
                    edge: top,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius: 2.0 },
                tangent_chain: false,
            },
        )
        .unwrap()
        .solid;
    let f = find_face(&blended, |f| matches!(f, Surface::Torus { .. }));
    let (r, _, axis) = face_radius(&blended, f).expect("Rundung");
    close(r, 2.0);
    assert!(axis.cross(DVec3::Z).length() < 1e-12);
    // Viertel-Rohr: u voll, v ∈ [0, π/2], Hauptradius 3, Nebenradius 2
    close(face_area(&blended, f), TAU * 2.0 * (3.0 * PI / 2.0 + 2.0));
}

/// Ein Torus ohne Rundungsmarke hat keinen „Radius“.
#[test]
fn untagged_torus_has_no_radius() {
    let s = tube_half(true);
    let f = find_face(&s, |f| matches!(f, Surface::Torus { .. }));
    assert!(face_radius(&s, f).is_none());
}

fn nurbs_cylinder() -> Solid {
    let circle = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(circle).unwrap(),
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, 10.0, &tol()).unwrap()
}

#[test]
fn nurbs_cylinder_values() {
    let s = nurbs_cylinder();
    let side = find_face(&s, |f| matches!(f, Surface::Nurbs(_)));
    close(face_area(&s, side), 314.1592653589793);
    close(loop_length(&s, side), 62.83185307179586);
    for cap in faces_where(&s, |f| matches!(f, Surface::Plane { .. })) {
        close(face_area(&s, cap), 78.53981633974483);
    }
}

/// Kugel r = 7 mit einer Zylinderbohrung r = 2 durch die Mitte: Die Randkurven der Kugelfläche
/// sind im Parameterraum gekrümmt; Fläche 4πR² − 2·2πR·h mit h = R − √(R² − r²).
#[test]
fn sphere_with_hole_has_exact_area() {
    let k = AnalyticKernel::default();
    let sphere = make_sphere(7.0, &tol()).unwrap();
    let hole = k.make_cylinder(2.0, 20.0).unwrap();
    let hole = k
        .transform(&hole, &DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0)))
        .unwrap();
    let s = k.boolean(&sphere, &hole, BoolOp::Difference).unwrap();
    let f = find_face(&s, |f| matches!(f, Surface::Sphere { .. }));
    let h = 7.0 - (49.0f64 - 4.0).sqrt();
    let expect = 4.0 * PI * 49.0 - 2.0 * (2.0 * PI * 7.0 * h);
    close(face_area(&s, f), expect);
    // Wand der Bohrung: 2π r · 2√(R² − r²)
    let wall = find_face(&s, |f| matches!(f, Surface::Cylinder { .. }));
    close(face_area(&s, wall), TAU * 2.0 * 2.0 * (45.0f64).sqrt());
}

/// Ebene Fläche mit Loch: Rechteck minus Kreis.
#[test]
fn plate_with_hole_area() {
    let k = AnalyticKernel::default();
    let plate = make_box(DVec3::new(20.0, 20.0, 5.0), &tol()).unwrap();
    let hole = k.make_cylinder(3.0, 20.0).unwrap();
    let hole = k
        .transform(
            &hole,
            &DMat4::from_translation(DVec3::new(10.0, 10.0, -5.0)),
        )
        .unwrap();
    let s = k.boolean(&plate, &hole, BoolOp::Difference).unwrap();
    let top = s
        .faces
        .iter()
        .find(|(_, f)| {
            matches!(&f.surface, Surface::Plane { frame } if (frame.origin.z - 5.0).abs() < 1e-9)
                && !f.inner.is_empty()
        })
        .map(|(id, _)| id)
        .expect("Deckel mit Loch");
    close(face_area(&s, top), 400.0 - PI * 9.0);
    close(loop_length(&s, top), 80.0 + TAU * 3.0);
}

/// Gekippte Ebene im Abstand `d` vom Ursprung, die den Körper oben abschneidet: Der Rest liegt
/// in `n·x ≤ d`, `n` ist `z` um 30° um die x-Achse gekippt.
fn cut_by_tilted_plane(solid: &Solid, d: f64) -> Solid {
    let k = AnalyticKernel::default();
    let block = make_box(DVec3::splat(80.0), &tol()).unwrap();
    let place = DMat4::from_rotation_x(30f64.to_radians())
        * DMat4::from_translation(DVec3::new(-40.0, -40.0, d));
    let block = k.transform(&block, &place).unwrap();
    k.boolean(solid, &block, BoolOp::Difference).unwrap()
}

/// Die Schnittkurve (Kreis in gekippter Lage) ist im Parameterraum der Kugel gekrümmt; erst die
/// Verfeinerung der Randabtastung bringt die Fläche auf 1e-9: Kappenformel 2πR(R + d).
#[test]
fn sphere_cut_by_a_tilted_plane_has_the_cap_formula_area() {
    let sphere = make_sphere(7.0, &tol()).unwrap();
    let s = cut_by_tilted_plane(&sphere, 3.0);
    let f = find_face(&s, |f| matches!(f, Surface::Sphere { .. }));
    close(face_area(&s, f), TAU * 7.0 * (7.0 + 3.0));
    let disc = find_face(&s, |f| matches!(f, Surface::Plane { .. }));
    close(face_area(&s, disc), PI * (49.0 - 9.0));
}

/// Zylinder r = 5, schräg durch die Mitte (Höhe 10) abgeschnitten: Mantel 2π r · 10, unabhängig
/// von der Neigung. Der Rand ist eine Ellipse, im Parameterraum eine Kosinuskurve.
#[test]
fn cylinder_cut_obliquely_keeps_the_mean_height_area() {
    let k = AnalyticKernel::default();
    let cyl = make_cylinder(5.0, 20.0, &tol()).unwrap();
    let cyl = k
        .transform(&cyl, &DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0)))
        .unwrap();
    let s = cut_by_tilted_plane(&cyl, 0.0);
    let side = find_face(&s, |f| matches!(f, Surface::Cylinder { .. }));
    close(face_area(&s, side), TAU * 5.0 * 10.0);
}

/// Freiformfläche (ebenes B-Spline-Stück mit ungleich verteilten Kontrollpunkten, `x = 2u + 8u²`,
/// `y = 4v`) mit dem Dreieck (0,0), (10,0), (10,4): Die Diagonale ist im Raum gerade, im
/// Parameterraum aber die Kurve `v = 0,2u + 0,8u²`. Ohne Verfeinerung der Geraden bliebe die
/// Fläche um den Sehnenfehler falsch. Referenz: ½ · 10 · 4 = 20.
#[test]
fn straight_edge_on_a_freeform_face_is_refined() {
    use planora_kernel::{Face, HalfEdge, Loop, Vertex};
    use planora_math::nurbs::NurbsSurface;
    let xs = [0.0, 1.0, 10.0];
    let ys = [0.0, 2.0, 4.0];
    let control: Vec<DVec3> = xs
        .iter()
        .flat_map(|x| ys.iter().map(move |y| DVec3::new(*x, *y, 0.0)))
        .collect();
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let surf = NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, control, vec![1.0; 9]).unwrap();
    let surface = Surface::nurbs(surf, false, false).unwrap();

    let mut s = Solid::default();
    let pts = [
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 4.0, 0.0),
    ];
    let v: Vec<_> = pts
        .iter()
        .map(|p| s.vertices.push(Vertex { point: *p }))
        .collect();
    let mut half = Vec::new();
    for i in 0..3 {
        let (a, b) = (pts[i], pts[(i + 1) % 3]);
        let e = s.edges.push(Edge {
            curve: Curve::Line {
                origin: a,
                dir: (b - a).normalize(),
            },
            t0: 0.0,
            t1: a.distance(b),
            start: v[i],
            end: v[(i + 1) % 3],
        });
        half.push(HalfEdge {
            edge: e,
            forward: true,
        });
    }
    let face = s.faces.push(Face {
        surface,
        same_sense: true,
        outer: Loop { half_edges: half },
        inner: vec![],
        patch: Some(planora_kernel::UvRect {
            u0: 0.0,
            u1: 1.0,
            v0: 0.0,
            v1: 1.0,
        }),
        tag: None,
    });
    close(face_area(&s, face), 20.0);
}

/// Gerades Profilstück von `a` nach `b` (Parameter = Bogenlänge).
fn piece(a: DVec3, b: DVec3) -> (Curve, f64, f64) {
    (
        Curve::Line {
            origin: a,
            dir: (b - a).normalize(),
        },
        0.0,
        a.distance(b),
    )
}

/// Skizzenprofil: Fläche = äußere Schleife minus Löcher, gleich wie die Schleifen umlaufen;
/// Randlänge = alle Schleifen. Auch in einer schrägen Ebene.
#[test]
fn profile_area_and_length_with_hole() {
    let frame = Frame::from_origin_normal(
        DVec3::new(3.0, -2.0, 7.0),
        DVec3::new(1.0, 2.0, 2.0).normalize(),
    );
    let p = |x: f64, y: f64| frame.point(x, y, 0.0);
    let q = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
    let outer: Vec<_> = (0..4).map(|i| piece(q[i], q[(i + 1) % 4])).collect();
    let hole_frame = Frame {
        origin: p(5.0, 5.0),
        ..frame
    };
    // Loch im selben Umlaufsinn wie der Rand (die Fläche darf davon nicht abhängen)
    let hole = vec![(
        Curve::Circle {
            frame: hole_frame,
            radius: 2.0,
        },
        0.0,
        TAU,
    )];
    let loops = vec![outer.clone(), hole];
    close(profile_area(&loops, &frame), 100.0 - 4.0 * PI);
    close(profile_length(&loops), 40.0 + 4.0 * PI);
    // Rand rückwärts: gleiche Fläche
    let back: Vec<_> = outer
        .iter()
        .rev()
        .map(|(c, t0, t1)| (c.clone(), *t1, *t0))
        .collect();
    close(profile_area(&[back], &frame), 100.0);
    // Kreisprofil
    let circle = vec![vec![(
        Curve::Circle {
            frame: hole_frame,
            radius: 5.0,
        },
        0.0,
        TAU,
    )]];
    close(profile_area(&circle, &frame), 25.0 * PI);
}
