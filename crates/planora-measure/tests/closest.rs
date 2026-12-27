//! Kürzester Abstand zwischen zwei Messelementen (`closest`): Formelfälle, globale Suche,
//! Rand beschnittener Flächen, Maßstab, Lage in der Welt, Abbruch.

use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{
    AnalyticKernel, Curve, Edge, Face, Id, Kernel, Profile, ProfileLoop, Segment, Solid, Surface,
    UvRect, extrude, revolve,
};
use planora_math::nurbs::NurbsSurface;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use planora_measure::testing::point_to_face;
use planora_measure::{Closest, Element, MeasureError, closest};
use std::sync::Arc;

const EPS: f64 = 1e-9;

fn never() -> bool {
    false
}

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn tol() -> Tolerance {
    Tolerance::default()
}

fn moved(s: &Solid, by: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(by)).unwrap()
}

fn cube(size: f64) -> Solid {
    make_box(DVec3::splat(size), &tol()).unwrap()
}

fn body(s: Solid) -> Element {
    Element::Body { solid: Arc::new(s) }
}

fn find_face(solid: &Solid, pred: impl Fn(&Surface) -> bool) -> Id<Face> {
    solid
        .faces
        .iter()
        .find(|(_, f)| pred(&f.surface))
        .map(|(id, _)| id)
        .expect("Fläche nicht gefunden")
}

/// Ebene Fläche mit Normale ±z auf der Höhe `z`.
fn planar_at_z(z: f64) -> impl Fn(&Surface) -> bool {
    move |s| match s {
        Surface::Plane { frame } => frame.z.z.abs() > 0.5 && (frame.origin.z - z).abs() < 1e-9,
        _ => false,
    }
}

fn face_el(solid: Arc<Solid>, face: Id<Face>) -> Element {
    Element::Face { solid, face }
}

/// Gerade Kante mit den Endpunkten `a` und `b` (beliebige Richtung).
fn find_edge(solid: &Solid, a: DVec3, b: DVec3) -> Id<Edge> {
    solid
        .edges
        .iter()
        .find(|(_, e)| {
            let p = solid.vertices[e.start].point;
            let q = solid.vertices[e.end].point;
            matches!(e.curve, Curve::Line { .. })
                && ((p.distance(a) < 1e-9 && q.distance(b) < 1e-9)
                    || (p.distance(b) < 1e-9 && q.distance(a) < 1e-9))
        })
        .map(|(id, _)| id)
        .expect("Kante nicht gefunden")
}

fn measure(a: &Element, b: &Element) -> Closest {
    closest(a, b, &never).expect("Messung")
}

/// Abstand und Fußpunkte passen zusammen.
fn assert_consistent(c: &Closest) {
    assert!(
        (c.a.distance(c.b) - c.distance).abs() < 1e-9,
        "Fußpunkte {:?} {:?} passen nicht zu {}",
        c.a,
        c.b,
        c.distance
    );
}

fn assert_dist(c: &Closest, expected: f64) {
    assert!(
        (c.distance - expected).abs() < EPS,
        "Abstand {} statt {expected}",
        c.distance
    );
    assert_consistent(c);
}

#[test]
fn boxes_apart() {
    let a = body(cube(10.0));
    let b = body(moved(&cube(10.0), DVec3::new(25.0, 0.0, 0.0)));
    let c = measure(&a, &b);
    assert_dist(&c, 15.0);
    assert!((c.a.x - 10.0).abs() < EPS && (c.b.x - 25.0).abs() < EPS);
    // Reihenfolge der Elemente vertauscht: Fußpunkte ebenfalls vertauscht
    let c = measure(&b, &a);
    assert_dist(&c, 15.0);
    assert!((c.a.x - 25.0).abs() < EPS && (c.b.x - 10.0).abs() < EPS);
}

#[test]
fn touching_and_intersecting_bodies_are_zero() {
    let a = body(cube(10.0));
    let touching = body(moved(&cube(10.0), DVec3::new(10.0, 0.0, 0.0)));
    let c = measure(&a, &touching);
    assert_eq!(c.distance, 0.0);
    let overlapping = body(moved(&cube(10.0), DVec3::new(5.0, 3.0, 2.0)));
    let c = measure(&a, &overlapping);
    assert_eq!(c.distance, 0.0);
}

#[test]
fn sphere_to_box_face() {
    let sphere = body(make_sphere(5.0, &tol()).unwrap());
    let b = Arc::new(moved(&cube(10.0), DVec3::new(-5.0, -5.0, 10.0)));
    let bottom = find_face(&b, planar_at_z(10.0));
    let c = measure(&sphere, &face_el(b, bottom));
    assert_dist(&c, 5.0);
    assert!(c.a.distance(DVec3::new(0.0, 0.0, 5.0)) < 1e-6);
}

