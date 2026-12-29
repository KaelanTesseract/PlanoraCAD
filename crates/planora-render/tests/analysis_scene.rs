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
            curvature: None,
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
            curvature: None,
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
            curvature: None,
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
        selected: [Pick::Face(FaceRef {
            body: 0,
            face: chosen.face,
        })]
        .into(),
        previews: Default::default(),
    };
    let palette = Palette::dark();
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: Some(&solid),
            slot: 0,
            curvature: None,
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
            curvature: None,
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
        selected: [Pick::Face(FaceRef {
            body: 1,
            face: chosen.face,
        })]
        .into(),
        previews: Default::default(),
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
        front: false,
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
        curvature: None,
    }];
    let palette = Palette::dark();
    let highlight = Highlight {
        hover: None,
        selected: [Pick::Face(FaceRef {
            body: 0,
            face: mesh.face_ranges[0].face,
        })]
        .into(),
        previews: Default::default(),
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
            curvature: None,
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
        curvature: None,
    });
    assert_eq!(mesh_body, 0, "mesh bodies have no exact curvature");
}

/// TP 10 Nacharbeit Task 7 (N6): Ein Netzkörper ohne mitgegebene Krümmung bekommt ungültige
/// Werte an allen Ecken; `build_analysis` rechnet die Krümmung nie selbst.
#[test]
fn mesh_body_without_curvature_gets_invalid_k() {
    use planora_render::analysis::{VERTEX_INVALID_K, mesh_curvature_runs};
    let cone = k().make_cone(4.0, 6.0).unwrap();
    let mesh = mesh_of(&cone);
    let data = build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh: &mesh,
            solid: None,
            slot: 0,
            curvature: None,
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &AnalysisLimits::default(),
    );
    assert!(!data.vertices.is_empty());
    assert!(data.vertices.iter().all(|v| v.uv == [VERTEX_INVALID_K; 2]));
    assert_eq!(mesh_curvature_runs(), 0);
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

/// Zeile der Fläche `face` (Index in `mesh.face_ranges` = Zeile bei einem Körper).
fn row_of(
    mesh: &Mesh,
    data: &AnalysisData,
    face: planora_kernel::Id<planora_kernel::Face>,
) -> GpuFace {
    let i = mesh
        .face_ranges
        .iter()
        .position(|r| r.face == face)
        .expect("face in the mesh");
    data.faces[i]
}

/// TP 10 Paket 3 Task 6 (P3-4): Grad 9 × 3 (höchster Grad des Kernels) läuft exakt auf der
/// Grafikkarte, keine Fläche über der Grenze.
#[test]
fn degree_nine_nurbs_is_exact() {
    let (solid, id) = analysis_common::degree_nine_box();
    let mesh = mesh_of(&solid);
    let data = analyse(&solid, &mesh);
    let row = row_of(&mesh, &data, id);
    assert_eq!(row.kind, FACE_NURBS);
    assert_eq!(row.nurbs_dims, [9, 3, 10, 4]);
    assert_eq!(data.fallback_faces, 0);
    assert!(
        data.over_limit_faces.is_empty(),
        "{:?}",
        data.over_limit_faces
    );
}

/// TP 10 Paket 3 Task 6 (P3-4): über dem Grad der Grenze (Test-Grenze 8) rechnet die Fläche mit
/// der Netznormale und steht mit Körper und Kennung in `over_limit_faces` (Meldung je Fläche).
#[test]
fn degree_over_limit_falls_back_with_face_message() {
    let (solid, id) = analysis_common::degree_nine_box();
    let mesh = mesh_of(&solid);
    let limits = AnalysisLimits {
        max_degree: 8,
        ..AnalysisLimits::default()
    };
    let data = analyse_with(&solid, &mesh, &limits);
    assert_eq!(row_of(&mesh, &data, id).kind, FACE_MESH);
    assert_eq!(data.fallback_faces, 1);
    assert_eq!(data.over_limit_faces, vec![(0, id)]);
}

