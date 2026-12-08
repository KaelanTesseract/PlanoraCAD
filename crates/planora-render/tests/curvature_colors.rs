//! Krümmung Task 6: Farben der Krümmungskarte und des Minimalradius auf der GPU. Eine
//! Compute-Probe (`probe_curvature_colors.wgsl` hinter `CURVATURE_WGSL`) rechnet dieselbe
//! Farbe wie der Analyse-Shader aus vorgegebenen Krümmungen; verglichen wird mit der Palette
//! aus `analysis.rs`.
//!
//! Schranken: WGSL sagt für `atan` nur 4096 ULP zu, darum Farben auf 5e-3 und Eingaben
//! mindestens 0,01 von Stufengrenzen entfernt (Bänder: Lage der Wechsel auf ±2e-3).
//!
//! Läuft nur mit Grafikkarte; ohne Adapter scheitert der Test, außer `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{gpu, run_compute, storage_entry};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use planora_render::analysis::{
    ANALYSIS_PARAMS_WGSL, AnalysisParams, CURVATURE_GREY, CURVATURE_PALETTE, CURVATURE_WGSL,
    CurvatureLook, CurvatureMode, SURFACE_STUB_WGSL, gauss_factor,
};
use std::f64::consts::PI;

const PROBE_CURVATURE_COLORS_WGSL: &str = include_str!("probe_curvature_colors.wgsl");

/// Farbschranke gegen die Palette (Global Constraints).
const COLOR_TOL: f32 = 5e-3;

const GREEN: usize = 3;
const YELLOW: usize = 4;
const RED: usize = 6;

/// Anfrage an die Farbprobe (Layout wie `struct ColorQuery` in `probe_curvature_colors.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ColorQuery {
    k1: f32,
    k2: f32,
    gauss: f32,
    valid: u32,
}

/// Gültige Krümmung mit `gauss = k1 · k2`.
fn principal(k1: f32, k2: f32) -> ColorQuery {
    ColorQuery {
        k1,
        k2,
        gauss: k1 * k2,
        valid: 1,
    }
}

/// Gültige Gauß-Krümmung `k` (Hauptkrümmungen spielen für die Gauß-Farbe keine Rolle).
fn gauss(k: f32) -> ColorQuery {
    ColorQuery {
        k1: 0.0,
        k2: 0.0,
        gauss: k,
        valid: 1,
    }
}

fn params(mode: CurvatureMode) -> AnalysisParams {
    AnalysisParams::curvature(&CurvatureLook {
        mode,
        opacity: 1.0,
        high_quality: false,
    })
}

fn smooth(factor: f32) -> AnalysisParams {
    params(CurvatureMode::Gauss {
        bands: false,
        factor,
    })
}

fn bands(factor: f32) -> AnalysisParams {
    params(CurvatureMode::Gauss {
        bands: true,
        factor,
    })
}

/// Farben der Probe: je Anfrage `[r, g, b, gauss_c]`; `None` ohne Grafikkarte.
fn colors(cases: &[(AnalysisParams, ColorQuery)]) -> Option<Vec<[f32; 4]>> {
    let (_adapter, device, queue) = gpu()?;
    let source = format!(
        "{ANALYSIS_PARAMS_WGSL}\n{SURFACE_STUB_WGSL}\n{CURVATURE_WGSL}\n{PROBE_CURVATURE_COLORS_WGSL}"
    );
    let params: Vec<AnalysisParams> = cases.iter().map(|c| c.0).collect();
    let queries: Vec<ColorQuery> = cases.iter().map(|c| c.1).collect();
    let group0 = [
        storage_entry(0, true),
        storage_entry(1, true),
        storage_entry(2, false),
    ];
    let layout: [&[wgpu::BindGroupLayoutEntry]; 1] = [&group0];
    let inputs: [&[u8]; 3] = [
        bytemuck::cast_slice(&params),
        bytemuck::cast_slice(&queries),
        &[],
    ];
    Some(run_compute(
        &device,
        &queue,
        &source,
        "cs_colors",
        &layout,
        &[&inputs],
        cases.len(),
    ))
}

fn rgb(c: [f32; 4]) -> [f32; 3] {
    [c[0], c[1], c[2]]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}

fn mid(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ]
}

