//! Zebra Task 4: Analyse-Szene und Flächentabelle auf der CPU. Nur die analysierten Körper
//! kommen in die Puffer; je Fläche eine Zeile `GpuFace` mit der exakten Fläche (oder dem
//! Rückfall auf die Netznormale), je Eckpunkt Flächenparameter, Aussehen und Hervorhebung.

mod analysis_common;

use analysis_common::{centered_box, k, nurbs_cylinder_solid, nurbs_sphere_solid, placed_cylinder};
use planora_kernel::{BoolOp, Kernel, Solid, Surface};
use planora_math::{DMat4, DVec2, DVec3};
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::analysis::{
    AnalysisBody, AnalysisData, AnalysisLimits, AnalysisVertex, FACE_CONE, FACE_CYLINDER,
    FACE_MESH, FACE_NURBS, FACE_PLANE, GpuFace, build_analysis, degenerate_curvature_faces,
    face_draw_ranges, restyle_analysis,
};
use planora_render::{BodyRange, BodyStyle, FaceRef, Highlight, Palette, Pick};

fn options() -> TessellationOptions {
    TessellationOptions {
        chord_tolerance: 0.01,
    }
}

fn mesh_of(solid: &Solid) -> Mesh {
    tessellate(solid, &options()).unwrap()
}

/// Analyse eines einzelnen Körpers (Index 0, Platz 0) ohne Hervorhebung.
fn analyse(solid: &Solid, mesh: &Mesh) -> AnalysisData {
    analyse_with(solid, mesh, &AnalysisLimits::default())
}

fn analyse_with(solid: &Solid, mesh: &Mesh, limits: &AnalysisLimits) -> AnalysisData {
    build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh,
            solid: Some(solid),
            slot: 0,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        limits,
    )
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn xyz(v: [f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

/// Die Eckpunkt-Indizes der Fläche `range` im Netz.
fn corners(mesh: &Mesh, range: &planora_mesh::FaceRange) -> Vec<usize> {
    let first = range.first_index as usize;
    mesh.indices[first..first + range.index_count as usize]
        .iter()
        .map(|&i| i as usize)
        .collect()
}

#[test]
fn layouts() {
    assert_eq!(std::mem::size_of::<GpuFace>(), 128);
    assert_eq!(std::mem::size_of::<AnalysisVertex>(), 80);
}

#[test]
fn only_analysed_bodies_enter_the_analysis() {
    let solids: Vec<Solid> = (0..3)
        .map(|i| {
            k().transform(
                &k().make_box(DVec3::new(1.0, 2.0, 3.0)).unwrap(),
                &DMat4::from_translation(DVec3::X * (5.0 * i as f64)),
            )
            .unwrap()
        })
        .collect();
    let meshes: Vec<Mesh> = solids.iter().map(mesh_of).collect();
    let data = build_analysis(
        &[AnalysisBody {
            body: 1,
            mesh: &meshes[1],
            solid: Some(&solids[1]),
            slot: 3,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    assert_eq!(data.bodies, vec![1]);
    assert_eq!(data.vertices.len(), meshes[1].positions.len());
    assert_eq!(data.indices.len(), meshes[1].indices.len());
    assert!(data.vertices.iter().all(|v| v.slot == 3));
    assert!(
        data.indices
            .iter()
            .all(|&i| (i as usize) < data.vertices.len())
    );
    for (v, p) in data.vertices.iter().zip(&meshes[1].positions) {
        assert_eq!(v.position, f3(*p));
    }
}

#[test]
fn face_table_kinds_and_parameters() {
    let cylinder = k().make_cylinder(5.0, 12.0).unwrap();
    let data = analyse(&cylinder, &mesh_of(&cylinder));
    let mantles: Vec<&GpuFace> = data
        .faces
        .iter()
        .filter(|f| f.kind == FACE_CYLINDER)
        .collect();
    assert_eq!(mantles.len(), 1);
    let (_, mantle) = cylinder
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let Surface::Cylinder { frame, radius } = &mantle.surface else {
        unreachable!()
    };
    assert_eq!(mantles[0].a, *radius as f32);
    assert_eq!(xyz(mantles[0].z), f3(frame.z));
    assert_eq!(xyz(mantles[0].origin), f3(frame.origin));
    assert_eq!(
        data.faces.iter().filter(|f| f.kind == FACE_PLANE).count(),
        2,
        "two caps"
    );

    let cone = k().make_cone(5.0, 12.0).unwrap();
    let data = analyse(&cone, &mesh_of(&cone));
    let (_, mantle) = cone
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .unwrap();
    let Surface::Cone { radius, slope, .. } = &mantle.surface else {
        unreachable!()
    };
    let row = data.faces.iter().find(|f| f.kind == FACE_CONE).unwrap();
    assert_eq!(row.a, *radius as f32);
    assert_eq!(row.b, *slope as f32);
}

#[test]
fn orientation_follows_same_sense() {
    let block = k()
        .transform(
            &k().make_box(DVec3::new(20.0, 20.0, 10.0)).unwrap(),
            &DMat4::from_translation(DVec3::new(-10.0, -10.0, -5.0)),
        )
        .unwrap();
    let pin = k()
        .transform(
            &k().make_cylinder(3.0, 20.0).unwrap(),
            &DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0)),
        )
        .unwrap();
    let solid = k().boolean(&block, &pin, BoolOp::Difference).unwrap();
    let mesh = mesh_of(&solid);
    let data = analyse(&solid, &mesh);
    let inner: Vec<&GpuFace> = data
        .faces
        .iter()
        .filter(|f| f.kind == FACE_CYLINDER)
        .collect();
    assert_eq!(inner.len(), 1, "one inner mantle");
    assert_eq!(inner[0].sign, -1.0);
    assert_normals_follow_sign(&solid, &mesh, &data);
}

#[test]
fn nurbs_orientation_follows_same_sense() {
    let solid = k()
        .boolean(
            &centered_box(),
            &placed_cylinder(0.3, 0.0),
            BoolOp::Difference,
        )
        .unwrap();
    let mesh = mesh_of(&solid);
    let data = analyse(&solid, &mesh);
    let inner: Vec<&GpuFace> = data.faces.iter().filter(|f| f.kind == FACE_NURBS).collect();
    assert!(!inner.is_empty(), "inner NURBS mantle");
    assert!(
        solid
            .faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)) && !f.same_sense),
        "fixture has a NURBS face with same_sense == false"
    );
    assert!(inner.iter().any(|f| f.sign == -1.0));
    assert_normals_follow_sign(&solid, &mesh, &data);
}

