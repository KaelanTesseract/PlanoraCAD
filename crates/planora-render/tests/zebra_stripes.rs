//! Zebra Task 6: die Streifenfunktion aus `stripes.wgsl` auf der GPU. Eine Compute-Probe
//! (`probe_stripes.wgsl` hinter `STRIPES_WGSL`) rechnet Streifenkoordinate, Streifenwert und
//! Band wie der Analyse-Shader; die Formel steht nur im WGSL, nicht als CPU-Zwilling.
//!
//! Richtungen und Punkte kommen aus festen Folgen (Fibonacci-Kugel, gleichmäßige Kreisschritte),
//! nicht aus Zufall. Läuft nur mit Grafikkarte; ohne Adapter scheitert der Test, außer
//! `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{gpu, run_compute, storage_entry};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use glam::{DVec3, Vec3};
use planora_render::OrbitCamera;
use planora_render::analysis::{
    ANALYSIS_PARAMS_WGSL, AnalysisParams, STRIPES_WGSL, StripeDirection, StripeFrame, ZebraLook,
    stripe_frame,
};

const PROBE_STRIPES_WGSL: &str = include_str!("probe_stripes.wgsl");

/// Sehr schmale Kante: der Streifenwert ist außerhalb von 1e-6 um die Kante genau 0 oder 1.
const SHARP: f32 = 1e-6;

/// Eine Anfrage an die Probe (Layout wie `struct StripeQuery` in `probe_stripes.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct StripeQuery {
    world: [f32; 4],
    normal: [f32; 4],
    r_dx: [f32; 4],
    r_dy: [f32; 4],
    w: f32,
    direct: u32,
    s_in: f32,
    _pad: f32,
}

/// Ergebnis je Anfrage: Streifenkoordinate `s`, Streifenwert und `stripe_band(s_in, w)`.
#[derive(Clone, Copy, Debug)]
struct Answer {
    s: f32,
    value: f32,
    band: f32,
}

/// Fragt die Probe; `None` ohne Grafikkarte bei `PLANORA_NO_GPU=1`.
fn probe(params: &[AnalysisParams], queries: &[StripeQuery]) -> Option<Vec<Answer>> {
    assert_eq!(params.len(), queries.len(), "one parameter set per query");
    let (_adapter, device, queue) = gpu()?;
    let source = format!("{ANALYSIS_PARAMS_WGSL}\n{STRIPES_WGSL}\n{PROBE_STRIPES_WGSL}");
    let group0 = [
        storage_entry(0, true),
        storage_entry(1, true),
        storage_entry(2, false),
    ];
    let layout: [&[wgpu::BindGroupLayoutEntry]; 1] = [&group0];
    let inputs0: [&[u8]; 3] = [
        bytemuck::cast_slice(params),
        bytemuck::cast_slice(queries),
        &[],
    ];
    let out = run_compute(
        &device,
        &queue,
        &source,
        "cs_stripes",
        &layout,
        &[&inputs0],
        queries.len(),
    );
    Some(
        out.iter()
            .map(|v| Answer {
                s: v[0],
                value: v[1],
                band: v[2],
            })
            .collect(),
    )
}

/// Kamera schräg von oben, damit die Streifenbasis nicht an den Weltachsen liegt.
fn camera(yaw: f32, pitch: f32, distance: f32) -> OrbitCamera {
    OrbitCamera {
        target: Vec3::new(1.0, -2.0, 0.5),
        distance,
        yaw,
        pitch,
        ..OrbitCamera::default()
    }
}

fn look(frame: StripeFrame, direction: StripeDirection, repetitions: u32) -> ZebraLook {
    ZebraLook {
        direction,
        repetitions,
        opacity: 1.0,
        high_quality: false,
        frame,
    }
}

/// `n` Richtungen gleichmäßig auf der Einheitskugel (Fibonacci-Kugel).
fn fibonacci_sphere(n: usize) -> Vec<DVec3> {
    let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    (0..n)
        .map(|i| {
            let z = 1.0 - (2.0 * i as f64 + 1.0) / n as f64;
            let r = (1.0 - z * z).sqrt();
            let (s, c) = (golden * i as f64).sin_cos();
            DVec3::new(r * c, r * s, z)
        })
        .collect()
}

