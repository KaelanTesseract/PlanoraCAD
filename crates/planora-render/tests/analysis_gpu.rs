//! Zebra Task 5: Genauigkeit der Flächenauswertung auf der GPU. Eine Compute-Probe
//! (`probe_normals.wgsl` hinter `SURFACE_EVAL_WGSL`) rechnet dieselbe Normale wie der
//! Analyse-Shader; verglichen wird mit der Normale des Kernels in `f64`.
//!
//! Läuft nur mit Grafikkarte; ohne Adapter scheitert der Test, außer `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{
    gpu, gpu_lock, k, nurbs_sphere_solid, opts, run_compute, storage_entry, torus_solid,
};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use planora_kernel::{Curvature, Kernel, ProfileLoop, Segment, Solid, Surface};
use planora_math::nurbs::NurbsSurface;
use planora_math::{DMat3, DMat4, DVec2, DVec3, Frame};
use planora_mesh::tessellate;
use planora_render::analysis::{
    ANALYSIS_PARAMS_WGSL, AnalysisBody, AnalysisData, AnalysisLimits, AnalysisParams,
    CURVATURE_GREY, CURVATURE_PALETTE, CURVATURE_WGSL, CurvatureLook, CurvatureMode, FACE_MESH,
    FACE_NURBS, GpuFace, NEWTON_STEPS, SURFACE_EVAL_WGSL, SURFACE_STUB_WGSL, build_analysis,
    exact_from, exact_normals_supported, gpu_face,
};
use planora_render::gpu::{GpuScene, analysis_layout_entries};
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
    let source = format!("{ANALYSIS_PARAMS_WGSL}\n{SURFACE_EVAL_WGSL}\n{PROBE_NORMALS_WGSL}");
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
            name: "elliptic cylinder",
            surface: Surface::EllipticCylinder {
                frame,
                major: 2.0,
                minor: 0.5,
            },
            lo: DVec2::new(0.0, -2.0),
            hi: DVec2::new(tau, 3.0),
        },
        Case {
            name: "elliptic cone",
            surface: Surface::EllipticCone {
                frame,
                radius: 2.0,
                slope: 0.3,
                ratio: 0.4,
            },
            lo: DVec2::new(0.0, -1.0),
            hi: DVec2::new(tau, 3.0),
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

/// TP 10 Paket 3 Task 6 (P3-4): Grad 9 × 3 (höchster Grad des Kernels, rational) kommt als
/// NURBS-Zeile auf die Grafikkarte; die Normale des Shaders gleicht der des Kernels auf 1e-4.
#[test]
fn degree_nine_nurbs_normal_matches_kernel() {
    let surface = analysis_common::degree_nine_surface();
    let mut table = Table::default();
    let row = table.push(&surface, true, (DVec2::ZERO, DVec2::ONE));
    assert_eq!(table.faces[row as usize].kind, FACE_NURBS);
    assert_eq!(table.faces[row as usize].nurbs_dims[..2], [9, 3]);
    let steps = [0.0, 0.07, 0.31, 0.5, 0.77, 1.0];
    let mut uvs = Vec::new();
    let mut queries = Vec::new();
    for &u in &steps {
        for &v in &steps {
            let uv = DVec2::new(u, v);
            let world = surface.point(u, v);
            uvs.push(uv);
            queries.push(query(row, false, uv, world, DVec3::Z));
        }
    }
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    for (uv, n) in uvs.iter().zip(&normals) {
        let want = surface.normal(uv.x, uv.y);
        let err = angle(*n, want);
        assert!(
            err < MAX_ANGLE,
            "angle {err:e} rad at uv {uv}: {n} vs {want}"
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

/// TP 10 Paket 3 Task 5: Am NURBS-Pol nimmt der Shader die Grenz-Normale (Achse), nicht die
/// übergebene Netznormale.
#[test]
fn degenerate_point_uses_limit_normal() {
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
        // Pol bei z = ±10: nach außen ±z.
        let axis = DVec3::Z * f64::from(q.world[2]).signum();
        assert!(
            angle(*n, axis) <= 1e-3,
            "pole must use the limit normal: got {n} for {q:?}"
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

/// Kegelstumpf (Radius 4 unten, 2 oben, Höhe 6): Kegelmantel ohne Spitze, die Mantellinie in
/// einem Stück, der Radius ändert sich über ein Dreieck um den Faktor 2.
fn cone_frustum() -> Solid {
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(4.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(2.0, 6.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 6.0),
            },
        ],
    };
    k().revolve(&chain, &Frame::WORLD).expect("cone frustum")
}

/// Eine Sehnenmitte eines echten Netzes: Zeile der Flächentabelle, interpoliertes uv (GPU,
/// verschoben), Sehnenmitte in Welt, Bezugsnormale des Kernels (`project` → `normal · sign`).
struct ChordMid {
    row: u32,
    uv: DVec2,
    world: DVec3,
    fallback: DVec3,
    reference: DVec3,
    /// Krümmung des Kernels am selben Punkt (wie `Face::curvature`).
    curvature: Curvature,
}

/// Alle Kantenmitten aller Dreiecke des Körpers (ohne doppelte Kanten), aus dem Analyse-Netz
/// (mit den Kopien an Polen und Kegelspitzen, wie es der Shader bekommt).
fn chord_midpoints(solid: &Solid) -> (Table, Vec<ChordMid>) {
    let mesh = tessellate(solid, &opts(0.05)).expect("tessellation");
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(solid),
            slot: 0,
            curvature: None,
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
        let first = range.first_index as usize;
        let tris = &data.indices[first..first + range.index_count as usize];
        let mut edges = BTreeSet::new();
        for t in tris.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                edges.insert((a.min(b), a.max(b)));
            }
        }
        for (a, b) in edges {
            let (va, vb) = (&data.vertices[a as usize], &data.vertices[b as usize]);
            let world = 0.5 * (p(va.position) + p(vb.position));
            let (pu, pv) = face.surface.project(world);
            mids.push(ChordMid {
                row: row as u32,
                uv: 0.5 * (f2(va.uv) + f2(vb.uv)),
                world,
                fallback: (p(va.normal) + p(vb.normal)).normalize(),
                reference: face.surface.normal(pu, pv) * sign(face.same_sense),
                curvature: face.curvature(pu, pv),
            });
        }
    }
    (Table::from_analysis(&data), mids)
}

/// Winkelfehler der Probe je Kantenmitte, mit den Newton-Schritten des Shaders oder ohne.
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

/// Größter Fehler (NaN zählt als größter) und seine Stelle.
fn worst(errors: &[f64]) -> (usize, f64) {
    errors
        .iter()
        .copied()
        .enumerate()
        .fold(
            (0, 0.0),
            |acc, (i, e)| {
                if e.is_nan() || e > acc.1 { (i, e) } else { acc }
            },
        )
}

/// Spec: an Sehnenmitten (Mitten aller Dreieckskanten des echten Netzes) weicht die Normale nach
/// den Newton-Schritten um weniger als 1e-4 rad von der exakten Normale am nächsten Flächenpunkt
/// ab; ohne Schritte nicht. Alle Kanten, keine Ausnahme (auch Pol- und Spitzenfächer).
#[test]
fn newton_steps_remove_chord_error() {
    assert_eq!(NEWTON_STEPS, 2);
    let squeeze = DVec3::new(1.0, 0.4, 1.0);
    let post = k().make_cylinder(4.0, 6.0).expect("cylinder");
    let oval_cylinder = post.scaled(DVec3::ZERO, squeeze).expect("scaled");
    let oval_cone = cone_frustum().scaled(DVec3::ZERO, squeeze).expect("scaled");
    let bodies: [(&str, Solid); 6] = [
        ("elliptic cylinder", oval_cylinder),
        ("elliptic cone frustum", oval_cone),
        ("sphere r=10", k().make_sphere(10.0).expect("sphere")),
        ("cone", k().make_cone(4.0, 6.0).expect("cone")),
        ("cone frustum", cone_frustum()),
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
        let (i, err) = worst(&with);
        assert!(
            err < MAX_ANGLE,
            "{name}: Newton leaves {err:e} rad at {} (uv {}, {} edges)",
            mids[i].world,
            mids[i].uv,
            mids.len()
        );
        let (_, raw) = worst(&without);
        assert!(
            raw > MAX_ANGLE,
            "{name}: without Newton the chord error must show ({raw:e} rad)"
        );
    }
}

/// Zebra Task 7: die Wahl der Analyse-Pipeline liest die bewilligten Grenzen des Geräts und die
/// Downlevel-Fähigkeiten des Adapters.
#[test]
fn exact_from_uses_device_limits_and_downlevel_flags() {
    let Some((adapter, device, _queue)) = gpu() else {
        return;
    };
    let exact = exact_from(&adapter, &device);
    assert_eq!(
        exact,
        exact_normals_supported(
            device.limits().max_storage_buffers_per_shader_stage,
            adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE),
        )
    );
    // DX12 und Vulkan können Speicherpuffer im Fragment-Shader.
    #[cfg(windows)]
    assert!(exact, "Windows adapters must support exact normals");
}

/// Zebra Task 7: beide Varianten der Analyse-Pipeline (genau und mit Netznormale) entstehen auf
/// dieser Grafikkarte ohne Prüffehler. Entformung Task 6: beide mit den Tiefenkarten der
/// Zugänglichkeit in den Bindungen 4 und 5.
#[test]
fn analysis_pipeline_builds_on_this_adapter() {
    let Some((adapter, device, _queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    for exact in [exact_from(&adapter, &device), false] {
        let bindings: Vec<u32> = analysis_layout_entries(exact)
            .iter()
            .map(|e| e.binding)
            .collect();
        let expected: &[u32] = if exact {
            &[0, 1, 2, 3, 4, 5]
        } else {
            &[0, 4, 5, 6]
        };
        assert_eq!(bindings, expected, "exact = {exact}");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let scene = GpuScene::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb, exact);
        let error = pollster::block_on(scope.pop());
        assert!(error.is_none(), "exact = {exact}: {error:?}");
        drop(scene);
    }
}

// Krümmung Task 5: Krümmung je Pixel auf der GPU gegen `Face::curvature` des Kernels.

const PROBE_CURVATURE_WGSL: &str = include_str!("probe_curvature.wgsl");

/// Anfrage an die Krümmungsprobe (Layout wie `struct CurvQuery` in `probe_curvature.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CurvQuery {
    face: u32,
    newton: u32,
    uv: [f32; 2],
    world: [f32; 4],
}

fn curv_query(face: u32, newton: bool, uv: DVec2, world: DVec3) -> CurvQuery {
    CurvQuery {
        face,
        newton: newton as u32,
        uv: [uv.x as f32, uv.y as f32],
        world: f4(world),
    }
}

/// Antwort der Probe: `[k1, k2, gauss, gültig]`.
#[derive(Clone, Copy, Debug)]
struct CurvAnswer {
    k1: f64,
    k2: f64,
    gauss: f64,
    valid: bool,
}

/// Krümmungen der Probe hinter dem Flächenmodul `surface` (genau oder Ersatz); `None` ohne
/// Grafikkarte.
fn probe_curvature_with(
    surface: &str,
    table: &Table,
    queries: &[CurvQuery],
) -> Option<Vec<CurvAnswer>> {
    let (_adapter, device, queue) = gpu()?;
    let source =
        format!("{ANALYSIS_PARAMS_WGSL}\n{surface}\n{CURVATURE_WGSL}\n{PROBE_CURVATURE_WGSL}");
    let group0 = [storage_entry(0, true), storage_entry(1, false)];
    let group1 = [
        storage_entry(1, true),
        storage_entry(2, true),
        storage_entry(3, true),
    ];
    let inputs0: [&[u8]; 2] = [bytemuck::cast_slice(queries), &[]];
    let inputs1: [&[u8]; 3] = [
        bytemuck::cast_slice(&table.faces),
        bytemuck::cast_slice(&table.controls),
        bytemuck::cast_slice(&table.knots),
    ];
    let out = if surface == SURFACE_STUB_WGSL {
        let layout: [&[wgpu::BindGroupLayoutEntry]; 1] = [&group0];
        run_compute(
            &device,
            &queue,
            &source,
            "cs_curvature",
            &layout,
            &[&inputs0],
            queries.len(),
        )
    } else {
        let layout: [&[wgpu::BindGroupLayoutEntry]; 2] = [&group0, &group1];
        run_compute(
            &device,
            &queue,
            &source,
            "cs_curvature",
            &layout,
            &[&inputs0, &inputs1],
            queries.len(),
        )
    };
    Some(
        out.iter()
            .map(|v| CurvAnswer {
                k1: v[0] as f64,
                k2: v[1] as f64,
                gauss: v[2] as f64,
                valid: v[3] == 1.0,
            })
            .collect(),
    )
}

