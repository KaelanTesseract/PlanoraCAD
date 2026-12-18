use planora_kernel::boolean::{SurfaceIntersection, cylinder_cylinder_for_tests};
use planora_kernel::{
    Curve, Face, HalfEdge, Loop, Solid, Surface, curve_is_freeform, edge_surface_tol,
    exact_on_quadrics,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame, TAU, Tolerance};

fn ring(exact: bool) -> NurbsCurve {
    let c =
        NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0, 0.0, TAU).unwrap();
    if exact { c.with_exact_quadric() } else { c }
}

fn solid_with(curve: Curve) -> Solid {
    let mut s = Solid::new();
    let v = s.add_vertex(curve.point(0.0));
    let e = s.add_edge(curve, 0.0, 1.0, v, v);
    s.add_face(Face {
        surface: Surface::Plane {
            frame: Frame::WORLD,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![HalfEdge {
                edge: e,
                forward: true,
            }],
        },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s
}

#[test]
fn transformed_keeps_exact_quadric() {
    let s = solid_with(Curve::nurbs(ring(true)));
    let m = DMat4::from_rotation_x(0.7) * DMat4::from_translation(DVec3::new(1.0, 2.0, 3.0));
    let t = s.transformed(&m).unwrap();
    let (_, e) = t.edges.iter().next().unwrap();
    let Curve::Nurbs(n) = &e.curve else {
        panic!("expected a NURBS edge");
    };
    assert!(n.is_exact_quadric());
    assert!(!curve_is_freeform(&e.curve));
}

/// Gleichmäßiges Skalieren vergrößert auch den Abstand der Kurve zu den Flächen (Zusage:
/// höchstens 0,5 · tol.linear). Ab einem Faktor über 1 fällt das Kennzeichen darum weg; beim
/// Verkleinern (der Abstand schrumpft mit) und bei starren Abbildungen bleibt es.
#[test]
fn enlarging_drops_exact_quadric() {
    let s = solid_with(Curve::nurbs(ring(true)));
    let flagged = |m: DMat4| {
        let t = s.transformed(&m).unwrap();
        let (_, e) = t.edges.iter().next().unwrap();
        let Curve::Nurbs(n) = &e.curve else {
            panic!("expected a NURBS edge");
        };
        assert_eq!(n.is_exact_quadric(), !curve_is_freeform(&e.curve));
        n.is_exact_quadric()
    };
    assert!(!flagged(DMat4::from_scale(DVec3::splat(3.0))));
    assert!(!flagged(
        DMat4::from_rotation_z(0.3) * DMat4::from_scale(DVec3::splat(1.001))
    ));
    assert!(flagged(DMat4::from_scale(DVec3::splat(0.5))));
    assert!(flagged(DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0))));
}

#[test]
fn unflagged_nurbs_stays_freeform() {
    assert!(curve_is_freeform(&Curve::nurbs(ring(false))));
    assert!(!curve_is_freeform(&Curve::Line {
        origin: DVec3::ZERO,
        dir: DVec3::X
    }));
}

#[test]
fn edge_tolerance_of_an_exact_curve_is_linear() {
    let tol = Tolerance::default();
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let exact = Curve::nurbs(ring(true));
    let plain = Curve::nurbs(ring(false));
    assert_eq!(edge_surface_tol(&exact, &cyl, &tol), tol.linear);
    assert_eq!(edge_surface_tol(&plain, &cyl, &tol), 1e-5);
}

/// Bohrung r = 4 mit Achse X quer durch die Welle r = 10 mit Achse Z (Fall 1 der Querbohrung).
fn cross_hole_curves() -> (Surface, Surface, Vec<NurbsCurve>) {
    let hole = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let (res, _) =
        cylinder_cylinder_for_tests(&Frame::WORLD, 10.0, &hole, 4.0, &Tolerance::default());
    let SurfaceIntersection::Curves(cs) = res else {
        panic!("expected curves, got {res:?}");
    };
    let curves = cs
        .iter()
        .map(|c| match c {
            Curve::Nurbs(n) => (**n).clone(),
            other => panic!("expected a NURBS curve, got {other:?}"),
        })
        .collect();
    (
        Surface::Cylinder {
            frame: Frame::WORLD,
            radius: 10.0,
        },
        Surface::Cylinder {
            frame: hole,
            radius: 4.0,
        },
        curves,
    )
}

#[test]
fn exact_on_quadrics_accepts_the_cross_hole_curves() {
    let tol = Tolerance::default();
    let (a, b, curves) = cross_hole_curves();
    assert_eq!(curves.len(), 2);
    for c in &curves {
        assert!(exact_on_quadrics(c, &a, &b, &tol));
        assert!(exact_on_quadrics(c, &b, &a, &tol));
    }
    // Ein Kreis auf Zylinder und Kugel desselben Radius (beide Quadriken).
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    assert!(exact_on_quadrics(&ring(false), &cyl, &sphere, &tol));
}

