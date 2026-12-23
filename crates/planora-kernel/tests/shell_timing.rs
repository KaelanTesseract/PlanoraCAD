//! Messtest der Schale (nur Release, `--run-ignored only`): Gehäuse mit rund 60 Flächen.

mod shell_common;

use planora_kernel::*;
use planora_math::DVec2;
use shell_common::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn housing_with_sixty_faces() {
    // Gerundeter Quader (10 Flächen), 8 Taschen (je 5) und 10 Bohrungen im Boden: 60 Flächen.
    let mut s = extrude_at(rect(0.0, 0.0, 120.0, 80.0), 0.0, 40.0);
    for i in 0..8 {
        let (x, y) = (
            12.0 + 25.0 * f64::from(i % 4),
            12.0 + 36.0 * f64::from(i / 4),
        );
        s = minus(&s, &extrude_at(rect(x, y, x + 12.0, y + 14.0), 32.0, 20.0));
    }
    for i in 0..14 {
        let c = DVec2::new(8.0 + 8.0 * f64::from(i), 40.0);
        s = minus(&s, &extrude_at(ProfileLoop::circle(c, 1.5), -5.0, 60.0));
    }
    let faces = s.faces.len();
    let open = face_at(&s, v3(4.0, 4.0, 0.0), -planora_math::DVec3::Z);
    let start = Instant::now();
    let r = shell(&s, &inside(&[open], 1.5)).unwrap();
    let took = start.elapsed();
    println!("{faces} Flächen → {}: {took:?}", r[0].faces.len());
    assert!((55..=65).contains(&faces), "{faces}");
    assert!(took < Duration::from_millis(500), "{took:?}");
}