fn probe_curvature(table: &Table, queries: &[CurvQuery]) -> Option<Vec<CurvAnswer>> {
    probe_curvature_with(SURFACE_EVAL_WGSL, table, queries)
}

/// Bezug wie `Face::curvature`: Krümmung der Fläche, bei `same_sense == false` umgedreht.
fn reference(surface: &Surface, same_sense: bool, uv: DVec2) -> Curvature {
    let c = surface.curvature(uv.x, uv.y);
    if same_sense { c } else { c.flipped() }
}

/// Schranken GPU gegen Kernel (Global Constraints): `k1`, `k2` relativ 1e-3, Gauß 2e-3, je
/// bezogen auf `max(|k1|, |k2|)` am Punkt.
const K_TOL: f64 = 1e-3;
const GAUSS_TOL: f64 = 2e-3;

/// Abweichung der Antwort `a` vom Bezug `r` in Vielfachen der Schranke (≤ 1 heißt innerhalb);
/// ungültige Antworten und NaN ergeben unendlich. Eben (`max|k| == 0`): nur exakt 0 zählt.
fn curvature_error(a: &CurvAnswer, r: &Curvature) -> f64 {
    if !a.valid || !r.is_finite() {
        return f64::INFINITY;
    }
    let m = r.max_abs();
    if m == 0.0 {
        let exact = a.k1 == 0.0 && a.k2 == 0.0 && a.gauss == 0.0;
        return if exact { 0.0 } else { f64::INFINITY };
    }
    let e = ((a.k1 - r.k1).abs() / (K_TOL * m))
        .max((a.k2 - r.k2).abs() / (K_TOL * m))
        .max((a.gauss - r.gauss).abs() / (GAUSS_TOL * m * m));
    if e.is_nan() { f64::INFINITY } else { e }
}

/// Eine Prüffläche der Krümmung: Bereich und Rasteranteile je Richtung (in `[0, 1]`).
struct CurvCase {
    name: &'static str,
    surface: Surface,
    lo: DVec2,
    hi: DVec2,
    steps: Vec<f64>,
}

impl CurvCase {
    fn samples(&self) -> Vec<DVec2> {
        let mut out = Vec::new();
        for &a in &self.steps {
            for &b in &self.steps {
                out.push(self.lo + (self.hi - self.lo) * DVec2::new(a, b));
            }
        }
        out
    }
}

/// 9 Werte von 0 bis 1 (Bereichsränder eingeschlossen).
fn closed_steps() -> Vec<f64> {
    (0..=8).map(|i| i as f64 / 8.0).collect()
}

fn curvature_cases() -> Vec<CurvCase> {
    let frame = oblique_frame();
    let tau = std::f64::consts::TAU;
    let pi = std::f64::consts::PI;
    let mut out = vec![
        CurvCase {
            name: "plane",
            surface: Surface::Plane { frame },
            lo: DVec2::new(-4.0, -3.0),
            hi: DVec2::new(4.0, 5.0),
            steps: closed_steps(),
        },
        CurvCase {
            name: "elliptic cylinder",
            surface: Surface::EllipticCylinder {
                frame,
                major: 2.0,
                minor: 0.5,
            },
            lo: DVec2::new(0.0, -2.0),
            hi: DVec2::new(tau, 3.0),
            steps: closed_steps(),
        },
        CurvCase {
            name: "elliptic cone",
            surface: Surface::EllipticCone {
                frame,
                radius: 2.0,
                slope: 0.3,
                ratio: 0.4,
            },
            lo: DVec2::new(0.0, -1.0),
            hi: DVec2::new(tau, 3.0),
            steps: closed_steps(),
        },
        CurvCase {
            name: "cylinder",
            surface: Surface::Cylinder { frame, radius: 2.0 },
            lo: DVec2::new(0.0, -2.0),
            hi: DVec2::new(tau, 3.0),
            steps: closed_steps(),
        },
        CurvCase {
            name: "cone",
            surface: Surface::Cone {
                frame,
                radius: 2.0,
                slope: 0.3,
            },
            lo: DVec2::new(0.0, -1.0),
            hi: DVec2::new(tau, 3.0),
            steps: closed_steps(),
        },
        CurvCase {
            name: "sphere",
            surface: Surface::Sphere { frame, radius: 3.0 },
            lo: DVec2::new(0.0, -1.5),
            hi: DVec2::new(tau, 1.5),
            steps: closed_steps(),
        },
        CurvCase {
            name: "torus",
            surface: Surface::Torus {
                frame,
                major: 20.0,
                minor: 5.0,
            },
            lo: DVec2::new(-pi, -pi),
            hi: DVec2::new(pi, pi),
            steps: closed_steps(),
        },
    ];
    // Rationale NURBS-Kugel r = 10 im schrägen Rahmen, Breite |φ| ≤ 1,2 (Halbierung an der
    // unbewegten Kugel wie in `cases`).
    let sphere = nurbs_sphere_surface(10.0, &oblique_matrix());
    let Surface::Nurbs(d) = &sphere else {
        panic!("NURBS sphere expected");
    };
    let ((u0, u1), _) = d.surface().domain();
    let plain = nurbs_sphere_surface(10.0, &DMat4::IDENTITY);
    let lat = 10.0 * 1.2f64.sin();
    let va = nurbs_sphere_v_at_height(&plain, u0, -lat);
    let vb = nurbs_sphere_v_at_height(&plain, u0, lat);
    out.push(CurvCase {
        name: "nurbs sphere",
        surface: sphere,
        lo: DVec2::new(u0, va.min(vb)),
        hi: DVec2::new(u1, va.max(vb)),
        steps: closed_steps(),
    });
    // Bikubisch mit dreifachem Innenknoten: Raster bei (i + 0,5)/6, trifft den Knoten (Mitte
    // des Bereichs) nicht.
    let bicubic = bicubic_triple_knot();
    let Surface::Nurbs(d) = &bicubic else {
        panic!("NURBS surface expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    out.push(CurvCase {
        name: "bicubic triple knot",
        surface: bicubic,
        lo: DVec2::new(u0, v0),
        hi: DVec2::new(u1, v1),
        steps: (0..6).map(|i| (i as f64 + 0.5) / 6.0).collect(),
    });
    out
}