/// Für jede Fläche und jeden ihrer Eckpunkte: `sign · Surface::normal(uv)` zeigt wie die
/// Netznormale (NURBS: `uv` zurück um den ersten Knoten verschoben).
fn assert_normals_follow_sign(solid: &Solid, mesh: &Mesh, data: &AnalysisData) {
    for range in &mesh.face_ranges {
        let surface = &solid.faces[range.face].surface;
        let shift = match surface {
            Surface::Nurbs(d) => DVec2::new(
                d.surface().knots_u().knots()[0],
                d.surface().knots_v().knots()[0],
            ),
            _ => DVec2::ZERO,
        };
        for i in corners(mesh, range) {
            let v = &data.vertices[i];
            let row = &data.faces[v.face as usize];
            let uv = DVec2::new(v.uv[0] as f64, v.uv[1] as f64) + shift;
            let n = surface.normal(uv.x, uv.y) * row.sign as f64;
            let dot = n.dot(mesh.normals[i]);
            assert!(dot > 0.999, "vertex {i}: dot {dot}");
        }
    }
}

#[test]
fn nurbs_face_stores_homogeneous_controls() {
    let solid = nurbs_sphere_solid(6.0);
    let mesh = mesh_of(&solid);
    let data = analyse(&solid, &mesh);
    let (_, face) = solid.faces.iter().next().unwrap();
    let Surface::Nurbs(d) = &face.surface else {
        panic!("sphere face is not NURBS")
    };
    let s = d.surface();
    let (nu, nv) = s.counts();
    assert_eq!(data.faces.len(), 1);
    let row = &data.faces[0];
    assert_eq!(row.kind, FACE_NURBS);
    assert_eq!(
        row.nurbs_dims,
        [
            s.degree_u() as u32,
            s.degree_v() as u32,
            nu as u32,
            nv as u32
        ]
    );
    assert_eq!(data.controls.len(), nu * nv);
    let o = d.frame().origin;
    assert_eq!(xyz(row.origin), f3(o));
    // Pol-Maß des Kernels (ganzes Steuernetz) für den Pol-Test des Shaders.
    assert_eq!(row.a, planora_kernel::curvature::pole_scale(d) as f32);
    let close = |a: f32, b: f64| (a as f64 - b).abs() <= 1e-6 * b.abs().max(1.0);
    for i in 0..nu {
        for j in 0..nv {
            let w = s.weight_at(i, j);
            let p = (s.control_at(i, j) - o) * w;
            let c = data.controls[row.nurbs[0] as usize + i * nv + j];
            assert!(
                close(c[0], p.x) && close(c[1], p.y) && close(c[2], p.z) && close(c[3], w),
                "control ({i}, {j}): {c:?} vs {p} {w}"
            );
        }
    }
    let (ku, kv) = (s.knots_u().knots(), s.knots_v().knots());
    assert_eq!(data.knots[row.nurbs[1] as usize], 0.0);
    assert_eq!(data.knots[row.nurbs[2] as usize], 0.0);
    assert_eq!(
        data.knots[row.nurbs[1] as usize + ku.len() - 1],
        (ku[ku.len() - 1] - ku[0]) as f32
    );
    assert_eq!(
        data.knots[row.nurbs[2] as usize + kv.len() - 1],
        (kv[kv.len() - 1] - kv[0]) as f32
    );
    assert_eq!(row.nurbs[3] & 1, 1, "periodic in u");
    assert_eq!(row.nurbs[3] & 2, 0, "not periodic in v");
    for (v, uv) in data.vertices.iter().zip(&mesh.uvs) {
        let want = *uv - DVec2::new(ku[0], kv[0]);
        assert_eq!(v.uv, [want.x as f32, want.y as f32]);
    }
}

