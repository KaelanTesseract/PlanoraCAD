//! Entformung Task 4: Entformschräge im Analyse-Shader. Lage der Parameter, Farbzonen auf der
//! CPU (`draft_rgb_cpu`) mit genauen Grenzen, dieselben Farben auf der GPU (Compute-Probe
//! `probe_draft.wgsl` hinter `DRAFT_WGSL`) und der Winkel aus der genauen Normale
//! (`face_normal`) gegen die Normale des Kernels in `f64`.
//!
//! Die GPU-Tests laufen nur mit Grafikkarte; ohne Adapter scheitern sie, außer
//! `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{gpu, run_compute, storage_entry};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use glam::Vec3;
use planora_kernel::Surface;
use planora_math::{DMat3, DVec2, DVec3, Frame};
use planora_render::analysis::{
    ANALYSIS_DRAFT, ANALYSIS_PARAMS_WGSL, AnalysisLimits, AnalysisParams, DRAFT_WGSL, DraftLook,
    GpuFace, SURFACE_EVAL_WGSL, SURFACE_STUB_WGSL, draft_rgb_cpu, gpu_face,
};

const PROBE_DRAFT_WGSL: &str = include_str!("probe_draft.wgsl");

/// Farbschranke GPU gegen CPU (Global Constraints).
const COLOR_TOL: f32 = 5e-3;

// Farben der Zonen (Festlegungen): je Zone Farbe 1 (t = 0) und Farbe 2 (t = 1).
const GREEN_1: [f32; 3] = [0.55, 0.85, 0.45];
const GREEN_2: [f32; 3] = [0.10, 0.55, 0.15];
const YELLOW_1: [f32; 3] = [1.00, 0.90, 0.20];
const YELLOW_2: [f32; 3] = [0.80, 0.80, 0.10];
const RED_1: [f32; 3] = [0.65, 0.05, 0.05];
const RED_2: [f32; 3] = [0.95, 0.35, 0.30];
const CYAN_1: [f32; 3] = [0.25, 0.90, 0.95];
const CYAN_2: [f32; 3] = [0.10, 0.70, 0.85];
const BLUE_1: [f32; 3] = [0.45, 0.60, 0.95];
const BLUE_2: [f32; 3] = [0.10, 0.20, 0.70];

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}

fn assert_color(got: [f32; 3], expected: [f32; 3], tol: f32, what: &str) {
    let d = distance(got, expected);
    assert!(
        d <= tol,
        "{what}: got {got:?}, expected {expected:?} (distance {d})"
    );
}

/// Grundeinstellung: Start −2°, Stopp +2°, Toleranzzone aus.
fn look(direction: Vec3) -> DraftLook {
    DraftLook {
        direction,
        angle_neg: -2.0,
        angle_pos: 2.0,
        tolerance: None,
        opacity: 1.0,
        high_quality: false,
    }
}

/// Wie [`look`], Toleranzzone ±3°.
fn look_tolerance(direction: Vec3) -> DraftLook {
    DraftLook {
        tolerance: Some((-3.0, 3.0)),
        ..look(direction)
    }
}