fn f4(v: DVec3) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, 0.0]
}

/// Achsen der Streifenbasis in `f64`.
fn axes(frame: &StripeFrame) -> (DVec3, DVec3, DVec3) {
    (
        frame.right.as_dvec3(),
        frame.up.as_dvec3(),
        frame.back.as_dvec3(),
    )
}

/// Richtung mit Winkel `azimuth` um die Oben-Achse (gemessen wie `atan2(x, z)`) und Höhenwinkel
/// `elevation` in der Streifenbasis.
fn direction_in(frame: &StripeFrame, azimuth: f64, elevation: f64) -> DVec3 {
    let (right, up, back) = axes(frame);
    let (se, ce) = elevation.sin_cos();
    let (sa, ca) = azimuth.sin_cos();
    (right * (ce * sa) + back * (ce * ca) + up * se).normalize()
}

/// Anfrage mit fertiger Spiegelrichtung `r` (`direct == 1`).
fn direct(r: DVec3, w: f32) -> StripeQuery {
    StripeQuery {
        normal: f4(r),
        w,
        direct: 1,
        ..StripeQuery::default()
    }
}

/// Weiß/schwarz je Wert (Schwelle 0,5).
fn white(answers: &[Answer]) -> Vec<bool> {
    answers.iter().map(|a| a.value >= 0.5).collect()
}

/// Wechsel schwarz → weiß entlang der Folge (ohne Rückkehr zum Anfang).
fn rising_edges(white: &[bool]) -> usize {
    white.windows(2).filter(|p| !p[0] && p[1]).count()
}

const STEPS: usize = 100_000;

#[test]
fn vertical_rising_edges_over_full_turn_equal_repetitions() {
    let frame = StripeFrame::from_camera(&camera(0.7, 0.4, 80.0));
    for reps in [1, 7, 20, 100] {
        let params = AnalysisParams::zebra(&look(frame, StripeDirection::Vertical, reps));
        // Ein voller Umlauf um die Oben-Achse, leicht angehoben; der Anfang wird am Ende
        // wiederholt, damit auch der Wechsel über den Anfang zählt.
        let queries: Vec<StripeQuery> = (0..=STEPS)
            .map(|i| {
                let azimuth = 0.3 + std::f64::consts::TAU * i as f64 / STEPS as f64;
                direct(direction_in(&frame, azimuth, 0.2), SHARP)
            })
            .collect();
        let Some(out) = probe(&vec![params; queries.len()], &queries) else {
            return;
        };
        assert_eq!(
            rising_edges(&white(&out)),
            reps as usize,
            "repetitions {reps}"
        );
    }
}

#[test]
fn horizontal_rising_edges_over_half_circle_equal_repetitions() {
    let frame = StripeFrame::from_camera(&camera(-1.1, 0.6, 50.0));
    for reps in [1, 7, 20, 100] {
        let params = AnalysisParams::zebra(&look(frame, StripeDirection::Horizontal, reps));
        let queries: Vec<StripeQuery> = (0..=STEPS)
            .map(|i| {
                let t = i as f64 / STEPS as f64;
                let elevation = std::f64::consts::PI * (t - 0.5);
                direct(direction_in(&frame, 1.3, elevation), SHARP)
            })
            .collect();
        let Some(out) = probe(&vec![params; queries.len()], &queries) else {
            return;
        };
        assert_eq!(
            rising_edges(&white(&out)),
            reps as usize,
            "repetitions {reps}"
        );
    }
}

/// Abstand zweier Streifenkoordinaten; über die Naht von `atan2` (0 ≡ Wiederholungen) gefaltet.
fn s_distance(a: f32, b: f32, reps: f32) -> f32 {
    let d = (a - b).abs();
    d.min((d - reps).abs())
}