#[test]
fn too_large_nurbs_falls_back_to_mesh() {
    let solid = nurbs_sphere_solid(6.0);
    let mesh = mesh_of(&solid);
    for limits in [
        AnalysisLimits {
            max_total_controls: 4,
            ..AnalysisLimits::default()
        },
        AnalysisLimits {
            max_degree: 1,
            ..AnalysisLimits::default()
        },
    ] {
        let data = analyse_with(&solid, &mesh, &limits);
        assert_eq!(data.faces.len(), 1);
        assert_eq!(data.faces[0].kind, FACE_MESH, "{limits:?}");
        assert_eq!(data.fallback_faces, 1, "{limits:?}");
        assert_eq!(data.body_fallbacks, vec![(1, 0)], "{limits:?}");
        assert!(data.controls.is_empty(), "{limits:?}");
        assert!(data.knots.is_empty(), "{limits:?}");
        assert_eq!(data.pole_faces, 0, "{limits:?}");
    }
}

#[test]
fn mesh_body_uses_mesh_normals() {
    let mut mesh = mesh_of(&k().make_box(DVec3::new(1.0, 2.0, 3.0)).unwrap());
    mesh.uvs.clear();
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: None,
            slot: 0,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    assert_eq!(data.faces.len(), 1);
    assert_eq!(data.faces[0].kind, FACE_MESH);
    assert_eq!(data.fallback_faces, 0);
    assert_eq!(data.vertices.len(), mesh.positions.len());
    for (v, n) in data.vertices.iter().zip(&mesh.normals) {
        assert_eq!(v.face, 0);
        assert_eq!(v.normal, f3(*n));
    }
}

#[test]
fn solid_without_uvs_is_a_mesh_body() {
    let solid = k().make_box(DVec3::new(1.0, 2.0, 3.0)).unwrap();
    let mut mesh = mesh_of(&solid);
    mesh.uvs.clear();
    let data = analyse(&solid, &mesh);
    assert_eq!(data.faces.len(), 1);
    assert_eq!(data.faces[0].kind, FACE_MESH);
    assert_eq!(data.fallback_faces, 0);
    assert_eq!(data.vertices.len(), mesh.positions.len());
    for (v, n) in data.vertices.iter().zip(&mesh.normals) {
        assert_eq!(v.face, 0);
        assert_eq!(v.normal, f3(*n));
    }
}

