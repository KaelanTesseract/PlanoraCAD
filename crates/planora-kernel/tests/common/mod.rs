//! Gemeinsame Hilfen der Krümmungstests: Prüfflächen, 6 × 6-Raster und ein von
//! `from_derivatives` unabhängiger Bezug aus zentralen Differenzen von `Surface::point`.
#![allow(dead_code)]

use planora_kernel::Surface;
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DMat3, DVec3, Frame, PI, TAU};

/// Schräger Rahmen mit Ursprung ≠ 0 für die analytischen Flächen.
pub fn oblique_frame() -> Frame {
    let m = DMat3::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    Frame {
        origin: DVec3::new(3.0, -2.0, 5.0),
        x: m * DVec3::X,
        y: m * DVec3::Y,
        z: m * DVec3::Z,
    }
}

/// Parameterbereich `(u0, u1, v0, v1)`.
pub type Range = (f64, f64, f64, f64);

/// 6 × 6 Punkte bei `(i + 0.5) / 6` des Bereichs.
pub fn grid(r: Range) -> Vec<(f64, f64)> {
    let at = |a: f64, b: f64, i: usize| a + (b - a) * (i as f64 + 0.5) / 6.0;
    (0..6)
        .flat_map(|i| (0..6).map(move |j| (i, j)))
        .map(|(i, j)| (at(r.0, r.1, i), at(r.2, r.3, j)))
        .collect()
}

/// Eine Prüffläche mit Bereich.
pub struct Case {
    pub name: &'static str,
    pub surface: Surface,
    pub range: Range,
}

pub const PLANE_R: Range = (-3.0, 4.0, -2.0, 5.0);
pub const CYL_RADIUS: f64 = 3.0;
pub const CYL_R: Range = (0.0, TAU, -2.0, 5.0);
pub const CONE_RADIUS: f64 = 2.0;
/// Genau darstellbar, damit die Spitze bei `v = -8` genau `ρ = 0` ergibt.
pub const CONE_SLOPE: f64 = 0.25;
pub const CONE_R: Range = (0.0, TAU, -6.0, 8.0);
pub const SPHERE_RADIUS: f64 = 7.0;
pub const SPHERE_R: Range = (0.0, TAU, -PI / 2.0, PI / 2.0);
pub const TORUS_MAJOR: f64 = 20.0;
pub const TORUS_MINOR: f64 = 5.0;
pub const TORUS_R: Range = (0.0, TAU, -PI, PI);

pub fn plane() -> Surface {
    Surface::Plane {
        frame: oblique_frame(),
    }
}

pub fn cylinder() -> Surface {
    Surface::Cylinder {
        frame: oblique_frame(),
        radius: CYL_RADIUS,
    }
}

pub fn cone() -> Surface {
    Surface::Cone {
        frame: oblique_frame(),
        radius: CONE_RADIUS,
        slope: CONE_SLOPE,
    }
}

pub fn sphere() -> Surface {
    Surface::Sphere {
        frame: oblique_frame(),
        radius: SPHERE_RADIUS,
    }
}

pub fn torus() -> Surface {
    Surface::Torus {
        frame: oblique_frame(),
        major: TORUS_MAJOR,
        minor: TORUS_MINOR,
    }
}

/// NURBS-Kugel r um `center` (rational, doppelte Knoten, periodisch in u): Drehfläche eines
/// Halbkreises um die Achse durch `center` in Richtung `z`.
pub fn nurbs_sphere_surface(center: DVec3, r: f64) -> Surface {
    let half = NurbsCurve::elliptic_arc(
        center,
        DVec3::new(0.0, 0.0, -r),
        DVec3::new(r, 0.0, 0.0),
        0.0,
        PI,
    )
    .expect("half circle");
    let ns = NurbsSurface::revolve(&half, center, DVec3::Z, 0.0, TAU).expect("NURBS sphere");
    Surface::nurbs(ns, true, false).expect("NURBS sphere surface")
}

