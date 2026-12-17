use planora_math::DVec3;
use planora_math::nurbs::NurbsCurve;

fn punkte() -> Vec<DVec3> {
    (0..12)
        .map(|i| {
            let t = i as f64 * 0.5;
            DVec3::new(t, (t * 0.7).sin(), 0.3 * t)
        })
        .collect()
}

#[test]
fn flag_defaults_to_false_and_survives_transform() {
    let c = NurbsCurve::fit(&punkte(), 1e-6).unwrap();
    assert!(!c.is_exact_quadric());
    let e = c.clone().with_exact_quadric();
    assert!(e.is_exact_quadric());
    let t = e.transformed(|p| p + DVec3::X).unwrap();
    assert!(t.is_exact_quadric());
}

#[test]
fn flag_does_not_count_for_equality() {
    let c = NurbsCurve::fit(&punkte(), 1e-6).unwrap();
    assert_eq!(c, c.clone().with_exact_quadric());
}

#[test]
fn shape_preserving_operations_keep_the_flag() {
    let e = NurbsCurve::fit(&punkte(), 1e-6)
        .unwrap()
        .with_exact_quadric();
    let (a, b) = e.domain();
    let mid = 0.5 * (a + b);
    assert!(e.reversed().unwrap().is_exact_quadric());
    assert!(e.insert_knot(mid, 1).unwrap().is_exact_quadric());
    assert!(e.sub_curve(a, mid).unwrap().is_exact_quadric());
    assert!(e.elevated(e.degree() + 1).unwrap().is_exact_quadric());
}

#[test]
fn refit_starts_without_the_flag() {
    let e = NurbsCurve::fit(&punkte(), 1e-6)
        .unwrap()
        .with_exact_quadric();
    let pts: Vec<DVec3> = (0..20)
        .map(|i| {
            let (a, b) = e.domain();
            e.point(a + (b - a) * i as f64 / 19.0)
        })
        .collect();
    assert!(!NurbsCurve::fit(&pts, 1e-6).unwrap().is_exact_quadric());
}