#[test]
fn hidden_body_is_skipped() {
    let mesh = Mesh::default();
    let solid = k().make_box(DVec3::ONE).unwrap();
    let data = analyse(&solid, &mesh);
    assert!(data.bodies.is_empty());
    assert!(data.vertices.is_empty());
    assert!(data.indices.is_empty());
    assert!(data.faces.is_empty());
}

#[test]
fn selected_face_gets_tint_not_color() {
    let solid = k().make_box(DVec3::new(1.0, 2.0, 3.0)).unwrap();
    let mesh = mesh_of(&solid);
    let body_color = [0.1, 0.6, 0.2, 1.0];
    let styles = [BodyStyle {
        base: Some((body_color, 0.35)),
        ..BodyStyle::default()
    }];
    let chosen = mesh.face_ranges[2];
    let highlight = Highlight {
        hover: None,
        selected: Some(Pick::Face(FaceRef {
            body: 0,
            face: chosen.face,
        })),
    };
    let palette = Palette::dark();
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(&solid),
            slot: 0,
        }],
        &highlight,
        &[],
        &styles,
        &palette,
        &AnalysisLimits::default(),
    );
    let fs = palette.face_selected;
    let picked = corners(&mesh, &chosen);
    for (i, v) in data.vertices.iter().enumerate() {
        assert_eq!(v.color, body_color, "vertex {i}");
        assert_eq!(v.gloss, 0.35, "vertex {i}");
        if picked.contains(&i) {
            assert_eq!(v.tint, [fs[0], fs[1], fs[2], 0.5], "vertex {i}");
        } else {
            assert_eq!(v.tint, [0.0; 4], "vertex {i}");
        }
    }
}

#[test]
fn uv_bounds_cover_face_vertices() {
    let solids = [
        k().make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap(),
        k().make_cylinder(5.0, 12.0).unwrap(),
        k().make_cone(5.0, 12.0).unwrap(),
        k().make_sphere(7.0).unwrap(),
        nurbs_cylinder_solid(5.0, 12.0),
        nurbs_sphere_solid(6.0),
    ];
    for (n, solid) in solids.iter().enumerate() {
        let data = analyse(solid, &mesh_of(solid));
        assert!(!data.vertices.is_empty(), "body {n}");
        for (i, v) in data.vertices.iter().enumerate() {
            let row = &data.faces[v.face as usize];
            for c in 0..2 {
                assert!(
                    row.uv_min[c] <= v.uv[c] && v.uv[c] <= row.uv_max[c],
                    "body {n} vertex {i}: {:?} outside {:?}..{:?}",
                    v.uv,
                    row.uv_min,
                    row.uv_max
                );
            }
        }
    }
}

#[test]
fn nurbs_sphere_counts_pole_faces() {
    let nurbs = nurbs_sphere_solid(6.0);
    let data = analyse(&nurbs, &mesh_of(&nurbs));
    assert_eq!(data.pole_faces, 1);
    assert_eq!(data.body_fallbacks, vec![(0, 1)]);
    let sphere = k().make_sphere(6.0).unwrap();
    assert_eq!(analyse(&sphere, &mesh_of(&sphere)).pole_faces, 0);
    let cylinder = nurbs_cylinder_solid(5.0, 12.0);
    assert_eq!(analyse(&cylinder, &mesh_of(&cylinder)).pole_faces, 0);
    let cylinder = k().make_cylinder(5.0, 12.0).unwrap();
    assert_eq!(analyse(&cylinder, &mesh_of(&cylinder)).pole_faces, 0);
}