#[test]
fn vertical_ignores_elevation_and_horizontal_ignores_azimuth() {
    let frame = StripeFrame::from_camera(&camera(2.0, -0.3, 120.0));
    let (right, up, back) = axes(&frame);
    let reps = 7;
    // Fibonacci-Kugel und dazu Richtungen dicht an der Oben-Achse (`|y|` bis 0,9999, P3-8).
    let mut dirs = fibonacci_sphere(1000);
    for (k, y) in [0.96, 0.99, 0.999, 0.9999].into_iter().enumerate() {
        for j in 0..8 {
            let azimuth = 0.4 + 0.785 * j as f64 + 0.1 * k as f64;
            for sign in [1.0, -1.0] {
                dirs.push(direction_in(&frame, azimuth, sign * f64::asin(y)));
            }
        }
    }
    // Senkrecht: gleicher Winkel um die Oben-Achse, Höhenwinkel halbiert.
    // Waagerecht: gleicher Höhenwinkel, Winkel um die Oben-Achse um 1 rad gedreht.
    let mut queries = Vec::new();
    let mut params = Vec::new();
    for (direction, changed) in [
        (StripeDirection::Vertical, false),
        (StripeDirection::Horizontal, true),
    ] {
        let p = AnalysisParams::zebra(&look(frame, direction, reps));
        for d in &dirs {
            let (x, y, z) = (d.dot(right), d.dot(up), d.dot(back));
            let azimuth = x.atan2(z);
            // Wie im Shader nahe der Achse: `asin(y)` würde die kleine Abweichung der
            // `f32`-Basis von orthonormal am Pol vervielfachen.
            let elevation = y.atan2(x.hypot(z));
            let moved = if changed {
                direction_in(&frame, azimuth + 1.0, elevation)
            } else {
                direction_in(&frame, azimuth, 0.5 * elevation)
            };
            queries.push(direct(*d, SHARP));
            queries.push(direct(moved, SHARP));
            params.push(p);
            params.push(p);
        }
    }
    let Some(out) = probe(&params, &queries) else {
        return;
    };
    for (i, pair) in out.chunks(2).enumerate() {
        let d = s_distance(pair[0].s, pair[1].s, reps as f32);
        assert!(d <= 1e-5, "query {i}: s {} vs {}", pair[0].s, pair[1].s);
    }
}

/// Richtung `d` um den Winkel `angle` in Richtung der Tangente `t` gedreht (`t` senkrecht zu `d`
/// gemacht).
fn tilted(d: DVec3, t: DVec3, angle: f64) -> DVec3 {
    let t = (t - d * d.dot(t)).normalize();
    (d * angle.cos() + t * angle.sin()).normalize()
}

#[test]
fn stripes_are_continuous_across_the_second_axis_band() {
    // P3-8: Nahe der Oben-Achse rechnet `stripe_coordinate` den Höhenwinkel über `atan2` statt
    // `asin` (Name aus dem Plan, der dort eine zweite Formel ab `|y| > 0,9` vorsah). Nachbarn im
    // Winkelabstand 1e-3 über das Band 0,85 < |y| < 0,99 dürfen keinen Sprung zeigen.
    let frame = StripeFrame::from_camera(&camera(0.9, 0.5, 70.0));
    let (right, up, back) = axes(&frame);
    let reps = 7;
    let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    let mut queries = Vec::new();
    let mut params = Vec::new();
    for direction in [StripeDirection::Vertical, StripeDirection::Horizontal] {
        let p = AnalysisParams::zebra(&look(frame, direction, reps));
        for i in 0..1000 {
            let t = (i as f64 + 0.5) / 1000.0;
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let y = sign * (0.85 + 0.14 * t);
            let azimuth = golden * i as f64;
            let d = direction_in(&frame, azimuth, y.asin());
            // Tangente gemischt aus Höhen- und Umlaufrichtung, Mischung je Richtung anders.
            let (sm, cm) = (golden * 3.0 * i as f64).sin_cos();
            let n = tilted(
                d,
                up * cm + (right * azimuth.cos() - back * azimuth.sin()) * sm,
                1e-3,
            );
            queries.push(direct(d, SHARP));
            queries.push(direct(n, SHARP));
            params.push(p);
            params.push(p);
        }
        // Genau auf der Achse: endliche Streifenkoordinate im gültigen Bereich.
        for pole in [up, -up] {
            queries.push(direct(pole, SHARP));
            queries.push(direct(pole, SHARP));
            params.push(p);
            params.push(p);
        }
    }
    let Some(out) = probe(&params, &queries) else {
        return;
    };
    for (i, pair) in out.chunks(2).enumerate() {
        assert!(
            pair[0].s.is_finite() && (0.0..=reps as f32).contains(&pair[0].s),
            "query {i}: s {} out of range",
            pair[0].s
        );
        let d = s_distance(pair[0].s, pair[1].s, reps as f32);
        assert!(d < 1e-2, "query {i}: s {} vs {}", pair[0].s, pair[1].s);
    }
}

