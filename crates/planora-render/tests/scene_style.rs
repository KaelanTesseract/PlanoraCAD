//! Erscheinungsbild Task 3 (Spec §8): Stil je Körper und je Fläche in der Szene. Vorrang
//! Fläche > Körper > Material > Graublau; Hervorhebung geht über alles und schaltet den Glanz ab.

use planora_kernel::{AnalyticKernel, Edge, Face, Id, Kernel};
use planora_material::Gloss;
use planora_math::DVec3;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::analysis::SHARP_EDGE_COLOR;
use planora_render::{
    BodyStyle, EdgeRef, FaceRef, FaceVertex, Highlight, Palette, Pick, SceneData,
    build_scene_styled, gloss_value,
};

fn box_mesh() -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 3.0, 4.0))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

/// Die Ecken der Fläche `face` eines allein gezeichneten Körpers.
fn face_corners<'a>(scene: &'a SceneData, mesh: &Mesh, face: Id<Face>) -> Vec<&'a FaceVertex> {
    let range = mesh.face_ranges.iter().find(|r| r.face == face).unwrap();
    let start = range.first_index as usize;
    mesh.indices[start..start + range.index_count as usize]
        .iter()
        .map(|&i| &scene.face_vertices[i as usize])
        .collect()
}

const STAHL: [f32; 4] = [0.55, 0.57, 0.59, 1.0];
const KOERPER: [f32; 4] = [0.1, 0.6, 0.2, 1.0];
const FLAECHE: [f32; 4] = [0.9, 0.1, 0.1, 1.0];

#[test]
fn gloss_levels_rise_and_matte_has_none() {
    assert_eq!(gloss_value(Gloss::Matte), 0.0);
    assert_eq!(gloss_value(Gloss::Glossy), 1.0);
    let satin = gloss_value(Gloss::Satin);
    assert!(
        satin > 0.0 && satin < 1.0,
        "seidig zwischen matt und glänzend"
    );
}

#[test]
fn face_override_beats_body_beats_material() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let f0 = mesh.face_ranges[0].face;
    let f1 = mesh.face_ranges[1].face;
    let material = Some((STAHL, 1.0));
    let body = Some((KOERPER, 0.35));
    let style = BodyStyle::layered(material, body, vec![(f0, FLAECHE, 0.0)]);
    let scene = build_scene_styled(&[&mesh], &Highlight::default(), &[], &[style], &palette);
    // Fläche schlägt Körper.
    assert!(
        face_corners(&scene, &mesh, f0)
            .iter()
            .all(|v| v.color == FLAECHE && v.gloss == 0.0)
    );
    // Körper schlägt Material.
    assert!(
        face_corners(&scene, &mesh, f1)
            .iter()
            .all(|v| v.color == KOERPER && v.gloss == 0.35)
    );
    // Ohne Körper-Überschreibung gilt das Material.
    let nur_material = BodyStyle::layered(material, None, Vec::new());
    let scene = build_scene_styled(
        &[&mesh],
        &Highlight::default(),
        &[],
        &[nur_material],
        &palette,
    );
    assert!(
        scene
            .face_vertices
            .iter()
            .all(|v| v.color == STAHL && v.gloss == 1.0)
    );
    // Ohne alles: Graublau ohne Glanz (wie bisher).
    let leer = BodyStyle::layered(None, None, Vec::new());
    assert_eq!(leer, BodyStyle::default());
    let scene = build_scene_styled(&[&mesh], &Highlight::default(), &[], &[leer], &palette);
    assert!(
        scene
            .face_vertices
            .iter()
            .all(|v| v.color == palette.face_base && v.gloss == 0.0)
    );
    // Flächen-Überschreibung auch ohne Körperfarbe; unbekannte Flächen stören nicht.
    let fremd = Id::<Face>::from_index(9_999);
    let style = BodyStyle::layered(None, None, vec![(f1, FLAECHE, 1.0), (fremd, KOERPER, 0.0)]);
    let scene = build_scene_styled(&[&mesh], &Highlight::default(), &[], &[style], &palette);
    assert!(
        face_corners(&scene, &mesh, f1)
            .iter()
            .all(|v| v.color == FLAECHE && v.gloss == 1.0)
    );
    assert!(
        face_corners(&scene, &mesh, f0)
            .iter()
            .all(|v| v.color == palette.face_base && v.gloss == 0.0)
    );
}