#[test]
fn restyle_changes_only_colors() {
    let solids = [
        k().make_box(DVec3::new(1.0, 2.0, 3.0)).unwrap(),
        nurbs_sphere_solid(6.0),
    ];
    let meshes: Vec<Mesh> = solids.iter().map(mesh_of).collect();
    let bodies: Vec<AnalysisBody<'_>> = (0..2)
        .map(|n| AnalysisBody {
            body: n,
            mesh: &meshes[n],
            solid: Some(&solids[n]),
            slot: n as u32,
        })
        .collect();
    let styles = [
        BodyStyle {
            base: Some(([0.2, 0.3, 0.4, 1.0], 1.0)),
            ..BodyStyle::default()
        },
        BodyStyle::default(),
    ];
    let palette = Palette::dark();
    let limits = AnalysisLimits::default();
    let mut data = build_analysis(
        &bodies,
        &Highlight::default(),
        &[],
        &styles,
        &palette,
        &limits,
    );
    let before = data.clone();
    let chosen = meshes[1].face_ranges[0];
    let highlight = Highlight {
        hover: Some(Pick::Face(FaceRef {
            body: 0,
            face: meshes[0].face_ranges[1].face,
        })),
        selected: Some(Pick::Face(FaceRef {
            body: 1,
            face: chosen.face,
        })),
    };
    restyle_analysis(&mut data, &bodies, &highlight, &[], &styles, &palette);

    assert_eq!(data.indices, before.indices);
    assert_eq!(data.faces, before.faces);
    assert_eq!(data.controls, before.controls);
    assert_eq!(data.knots, before.knots);
    assert_eq!(data.bodies, before.bodies);
    for (a, b) in data.vertices.iter().zip(&before.vertices) {
        assert_eq!(
            (a.position, a.normal, a.uv, a.face, a.slot),
            (b.position, b.normal, b.uv, b.face, b.slot)
        );
    }
    let base = meshes[0].positions.len();
    let fs = palette.face_selected;
    for i in corners(&meshes[1], &chosen) {
        assert_eq!(data.vertices[base + i].tint, [fs[0], fs[1], fs[2], 0.5]);
    }

    let fresh = build_analysis(&bodies, &highlight, &[], &styles, &palette, &limits);
    assert_eq!(data.vertices, fresh.vertices);
    assert_eq!(data.faces, fresh.faces);
    assert_eq!(data.indices, fresh.indices);
}

#[test]
fn face_draw_ranges_skip_analysed_bodies() {
    let range = |body: usize, first_index: u32, index_count: u32| BodyRange {
        body,
        first_index,
        index_count,
        bounds: (glam_zero(), glam_zero()),
        color: [1.0; 4],
        cap: true,
    };
    let bodies = [range(0, 0, 6), range(1, 6, 6), range(2, 12, 18)];
    assert_eq!(face_draw_ranges(&bodies, &[1]), vec![0..6, 12..30]);
    assert_eq!(face_draw_ranges(&bodies, &[]), vec![0..30]);
    assert!(face_draw_ranges(&bodies, &[0, 1, 2]).is_empty());
}