#[test]
fn horizontal_stripes_stay_exact_next_to_the_up_axis() {
    // P3-8: Nahe der Oben-Achse vervielfacht `asin(y)` jeden Rundungsfehler von `y` um `1/rho`.
    // Die zweite Formel rechnet den Höhenwinkel aus `atan2(y, rho)` und bleibt genau.
    let frame = StripeFrame::from_camera(&camera(-0.6, 0.8, 90.0));
    let (right, up, back) = axes(&frame);
    let reps = 100;
    let p = AnalysisParams::zebra(&look(frame, StripeDirection::Horizontal, reps));
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for (k, y) in [0.9999, 0.99999, 0.999999].into_iter().enumerate() {
        for j in 0..16 {
            let azimuth = 0.25 + 0.39 * j as f64 + 0.05 * k as f64;
            for sign in [1.0, -1.0] {
                let d = direction_in(&frame, azimuth, sign * f64::asin(y));
                // Erwartung aus der Richtung, wie die Probe sie in `f32` bekommt.
                let r = Vec3::from_slice(&f4(d)[..3]).as_dvec3();
                let (x, y, z) = (r.dot(right), r.dot(up), r.dot(back));
                let elevation = y.atan2(x.hypot(z));
                expected.push(reps as f64 * (elevation / std::f64::consts::PI + 0.5));
                queries.push(direct(d, SHARP));
            }
        }
    }
    let Some(out) = probe(&vec![p; queries.len()], &queries) else {
        return;
    };
    for (i, (a, want)) in out.iter().zip(&expected).enumerate() {
        assert!(
            (f64::from(a.s) - want).abs() <= 1e-4,
            "query {i}: s {} expected {want}",
            a.s
        );
    }
}

#[test]
fn band_is_white_at_integers_black_at_half_and_soft_over_w() {
    let frame = StripeFrame::from_camera(&camera(0.0, 0.0, 10.0));
    let p = AnalysisParams::zebra(&look(frame, StripeDirection::Vertical, 20));
    let expected = [(0.0, 1.0), (0.5, 0.0), (0.75, 0.5), (3.0, 1.0), (7.5, 0.0)];
    let queries: Vec<StripeQuery> = expected
        .iter()
        .map(|&(s_in, _)| StripeQuery {
            s_in,
            w: 0.1,
            ..direct(DVec3::Z, 0.1)
        })
        .collect();
    let Some(out) = probe(&vec![p; queries.len()], &queries) else {
        return;
    };
    for ((s_in, want), a) in expected.iter().zip(&out) {
        assert!(
            (a.band - want).abs() <= 1e-6,
            "band({s_in}, 0.1) = {}, expected {want}",
            a.band
        );
    }
}

/// Senkrechte Streifen mit `reps` Wiederholungen: Richtung bei Streifenkoordinate `s`
/// (waagerecht in der Basis) und die Ableitung `r_dx`, die `s` um `ds` je Pixel weiterschiebt.
fn at_s(frame: &StripeFrame, reps: u32, s: f64, ds: f64) -> (DVec3, DVec3) {
    let azimuth = |s: f64| (s / reps as f64 - 0.5) * std::f64::consts::TAU;
    let r = direction_in(frame, azimuth(s), 0.0);
    let (right, _, back) = axes(frame);
    let a = azimuth(s);
    // Tangente des Kreises · Winkel je Pixel.
    let tangent = right * a.cos() - back * a.sin();
    (r, tangent * (ds / reps as f64 * std::f64::consts::TAU))
}