#[test]
fn parallel_cylinders() {
    let a = make_cylinder(2.0, 10.0, &tol()).unwrap();
    let b = moved(&a, DVec3::new(10.0, 0.0, 0.0));
    let c = measure(&body(a), &body(b));
    assert_dist(&c, 6.0);
}

#[test]
fn crossed_cylinders() {
    let base = make_cylinder(2.0, 20.0, &tol()).unwrap();
    // Achse z, z in [-10, 10]
    let a = moved(&base, DVec3::new(0.0, 0.0, -10.0));
    // Achse x (Drehung um y), x in [-10, 10], bei y = 10
    let turned = k()
        .transform(&base, &DMat4::from_rotation_y(PI / 2.0))
        .unwrap();
    let b = moved(&turned, DVec3::new(-10.0, 10.0, 0.0));
    let c = measure(&body(a), &body(b));
    assert_dist(&c, 6.0);
    assert!(c.a.distance(DVec3::new(0.0, 2.0, 0.0)) < 1e-6);
    assert!(c.b.distance(DVec3::new(0.0, 8.0, 0.0)) < 1e-6);
}

/// Drehkörper mit Ringfläche (R = 10, r = 2) in z = 0: Achse → äußere Rohrhälfte → Achse.
/// Ein voller Ring lässt sich nicht drehen (Profil muss an der Achse enden).
fn torus_solid() -> Solid {
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -2.0),
        segments: vec![
            Segment::Line {
                to: DVec2::new(10.0, -2.0),
            },
            Segment::Arc {
                center: DVec2::new(10.0, 0.0),
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 2.0),
            },
        ],
    };
    revolve(&chain, &Frame::WORLD, &tol()).unwrap()
}

#[test]
fn torus_to_plane() {
    let torus = Arc::new(torus_solid());
    let f = find_face(&torus, |s| matches!(s, Surface::Torus { .. }));
    let plane = Element::Plane {
        frame: Frame::from_origin_normal(DVec3::new(0.0, 0.0, 5.0), DVec3::Z),
    };
    let c = measure(&face_el(torus.clone(), f), &plane);
    assert_dist(&c, 3.0);
    assert!((c.a.z - 2.0).abs() < 1e-6 && (c.b.z - 5.0).abs() < EPS);
    let c = measure(&plane, &Element::Body { solid: torus });
    assert_dist(&c, 3.0);
    // Ring um die x-Achse gekippt: der höchste Punkt (z = 12) liegt nun im Inneren der Fläche.
    let tilted = Arc::new(
        k().transform(&torus_solid(), &DMat4::from_rotation_x(PI / 2.0))
            .unwrap(),
    );
    let f = find_face(&tilted, |s| matches!(s, Surface::Torus { .. }));
    let plane = Element::Plane {
        frame: Frame::from_origin_normal(DVec3::new(0.0, 0.0, 17.0), DVec3::Z),
    };
    let c = measure(&face_el(tilted, f), &plane);
    assert_dist(&c, 5.0);
    assert!(c.a.distance(DVec3::new(0.0, 0.0, 12.0)) < 1e-6);
}

#[test]
fn point_over_hole_measures_to_the_hole_rim() {
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(10.0, 10.0), 3.0)],
    };
    let plate = Arc::new(extrude(&profile, &Frame::WORLD, 5.0, &tol()).unwrap());
    let top = find_face(&plate, planar_at_z(5.0));
    let p = Element::Point(DVec3::new(10.0, 10.0, 10.0));
    let c = measure(&p, &face_el(plate, top));
    assert_dist(&c, 34f64.sqrt());
    assert!((c.distance - 5.830951894845301).abs() < EPS);
    assert!((c.b.z - 5.0).abs() < EPS);
    assert!(((c.b.x - 10.0).hypot(c.b.y - 10.0) - 3.0).abs() < EPS);
}

#[test]
fn edge_to_edge_skew() {
    let a = Arc::new(cube(10.0));
    let ea = find_edge(&a, DVec3::new(0.0, 0.0, 10.0), DVec3::new(10.0, 0.0, 10.0));
    // Zweiter Würfel um 30° um z gedreht; seine untere Vorderkante kreuzt die erste oberhalb.
    let turned = k()
        .transform(&cube(10.0), &DMat4::from_rotation_z(PI / 6.0))
        .unwrap();
    let u = DVec3::new((PI / 6.0).cos(), (PI / 6.0).sin(), 0.0);
    let shift = DVec3::new(5.0, 1.0, 13.0) - u * 5.0;
    let b = Arc::new(moved(&turned, shift));
    let eb = find_edge(&b, shift, shift + u * 10.0);
    // Formel windschiefe Geraden: |(P2 - P1) . (u1 x u2)| / |u1 x u2|
    let p1 = DVec3::new(0.0, 0.0, 10.0);
    let u1 = DVec3::X;
    let n = u1.cross(u);
    let expected = (shift - p1).dot(n).abs() / n.length();
    let c = measure(
        &Element::Edge { solid: a, edge: ea },
        &Element::Edge { solid: b, edge: eb },
    );
    assert_dist(&c, expected);
}