/// Größte Abweichung je Fläche und Sinn aus `errors` (Name, Sinn, Fehler, uv).
fn worst_per_case(
    rows: &[(&'static str, bool, DVec2)],
    errors: &[f64],
) -> Vec<(&'static str, bool, f64, DVec2)> {
    let mut worst: Vec<(&'static str, bool, f64, DVec2)> = Vec::new();
    for ((name, same_sense, uv), &err) in rows.iter().zip(errors) {
        match worst
            .iter_mut()
            .find(|w| w.0 == *name && w.1 == *same_sense)
        {
            Some(w) if err > w.2 => *w = (name, *same_sense, err, *uv),
            Some(_) => {}
            None => worst.push((name, *same_sense, err, *uv)),
        }
    }
    worst
}

#[test]
fn exact_curvature_matches_kernel_on_all_kinds() {
    let cases = curvature_cases();
    let mut table = Table::default();
    let mut queries = Vec::new();
    let mut rows = Vec::new();
    let mut refs = Vec::new();
    for case in &cases {
        for same_sense in [true, false] {
            let row = table.push(&case.surface, same_sense, (case.lo, case.hi));
            let shift = shift(&case.surface);
            for uv in case.samples() {
                queries.push(curv_query(row, false, uv - shift, DVec3::ZERO));
                rows.push((case.name, same_sense, uv));
                refs.push(reference(&case.surface, same_sense, uv));
            }
        }
    }
    assert_eq!(
        table.faces.iter().filter(|f| f.kind == FACE_NURBS).count(),
        4,
        "both NURBS cases must reach the GPU as NURBS rows"
    );
    let Some(answers) = probe_curvature(&table, &queries) else {
        return;
    };
    let errors: Vec<f64> = answers
        .iter()
        .zip(&refs)
        .map(|(a, r)| curvature_error(a, r))
        .collect();
    let worst = worst_per_case(&rows, &errors);
    for (name, same_sense, err, uv) in &worst {
        assert!(
            *err <= 1.0,
            "{name} (same_sense {same_sense}): error {err:.3} x bound at uv {uv} (all: {worst:?})"
        );
    }
}

/// Vorzeichen und Reihenfolge festgenagelt (Review Focus 1).
#[test]
fn curvature_signs_are_pinned() {
    let frame = oblique_frame();
    let sphere = Surface::Sphere { frame, radius: 3.0 };
    let torus = Surface::Torus {
        frame,
        major: 20.0,
        minor: 5.0,
    };
    let cylinder = Surface::Cylinder { frame, radius: 2.0 };
    let pi = std::f64::consts::PI;
    let mut table = Table::default();
    let bounds = (DVec2::new(-pi, -pi), DVec2::new(pi, pi));
    let sphere_out = table.push(&sphere, true, bounds);
    let sphere_in = table.push(&sphere, false, bounds);
    let torus_out = table.push(&torus, true, bounds);
    let cyl_out = table.push(&cylinder, true, bounds);
    let cyl_in = table.push(&cylinder, false, bounds);
    let at = |row, uv: DVec2| curv_query(row, false, uv, DVec3::ZERO);
    let queries = [
        at(sphere_out, DVec2::new(0.3, 0.2)),
        at(sphere_in, DVec2::new(0.3, 0.2)),
        at(torus_out, DVec2::new(0.4, pi)),
        at(cyl_out, DVec2::new(0.5, 1.0)),
        at(cyl_in, DVec2::new(0.5, 1.0)),
    ];
    let Some(a) = probe_curvature(&table, &queries) else {
        return;
    };
    assert!(a.iter().all(|x| x.valid), "all points are valid: {a:?}");
    let close = |x: f64, want: f64| (x - want).abs() <= K_TOL * want.abs();
    assert!(a[0].k1 > 0.0 && a[0].k2 > 0.0, "sphere outward: {:?}", a[0]);
    assert!(a[1].k1 < 0.0 && a[1].k2 < 0.0, "sphere sign -1: {:?}", a[1]);
    // Torus innen (v = π): Rohr 1/5 konvex, Umfang cos π/(20 − 5) = −1/15 konkav.
    let t = a[2];
    assert!(
        t.k1 > 0.0 && 0.0 > t.k2 && t.gauss < 0.0,
        "torus v = pi: {t:?}"
    );
    assert!(
        close(t.k1, 0.2) && close(t.k2, -1.0 / 15.0),
        "torus v = pi: k1 = 1/5, k2 = -1/15, got {t:?}"
    );
    let c = a[3];
    assert!(
        close(c.k1, 0.5) && c.k2 == 0.0 && c.gauss == 0.0,
        "cylinder outward: k1 = 1/2, k2 = 0, got {c:?}"
    );
    let c = a[4];
    assert!(
        c.k1 == 0.0 && close(c.k2, -0.5) && c.gauss == 0.0,
        "cylinder sign -1: k1 = 0, k2 = -1/2, got {c:?}"
    );
}

/// Analytische Kugel am Pol und knapp daneben: geschlossene Formel, gültig (Review Focus 2).
#[test]
fn analytic_sphere_pole_is_valid() {
    let r = 3.0;
    let sphere = Surface::Sphere {
        frame: oblique_frame(),
        radius: r,
    };
    let half = std::f64::consts::FRAC_PI_2;
    let mut table = Table::default();
    let row = table.push(
        &sphere,
        true,
        (DVec2::new(0.0, -half), DVec2::new(1.0, half)),
    );
    let mut queries = Vec::new();
    for v in [half, -half, half - 1e-4, -(half - 1e-4)] {
        for newton in [false, true] {
            let uv = DVec2::new(0.7, v);
            queries.push(curv_query(row, newton, uv, sphere.point(uv.x, uv.y)));
        }
    }
    let Some(answers) = probe_curvature(&table, &queries) else {
        return;
    };
    for (q, a) in queries.iter().zip(&answers) {
        let ok = |k: f64| (k - 1.0 / r).abs() <= K_TOL / r;
        assert!(
            a.valid && ok(a.k1) && ok(a.k2),
            "sphere pole must be valid with k = 1/r: {a:?} for {q:?}"
        );
    }
}

/// NURBS-Pol, Kegelspitze, Netzzeile und Index hinter der Tabelle sind ungültig; knapp neben
/// der Spitze gilt die Krümmung wieder (Review Focus 2, Preflight F3).
#[test]
fn degenerate_points_are_invalid() {
    let sphere = nurbs_sphere_surface(10.0, &DMat4::IDENTITY);
    let Surface::Nurbs(d) = &sphere else {
        panic!("NURBS sphere expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    // Steigung 0,5 ist exakt darstellbar: Spitze genau bei v = −4.
    let cone = Surface::Cone {
        frame: oblique_frame(),
        radius: 2.0,
        slope: 0.5,
    };
    let mut table = Table::default();
    let nurbs = table.push(&sphere, true, (DVec2::new(u0, v0), DVec2::new(u1, v1)));
    assert_eq!(table.faces[nurbs as usize].kind, FACE_NURBS);
    let cone_row = table.push(&cone, true, (DVec2::new(0.0, -4.0), DVec2::new(1.0, 0.0)));
    table.faces.push(GpuFace {
        kind: FACE_MESH,
        sign: 1.0,
        uv_max: [1.0, 1.0],
        ..GpuFace::zeroed()
    });
    let mesh_row = (table.faces.len() - 1) as u32;
    let shift = shift(&sphere);
    // NURBS-Pol: seit TP 10 Paket 3 Task 5 der Grenzwert 1/R (gültig, wie der Kernel).
    let mut poles = Vec::new();
    for v in [v0, v1] {
        for u in [u0, 0.5 * (u0 + u1), u0 + 0.3 * (u1 - u0)] {
            assert!(
                reference(&sphere, true, DVec2::new(u, v)).is_finite(),
                "kernel: NURBS pole has a limit"
            );
            let world = sphere.point(u, v);
            for newton in [false, true] {
                poles.push(curv_query(nurbs, newton, DVec2::new(u, v) - shift, world));
            }
        }
    }
    let mut invalid = Vec::new();
    // Genau an der Spitze (ρ = 0) und knapp daneben unter der Schwelle (ρ = 1e-6 ≤ APEX_RATIO ·
    // 2; in f32 nicht 0, ein Test „ρ == 0“ fiele hier durch).
    let apexes = [DVec2::new(0.3, -4.0), DVec2::new(0.3, -4.0 + 2e-6)];
    for apex in apexes {
        assert!(!reference(&cone, true, apex).is_finite(), "kernel: apex");
    }
    for newton in [false, true] {
        for apex in apexes {
            invalid.push(curv_query(
                cone_row,
                newton,
                apex,
                cone.point(apex.x, apex.y),
            ));
        }
        invalid.push(curv_query(mesh_row, newton, DVec2::splat(0.5), DVec3::ONE));
        invalid.push(curv_query(
            table.faces.len() as u32,
            newton,
            DVec2::splat(0.5),
            DVec3::ONE,
        ));
    }
    let Some(answers) = probe_curvature(&table, &poles) else {
        return;
    };
    for (q, a) in poles.iter().zip(&answers) {
        assert!(
            a.valid && (a.k1.abs() - 0.1).abs() <= 1e-3 && (a.k2.abs() - 0.1).abs() <= 1e-3,
            "NURBS pole must use the limit 1/R: {a:?} for {q:?}"
        );
    }
    let beside = DVec2::new(0.3, -4.0 + 1e-3);
    let valid = [curv_query(cone_row, false, beside, DVec3::ZERO)];
    let Some(answers) = probe_curvature(&table, &invalid) else {
        return;
    };
    for (q, a) in invalid.iter().zip(&answers) {
        assert!(
            !a.valid,
            "degenerate point must be invalid: {a:?} for {q:?}"
        );
    }
    let Some(answers) = probe_curvature(&table, &valid) else {
        return;
    };
    let r = reference(&cone, true, beside);
    let err = curvature_error(&answers[0], &r);
    assert!(
        err <= 1.0,
        "beside the apex: {:?} vs {r:?} ({err:.3} x bound)",
        answers[0]
    );
}

/// An Kantenmitten echter Netze (Torus mit v über [0, 2π], NURBS-Kugel) bringen die
/// Newton-Schritte die Krümmung auf den nächsten Flächenpunkt (Schranke wie oben).
#[test]
fn newton_reaches_the_true_point() {
    let bodies: [(&str, Solid); 2] = [
        ("torus 20/5", torus_solid(20.0, 5.0)),
        ("nurbs sphere r=10", nurbs_sphere_solid(10.0)),
    ];
    for (name, solid) in &bodies {
        let (table, mids) = chord_midpoints(solid);
        assert!(!mids.is_empty(), "{name}: mesh has edges");
        let queries: Vec<CurvQuery> = mids
            .iter()
            .map(|m| curv_query(m.row, true, m.uv, m.world))
            .collect();
        let Some(answers) = probe_curvature(&table, &queries) else {
            return;
        };
        let errors: Vec<f64> = answers
            .iter()
            .zip(&mids)
            .map(|(a, m)| curvature_error(a, &m.curvature))
            .collect();
        let (i, err) = worst(&errors);
        assert!(
            err <= 1.0,
            "{name}: {err:.3} x bound at {} (uv {}): {:?} vs {:?}",
            mids[i].world,
            mids[i].uv,
            answers[i],
            mids[i].curvature
        );
    }
}

/// TP 10 Paket 3 Task 5: Im Ersatzmodul kommen die interpolierten Hauptkrümmungen der Ecken in
/// `uv` an; eine Ecke ohne Wert (`VERTEX_INVALID_K` = 1e30) macht das Pixel ungültig (grau).
#[test]
fn stub_curvature_reads_vertex_values() {
    let world = DVec3::new(1.0, 2.0, 3.0);
    let valid = [(0.2, 0.0), (0.25, -0.1), (0.0, 0.0)];
    // Ecke ohne Wert allein und zu 1 % beigemischt.
    let invalid = [(1e30, 1e30), (0.01 * 1e30 + 0.99 * 0.2, 0.01 * 1e30)];
    let queries: Vec<CurvQuery> = valid
        .iter()
        .chain(&invalid)
        .enumerate()
        .map(|(i, &(k1, k2))| curv_query(0, i % 2 == 1, DVec2::new(k1, k2), world))
        .collect();
    let Some(answers) = probe_curvature_with(SURFACE_STUB_WGSL, &Table::default(), &queries) else {
        return;
    };
    for (&(k1, k2), a) in valid.iter().zip(&answers) {
        assert!(a.valid, "stub curvature must be valid: {a:?}");
        assert!(
            (a.k1 - k1).abs() <= 1e-6 && (a.k2 - k2).abs() <= 1e-6,
            "{a:?}"
        );
        assert!((a.gauss - k1 * k2).abs() <= 1e-6, "{a:?}");
    }
    for a in &answers[valid.len()..] {
        assert!(!a.valid, "vertex without value must be invalid: {a:?}");
    }
}

/// TP 10 Paket 3 Task 10 (P3-14): Auf dem exakten Weg liest eine Netzkörper-Zeile
/// (`FACE_MESH`, `a = MESH_VERTEX_CURVATURE`) die diskreten Hauptkrümmungen aus `uv`, genau wie
/// das Ersatzmodul; eine Ecke ohne Wert macht das Pixel grau. Eine Rückfall-Zeile über den
/// Grenzen (`a = 0`) bleibt ungültig.
#[test]
fn mesh_row_reads_vertex_curvature() {
    use planora_render::analysis::{MESH_VERTEX_CURVATURE, VERTEX_INVALID_K};
    let world = DVec3::new(1.0, 2.0, 3.0);
    let mut table = Table::default();
    for a in [MESH_VERTEX_CURVATURE, 0.0] {
        table.faces.push(GpuFace {
            kind: FACE_MESH,
            sign: 1.0,
            a,
            ..GpuFace::zeroed()
        });
    }
    let big = f64::from(VERTEX_INVALID_K);
    let valid = [(0.2, 0.0), (0.25, -0.1), (0.0, 0.0)];
    let invalid = [(big, big), (0.01 * big + 0.99 * 0.2, 0.01 * big)];
    let mut queries = Vec::new();
    for row in [0, 1] {
        for (i, &(k1, k2)) in valid.iter().chain(&invalid).enumerate() {
            queries.push(curv_query(row, i % 2 == 1, DVec2::new(k1, k2), world));
        }
    }
    let Some(exact) = probe_curvature_with(SURFACE_EVAL_WGSL, &table, &queries) else {
        return;
    };
    let stub = probe_curvature_with(SURFACE_STUB_WGSL, &Table::default(), &queries[..5]).unwrap();
    let n = valid.len() + invalid.len();
    for (i, (a, s)) in exact[..n].iter().zip(&stub).enumerate() {
        assert_eq!(a.valid, s.valid, "query {i}: {a:?} vs stub {s:?}");
        if i < valid.len() {
            let (k1, k2) = valid[i];
            assert!(a.valid, "{a:?}");
            assert!(
                (a.k1 - k1).abs() <= 1e-6 && (a.k2 - k2).abs() <= 1e-6,
                "{a:?}"
            );
            assert!((a.gauss - k1 * k2).abs() <= 1e-6, "{a:?}");
        }
    }
    for a in &exact[n..] {
        assert!(!a.valid, "fallback mesh row stays grey: {a:?}");
    }
}

// Krümmung Task 6 (Pre-flight F12): hohe Qualität der Krümmung über `curvature_pixel`.

/// Anfrage an `cs_curvature_pixel` (Layout wie `struct PixelQuery` in `probe_curvature.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PixelQuery {
    face: u32,
    _pad: u32,
    uv: [f32; 2],
    uv_dx: [f32; 2],
    uv_dy: [f32; 2],
    world: [f32; 4],
    w_dx: [f32; 4],
    w_dy: [f32; 4],
}

/// Pixelfarben über `curvature_pixel` hinter `SURFACE_EVAL_WGSL`; `None` ohne Grafikkarte.
fn probe_pixels(
    table: &Table,
    params: &[AnalysisParams],
    pixels: &[PixelQuery],
) -> Option<Vec<DVec3>> {
    let (_adapter, device, queue) = gpu()?;
    let source = format!(
        "{ANALYSIS_PARAMS_WGSL}\n{SURFACE_EVAL_WGSL}\n{CURVATURE_WGSL}\n{PROBE_CURVATURE_WGSL}"
    );
    let group0 = [
        storage_entry(1, false),
        storage_entry(2, true),
        storage_entry(3, true),
    ];
    let group1 = [
        storage_entry(1, true),
        storage_entry(2, true),
        storage_entry(3, true),
    ];
    let inputs0: [&[u8]; 3] = [
        &[],
        bytemuck::cast_slice(params),
        bytemuck::cast_slice(pixels),
    ];
    let inputs1: [&[u8]; 3] = [
        bytemuck::cast_slice(&table.faces),
        bytemuck::cast_slice(&table.controls),
        bytemuck::cast_slice(&table.knots),
    ];
    let layout: [&[wgpu::BindGroupLayoutEntry]; 2] = [&group0, &group1];
    let out = run_compute(
        &device,
        &queue,
        &source,
        "cs_curvature_pixel",
        &layout,
        &[&inputs0, &inputs1],
        pixels.len(),
    );
    Some(
        out.iter()
            .map(|v| DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64))
            .collect(),
    )
}

/// Ampel der Hauptkrümmung in `f64` (Bezug zu `traffic` in `curvature.wgsl`).
fn traffic_f64(t: f64) -> DVec3 {
    let c = |i: usize| {
        let p = CURVATURE_PALETTE[i];
        DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
    };
    let s = t.clamp(0.0, 1.0);
    if s < 0.5 {
        c(3).lerp(c(4), 2.0 * s)
    } else {
        c(4).lerp(c(6), 2.0 * s - 1.0)
    }
}

/// Versätze der hohen Qualität (`SUBSAMPLE_OFFSETS` in `analysis_params.wgsl`).
const OFFSETS: [(f64, f64); 4] = [
    (-0.125, -0.375),
    (0.375, -0.125),
    (0.125, 0.375),
    (-0.375, 0.125),
];

/// Hohe Qualität: Mittel der Farben an den 4 Unterpunkten, verschoben über die übergebenen
/// Ableitungen je Pixel. Kegel (Mantellinie gerade, also `world` linear in `v`), Maximum der
/// Hauptkrümmung. Fall „linear“: Farbe ändert sich im Pixel fast linear, das Mittel ist die
/// Farbe der Mitte, ohne hohe Qualität ohnehin. Fall „Knick“: die Grenze `a = Grenze` liegt im
/// Pixel; das Mittel ist das der vier Farben (Bezug Kernel in `f64`), nicht die Mitte.
#[test]
fn high_quality_averages_four_offsets() {
    let surface = Surface::Cone {
        frame: oblique_frame(),
        radius: 2.0,
        slope: 0.3,
    };
    let mut table = Table::default();
    let tau = std::f64::consts::TAU;
    let row = table.push(
        &surface,
        true,
        (DVec2::new(0.0, -1.0), DVec2::new(tau, 3.0)),
    );
    let uv = DVec2::new(1.0, 1.0);
    let uv_dx = DVec2::new(0.0, 1.2);
    let uv_dy = DVec2::new(0.0, 0.5);
    let at = |o: (f64, f64)| uv + uv_dx * o.0 + uv_dy * o.1;
    let world = surface.point(uv.x, uv.y);
    let w_dx = surface.point(uv.x, uv.y + uv_dx.y) - world;
    let w_dy = surface.point(uv.x, uv.y + uv_dy.y) - world;
    let kmax = |p: DVec2| reference(&surface, true, p).max_abs();
    // Linear: t um 0,3 (grün–gelb); Knick: t = 1 bei v = 1,1 (rot darunter, geklemmt).
    let cases = [("linear", 1.4), ("kink", kmax(DVec2::new(1.0, 1.1)))];
    let pixel = PixelQuery {
        face: row,
        _pad: 0,
        uv: [uv.x as f32, uv.y as f32],
        uv_dx: [uv_dx.x as f32, uv_dx.y as f32],
        uv_dy: [uv_dy.x as f32, uv_dy.y as f32],
        world: f4(world),
        w_dx: f4(w_dx),
        w_dy: f4(w_dy),
    };
    let mut params = Vec::new();
    for &(_, limit) in &cases {
        for high_quality in [false, true] {
            params.push(AnalysisParams::curvature(&CurvatureLook {
                mode: CurvatureMode::PrincipalMax {
                    limit: limit as f32,
                },
                opacity: 1.0,
                high_quality,
            }));
        }
    }
    let pixels = vec![pixel; params.len()];
    let Some(out) = probe_pixels(&table, &params, &pixels) else {
        return;
    };
    let tol = 5e-3;
    let dist = |a: DVec3, b: DVec3| (a - b).abs().max_element();
    for (i, &(name, limit)) in cases.iter().enumerate() {
        let colour = |p: DVec2| traffic_f64(kmax(p) / limit);
        let centre = colour(uv);
        let samples: Vec<DVec3> = OFFSETS.iter().map(|&o| colour(at(o))).collect();
        let mean = samples.iter().copied().sum::<DVec3>() / 4.0;
        let (plain, high) = (out[2 * i], out[2 * i + 1]);
        assert!(
            dist(plain, centre) <= tol,
            "{name}: plain {plain} != centre {centre}"
        );
        assert!(
            dist(high, mean) <= tol,
            "{name}: high quality {high} != mean of the four samples {mean} ({samples:?})"
        );
        let spread = samples.iter().map(|&s| dist(s, centre)).fold(0.0, f64::max);
        assert!(
            spread > 1.5e-2,
            "{name}: the samples must differ from the centre ({spread})"
        );
        if name == "linear" {
            assert!(
                dist(high, centre) <= tol,
                "linear: high quality {high} != centre {centre}"
            );
        } else {
            assert!(
                dist(high, centre) > 2.0 * tol,
                "kink: high quality {high} must not be the centre {centre}"
            );
        }
    }
}

// Entformung 10g, Handtest: Eine hochgeladene Analyse muss über mehrere Bilder erhalten bleiben.
// Früher nahm `update_analysis` sie bei unveränderter Kartentextur in jedem Bild heraus und warf
// sie weg; weil der Upload-Stand gleich blieb, wurde sie nie wieder hochgeladen und keine Analyse
// färbte die Körper.

/// Ein Bild der Modellansicht mit der Analyse `draw` und sonst leerer Szene.
fn frame_with(draw: planora_render::gpu::AnalysisDraw) -> planora_render::gpu::ViewportCallback {
    planora_render::gpu::ViewportCallback {
        moved: None,
        view_proj: DMat4::IDENTITY.as_mat4().to_cols_array_2d(),
        light_dir: [0.0, 0.0, 1.0],
        eye: [0.0, 0.0, 10.0],
        scene: std::sync::Arc::new(planora_render::SceneData::default()),
        scene_version: 1,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes: Vec::new(),
        world_strokes: None,
        slice: None,
        section: None,
        overlay: Default::default(),
        analysis: Some(draw),
        style: planora_render::VisualStyle::default(),
        viewport_px: [RENDER_SIZE as f32, RENDER_SIZE as f32],
        pane: 0,
    }
}

#[test]
fn uploaded_analysis_survives_later_frames() {
    use egui_wgpu::CallbackTrait;
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        exact,
    ));
    let data = AnalysisData {
        vertices: vec![bytemuck::Zeroable::zeroed(); 3],
        indices: vec![0, 1, 2],
        bodies: vec![0],
        body_fallbacks: vec![(0, 0)],
        ..AnalysisData::default()
    };
    let draw = planora_render::gpu::AnalysisDraw {
        data: std::sync::Arc::new(data),
        geometry_version: 1,
        look_version: 1,
        params: vec![bytemuck::Zeroable::zeroed()],
        access: None,
    };
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [64, 64],
        pixels_per_point: 1.0,
    };
    let frame = frame_with(draw);
    for n in 1..=3 {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = frame.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        let scene = resources.get::<GpuScene>().expect("scene resource");
        assert!(scene.has_analysis(), "analysis lost after frame {n}");
    }
}

