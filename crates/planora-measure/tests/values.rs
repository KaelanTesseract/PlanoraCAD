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
    loop_length, mesh_area, profile_area, profile_is_planar, profile_length,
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

/// Fläche, deren äußere Schleife aus den vier Halbkanten `edges` (mit Richtung) besteht.
fn single_face(
    mut s: Solid,
    surface: Surface,
    patch: planora_kernel::UvRect,
    edges: &[(Id<Edge>, bool)],
) -> (Solid, Id<Face>) {
    use planora_kernel::{HalfEdge, Loop};
    let half_edges = edges
        .iter()
        .map(|&(edge, forward)| HalfEdge { edge, forward })
        .collect();
    let face = s.faces.push(Face {
        surface,
        same_sense: true,
        outer: Loop { half_edges },
        inner: vec![],
        patch: Some(patch),
        tag: None,
    });
    (s, face)
}

/// Kegel um die z-Achse mit der Spitze im Ursprung (halber Öffnungswinkel 30°), dessen
/// Parameterbereich die Spitze kreuzt: Mantellinie `below` unter und `above` über der Spitze.
fn cone_across_the_apex(below: f64, above: f64) -> (Solid, Id<Face>) {
    use planora_kernel::Vertex;
    let half = 30f64.to_radians();
    let slope = half.tan();
    let (v0, v1) = (-below * half.cos(), above * half.cos());
    let surface = Surface::Cone {
        frame: Frame::WORLD,
        radius: 0.0,
        slope,
    };
    let mut s = Solid::default();
    let (p0, p1) = (surface.point(0.0, v0), surface.point(0.0, v1));
    let a = s.vertices.push(Vertex { point: p0 });
    let b = s.vertices.push(Vertex { point: p1 });
    // Unter der Spitze liegt der Kreispunkt bei u = 0 auf der −x-Seite: Rahmen um π gedreht.
    let low = Frame {
        origin: DVec3::new(0.0, 0.0, v0),
        x: -DVec3::X,
        y: -DVec3::Y,
        z: DVec3::Z,
    };
    let high = Frame {
        origin: DVec3::new(0.0, 0.0, v1),
        ..Frame::WORLD
    };
    let mut edge = |curve, t1, start, end| {
        s.edges.push(Edge {
            curve,
            t0: 0.0,
            t1,
            start,
            end,
        })
    };
    let bottom = edge(
        Curve::Circle {
            frame: low,
            radius: -slope * v0,
        },
        TAU,
        a,
        a,
    );
    let seam = edge(
        Curve::Line {
            origin: p0,
            dir: (p1 - p0).normalize(),
        },
        p0.distance(p1),
        a,
        b,
    );
    let top = edge(
        Curve::Circle {
            frame: high,
            radius: slope * v1,
        },
        TAU,
        b,
        b,
    );
    single_face(
        s,
        surface,
        planora_kernel::UvRect {
            u0: 0.0,
            u1: TAU,
            v0,
            v1,
        },
        &[(bottom, true), (seam, true), (top, false), (seam, false)],
    )
}

/// Beide Hälften des Kegels (Mantellinien 3 und 5 beidseits der Spitze) zählen: `π sin α (L₁² + L₂²)`.
#[test]
fn cone_area_across_the_apex_counts_both_nappes() {
    let (s, f) = cone_across_the_apex(3.0, 5.0);
    close(
        face_area(&s, f),
        PI * 30f64.to_radians().sin() * (9.0 + 25.0),
    );
}

/// Ringtorus-Fläche mit großem Radius `a` und kleinem `b`, voller Patch (beide Nähte).
fn full_torus(a: f64, b: f64) -> (Solid, Id<Face>) {
    use planora_kernel::{UvRect, Vertex};
    let surface = Surface::Torus {
        frame: Frame::WORLD,
        major: a,
        minor: b,
    };
    let mut s = Solid::default();
    let v = s.vertices.push(Vertex {
        point: DVec3::new(a + b, 0.0, 0.0),
    });
    let around = s.edges.push(Edge {
        curve: Curve::Circle {
            frame: Frame::WORLD,
            radius: a + b,
        },
        t0: 0.0,
        t1: TAU,
        start: v,
        end: v,
    });
    let tube = s.edges.push(Edge {
        curve: Curve::Circle {
            frame: Frame {
                origin: DVec3::new(a, 0.0, 0.0),
                x: DVec3::X,
                y: DVec3::Z,
                z: -DVec3::Y,
            },
            radius: b,
        },
        t0: 0.0,
        t1: TAU,
        start: v,
        end: v,
    });
    single_face(
        s,
        surface,
        UvRect {
            u0: 0.0,
            u1: TAU,
            v0: 0.0,
            v1: TAU,
        },
        &[(around, true), (tube, true), (around, false), (tube, false)],
    )
}