#[test]
fn high_quality_without_derivatives_equals_plain() {
    let frame = StripeFrame::from_camera(&camera(0.4, 0.9, 60.0));
    let mut plain = look(frame, StripeDirection::Vertical, 20);
    let mut queries = Vec::new();
    let mut params = Vec::new();
    for d in fibonacci_sphere(1000) {
        for hq in [false, true] {
            plain.high_quality = hq;
            params.push(AnalysisParams::zebra(&plain));
            queries.push(direct(d, SHARP));
        }
    }
    let Some(out) = probe(&params, &queries) else {
        return;
    };
    for (i, pair) in out.chunks(2).enumerate() {
        assert!(
            (pair[0].value - pair[1].value).abs() <= 1e-5,
            "direction {i}: plain {} vs high quality {}",
            pair[0].value,
            pair[1].value
        );
    }
}

#[test]
fn high_quality_softens_an_edge() {
    let frame = StripeFrame::from_camera(&camera(-0.5, 0.3, 40.0));
    let reps = 20;
    // Ein Pixel überdeckt ein Drittel Streifenbreite (ein Streifen = halbe Periode).
    let ds = 0.5 / 3.0;
    let base = 5.0;
    let mut edge = Vec::new();
    // Knapp neben der Kante schwarz → weiß bei fract(s) = 0,75: genau auf der Kante gäbe auch der
    // einfache Wert 0,5.
    for fract in [0.74, 0.76] {
        for hq in [false, true] {
            let mut l = look(frame, StripeDirection::Vertical, reps);
            l.high_quality = hq;
            let (r, r_dx) = at_s(&frame, reps, base + fract, ds);
            edge.push((
                AnalysisParams::zebra(&l),
                StripeQuery {
                    r_dx: f4(r_dx),
                    ..direct(r, SHARP)
                },
            ));
        }
    }
    // Mittel über eine Periode, gleichmäßig in s.
    const PERIOD_STEPS: usize = 1000;
    let mut period = Vec::new();
    for i in 0..PERIOD_STEPS {
        let mut l = look(frame, StripeDirection::Vertical, reps);
        l.high_quality = true;
        let s = base + (i as f64 + 0.5) / PERIOD_STEPS as f64;
        let (r, r_dx) = at_s(&frame, reps, s, ds);
        period.push((
            AnalysisParams::zebra(&l),
            StripeQuery {
                r_dx: f4(r_dx),
                ..direct(r, SHARP)
            },
        ));
    }
    let all: Vec<_> = edge.iter().chain(&period).copied().collect();
    let params: Vec<_> = all.iter().map(|(p, _)| *p).collect();
    let queries: Vec<_> = all.iter().map(|(_, q)| *q).collect();
    let Some(out) = probe(&params, &queries) else {
        return;
    };
    let (edge_out, period_out) = out.split_at(edge.len());
    for (k, pair) in edge_out.chunks(2).enumerate() {
        let (plain, hq) = (pair[0].value, pair[1].value);
        assert!(
            plain == 0.0 || plain == 1.0,
            "edge {k}: plain value {plain}"
        );
        assert!(
            hq > 0.05 && hq < 0.95,
            "edge {k}: high quality value {hq} not softened"
        );
    }
    let mean = period_out.iter().map(|a| a.value as f64).sum::<f64>() / PERIOD_STEPS as f64;
    assert!((mean - 0.5).abs() <= 0.02, "mean over one period {mean}");
}

/// Flächenpunkte auf einer Kugel (Radius 10 um den Ursprung) mit Normale nach außen.
fn surface_points(n: usize) -> Vec<(DVec3, DVec3)> {
    fibonacci_sphere(n)
        .into_iter()
        .map(|d| (d * 10.0, d))
        .collect()
}

fn surface_query(world: DVec3, normal: DVec3, w: f32) -> StripeQuery {
    StripeQuery {
        world: [world.x as f32, world.y as f32, world.z as f32, 1.0],
        normal: f4(normal),
        w,
        direct: 0,
        ..StripeQuery::default()
    }
}