#[test]
fn highlight_wins_over_material_and_gloss() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let f0 = mesh.face_ranges[0].face;
    let f1 = mesh.face_ranges[1].face;
    let f2 = mesh.face_ranges[2].face;
    let style = BodyStyle::layered(Some((STAHL, 1.0)), None, vec![(f1, FLAECHE, 1.0)]);
    let hl = Highlight {
        selected: [Pick::Face(FaceRef { body: 0, face: f0 })].into(),
        hover: Some(Pick::Face(FaceRef { body: 0, face: f1 })),
        previews: Default::default(),
    };
    let marked = [Pick::Face(FaceRef { body: 0, face: f2 })];
    let scene = build_scene_styled(&[&mesh], &hl, &marked, &[style], &palette);
    for (face, color) in [
        (f0, palette.face_selected),
        (f1, palette.face_hover),
        (f2, palette.face_selected),
    ] {
        assert!(
            face_corners(&scene, &mesh, face)
                .iter()
                .all(|v| v.color == color && v.gloss == 0.0),
            "Hervorhebung ohne Glanz"
        );
    }
    let f3 = mesh.face_ranges[3].face;
    assert!(
        face_corners(&scene, &mesh, f3)
            .iter()
            .all(|v| v.color == STAHL && v.gloss == 1.0)
    );
}

#[test]
fn dimmed_style_dims_colors_and_gloss() {
    let f = Id::<Face>::from_index(1);
    let style = BodyStyle::layered(Some((STAHL, 1.0)), None, vec![(f, FLAECHE, 0.35)]);
    let dim = style.dimmed();
    assert_eq!(
        dim.base,
        Some((Palette::dim_color(STAHL), Palette::dim_gloss(1.0)))
    );
    assert_eq!(
        dim.faces,
        vec![(f, Palette::dim_color(FLAECHE), Palette::dim_gloss(0.35))]
    );
    assert!(Palette::dim_gloss(1.0) < 1.0 && Palette::dim_gloss(1.0) > 0.0);
    assert_eq!(Palette::dim_gloss(0.0), 0.0);
    assert_eq!(BodyStyle::default().dimmed(), BodyStyle::default());
}

/// Farben der Linienpunkte der Kante `edge` (alle Punkte ihrer Segmente).
fn edge_colors(scene: &SceneData, mesh: &Mesh, edge: Id<Edge>) -> Vec<[f32; 4]> {
    let mut start = 0;
    for line in &mesh.edge_lines {
        let n = line.points.windows(2).count() * 2;
        if line.edge == edge {
            return scene.line_vertices[start..start + n]
                .iter()
                .map(|v| v.color)
                .collect();
        }
        start += n;
    }
    panic!("edge not in mesh");
}

fn cube_scene(style: BodyStyle, highlight: &Highlight) -> (SceneData, Mesh) {
    let mesh = box_mesh();
    let scene = build_scene_styled(&[&mesh], highlight, &[], &[style], &Palette::dark());
    (scene, mesh)
}

fn no_highlight() -> Highlight {
    Highlight {
        hover: None,
        selected: Default::default(),
        previews: Default::default(),
    }
}

#[test]
fn edge_override_colors_the_edge() {
    let mesh = box_mesh();
    let e = mesh.edge_lines[3].edge;
    let style = BodyStyle {
        edges: vec![(e, SHARP_EDGE_COLOR)],
        ..BodyStyle::default()
    };
    let (scene, mesh) = cube_scene(style, &no_highlight());
    let base = Palette::dark().edge_base;
    let mut start = 0;
    for line in &mesh.edge_lines {
        let n = line.points.windows(2).count() * 2;
        let want = if line.edge == e {
            SHARP_EDGE_COLOR
        } else {
            base
        };
        assert!(
            scene.line_vertices[start..start + n]
                .iter()
                .all(|v| v.color == want),
            "edge {:?}",
            line.edge
        );
        start += n;
    }
    assert_eq!(start, scene.line_vertices.len());
    // Ohne Eintrag bitgleich zur Szene ohne Stil.
    let plain = build_scene_styled(
        &[&mesh],
        &no_highlight(),
        &[],
        &[BodyStyle::default()],
        &Palette::dark(),
    );
    let none = build_scene_styled(&[&mesh], &no_highlight(), &[], &[], &Palette::dark());
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&plain.line_vertices),
        bytemuck::cast_slice::<_, u8>(&none.line_vertices)
    );
}

#[test]
fn selected_edge_beats_override() {
    let mesh = box_mesh();
    let e = mesh.edge_lines[1].edge;
    let style = BodyStyle {
        edges: vec![(e, SHARP_EDGE_COLOR)],
        ..BodyStyle::default()
    };
    let hl = Highlight {
        hover: None,
        selected: [Pick::Edge(EdgeRef { body: 0, edge: e })].into(),
        previews: Default::default(),
    };
    let (scene, mesh) = cube_scene(style, &hl);
    let sel = Palette::dark().edge_selected;
    assert!(edge_colors(&scene, &mesh, e).iter().all(|&c| c == sel));
}