/// Spindeltorus (`a < b`): Der Integrand `b |a + b cos v|` wechselt das Vorzeichen, die Fläche
/// zählt die Innenseite positiv: `2π b² (4 c v₀ − 2π c + 4 √(1 − c²))`, `c = a/b`, `v₀ = acos(−c)`.
#[test]
fn spindle_torus_area_uses_the_absolute_value() {
    let (a, b) = (2.0f64, 5.0f64);
    let (s, f) = full_torus(a, b);
    let c = a / b;
    let v0 = (-c).acos();
    let want = TAU * b * b * (4.0 * c * v0 - TAU * c + 4.0 * (1.0 - c * c).sqrt());
    close(face_area(&s, f), want);
}

/// Der Ringtorus (a > b) ist von der Änderung unberührt: 4π² a b.
#[test]
fn ring_torus_area_is_unchanged() {
    let (s, f) = full_torus(10.0, 2.0);
    close(face_area(&s, f), 4.0 * PI * PI * 10.0 * 2.0);
}

/// Die Randlänge summiert in fester Reihenfolge: 20 Aufrufe geben dieselben Bits.
#[test]
fn loop_length_is_bitwise_stable() {
    // Unregelmäßiges Sechseck, dessen sechs Kantenlängen sich in den letzten Stellen unterscheiden.
    let pts = [
        (0.0, 0.0),
        (7.3, 0.4),
        (11.1, 5.9),
        (8.7, 12.3),
        (2.9, 10.1),
        (-1.7, 4.6),
    ];
    let chain = ProfileLoop {
        start: DVec2::new(pts[0].0, pts[0].1),
        segments: pts[1..]
            .iter()
            .chain(&pts[..1])
            .map(|p| Segment::Line {
                to: DVec2::new(p.0, p.1),
            })
            .collect(),
    };
    let profile = Profile {
        outer: chain,
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 10.0, &tol()).unwrap();
    let f = faces_where(&s, |f| matches!(f, Surface::Plane { .. }))
        .into_iter()
        .find(|f| s.faces[*f].outer.half_edges.len() == 6)
        .expect("Sechseckfläche");
    let first = loop_length(&s, f).to_bits();
    for _ in 0..20 {
        assert_eq!(loop_length(&s, f).to_bits(), first);
    }
}

/// Kugel als NURBS-Drehfläche (Halbkreis um die z-Achse): Pole oben und unten.
fn nurbs_ball(r: f64) -> Solid {
    let arc = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(r, 0.0, 0.0),
        DVec3::new(0.0, r, 0.0),
        -PI / 2.0,
        PI,
    )
    .unwrap();
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -r),
        segments: vec![Segment::Nurbs {
            curve: std::sync::Arc::new(arc),
        }],
    };
    revolve(&chain, &Frame::WORLD, &tol()).unwrap()
}

/// Freiformfläche mit Pol: Die Ebene durch den Nordpol (Normale 30° zur Achse gekippt) schneidet
/// einen Kreis heraus, der durch den Pol läuft und im Parameterraum gekrümmt ist. Die Kugelfläche
/// des Restkörpers hat die Fläche `4πR² − 2πR h` mit `h = R − R cos 30°`. Die Sehnen am Pol
/// tragen zur Fläche bei; ohne sie bleibt der Fehler bei 1,2e-7, mit ihnen unter 5e-8 (der Rest
/// ist die Anpassung der Schnittkurve).
#[test]
fn freeform_pole_with_slanted_trim_matches_the_cap_formula() {
    let r = 10.0;
    let ball = nurbs_ball(r);
    assert!(
        ball.faces
            .iter()
            .any(|(_, f)| matches!(&f.surface, Surface::Nurbs(d) if !d.poles_v().is_empty())),
        "Pol erwartet"
    );
    let s = cut_by_tilted_plane(&ball, r * 30f64.to_radians().cos());
    let free = find_face(&s, |f| matches!(f, Surface::Nurbs(_)));
    let h = r - r * 30f64.to_radians().cos();
    let want = 4.0 * PI * r * r - TAU * r * h;
    let got = face_area(&s, free);
    assert!(
        ((got - want) / want).abs() < 5e-8,
        "{got} statt {want} (relativ {:e})",
        ((got - want) / want).abs()
    );
}