/// Kasten 20 x 20 x 20 ab `origin`, dessen Deck- (`top`) oder Bodenfläche durch eine bikubische
/// NURBS-Fläche über einem 7 x 7-Netz ersetzt ist; `h[i][j]` = Höhe des Kontrollpunkts über
/// (bzw. bei `top = false` über) der ursprünglichen Ebene, am Rand 0 (Randkurven = Kanten).
fn wavy_box(origin: DVec3, top: bool, h: [[f64; 7]; 7]) -> (Solid, Id<Face>) {
    let size = 20.0;
    let mut solid = moved(&cube(size), origin);
    let z0 = origin.z + if top { size } else { 0.0 };
    let id = find_face(&solid, planar_at_z(z0));
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.25, 0.5, 0.75, 1.0, 1.0, 1.0, 1.0];
    let mut control = Vec::new();
    for (i, row) in h.iter().enumerate() {
        for (j, hij) in row.iter().enumerate() {
            control.push(DVec3::new(
                origin.x + size * i as f64 / 6.0,
                origin.y + size * j as f64 / 6.0,
                z0 + hij,
            ));
        }
    }
    let ns = NurbsSurface::new(3, 3, knots.clone(), knots, 7, 7, control, vec![1.0; 49]).unwrap();
    let surface = Surface::nurbs(ns, false, false).unwrap();
    let outward = if top { DVec3::Z } else { -DVec3::Z };
    let same_sense = surface.normal(0.5, 0.5).dot(outward) > 0.0;
    let f = &mut solid.faces[id];
    f.surface = surface;
    f.same_sense = same_sense;
    f.patch = Some(UvRect {
        u0: 0.0,
        u1: 1.0,
        v0: 0.0,
        v1: 1.0,
    });
    (solid, id)
}

/// Höhenfeld der unteren Fläche: drei Hügel. Der breite flache (Kontrollpunkte 1..=2 x 1..=2,
/// erster Gitterbereich) liegt nur rund 0,0003 mm weiter weg als der schmale steile bei (5, 4),
/// der das Minimum trägt; der dritte bei (2, 5) ist deutlich niedriger. Das Grobnetz weicht am
/// steilen Hügel mehr ab als am flachen: ohne Abweichung in der Schranke gewinnt grob der falsche
/// (Mutationsprobe).
const HILLS: [[f64; 7]; 7] = [
    [0.0; 7],
    [0.0, 0.51, 0.51, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.51, 0.51, 0.0, 0.0, 0.7, 0.0],
    [0.0; 7],
    [0.0; 7],
    [0.0, 0.0, 0.0, 0.0, 1.2, 0.0, 0.0],
    [0.0; 7],
];

/// Höhenfeld der oberen Fläche (nach oben, weg von der unteren): zwei Mulden abseits der Hügel.
const DIPS: [[f64; 7]; 7] = [
    [0.0; 7],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.3, 0.0],
    [0.0; 7],
    [0.0; 7],
    [0.0, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0; 7],
    [0.0; 7],
];

#[test]
fn wavy_surfaces_find_the_global_minimum() {
    let (lower, fa) = wavy_box(DVec3::ZERO, true, HILLS);
    let (upper, fb) = wavy_box(DVec3::new(0.0, 0.0, 23.0), false, DIPS);
    let lower = Arc::new(lower);
    let upper = Arc::new(upper);
    let c = measure(&face_el(lower.clone(), fa), &face_el(upper.clone(), fb));
    assert_consistent(&c);

    // Dichte Abtastung der unteren Fläche (500 x 500), jeweils genaues Lot auf die obere. Die
    // obere Fläche liegt ganz über z = 23 (Kontrollpunkte), das schneidet die Abtastung ab.
    let Surface::Nurbs(d) = &lower.faces[fa].surface else {
        unreachable!()
    };
    let n = 500;
    let mut samples: Vec<DVec3> = (0..n)
        .flat_map(|i| (0..n).map(move |j| (i, j)))
        .map(|(i, j)| d.point(i as f64 / (n - 1) as f64, j as f64 / (n - 1) as f64))
        .collect();
    samples.sort_by(|p, q| q.z.total_cmp(&p.z));
    let mut sampled = f64::INFINITY;
    for p in samples {
        if 23.0 - p.z >= sampled {
            break;
        }
        sampled = sampled.min(point_to_face(&upper, fb, p).distance);
    }
    assert!(
        c.distance <= sampled + 1e-9,
        "{} größer als die Abtastung {sampled}",
        c.distance
    );
    assert!(
        c.distance >= sampled - 1e-4,
        "{} weit unter der Abtastung {sampled}",
        c.distance
    );
}