/// NURBS-Zylinder (rational) um die Achse durch `center` in Richtung `z`.
pub fn nurbs_cylinder_surface(center: DVec3, r: f64, h: f64) -> Surface {
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![
            center + DVec3::new(r, 0.0, 0.0),
            center + DVec3::new(r, 0.0, h),
        ],
        vec![1.0; 2],
    )
    .expect("line");
    let ns = NurbsSurface::revolve(&line, center, DVec3::Z, 0.0, TAU).expect("NURBS cylinder");
    Surface::nurbs(ns, true, false).expect("NURBS cylinder surface")
}

/// Nichtrationale bikubische Fläche mit dreifachem Innenknoten in u (Knoten nicht bei 0).
pub fn bicubic_triple_knot() -> Surface {
    let ku = vec![0.5, 0.5, 0.5, 0.5, 1.5, 1.5, 1.5, 2.5, 2.5, 2.5, 2.5];
    let kv = vec![-1.0, -1.0, -1.0, -1.0, 1.0, 1.0, 1.0, 1.0];
    let (nu, nv) = (7, 4);
    let mut control = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let (x, y) = (i as f64, j as f64);
            control.push(DVec3::new(
                10.0 + 1.3 * x,
                -4.0 + 1.1 * y + 0.2 * x,
                -7.0 + 0.8 * (x * 0.9).sin() * (y * 1.1).cos() + 0.15 * x * y,
            ));
        }
    }
    let ns = NurbsSurface::new(3, 3, ku, kv, nu, nv, control, vec![1.0; nu * nv])
        .expect("bicubic surface");
    Surface::nurbs(ns, false, false).expect("bicubic face")
}