/// Kegelstück über die Spitze mit `u` in `[0, sweep]` (kleiner als ein voller Umlauf): vier Ränder,
/// zwei Kreisbögen (unter und über der Spitze) und zwei Mantellinien.
fn cone_piece_across_the_apex(below: f64, above: f64, sweep: f64) -> (Solid, Id<Face>) {
    use planora_kernel::Vertex;
    let half = 30f64.to_radians();
    let slope = half.tan();
    let (v0, v1) = (-below * half.cos(), above * half.cos());
    let surface = Surface::Cone {
        frame: Frame::WORLD,
        radius: 0.0,
        slope,
    };
    let mut s = Solid::default();
    let mut vert = |u: f64, v: f64| {
        s.vertices.push(Vertex {
            point: surface.point(u, v),
        })
    };
    let (a0, a1, b0, b1) = (
        vert(0.0, v0),
        vert(sweep, v0),
        vert(0.0, v1),
        vert(sweep, v1),
    );
    let low = Frame {
        origin: DVec3::new(0.0, 0.0, v0),
        x: -DVec3::X,
        y: -DVec3::Y,
        z: DVec3::Z,
    };
    let high = Frame {
        origin: DVec3::new(0.0, 0.0, v1),
        ..Frame::WORLD
    };
    let mut edge = |curve, t1, start, end| {
        s.edges.push(Edge {
            curve,
            t0: 0.0,
            t1,
            start,
            end,
        })
    };
    let bottom = edge(
        Curve::Circle {
            frame: low,
            radius: -slope * v0,
        },
        sweep,
        a0,
        a1,
    );
    let top = edge(
        Curve::Circle {
            frame: high,
            radius: slope * v1,
        },
        sweep,
        b0,
        b1,
    );
    let line = |u: f64| {
        let (p0, p1) = (surface.point(u, v0), surface.point(u, v1));
        (
            Curve::Line {
                origin: p0,
                dir: (p1 - p0).normalize(),
            },
            p0.distance(p1),
        )
    };
    let (c0, l0) = line(0.0);
    let (c1, l1) = line(sweep);
    let seam0 = edge(c0, l0, a0, b0);
    let seam1 = edge(c1, l1, a1, b1);
    single_face(
        s,
        surface.clone(),
        planora_kernel::UvRect {
            u0: 0.0,
            u1: sweep,
            v0,
            v1,
        },
        &[(bottom, true), (seam1, true), (top, false), (seam0, false)],
    )
}