/// TP 10 Paket 3 Task 6 (P3-4): jede Fläche, die der Kernel bauen kann, passt vom Grad her auf
/// die Grafikkarte; eine spätere Anhebung im Kernel läuft so nicht still auf die GPU-Grenze.
/// Die Felder der de-Boor-Auswertung im Shader haben `MAX_GPU_DEGREE + 1` Plätze.
#[test]
fn gpu_degree_covers_the_kernel() {
    use planora_render::analysis::{MAX_GPU_DEGREE, SURFACE_EVAL_WGSL};
    let gpu = std::hint::black_box(MAX_GPU_DEGREE);
    let kernel = planora_math::nurbs::MAX_DEGREE;
    assert!(
        gpu >= kernel,
        "GPU degree {gpu} below kernel degree {kernel}"
    );
    assert_eq!(gpu, 10);
    assert!(SURFACE_EVAL_WGSL.contains(&format!("const MAX_GPU_DEGREE: u32 = {MAX_GPU_DEGREE}u;")));
    let slots = format!("array<f32, {}>", MAX_GPU_DEGREE + 1);
    assert!(
        SURFACE_EVAL_WGSL.contains(&slots),
        "surface_eval.wgsl needs `{slots}`"
    );
    assert!(
        !SURFACE_EVAL_WGSL.contains("array<f32, 8>"),
        "no array sized for the old degree 7"
    );
}

/// TP 10 Paket 3 Task 6 (P3-6): passt die Analyse nicht ganz auf die Grafikkarte, kommen die
/// Körper in ihrer Reihenfolge hoch, bis ein Puffer voll ist; die übrigen sind „zu groß“. Das
/// Gekürzte ist ein Anfang aller Puffer: die Rückfall-Textur (`vertex_evals`) bleibt Ecke für
/// Ecke bei ihren Eckpunkten, Indizes und Steuerpunkt-Verweise bleiben gültig.
#[test]
fn upload_plan_takes_the_bodies_that_fit_in_order() {
    use planora_render::analysis::plan_upload;
    let sphere = nurbs_sphere_solid(6.0);
    let (nine, nine_face) = analysis_common::degree_nine_box();
    let cube = centered_box();
    let solids = [&sphere, &nine, &cube];
    let meshes: Vec<Mesh> = solids.iter().map(|s| mesh_of(s)).collect();
    let bodies: Vec<AnalysisBody> = solids
        .iter()
        .zip(&meshes)
        .enumerate()
        .map(|(i, (s, mesh))| AnalysisBody {
            body: i,
            mesh,
            solid: Some(*s),
            slot: 0,
            curvature: None,
        })
        .collect();
    let build = |limits: &AnalysisLimits| {
        build_analysis(
            &bodies,
            &Highlight::default(),
            &[],
            &[],
            &Palette::dark(),
            limits,
        )
    };
    // Grad-Grenze 8: die Deckfläche des zweiten Körpers ist über der Grenze.
    let limits = AnalysisLimits {
        max_degree: 8,
        vertex_evals: true,
        ..AnalysisLimits::default()
    };
    let full = build(&limits);
    assert_eq!(full.bodies, vec![0, 1, 2]);
    assert_eq!(full.body_ends.len(), 3);
    assert_eq!(full.vertex_evals.len(), full.vertices.len());
    let all = plan_upload(&full, &limits);
    assert_eq!(all.uploaded, vec![0, 1, 2]);
    assert!(all.too_large.is_empty());
    assert_eq!(all.over_limit_faces, vec![(1, nine_face)]);
    // Grenze genau so groß, dass die ersten zwei Körper passen.
    let two = full.body_ends[1];
    let vertex_bytes = two.vertices * std::mem::size_of::<AnalysisVertex>();
    let index_bytes = two.indices * 4;
    let small = AnalysisLimits {
        max_buffer_size: vertex_bytes.max(index_bytes) as u64,
        ..limits
    };
    let report = plan_upload(&full, &small);
    assert_eq!(report.uploaded, vec![0, 1]);
    assert_eq!(report.too_large, vec![2]);
    assert_eq!(report.over_limit_faces, vec![(1, nine_face)]);
    let mut cut = full.clone();
    cut.keep_bodies(report.uploaded.len());
    assert_eq!(cut.bodies, vec![0, 1]);
    assert_eq!(cut.body_fallbacks, full.body_fallbacks[..2].to_vec());
    assert_eq!(cut.body_ends, full.body_ends[..2].to_vec());
    assert_eq!(cut.vertices.len(), two.vertices);
    assert_eq!(cut.indices.len(), two.indices);
    assert_eq!(cut.faces.len(), two.faces);
    assert_eq!(cut.vertex_evals, full.vertex_evals[..two.vertices].to_vec());
    assert!(
        cut.indices
            .iter()
            .all(|&i| (i as usize) < cut.vertices.len())
    );
    assert!(
        cut.vertex_copies
            .iter()
            .all(|&(c, o)| (c as usize) < cut.vertices.len() && (o as usize) < cut.vertices.len())
    );
    assert!(
        cut.vertices
            .iter()
            .all(|v| (v.face as usize) < cut.faces.len())
    );
    for f in cut.faces.iter().filter(|f| f.kind == FACE_NURBS) {
        let n = (f.nurbs_dims[2] * f.nurbs_dims[3]) as usize;
        assert!(f.nurbs[0] as usize + n <= cut.controls.len());
        assert!((f.nurbs[2] as usize) < cut.knots.len());
    }
    assert_eq!(cut.over_limit_faces, vec![(1, nine_face)]);
    assert_eq!(plan_upload(&cut, &small).uploaded, vec![0, 1]);
    // Nicht einmal der erste Körper passt: nichts hoch, alle zu groß.
    let none = plan_upload(
        &full,
        &AnalysisLimits {
            max_buffer_size: 16,
            ..limits
        },
    );
    assert!(none.uploaded.is_empty());
    assert_eq!(none.too_large, vec![0, 1, 2]);
    assert!(none.over_limit_faces.is_empty());
}