// 10h Task 10: Die Kartentextur der Zugänglichkeit wird freigegeben, sobald keine Karten mehr
// gezeichnet werden, und auch ohne Bild der Modellansicht (Tabwechsel, Zeichnung), wenn die App
// `release_access` ruft. Die Analyse selbst bleibt hochgeladen; mit denselben Karten entsteht die
// Textur danach neu.
#[test]
fn texture_released_without_maps() {
    use egui_wgpu::CallbackTrait;
    use planora_render::access_map::{AccessLayerInput, AccessMaps};
    use std::sync::Arc;
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        exact,
    ));
    let data = Arc::new(AnalysisData {
        vertices: vec![bytemuck::Zeroable::zeroed(); 3],
        indices: vec![0, 1, 2],
        bodies: vec![0],
        body_fallbacks: vec![(0, 0)],
        ..AnalysisData::default()
    });
    let maps = Arc::new(AccessMaps {
        key: 1,
        layers: vec![AccessLayerInput {
            direction: glam::Vec3::Z,
            positions: Arc::new(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]),
            indices: Arc::new(vec![0, 1, 2]),
        }],
    });
    let draw = |access: Option<Arc<AccessMaps>>| planora_render::gpu::AnalysisDraw {
        data: data.clone(),
        geometry_version: 1,
        look_version: 1,
        params: vec![bytemuck::Zeroable::zeroed()],
        access,
    };
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [64, 64],
        pixels_per_point: 1.0,
    };
    let paint = |resources: &mut egui_wgpu::CallbackResources, draw| {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = frame_with(draw).prepare(&device, &queue, &screen, &mut encoder, resources);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
    };
    let scene = |resources: &egui_wgpu::CallbackResources| {
        let s = resources.get::<GpuScene>().expect("scene resource");
        (s.has_access_texture(), s.has_analysis())
    };

    paint(&mut resources, draw(Some(maps.clone())));
    assert_eq!(scene(&resources), (true, true), "maps rendered");
    // Bild ohne Karten: freigeben (wie bisher).
    paint(&mut resources, draw(None));
    assert_eq!(scene(&resources), (false, true), "released without maps");
    paint(&mut resources, draw(Some(maps.clone())));
    assert_eq!(scene(&resources), (true, true), "maps rendered again");

    // Ohne Bild der Modellansicht: die App gibt frei; die Analyse bleibt.
    resources
        .get_mut::<GpuScene>()
        .expect("scene resource")
        .release_access_maps(&device, &queue);
    assert_eq!(scene(&resources), (false, true), "released on request");
    // Dieselben Karten (gleicher Schlüssel) entstehen im nächsten Bild neu.
    paint(&mut resources, draw(Some(maps)));
    assert_eq!(scene(&resources), (true, true), "same maps rendered again");
}

/// Spindel- und Horntorus: Wo `major + minor·cos v` verschwindet (Punkt auf der Achse), ist die
/// Krümmung wie an der Kegelspitze ungültig (Kernel NaN, GPU ungültig), die Pixel bekommen
/// dieselbe Farbe wie die Kegelspitze und nie `inf`/`NaN`; die Zebra-Normale bleibt endlich.
#[test]
fn spindle_torus_self_intersection_is_invalid_not_inf() {
    let tau = std::f64::consts::TAU;
    let pi = std::f64::consts::PI;
    let cone = Surface::Cone {
        frame: oblique_frame(),
        radius: 2.0,
        slope: 0.5,
    };
    let mut table = Table::default();
    let cone_row = table.push(&cone, true, (DVec2::new(0.0, -4.0), DVec2::new(1.0, 0.0)));
    let apex = DVec2::new(0.3, -4.0);
    // (Torus, Stelle auf der Achse)
    let mut degenerate = Vec::new();
    for (major, minor) in [(2.0, 3.0), (3.0, 3.0)] {
        let torus = Surface::Torus {
            frame: oblique_frame(),
            major,
            minor,
        };
        let row = table.push(&torus, true, (DVec2::new(0.0, -pi), DVec2::new(tau, pi)));
        let v = (-major / minor).acos();
        for uv in [DVec2::new(0.3, v), DVec2::new(2.0, -v)] {
            assert!(
                !reference(&torus, true, uv).is_finite(),
                "kernel: torus {major}/{minor} at {uv} is degenerate"
            );
            degenerate.push((row, torus.clone(), uv));
        }
    }
    // Krümmung: ungültig, mit und ohne Newton-Schritte.
    let mut queries = Vec::new();
    for (row, torus, uv) in &degenerate {
        for newton in [false, true] {
            queries.push(curv_query(*row, newton, *uv, torus.point(uv.x, uv.y)));
        }
    }
    let Some(answers) = probe_curvature(&table, &queries) else {
        return;
    };
    for (q, a) in queries.iter().zip(&answers) {
        assert!(!a.valid, "axis point must be invalid: {a:?} for {q:?}");
    }
    // Zebra: die Normale ist auch auf der Achse endlich.
    let fallback = DVec3::new(0.0, 0.6, 0.8);
    let normal_queries: Vec<Query> = degenerate
        .iter()
        .flat_map(|(row, torus, uv)| {
            let world = torus.point(uv.x, uv.y);
            [false, true].map(|newton| query(*row, newton, *uv, world, fallback))
        })
        .collect();
    let Some(normals) = probe(&table, &normal_queries) else {
        return;
    };
    for (q, n) in normal_queries.iter().zip(&normals) {
        assert!(
            n.is_finite() && (n.length() - 1.0).abs() < 1e-3,
            "zebra normal {n} for {q:?}"
        );
    }
    // Pixel: dieselbe Farbe wie die Kegelspitze, je Darstellung.
    let pixel = |row: u32, surface: &Surface, uv: DVec2| PixelQuery {
        face: row,
        _pad: 0,
        uv: [uv.x as f32, uv.y as f32],
        uv_dx: [0.0, 0.0],
        uv_dy: [0.0, 0.0],
        world: f4(surface.point(uv.x, uv.y)),
        w_dx: [0.0; 4],
        w_dy: [0.0; 4],
    };
    let modes = [
        CurvatureMode::PrincipalMax { limit: 0.5 },
        CurvatureMode::PrincipalMin { limit: 0.5 },
        CurvatureMode::Gauss {
            bands: false,
            factor: 1.0,
        },
        CurvatureMode::MinRadius {
            min_radius: 1.0,
            tool_radius: 2.0,
        },
    ];
    let mut params = Vec::new();
    let mut pixels = Vec::new();
    for mode in modes {
        let look = AnalysisParams::curvature(&CurvatureLook {
            mode,
            opacity: 1.0,
            high_quality: false,
        });
        params.push(look);
        pixels.push(pixel(cone_row, &cone, apex));
        for (row, torus, uv) in &degenerate {
            params.push(look);
            pixels.push(pixel(*row, torus, *uv));
        }
    }
    let Some(out) = probe_pixels(&table, &params, &pixels) else {
        return;
    };
    let per_mode = 1 + degenerate.len();
    for (m, chunk) in out.chunks(per_mode).enumerate() {
        let apex_colour = chunk[0];
        assert!(
            apex_colour.is_finite(),
            "mode {m}: apex colour {apex_colour}"
        );
        for c in &chunk[1..] {
            assert!(c.is_finite(), "mode {m}: colour {c}");
            assert!(
                (*c - apex_colour).abs().max_element() <= 1e-6,
                "mode {m}: axis pixel {c} must look like the apex {apex_colour}"
            );
        }
    }
}