/// Ein Kegelstück über die Spitze (u-Bereich 90° und 200°) hat den entsprechenden Anteil beider
/// Hälften: `sweep/2 · sin α · (L₁² + L₂²)`.
#[test]
fn cone_piece_across_the_apex_counts_both_nappes() {
    for sweep in [PI / 2.0, 200f64.to_radians()] {
        let (s, f) = cone_piece_across_the_apex(3.0, 5.0, sweep);
        close(
            face_area(&s, f),
            0.5 * sweep * 30f64.to_radians().sin() * (9.0 + 25.0),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// TP 10 Paket 1, Task 5: NURBS-Kreise und -Zylinder, Schleifen, nicht ebene Profile
// ---------------------------------------------------------------------------------------------

/// Rationaler quadratischer Kreis mit Radius `r` um den Ursprung in der xy-Ebene.
fn nurbs_ring(r: f64) -> NurbsCurve {
    NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(r, 0.0, 0.0),
        DVec3::new(0.0, r, 0.0),
        0.0,
        TAU,
    )
    .unwrap()
}

/// Gerader Zylinder r = `r`, h = 10, dessen Mantel und Randkreise NURBS sind (Extrusion eines
/// NURBS-Kreises).
fn extruded_nurbs_cylinder(r: f64) -> Solid {
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(nurbs_ring(r)).unwrap(),
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, 10.0, &tol()).unwrap()
}

fn nurbs_edges(s: &Solid) -> Vec<Id<Edge>> {
    s.edges
        .iter()
        .filter(|(_, e)| matches!(e.curve, Curve::Nurbs(_)))
        .map(|(id, _)| id)
        .collect()
}

/// Eine NURBS-Kreiskante (wie aus STEP) gilt als Kreis; die ebene Deckfläche, deren Rand sie
/// ist, als Kreisfläche.
#[test]
fn nurbs_circle_edge_is_recognized_as_circle() {
    let s = extruded_nurbs_cylinder(3.0);
    let edges = nurbs_edges(&s);
    assert!(!edges.is_empty(), "keine NURBS-Kante");
    for e in edges {
        let c = edge_circle(&s, e).expect("NURBS-Kreis erkannt");
        assert!((c.radius - 3.0).abs() <= 1e-9, "{c:?}");
        assert!(c.full, "{c:?}");
        assert!(c.center.truncate().length() <= 1e-9, "{c:?}");
        assert!(c.axis.normalize().cross(DVec3::Z).length() <= 1e-9, "{c:?}");
    }
    for cap in faces_where(&s, |f| matches!(f, Surface::Plane { .. })) {
        let c = face_circle(&s, cap).expect("Deckfläche als Kreisfläche erkannt");
        assert!((c.radius - 3.0).abs() <= 1e-9, "{c:?}");
    }
}

/// Zylinder r = 3, h = 20, dessen Mantel eine NURBS-Drehfläche einer Strecke ist (wie
/// `nurbs_cylinder` in `planora-step/tests/stage3.rs`).
fn revolved_nurbs_cylinder() -> (Solid, Id<Face>) {
    use planora_math::nurbs::NurbsSurface;
    let (r, h) = (3.0, 20.0);
    let mut solid = make_cylinder(r, h, &tol()).unwrap();
    let foot = DVec3::new(r, 0.0, 0.0);
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![foot, foot + DVec3::Z * h],
        vec![1.0; 2],
    )
    .unwrap();
    let surface = Surface::nurbs(
        NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap(),
        true,
        false,
    )
    .unwrap();
    let id = find_face(&solid, |f| matches!(f, Surface::Cylinder { .. }));
    solid.faces[id].surface = surface;
    solid.faces[id].patch = Some(planora_kernel::UvRect {
        u0: 0.0,
        u1: TAU,
        v0: 0.0,
        v1: 1.0,
    });
    (solid, id)
}

#[test]
fn nurbs_cylinder_face_has_radius_and_axis() {
    let (s, side) = revolved_nurbs_cylinder();
    let (r, p, d) = face_radius(&s, side).expect("NURBS-Zylinder erkannt");
    assert!((r - 3.0).abs() <= 1e-9, "{r}");
    assert!(d.normalize().cross(DVec3::Z).length() <= 1e-9, "{d}");
    assert!(
        p.truncate().length() <= 1e-9,
        "Achse durch den Ursprung: {p}"
    );
    // auch der Mantel einer Extrusion (dort laufen u und v andersherum)
    let s = extruded_nurbs_cylinder(3.0);
    let side = find_face(&s, |f| matches!(f, Surface::Nurbs(_)));
    let (r, _, d) = face_radius(&s, side).expect("extrudierter NURBS-Zylinder erkannt");
    assert!((r - 3.0).abs() <= 1e-9, "{r}");
    assert!(d.normalize().cross(DVec3::Z).length() <= 1e-9, "{d}");
}

/// Ein Kontrollpunkt um 1e-4 verschoben: Die Kurve weicht weiter als die Kerntoleranz vom
/// Kreis ab und ist kein Kreis mehr.
#[test]
fn curve_off_a_circle_by_more_than_tolerance_is_not_a_circle() {
    let ring = nurbs_ring(3.0);
    let mut ctrl = ring.control_points().to_vec();
    ctrl[2] += DVec3::new(0.0, 1e-4, 0.0);
    let bent = NurbsCurve::new(
        ring.degree(),
        ring.knots().knots().to_vec(),
        ctrl,
        ring.weights().to_vec(),
    )
    .unwrap();
    let mut s = extruded_nurbs_cylinder(3.0);
    let e = nurbs_edges(&s)[0];
    let (a, b) = bent.domain();
    s.edges[e].curve = Curve::nurbs(bent);
    s.edges[e].t0 = a;
    s.edges[e].t1 = b;
    assert_eq!(edge_circle(&s, e), None);
}