/// Streifenwerte der Flächenpunkte unter `cam`, Streifen fixiert auf `fixed` oder nicht.
fn values_under(cam: &OrbitCamera, fixed: Option<StripeFrame>) -> Option<Vec<f32>> {
    let l = look(stripe_frame(fixed, cam), StripeDirection::Vertical, 20);
    let p = AnalysisParams::zebra(&l);
    let queries: Vec<StripeQuery> = surface_points(200)
        .into_iter()
        .map(|(world, n)| surface_query(world, n, 0.05))
        .collect();
    let out = probe(&vec![p; queries.len()], &queries)?;
    Some(out.iter().map(|a| a.value).collect())
}

#[test]
fn fixed_pixel_same_under_two_cameras() {
    let cam0 = camera(0.3, 0.5, 70.0);
    let mut cam1 = camera(2.4, -0.2, 35.0);
    cam1.target = Vec3::new(-4.0, 3.0, 2.0);
    let fixed = Some(StripeFrame::from_camera(&cam0));
    let (Some(a), Some(b)) = (values_under(&cam0, fixed), values_under(&cam1, fixed)) else {
        return;
    };
    for (i, (va, vb)) in a.iter().zip(&b).enumerate() {
        assert!(
            (va - vb).abs() <= 1e-6,
            "point {i}: {va} vs {vb} with fixed stripes"
        );
    }
    let (Some(a), Some(b)) = (values_under(&cam0, None), values_under(&cam1, None)) else {
        return;
    };
    let differing = a
        .iter()
        .zip(&b)
        .filter(|(va, vb)| (*va - *vb).abs() > 1e-3)
        .count();
    assert!(
        differing > 0,
        "stripes must follow the camera when not fixed"
    );
}

#[test]
fn stripe_frame_follows_the_camera_unless_fixed() {
    let cam0 = camera(0.3, 0.5, 70.0);
    let cam1 = camera(2.4, -0.2, 35.0);
    let stored = StripeFrame::from_camera(&cam0);
    assert_eq!(stripe_frame(Some(stored), &cam1), stored);
    assert_eq!(stripe_frame(None, &cam1), StripeFrame::from_camera(&cam1));
    // Basis rechts, oben, hinten ist rechtshändig und orthonormal; hinten zeigt zum Auge.
    let f = StripeFrame::from_camera(&cam1);
    assert!((f.right.cross(f.up) - f.back).length() < 1e-5);
    assert!((f.back - (cam1.eye() - cam1.target).normalize()).length() < 1e-5);
    assert_eq!(f.eye, cam1.eye());
}

/// Spiegelrichtung nach der Spec, `r = reflect(−v, n)` mit `v` vom Punkt zum Streifen-Auge, in
/// `f64` im Test (Orakel, kein Produktions-Zwilling: die Streifenformel selbst steht nur im WGSL).
fn mirrored(eye: DVec3, world: DVec3, normal: DVec3) -> DVec3 {
    let v = (eye - world).normalize();
    let incident = -v;
    (incident - normal * (2.0 * normal.dot(incident))).normalize()
}

/// Flächenpunkte und schräge, nicht achsenparallele Normalen (auch Rückseiten) um die Kugel.
fn tilted_surface(n: usize) -> Vec<(DVec3, DVec3)> {
    let dirs = fibonacci_sphere(n);
    let tilts = fibonacci_sphere(n + 7);
    dirs.iter()
        .zip(tilts.iter().rev())
        .map(|(d, t)| (*d * 10.0, (*d + *t * 0.8).normalize()))
        .collect()
}

