//! Die eine Gauß-Legendre-Regel: Genauigkeit, Fehlerfall und die festen Tabellen für 4 und 5 Punkte.

use planora_math::quadrature::{MAX_POINTS, QuadratureError, gauss_legendre};

#[test]
fn gauss_legendre_is_exact_for_even_powers_up_to_2n_minus_2() {
    for n in 1..=MAX_POINTS {
        let k = (2 * n - 2) as i32;
        let got = gauss_legendre(n)
            .unwrap()
            .integrate(-1.0, 1.0, |x| x.powi(k));
        let want = 2.0 / (k as f64 + 1.0);
        assert!((got - want).abs() <= 1e-12 * want, "n={n}: {got} vs {want}");
    }
}

#[test]
fn invalid_point_counts_are_reported() {
    assert_eq!(
        gauss_legendre(0).unwrap_err(),
        QuadratureError::InvalidPoints(0)
    );
    assert_eq!(
        gauss_legendre(65).unwrap_err(),
        QuadratureError::InvalidPoints(65)
    );
}

#[test]
fn nodes_ascend_and_weights_sum_to_two() {
    for n in 1..=MAX_POINTS {
        let r = gauss_legendre(n).unwrap();
        assert_eq!(r.points(), n);
        assert!(r.nodes().windows(2).all(|w| w[0] < w[1]), "n={n}");
        let sum: f64 = r.weights().iter().sum();
        assert!((sum - 2.0).abs() < 1e-13, "n={n}: {sum}");
    }
}

#[test]
fn four_and_five_point_rules_are_bitwise_the_old_tables() {
    let four: [(f64, f64); 4] = [
        (-0.861_136_311_594_052_6, 0.347_854_845_137_453_86),
        (-0.339_981_043_584_856_26, 0.652_145_154_862_546_1),
        (0.339_981_043_584_856_26, 0.652_145_154_862_546_1),
        (0.861_136_311_594_052_6, 0.347_854_845_137_453_86),
    ];
    let five: [(f64, f64); 5] = [
        (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
        (-0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
        (0.0, 0.568_888_888_888_888_9),
        (0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
        (0.906_179_845_938_664, 0.236_926_885_056_189_08),
    ];
    for (n, table) in [(4, &four[..]), (5, &five[..])] {
        let r = gauss_legendre(n).unwrap();
        assert_eq!(r.nodes().len(), table.len());
        for (i, (x, w)) in table.iter().enumerate() {
            assert_eq!(r.nodes()[i].to_bits(), x.to_bits(), "n={n} node {i}");
            assert_eq!(r.weights()[i].to_bits(), w.to_bits(), "n={n} weight {i}");
        }
    }
}