#[test]
fn tiny_and_huge_boxes_measure_exactly() {
    for (size, gap) in [(0.001, 0.002), (1e6, 3e5)] {
        let a = body(cube(size));
        let b = body(moved(&cube(size), DVec3::new(size + gap, 0.0, 0.0)));
        let c = measure(&a, &b);
        assert!(
            ((c.distance - gap) / gap).abs() < 1e-9,
            "Größe {size}: {} statt {gap}",
            c.distance
        );
    }
}

#[test]
fn moved_body_is_measured_in_world() {
    let shift = DVec3::new(30.0, -40.0, 7.0);
    let m = body(moved(&cube(10.0), shift));
    let c = measure(&Element::Point(DVec3::ZERO), &m);
    // nächster Punkt des verschobenen Würfels [30,40] x [-40,-30] x [7,17] zum Ursprung
    assert_dist(&c, DVec3::new(30.0, -30.0, 7.0).length());
    assert!(c.b.distance(DVec3::new(30.0, -30.0, 7.0)) < EPS);
    let c = measure(&body(cube(10.0)), &m);
    assert_dist(&c, DVec3::new(20.0, 30.0, 0.0).length());
}

#[test]
fn cancel_stops() {
    let a = body(cube(10.0));
    let b = body(moved(&cube(10.0), DVec3::new(25.0, 0.0, 0.0)));
    assert_eq!(closest(&a, &b, &|| true), Err(MeasureError::Cancelled));
}

/// Abbruch in der Suchschleife: Vor der Suche fragen `closest` und der Aufbau beider Seiten je
/// einmal (3 Aufrufe); der vierte kommt aus der Schleife und ist das erste Ja. Die Messung endet
/// dort sofort, ohne Flächen zu vernetzen.
#[test]
fn cancel_inside_the_search_loop_stops_quickly() {
    let a = body(make_sphere(5.0, &tol()).unwrap());
    let b = body(moved(
        &make_cylinder(3.0, 8.0, &tol()).unwrap(),
        DVec3::new(20.0, 3.0, 1.0),
    ));
    let calls = std::cell::Cell::new(0usize);
    let late = || {
        calls.set(calls.get() + 1);
        calls.get() > 3
    };
    let t = std::time::Instant::now();
    let r = closest(&a, &b, &late);
    let elapsed = t.elapsed();
    assert_eq!(r, Err(MeasureError::Cancelled));
    assert_eq!(calls.get(), 4, "ends at the first yes");
    assert!(
        elapsed < std::time::Duration::from_millis(50),
        "cancel took {elapsed:?}"
    );
    // Ohne Abbruch fragt die Suche öfter: der vierte Aufruf lag wirklich in der Schleife.
    let calls = std::cell::Cell::new(0usize);
    let count = || {
        calls.set(calls.get() + 1);
        false
    };
    closest(&a, &b, &count).unwrap();
    assert!(calls.get() > 4, "only {} calls", calls.get());
}

#[test]
fn planes_parallel_and_crossing() {
    let p = |o: DVec3, n: DVec3| Element::Plane {
        frame: Frame::from_origin_normal(o, n),
    };
    let c = measure(
        &p(DVec3::ZERO, DVec3::Z),
        &p(DVec3::new(3.0, 1.0, 4.0), -DVec3::Z),
    );
    assert_dist(&c, 4.0);
    let c = measure(
        &p(DVec3::ZERO, DVec3::Z),
        &p(DVec3::new(0.0, 0.0, 4.0), DVec3::X),
    );
    assert_eq!(c.distance, 0.0);
    // Ebene gegen Körper: die nächste Würfelfläche
    let c = measure(&p(DVec3::new(0.0, 0.0, -2.0), DVec3::Z), &body(cube(10.0)));
    assert_dist(&c, 2.0);
}