#[test]
fn hover_beats_override() {
    let mesh = box_mesh();
    let e = mesh.edge_lines[2].edge;
    let style = BodyStyle {
        edges: vec![(e, SHARP_EDGE_COLOR)],
        ..BodyStyle::default()
    };
    let hl = Highlight {
        hover: Some(Pick::Edge(EdgeRef { body: 0, edge: e })),
        selected: Default::default(),
        previews: Default::default(),
    };
    let (scene, mesh) = cube_scene(style, &hl);
    let hover = Palette::dark().edge_hover;
    assert!(edge_colors(&scene, &mesh, e).iter().all(|&c| c == hover));
}

#[test]
fn dimmed_style_keeps_edge_colors() {
    let e = Id::<Edge>::from_index(2);
    let style = BodyStyle {
        edges: vec![(e, SHARP_EDGE_COLOR)],
        ..BodyStyle::default()
    };
    assert_eq!(style.dimmed().edges, vec![(e, SHARP_EDGE_COLOR)]);
}

/// Farbe jeder Kante des Körpers in `scene`, in der Reihenfolge von `mesh.edge_lines` (ein
/// Streckenzug hat je Teilstrecke zwei Eckpunkte; alle einer Kante tragen dieselbe Farbe).
fn all_edge_colors(scene: &SceneData, mesh: &Mesh) -> Vec<(Id<Edge>, [f32; 4])> {
    let mut at = 0;
    mesh.edge_lines
        .iter()
        .map(|line| {
            let n = (line.points.len() - 1) * 2;
            let color = scene.line_vertices[at].color;
            assert!(
                scene.line_vertices[at..at + n]
                    .iter()
                    .all(|v| v.color == color),
                "eine Kante, eine Farbe"
            );
            at += n;
            (line.edge, color)
        })
        .collect()
}

/// Die ebene Fläche, deren Netznormalen alle `n` sind.
fn face_facing(mesh: &Mesh, n: DVec3) -> Id<Face> {
    mesh.face_ranges
        .iter()
        .find(|r| {
            let start = r.first_index as usize;
            mesh.indices[start..start + r.index_count as usize]
                .iter()
                .all(|&i| mesh.normals[i as usize].distance(n) < 1e-6)
        })
        .expect("Fläche mit dieser Normale")
        .face
}

/// Zylinder mit Fläche: Kreis vom Radius 5, an `x = 3` abgeflacht, Höhe 10 (D-Profil). Flächen:
/// ebene Seite (+x), Mantel, Deckel, Boden; Kanten: 2 Geraden und 2 Bögen oben/unten, 2 senkrechte.
fn d_mesh() -> Mesh {
    use planora_kernel::{Profile, ProfileLoop, Segment};
    let (r, d) = (5.0f64, 3.0f64);
    let h = (r * r - d * d).sqrt();
    let a = h.atan2(d);
    let outer = ProfileLoop {
        start: planora_math::DVec2::new(d, -h),
        segments: vec![
            Segment::Line {
                to: planora_math::DVec2::new(d, h),
            },
            Segment::Arc {
                center: planora_math::DVec2::ZERO,
                sweep: std::f64::consts::TAU - 2.0 * a,
            },
        ],
    };
    let solid = AnalyticKernel::default()
        .extrude(
            &Profile {
                outer,
                holes: vec![],
            },
            &planora_math::Frame::WORLD,
            10.0,
        )
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

fn scene_of(mesh: &Mesh, hl: &Highlight, wireframe: bool) -> SceneData {
    planora_render::build_scene_view(&[mesh], hl, &[], &[], &Palette::dark(), wireframe)
}

fn hover(face: Id<Face>) -> Highlight {
    Highlight::single(Some(Pick::Face(FaceRef { body: 0, face })), None)
}

/// Kanten in `color`, nach Art: (gerade, gebogen).
fn count(mesh: &Mesh, colors: &[(Id<Edge>, [f32; 4])], color: [f32; 4]) -> (usize, usize) {
    let mut n = (0, 0);
    for (edge, c) in colors.iter().filter(|(_, c)| *c == color) {
        let _ = c;
        let line = mesh.edge_lines.iter().find(|l| l.edge == *edge).unwrap();
        if line.points.len() > 2 {
            n.1 += 1;
        } else {
            n.0 += 1;
        }
    }
    n
}

#[test]
fn wireframe_hover_face_colors_its_edges() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let top = face_facing(&mesh, DVec3::Z);
    let hl = hover(top);
    let colors = all_edge_colors(&scene_of(&mesh, &hl, true), &mesh);
    assert_eq!(colors.len(), 12);
    assert_eq!(
        count(&mesh, &colors, palette.edge_hover),
        (4, 0),
        "vier Kanten"
    );
    assert_eq!(count(&mesh, &colors, palette.edge_base), (8, 0));
    // Die Kanten der Deckfläche liegen alle auf z = 4.
    for (edge, color) in &colors {
        let line = mesh.edge_lines.iter().find(|l| l.edge == *edge).unwrap();
        let up = line.points.iter().all(|p| (p.z - 4.0).abs() < 1e-9);
        assert_eq!(*color == palette.edge_hover, up);
    }
    // Ohne Drahtgitter bleiben die Kanten, wie sie waren: die Fläche selbst leuchtet.
    let shaded = all_edge_colors(&scene_of(&mesh, &hl, false), &mesh);
    assert!(shaded.iter().all(|(_, c)| *c == palette.edge_base));
}

