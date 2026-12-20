use planora_kernel::*;
use planora_math::DVec3;
use planora_mesh::*;
use planora_render::*;

fn box_mesh() -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 3.0, 4.0))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

#[test]
fn scene_copies_all_vertices_and_indices() {
    let mesh = box_mesh();
    let scene = build_scene(&[&mesh], &Highlight::default(), &Palette::dark());
    assert_eq!(scene.face_vertices.len(), mesh.positions.len());
    assert_eq!(scene.face_indices, mesh.indices);
    let expected_line_vertices: usize = mesh
        .edge_lines
        .iter()
        .map(|l| (l.points.len() - 1) * 2)
        .sum();
    assert_eq!(scene.line_vertices.len(), expected_line_vertices);
}

#[test]
fn selected_face_gets_selected_color_and_others_stay_base() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let face = mesh.face_ranges[0].face;
    let hl = Highlight {
        hover: None,
        selected: [Pick::Face(FaceRef { body: 0, face })].into(),
        previews: Default::default(),
    };
    let scene = build_scene(&[&mesh], &hl, &palette);
    let color_of = |range: &FaceRange| {
        let i = mesh.indices[range.first_index as usize] as usize;
        scene.face_vertices[i].color
    };
    assert_eq!(color_of(&mesh.face_ranges[0]), palette.face_selected);
    assert_eq!(color_of(&mesh.face_ranges[1]), palette.face_base);
}

#[test]
fn hovered_edge_gets_hover_color() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let edge = mesh.edge_lines[0].edge;
    let hl = Highlight {
        hover: Some(Pick::Edge(EdgeRef { body: 0, edge })),
        selected: Default::default(),
        previews: Default::default(),
    };
    let scene = build_scene(&[&mesh], &hl, &palette);
    assert_eq!(scene.line_vertices[0].color, palette.edge_hover);
    let other = (mesh.edge_lines[0].points.len() - 1) * 2;
    assert_eq!(scene.line_vertices[other].color, palette.edge_base);
}

#[test]
fn highlight_only_applies_to_its_own_body() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let face = mesh.face_ranges[0].face;
    let hl = Highlight {
        hover: None,
        selected: [Pick::Face(FaceRef { body: 1, face })].into(),
        previews: Default::default(),
    };
    let scene = build_scene(&[&mesh, &mesh], &hl, &palette);
    let n = mesh.positions.len();
    let first = mesh.indices[mesh.face_ranges[0].first_index as usize] as usize;
    assert_eq!(scene.face_vertices[first].color, palette.face_base);
    assert_eq!(scene.face_vertices[n + first].color, palette.face_selected);
    // Indizes des zweiten Körpers sind um die Eckenzahl des ersten verschoben.
    assert_eq!(scene.face_indices.len(), mesh.indices.len() * 2);
    assert_eq!(
        scene.face_indices[mesh.indices.len()],
        mesh.indices[0] + n as u32
    );
}

#[test]
fn empty_scene_has_no_geometry_and_no_grid() {
    let empty = build_scene(&[], &Highlight::default(), &Palette::dark());
    assert!(empty.face_vertices.is_empty());
    assert!(empty.line_vertices.is_empty());
}

#[test]
fn body_pick_colors_all_its_faces() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let hl = Highlight {
        hover: None,
        selected: [Pick::Body(1)].into(),
        previews: Default::default(),
    };
    let scene = build_scene(&[&mesh, &mesh], &hl, &palette);
    let n = mesh.positions.len();
    for r in &mesh.face_ranges {
        let v = mesh.indices[r.first_index as usize] as usize;
        assert_eq!(scene.face_vertices[v].color, palette.face_base);
        assert_eq!(scene.face_vertices[n + v].color, palette.face_selected);
    }
}

#[test]
fn several_selected_faces_are_all_colored() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let (f0, f1) = (mesh.face_ranges[0].face, mesh.face_ranges[1].face);
    let hl = Highlight {
        hover: None,
        selected: [
            Pick::Face(FaceRef { body: 0, face: f0 }),
            Pick::Face(FaceRef { body: 0, face: f1 }),
        ]
        .into(),
        previews: Default::default(),
    };
    let scene = build_scene(&[&mesh], &hl, &palette);
    for r in &mesh.face_ranges[..2] {
        let v = mesh.indices[r.first_index as usize] as usize;
        assert_eq!(scene.face_vertices[v].color, palette.face_selected);
    }
}