#[test]
fn sketch_curve_and_profile() {
    let circle = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    let c = measure(
        &Element::Curve {
            curve: circle.clone(),
            t0: 0.0,
            t1: std::f64::consts::TAU,
        },
        &Element::Point(DVec3::new(0.0, 0.0, 12.0)),
    );
    assert_dist(&c, 13.0);
    // Profil aus vier Strecken (Quadrat 10 x 10 in z = 0) gegen einen Punkt über einer Ecke
    let line = |a: DVec3, b: DVec3| {
        (
            Curve::Line {
                origin: a,
                dir: (b - a).normalize(),
            },
            0.0,
            a.distance(b),
        )
    };
    let q = [
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 0.0),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    let profile = Element::Profile {
        loops: vec![(0..4).map(|i| line(q[i], q[(i + 1) % 4])).collect()],
        frame: Frame::WORLD,
    };
    let c = measure(&Element::Point(DVec3::new(13.0, 14.0, 0.0)), &profile);
    assert_dist(&c, 5.0);
    // Profil gegen Kreis darüber (z = 3, r = 1, berührt x = 10 über der Kante): Abstand 3
    let c = measure(
        &profile,
        &Element::Curve {
            curve: Curve::Circle {
                frame: Frame::from_origin_normal(DVec3::new(11.0, 0.0, 3.0), DVec3::Z),
                radius: 1.0,
            },
            t0: 0.0,
            t1: std::f64::consts::TAU,
        },
    );
    assert_dist(&c, 3.0);
}

#[test]
fn mesh_body_uses_its_triangles() {
    let mesh = planora_mesh::tessellate(&cube(10.0), &planora_mesh::TessellationOptions::default())
        .unwrap();
    let m = Element::MeshBody {
        mesh: Arc::new(mesh),
    };
    let c = measure(&Element::Point(DVec3::new(5.0, 5.0, 17.0)), &m);
    assert_dist(&c, 7.0);
    let c = measure(&m, &body(moved(&cube(10.0), DVec3::new(0.0, 14.0, 0.0))));
    assert_dist(&c, 4.0);
}

/// Gerades Kurvenstück von `a` nach `b` (Parameter = Bogenlänge).
fn seg(a: DVec3, b: DVec3) -> (Curve, f64, f64) {
    (
        Curve::Line {
            origin: a,
            dir: (b - a).normalize(),
        },
        0.0,
        a.distance(b),
    )
}