#[test]
fn draft_params_layout() {
    let d = Vec3::new(0.0, 0.6, 0.8);
    let on = DraftLook {
        direction: d,
        angle_neg: -1.5,
        angle_pos: 2.5,
        tolerance: Some((-4.0, 5.0)),
        opacity: 0.75,
        high_quality: true,
    };
    let p = AnalysisParams::draft(&on);
    assert_eq!(ANALYSIS_DRAFT, 5.0);
    assert_eq!(p.mode, [ANALYSIS_DRAFT, 1.0, 0.0, 0.75]);
    assert_eq!(p.flags, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(p.eye, [-1.5, 2.5, -4.0, 5.0]);
    assert_eq!(p.right, [0.0, 0.6, 0.8, 0.0]);
    assert_eq!(p.up, [0.0; 4]);
    assert_eq!(p.back, [0.0; 4]);
    // Toleranzzone aus: die Toleranzfelder tragen Start und Stopp.
    let off = AnalysisParams::draft(&DraftLook {
        tolerance: None,
        high_quality: false,
        ..on
    });
    assert_eq!(off.mode, [ANALYSIS_DRAFT, 0.0, 0.0, 0.75]);
    assert_eq!(off.flags, [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(off.eye, [-1.5, 2.5, -1.5, 2.5]);
}

#[test]
fn draft_zones_cpu() {
    let tol = 1e-6;
    let off = look(Vec3::Z);
    let on = look_tolerance(Vec3::Z);
    let cases: [(&DraftLook, f32, [f32; 3], &str); 17] = [
        // Toleranzzone aus.
        (&off, 2.0, GREEN_1, "off: Stopp is green"),
        (
            &off,
            1.99,
            mix(RED_1, RED_2, 0.995),
            "off: below Stopp is red",
        ),
        (&off, -2.0, BLUE_1, "off: Start is blue"),
        (
            &off,
            -1.99,
            mix(RED_1, RED_2, 0.995),
            "off: above Start is red",
        ),
        (&off, 0.0, RED_1, "off: 0 is dark red"),
        (&off, 1.0, mix(RED_1, RED_2, 0.5), "off: half Stopp"),
        (&off, 90.0, GREEN_2, "off: +90"),
        (&off, -90.0, BLUE_2, "off: -90"),
        (&off, 46.0, mix(GREEN_1, GREEN_2, 0.5), "off: green middle"),
        // Toleranzzone ±3°.
        (&on, 2.0, YELLOW_1, "on: Stopp is yellow"),
        (
            &on,
            2.99,
            mix(YELLOW_1, YELLOW_2, 0.99),
            "on: below Toleranz-Stopp",
        ),
        (&on, 3.0, GREEN_1, "on: Toleranz-Stopp is green"),
        (&on, -2.0, CYAN_1, "on: Start is cyan"),
        (&on, -2.5, mix(CYAN_1, CYAN_2, 0.5), "on: cyan middle"),
        (&on, -3.0, BLUE_1, "on: Toleranz-Start is blue"),
        (&on, -1.0, mix(RED_1, RED_2, 0.5), "on: half Start"),
        (&on, 90.0, GREEN_2, "on: +90"),
    ];
    for (look, alpha, expected, what) in cases {
        assert_color(draft_rgb_cpu(alpha, look), expected, tol, what);
    }
}

#[test]
fn draft_zero_width_zones_use_colour_one() {
    let tol = 1e-6;
    // Start = 0 = Stopp: keine rote Zone; 0 gehört zur positiven Seite.
    let flat = DraftLook {
        angle_neg: 0.0,
        angle_pos: 0.0,
        ..look(Vec3::Z)
    };
    assert_color(draft_rgb_cpu(0.0, &flat), GREEN_1, tol, "flat: 0");
    assert_color(
        draft_rgb_cpu(45.0, &flat),
        mix(GREEN_1, GREEN_2, 0.5),
        tol,
        "flat: 45",
    );
    assert_color(
        draft_rgb_cpu(-45.0, &flat),
        mix(BLUE_1, BLUE_2, 0.5),
        tol,
        "flat: -45",
    );
    let flat_on = DraftLook {
        tolerance: Some((-3.0, 3.0)),
        ..flat
    };
    assert_color(draft_rgb_cpu(0.0, &flat_on), YELLOW_1, tol, "flat on: 0");
    assert_color(
        draft_rgb_cpu(-1.5, &flat_on),
        mix(CYAN_1, CYAN_2, 0.5),
        tol,
        "flat on: -1.5",
    );
    // Gelb und Türkis ohne Breite: Toleranz = Start/Stopp.
    let thin = DraftLook {
        tolerance: Some((-2.0, 2.0)),
        ..look(Vec3::Z)
    };
    assert_color(draft_rgb_cpu(2.0, &thin), GREEN_1, tol, "thin: Stopp");
    assert_color(draft_rgb_cpu(-2.0, &thin), BLUE_1, tol, "thin: Start");
    // Grün und Blau ohne Breite: Toleranz an ±90.
    let wide = DraftLook {
        tolerance: Some((-90.0, 90.0)),
        ..look(Vec3::Z)
    };
    assert_color(draft_rgb_cpu(90.0, &wide), GREEN_1, tol, "wide: +90");
    assert_color(draft_rgb_cpu(-90.0, &wide), BLUE_1, tol, "wide: -90");
    assert_color(
        draft_rgb_cpu(46.0, &wide),
        mix(YELLOW_1, YELLOW_2, 0.5),
        tol,
        "wide: yellow middle",
    );
}

/// Eine Anfrage an die Probe (Layout wie `struct DraftQuery` in `probe_draft.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct DraftQuery {
    face: u32,
    alpha: f32,
    uv: [f32; 2],
    world: [f32; 4],
    fallback: [f32; 4],
}

/// Ergebnisse der Probe `entry` (je Anfrage `[r, g, b, Winkel]`); `exact` mit genauer
/// Flächenauswertung über `faces`, sonst Ersatzmodul. `None` ohne Grafikkarte.
fn probe(
    entry: &str,
    exact: bool,
    faces: &[GpuFace],
    cases: &[(AnalysisParams, DraftQuery)],
) -> Option<Vec<[f32; 4]>> {
    let (_adapter, device, queue) = gpu()?;
    let surface = if exact {
        SURFACE_EVAL_WGSL
    } else {
        SURFACE_STUB_WGSL
    };
    let source = format!("{ANALYSIS_PARAMS_WGSL}\n{surface}\n{DRAFT_WGSL}\n{PROBE_DRAFT_WGSL}");
    let params: Vec<AnalysisParams> = cases.iter().map(|c| c.0).collect();
    let queries: Vec<DraftQuery> = cases.iter().map(|c| c.1).collect();
    let group0 = [
        storage_entry(0, true),
        storage_entry(1, true),
        storage_entry(2, false),
    ];
    let group1 = [
        storage_entry(1, true),
        storage_entry(2, true),
        storage_entry(3, true),
    ];
    let inputs0: [&[u8]; 3] = [
        bytemuck::cast_slice(&params),
        bytemuck::cast_slice(&queries),
        &[],
    ];
    // Analytische Flächen brauchen keine Steuerpunkte und Knoten (leer = Platzhalter).
    let inputs1: [&[u8]; 3] = [bytemuck::cast_slice(faces), &[], &[]];
    let out = if exact {
        let layout: [&[wgpu::BindGroupLayoutEntry]; 2] = [&group0, &group1];
        run_compute(
            &device,
            &queue,
            &source,
            entry,
            &layout,
            &[&inputs0, &inputs1],
            cases.len(),
        )
    } else {
        let layout: [&[wgpu::BindGroupLayoutEntry]; 1] = [&group0];
        run_compute(
            &device,
            &queue,
            &source,
            entry,
            &layout,
            &[&inputs0],
            cases.len(),
        )
    };
    Some(out)
}

fn angle_query(alpha: f32) -> DraftQuery {
    DraftQuery {
        face: 0,
        alpha,
        uv: [0.0; 2],
        world: [0.0; 4],
        fallback: [0.0; 4],
    }
}

#[test]
fn draft_gpu_matches_cpu() {
    let d = Vec3::new(0.0, 0.6, 0.8);
    // Dazu eine breite Toleranzzone ±60°, damit Gelb und Türkis auf dem 4,5°-Raster liegen.
    let looks = [
        look(d),
        look_tolerance(d),
        DraftLook {
            tolerance: Some((-60.0, 60.0)),
            ..look(d)
        },
    ];
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    for look in &looks {
        // 41 Winkel von −90° bis +90° (Schritt 4,5°): mindestens 1,5° von allen Zonengrenzen.
        for i in 0..41 {
            let alpha = -90.0 + 4.5 * i as f32;
            cases.push((AnalysisParams::draft(look), angle_query(alpha)));
            expected.push((alpha, *look, draft_rgb_cpu(alpha, look)));
        }
    }
    let Some(out) = probe("cs_draft_colors", false, &[], &cases) else {
        return;
    };
    for (got, (alpha, look, cpu)) in out.iter().zip(&expected) {
        assert_color(
            [got[0], got[1], got[2]],
            *cpu,
            COLOR_TOL,
            &format!("alpha {alpha} with tolerance {:?}", look.tolerance),
        );
    }
}

/// Schräger Rahmen mit Ursprung ≠ 0; seine z-Achse ist die Entformrichtung.
fn oblique_frame() -> Frame {
    let m = DMat3::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    Frame {
        origin: DVec3::new(3.0, -2.0, 5.0),
        x: m * DVec3::X,
        y: m * DVec3::Y,
        z: m * DVec3::Z,
    }
}

/// Eine Prüffläche mit dem Bereich der 7 × 7 Proben (Kernel-Parameter).
struct Case {
    name: &'static str,
    surface: Surface,
    lo: DVec2,
    hi: DVec2,
    /// Erwarteter Betrag des Winkels überall auf der Fläche (Grad), falls fest.
    fixed: Option<f64>,
}

#[test]
fn draft_angle_from_exact_normal() {
    let frame = oblique_frame();
    let d = frame.z;
    let tau = std::f64::consts::TAU;
    // Ebene um 0,5 rad gegen die Richtung gekippt: α = 90° − 0,5 rad.
    let tilt = DMat3::from_axis_angle(frame.x, 0.5);
    let plane_frame = Frame {
        y: tilt * frame.y,
        z: tilt * frame.z,
        ..frame
    };
    let half = 10f64.to_radians();
    let cases = [
        Case {
            name: "plane",
            surface: Surface::Plane { frame: plane_frame },
            lo: DVec2::new(-4.0, -3.0),
            hi: DVec2::new(4.0, 5.0),
            fixed: Some(90.0 - 0.5f64.to_degrees()),
        },
        Case {
            name: "cylinder",
            surface: Surface::Cylinder { frame, radius: 2.0 },
            lo: DVec2::new(0.0, -2.0),
            hi: DVec2::new(tau, 3.0),
            fixed: Some(0.0),
        },
        Case {
            name: "cone",
            surface: Surface::Cone {
                frame,
                radius: 2.0,
                slope: half.tan(),
            },
            lo: DVec2::new(0.0, -1.0),
            hi: DVec2::new(tau, 3.0),
            fixed: Some(10.0),
        },
        Case {
            name: "sphere",
            surface: Surface::Sphere { frame, radius: 3.0 },
            lo: DVec2::new(0.0, -1.5),
            hi: DVec2::new(tau, 1.5),
            fixed: None,
        },
    ];
    let dir = Vec3::new(d.x as f32, d.y as f32, d.z as f32);
    let d32 = DVec3::new(dir.x as f64, dir.y as f64, dir.z as f64);
    let params = AnalysisParams::draft(&look(dir));
    let mut faces = Vec::new();
    let mut controls = Vec::new();
    let mut knots = Vec::new();
    let mut queries = Vec::new();
    let mut samples = Vec::new();
    for case in &cases {
        for same_sense in [true, false] {
            faces.push(gpu_face(
                &case.surface,
                same_sense,
                (case.lo, case.hi),
                &AnalysisLimits::default(),
                &mut controls,
                &mut knots,
            ));
            let row = (faces.len() - 1) as u32;
            let sign = if same_sense { 1.0 } else { -1.0 };
            for i in 1..=7 {
                for j in 1..=7 {
                    let t = DVec2::new(i as f64 / 8.0, j as f64 / 8.0);
                    let uv = case.lo + (case.hi - case.lo) * t;
                    let n = case.surface.normal(uv.x, uv.y) * sign;
                    let world = case.surface.point(uv.x, uv.y);
                    let alpha = n.dot(d32).clamp(-1.0, 1.0).asin().to_degrees();
                    // Richtung auf f32 gerundet: Abweichung vom festen Winkel weit unter 1e-4°.
                    if let Some(fixed) = case.fixed {
                        assert!(
                            (alpha.abs() - fixed).abs() < 1e-4,
                            "{}: CPU angle {alpha}, expected ±{fixed}",
                            case.name
                        );
                    }
                    // Rückfall = Gegenrichtung: ein falscher Rückfall fiele sofort auf.
                    queries.push((
                        params,
                        DraftQuery {
                            face: row,
                            alpha: 0.0,
                            uv: [uv.x as f32, uv.y as f32],
                            world: [world.x as f32, world.y as f32, world.z as f32, 0.0],
                            fallback: [-n.x as f32, -n.y as f32, -n.z as f32, 0.0],
                        },
                    ));
                    samples.push((case.name, same_sense, uv, alpha));
                }
            }
        }
    }
    assert!(controls.is_empty() && knots.is_empty());
    let Some(out) = probe("cs_draft_angles", true, &faces, &queries) else {
        return;
    };
    for (got, (name, same_sense, uv, alpha)) in out.iter().zip(&samples) {
        let err = (got[3] as f64 - alpha).abs();
        // Die Normale des Shaders gilt auf 1e-4 rad (wie `MAX_ANGLE` der Normalen-Tests in
        // `analysis_gpu.rs`), um so viel darf sich auch der Winkel verschieben. Mit 1e-3° allein
        // (1,7e-5 rad) bestand nur Vulkan; DX12 (FXC, RTX wie WARP) lag am Zylinder bei 3,9e-3°
        // (6,8e-5 rad), innerhalb dieser Zusage (WGSL selbst sagt für `sin`/`cos` nur 2⁻¹¹ zu).
        let limit = 1e-4f64.to_degrees() + 1e-3 * alpha.abs();
        assert!(
            err <= limit,
            "{name} (same_sense {same_sense}) at uv {uv}: GPU angle {}, CPU {alpha} (error {err:e})",
            got[3]
        );
        if *name == "cylinder" {
            assert_color(
                [got[0], got[1], got[2]],
                RED_1,
                COLOR_TOL,
                "cylinder along the direction is dark red",
            );
        }
    }
}
