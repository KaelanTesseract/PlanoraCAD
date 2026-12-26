//! Lagen der Exemplare (TP 12), Werte aus der Messung in Fusion.

use planora_feature::pattern::layout::*;

fn near(got: &[(i32, f64)], want: &[(i32, f64)]) {
    assert_eq!(got.len(), want.len(), "{got:?} statt {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            g.0 == w.0 && (g.1 - w.1).abs() < 1e-9,
            "{got:?} statt {want:?}"
        );
    }
}

#[test]
fn line_one_way() {
    use {Spread::*, Way::One};
    near(
        &line_steps(3, 20.0, Spacing, One),
        &[(0, 0.0), (1, 20.0), (2, 40.0)],
    );
    near(
        &line_steps(3, 40.0, Extent, One),
        &[(0, 0.0), (1, 20.0), (2, 40.0)],
    );
    near(
        &line_steps(3, -20.0, Spacing, One),
        &[(0, 0.0), (1, -20.0), (2, -40.0)],
    );
    near(&line_steps(2, 0.0, Spacing, One), &[(0, 0.0), (1, 0.0)]);
}

#[test]
fn line_symmetric_puts_the_odd_one_ahead() {
    use {Spread::*, Way::Symmetric};
    near(
        &line_steps(3, 20.0, Spacing, Symmetric),
        &[(-1, -20.0), (0, 0.0), (1, 20.0)],
    );
    near(
        &line_steps(4, 20.0, Spacing, Symmetric),
        &[(-1, -20.0), (0, 0.0), (1, 20.0), (2, 40.0)],
    );
    near(
        &line_steps(3, 60.0, Extent, Symmetric),
        &[(-1, -60.0), (0, 0.0), (1, 60.0)],
    );
    near(
        &line_steps(4, 60.0, Extent, Symmetric),
        &[(-1, -30.0), (0, 0.0), (1, 30.0), (2, 60.0)],
    );
    near(
        &line_steps(2, 60.0, Extent, Symmetric),
        &[(0, 0.0), (1, 60.0)],
    );
}

#[test]
fn a_single_instance_is_the_original() {
    for spread in [Spread::Spacing, Spread::Extent] {
        for way in [Way::One, Way::Symmetric] {
            near(&line_steps(1, 20.0, spread, way), &[(0, 0.0)]);
            near(&line_steps(0, 20.0, spread, way), &[(0, 0.0)]);
        }
    }
    near(&circle_steps(1, 360.0, Way::One).unwrap(), &[(0, 0.0)]);
}

#[test]
fn circle() {
    let full = circle_steps(4, 360.0, Way::One).unwrap();
    near(&full, &[(0, 0.0), (1, 90.0), (2, 180.0), (3, 270.0)]);
    let part = circle_steps(4, 180.0, Way::One).unwrap();
    near(&part, &[(0, 0.0), (1, 60.0), (2, 120.0), (3, 180.0)]);
    let back = circle_steps(3, -90.0, Way::One).unwrap();
    near(&back, &[(0, 0.0), (1, -45.0), (2, -90.0)]);
}

#[test]
fn circle_symmetric_puts_the_odd_one_behind() {
    let odd = circle_steps(3, 90.0, Way::Symmetric).unwrap();
    near(&odd, &[(-1, -45.0), (0, 0.0), (1, 45.0)]);
    let even = circle_steps(4, 90.0, Way::Symmetric).unwrap();
    near(&even, &[(-2, -60.0), (-1, -30.0), (0, 0.0), (1, 30.0)]);
    let full = circle_steps(4, 360.0, Way::Symmetric).unwrap();
    near(&full, &[(-2, -180.0), (-1, -90.0), (0, 0.0), (1, 90.0)]);
}

#[test]
fn circle_angle_range() {
    for bad in [0.0, 400.0, -361.0, f64::NAN] {
        assert!(circle_steps(3, bad, Way::One).is_err(), "{bad}");
    }
    assert!(circle_steps(3, -360.0, Way::One).is_ok());
}
