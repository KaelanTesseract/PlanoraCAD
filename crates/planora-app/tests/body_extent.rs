//! TP 10 Nacharbeit Task 8 (N1): Position und Abmessungen aus der genauen Geometrie
//! (`AppState::body_extent`), getrennt von der Netzhülle `Body::bounds`.

use planora_app::state::AppState;
use planora_math::DVec3;

#[test]
fn cylinder_r15_dimensions_are_exactly_30() {
    let mut s = AppState::new();
    s.create_cylinder(15.0, 10.0).unwrap();
    let e = s.body_extent(0).unwrap();
    let size = e.max - e.min;
    assert!((size.x - 30.0).abs() < 1e-9, "x {}", size.x);
    assert!((size.y - 30.0).abs() < 1e-9, "y {}", size.y);
    assert!(e.exact);
    // Die Netzhülle (Zeichnen, Bildausschnitt) bleibt, wie sie ist: kleiner.
    let (lo, hi) = s.bodies[0].bounds;
    assert!(hi.x - lo.x < 30.0 - 1e-3, "mesh {}", hi.x - lo.x);
}

#[test]
fn setting_the_position_puts_the_exact_hull_there() {
    let mut s = AppState::new();
    s.create_cylinder(15.0, 10.0).unwrap();
    let e = s.body_extent(0).unwrap();
    s.move_body(0, DVec3::splat(5.0) - e.min).unwrap();
    let moved = s.body_extent(0).unwrap();
    assert!(
        (moved.min - DVec3::splat(5.0)).abs().max_element() < 1e-9,
        "min {:?}",
        moved.min
    );
    // Die Abmessungen bleiben die genauen.
    let size = moved.max - moved.min;
    assert!((size.x - 30.0).abs() < 1e-9, "size {size:?}");
    assert!(moved.exact);
}

#[test]
fn sphere_r20_is_40_cubed_in_the_app() {
    let mut s = AppState::new();
    s.create_sphere(20.0).unwrap();
    let e = s.body_extent(0).unwrap();
    assert!(
        ((e.max - e.min) - DVec3::splat(40.0)).abs().max_element() < 1e-9,
        "size {:?}",
        e.max - e.min
    );
    assert!(e.exact);
}

/// Schlussreview C: Das „≈ “ vor genäherten Abmessungen kommt aus der Übersetzung, in beiden
/// Sprachen.
#[test]
fn approx_dimensions_are_translated() {
    for lang in [planora_i18n::german(), planora_i18n::english()] {
        let text = planora_i18n::with_lang(&lang, || {
            planora_i18n::tr!("props-dimensions-approx", size = "30 × 30 × 10")
        });
        assert_eq!(text, "≈ 30 × 30 × 10", "{}", lang.id());
    }
}