/// Rechteckschleife `[x0, x1] x [y0, y1]` in z = 0.
fn rect_loop(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(Curve, f64, f64)> {
    let q = [
        DVec3::new(x0, y0, 0.0),
        DVec3::new(x1, y0, 0.0),
        DVec3::new(x1, y1, 0.0),
        DVec3::new(x0, y1, 0.0),
    ];
    (0..4).map(|i| seg(q[i], q[(i + 1) % 4])).collect()
}

#[test]
fn profile_is_a_planar_region() {
    // Rechteck 10 x 20: Punkt über dem Inneren → Lot auf die Ebene
    let profile = Element::Profile {
        loops: vec![rect_loop(0.0, 0.0, 10.0, 20.0)],
        frame: Frame::WORLD,
    };
    let c = measure(&Element::Point(DVec3::new(4.0, 13.0, 7.0)), &profile);
    assert_dist(&c, 7.0);
    assert!(c.b.distance(DVec3::new(4.0, 13.0, 0.0)) < EPS);
    // neben dem Profil → Abstand zum Rand
    let c = measure(&Element::Point(DVec3::new(13.0, 5.0, 4.0)), &profile);
    assert_dist(&c, 5.0);
    // Profil gegen die parallele Unterseite eines Würfels darüber → Spalt der Ebenen
    let b = Arc::new(moved(&cube(4.0), DVec3::new(2.0, 3.0, 6.0)));
    let bottom = find_face(&b, planar_at_z(6.0));
    let c = measure(&profile, &face_el(b, bottom));
    assert_dist(&c, 6.0);
}

#[test]
fn profile_hole_is_not_part_of_the_region() {
    let hole = vec![(
        Curve::Circle {
            frame: Frame::from_origin_normal(DVec3::new(10.0, 10.0, 0.0), DVec3::Z),
            radius: 3.0,
        },
        0.0,
        std::f64::consts::TAU,
    )];
    let profile = Element::Profile {
        loops: vec![rect_loop(0.0, 0.0, 20.0, 20.0), hole],
        frame: Frame::WORLD,
    };
    // über der Lochmitte, Höhe 4: zum Lochrand √(3² + 4²) = 5
    let c = measure(&Element::Point(DVec3::new(10.0, 10.0, 4.0)), &profile);
    assert_dist(&c, 5.0);
    assert!((c.b.truncate().distance(DVec2::new(10.0, 10.0)) - 3.0).abs() < EPS);
    // über dem Loch, aber 1 vom Mittelpunkt: Rand bei 3, waagrecht 2, Höhe 4 → √20
    let c = measure(&Element::Point(DVec3::new(11.0, 10.0, 4.0)), &profile);
    assert_dist(&c, 20f64.sqrt());
    // knapp außerhalb des Lochs (Radius 3,000001) liegt der Fuß im Gebiet: Lot = Höhe
    let c = measure(&Element::Point(DVec3::new(13.000001, 10.0, 4.0)), &profile);
    assert_dist(&c, 4.0);
    // knapp im Loch (1e-4 innerhalb des Rands), zwischen den Ecken des Grobpolygons: die
    // Innen-Prüfung muss den echten Kreis nehmen, nicht die Sehne → Abstand zum Rand
    for k in 0..16 {
        let t = 0.123 + k as f64 * std::f64::consts::TAU / 16.0;
        let r = 3.0 - 1e-4;
        let p = DVec3::new(10.0 + r * t.cos(), 10.0 + r * t.sin(), 4.0);
        let c = measure(&Element::Point(p), &profile);
        assert_dist(&c, (1e-8f64 + 16.0).sqrt());
    }
}

/// Körper ganz in einem anderen (Würfel 2 mittig in Würfel 10): Fusion ist dazu nicht belegt
/// (Beleg F2), es bleibt die eigene Festlegung Abstand Oberfläche–Oberfläche.
#[test]
fn body_inside_body_measures_the_surface_gap() {
    let outer = body(cube(10.0));
    let inner = body(moved(&cube(2.0), DVec3::splat(4.0)));
    let c = measure(&outer, &inner);
    assert!((c.distance - 4.0).abs() < 1e-9, "{c:?}");
    assert_consistent(&c);
}

#[test]
fn warm_fills_the_cache_without_measuring() {
    let a = Arc::new(make_sphere(5.0, &tol()).unwrap());
    let el = Element::Body { solid: a.clone() };
    planora_measure::warm(&el, &never).unwrap();
    assert_eq!(
        planora_measure::warm(&el, &|| true),
        Err(MeasureError::Cancelled)
    );
    planora_measure::warm(&Element::Point(DVec3::ZERO), &never).unwrap();
    let c = measure(&el, &Element::Point(DVec3::new(0.0, 0.0, 12.0)));
    assert_dist(&c, 7.0);
}

/// Entartete Hülle: eine Kugelfläche ganz ohne Rand und Parameterbereich gegen einen Punkt. Die
/// Sehne darf nicht 0 werden; die Messung muss zurückkehren, hier mit dem Lot auf die Kugel.
#[test]
fn degenerate_hull_returns() {
    let mut s = Solid::new();
    let face = s.add_face(Face {
        surface: Surface::Sphere {
            frame: Frame::WORLD,
            radius: 5.0,
        },
        same_sense: true,
        outer: planora_kernel::Loop {
            half_edges: Vec::new(),
        },
        inner: Vec::new(),
        patch: None,
        tag: None,
    });
    let el = face_el(Arc::new(s), face);
    let t = std::time::Instant::now();
    let r = closest(&Element::Point(DVec3::new(0.0, 0.0, 12.0)), &el, &never);
    assert!(t.elapsed().as_secs() < 30, "zu langsam: {:?}", t.elapsed());
    // ganze Kugel (ohne Rand nicht beschnitten): Lot vom Punkt
    assert_dist(&r.expect("Messung"), 7.0);
}

/// Kreisbogen um `c` (in z = 0) mit Radius `r`; `cw` = im Uhrzeigersinn (Rahmen gespiegelt, wie
/// die Profilbögen in Schleifenrichtung). Parameter `t0..t1` im Rahmen des Bogens.
fn arc(c: DVec3, r: f64, cw: bool, t0: f64, t1: f64) -> (Curve, f64, f64) {
    let frame = Frame {
        origin: c,
        x: DVec3::X,
        y: if cw { -DVec3::Y } else { DVec3::Y },
        z: if cw { -DVec3::Z } else { DVec3::Z },
    };
    (Curve::Circle { frame, radius: r }, t0, t1)
}

#[test]
fn profile_hole_of_two_arcs_seam_on_the_ray() {
    // Lochmitte im Ursprung: die Nähte liegen dann wirklich ~1e-16 neben y = 0 (bei y = 20 ginge
    // der Versatz in der Rundung unter)
    let c = DVec3::ZERO;
    for cw in [true, false] {
        // zwei Halbbögen, Nähte bei y = 0
        let hole = vec![arc(c, 2.0, cw, 0.0, PI), arc(c, 2.0, cw, PI, 2.0 * PI)];
        let profile = Element::Profile {
            loops: vec![rect_loop(-20.0, -20.0, 20.0, 20.0), hole],
            frame: Frame::WORLD,
        };
        // genau über der Lochmitte: Fuß im Loch → nächster Gebietspunkt auf dem Lochrand
        let m = measure(&Element::Point(c + DVec3::Z * 3.0), &profile);
        assert_dist(&m, 13f64.sqrt());
        // links der Lochmitte auf derselben Höhe y = 0: Strahl durch beide Nähte, im Gebiet
        let m = measure(&Element::Point(DVec3::new(-10.0, 0.0, 3.0)), &profile);
        assert_dist(&m, 3.0);
    }
}

#[test]
fn profile_line_meets_arc_and_rays_through_vertices() {
    // „D“: unten (0,0)→(10,0), Bogen um (10,5) r = 5 nach (10,10), oben zurück, links runter
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let d_loop = vec![
        seg(p(0.0, 0.0), p(10.0, 0.0)),
        arc(p(10.0, 5.0), 5.0, false, -PI / 2.0, PI / 2.0),
        seg(p(10.0, 10.0), p(0.0, 10.0)),
        seg(p(0.0, 10.0), p(0.0, 0.0)),
    ];
    let profile = Element::Profile {
        loops: vec![d_loop],
        frame: Frame::WORLD,
    };
    let at = |x: f64, y: f64| measure(&Element::Point(DVec3::new(x, y, 4.0)), &profile);
    // genau über der Ecke Strecke/Bogen
    assert_dist(&at(10.0, 0.0), 4.0);
    // im Inneren
    assert_dist(&at(5.0, 5.0), 4.0);
    assert_dist(&at(13.0, 5.0), 4.0);
    // außerhalb neben dem Bogen: waagrecht √29 − 5 bis zum Bogen
    let h: f64 = 29f64.sqrt() - 5.0;
    assert_dist(&at(12.0, 0.0), (h * h + 16.0).sqrt());
    // links außerhalb auf y = 0: Strahl läuft durch beide Ecken und längs der unteren Kante
    assert_dist(&at(-3.0, 0.0), 5.0);
    // links außerhalb auf y = 10 (obere Ecken und Kante auf dem Strahl)
    assert_dist(&at(-3.0, 10.0), 5.0);
}

/// Ebenes Gitter aus `n × n` Quadraten (je zwei Dreiecke) mit Kantenlänge 1 in z = 0.
fn grid_mesh(n: u32) -> planora_mesh::Mesh {
    let mut positions = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            positions.push(DVec3::new(x as f64, y as f64, 0.0));
        }
    }
    let at = |x: u32, y: u32| y * (n + 1) + x;
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            indices.extend([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
            indices.extend([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
        }
    }
    planora_mesh::Mesh {
        normals: vec![DVec3::Z; positions.len()],
        positions,
        uvs: Vec::new(),
        indices,
        face_ranges: Vec::new(),
        edge_lines: Vec::new(),
        seam_lines: Vec::new(),
        inexact_faces: Vec::new(),
    }
}

/// Ein großer Netz-Körper fragt den Abbruch schon beim Aufbau seiner Stücke und des Baums
/// regelmäßig (sonst liefe eine verworfene Messung an Millionen Dreiecken bis zum Ende weiter).
#[test]
fn large_mesh_body_polls_cancel_while_building() {
    let n = 512;
    let m = Element::MeshBody {
        mesh: Arc::new(grid_mesh(n)),
    };
    let calls = std::cell::Cell::new(0usize);
    let count = || {
        calls.set(calls.get() + 1);
        false
    };
    let c = closest(&m, &Element::Point(DVec3::new(100.5, 200.5, 5.0)), &count).unwrap();
    assert_dist(&c, 5.0);
    let triangles = (2 * n * n) as usize;
    assert!(
        calls.get() >= triangles / 2048,
        "nur {} Abfragen bei {triangles} Dreiecken",
        calls.get()
    );
    // Abbruch mitten im Aufbau: Ergebnis „abgebrochen“.
    let calls = std::cell::Cell::new(0usize);
    let late = || {
        calls.set(calls.get() + 1);
        calls.get() > 5
    };
    assert_eq!(
        closest(&m, &Element::Point(DVec3::new(1.0, 1.0, 1.0)), &late),
        Err(MeasureError::Cancelled)
    );
    assert_eq!(calls.get(), 6, "endet beim ersten Ja");
}

/// Ein Profilstück unter der Längentoleranz (1e-6) fällt beim Umwandeln der Schleife weg
/// (`loop_curves` in der App): Die Nachbarn treffen sich dann nicht mehr genau, die Lücke ist
/// größer als die Nahtschranke. Die Innen-Prüfung muss die Schleife trotzdem geschlossen sehen,
/// sonst gilt ein Punkt, dessen Prüfstrahl durch die Lücke geht, als außerhalb.
#[test]
fn profile_with_a_dropped_tiny_piece_stays_closed() {
    let gap = 5e-7;
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    // Rechte Seite in zwei Stücken; dazwischen fehlt das Stück (10, 5) – (10, 5 + gap).
    let lp = vec![
        seg(p(0.0, 0.0), p(10.0, 0.0)),
        seg(p(10.0, 0.0), p(10.0, 5.0)),
        seg(p(10.0, 5.0 + gap), p(10.0, 10.0)),
        seg(p(10.0, 10.0), p(0.0, 10.0)),
        seg(p(0.0, 10.0), p(0.0, 0.0)),
    ];
    let profile = Element::Profile {
        loops: vec![lp],
        frame: Frame::WORLD,
    };
    // Prüfstrahl in +x durch die Lücke: der Punkt liegt über dem Inneren.
    let c = measure(
        &Element::Point(DVec3::new(5.0, 5.0 + 0.5 * gap, 1.0)),
        &profile,
    );
    assert_dist(&c, 1.0);
}

/// Zylinder r = 2 (Achse schräg in der Ebene z = 12, um die eigene Achse gedreht, damit keine
/// Netzlinie unten liegt) liegt auf der Deckfläche eines Würfels 10: Linienberührung, das
/// Ergebnis ist genau 0 (nicht ein Rundungsrest von etwa 1e-15).
#[test]
fn grazing_cylinder_on_a_plane_is_exactly_zero() {
    let cyl = k()
        .transform(
            &make_cylinder(2.0, 10.0, &tol()).unwrap(),
            &(DMat4::from_translation(DVec3::new(1.1, 1.3, 12.0))
                * DMat4::from_rotation_z(0.7)
                * DMat4::from_rotation_y(PI / 2.0)
                * DMat4::from_rotation_z(0.3)),
        )
        .unwrap();
    let b = Arc::new(cube(10.0));
    let top = find_face(&b, planar_at_z(10.0));
    let c = measure(&body(cyl.clone()), &face_el(b.clone(), top));
    assert_eq!(c.distance, 0.0);
    let c = measure(&face_el(b.clone(), top), &body(cyl));
    assert_eq!(c.distance, 0.0);
    // Kugel, die mit krummen Zahlen auf der Deckfläche aufliegt (Punktberührung).
    for (r, x, y) in [(0.7, 3.3, 4.1), (1.0 / 3.0, 2.9, 7.3), (2.2, 5.1, 4.9)] {
        let ball = moved(&make_sphere(r, &tol()).unwrap(), DVec3::new(x, y, 10.0 + r));
        let c = measure(&body(ball), &face_el(b.clone(), top));
        assert_eq!(c.distance, 0.0, "r = {r}");
    }
}

/// Ein Spalt von 1e-7 mm ist keine Berührung: weder bei zwei Quadern noch beim Zylinder über der
/// Ebene.
#[test]
fn gap_of_1e_7_mm_is_not_zero() {
    let a = body(cube(10.0));
    let b = body(moved(&cube(10.0), DVec3::new(10.0 + 1e-7, 0.0, 0.0)));
    let c = measure(&a, &b);
    assert!((c.distance - 1e-7).abs() < 1e-12, "{c:?}");
    let cyl = k()
        .transform(
            &make_cylinder(2.0, 10.0, &tol()).unwrap(),
            &DMat4::from_rotation_y(PI / 2.0),
        )
        .unwrap();
    let cyl = moved(&cyl, DVec3::new(0.0, 5.0, 12.0 + 1e-7));
    let c = measure(&body(cube(10.0)), &body(cyl));
    assert!((c.distance - 1e-7).abs() < 1e-12, "{c:?}");
}

/// Nicht endliche Eingaben (Punkt im Unendlichen, NaN) ergeben keinen Abstand, sondern
/// `Unsupported`.
#[test]
fn non_finite_point_is_unsupported() {
    let s = Arc::new(cube(10.0));
    let face = s.faces.iter().next().map(|(id, _)| id).unwrap();
    let f = Element::Face { solid: s, face };
    for p in [DVec3::INFINITY, DVec3::new(f64::NAN, 0.0, 0.0)] {
        assert_eq!(
            closest(&Element::Point(p), &f, &never),
            Err(MeasureError::Unsupported),
            "{p}"
        );
        assert_eq!(
            closest(&f, &Element::Point(p), &never),
            Err(MeasureError::Unsupported),
            "{p}"
        );
    }
}
