//! Zebra Task 5: Genauigkeit der Flächenauswertung auf der GPU. Eine Compute-Probe
//! (`probe_normals.wgsl` hinter `SURFACE_EVAL_WGSL`) rechnet dieselbe Normale wie der
//! Analyse-Shader; verglichen wird mit der Normale des Kernels in `f64`.
//!
//! Läuft nur mit Grafikkarte; ohne Adapter scheitert der Test, außer `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{gpu, k, nurbs_sphere_solid, opts, run_compute, storage_entry};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use planora_kernel::{Kernel, Solid, Surface};
use planora_math::nurbs::NurbsSurface;
use planora_math::{DMat3, DMat4, DVec2, DVec3, Frame};
use planora_mesh::tessellate;
use planora_render::analysis::{
    AnalysisBody, AnalysisData, AnalysisLimits, FACE_MESH, FACE_NURBS, GpuFace, SURFACE_EVAL_WGSL,
    UV_MARGIN, build_analysis, gpu_face,
};
use planora_render::{Highlight, Palette};
use std::collections::BTreeSet;

const PROBE_NORMALS_WGSL: &str = include_str!("probe_normals.wgsl");

/// Höchster zulässiger Winkel zwischen GPU- und Kernel-Normale (rad).
const MAX_ANGLE: f64 = 1e-4;

/// Eine Anfrage an die Probe (Layout wie `struct Query` in `probe_normals.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Query {
    face: u32,
    newton: u32,
    uv: [f32; 2],
    world: [f32; 4],
    fallback: [f32; 4],
}

/// Flächentabelle samt Steuerpunkten und Knoten, wie sie der Shader bekommt.
#[derive(Default)]
struct Table {
    faces: Vec<GpuFace>,
    controls: Vec<[f32; 4]>,
    knots: Vec<f32>,
}

impl Table {
    fn from_analysis(data: &AnalysisData) -> Table {
        Table {
            faces: data.faces.clone(),
            controls: data.controls.clone(),
            knots: data.knots.clone(),
        }
    }

    /// Hängt eine Zeile für `surface` an; `bounds` in Kernel-Parametern.
    fn push(&mut self, surface: &Surface, same_sense: bool, bounds: (DVec2, DVec2)) -> u32 {
        let shift = shift(surface);
        let face = gpu_face(
            surface,
            same_sense,
            (bounds.0 - shift, bounds.1 - shift),
            &AnalysisLimits::default(),
            &mut self.controls,
            &mut self.knots,
        );
        self.faces.push(face);
        (self.faces.len() - 1) as u32
    }
}

/// Verschiebung der Parameter auf der GPU (erster Knoten je Richtung bei NURBS).
fn shift(surface: &Surface) -> DVec2 {
    match surface {
        Surface::Nurbs(d) => DVec2::new(
            d.surface().knots_u().knots()[0],
            d.surface().knots_v().knots()[0],
        ),
        _ => DVec2::ZERO,
    }
}

fn f4(v: DVec3) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, 0.0]
}

fn query(face: u32, newton: bool, uv: DVec2, world: DVec3, fallback: DVec3) -> Query {
    Query {
        face,
        newton: newton as u32,
        uv: [uv.x as f32, uv.y as f32],
        world: f4(world),
        fallback: f4(fallback),
    }
}

/// Normalen der Probe für `queries` über der Tabelle `table`; `None` ohne Grafikkarte.
fn probe(table: &Table, queries: &[Query]) -> Option<Vec<DVec3>> {
    let (_adapter, device, queue) = gpu()?;
    let source = format!("{SURFACE_EVAL_WGSL}\n{PROBE_NORMALS_WGSL}");
    let group0 = [storage_entry(0, true), storage_entry(1, false)];
    let group1 = [
        storage_entry(1, true),
        storage_entry(2, true),
        storage_entry(3, true),
    ];
    let layout: [&[wgpu::BindGroupLayoutEntry]; 2] = [&group0, &group1];
    let inputs0: [&[u8]; 2] = [bytemuck::cast_slice(queries), &[]];
    let inputs1: [&[u8]; 3] = [
        bytemuck::cast_slice(&table.faces),
        bytemuck::cast_slice(&table.controls),
        bytemuck::cast_slice(&table.knots),
    ];
    let out = run_compute(
        &device,
        &queue,
        &source,
        "cs_normals",
        &layout,
        &[&inputs0, &inputs1],
        queries.len(),
    );
    Some(
        out.iter()
            .map(|v| DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64))
            .collect(),
    )
}

