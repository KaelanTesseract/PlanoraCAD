//! Zeitmessung „Nach Begrenzung auswählen“ (TP 8 E3, Spec §11): `classify` für 200 Körper mit
//! zusammen etwa 1 Mio. Dreiecken braucht je Änderung (alle Körper gegen eine Form) unter
//! 100 ms.
//!
//! Nur von Hand oder im vollen Prüflauf im Release-Build:
//! `cargo nextest run -p planora-mesh --cargo-profile release --run-ignored only -E 'test(/^inside_timing::/)' --no-capture`.
//!
//! Zwei Szenen zu je 200 Kugelnetzen mit 5000 Dreiecken: ein Raster, durch das die Formen
//! schneiden (gemischt innen, geschnitten, außen), und der schlimmste Fall, 200 ineinander
//! liegende hohle Kugeln um eine kleine Form: Jeder Hüllquader überlappt, kein Dreieck berührt
//! die Form, also wird jedes der 1 Mio. Dreiecke geprüft. Drei Läufe Anlauf, dann [`RUNS`]
//! Läufe; geprüft wird der Median (wie die übrigen Messtests).

use planora_math::DVec3;
use planora_mesh::{BoundShape, Inside, Mesh, classify};
use std::hint::black_box;
use std::time::{Duration, Instant};

const RUNS: usize = 7;
const LIMIT: Duration = Duration::from_millis(100);
/// Teilungen je Kugel: `2·n²` = 5000 Dreiecke.
const N: usize = 50;

/// Kugelnetz (Breiten- und Längenkreise) mit Mittelpunkt `c`, Radius `r`, `2·n²` Dreiecke.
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

fn tris(meshes: &[Mesh]) -> usize {
    meshes.iter().map(|m| m.indices.len() / 3).sum()
}

/// Eine Änderung: alle Körper gegen die Form; liefert die Zahl je Lage (innen, geschnitten,
/// außen).
fn change(meshes: &[Mesh], center: DVec3, shape: &BoundShape) -> [usize; 3] {
    let mut n = [0; 3];
    for m in meshes {
        match classify(m, center, shape) {
            Inside::Fully => n[0] += 1,
            Inside::Partly => n[1] += 1,
            Inside::Outside => n[2] += 1,
        }
    }
    n
}

/// Median je Änderung über [`RUNS`] Läufe nach drei Läufen Anlauf.
fn measure(what: &str, meshes: &[Mesh], center: DVec3, shape: &BoundShape) -> Duration {
    for _ in 0..3 {
        black_box(change(meshes, center, shape));
    }
    let mut counts = [0; 3];
    let mut runs: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            counts = black_box(change(black_box(meshes), center, shape));
            t.elapsed()
        })
        .collect();
    let ms: Vec<f64> = runs.iter().map(|d| d.as_secs_f64() * 1e3).collect();
    runs.sort();
    let m = runs[RUNS / 2];
    println!(
        "{what}: Median {:.3} ms je Änderung (Läufe {ms:.3?}); innen/geschnitten/außen {counts:?}",
        m.as_secs_f64() * 1e3
    );
    m
}

fn check(what: &str, measured: Duration) {
    assert!(
        measured < LIMIT,
        "{what}: gemessen {:.3} ms je Änderung, Grenze {:.3} ms",
        measured.as_secs_f64() * 1e3,
        LIMIT.as_secs_f64() * 1e3
    );
}

#[test]
#[ignore = "Messtest, nur im Release-Build"]
fn boundary_200_bodies_1m_tris_under_100ms() {
    // Raster 20 × 10 Kugeln mit Radius 10 im Abstand 30.
    let grid: Vec<Mesh> = (0..200)
        .map(|i| {
            let c = DVec3::new((i % 20) as f64 * 30.0, (i / 20) as f64 * 30.0, 0.0);
            sphere(c, 10.0, N)
        })
        .collect();
    assert_eq!(tris(&grid), 1_000_000);
    let mid = DVec3::new(285.0, 135.0, 0.0);
    let shapes = [
        (
            "Raster, Quader",
            BoundShape::Box {
                half: DVec3::new(200.0, 80.0, 5.0),
            },
        ),
        (
            "Raster, Zylinder",
            BoundShape::Cylinder {
                radius: 70.0,
                half_len: 210.0,
            },
        ),
        ("Raster, Kugel", BoundShape::Sphere { radius: 140.0 }),
    ];
    let mut worst = Duration::ZERO;
    for (what, shape) in shapes {
        let m = measure(what, &grid, mid, &shape);
        check(what, m);
        worst = worst.max(m);
    }

    // Schlimmster Fall: 200 hohle Kugeln um den Ursprung, kleine Kugel als Form in der Mitte.
    let nested: Vec<Mesh> = (0..200)
        .map(|i| sphere(DVec3::ZERO, 10.0 + i as f64, N))
        .collect();
    assert_eq!(tris(&nested), 1_000_000);
    for (what, shape) in [
        (
            "ineinander, kleiner Quader",
            BoundShape::Box {
                half: DVec3::splat(2.0),
            },
        ),
        (
            "ineinander, kleine Kugel",
            BoundShape::Sphere { radius: 2.0 },
        ),
    ] {
        assert_eq!(change(&nested, DVec3::ZERO, &shape), [0, 0, 200]);
        let m = measure(what, &nested, DVec3::ZERO, &shape);
        check(what, m);
        worst = worst.max(m);
    }
    println!(
        "größter Median {:.3} ms, Grenze {:.3} ms",
        worst.as_secs_f64() * 1e3,
        LIMIT.as_secs_f64() * 1e3
    );
}
