//! „Nach Begrenzung auswählen“ (TP 8 E3, Spec §7): Lage eines Dreiecksnetzes gegen eine Form
//! (Quader, Zylinder mit Achse X, Kugel) um einen Mittelpunkt. Alle Ecken innen heißt ganz
//! innen; schneidet eine Kante oder Fläche den Rand, ist das Netz geschnitten; sonst außen.

use planora_math::DVec3;
use planora_mesh::{BoundShape, Inside, Mesh, classify, classify_counted};
use std::time::{Duration, Instant};

/// Würfel mit Kante `a` und Mittelpunkt `c`, 12 Dreiecke.
fn cube(c: DVec3, a: f64) -> Mesh {
    let h = a / 2.0;
    let positions: Vec<DVec3> = (0..8)
        .map(|k| {
            c + DVec3::new(
                if k & 1 == 0 { -h } else { h },
                if k & 2 == 0 { -h } else { h },
                if k & 4 == 0 { -h } else { h },
            )
        })
        .collect();
    let indices = vec![
        0, 2, 3, 0, 3, 1, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4, 6, 0, 6, 2,
        1, 3, 7, 1, 7, 5,
    ];
    Mesh {
        positions,
        indices,
        ..Mesh::default()
    }
}

/// Kugelnetz (Breiten- und Längenkreise) mit Mittelpunkt `c`, Radius `r`; `n` Teilungen je
/// Richtung, also etwa `2·n²` Dreiecke.
fn sphere(c: DVec3, r: f64, n: usize) -> Mesh {
    let mut positions = Vec::with_capacity((n + 1) * (n + 1));
    for i in 0..=n {
        let theta = std::f64::consts::PI * i as f64 / n as f64;
        for j in 0..=n {
            let phi = std::f64::consts::TAU * j as f64 / n as f64;
            positions.push(
                c + DVec3::new(
                    r * theta.sin() * phi.cos(),
                    r * theta.sin() * phi.sin(),
                    r * theta.cos(),
                ),
            );
        }
    }
    let mut indices = Vec::with_capacity(6 * n * n);
    let at = |i: usize, j: usize| (i * (n + 1) + j) as u32;
    for i in 0..n {
        for j in 0..n {
            indices.extend([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            indices.extend([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    Mesh {
        positions,
        indices,
        ..Mesh::default()
    }
}

fn x(v: f64) -> DVec3 {
    DVec3::new(v, 0.0, 0.0)
}

#[test]
fn box_inside_partly_outside() {
    // Würfel an x = 0, 5 und 20 gegen den Quader mit halber Kante 6 um den Ursprung. Kante 4:
    // Der Würfel an 5 reicht bis 7 über den Rand (mit Kante 1 läge er ganz innen).
    let shape = BoundShape::Box {
        half: DVec3::splat(6.0),
    };
    assert_eq!(
        classify(&cube(x(0.0), 4.0), DVec3::ZERO, &shape),
        Inside::Fully
    );
    assert_eq!(
        classify(&cube(x(5.0), 4.0), DVec3::ZERO, &shape),
        Inside::Partly
    );
    assert_eq!(
        classify(&cube(x(20.0), 4.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
    // Die Form sitzt am Mittelpunkt: um 20 verschoben ist es umgekehrt.
    assert_eq!(
        classify(&cube(x(20.0), 4.0), x(20.0), &shape),
        Inside::Fully
    );
    assert_eq!(
        classify(&cube(x(0.0), 4.0), x(20.0), &shape),
        Inside::Outside
    );
    // Der Rand zählt als innen (Ecken genau auf dem Rand).
    assert_eq!(
        classify(&cube(x(5.0), 2.0), DVec3::ZERO, &shape),
        Inside::Fully
    );
}

#[test]
fn box_cut_by_face_without_corner_inside() {
    // Eine große Platte durch die Mitte: keine ihrer Ecken liegt im Quader, aber ihre Flächen
    // schneiden ihn.
    let shape = BoundShape::Box {
        half: DVec3::splat(1.0),
    };
    let plate = Mesh {
        positions: vec![
            DVec3::new(-10.0, -10.0, 0.0),
            DVec3::new(10.0, -10.0, 0.0),
            DVec3::new(10.0, 10.0, 0.0),
            DVec3::new(-10.0, 10.0, 0.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Mesh::default()
    };
    assert_eq!(classify(&plate, DVec3::ZERO, &shape), Inside::Partly);
    // Ein Würfel, der den Quader ganz umschließt, schneidet ihn nicht: außen.
    assert_eq!(
        classify(&cube(DVec3::ZERO, 10.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
}

#[test]
fn cylinder_axis_x() {
    // Zylinder: Achse X, Radius 3, Länge 20 (halbe Länge 10).
    let shape = BoundShape::Cylinder {
        radius: 3.0,
        half_len: 10.0,
    };
    // Entlang X weit draußen bei x = 8 (Kante 2: bis 9) noch innen, quer bei y = 8 außen.
    assert_eq!(
        classify(&cube(x(8.0), 2.0), DVec3::ZERO, &shape),
        Inside::Fully
    );
    assert_eq!(
        classify(&cube(DVec3::new(0.0, 8.0, 0.0), 2.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
    assert_eq!(
        classify(&cube(DVec3::new(0.0, 0.0, 8.0), 2.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
    // Über die Stirnfläche hinaus (x 9 bis 11): geschnitten.
    assert_eq!(
        classify(&cube(x(10.0), 2.0), DVec3::ZERO, &shape),
        Inside::Partly
    );
    // Würfel mit Kante 4 um die Achse: Ecken bei √8 ≈ 2,83 < 3 innen; Kante 5: Ecken bei
    // √12,5 ≈ 3,54 außen, Flächenmitten bei 2,5 innen: geschnitten.
    assert_eq!(
        classify(&cube(DVec3::ZERO, 4.0), DVec3::ZERO, &shape),
        Inside::Fully
    );
    assert_eq!(
        classify(&cube(DVec3::ZERO, 5.0), DVec3::ZERO, &shape),
        Inside::Partly
    );
    // Diagonal neben der Achse (y, z je 2,5 bis 4,5): Der nächste Punkt liegt bei √12,5 ≈ 3,54,
    // also außen, obwohl der Hüllquader des Zylinders den Würfel berührt. Direkt über der Achse
    // (y ±1, z 2,5 bis 4,5) liegt die Ecke (1, 2,5) bei 2,69 innen: geschnitten.
    assert_eq!(
        classify(&cube(DVec3::new(0.0, 3.5, 3.5), 2.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
    assert_eq!(
        classify(&cube(DVec3::new(0.0, 0.0, 3.5), 2.0), DVec3::ZERO, &shape),
        Inside::Partly
    );
    // Eine Platte quer zur Achse ohne Ecke im Zylinder schneidet ihn.
    let plate = Mesh {
        positions: vec![
            DVec3::new(0.0, -10.0, -10.0),
            DVec3::new(0.0, 10.0, -10.0),
            DVec3::new(0.0, 10.0, 10.0),
            DVec3::new(0.0, -10.0, 10.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Mesh::default()
    };
    assert_eq!(classify(&plate, DVec3::ZERO, &shape), Inside::Partly);
}

#[test]
fn sphere_partial_and_inside() {
    let shape = BoundShape::Sphere { radius: 5.0 };
    // Würfel Kante 4 um die Mitte: Ecken bei √12 ≈ 3,46 innen.
    assert_eq!(
        classify(&cube(DVec3::ZERO, 4.0), DVec3::ZERO, &shape),
        Inside::Fully
    );
    // Kante 6: Ecken bei √27 ≈ 5,2 außen, Flächenmitten bei 3 innen.
    assert_eq!(
        classify(&cube(DVec3::ZERO, 6.0), DVec3::ZERO, &shape),
        Inside::Partly
    );
    // Ein Würfel in der Ecke des Hüllquaders der Kugel liegt außen.
    assert_eq!(
        classify(&cube(DVec3::splat(4.5), 1.0), DVec3::ZERO, &shape),
        Inside::Outside
    );
    // Eine Fläche, die die Kugel nur innen berührt (keine Ecke innen): geschnitten.
    let tri = Mesh {
        positions: vec![
            DVec3::new(-20.0, -20.0, 4.0),
            DVec3::new(20.0, -20.0, 4.0),
            DVec3::new(0.0, 20.0, 4.0),
        ],
        indices: vec![0, 1, 2],
        ..Mesh::default()
    };
    assert_eq!(classify(&tri, DVec3::ZERO, &shape), Inside::Partly);
    let tri_far = Mesh {
        positions: tri.positions.iter().map(|p| *p + DVec3::Z * 2.0).collect(),
        ..tri
    };
    assert_eq!(classify(&tri_far, DVec3::ZERO, &shape), Inside::Outside);
}

#[test]
fn empty_mesh_is_outside() {
    let shape = BoundShape::Sphere { radius: 5.0 };
    assert_eq!(
        classify(&Mesh::default(), DVec3::ZERO, &shape),
        Inside::Outside
    );
}

#[test]
fn large_mesh_bounding_box_prefilter() {
    // Feine Kugel (rund 500 000 Dreiecke).
    let big = sphere(DVec3::ZERO, 10.0, 500);
    let tris = big.indices.len() / 3;
    assert!(tris > 400_000, "{tris}");
    // Weit weg und ganz umschlossen: der Hüllquader entscheidet, kein Dreieck wird geprüft.
    let far = BoundShape::Box {
        half: DVec3::splat(1.0),
    };
    assert_eq!(classify_counted(&big, x(100.0), &far), (Inside::Outside, 0));
    let around = BoundShape::Box {
        half: DVec3::splat(20.0),
    };
    assert_eq!(
        classify_counted(&big, DVec3::ZERO, &around),
        (Inside::Fully, 0)
    );
    // Geschnitten endet beim ersten gemischten Dreieck.
    let half = BoundShape::Box {
        half: DVec3::splat(10.0),
    };
    let (inside, tested) = classify_counted(&big, x(10.0), &half);
    assert_eq!(inside, Inside::Partly);
    assert!(tested < tris, "{tested} von {tris}");
    // Schlimmster Fall: kleine Form in der hohlen Kugel, Hüllquader überlappt, jedes Dreieck
    // wird geprüft – auch dann in vernünftiger Zeit (großzügige Grenze für Debug und Last).
    let small = BoundShape::Sphere { radius: 1.0 };
    let start = Instant::now();
    let (inside, tested) = classify_counted(&big, DVec3::ZERO, &small);
    let took = start.elapsed();
    assert_eq!(inside, Inside::Outside);
    assert_eq!(tested, tris);
    assert!(took < Duration::from_secs(10), "{took:?}");
}

fn tri(a: DVec3, b: DVec3, c: DVec3) -> Mesh {
    Mesh {
        positions: vec![a, b, c],
        indices: vec![0, 1, 2],
        ..Mesh::default()
    }
}

#[test]
fn cylinder_triangle_in_plane_through_axis() {
    // Das Dreieck liegt in einer Ebene durch die Achse X: Quer zur Achse ist es eine Strecke auf
    // einer Geraden durch die Achse. Alle Ecken bei √8 > 2,5 und die Strecke kommt der Achse
    // nicht näher: außen (früher fälschlich geschnitten).
    let shape = BoundShape::Cylinder {
        radius: 2.5,
        half_len: 10.0,
    };
    let far = tri(
        DVec3::new(0.0, 2.0, 2.0),
        DVec3::new(1.0, 3.0, 3.0),
        DVec3::new(-1.0, 3.0, 3.0),
    );
    assert_eq!(classify(&far, DVec3::ZERO, &shape), Inside::Outside);
    // Dieselbe Ebene, die Strecke reicht aber durch den Kreis (keine Ecke innen): geschnitten.
    let through = tri(
        DVec3::new(0.0, -3.0, -3.0),
        DVec3::new(1.0, 3.0, 3.0),
        DVec3::new(-1.0, 3.0, 3.0),
    );
    assert_eq!(classify(&through, DVec3::ZERO, &shape), Inside::Partly);
}

#[test]
fn degenerate_triangles_do_not_panic() {
    // Nullfläche: drei Ecken auf einer Geraden quer durch die Form, keine Ecke innen. Die
    // Strecke schneidet jede Form: geschnitten. Neben der Form: außen.
    let line = |off: f64| {
        tri(
            DVec3::new(-20.0, off, 0.5),
            DVec3::new(20.0, off, 0.5),
            DVec3::new(0.0, off, 0.5),
        )
    };
    let point = tri(DVec3::splat(30.0), DVec3::splat(30.0), DVec3::splat(30.0));
    for shape in [
        BoundShape::Box {
            half: DVec3::splat(3.0),
        },
        BoundShape::Cylinder {
            radius: 3.0,
            half_len: 3.0,
        },
        BoundShape::Sphere { radius: 3.0 },
    ] {
        assert_eq!(
            classify(&line(0.0), DVec3::ZERO, &shape),
            Inside::Partly,
            "{shape:?}"
        );
        assert_eq!(
            classify(&line(10.0), DVec3::ZERO, &shape),
            Inside::Outside,
            "{shape:?}"
        );
        assert_eq!(
            classify(&point, DVec3::ZERO, &shape),
            Inside::Outside,
            "{shape:?}"
        );
        // Ein Punkt-Dreieck in der Form: innen.
        assert_eq!(
            classify(&point, DVec3::splat(30.0), &shape),
            Inside::Fully,
            "{shape:?}"
        );
    }
    // Kugel: die nächste Stelle liegt mitten auf der Strecke, nicht an einer Ecke (Mitte an
    // zweiter Stelle, alle Reihenfolgen).
    let s = BoundShape::Sphere { radius: 3.0 };
    let (a, b, c) = (
        DVec3::new(-20.0, 0.0, 2.0),
        DVec3::new(20.0, 0.0, 2.0),
        DVec3::new(0.0, 0.0, 2.0),
    );
    for t in [
        [a, b, c],
        [a, c, b],
        [c, a, b],
        [b, a, c],
        [b, c, a],
        [c, b, a],
    ] {
        assert_eq!(
            classify(&tri(t[0], t[1], t[2]), DVec3::ZERO, &s),
            Inside::Partly
        );
    }
}