fn assert_color(got: [f32; 4], expected: [f32; 3], tol: f32, what: &str) {
    let d = distance(rgb(got), expected);
    assert!(
        d <= tol,
        "{what}: got {got:?}, expected {expected:?} (distance {d})"
    );
}

/// Gauß-Krümmung mit Faktor 1, deren `c = (2/π) · atan(K)` den Wert `c` hat.
fn k_for(c: f64) -> f32 {
    (c * PI / 2.0).tan() as f32
}

/// Glatt: an den Stützstellen `c = −1 + i/3` genau die Palette, mittendrin das Mittel der
/// beiden Nachbarn; `gauss_c` liefert `c` zurück.
#[test]
fn gauss_smooth_hits_palette_stops() {
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    for (i, &color) in CURVATURE_PALETTE.iter().enumerate() {
        let c = (-1.0 + i as f64 / 3.0).clamp(-0.999, 0.999);
        cases.push((smooth(1.0), gauss(k_for(c))));
        expected.push((c, color, format!("stop {i}")));
    }
    for i in 0..6 {
        let c = -1.0 + (i as f64 + 0.5) / 3.0;
        cases.push((smooth(1.0), gauss(k_for(c))));
        expected.push((
            c,
            mid(CURVATURE_PALETTE[i], CURVATURE_PALETTE[i + 1]),
            format!("between {i} and {}", i + 1),
        ));
    }
    let Some(out) = colors(&cases) else {
        return;
    };
    for (got, (c, color, what)) in out.iter().zip(&expected) {
        assert_color(*got, *color, COLOR_TOL, what);
        assert!(
            (got[3] as f64 - c).abs() <= 1e-3,
            "{what}: gauss_c {} != {c}",
            got[3]
        );
    }
}

/// `K = 0` ist bei jedem Faktor genau grün.
#[test]
fn gauss_zero_is_green_for_any_factor() {
    let cases: Vec<_> = [1e-6, 1.0, 1e6]
        .iter()
        .flat_map(|&f| [(smooth(f), gauss(0.0)), (bands(f), gauss(0.0))])
        .collect();
    let Some(out) = colors(&cases) else {
        return;
    };
    for (got, (p, _)) in out.iter().zip(&cases) {
        assert_color(
            *got,
            CURVATURE_PALETTE[GREEN],
            1e-6,
            &format!("{:?}", p.mode),
        );
        assert_eq!(got[3], 0.0, "gauss_c(0) must be 0");
    }
}

/// Positive Gauß-Krümmung liegt auf der gelb-roten Seite, negative auf der blau-violetten; der
/// Faktor geht als `K · Faktor` in den `atan`.
#[test]
fn gauss_sign_picks_side() {
    let factor = gauss_factor(10.0, 50);
    let ks = [0.001f32, -0.002, 0.005, 0.01, -0.03, 0.0004];
    let mut cases = vec![(smooth(1.0), gauss(1.0)), (smooth(1.0), gauss(-1.0))];
    cases.extend(ks.iter().map(|&k| (smooth(factor), gauss(k))));
    let Some(out) = colors(&cases) else {
        return;
    };
    let plus = rgb(out[0]);
    let minus = rgb(out[1]);
    assert!(plus[0] > plus[2], "K = +1 must be warm: {plus:?}");
    assert!(minus[2] > minus[0], "K = -1 must be cold: {minus:?}");
    // c = ±0,5: Mitte gelb–orange bzw. indigo–blau.
    assert_color(
        out[0],
        mid(CURVATURE_PALETTE[4], CURVATURE_PALETTE[5]),
        COLOR_TOL,
        "K = +1",
    );
    assert_color(
        out[1],
        mid(CURVATURE_PALETTE[1], CURVATURE_PALETTE[2]),
        COLOR_TOL,
        "K = -1",
    );
    for (got, &k) in out[2..].iter().zip(&ks) {
        let c = 2.0 / PI * (100.0 * k as f64).atan();
        assert!(
            (got[3] as f64 - c).abs() <= 1e-3,
            "K = {k}, factor {factor}: gauss_c {} != {c}",
            got[3]
        );
    }
}

/// Index der Palettenfarbe, der `color` genau entspricht.
fn palette_index(color: [f32; 3]) -> Option<usize> {
    CURVATURE_PALETTE
        .iter()
        .position(|&p| distance(p, color) <= 1e-5)
}