#[test]
fn exact_on_quadrics_refuses_curves_off_a_surface() {
    let tol = Tolerance::default();
    let (a, b, curves) = cross_hole_curves();
    // Entlang der Wellenachse verschoben: bleibt auf der Welle, liegt 2 · tol.linear neben der
    // Bohrung.
    let shift = DVec3::Z * 2.0 * tol.linear;
    for c in &curves {
        let moved = c.transformed(|p| p + shift).unwrap();
        assert!(!exact_on_quadrics(&moved, &a, &b, &tol));
    }
    // Ein Kontrollpunkt des Kreises um 1e-4 nach außen verschoben: Die Kurve weicht nur
    // zwischen den Enden ab, die Prüfpunkte finden es.
    let c = ring(false);
    let mut points = c.control_points().to_vec();
    let p = points[2];
    points[2] = p + p.normalize() * 1e-4;
    let bent = NurbsCurve::new(
        c.degree(),
        c.knots().knots().to_vec(),
        points,
        c.weights().to_vec(),
    )
    .unwrap();
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    assert!(!exact_on_quadrics(&bent, &cyl, &sphere, &tol));
}

#[test]
fn exact_on_quadrics_needs_cylinder_cone_or_sphere() {
    let tol = Tolerance::default();
    let c = ring(false);
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let cone = Surface::Cone {
        frame: Frame::WORLD,
        radius: 3.0,
        slope: 0.5,
    };
    assert!(exact_on_quadrics(&c, &cyl, &cone, &tol));
    // Ebene und Torus zählen nicht, auch wenn der Kreis genau auf ihnen liegt.
    let plane = Surface::Plane {
        frame: Frame::WORLD,
    };
    let torus = Surface::Torus {
        frame: Frame::WORLD,
        major: 2.0,
        minor: 1.0,
    };
    assert!(!exact_on_quadrics(&c, &cyl, &plane, &tol));
    assert!(!exact_on_quadrics(&c, &torus, &cyl, &tol));
}

/// Grenzfall zu den Proben von `exact_on_quadrics` (256 gleichmäßige Proben im Bereich 0 … 1,
/// also im Abstand 1/255): Der Kreis bekommt eine Beule, die nur zwischen der Probe 100 und
/// der Probe 101 wirkt. Dazu werden dort Knoten eingefügt und ein Kontrollpunkt, dessen
/// Basisfunktion nur innerhalb dieser Lücke ungleich null ist, nach außen verschoben. An allen
/// Proben liegt die Kurve genau auf beiden Flächen, in der Mitte der Lücke etwa 5e-6 daneben.
#[test]
fn exact_on_quadrics_checks_between_the_samples() {
    let tol = Tolerance::default();
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let h = 1.0 / 255.0;
    let u0 = 100.0 * h;
    let mut c = ring(false);
    for f in [0.2, 0.4, 0.6, 0.8] {
        c = c.insert_knot(u0 + f * h, 1).unwrap();
    }
    // Quadratische Basisfunktion mit Träger [u0 + 0.2 h, u0 + 0.8 h].
    let knots = c.knots().knots().to_vec();
    let i = (0..knots.len() - 3)
        .find(|&i| knots[i] == u0 + 0.2 * h && knots[i + 3] == u0 + 0.8 * h)
        .expect("basis function inside the gap");
    let mut points = c.control_points().to_vec();
    let p = points[i];
    points[i] = p + DVec3::new(p.x, p.y, 0.0).normalize() * 7e-6;
    let bumped = NurbsCurve::new(2, knots, points, c.weights().to_vec()).unwrap();
    let off = |u: f64| {
        let q = bumped.point(u);
        cyl.implicit(q).abs().max(sphere.implicit(q).abs())
    };
    let at_samples = (0..256).map(|k| off(k as f64 * h)).fold(0.0, f64::max);
    let between = off(u0 + 0.5 * h);
    eprintln!("at the samples {at_samples:e}, between {between:e}");
    assert!(at_samples <= 1e-12, "on both surfaces at the samples");
    assert!(
        (2e-6..=1e-5).contains(&between),
        "about 5e-6 off between the samples: {between:e}"
    );
    assert!(!exact_on_quadrics(&bumped, &cyl, &sphere, &tol));
    // Gegenprobe: ohne Beule (nur mit den eingefügten Knoten) bleibt die Kurve exakt.
    assert!(exact_on_quadrics(&c, &cyl, &sphere, &tol));
}