#[test]
fn wireframe_selected_face_beats_hover_on_shared_edge() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let (top, right) = (face_facing(&mesh, DVec3::Z), face_facing(&mesh, DVec3::X));
    let hl = Highlight {
        hover: Some(Pick::Face(FaceRef {
            body: 0,
            face: right,
        })),
        selected: [Pick::Face(FaceRef { body: 0, face: top })].into(),
        previews: Default::default(),
    };
    let colors = all_edge_colors(&scene_of(&mesh, &hl, true), &mesh);
    // Deckfläche 4 gewählt, rechte Fläche 4 überfahren, die gemeinsame Kante gewählt.
    assert_eq!(count(&mesh, &colors, palette.edge_selected), (4, 0));
    assert_eq!(count(&mesh, &colors, palette.edge_hover), (3, 0));
    assert_eq!(count(&mesh, &colors, palette.edge_base), (5, 0));
}

#[test]
fn wireframe_whole_body_colors_all_its_edges() {
    let mesh = box_mesh();
    let palette = Palette::dark();
    let hl = Highlight::single(Some(Pick::Body(0)), None);
    let colors = all_edge_colors(&scene_of(&mesh, &hl, true), &mesh);
    assert_eq!(colors.len(), 12);
    assert!(colors.iter().all(|(_, c)| *c == palette.edge_hover));
    let sel = Highlight::single(None, Some(Pick::Body(0)));
    let colors = all_edge_colors(&scene_of(&mesh, &sel, true), &mesh);
    assert!(colors.iter().all(|(_, c)| *c == palette.edge_selected));
}

#[test]
fn wireframe_flat_face_does_not_light_the_neighbouring_arcs() {
    let mesh = d_mesh();
    let palette = Palette::dark();
    let flat = face_facing(&mesh, DVec3::X);
    let colors = all_edge_colors(&scene_of(&mesh, &hover(flat), true), &mesh);
    // Die Ebene hat zwei Geraden (oben, unten) und zwei senkrechte Kanten, keinen Bogen; die
    // Bögen enden zwar an ihren Ecken, gehören aber nicht zu ihr.
    assert_eq!(count(&mesh, &colors, palette.edge_hover), (4, 0));
    assert_eq!(
        count(&mesh, &colors, palette.edge_base),
        (0, 2),
        "nur die zwei Bögen bleiben"
    );
}

#[test]
fn wireframe_curved_face_lights_only_its_own_edges() {
    let mesh = d_mesh();
    let palette = Palette::dark();
    let curved = mesh
        .face_ranges
        .iter()
        .map(|r| r.face)
        .find(|f| {
            *f != face_facing(&mesh, DVec3::X)
                && *f != face_facing(&mesh, DVec3::Z)
                && *f != face_facing(&mesh, -DVec3::Z)
        })
        .unwrap();
    let colors = all_edge_colors(&scene_of(&mesh, &hover(curved), true), &mesh);
    // Der Mantel: Bogen oben, Bogen unten und die zwei senkrechten Kanten zur ebenen Seite; die
    // Geraden oben und unten gehören nur zur Ebene bzw. den Deckeln.
    assert_eq!(count(&mesh, &colors, palette.edge_hover), (2, 2));
    assert_eq!(count(&mesh, &colors, palette.edge_base), (2, 0));
}

#[test]
fn wireframe_closed_circle_belongs_to_its_two_faces_only() {
    let solid = AnalyticKernel::default().make_cylinder(5.0, 10.0).unwrap();
    let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
    let palette = Palette::dark();
    let top = face_facing(&mesh, DVec3::Z);
    let colors = all_edge_colors(&scene_of(&mesh, &hover(top), true), &mesh);
    // Der Deckel hat nur den oberen Kreis; die Naht und der untere Kreis bleiben, obwohl ihre
    // Punkte im Netz des Mantels liegen.
    assert_eq!(count(&mesh, &colors, palette.edge_hover), (0, 1));
    assert_eq!(
        colors
            .iter()
            .filter(|(_, c)| *c == palette.edge_base)
            .count(),
        colors.len() - 1
    );
}