/// Bänder: über `c` von −0,999 bis 0,999 genau 7 Farben in Palettenfolge, Wechsel bei
/// `c = −1 + 2j/7`; glatt an denselben Stellen mehr als 7 Farben.
#[test]
fn bands_are_seven_hard_steps() {
    let n = 2000;
    let cs: Vec<f64> = (0..n)
        .map(|j| -0.999 + 1.998 * j as f64 / (n - 1) as f64)
        .collect();
    let mut cases: Vec<_> = cs.iter().map(|&c| (bands(1.0), gauss(k_for(c)))).collect();
    cases.extend(cs.iter().map(|&c| (smooth(1.0), gauss(k_for(c)))));
    let Some(out) = colors(&cases) else {
        return;
    };
    let indices: Vec<usize> = out[..n]
        .iter()
        .zip(&cs)
        .map(|(got, c)| {
            palette_index(rgb(*got))
                .unwrap_or_else(|| panic!("c = {c}: {got:?} is not a palette colour"))
        })
        .collect();
    assert_eq!(indices[0], 0, "first band must be violet");
    assert_eq!(indices[n - 1], 6, "last band must be red");
    let mut changes = 0;
    for j in 0..n - 1 {
        let (a, b) = (indices[j], indices[j + 1]);
        if a == b {
            continue;
        }
        assert_eq!(b, a + 1, "bands must step one by one at c = {}", cs[j]);
        let boundary = -1.0 + 2.0 * b as f64 / 7.0;
        assert!(
            cs[j] - 2e-3 <= boundary && boundary <= cs[j + 1] + 2e-3,
            "band {a} -> {b} changes between c = {} and {}, expected at {boundary}",
            cs[j],
            cs[j + 1]
        );
        changes += 1;
    }
    assert_eq!(changes, 6, "7 bands need 6 changes");
    let mut smooth_colors: Vec<[i32; 3]> = out[n..]
        .iter()
        .map(|c| [0, 1, 2].map(|i| (c[i] * 1e4).round() as i32))
        .collect();
    smooth_colors.sort();
    smooth_colors.dedup();
    assert!(
        smooth_colors.len() > 7,
        "smooth must not be banded: {} colours",
        smooth_colors.len()
    );
}

/// Minimum und Maximum nehmen die Beträge der Hauptkrümmungen, unabhängig vom Vorzeichen und
/// davon, welche größer ist.
#[test]
fn principal_uses_magnitudes() {
    let min = params(CurvatureMode::PrincipalMin { limit: 0.1 });
    let max = params(CurvatureMode::PrincipalMax { limit: 0.1 });
    let cases = [
        (min, principal(0.3, -0.05)),
        (max, principal(0.3, -0.05)),
        (min, principal(0.05, -0.3)),
        (max, principal(0.05, -0.3)),
    ];
    let Some(out) = colors(&cases) else {
        return;
    };
    let expected = [YELLOW, RED, YELLOW, RED];
    for (i, (got, &e)) in out.iter().zip(&expected).enumerate() {
        assert_color(
            *got,
            CURVATURE_PALETTE[e],
            COLOR_TOL,
            &format!("case {i}: {:?}", cases[i]),
        );
    }
}

/// Ampel: grün bei 0, gelb bei Grenze/2, rot ab der Grenze; linear dazwischen.
#[test]
fn principal_ramp_points() {
    let p = CURVATURE_PALETTE;
    let points = [
        (0.0, p[GREEN]),
        (0.025, mid(p[GREEN], p[YELLOW])),
        (0.05, p[YELLOW]),
        (0.075, mid(p[YELLOW], p[RED])),
        (0.1, p[RED]),
        (0.2, p[RED]),
    ];
    let mut cases = Vec::new();
    for mode in [
        CurvatureMode::PrincipalMin { limit: 0.1 },
        CurvatureMode::PrincipalMax { limit: 0.1 },
    ] {
        for &(a, _) in &points {
            cases.push((params(mode), principal(a, a)));
        }
    }
    let Some(out) = colors(&cases) else {
        return;
    };
    for (i, got) in out.iter().enumerate() {
        let (a, expected) = points[i % points.len()];
        assert_color(
            *got,
            expected,
            COLOR_TOL,
            &format!("a = {a}, {:?}", cases[i].0.mode),
        );
    }
}