/// Winkel zwischen `a` und `b` (rad), auch für kleine Winkel genau; NaN bleibt NaN.
fn angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

fn sign(same_sense: bool) -> f64 {
    if same_sense { 1.0 } else { -1.0 }
}

/// Schräger Rahmen mit Ursprung ≠ 0 für die analytischen Flächen.
fn oblique_frame() -> Frame {
    let m = DMat3::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    Frame {
        origin: DVec3::new(3.0, -2.0, 5.0),
        x: m * DVec3::X,
        y: m * DVec3::Y,
        z: m * DVec3::Z,
    }
}

fn oblique_matrix() -> DMat4 {
    let f = oblique_frame();
    DMat4::from_cols(
        f.x.extend(0.0),
        f.y.extend(0.0),
        f.z.extend(0.0),
        f.origin.extend(1.0),
    )
}

/// NURBS-Kugel r um den Ursprung (rational, doppelte Knoten, periodisch in u), mit `m` bewegt.
fn nurbs_sphere_surface(r: f64, m: &DMat4) -> Surface {
    let solid = k()
        .transform(&nurbs_sphere_solid(r), m)
        .expect("moved NURBS sphere");
    let (_, face) = solid.faces.iter().next().expect("sphere face");
    face.surface.clone()
}

/// Nichtrationale bikubische Fläche mit dreifachem Innenknoten in u (Knoten nicht bei 0).
fn bicubic_triple_knot() -> Surface {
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

/// Parameter `v` mit `point(u, v).z == z` auf der NURBS-Kugel (Halbierung, `z` steigt mit `v`
/// oder fällt; beides geht).
fn nurbs_sphere_v_at_height(s: &Surface, u: f64, z: f64) -> f64 {
    let Surface::Nurbs(d) = s else {
        panic!("NURBS sphere expected");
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

/// Eine Prüffläche: Kernel-Fläche und Bereich der 7 × 7 Proben im Inneren.
struct Case {
    name: &'static str,
    surface: Surface,
    lo: DVec2,
    hi: DVec2,
}

impl Case {
    /// 7 × 7 Parameter, gleichmäßig im Inneren von `[lo, hi]` (Kernel-Parameter).
    fn samples(&self) -> Vec<DVec2> {
        let mut out = Vec::new();
        for i in 1..=7 {
            for j in 1..=7 {
                let t = DVec2::new(i as f64 / 8.0, j as f64 / 8.0);
                out.push(self.lo + (self.hi - self.lo) * t);
            }
        }
        out
    }
}

fn cases() -> Vec<Case> {
    let frame = oblique_frame();
    let tau = std::f64::consts::TAU;
    let mut out = vec![
        Case {
            name: "plane",
            surface: Surface::Plane { frame },
            lo: DVec2::new(-4.0, -3.0),
            hi: DVec2::new(4.0, 5.0),
        },
        Case {
            name: "cylinder",
            surface: Surface::Cylinder { frame, radius: 2.0 },
            lo: DVec2::new(0.0, -2.0),
            hi: DVec2::new(tau, 3.0),
        },
        Case {
            name: "cone",
            surface: Surface::Cone {
                frame,
                radius: 2.0,
                slope: 0.3,
            },
            lo: DVec2::new(0.0, -1.0),
            hi: DVec2::new(tau, 3.0),
        },
        Case {
            name: "sphere",
            surface: Surface::Sphere { frame, radius: 3.0 },
            lo: DVec2::new(0.0, -1.5),
            hi: DVec2::new(tau, 1.5),
        },
        Case {
            name: "torus",
            surface: Surface::Torus {
                frame,
                major: 5.0,
                minor: 1.5,
            },
            lo: DVec2::new(0.0, 0.0),
            hi: DVec2::new(tau, tau),
        },
    ];
    // NURBS-Kugel r = 10 im schrägen Rahmen (Ursprung ≠ 0); Breite |φ| ≤ 1,5.
    let sphere = nurbs_sphere_surface(10.0, &oblique_matrix());
    let Surface::Nurbs(d) = &sphere else {
        panic!("NURBS sphere expected");
    };
    let ((u0, u1), _) = d.surface().domain();
    // Die Breite gilt entlang der Kugelachse; die Halbierung sucht deshalb an der unbewegten
    // Kugel (gleiche Parameter), deren Achse die Welt-z-Achse ist.
    let plain = nurbs_sphere_surface(10.0, &DMat4::IDENTITY);
    let lat = 10.0 * 1.5f64.sin();
    let va = nurbs_sphere_v_at_height(&plain, u0, -lat);
    let vb = nurbs_sphere_v_at_height(&plain, u0, lat);
    out.push(Case {
        name: "nurbs sphere",
        surface: sphere,
        lo: DVec2::new(u0, va.min(vb)),
        hi: DVec2::new(u1, va.max(vb)),
    });
    let bicubic = bicubic_triple_knot();
    let Surface::Nurbs(d) = &bicubic else {
        panic!("NURBS surface expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    out.push(Case {
        name: "bicubic triple knot",
        surface: bicubic,
        lo: DVec2::new(u0, v0),
        hi: DVec2::new(u1, v1),
    });
    out
}

/// Probenpunkte aller Prüfflächen, je `same_sense` wahr und falsch: (Name, Sinn, Kernel-uv).
type Sample = (&'static str, bool, DVec2, DVec3);

/// Baut Tabelle und Anfragen (mit Newton, `world` = exakter Punkt) für alle Prüfflächen.
fn exact_queries(cases: &[Case]) -> (Table, Vec<Query>, Vec<Sample>) {
    let mut table = Table::default();
    let mut queries = Vec::new();
    let mut samples = Vec::new();
    for case in cases {
        for same_sense in [true, false] {
            let row = table.push(&case.surface, same_sense, (case.lo, case.hi));
            let shift = shift(&case.surface);
            for uv in case.samples() {
                let natural = case.surface.normal(uv.x, uv.y);
                let world = case.surface.point(uv.x, uv.y);
                // Rückfall = Gegenrichtung: ein falscher Rückfall fiele sofort auf.
                let expected = natural * sign(same_sense);
                queries.push(query(row, true, uv - shift, world, -expected));
                samples.push((case.name, same_sense, uv, natural));
            }
        }
    }
    (table, queries, samples)
}

#[test]
fn exact_normals_match_kernel_on_all_kinds() {
    let cases = cases();
    let (table, queries, samples) = exact_queries(&cases);
    assert!(
        table.faces.iter().filter(|f| f.kind == FACE_NURBS).count() == 4,
        "both NURBS cases must reach the GPU as NURBS rows"
    );
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    let mut worst: Vec<(&str, bool, f64, DVec2)> = Vec::new();
    for ((name, same_sense, uv, natural), n) in samples.iter().zip(&normals) {
        let err = angle(*n, *natural * sign(*same_sense));
        match worst
            .iter_mut()
            .find(|w| w.0 == *name && w.1 == *same_sense)
        {
            Some(w) if err.is_nan() || err > w.2 => *w = (name, *same_sense, err, *uv),
            Some(_) => {}
            None => worst.push((name, *same_sense, err, *uv)),
        }
    }
    for (name, same_sense, err, uv) in &worst {
        assert!(
            *err < MAX_ANGLE,
            "{name} (same_sense {same_sense}): angle {err:e} rad at uv {uv} (all: {worst:?})"
        );
    }
}

#[test]
fn reversed_faces_flip_the_normal() {
    let cases = cases();
    let (table, queries, samples) = exact_queries(&cases);
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    for ((name, same_sense, uv, natural), n) in samples.iter().zip(&normals) {
        if *same_sense {
            continue;
        }
        let d = n.normalize().dot(*natural);
        assert!(
            d < -0.9999,
            "{name}: reversed face must flip the normal, dot {d} at uv {uv}"
        );
    }
}

#[test]
fn degenerate_point_uses_fallback() {
    let sphere = nurbs_sphere_surface(10.0, &DMat4::IDENTITY);
    let Surface::Nurbs(d) = &sphere else {
        panic!("NURBS sphere expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let mut table = Table::default();
    let row = table.push(&sphere, true, (DVec2::new(u0, v0), DVec2::new(u1, v1)));
    assert_eq!(table.faces[row as usize].kind, FACE_NURBS);
    let fallback = DVec3::new(0.0, 0.6, 0.8);
    let shift = shift(&sphere);
    let mut queries = Vec::new();
    for v in [v0, v1] {
        for u in [u0, 0.5 * (u0 + u1), u0 + 0.3 * (u1 - u0)] {
            let uv = DVec2::new(u, v);
            let world = sphere.point(u, v);
            for newton in [false, true] {
                queries.push(query(row, newton, uv - shift, world, fallback));
            }
        }
    }
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    for (q, n) in queries.iter().zip(&normals) {
        assert!(
            (*n - fallback).abs().max_element() <= 1e-6,
            "pole must use the fallback: got {n} for {q:?}"
        );
    }
}

#[test]
fn mesh_face_uses_fallback() {
    let table = Table {
        faces: vec![GpuFace {
            kind: FACE_MESH,
            sign: -1.0,
            uv_max: [1.0, 1.0],
            ..GpuFace::zeroed()
        }],
        ..Table::default()
    };
    let fallback = DVec3::new(0.0, 0.6, 0.8);
    let queries: Vec<Query> = [false, true]
        .iter()
        .map(|&newton| {
            query(
                0,
                newton,
                DVec2::new(0.5, 0.5),
                DVec3::new(1.0, 2.0, 3.0),
                fallback,
            )
        })
        .collect();
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    for n in normals {
        assert!(
            (n - fallback).abs().max_element() <= 1e-6,
            "mesh face must use the fallback: got {n}"
        );
    }
}

/// Lage einer Kante zu einer entarteten Stelle der Fläche (Pol, Kegelspitze: `∂P/∂u = 0`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Near {
    /// Ein Endpunkt liegt auf der entarteten Stelle.
    PoleFan,
    /// Ein Endpunkt ist Nachbar eines Punkts auf der entarteten Stelle (erster Ring).
    PoleRing,
}

/// Kanten, an denen **ein** Newton-Schritt die Schranke [`MAX_ANGLE`] nachweislich nicht
/// erreicht (Spec: ein Schritt je Pixel). Nachweis im Test: auch ein exakter Schritt in `f64`
/// bleibt dort über der Schranke. `measured` = größter gemessener GPU-Fehler; geprüft wird
/// `err < measured · 1,5`. Offener Punkt für Task 10 (`offene-punkte.md`).
///
/// Begründung: An einem Pol (Kugel, NURBS-Kugel) oder einer Kegelspitze gehört ein Netzpunkt
/// zu allen `u`; sein `u` im Netz ist willkürlich. Das interpolierte `u` einer Kante dorthin
/// weicht um bis zu einen halben Fächerwinkel ab (die NURBS-Vernetzung teilt sich den Polpunkt
/// mit `u` = Bereichsanfang, dort um bis zu π). Im ersten Ring daneben ändert sich der
/// Ringradius von Netzpunkt zu Netzpunkt um den Faktor 2, die Diagonalen haben einen ebenso
/// großen `u`-Fehler. Der Gauß-Newton-Schritt drückt den Fehler nur auf sein Quadrat; bei der
/// Kugel bleibt in `v` etwa `½ · sin v · cos v · Δu²`.
struct OneStepLimit {
    body: &'static str,
    near: Near,
    measured: f64,
}

const ONE_STEP_LIMITS: [OneStepLimit; 4] = [
    OneStepLimit {
        body: "sphere r=10",
        near: Near::PoleFan,
        measured: 4.72e-4,
    },
    OneStepLimit {
        body: "sphere r=10",
        near: Near::PoleRing,
        measured: 1.60e-4,
    },
    OneStepLimit {
        body: "cone",
        near: Near::PoleFan,
        measured: 5.38e-4,
    },
    OneStepLimit {
        body: "nurbs sphere r=10",
        near: Near::PoleFan,
        measured: 4.65e-2,
    },
];

/// Eine Sehnenmitte eines echten Netzes: Zeile der Flächentabelle, interpoliertes uv (GPU,
/// verschoben), Sehnenmitte in Welt, Bezugsnormale des Kernels (`project` → `normal · sign`)
/// und Fehler eines exakten Newton-Schritts in `f64`.
struct ChordMid {
    row: u32,
    uv: DVec2,
    world: DVec3,
    fallback: DVec3,
    reference: DVec3,
    near: Option<Near>,
    exact_step_error: f64,
}

/// Erste Ableitungen der Kernel-Fläche bei `uv` (Zentraldifferenz in `f64`).
fn tangents(s: &Surface, uv: DVec2) -> (DVec3, DVec3) {
    let h = 1e-6;
    let su = (s.point(uv.x + h, uv.y) - s.point(uv.x - h, uv.y)) / (2.0 * h);
    let sv = (s.point(uv.x, uv.y + h) - s.point(uv.x, uv.y - h)) / (2.0 * h);
    (su, sv)
}

/// Entartete Stelle (`∂P/∂u` oder `∂P/∂v` verschwindet gegenüber der anderen Ableitung).
fn is_singular(s: &Surface, uv: DVec2) -> bool {
    let (su, sv) = tangents(s, uv);
    su.length().min(sv.length()) < 1e-6 * su.length().max(sv.length())
}

/// Ein exakter Newton-Schritt in `f64` wie `newton_uv` im Shader (gleiche Regeln: Ebene ohne
/// Schritt, Ergebnis nur im erweiterten Bereich `[lo, hi]`). Nur Nachweis für die Ausnahmen.
fn exact_step(s: &Surface, uv: DVec2, world: DVec3, lo: DVec2, hi: DVec2) -> DVec2 {
    if matches!(s, Surface::Plane { .. }) {
        return uv;
    }
    let (su, sv) = tangents(s, uv);
    let d = world - s.point(uv.x, uv.y);
    let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = a * c - b * b;
    let r = DVec2::new(su.dot(d), sv.dot(d));
    let next = uv + DVec2::new(c * r.x - b * r.y, a * r.y - b * r.x) / det;
    let margin = UV_MARGIN as f64 * (hi - lo);
    let (lo, hi) = (lo - margin, hi + margin);
    if det.is_nan()
        || det <= 0.0
        || !next.is_finite()
        || next.cmplt(lo).any()
        || next.cmpgt(hi).any()
    {
        return uv;
    }
    next
}

/// Alle Kantenmitten aller Dreiecke des Körpers (ohne doppelte Kanten).
fn chord_midpoints(solid: &Solid) -> (Table, Vec<ChordMid>) {
    let mesh = tessellate(solid, &opts(0.05)).expect("tessellation");
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(solid),
            slot: 0,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    assert_eq!(data.faces.len(), mesh.face_ranges.len());
    let p = |v: [f32; 3]| DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64);
    let f2 = |v: [f32; 2]| DVec2::new(v[0] as f64, v[1] as f64);
    let mut mids = Vec::new();
    for (row, range) in mesh.face_ranges.iter().enumerate() {
        let face = &solid.faces[range.face];
        let surface = &face.surface;
        let gpu = &data.faces[row];
        let shift = shift(surface);
        let (lo, hi) = (f2(gpu.uv_min) + shift, f2(gpu.uv_max) + shift);
        let kernel_uv = |i: u32| f2(data.vertices[i as usize].uv) + shift;
        let first = range.first_index as usize;
        let tris = &data.indices[first..first + range.index_count as usize];
        let mut edges = BTreeSet::new();
        for t in tris.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                edges.insert((a.min(b), a.max(b)));
            }
        }
        let singular: BTreeSet<u32> = edges
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .filter(|&i| is_singular(surface, kernel_uv(i)))
            .collect();
        let ring: BTreeSet<u32> = edges
            .iter()
            .filter_map(
                |&(a, b)| match (singular.contains(&a), singular.contains(&b)) {
                    (true, false) => Some(b),
                    (false, true) => Some(a),
                    _ => None,
                },
            )
            .collect();
        for (a, b) in edges {
            let (va, vb) = (&data.vertices[a as usize], &data.vertices[b as usize]);
            let world = 0.5 * (p(va.position) + p(vb.position));
            let (pu, pv) = surface.project(world);
            let reference = surface.normal(pu, pv) * sign(face.same_sense);
            let uv = 0.5 * (f2(va.uv) + f2(vb.uv));
            let step = exact_step(surface, uv + shift, world, lo, hi);
            let exact = surface.normal(step.x, step.y) * sign(face.same_sense);
            let near = if singular.contains(&a) || singular.contains(&b) {
                Some(Near::PoleFan)
            } else if ring.contains(&a) || ring.contains(&b) {
                Some(Near::PoleRing)
            } else {
                None
            };
            mids.push(ChordMid {
                row: row as u32,
                uv,
                world,
                fallback: (p(va.normal) + p(vb.normal)).normalize(),
                reference,
                near,
                exact_step_error: angle(exact, reference),
            });
        }
    }
    (Table::from_analysis(&data), mids)
}

/// Winkelfehler der Probe je Kantenmitte, mit oder ohne Newton-Schritt.
fn chord_errors(table: &Table, mids: &[ChordMid], newton: bool) -> Option<Vec<f64>> {
    let queries: Vec<Query> = mids
        .iter()
        .map(|m| query(m.row, newton, m.uv, m.world, m.fallback))
        .collect();
    let normals = probe(table, &queries)?;
    Some(
        normals
            .iter()
            .zip(mids)
            .map(|(n, m)| angle(*n, m.reference))
            .collect(),
    )
}

#[test]
fn newton_step_removes_chord_error() {
    let bodies: [(&str, Solid); 3] = [
        ("sphere r=10", k().make_sphere(10.0).expect("sphere")),
        ("cone", k().make_cone(4.0, 6.0).expect("cone")),
        ("nurbs sphere r=10", nurbs_sphere_solid(10.0)),
    ];
    for (name, solid) in &bodies {
        let (table, mids) = chord_midpoints(solid);
        assert!(!mids.is_empty(), "{name}: mesh has edges");
        let Some(with) = chord_errors(&table, &mids, true) else {
            return;
        };
        let Some(without) = chord_errors(&table, &mids, false) else {
            return;
        };
        // Alle Kanten: unter der Schranke oder in der benannten Ausnahmeliste.
        let mut used = vec![false; ONE_STEP_LIMITS.len()];
        for (m, &err) in mids.iter().zip(&with) {
            if err < MAX_ANGLE {
                continue;
            }
            let Some(index) = ONE_STEP_LIMITS
                .iter()
                .position(|l| l.body == *name && Some(l.near) == m.near)
            else {
                panic!(
                    "{name}: Newton leaves {err:e} rad at {} (uv {}, {:?}), not an exception",
                    m.world, m.uv, m.near
                );
            };
            let limit = &ONE_STEP_LIMITS[index];
            assert!(
                m.exact_step_error >= MAX_ANGLE,
                "{name}: an exact f64 step reaches {:e} rad at {}, so the GPU must too \
                 (got {err:e})",
                m.exact_step_error,
                m.world
            );
            assert!(
                err < limit.measured * 1.5,
                "{name}: {:?} edge at {} leaves {err:e} rad, measured {:e}",
                limit.near,
                m.world,
                limit.measured
            );
            used[index] = true;
        }
        for (limit, used) in ONE_STEP_LIMITS.iter().zip(&used) {
            assert!(
                limit.body != *name || *used,
                "{name}: exception {:?} no longer needed, remove it",
                limit.near
            );
        }
        let worst_raw = without.iter().copied().fold(0.0, f64::max);
        assert!(
            worst_raw > MAX_ANGLE,
            "{name}: without Newton the chord error must show ({worst_raw:e} rad)"
        );
    }
}