// TP 10 Paket 3 Task 5 (P3-1): Grenzwert-Normale und -Krümmung an Polen.

/// Radius der NURBS-Kugel der Pol-Tests (Mitte im Ursprung, Pole auf der z-Achse).
const POLE_SPHERE_R: f64 = 5.0;

/// Pixelgröße der Pol-Tests: die Kugel füllt ein Bild von 1080 px Höhe.
const POLE_PIXEL: f64 = 2.0 * POLE_SPHERE_R / 1080.0;

/// Umkreis um den projizierten Pol (in Pixeln), in dem die Pol-Tests Pixel nehmen.
const POLE_RADIUS_PX: f64 = 2.0;

/// Ein Pixel nahe dem Pol: Zeile, interpolierte Lage wie beim Rastern (`uv`, `world`,
/// Netznormale) und die exakte nach außen zeigende Normale am nächsten Kugelpunkt.
struct PoleSample {
    row: u32,
    uv: DVec2,
    world: DVec3,
    fallback: DVec3,
    reference: DVec3,
}

/// Pixel im Umkreis von [`POLE_RADIUS_PX`] um beide Pole der NURBS-Kugel aus dem echten
/// Analyse-Netz (mit den Kopien an den Polen): je Fächerdreieck am Pol Punkte auf drei Strahlen
/// in 0, ¼, ½ und 1 mal dem Umkreis, baryzentrisch interpoliert wie beim Rastern.
fn pole_samples() -> (Table, Vec<PoleSample>) {
    let solid = nurbs_sphere_solid(POLE_SPHERE_R);
    let mesh = tessellate(&solid, &opts(0.05)).expect("tessellation");
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(&solid),
            slot: 0,
            curvature: None,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    let p = |v: [f32; 3]| DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64);
    let f2 = |v: [f32; 2]| DVec2::new(v[0] as f64, v[1] as f64);
    let copies: BTreeSet<u32> = data.vertex_copies.iter().map(|&(c, _)| c).collect();
    assert!(
        !copies.is_empty(),
        "NURBS sphere mesh must have pole copies"
    );
    let mut samples = Vec::new();
    for t in data.indices.as_chunks::<3>().0 {
        let Some(k) = (0..3).find(|&k| copies.contains(&t[k])) else {
            continue;
        };
        let pole = &data.vertices[t[k] as usize];
        let (a, b) = (
            &data.vertices[t[(k + 1) % 3] as usize],
            &data.vertices[t[(k + 2) % 3] as usize],
        );
        for mix in [0.0, 0.5, 1.0] {
            let toward = p(a.position).lerp(p(b.position), mix);
            let reach = (toward - p(pole.position)).length();
            for frac in [0.0, 0.25, 0.5, 1.0] {
                let s = (frac * POLE_RADIUS_PX * POLE_PIXEL / reach).min(1.0);
                let w = [1.0 - s, s * (1.0 - mix), s * mix];
                let world = p(pole.position) * w[0] + p(a.position) * w[1] + p(b.position) * w[2];
                let uv = f2(pole.uv) * w[0] + f2(a.uv) * w[1] + f2(b.uv) * w[2];
                let fallback =
                    (p(pole.normal) * w[0] + p(a.normal) * w[1] + p(b.normal) * w[2]).normalize();
                samples.push(PoleSample {
                    row: pole.face,
                    uv,
                    world,
                    fallback,
                    reference: world.normalize(),
                });
            }
        }
    }
    (Table::from_analysis(&data), samples)
}

/// Pixel am Pol nehmen die Grenzwert-Normale (Ableitungsregel `±(S_uv × S_v)` am Pol, wie im
/// Kernel), nicht die Netznormale: höchstens 1e-3 rad zur exakten Normale, am Pol selbst also zur Achse. Je
/// Pixel zweimal: mit der interpolierten Netznormale und mit einer absichtlich falschen
/// (`x`-Achse), damit sichtbar wird, dass der Shader sie am Pol nicht mehr nimmt.
#[test]
fn pole_pixels_use_limit_normal_not_mesh() {
    let (table, samples) = pole_samples();
    let queries: Vec<Query> = samples
        .iter()
        .flat_map(|s| {
            [
                (false, s.fallback),
                (true, s.fallback),
                (false, DVec3::X),
                (true, DVec3::X),
            ]
            .map(|(newton, fallback)| query(s.row, newton, s.uv, s.world, fallback))
        })
        .collect();
    let Some(normals) = probe(&table, &queries) else {
        return;
    };
    let mut worst = 0.0f64;
    for (i, n) in normals.iter().enumerate() {
        let s = &samples[i / 4];
        let err = angle(*n, s.reference);
        worst = worst.max(err);
        assert!(
            err <= 1e-3,
            "pole pixel normal {n} vs exact {} ({err:.2e} rad) at {:?}, mesh normal {}",
            s.reference,
            queries[i],
            s.fallback
        );
    }
    eprintln!(
        "pole normals: worst {worst:.2e} rad over {} pixels",
        normals.len()
    );
}

/// Dieselben Pixel in der Krümmungskarte (Gauß): kein Pixel im Pol-Umkreis ist grau; genau am
/// Pol ist die Krümmung der Grenzwert 1/R. (Daneben, aber innerhalb eines Pixels, rechnet `f32`
/// die Krümmung der Kugel bis etwa 20 % daneben, wie vor Task 5; das prüft dieser Test nicht.)
#[test]
fn pole_curvature_is_coloured_not_grey() {
    let (table, samples) = pole_samples();
    let queries: Vec<CurvQuery> = samples
        .iter()
        .flat_map(|s| [false, true].map(|newton| curv_query(s.row, newton, s.uv, s.world)))
        .collect();
    let Some(answers) = probe_curvature(&table, &queries) else {
        return;
    };
    let k = 1.0 / POLE_SPHERE_R;
    for (i, (q, a)) in queries.iter().zip(&answers).enumerate() {
        assert!(a.valid, "pole curvature must be valid: {a:?} for {q:?}");
        let at_pole = samples[i / 2].world.truncate().length() <= 1e-9;
        if at_pole {
            assert!(
                (a.k1 - k).abs() <= 1e-3 && (a.k2 - k).abs() <= 1e-3,
                "pole curvature {a:?} vs 1/R = {k} for {q:?}"
            );
        }
    }
    let params = [AnalysisParams::curvature(&CurvatureLook {
        mode: CurvatureMode::Gauss {
            bands: false,
            factor: 25.0,
        },
        opacity: 1.0,
        high_quality: false,
    })];
    let pixels: Vec<PixelQuery> = samples
        .iter()
        .map(|s| PixelQuery {
            face: s.row,
            _pad: 0,
            uv: [s.uv.x as f32, s.uv.y as f32],
            uv_dx: [0.0; 2],
            uv_dy: [0.0; 2],
            world: f4(s.world),
            w_dx: [0.0; 4],
            w_dy: [0.0; 4],
        })
        .collect();
    let all_params = vec![params[0]; pixels.len()];
    let Some(colors) = probe_pixels(&table, &all_params, &pixels) else {
        return;
    };
    let grey = DVec3::from_array(CURVATURE_GREY.map(f64::from));
    for (px, c) in pixels.iter().zip(&colors) {
        assert!(
            (*c - grey).abs().max_element() > 1e-3,
            "pole pixel is grey: {c} for {px:?}"
        );
    }
}

// TP 10 Paket 3 Task 5 (P3-3): Rückfall ohne Speicherpuffer mit exakten Eckenwerten.

/// Seitenlänge des Bildes der Rückfall-Tests (quadratisch).
const RENDER_SIZE: u32 = 256;

/// Grenzen der Analyse für den Rückfall ohne Speicherpuffer: mit Eckenwerten.
fn fallback_limits() -> AnalysisLimits {
    AnalysisLimits {
        vertex_evals: true,
        ..AnalysisLimits::default()
    }
}

/// Analyse eines Körpers mit Platz 0 (Netz fein genug für Zebra und Krümmung).
fn analyse_solid(solid: &Solid, limits: &AnalysisLimits) -> AnalysisData {
    let mesh = tessellate(solid, &opts(0.05)).expect("tessellation");
    build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(solid),
            slot: 0,
            curvature: None,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        limits,
    )
}

/// Kamera auf die Hüllbox der Analyse-Eckpunkte, Blick entlang `dir`.
fn camera_for(data: &AnalysisData, dir: glam::Vec3, up: glam::Vec3) -> planora_render::OrbitCamera {
    let mut cam = planora_render::OrbitCamera::default();
    cam.set_viewport(RENDER_SIZE as f32, RENDER_SIZE as f32);
    cam.look_along(dir, up);
    let lo = data
        .vertices
        .iter()
        .fold(glam::Vec3::splat(f32::MAX), |a, v| {
            a.min(glam::Vec3::from(v.position))
        });
    let hi = data
        .vertices
        .iter()
        .fold(glam::Vec3::splat(f32::MIN), |a, v| {
            a.max(glam::Vec3::from(v.position))
        });
    cam.frame_bounds(lo, hi);
    cam
}

/// Zeichnet die Analyse `data` mit `params` (Platz 0) über `GpuScene::new(device, format,
/// exact)` in ein Rgba8Unorm-Ziel und liest die Pixel zurück (Zeilen von oben, schwarzer
/// Hintergrund).
fn render_analysis(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    exact: bool,
    data: &AnalysisData,
    params: AnalysisParams,
    cam: &planora_render::OrbitCamera,
) -> Vec<[u8; 4]> {
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        device,
        wgpu::TextureFormat::Rgba8Unorm,
        exact,
    ));
    let cb = planora_render::gpu::ViewportCallback {
        moved: None,
        view_proj: cam.view_proj().to_cols_array_2d(),
        light_dir: cam.light_dir().to_array(),
        eye: cam.eye().to_array(),
        ..frame_with(planora_render::gpu::AnalysisDraw {
            data: std::sync::Arc::new(data.clone()),
            geometry_version: 1,
            look_version: 1,
            params: vec![params],
            access: None,
        })
    };
    render_frame(device, queue, &mut resources, &cb)
}