#[test]
fn reflection_follows_reflect_of_view_vector_about_the_normal() {
    const REPS: u32 = 4;
    let cams = [
        camera(0.3, 0.5, 70.0),
        camera(2.4, -0.2, 35.0),
        camera(-1.7, 0.9, 50.0),
        camera(4.1, -0.6, 90.0),
    ];
    for (c, cam) in cams.iter().enumerate() {
        for direction in [StripeDirection::Vertical, StripeDirection::Horizontal] {
            let frame = StripeFrame::from_camera(cam);
            let p = AnalysisParams::zebra(&look(frame, direction, REPS));
            let eye = frame.eye.as_dvec3();
            let (right, up, back) = axes(&frame);
            // Nur Richtungen abseits der Pole (|y| < 0,9): dort ist f32-`atan2` schlecht bedingt.
            let kept: Vec<(DVec3, DVec3, DVec3)> = tilted_surface(300)
                .into_iter()
                .map(|(w, n)| (w, n, mirrored(eye, w, n)))
                .filter(|(_, _, r)| r.dot(up).abs() < 0.9)
                .collect();
            assert!(
                kept.len() >= 150,
                "cam {c}: only {} usable points",
                kept.len()
            );
            // Vorzeichen jeder Achse muss vorkommen, sonst fiele ein x/z-Fehler nicht auf.
            for axis in [right, up, back] {
                assert!(kept.iter().any(|(_, _, r)| r.dot(axis) > 0.3));
                assert!(kept.iter().any(|(_, _, r)| r.dot(axis) < -0.3));
            }
            let via_surface: Vec<StripeQuery> = kept
                .iter()
                .map(|(w, n, _)| surface_query(*w, *n, SHARP))
                .collect();
            let via_direction: Vec<StripeQuery> =
                kept.iter().map(|(_, _, r)| direct(*r, SHARP)).collect();
            let (Some(a), Some(b)) = (
                probe(&vec![p; kept.len()], &via_surface),
                probe(&vec![p; kept.len()], &via_direction),
            ) else {
                return;
            };
            for (i, (sa, sb)) in a.iter().zip(&b).enumerate() {
                assert!(
                    s_distance(sa.s, sb.s, REPS as f32) <= 1e-5,
                    "cam {c} {direction:?} point {i}: surface s {} vs mirrored s {}",
                    sa.s,
                    sb.s
                );
            }
        }
    }
}

#[test]
fn horizontal_stripe_over_a_floor_plane_follows_the_viewing_height() {
    // Boden mit Normale = Oben-Achse der Basis, Auge darüber: die gespiegelte Richtung hat dieselbe
    // Oben-Komponente wie `v`, also `s = Wiederholungen · (asin(v_oben) / π + 0,5)`.
    const REPS: u32 = 4;
    for cam in [camera(0.3, 0.5, 70.0), camera(-1.7, 0.9, 50.0)] {
        let frame = StripeFrame::from_camera(&cam);
        let p = AnalysisParams::zebra(&look(frame, StripeDirection::Horizontal, REPS));
        let (right, up, back) = axes(&frame);
        let eye = frame.eye.as_dvec3();
        // Punkte auf der Ebene durch den Punkt 10 unter dem Auge, in Richtung der Basis verteilt.
        let floor = eye - up * 10.0;
        let points: Vec<DVec3> = (0..200)
            .map(|i| {
                let t = i as f64 * 0.37;
                floor + right * (30.0 * t.sin()) + back * (30.0 * (1.7 * t).cos())
            })
            .collect();
        let queries: Vec<StripeQuery> = points
            .iter()
            .map(|w| surface_query(*w, up, SHARP))
            .collect();
        let Some(out) = probe(&vec![p; queries.len()], &queries) else {
            return;
        };
        // WGSL sichert für `asin` in f32 nur die Genauigkeit von `atan2` zu: 4096 ULP. Bei Winkeln
        // unter 2 ist ein ULP höchstens f32::EPSILON, also gut 4,9e-4 rad, in Streifen-Einheiten
        // `REPS / π · 4,9e-4`. Treiber nutzen den Spielraum unterschiedlich (WSL: 1,5e-4); ein
        // echter Formelfehler liegt um Zehntel daneben.
        let asin_bound = REPS as f64 / std::f64::consts::PI * 4096.0 * f64::from(f32::EPSILON);
        for (i, (w, a)) in points.iter().zip(&out).enumerate() {
            let v = (eye - *w).normalize();
            let expected = REPS as f64 * ((v.dot(up)).asin() / std::f64::consts::PI + 0.5);
            assert!(
                (a.s as f64 - expected).abs() <= asin_bound,
                "floor point {i}: s {} vs expected {expected}",
                a.s
            );
        }
    }
}