/// TP 10 Nacharbeit Task 6 (N7): der Rückfall legt die Eckenwerte in eine Textur; passt sie nicht
/// unter `max_texture_dimension_2d`, ist der Körper „zu groß“, statt grau zu werden.
#[test]
fn upload_plan_respects_the_vertex_texture_limit() {
    use planora_render::analysis::plan_upload;
    use planora_render::gpu::vertex_eval_size;
    let sphere = nurbs_sphere_solid(6.0);
    let (nine, _) = analysis_common::degree_nine_box();
    // Dritter Körper (zweite Kugel): Mit seinen Eckenwerten passen alle drei nicht mehr unter die
    // kleinste Texturgrenze `dim`, unter die die ersten beiden passen (geprüft unten).
    let solids = [&sphere, &nine, &sphere];
    let meshes: Vec<Mesh> = solids.iter().map(|s| mesh_of(s)).collect();
    let bodies: Vec<AnalysisBody> = solids
        .iter()
        .zip(&meshes)
        .enumerate()
        .map(|(i, (s, mesh))| AnalysisBody {
            body: i,
            mesh,
            solid: Some(*s),
            slot: 0,
            curvature: None,
        })
        .collect();
    let limits = AnalysisLimits {
        max_degree: 8,
        vertex_evals: true,
        ..AnalysisLimits::default()
    };
    let full = build_analysis(
        &bodies,
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        &limits,
    );
    let two = full.body_ends[1].vertices;
    let dim = (1..=u32::MAX)
        .find(|&d| vertex_eval_size(two, d).is_some())
        .unwrap();
    assert!(
        vertex_eval_size(full.body_ends[2].vertices, dim).is_none(),
        "test needs a limit between body 2 and 3"
    );
    let small = AnalysisLimits {
        max_texture_dimension_2d: dim,
        ..limits
    };
    let report = plan_upload(&full, &small);
    assert_eq!(report.uploaded, vec![0, 1]);
    assert_eq!(report.too_large, vec![2]);
    let mut cut = full.clone();
    cut.keep_bodies(report.uploaded.len());
    // Keiner wird grau: die Eckenwerte der behaltenen Körper passen in die Textur.
    assert!(vertex_eval_size(cut.vertex_evals.len(), dim).is_some());
    // Ohne Rückfall ändert die Grenze nichts (keine Textur).
    let no_fallback = plan_upload(
        &full,
        &AnalysisLimits {
            vertex_evals: false,
            ..small
        },
    );
    assert_eq!(no_fallback.uploaded, vec![0, 1, 2]);
}

/// Netzkugel ohne Flächenparameter (Netzkörper wie nach einem Import: gemeinsame Ecken, nach
/// außen gewendet) mit Radius `r`, 48 Segmente, 24 Ringe.
fn mesh_sphere(r: f64) -> Mesh {
    let (segments, rings) = (48u32, 24u32);
    let mut positions = vec![DVec3::new(0.0, 0.0, r)];
    for i in 1..rings {
        let theta = std::f64::consts::PI * f64::from(i) / f64::from(rings);
        for j in 0..segments {
            let phi = std::f64::consts::TAU * f64::from(j) / f64::from(segments);
            positions.push(
                r * DVec3::new(
                    theta.sin() * phi.cos(),
                    theta.sin() * phi.sin(),
                    theta.cos(),
                ),
            );
        }
    }
    positions.push(DVec3::new(0.0, 0.0, -r));
    let south = (positions.len() - 1) as u32;
    let ring = |i: u32, j: u32| 1 + (i - 1) * segments + j % segments;
    let mut indices = Vec::new();
    for j in 0..segments {
        indices.extend([0, ring(1, j), ring(1, j + 1)]);
        indices.extend([south, ring(rings - 1, j + 1), ring(rings - 1, j)]);
    }
    for i in 1..rings - 1 {
        for j in 0..segments {
            let (a, b) = (ring(i, j), ring(i, j + 1));
            let (c, d) = (ring(i + 1, j), ring(i + 1, j + 1));
            indices.extend([a, c, b, b, c, d]);
        }
    }
    Mesh {
        normals: positions.iter().map(|p| p.normalize()).collect(),
        positions,
        indices,
        ..Mesh::default()
    }
}