/// Zeichnet ein Bild `cb` mit der Szene aus `resources` in ein Rgba8Unorm-Ziel
/// (`RENDER_SIZE`², MSAA wie das Programm) und liest die Pixel zurück (Zeilen von oben,
/// schwarzer Hintergrund).
fn render_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resources: &mut egui_wgpu::CallbackResources,
    cb: &planora_render::gpu::ViewportCallback,
) -> Vec<[u8; 4]> {
    use egui_wgpu::CallbackTrait;
    use planora_render::gpu::{DEPTH_FORMAT, MSAA_SAMPLES};
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [RENDER_SIZE, RENDER_SIZE],
        pixels_per_point: 1.0,
    };
    let texture = |label: &str, format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: RENDER_SIZE,
                height: RENDER_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = texture(
        "analysis color",
        format,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let resolved = texture(
        "analysis resolved",
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "analysis depth",
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (color_view, resolved_view, depth_view) = (view(&color), view(&resolved), view(&depth));
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let extra = cb.prepare(device, queue, &screen, &mut encoder, resources);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("analysis test"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: Some(&resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(RENDER_SIZE as f32));
        let info = egui::PaintCallbackInfo {
            viewport: rect,
            clip_rect: rect,
            pixels_per_point: 1.0,
            screen_size_px: [RENDER_SIZE, RENDER_SIZE],
        };
        cb.paint(info, &mut pass.forget_lifetime(), resources);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("analysis readback"),
        size: u64::from(RENDER_SIZE * RENDER_SIZE * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(RENDER_SIZE * 4),
                rows_per_image: Some(RENDER_SIZE),
            },
        },
        wgpu::Extent3d {
            width: RENDER_SIZE,
            height: RENDER_SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(extra.into_iter().chain([encoder.finish()]));
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = readback.slice(..).get_mapped_range().expect("mapped range");
    data.as_chunks::<4>().0.to_vec()
}

fn rgb(p: [u8; 4]) -> DVec3 {
    DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) / 255.0
}

/// Erzwungener Rückfall (`exact == false`) auf einem Zylinder R 5: die Krümmungskarte färbt aus
/// der Eckenwert-Textur, nicht grau, und gleicht dem exakten Weg für `k = 0,2` innerhalb einer
/// Paletten-Stufe (Hauptkrümmung Maximum, Grenze 0,4: Ampel bei 0,5 = gelb).
#[test]
fn forced_fallback_colours_curvature_from_vertex_texture() {
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let cylinder = k().make_cylinder(5.0, 12.0).expect("cylinder");
    let data = analyse_solid(&cylinder, &fallback_limits());
    let cam = camera_for(&data, glam::Vec3::Y, glam::Vec3::Z);
    let params = AnalysisParams::curvature(&CurvatureLook {
        mode: CurvatureMode::PrincipalMax { limit: 0.4 },
        opacity: 1.0,
        high_quality: false,
    });
    let fallback = render_analysis(&device, &queue, false, &data, params, &cam);
    let mid = |pixels: &[[u8; 4]]| {
        let c = RENDER_SIZE as usize / 2;
        rgb(pixels[c * RENDER_SIZE as usize + c])
    };
    let f = mid(&fallback);
    // Grau, auch halb beleuchtet: alle drei Kanäle gleich.
    assert!(
        (f.x - f.y).abs().max((f.y - f.z).abs()) > 0.05,
        "fallback curvature must not be grey: {f}"
    );
    // Eine Paletten-Stufe: Abstand gelb–orange (CURVATURE_PALETTE 4 und 5).
    let step = {
        let (a, b) = (CURVATURE_PALETTE[4], CURVATURE_PALETTE[5]);
        DVec3::new(
            (a[0] - b[0]) as f64,
            (a[1] - b[1]) as f64,
            (a[2] - b[2]) as f64,
        )
        .length()
    };
    if exact_from(&adapter, &device) {
        let exact = render_analysis(&device, &queue, true, &data, params, &cam);
        let e = mid(&exact);
        assert!(
            (f - e).length() <= step,
            "fallback {f} vs exact {e} (one palette step {step})"
        );
    }
}

/// Höchste mittlere Abweichung der Streifenkoordinate zwischen Rückfall und exaktem Weg, in
/// Streifenbreiten. Bei Deckkraft 1 ist der Pixelwert der Streifenwert selbst (0..1); über eine
/// Periode aus zwei Streifen ist das Mittel von |Δ Wert| gleich der Verschiebung in
/// Streifenbreiten. Gemessen 0,0161, vor und nach Task 5 gleich: Die exakten Eckennormalen sind
/// praktisch die Netznormalen der Tessellierung. Der Test schützt nur gegen Verschlechterung.
const ZEBRA_FALLBACK_SHIFT: f64 = 0.02;

/// Zebra auf einem Torus, beide Wege: Die Streifen des Rückfalls (Eckenwert-Normalen)
/// weichen im Mittel um weniger als [`ZEBRA_FALLBACK_SHIFT`] Streifenbreiten vom exakten Weg ab
/// (Schutz gegen Verschlechterung, siehe dort).
#[test]
fn forced_fallback_zebra_matches_exact_within_tolerance() {
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    if !exact_from(&adapter, &device) {
        eprintln!("skipped: no exact analysis on this adapter");
        return;
    }
    let torus = torus_solid(20.0, 6.0);
    let data = analyse_solid(&torus, &fallback_limits());
    let dir = glam::Vec3::new(0.3, -1.0, -0.6).normalize();
    let cam = camera_for(&data, dir, glam::Vec3::Z);
    let params = AnalysisParams::zebra(&planora_render::analysis::ZebraLook {
        direction: planora_render::analysis::StripeDirection::Vertical,
        repetitions: 12,
        opacity: 1.0,
        high_quality: false,
        frame: planora_render::analysis::StripeFrame::from_camera(&cam),
    });
    let fallback = render_analysis(&device, &queue, false, &data, params, &cam);
    let exact = render_analysis(&device, &queue, true, &data, params, &cam);
    // Nur Pixel des Torus: Maske aus der Krümmungskarte (überall farbig, nie schwarz).
    let mask = render_analysis(
        &device,
        &queue,
        true,
        &data,
        AnalysisParams::curvature(&CurvatureLook {
            mode: CurvatureMode::PrincipalMax { limit: 1.0 },
            opacity: 1.0,
            high_quality: false,
        }),
        &cam,
    );
    let (mut sum, mut n) = (0.0, 0usize);
    for ((f, e), m) in fallback.iter().zip(&exact).zip(&mask) {
        if rgb(*m).min_element() > 0.02 {
            sum += (rgb(*f).x - rgb(*e).x).abs();
            n += 1;
        }
    }
    assert!(n > 1000, "torus must cover the image: {n} pixels");
    let shift = sum / n as f64;
    eprintln!("zebra fallback vs exact: mean shift {shift:.4} stripe widths over {n} pixels");
    assert!(
        shift < ZEBRA_FALLBACK_SHIFT,
        "fallback stripes shifted by {shift:.4} stripe widths (limit {ZEBRA_FALLBACK_SHIFT})"
    );
}

/// NURBS-Kegel um die z-Achse (Spitze auf der Achse bei z = 6, Rand r 4 bei z = 0).
fn nurbs_cone_surface() -> Surface {
    let line = planora_math::nurbs::NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec3::new(0.0, 0.0, 6.0), DVec3::new(4.0, 0.0, 0.0)],
        vec![1.0; 2],
    )
    .expect("line");
    let ns = NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, std::f64::consts::TAU)
        .expect("NURBS cone");
    Surface::nurbs(ns, true, false).expect("NURBS cone surface")
}

/// TP 10 Paket 3 Task 5, Fix 1: An der Spitze eines NURBS-Kegels gibt es keinen Grenzwert, im
/// Kernel wie im Shader: Netznormale (keine erfundene Normale) und ungültige Krümmung (grau).
#[test]
fn nurbs_cone_apex_has_no_limit_on_gpu() {
    let cone = nurbs_cone_surface();
    let Surface::Nurbs(d) = &cone else {
        panic!("NURBS cone expected");
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let apex_v = if cone.point(u0, v0).truncate().length() < 1e-9 {
        v0
    } else {
        v1
    };
    let mut table = Table::default();
    let row = table.push(&cone, true, (DVec2::new(u0, v0), DVec2::new(u1, v1)));
    assert_eq!(table.faces[row as usize].kind, FACE_NURBS);
    let shift = shift(&cone);
    let fallback = DVec3::X;
    let mut normals = Vec::new();
    let mut curvs = Vec::new();
    for f in [0.0, 0.2, 0.45, 0.8] {
        let u = u0 + (u1 - u0) * f;
        assert!(
            !reference(&cone, true, DVec2::new(u, apex_v)).is_finite(),
            "kernel: apex has no limit"
        );
        let uv = DVec2::new(u, apex_v) - shift;
        let world = cone.point(u, apex_v);
        for newton in [false, true] {
            normals.push(query(row, newton, uv, world, fallback));
            curvs.push(curv_query(row, newton, uv, world));
        }
    }
    let Some(ns) = probe(&table, &normals) else {
        return;
    };
    for (q, n) in normals.iter().zip(&ns) {
        assert!(
            (*n - fallback).abs().max_element() <= 1e-6,
            "apex must keep the mesh normal, got {n} for {q:?}"
        );
    }
    let Some(answers) = probe_curvature(&table, &curvs) else {
        return;
    };
    for (q, a) in curvs.iter().zip(&answers) {
        assert!(!a.valid, "apex curvature must be invalid: {a:?} for {q:?}");
    }
}

/// Task 12 Fix 1: Die Analyse-Pipeline entsteht im Hintergrund. Bis sie fertig ist, blockiert
/// kein Bild (`prepare` kehrt zurück), die Analyse wird nicht hochgeladen und gemeldet, dass sie
/// wartet; danach übernimmt das nächste Bild sie.
#[test]
fn analysis_pipeline_is_built_in_the_background() {
    use egui_wgpu::CallbackTrait;
    use planora_render::gpu::analysis_pipeline_waiting;
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut scene = GpuScene::new_cached(&device, wgpu::TextureFormat::Rgba8UnormSrgb, exact, None);
    assert!(
        !scene.has_analysis_pipeline(),
        "nothing built right after new_cached"
    );
    // Der Hintergrund-Faden wartet am Tor, bis der Test es öffnet.
    let (open, gate) = std::sync::mpsc::channel();
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = ready.clone();
    scene.spawn_analysis_build_gated(
        &device,
        gate,
        std::sync::Arc::new(move || flag.store(true, std::sync::atomic::Ordering::SeqCst)),
    );
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(scene);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [64, 64],
        pixels_per_point: 1.0,
    };
    let data = AnalysisData {
        vertices: vec![bytemuck::Zeroable::zeroed(); 3],
        indices: vec![0, 1, 2],
        bodies: vec![0],
        body_fallbacks: vec![(0, 0)],
        ..AnalysisData::default()
    };
    let draw = planora_render::gpu::AnalysisDraw {
        data: std::sync::Arc::new(data),
        geometry_version: 1,
        look_version: 1,
        params: vec![bytemuck::Zeroable::zeroed()],
        access: None,
    };
    let frame = frame_with(draw);
    let submit = |resources: &mut egui_wgpu::CallbackResources| {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = frame.prepare(&device, &queue, &screen, &mut encoder, resources);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
    };
    for _ in 0..3 {
        submit(&mut resources);
        let scene = resources.get::<GpuScene>().expect("scene resource");
        assert!(!scene.has_analysis_pipeline(), "still building");
        assert!(!scene.has_analysis(), "no upload without the pipeline");
        assert!(analysis_pipeline_waiting(), "the app must show the hint");
    }
    open.send(()).expect("the build thread is waiting");
    wait_for(&ready);
    // Schlussreview A3: Der Faden nimmt den Hinweis selbst zurück, auch ohne weiteres Bild der
    // Modellansicht (etwa im Zeichnungs-Tab).
    assert!(
        !analysis_pipeline_waiting(),
        "the build thread clears the hint itself"
    );
    submit(&mut resources);
    let scene = resources.get::<GpuScene>().expect("scene resource");
    assert!(scene.has_analysis_pipeline(), "taken over after the build");
    assert!(scene.has_analysis(), "uploaded as soon as it is there");
    assert!(!analysis_pipeline_waiting(), "the hint is gone");
}

