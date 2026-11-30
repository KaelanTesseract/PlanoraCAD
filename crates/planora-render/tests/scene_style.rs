//! Erscheinungsbild Task 3 (Spec §8): Stil je Körper und je Fläche in der Szene. Vorrang
//! Fläche > Körper > Material > Graublau; Hervorhebung geht über alles und schaltet den Glanz ab.

use planora_kernel::{AnalyticKernel, Face, Id, Kernel};
use planora_material::Gloss;
use planora_math::DVec3;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::{
    BodyStyle, FaceRef, FaceVertex, Highlight, Palette, Pick, SceneData, build_scene_styled,
    gloss_value,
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
        selected: Some(Pick::Face(FaceRef { body: 0, face: f0 })),
        hover: Some(Pick::Face(FaceRef { body: 0, face: f1 })),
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