fn analyse_mesh(mesh: &Mesh, limits: &AnalysisLimits) -> AnalysisData {
    build_analysis(
        &[AnalysisBody {
            body: 0,
            mesh,
            solid: None,
            slot: 0,
            curvature: Some(planora_render::analysis::mesh_vertex_curvatures(mesh)),
        }],
        &Highlight::default(),
        &[],
        &[],
        &Palette::dark(),
        limits,
    )
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// TP 10 Paket 3 Task 10 (P3-14): Netzkörper tragen auf dem exakten Weg die diskreten
/// Hauptkrümmungen ihrer Ecken in `uv` (Zeile `FACE_MESH` mit `a = MESH_VERTEX_CURVATURE`); die
/// Normale bleibt die Netznormale.
#[test]
fn mesh_body_vertices_carry_discrete_curvature() {
    use planora_render::analysis::{MESH_VERTEX_CURVATURE, VERTEX_INVALID_K};
    let mesh = mesh_sphere(5.0);
    let data = analyse_mesh(&mesh, &AnalysisLimits::default());
    assert_eq!(data.faces.len(), 1);
    assert_eq!(data.faces[0].kind, FACE_MESH);
    assert_eq!(data.faces[0].a, MESH_VERTEX_CURVATURE);
    assert!(data.vertex_evals.is_empty(), "no texture on the exact path");
    assert_eq!(data.vertices.len(), mesh.positions.len());
    let want = planora_kernel::mesh_curvature::vertex_curvatures(&mesh.positions, &tris(&mesh));
    for (v, c) in data.vertices.iter().zip(&want) {
        if c.is_finite() {
            assert_eq!(v.uv, [c.k1 as f32, c.k2 as f32]);
        } else {
            assert_eq!(v.uv, [VERTEX_INVALID_K; 2]);
        }
    }
    let valid: Vec<&AnalysisVertex> = data
        .vertices
        .iter()
        .filter(|v| v.uv[0] < VERTEX_INVALID_K)
        .collect();
    assert_eq!(valid.len(), data.vertices.len(), "closed sphere");
    let k1 = median(valid.iter().map(|v| v.uv[0]).collect());
    let k2 = median(valid.iter().map(|v| v.uv[1]).collect());
    assert!(
        (k1 - 0.2).abs() < 0.02 && (k2 - 0.2).abs() < 0.02,
        "{k1} {k2}"
    );
    for (v, n) in data.vertices.iter().zip(&mesh.normals) {
        assert_eq!(v.normal, f3(*n));
    }
}

/// Im Rückfall ohne Speicherpuffer kommen dieselben Werte in die Eckentextur (`vertex_evals`),
/// Randecken ohne Wert (grau).
#[test]
fn mesh_body_vertex_evals_hold_discrete_curvature() {
    let mesh = mesh_sphere(5.0);
    let limits = AnalysisLimits {
        vertex_evals: true,
        ..AnalysisLimits::default()
    };
    let data = analyse_mesh(&mesh, &limits);
    assert_eq!(data.vertex_evals.len(), data.vertices.len());
    let want = planora_kernel::mesh_curvature::vertex_curvatures(&mesh.positions, &tris(&mesh));
    for (e, c) in data.vertex_evals.iter().zip(&want) {
        assert_eq!(e.normal, [0.0; 3], "mesh normal");
        if c.is_finite() {
            assert_eq!((e.k1, e.k2), (c.k1 as f32, c.k2 as f32));
        } else {
            assert!(e.k1.is_nan() && e.k2.is_nan());
        }
    }
    assert!(want.iter().all(|c| c.is_finite()), "closed sphere");
    // Offenes Netz: die Randecken bleiben ohne Wert.
    let mut open = mesh.clone();
    open.indices.truncate(open.indices.len() - 3);
    let data = analyse_mesh(&open, &limits);
    assert!(data.vertex_evals.iter().any(|e| e.k1.is_nan()));
}

fn tris(mesh: &Mesh) -> Vec<[u32; 3]> {
    mesh.indices.as_chunks::<3>().0.to_vec()
}