/// Wartet, bis der Hintergrund-Bau `ready` setzt; nach 120 s bricht der Test ab, statt ewig zu
/// hängen.
fn wait_for(ready: &std::sync::atomic::AtomicBool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !ready.load(std::sync::atomic::Ordering::SeqCst) {
        if std::time::Instant::now() > deadline {
            panic!("analysis build did not finish");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Schlussreview A1: Scheitert der Hintergrund-Bau (Fehler im Fehlerbereich oder Panik), meldet
/// die Szene „fehlgeschlagen“ statt endlos „wartet“, ruft `on_ready` und zeichnet weiter ohne
/// Analyse.
fn failed_build_is_reported(fault: planora_render::gpu::AnalysisBuildFault) {
    use egui_wgpu::CallbackTrait;
    use planora_render::gpu::{analysis_pipeline_failed, analysis_pipeline_waiting};
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut scene = GpuScene::new_cached(&device, wgpu::TextureFormat::Rgba8UnormSrgb, exact, None);
    scene.inject_analysis_fault(&device, fault);
    let (open, gate) = std::sync::mpsc::channel();
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = ready.clone();
    scene.spawn_analysis_build_gated(
        &device,
        gate,
        std::sync::Arc::new(move || flag.store(true, std::sync::atomic::Ordering::SeqCst)),
    );
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(scene);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [64, 64],
        pixels_per_point: 1.0,
    };
    let data = AnalysisData {
        vertices: vec![bytemuck::Zeroable::zeroed(); 3],
        indices: vec![0, 1, 2],
        bodies: vec![0],
        body_fallbacks: vec![(0, 0)],
        ..AnalysisData::default()
    };
    let frame = frame_with(planora_render::gpu::AnalysisDraw {
        data: std::sync::Arc::new(data),
        geometry_version: 1,
        look_version: 1,
        params: vec![bytemuck::Zeroable::zeroed()],
        access: None,
    });
    let submit = |resources: &mut egui_wgpu::CallbackResources| {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = frame.prepare(&device, &queue, &screen, &mut encoder, resources);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
    };
    submit(&mut resources);
    assert!(analysis_pipeline_waiting(), "waiting while the build runs");
    assert!(
        !analysis_pipeline_failed(),
        "not failed before the build ran"
    );
    open.send(()).expect("the build thread is waiting");
    wait_for(&ready);
    assert!(analysis_pipeline_failed(), "the failed build is reported");
    assert!(!analysis_pipeline_waiting(), "failed, not waiting");
    submit(&mut resources);
    let scene = resources.get::<GpuScene>().expect("scene resource");
    assert!(!scene.has_analysis_pipeline(), "nothing taken over");
    assert!(!scene.has_analysis(), "no upload without the pipeline");
    assert!(
        analysis_pipeline_failed(),
        "still failed after the next frame"
    );
    assert!(
        !analysis_pipeline_waiting(),
        "the next frame keeps the hint off"
    );
}

/// Schlussreview r2: „wartet“ nur, solange eine Analyse gezeichnet werden soll, ihre Pipeline
/// fehlt und der Faden weder fertig noch gescheitert ist (der Faden meldet „fertig“ selbst, so
/// bleibt der Hinweis nicht stehen, wenn er zwischen Abholen und Merken fertig wird).
#[test]
fn analysis_waiting_rule() {
    use planora_render::gpu::analysis_waiting;
    assert!(analysis_waiting(true, false, false, false));
    assert!(!analysis_waiting(false, false, false, false), "no analysis");
    assert!(
        !analysis_waiting(true, true, false, false),
        "pipelines there"
    );
    assert!(
        !analysis_waiting(true, false, true, false),
        "thread is done"
    );
    assert!(!analysis_waiting(true, false, false, true), "failed");
}

#[test]
fn analysis_build_with_a_gpu_error_is_reported_as_failed() {
    failed_build_is_reported(planora_render::gpu::AnalysisBuildFault::InvalidShader);
}

#[test]
fn analysis_build_with_a_panic_is_reported_as_failed() {
    failed_build_is_reported(planora_render::gpu::AnalysisBuildFault::Panic);
}

/// Schlussprüfung F3: Scheitert eine Gruppe (hier die Krümmung, gewünscht und darum zuerst
/// gebaut), baut der Faden die übrigen weiter, mit einem `on_ready` je Gruppe. „Nicht verfügbar“
/// gilt nur, solange eine gewünschte Art zur gescheiterten Gruppe gehört; Zebra bleibt nutzbar.
#[test]
fn a_failed_group_leaves_the_other_groups_usable() {
    use egui_wgpu::CallbackTrait;
    use planora_render::analysis::AnalysisGroup;
    use planora_render::analysis_build_running;
    use planora_render::gpu::{
        AnalysisBuildFault, analysis_kind_ready, analysis_pipeline_failed,
        analysis_pipeline_waiting,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut scene = GpuScene::new_cached(&device, wgpu::TextureFormat::Rgba8UnormSrgb, exact, None);
    scene.inject_analysis_fault(
        &device,
        AnalysisBuildFault::PanicInGroup(AnalysisGroup::Curvature),
    );
    let calls = std::sync::Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let (open, gate) = std::sync::mpsc::channel();
    scene.spawn_analysis_build_gated(
        &device,
        gate,
        std::sync::Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    );
    // Gewünscht ist die Gauß-Krümmung (Stufe 1): ihre Gruppe wird zuerst gebaut und scheitert.
    scene.prefer_analysis_kinds(&[1]);
    open.send(()).expect("the build thread is waiting");
    // Fertig: mindestens ein `on_ready`, und der Faden läuft nicht mehr (er meldet „läuft“
    // vor dem ersten und nimmt es vor dem letzten `on_ready` zurück).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while calls.load(Ordering::SeqCst) == 0 || analysis_build_running() {
        assert!(
            std::time::Instant::now() < deadline,
            "analysis build did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 4, "one on_ready per group");
    for kind in [0, 5, 6] {
        assert!(
            analysis_kind_ready(kind),
            "kind {kind} built after the failure"
        );
    }
    for kind in 1..=4 {
        assert!(!analysis_kind_ready(kind), "curvature kind {kind} failed");
    }
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(scene);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [64, 64],
        pixels_per_point: 1.0,
    };
    let frame_of = |mode: f32| {
        let data = AnalysisData {
            vertices: vec![bytemuck::Zeroable::zeroed(); 3],
            indices: vec![0, 1, 2],
            bodies: vec![0],
            body_fallbacks: vec![(0, 0)],
            ..AnalysisData::default()
        };
        let mut params: AnalysisParams = bytemuck::Zeroable::zeroed();
        params.mode[0] = mode;
        frame_with(planora_render::gpu::AnalysisDraw {
            data: std::sync::Arc::new(data),
            geometry_version: 1,
            look_version: 1,
            params: vec![params],
            access: None,
        })
    };
    let submit = |resources: &mut egui_wgpu::CallbackResources, mode: f32| {
        let frame = frame_of(mode);
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = frame.prepare(&device, &queue, &screen, &mut encoder, resources);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
    };
    submit(&mut resources, 1.0);
    assert!(analysis_pipeline_failed(), "the wanted curvature failed");
    assert!(!analysis_pipeline_waiting(), "failed, not waiting");
    submit(&mut resources, 0.0);
    assert!(!analysis_pipeline_failed(), "zebra works: no hint");
    assert!(!analysis_pipeline_waiting(), "zebra is ready");
    let scene = resources.get::<GpuScene>().expect("scene resource");
    assert!(scene.has_analysis_pipeline(), "zebra taken over");
    submit(&mut resources, 6.0);
    assert!(!analysis_pipeline_failed(), "access works: no hint");
    submit(&mut resources, 3.0);
    assert!(analysis_pipeline_failed(), "minimum radius is curvature");
}

/// Task 12 Fix 4: Eine kaputte oder fremde Cache-Datei darf nie einen Panic auslösen; es gibt
/// dann einen leeren Cache. Nur mit einem Vulkan-Adapter, der Pipeline-Caches kann.
#[test]
fn bad_pipeline_cache_files_are_ignored() {
    use planora_render::gpu::{PipelineCacheFile, pipeline_cache_path};
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("skipped: no Vulkan adapter");
        return;
    };
    if !adapter.features().contains(wgpu::Features::PIPELINE_CACHE) {
        eprintln!("skipped: no pipeline cache support");
        return;
    }
    let _serial = gpu_lock();
    let (device, _queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("cache test"),
        required_features: wgpu::Features::PIPELINE_CACHE,
        ..Default::default()
    }))
    .expect("device with pipeline cache");
    let info = adapter.get_info();
    let base = std::env::temp_dir().join(format!("planora-cache-test-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let path = pipeline_cache_path(&info, &base).expect("Vulkan path");
    // Eine echte Datei mit zerstörtem Kopf (falls der Treiber Daten liefert) und reiner Müll.
    let mut files: Vec<Vec<u8>> = vec![b"garbage".to_vec(), vec![0; 4096], vec![0xff; 200]];
    if let Some(file) = PipelineCacheFile::open(&device, &info, &base, "0.0.1") {
        let _scene = GpuScene::new_cached(
            &device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            false,
            Some(file.clone()),
        );
        if let Some(mut data) = file.data()
            && data.len() > 40
        {
            for b in &mut data[..40] {
                *b = b.wrapping_add(1);
            }
            files.push(data);
        }
    }
    for bytes in files {
        std::fs::write(&path, &bytes).unwrap();
        let file = PipelineCacheFile::open(&device, &info, &base, "0.0.1");
        assert!(file.is_some(), "an empty cache must replace the bad file");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Öffnet ein Gerät mit Pipeline-Cache oder `None` (übersprungen) ohne Vulkan-Adapter.
fn cache_test_device() -> Option<(wgpu::Device, wgpu::AdapterInfo)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("skipped: no Vulkan adapter");
        return None;
    };
    if !adapter.features().contains(wgpu::Features::PIPELINE_CACHE) {
        eprintln!("skipped: no pipeline cache support");
        return None;
    }
    let (device, _queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("cache test"),
        required_features: wgpu::Features::PIPELINE_CACHE,
        ..Default::default()
    }))
    .expect("device with pipeline cache");
    Some((device, adapter.get_info()))
}