/// Zebra Task 5: am Pol (Kugel, NURBS-Kugel) und an der Kegelspitze bekommt jedes Dreieck eine
/// eigene Kopie der Ecke mit dem mittleren `u` der beiden anderen Ecken; Lage, Netznormale,
/// `v`, Fläche und Aussehen bleiben. Ebene Körper bekommen keine Kopien.
#[test]
fn singular_corners_get_one_copy_per_triangle() {
    let bodies = [
        ("sphere", k().make_sphere(10.0).unwrap()),
        ("cone", k().make_cone(4.0, 6.0).unwrap()),
        ("nurbs sphere", nurbs_sphere_solid(10.0)),
    ];
    for (name, solid) in &bodies {
        let mesh = mesh_of(solid);
        let data = analyse(solid, &mesh);
        let copies = &data.vertex_copies;
        assert!(
            !copies.is_empty(),
            "{name}: pole/apex corners must be copied"
        );
        assert_eq!(
            data.vertices.len(),
            mesh.positions.len() + copies.len(),
            "{name}: copies follow the mesh points"
        );
        assert_eq!(data.indices.len(), mesh.indices.len());
        for (k, &(copy, original)) in copies.iter().enumerate() {
            assert_eq!(
                copy as usize,
                mesh.positions.len() + k,
                "{name}: copy order"
            );
            let (c, o) = (
                &data.vertices[copy as usize],
                &data.vertices[original as usize],
            );
            assert_eq!(
                (c.position, c.normal, c.uv[1], c.face, c.slot),
                (o.position, o.normal, o.uv[1], o.face, o.slot),
                "{name}: only u changes"
            );
            assert_eq!((c.color, c.gloss, c.tint), (o.color, o.gloss, o.tint));
            // Genau ein Dreieck nutzt die Kopie; ihr u ist das Mittel der beiden anderen Ecken.
            let uses: Vec<usize> = (0..data.indices.len())
                .filter(|&i| data.indices[i] == copy)
                .collect();
            assert_eq!(uses.len(), 1, "{name}: one triangle per copy");
            let t = uses[0] / 3 * 3;
            let others: Vec<u32> = (t..t + 3)
                .filter(|&i| i != uses[0])
                .map(|i| data.indices[i])
                .collect();
            let mean = 0.5
                * (data.vertices[others[0] as usize].uv[0]
                    + data.vertices[others[1] as usize].uv[0]);
            assert_eq!(c.uv[0], mean, "{name}: copy takes the mean u");
            // Das Original (Netzpunkt an der Entartung) wird nicht mehr gezeichnet.
            assert!(
                !data.indices.contains(&original),
                "{name}: the shared pole point is replaced in every triangle"
            );
        }
        // Die Kopien gehören zu genau den Netzpunkten an Pol bzw. Spitze.
        for &(_, original) in copies {
            let p = DVec3::from_array(data.vertices[original as usize].position.map(f64::from));
            let at_tip = if *name == "cone" {
                (p - DVec3::new(0.0, 0.0, 6.0)).length() < 1e-6
            } else {
                (p.z.abs() - 10.0).abs() < 1e-6 && p.truncate().length() < 1e-6
            };
            assert!(at_tip, "{name}: copied point {p} is not at a pole/apex");
        }
    }
    let solid = centered_box();
    let mesh = mesh_of(&solid);
    assert!(analyse(&solid, &mesh).vertex_copies.is_empty());
}

/// Neues Aussehen erreicht auch die Kopien an den Polen (wie beim Bau).
#[test]
fn restyle_reaches_pole_copies() {
    let solid = k().make_sphere(10.0).unwrap();
    let mesh = mesh_of(&solid);
    let bodies = [AnalysisBody {
        body: 0,
        mesh: &mesh,
        solid: Some(&solid),
        slot: 0,
    }];
    let palette = Palette::dark();
    let highlight = Highlight {
        hover: None,
        selected: Some(Pick::Face(FaceRef {
            body: 0,
            face: mesh.face_ranges[0].face,
        })),
    };
    let built = build_analysis(
        &bodies,
        &highlight,
        &[],
        &[],
        &palette,
        &AnalysisLimits::default(),
    );
    let mut data = analyse(&solid, &mesh);
    restyle_analysis(&mut data, &bodies, &highlight, &[], &[], &palette);
    assert!(!data.vertex_copies.is_empty());
    assert_eq!(data.vertices, built.vertices);
    let (copy, _) = data.vertex_copies[0];
    assert_ne!(data.vertices[copy as usize].tint, [0.0; 4]);
}

fn glam_zero() -> glam::Vec3 {
    glam::Vec3::ZERO
}

/// Krümmung Task 5: Flächen mit entarteter Krümmung an mindestens einem Netzpunkt (Kegelspitze).
/// Analytische Kugelpole sind nicht entartet, NURBS-Pole seit TP 10 Paket 3 Task 5 auch nicht
/// mehr (Grenzwert aus der Nachbarschaft); Netzkörper zählen nicht.
#[test]
fn degenerate_curvature_faces_counts_poles_and_apex() {
    let count = |solid: &Solid| {
        let mesh = mesh_of(solid);
        degenerate_curvature_faces(&AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(solid),
            slot: 0,
        })
    };
    assert_eq!(
        count(&nurbs_sphere_solid(6.0)),
        0,
        "NURBS sphere poles have a limit"
    );
    assert_eq!(count(&k().make_cone(4.0, 6.0).unwrap()), 1, "cone apex");
    assert_eq!(count(&k().make_sphere(5.0).unwrap()), 0, "analytic sphere");
    assert_eq!(count(&k().make_cylinder(2.0, 3.0).unwrap()), 0, "cylinder");
    assert_eq!(count(&k().make_box(DVec3::ONE).unwrap()), 0, "box");
    let cone = k().make_cone(4.0, 6.0).unwrap();
    let mesh = mesh_of(&cone);
    let mesh_body = degenerate_curvature_faces(&AnalysisBody {
        body: 0,
        mesh: &mesh,
        solid: None,
        slot: 0,
    });
    assert_eq!(mesh_body, 0, "mesh bodies have no exact curvature");
}