/// Nächste darstellbare `f32` über `x` (positiv).
fn next_up(x: f32) -> f32 {
    f32::from_bits(x.to_bits() + 1)
}

/// Minimalradius 2 mm, Werkzeugradius 4 mm: `R < 2` rot, `2 ≤ R < 4` gelb, sonst grün; genau
/// auf den Grenzen (auch eine ULP daneben) die mildere Farbe, deutlich darüber die strengere;
/// konvex und konkav gleich.
#[test]
fn min_radius_three_colors_with_exact_boundaries() {
    let p = params(CurvatureMode::MinRadius {
        min_radius: 2.0,
        tool_radius: 4.0,
    });
    assert_eq!([p.mode[1], p.mode[2]], [0.5, 0.25]);
    let cases = [
        (principal(0.6, 0.0), RED, "kmax 0.6"),
        (principal(0.5, 0.0), YELLOW, "kmax 0.5 (R = min radius)"),
        (principal(next_up(0.5), 0.0), YELLOW, "kmax next_up(0.5)"),
        (
            principal(0.5 * (1.0 + 1e-4), 0.0),
            RED,
            "kmax 0.5 (1 + 1e-4)",
        ),
        (principal(0.3, 0.1), YELLOW, "kmax 0.3"),
        (principal(0.25, 0.0), GREEN, "kmax 0.25 (R = tool radius)"),
        (principal(next_up(0.25), 0.0), GREEN, "kmax next_up(0.25)"),
        (
            principal(0.25 * (1.0 + 1e-4), 0.0),
            YELLOW,
            "kmax 0.25 (1 + 1e-4)",
        ),
        (principal(0.0, 0.0), GREEN, "flat"),
        (principal(0.0, -0.6), RED, "concave k2 = -0.6"),
        (principal(0.3, -0.6), RED, "saddle k2 = -0.6"),
        (principal(-0.3, -0.6), RED, "concave both"),
        (principal(0.1, -0.3), YELLOW, "concave k2 = -0.3"),
    ];
    let queries: Vec<_> = cases.iter().map(|c| (p, c.0)).collect();
    let Some(out) = colors(&queries) else {
        return;
    };
    for (got, (_, e, what)) in out.iter().zip(&cases) {
        assert_color(*got, CURVATURE_PALETTE[*e], 1e-6, what);
    }
}

/// Ungültige oder nicht endliche Krümmung ist in jeder Art grau, nie eine NaN-Farbe.
#[test]
fn invalid_or_nan_is_grey() {
    let modes = [
        CurvatureMode::Gauss {
            bands: false,
            factor: 1.0,
        },
        CurvatureMode::Gauss {
            bands: true,
            factor: 1.0,
        },
        CurvatureMode::PrincipalMin { limit: 0.1 },
        CurvatureMode::PrincipalMax { limit: 0.1 },
        CurvatureMode::MinRadius {
            min_radius: 2.0,
            tool_radius: 4.0,
        },
    ];
    let bad = [
        ColorQuery {
            valid: 0,
            ..principal(0.3, 0.1)
        },
        ColorQuery {
            valid: 0,
            ..principal(0.0, 0.0)
        },
        // Je ein Wert nicht endlich, die übrigen endlich.
        ColorQuery {
            k1: f32::NAN,
            ..principal(0.3, 0.1)
        },
        ColorQuery {
            k2: f32::NAN,
            ..principal(0.3, 0.1)
        },
        ColorQuery {
            gauss: f32::NAN,
            ..principal(0.3, 0.1)
        },
        ColorQuery {
            k1: f32::INFINITY,
            ..principal(0.3, 0.1)
        },
    ];
    let cases: Vec<_> = modes
        .iter()
        .flat_map(|&m| bad.iter().map(move |&q| (params(m), q)))
        .collect();
    let Some(out) = colors(&cases) else {
        return;
    };
    for (got, (p, q)) in out.iter().zip(&cases) {
        assert_color(
            *got,
            CURVATURE_GREY,
            1e-6,
            &format!("{:?} with {q:?}", p.mode),
        );
    }
}