/// Parameter `v` mit `point(u, v).z == z` auf der NURBS-Kugel (Halbierung; `z` steigt mit `v`
/// oder fällt, beides geht).
pub fn nurbs_sphere_v_at_height(s: &Surface, u: f64, z: f64) -> f64 {
    let Surface::Nurbs(d) = s else {
        panic!("NURBS surface expected");
    };
    let (_, (mut a, mut b)) = d.surface().domain();
    let rising = s.point(u, b).z > s.point(u, a).z;
    for _ in 0..80 {
        let m = 0.5 * (a + b);
        if (s.point(u, m).z < z) == rising {
            a = m;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

/// Bereich einer NURBS-Fläche.
pub fn nurbs_range(s: &Surface) -> Range {
    let Surface::Nurbs(d) = s else {
        panic!("NURBS surface expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    (u0, u1, v0, v1)
}

/// Alle Prüfflächen mit 6 × 6-Rastern (NURBS-Kugel nur bis |Breite| ≤ 1.2, Pole ausgenommen;
/// deshalb dort Punkte statt Bereich).
pub type Points = Vec<(f64, f64)>;

pub fn all_points() -> Vec<(&'static str, Surface, Points)> {
    let center = DVec3::new(3.0, -2.0, 5.0);
    let nsphere = nurbs_sphere_surface(center, 10.0);
    let sphere_pts = {
        let (u0, u1, _, _) = nurbs_range(&nsphere);
        (0..6)
            .flat_map(|i| (0..6).map(move |j| (i, j)))
            .map(|(i, j)| {
                let u = u0 + (u1 - u0) * (i as f64 + 0.5) / 6.0;
                let lat = -1.2 + 2.4 * (j as f64 + 0.5) / 6.0;
                let v = nurbs_sphere_v_at_height(&nsphere, u, center.z + 10.0 * f64::sin(lat));
                (u, v)
            })
            .collect()
    };
    let ncyl = nurbs_cylinder_surface(center, 3.0, 5.0);
    let cyl_pts = grid(nurbs_range(&ncyl));
    let bicubic = bicubic_triple_knot();
    let bi_pts = grid(nurbs_range(&bicubic));
    vec![
        ("plane", plane(), grid(PLANE_R)),
        ("cylinder", cylinder(), grid(CYL_R)),
        ("cone", cone(), grid(CONE_R)),
        ("sphere", sphere(), grid(SPHERE_R)),
        ("torus", torus(), grid(TORUS_R)),
        ("nurbs sphere", nsphere, sphere_pts),
        ("nurbs cylinder", ncyl, cyl_pts),
        ("bicubic", bicubic, bi_pts),
    ]
}

/// Ableitungen `(S_u, S_v, S_uu, S_uv, S_vv)` aus zentralen Differenzen 4. Ordnung von
/// `Surface::point` (Schritt `h`). Unabhängig von `planora_math::NurbsSurface::derivs`.
pub fn fd_derivs(s: &Surface, u: f64, v: f64) -> (DVec3, DVec3, DVec3, DVec3, DVec3) {
    let h = 1e-3;
    let p = |i: i32, j: i32| s.point(u + i as f64 * h, v + j as f64 * h);
    // Erste Ableitung: (f(-2) - 8 f(-1) + 8 f(1) - f(2)) / 12h.
    let d1 = [(-2, 1.0), (-1, -8.0), (1, 8.0), (2, -1.0)];
    // Zweite Ableitung: (-f(-2) + 16 f(-1) - 30 f(0) + 16 f(1) - f(2)) / 12h².
    let d2 = [(-2, -1.0), (-1, 16.0), (0, -30.0), (1, 16.0), (2, -1.0)];
    let su = d1.iter().fold(DVec3::ZERO, |a, &(i, c)| a + p(i, 0) * c) / (12.0 * h);
    let sv = d1.iter().fold(DVec3::ZERO, |a, &(j, c)| a + p(0, j) * c) / (12.0 * h);
    let suu = d2.iter().fold(DVec3::ZERO, |a, &(i, c)| a + p(i, 0) * c) / (12.0 * h * h);
    let svv = d2.iter().fold(DVec3::ZERO, |a, &(j, c)| a + p(0, j) * c) / (12.0 * h * h);
    let mut suv = DVec3::ZERO;
    for &(i, ci) in &d1 {
        for &(j, cj) in &d1 {
            suv += p(i, j) * (ci * cj);
        }
    }
    (su, sv, suu, suv / (144.0 * h * h), svv)
}

/// Grundformen `(E, F, G, L, M, N)` und Normale aus den Differenzen (`L = -S_uu·n`).
fn fd_forms(s: &Surface, u: f64, v: f64) -> ([f64; 6], DVec3, DVec3, DVec3) {
    let (su, sv, suu, suv, svv) = fd_derivs(s, u, v);
    let n = su.cross(sv).normalize();
    let f = [
        su.dot(su),
        su.dot(sv),
        sv.dot(sv),
        -suu.dot(n),
        -suv.dot(n),
        -svv.dot(n),
    ];
    (f, n, su, sv)
}

/// Hauptkrümmungen `(k1, k2)` aus Differenzen: `K = (LN − M²)/(EG − F²)`,
/// `H = (EN − 2FM + GL)/(2(EG − F²))`, `k = H ± sqrt(H² − K)`.
pub fn fd_principal(s: &Surface, u: f64, v: f64) -> (f64, f64) {
    let ([e, f, g, l, m, n], _, _, _) = fd_forms(s, u, v);
    let det = e * g - f * f;
    let k = (l * n - m * m) / det;
    let h = (e * n - 2.0 * f * m + g * l) / (2.0 * det);
    let r = (h * h - k).max(0.0).sqrt();
    (h + r, h - r)
}

/// Normalkrümmung `II(d, d) / I(d, d)` in Richtung des Tangentialvektors `d` (Welt), aus
/// Differenzen von `Surface::point`.
pub fn fd_normal_curvature(s: &Surface, u: f64, v: f64, d: DVec3) -> f64 {
    let ([e, f, g, l, m, n], _, su, sv) = fd_forms(s, u, v);
    // d = a·S_u + b·S_v (kleinste Quadrate, d liegt in der Tangentialebene).
    let det = e * g - f * f;
    let (du, dv) = (d.dot(su), d.dot(sv));
    let a = (g * du - f * dv) / det;
    let b = (e * dv - f * du) / det;
    (a * a * l + 2.0 * a * b * m + b * b * n) / (a * a * e + 2.0 * a * b * f + b * b * g)
}

// ---- TP 10 Zweig 2 (Z-10h-1): Spindeltorus-Körper ----------------------------------------------
// Drehkörper in der XZ-Profilebene (`DVec2(x = Abstand zur Achse, y = Höhe)`), große Achse 10,
// kleiner Radius 15 (Spindeltorus). Der Pol liegt bei `cos v = −10/15`.

/// Parameter `v` des Pols: `acos(−major/minor)`.
pub fn spindle_pole_v() -> f64 {
    (-10.0f64 / 15.0).acos()
}

/// Höhe des Pols über der Mittelebene: `15·sin(pv)`.
pub fn spindle_pole_h() -> f64 {
    15.0 * spindle_pole_v().sin()
}

/// Profil des Apfels: Bogen um `(10, 0)` über außen von `(0, −h)` nach `(0, h)`; beide Enden
/// auf der Achse.
pub fn apple_profile() -> planora_kernel::ProfileLoop {
    let h = spindle_pole_h();
    planora_kernel::ProfileLoop {
        start: planora_math::DVec2::new(0.0, -h),
        segments: vec![planora_kernel::Segment::Arc {
            center: planora_math::DVec2::new(10.0, 0.0),
            sweep: 2.0 * spindle_pole_v(),
        }],
    }
}

/// Profil der halben Spindel: Boden `(0,0) → (25,0)`, Bogen bis `(0, h)`; nur das Bogenende auf
/// der Achse (der Fall aus Z-10h-1).
pub fn half_spindle_profile() -> planora_kernel::ProfileLoop {
    planora_kernel::ProfileLoop {
        start: planora_math::DVec2::ZERO,
        segments: vec![
            planora_kernel::Segment::Line {
                to: planora_math::DVec2::new(25.0, 0.0),
            },
            planora_kernel::Segment::Arc {
                center: planora_math::DVec2::new(10.0, 0.0),
                sweep: spindle_pole_v(),
            },
        ],
    }
}

/// Profil des Hornrings (`major = minor = 10`): Boden `(0,0) → (20,0)`, Halbkreis zurück auf
/// die Achse.
pub fn horn_profile() -> planora_kernel::ProfileLoop {
    planora_kernel::ProfileLoop {
        start: planora_math::DVec2::ZERO,
        segments: vec![
            planora_kernel::Segment::Line {
                to: planora_math::DVec2::new(20.0, 0.0),
            },
            planora_kernel::Segment::Arc {
                center: planora_math::DVec2::new(10.0, 0.0),
                sweep: PI,
            },
        ],
    }
}

/// Profil der Zitrone: Bogen um `(−10, 0)` (Radius 15), bauchig nach außen, von `(0, −h)` nach
/// `(0, h)`.
pub fn lemon_profile() -> planora_kernel::ProfileLoop {
    let h = spindle_pole_h();
    planora_kernel::ProfileLoop {
        start: planora_math::DVec2::new(0.0, -h),
        segments: vec![planora_kernel::Segment::Arc {
            center: planora_math::DVec2::new(-10.0, 0.0),
            sweep: 2.0 * h.atan2(10.0),
        }],
    }
}

fn revolved_profile(
    p: &planora_kernel::ProfileLoop,
) -> Result<planora_kernel::Solid, planora_kernel::KernelError> {
    use planora_kernel::Kernel;
    planora_kernel::AnalyticKernel::default().revolve(p, &Frame::WORLD)
}

/// Apfel: beide Profilenden auf der Achse, eine Torusfläche mit Pol an beiden Spitzen.
pub fn apple() -> planora_kernel::Solid {
    revolved_profile(&apple_profile()).expect("apple")
}

/// Halbe Spindel: nur ein Ende auf der Achse (Z-10h-1).
pub fn half_spindle() -> planora_kernel::Solid {
    revolved_profile(&half_spindle_profile()).expect("half_spindle")
}

/// Hornring (`major = minor`).
pub fn horn() -> planora_kernel::Solid {
    revolved_profile(&horn_profile()).expect("horn")
}

/// Zitrone; `None` und der Fehler, wenn `revolve` sie ablehnt (siehe `spindle_torus.rs`).
pub fn lemon() -> Option<planora_kernel::Solid> {
    revolved_profile(&lemon_profile()).ok()
}

/// Fehler von `revolve` für die Zitrone (für den Test, der genau das festhält).
pub fn lemon_result() -> Result<planora_kernel::Solid, planora_kernel::KernelError> {
    revolved_profile(&lemon_profile())
}