/// TP 10 Paket 3 Task 5 (P3-3): Eckenwerte nur für den Rückfall ohne Speicherpuffer; dann je
/// Eckpunkt (auch die Kopien an den Polen) die exakte Normale nach außen und die Krümmung, an
/// den NURBS-Polen der Grenzwert (Achse, 1/R).
#[test]
fn vertex_evals_only_for_fallback_and_exact_at_poles() {
    let r = 6.0;
    let sphere = nurbs_sphere_solid(r);
    let mesh = mesh_of(&sphere);
    assert!(
        analyse(&sphere, &mesh).vertex_evals.is_empty(),
        "exact path keeps none"
    );
    let data = analyse_with(
        &sphere,
        &mesh,
        &AnalysisLimits {
            vertex_evals: true,
            ..AnalysisLimits::default()
        },
    );
    assert_eq!(data.vertex_evals.len(), data.vertices.len());
    assert!(!data.vertex_copies.is_empty());
    for (v, e) in data.vertices.iter().zip(&data.vertex_evals) {
        let p = glam::Vec3::from(v.position);
        let n = glam::Vec3::from(e.normal);
        assert!(
            n.cross(p.normalize()).length() <= 1e-5 && n.dot(p) > 0.0,
            "vertex normal {n} at {p}"
        );
        for k in [e.k1, e.k2] {
            assert!(
                (k - 1.0 / r as f32).abs() <= 1e-5,
                "vertex curvature {e:?} at {p}"
            );
        }
    }
    // Kegelspitze: keine Normale (Netznormale), Krümmung NaN (grau).
    let cone = k().make_cone(4.0, 6.0).unwrap();
    let cone_mesh = mesh_of(&cone);
    let data = analyse_with(
        &cone,
        &cone_mesh,
        &AnalysisLimits {
            vertex_evals: true,
            ..AnalysisLimits::default()
        },
    );
    let (copy, _) = data.vertex_copies[0];
    let apex = data.vertex_evals[copy as usize];
    assert_eq!(apex.normal, [0.0; 3], "apex has no limit normal");
    assert!(
        apex.k1.is_nan() && apex.k2.is_nan(),
        "apex curvature: {apex:?}"
    );
}

/// Größe der Eckenwert-Textur: Breite 4096 oder die Grenze des Geräts, sonst grau.
#[test]
fn vertex_eval_texture_size_follows_device_limits() {
    use planora_render::gpu::{vertex_eval_size, vertex_eval_texels};
    assert_eq!(vertex_eval_size(0, 8192), Some((4096, 1)));
    assert_eq!(vertex_eval_size(4097, 8192), Some((4096, 2)));
    assert_eq!(vertex_eval_size(5000, 2048), Some((2048, 3)));
    assert_eq!(vertex_eval_size(2048 * 2048 + 1, 2048), None);
    let evals = [
        planora_render::analysis::VertexEval {
            normal: [0.0, 0.0, 1.0],
            k1: 0.5,
            k2: -0.25,
        },
        planora_render::analysis::VertexEval::NONE,
    ];
    let texels = vertex_eval_texels(&evals, 2, 2);
    assert_eq!(texels.len(), 8);
    assert_eq!(texels[0], [0.0, 0.0, 1.0, 0.5]);
    assert_eq!(texels[4], [-0.25, 1.0, 0.0, 0.0]);
    assert_eq!(texels[1], [0.0; 4]);
    assert_eq!(texels[5], [0.0; 4], "no curvature: invalid flag");
}