/// Öffnet mit `first`, baut etwas, speichert, öffnet mit `second`; liefert die zweite Datei,
/// den Cache-Pfad und den Ordner.
fn reopen_with_versions(
    device: &wgpu::Device,
    info: &wgpu::AdapterInfo,
    tag: &str,
    first: &str,
    second: &str,
) -> (
    planora_render::gpu::PipelineCacheFile,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    use planora_render::gpu::{PipelineCacheFile, pipeline_cache_path};
    let base = std::env::temp_dir().join(format!("planora-cache-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let path = pipeline_cache_path(info, &base).expect("Vulkan path");
    let file = PipelineCacheFile::open(device, info, &base, first).expect("cache");
    let _scene = GpuScene::new_cached(
        device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        false,
        Some(file.clone()),
    );
    file.save();
    let again = PipelineCacheFile::open(device, info, &base, second).expect("cache");
    (again, path, base)
}

fn version_file(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap().to_os_string();
    name.push(".version");
    path.with_file_name(name)
}

#[test]
fn cache_of_other_version_is_discarded() {
    let Some((device, info)) = cache_test_device() else {
        return;
    };
    let _serial = gpu_lock();
    let (again, path, base) = reopen_with_versions(&device, &info, "other", "0.0.1", "0.0.2");
    if path.exists() {
        assert!(again.loaded_for_tests().is_none());
        // Nach dem Speichern steht die neue Version im Sidecar.
        let _scene = GpuScene::new_cached(
            &device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            false,
            Some(again.clone()),
        );
        again.save();
        assert_eq!(
            std::fs::read_to_string(version_file(&path)).unwrap(),
            "0.0.2"
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn cache_of_same_version_is_kept() {
    let Some((device, info)) = cache_test_device() else {
        return;
    };
    let _serial = gpu_lock();
    let (again, path, base) = reopen_with_versions(&device, &info, "same", "0.0.2", "0.0.2");
    if path.exists() {
        assert!(again.loaded_for_tests().is_some());
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn missing_version_file_counts_as_other_version() {
    let Some((device, info)) = cache_test_device() else {
        return;
    };
    let _serial = gpu_lock();
    let (_, path, base) = reopen_with_versions(&device, &info, "nover", "0.0.2", "0.0.2");
    if path.exists() {
        std::fs::remove_file(version_file(&path)).unwrap();
        let again =
            planora_render::gpu::PipelineCacheFile::open(&device, &info, &base, "0.0.2").unwrap();
        assert!(again.loaded_for_tests().is_none());
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn tmp_of_running_process_survives_cleanup() {
    use std::time::{Duration, SystemTime};
    let dir = std::env::temp_dir().join(format!("planora-tmp-clean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let own = dir.join(format!("x.{pid}.tmp"));
    let dead = dir.join("y.4000000000.tmp");
    let old = dir.join(format!("z.{pid}.tmp"));
    let other = dir.join("keep.txt");
    for f in [&own, &dead, &old, &other] {
        std::fs::write(f, b"x").unwrap();
    }
    let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(two_hours_ago)
        .unwrap();
    planora_render::gpu::cleanup_stale_tmp(&dir, SystemTime::now());
    assert!(own.exists(), "fresh tmp of a running process stays");
    assert!(!dead.exists(), "tmp of a dead process goes");
    assert!(!old.exists(), "tmp older than 1 h goes");
    assert!(other.exists(), "other files stay");
    let _ = std::fs::remove_dir_all(&dir);
}

// --- TP 10 Rest Task 2: Beenden während des Kaltbaus ---
// Diese Tests setzen prozessweite Zustände (Abbruch-Flag, dauerhaft gehaltene Speichersperre
// aus `prepare_exit`). Sie verlassen sich darauf, dass cargo-nextest jeden Test in einem eigenen
// Prozess startet; mit `cargo test` (ein Prozess) würden sie sich gegenseitig stören.

/// Szene mit Pipeline-Cache in einem frischen Ordner; liefert Gerät, Szene, Pfad der Cache-Datei
/// und Ordner oder `None` ohne Vulkan-Adapter mit Pipeline-Cache.
fn exit_test_scene(
    tag: &str,
) -> Option<(
    wgpu::Device,
    GpuScene,
    std::path::PathBuf,
    std::path::PathBuf,
)> {
    use planora_render::gpu::{PipelineCacheFile, pipeline_cache_path};
    let (device, info) = cache_test_device()?;
    let base = std::env::temp_dir().join(format!("planora-exit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let path = pipeline_cache_path(&info, &base).expect("Vulkan path");
    let file = PipelineCacheFile::open(&device, &info, &base, "0.0.1").expect("cache");
    let scene = GpuScene::new_cached(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        false,
        Some(file),
    );
    Some((device, scene, path, base))
}

/// Gesetzt vom `on_ready` des Hintergrund-Baus.
fn ready_flag() -> (
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    planora_render::gpu::OnReady,
) {
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = ready.clone();
    let on_ready: planora_render::gpu::OnReady =
        std::sync::Arc::new(move || flag.store(true, std::sync::atomic::Ordering::SeqCst));
    (ready, on_ready)
}

/// Wartet (höchstens 120 s), bis `cond` gilt.
fn wait_until(cond: impl Fn() -> bool, what: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !cond() {
        if std::time::Instant::now() > deadline {
            panic!("timed out: {what}");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn exit_while_build_runs_is_hard() {
    use planora_render::{ExitMode, analysis_build_running, prepare_exit};
    let Some((device, mut scene, path, base)) = exit_test_scene("hard") else {
        return;
    };
    let _serial = gpu_lock();
    // Der Faden bleibt im Bau stehen, bis der Test `hold` freigibt.
    let (release, hold) = std::sync::mpsc::channel();
    scene.hold_analysis_build_for_tests(hold);
    let (open, gate) = std::sync::mpsc::channel();
    let (ready, on_ready) = ready_flag();
    scene.spawn_analysis_build_gated(&device, gate, on_ready);
    assert!(!analysis_build_running(), "still waiting at the gate");
    open.send(()).expect("the build thread is waiting");
    wait_until(analysis_build_running, "thread enters the build");
    assert_eq!(prepare_exit(), ExitMode::Hard);
    release.send(()).expect("the build is held");
    wait_for(&ready);
    assert!(!analysis_build_running(), "the build is over");
    assert!(!path.exists(), "no cache written after the exit request");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn exit_before_build_started_is_normal() {
    use planora_render::{ExitMode, analysis_build_running, prepare_exit};
    let Some((device, mut scene, path, base)) = exit_test_scene("before") else {
        return;
    };
    let _serial = gpu_lock();
    let (open, gate) = std::sync::mpsc::channel();
    let (ready, on_ready) = ready_flag();
    scene.spawn_analysis_build_gated(&device, gate, on_ready);
    // Der Faden hängt noch im `recv` des Tors.
    assert_eq!(prepare_exit(), ExitMode::Normal);
    open.send(()).expect("the build thread is waiting");
    wait_for(&ready);
    assert!(!analysis_build_running());
    assert!(!path.exists(), "no cache written after the exit request");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn exit_after_build_is_normal() {
    use planora_render::{ExitMode, analysis_build_running, prepare_exit};
    let Some((device, mut scene, path, base)) = exit_test_scene("after") else {
        return;
    };
    let _serial = gpu_lock();
    let (open, gate) = std::sync::mpsc::channel();
    let (ready, on_ready) = ready_flag();
    scene.spawn_analysis_build_gated(&device, gate, on_ready);
    open.send(()).expect("the build thread is waiting");
    wait_for(&ready);
    // TP 10 Rest Task 4: `on_ready` kommt nach jeder Gruppe; der Bau ist erst nach der letzten
    // vorbei (kalt bis zu einigen Minuten).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while analysis_build_running() {
        assert!(
            std::time::Instant::now() < deadline,
            "the build did not end"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(path.exists(), "a finished build saves the cache");
    assert_eq!(prepare_exit(), ExitMode::Normal);
    let _ = std::fs::remove_dir_all(&base);
}

// --- TP 10 Rest Task 4: Pipelines je Analysegruppe, nacheinander im Hintergrund ---

/// Zwei Quader nebeneinander: Körper 0 mit Zebra (Platz 0), Körper 1 mit Entformschräge
/// (Platz 1); dazu die normalen Flächen beider Körper, Kamera und die Bildspalte, die beide
/// trennt (mit der Seite des Zebra-Körpers).
struct MixedScene {
    data: AnalysisData,
    scene: planora_render::SceneData,
    cam: planora_render::OrbitCamera,
    params: Vec<AnalysisParams>,
    split: usize,
    zebra_left: bool,
}

fn mixed_scene() -> MixedScene {
    use analysis_common::render::reference_params;
    let tol = analysis_common::tol();
    let zebra = planora_kernel::primitives::make_box(DVec3::splat(10.0), &tol).expect("box");
    let draft = zebra
        .transformed(&DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0)))
        .expect("moved box");
    let meshes: Vec<_> = [&zebra, &draft]
        .iter()
        .map(|s| tessellate(s, &opts(0.05)).expect("tessellation"))
        .collect();
    let data = build_analysis(
        &[
            AnalysisBody {
                body: 0,
                mesh: &meshes[0],
                solid: Some(&zebra),
                slot: 0,
                curvature: None,
            },
            AnalysisBody {
                body: 1,
                mesh: &meshes[1],
                solid: Some(&draft),
                slot: 1,
                curvature: None,
            },
        ],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    let scene = planora_render::build_scene(
        &[&meshes[0], &meshes[1]],
        &Highlight::default(),
        &Palette::dark(),
    );
    let mut cam = planora_render::OrbitCamera::default();
    cam.set_viewport(RENDER_SIZE as f32, RENDER_SIZE as f32);
    cam.look_along(glam::Vec3::new(0.3, -1.0, 0.6), glam::Vec3::Z);
    cam.frame_bounds(glam::Vec3::ZERO, glam::Vec3::new(30.0, 10.0, 10.0));
    let column = |p: glam::Vec3| {
        let c = cam.view_proj() * p.extend(1.0);
        (c.x / c.w * 0.5 + 0.5) * RENDER_SIZE as f32
    };
    let (a, b) = (
        column(glam::Vec3::new(5.0, 5.0, 5.0)),
        column(glam::Vec3::new(25.0, 5.0, 5.0)),
    );
    let params = vec![reference_params(0, &cam), reference_params(5, &cam)];
    MixedScene {
        data,
        scene,
        cam,
        params,
        split: (0.5 * (a + b)) as usize,
        zebra_left: a < b,
    }
}

/// Bild der gemischten Szene; `analysed = false` zeichnet sie ohne Analyse (normale Flächen).
fn render_mixed(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resources: &mut egui_wgpu::CallbackResources,
    mixed: &MixedScene,
    analysed: bool,
) -> Vec<[u8; 4]> {
    let cam = &mixed.cam;
    let mut cb = frame_with(planora_render::gpu::AnalysisDraw {
        data: std::sync::Arc::new(mixed.data.clone()),
        geometry_version: 1,
        look_version: 1,
        params: mixed.params.clone(),
        access: None,
    });
    cb.view_proj = cam.view_proj().to_cols_array_2d();
    cb.light_dir = cam.light_dir().to_array();
    cb.eye = cam.eye().to_array();
    cb.scene = std::sync::Arc::new(mixed.scene.clone());
    if !analysed {
        cb.analysis = None;
    }
    render_frame(device, queue, resources, &cb)
}

/// Pixel einer Bildseite (`zebra_side`: die des Zebra-Körpers) gleich (je Kanal ≤ 1)?
/// Liefert die Zahl abweichender Pixel.
fn side_differs(mixed: &MixedScene, a: &[[u8; 4]], b: &[[u8; 4]], zebra_side: bool) -> usize {
    let size = RENDER_SIZE as usize;
    (0..size * size)
        .filter(|&i| ((i % size) < mixed.split) == (mixed.zebra_left == zebra_side))
        .filter(|&i| a[i].iter().zip(&b[i]).any(|(x, y)| x.abs_diff(*y) > 1))
        .count()
}

/// Brief Task 4: Zebra auf Körper A, Entformschräge auf Körper B. Solange die Gruppe der
/// Entformschräge fehlt, erscheint B normal und A schon als Zebra; danach beide wie mit allen
/// Pipelines.
#[test]
fn mixed_kinds_draw_with_their_own_pipeline() {
    let Some((adapter, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mixed = mixed_scene();
    let mut full = egui_wgpu::CallbackResources::default();
    full.insert(GpuScene::new(&device, format, exact));
    let all = render_mixed(&device, &queue, &mut full, &mixed, true);
    let plain = render_mixed(&device, &queue, &mut full, &mixed, false);
    assert!(
        side_differs(&mixed, &all, &plain, true) > 100,
        "zebra must change body A"
    );
    assert!(
        side_differs(&mixed, &all, &plain, false) > 100,
        "draft must change body B"
    );

    let mut partial = egui_wgpu::CallbackResources::default();
    let mut scene = GpuScene::new_cached(&device, format, exact, None);
    scene.build_analysis_kinds_for_tests(&device, &[0]);
    partial.insert(scene);
    let before = render_mixed(&device, &queue, &mut partial, &mixed, true);
    assert_eq!(
        side_differs(&mixed, &before, &all, true),
        0,
        "body A is zebra before draft is ready"
    );
    assert_eq!(
        side_differs(&mixed, &before, &plain, false),
        0,
        "body B is drawn normally while draft is missing"
    );

    partial
        .get_mut::<GpuScene>()
        .expect("scene resource")
        .build_analysis_kinds_for_tests(&device, &[5]);
    let after = render_mixed(&device, &queue, &mut partial, &mixed, true);
    for zebra_side in [true, false] {
        assert_eq!(
            side_differs(&mixed, &after, &all, zebra_side),
            0,
            "after the build both bodies match (zebra side {zebra_side})"
        );
    }
}

/// Brief Task 4 (R1): die gewünschte Art (hier Entformschräge, 5) entsteht zuerst, danach die
/// übrigen Gruppen in der Reihenfolge Zebra, Zugänglichkeit, Krümmung (1–4 zusammen). Nach
/// jeder Gruppe läuft `on_ready`.
#[test]
fn kinds_become_ready_in_order() {
    use planora_render::analysis_build_running;
    use planora_render::gpu::analysis_kind_ready;
    let Some((adapter, device, _queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let exact = exact_from(&adapter, &device);
    let mut scene = GpuScene::new_cached(&device, wgpu::TextureFormat::Rgba8UnormSrgb, exact, None);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<[bool; 7]>::new()));
    let log = seen.clone();
    let (open, gate) = std::sync::mpsc::channel();
    scene.spawn_analysis_build_gated(
        &device,
        gate,
        std::sync::Arc::new(move || {
            let ready = std::array::from_fn(|k| analysis_kind_ready(k as u32));
            log.lock().unwrap().push(ready);
        }),
    );
    scene.prefer_analysis_kinds(&[5]);
    assert!(
        (0..7).all(|k| !analysis_kind_ready(k)),
        "nothing is ready before the gate opens"
    );
    open.send(()).expect("the build thread is waiting");
    // Kalt kann der ganze Bau mehrere Minuten dauern.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while analysis_build_running() || seen.lock().unwrap().len() < 4 {
        assert!(
            std::time::Instant::now() < deadline,
            "analysis build did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (f, t) = (false, true);
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            [f, f, f, f, f, t, f],
            [t, f, f, f, f, t, f],
            [t, f, f, f, f, t, t],
            [t, t, t, t, t, t, t],
        ],
        "draft first, then zebra, access, curvature; one on_ready per group"
    );
}