/// Kreis aus zwei Halbkreisen, der erste rückwärts: Die Schleife wird aneinandergereiht, die
/// Fläche ist die des Kreises.
#[test]
fn profile_with_reversed_first_curve_has_the_right_area() {
    let r = 4.0;
    let circle = Curve::Circle {
        frame: Frame::WORLD,
        radius: r,
    };
    let loops = vec![vec![(circle.clone(), PI, 0.0), (circle, PI, TAU)]];
    let a = profile_area(&loops, &Frame::WORLD);
    let want = PI * r * r;
    assert!((a - want).abs() <= 1e-12 * want, "{a} statt {want}");
}

/// Dreieck aus drei Stücken in der Reihenfolge Grundlinie, Hypotenuse, linke Kante. Die Schleife
/// läuft Grundlinie, linke Kante, Hypotenuse; nur das mittlere Stück der Liste (die Hypotenuse)
/// liegt also gegen die Listenrichtung und steht vor dem Stück, das davor anschließen muss. Die
/// Schleife wird über alle drei Stücke aneinandergereiht, die Fläche ist 50.
#[test]
fn profile_with_three_pieces_two_reversed_has_the_right_area() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let loops = vec![vec![
        piece(p(10.0, 0.0), p(0.0, 0.0)),
        piece(p(10.0, 0.0), p(0.0, 10.0)),
        piece(p(0.0, 0.0), p(0.0, 10.0)),
    ]];
    let a = profile_area(&loops, &Frame::WORLD);
    assert!((a - 50.0).abs() <= 1e-12 * 50.0, "{a} statt 50");
}

/// Quadrat 10 × 10, an der oberen Kante fehlt ein Stück der Länge 1e-8 (unter der
/// Längentoleranz weggefallen): Die Lücke wird geschlossen, die Fläche ist genau.
#[test]
fn gap_after_a_dropped_tiny_piece_is_closed() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let loops = vec![vec![
        piece(p(0.0, 0.0), p(10.0, 0.0)),
        piece(p(10.0, 0.0), p(10.0, 10.0)),
        piece(p(10.0, 10.0), p(5.0 + 1e-8, 10.0)),
        piece(p(5.0, 10.0), p(0.0, 10.0)),
        piece(p(0.0, 10.0), p(0.0, 0.0)),
    ]];
    let a = profile_area(&loops, &Frame::WORLD);
    assert!((a - 100.0).abs() <= 1e-12 * 100.0, "{a} statt 100");
    // Das Gebiet bleibt geschlossen: über der Lücke liegt der Fußpunkt in der Fläche.
    let profile = planora_measure::Element::Profile {
        loops,
        frame: Frame::WORLD,
    };
    let c = planora_measure::closest(
        &profile,
        &planora_measure::Element::Point(p(5.0, 9.0) + DVec3::Z * 2.0),
        &|| false,
    )
    .unwrap();
    close(c.distance, 2.0);
}

/// Quadrat 10 × 10, eine Ecke um `h` aus der Ebene gehoben.
fn lifted_square(h: f64) -> Vec<Vec<(Curve, f64, f64)>> {
    let q = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, h),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    vec![(0..4).map(|i| piece(q[i], q[(i + 1) % 4])).collect()]
}

/// Randkurven 0,1 mm aus der Ebene: keine Fläche (NaN; die App zeigt dazu einen Hinweis).
#[test]
fn non_planar_profile_area_is_nan() {
    let loops = lifted_square(0.1);
    assert!(!profile_is_planar(&loops, &Frame::WORLD));
    assert!(profile_area(&loops, &Frame::WORLD).is_nan());
}

/// 1e-9 aus der Ebene liegt in der Kerntoleranz: gemessen wie eben.
#[test]
fn planar_profile_within_tolerance_still_measures() {
    let loops = lifted_square(1e-9);
    assert!(profile_is_planar(&loops, &Frame::WORLD));
    close(profile_area(&loops, &Frame::WORLD), 100.0);
}
