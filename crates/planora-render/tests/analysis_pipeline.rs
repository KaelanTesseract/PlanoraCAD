//! Zebra Task 7: die Pipeline „Analyse“ ohne GPU prüfen: Wahl des Shaders nach den
//! bewilligten Grenzen, Eckpunkt-Attribute wie `vs_analysis`, Flächenbereiche des normalen Wegs,
//! Auslassen analysierter Körper nur bei hochgeladener Analyse und der Hochladeplan.

use egui_wgpu::wgpu;
use planora_render::BodyRange;
use planora_render::analysis::{
    ANALYSIS_GAUSS, ANALYSIS_MIN_RADIUS, ANALYSIS_PRINCIPAL_MAX, ANALYSIS_PRINCIPAL_MIN,
    ANALYSIS_ZEBRA, AnalysisParams, AnalysisVertex, CurvatureLook, CurvatureMode, StripeDirection,
    StripeFrame, ZebraLook, analysis_group_source, exact_normals_supported, face_draw_ranges,
    gauss_factor,
};
use planora_render::analysis::{
    ANALYSIS_GROUPS, ANALYSIS_KINDS, AnalysisGroup, next_analysis_group,
};
use planora_render::gpu::{
    ANALYSIS_ATTRIBUTES, Upload, analysed_for_paint, face_ranges_for, upload_plan,
};
use std::mem::offset_of;

#[test]
fn pipeline_choice_follows_reported_limits() {
    assert!(exact_normals_supported(8, true));
    assert!(exact_normals_supported(3, true));
    assert!(!exact_normals_supported(2, true));
    assert!(!exact_normals_supported(8, false));
    assert!(!exact_normals_supported(0, false));
}

/// Typ eines naga-Eingangs als (Art, Breite, Komponenten).
fn naga_input(module: &naga::Module, ty: naga::Handle<naga::Type>) -> (naga::ScalarKind, u8, u8) {
    match module.types[ty].inner {
        naga::TypeInner::Scalar(s) => (s.kind, s.width, 1),
        naga::TypeInner::Vector { size, scalar } => (scalar.kind, scalar.width, size as u8),
        ref other => panic!("unexpected vertex input type {other:?}"),
    }
}

/// Dasselbe für ein wgpu-Format der Eckpunkt-Attribute.
fn wgpu_input(format: wgpu::VertexFormat) -> (naga::ScalarKind, u8, u8) {
    use naga::ScalarKind::{Float, Uint};
    match format {
        wgpu::VertexFormat::Float32 => (Float, 4, 1),
        wgpu::VertexFormat::Float32x2 => (Float, 4, 2),
        wgpu::VertexFormat::Float32x3 => (Float, 4, 3),
        wgpu::VertexFormat::Float32x4 => (Float, 4, 4),
        wgpu::VertexFormat::Uint32 => (Uint, 4, 1),
        other => panic!("unexpected vertex format {other:?}"),
    }
}

#[test]
fn analysis_attributes_match_vs_analysis() {
    use wgpu::VertexFormat as F;
    let expected = [
        (offset_of!(AnalysisVertex, position), F::Float32x3),
        (offset_of!(AnalysisVertex, normal), F::Float32x3),
        (offset_of!(AnalysisVertex, uv), F::Float32x2),
        (offset_of!(AnalysisVertex, color), F::Float32x4),
        (offset_of!(AnalysisVertex, tint), F::Float32x4),
        (offset_of!(AnalysisVertex, gloss), F::Float32),
        (offset_of!(AnalysisVertex, face), F::Uint32),
        (offset_of!(AnalysisVertex, slot), F::Uint32),
    ];
    for (location, (attr, (offset, format))) in ANALYSIS_ATTRIBUTES.iter().zip(expected).enumerate()
    {
        assert_eq!(attr.shader_location, location as u32, "location {location}");
        assert_eq!(attr.offset, offset as u64, "offset of location {location}");
        assert_eq!(attr.format, format, "format of location {location}");
    }

    // Alle Gruppen und beide Flächenmodule haben dieselben Eingänge.
    for (group, exact) in AnalysisGroup::ALL
        .into_iter()
        .flat_map(|g| [(g, true), (g, false)])
    {
        let module = naga::front::wgsl::parse_str(&analysis_group_source(group, exact))
            .unwrap_or_else(|e| panic!("WGSL of {group:?} must parse: {e}"));
        let vs = module
            .entry_points
            .iter()
            .find(|e| e.name == "vs_analysis")
            .expect("entry point vs_analysis");
        let mut inputs: Vec<(u32, (naga::ScalarKind, u8, u8))> = vs
            .function
            .arguments
            .iter()
            // Die Eckennummer (`vertex_index`, TP 10 Paket 3 Task 5) ist kein Attribut.
            .filter(|arg| arg.binding != Some(naga::Binding::BuiltIn(naga::BuiltIn::VertexIndex)))
            .map(|arg| match arg.binding {
                Some(naga::Binding::Location { location, .. }) => {
                    (location, naga_input(&module, arg.ty))
                }
                ref other => panic!("vs_analysis input without location: {other:?}"),
            })
            .collect();
        inputs.sort_by_key(|(location, _)| *location);
        let attributes: Vec<(u32, (naga::ScalarKind, u8, u8))> = ANALYSIS_ATTRIBUTES
            .iter()
            .map(|a| (a.shader_location, wgpu_input(a.format)))
            .collect();
        assert_eq!(inputs, attributes, "{group:?}, exact = {exact}");
    }
}

fn range(body: usize, first_index: u32, index_count: u32) -> BodyRange {
    BodyRange {
        body,
        first_index,
        index_count,
        bounds: (glam::Vec3::ZERO, glam::Vec3::ZERO),
        color: [1.0; 4],
        cap: true,
        front: false,
    }
}

#[test]
fn face_ranges_keep_everything_without_analysis() {
    let bodies = [range(0, 0, 6), range(1, 6, 6), range(2, 12, 18)];
    assert_eq!(face_ranges_for(&bodies, None), vec![0..30]);
    assert_eq!(
        face_ranges_for(&bodies, Some(&[1])),
        face_draw_ranges(&bodies, &[1])
    );
    assert_eq!(face_ranges_for(&bodies, Some(&[1])), vec![0..6, 12..30]);
    assert!(face_ranges_for(&[], None).is_empty());
}

#[test]
fn skip_list_only_when_analysis_uploaded() {
    let analysed = [1usize, 2];
    assert_eq!(analysed_for_paint(false, &analysed), None);
    assert_eq!(analysed_for_paint(true, &analysed), Some(&analysed[..]));
    // Nicht hochgeladen: alle Körper laufen über den normalen Flächenweg.
    let bodies = [range(0, 0, 6), range(1, 6, 6), range(2, 12, 18)];
    assert_eq!(
        face_ranges_for(&bodies, analysed_for_paint(false, &analysed)),
        vec![0..30]
    );
    assert_eq!(
        face_ranges_for(&bodies, analysed_for_paint(true, &analysed)),
        vec![0..6]
    );
}

#[test]
fn upload_plan_separates_geometry_and_look() {
    assert_eq!(upload_plan(None, (1, 1)), Upload::All);
    assert_eq!(upload_plan(Some((1, 1)), (1, 2)), Upload::VerticesOnly);
    assert_eq!(upload_plan(Some((1, 2)), (2, 2)), Upload::All);
    assert_eq!(upload_plan(Some((2, 2)), (2, 2)), Upload::Nothing);
    // Geometrie und Aussehen zugleich neu: alles.
    assert_eq!(upload_plan(Some((1, 1)), (2, 2)), Upload::All);
}

// Krümmung Task 6: Gauß-Faktor und Parameter der Krümmungsanalysen.

/// `gauss_factor = L² · 10^((Skala − 50) / 25)`; Skala 0 ist ein Hundertstel von Skala 50.
#[test]
fn gauss_factor_follows_scale() {
    for (scale, expected) in [
        (50, 100.0),
        (75, 1000.0),
        (0, 1.0),
        (100, 10_000.0),
        (25, 10.0),
    ] {
        let f = gauss_factor(10.0, scale) as f64;
        assert!(
            ((f - expected) / expected).abs() <= 1e-6,
            "gauss_factor(10, {scale}) = {f}, expected {expected}"
        );
    }
    let f = gauss_factor(3.0, 50) as f64;
    assert!((f - 9.0).abs() <= 9e-6, "gauss_factor(3, 50) = {f}");
}

fn look(mode: CurvatureMode, high_quality: bool) -> CurvatureLook {
    CurvatureLook {
        mode,
        opacity: 0.75,
        high_quality,
    }
}

#[test]
fn curvature_params_layout() {
    let p = AnalysisParams::curvature(&look(
        CurvatureMode::Gauss {
            bands: true,
            factor: 123.5,
        },
        true,
    ));
    assert_eq!(p.mode, [ANALYSIS_GAUSS, 1.0, 123.5, 0.75]);
    assert_eq!(p.flags, [1.0, 0.0, 0.0, 0.0]);
    for v in [p.eye, p.right, p.up, p.back] {
        assert_eq!(v, [0.0; 4]);
    }
    let smooth = AnalysisParams::curvature(&look(
        CurvatureMode::Gauss {
            bands: false,
            factor: 2.0,
        },
        false,
    ));
    assert_eq!(smooth.mode, [ANALYSIS_GAUSS, 0.0, 2.0, 0.75]);
    assert_eq!(smooth.flags, [0.0; 4]);
    let min = AnalysisParams::curvature(&look(CurvatureMode::PrincipalMin { limit: 0.1 }, true));
    assert_eq!(min.mode, [ANALYSIS_PRINCIPAL_MIN, 0.0, 0.1, 0.75]);
    assert_eq!(min.flags[0], 1.0);
    let max = AnalysisParams::curvature(&look(CurvatureMode::PrincipalMax { limit: 0.2 }, false));
    assert_eq!(max.mode, [ANALYSIS_PRINCIPAL_MAX, 0.0, 0.2, 0.75]);
    assert_eq!(max.flags[0], 0.0);
    // Minimalradius 2 mm, Werkzeugradius 4 mm: Kehrwerte, nie hohe Qualität.
    let radius = AnalysisParams::curvature(&look(
        CurvatureMode::MinRadius {
            min_radius: 2.0,
            tool_radius: 4.0,
        },
        true,
    ));
    assert_eq!(radius.mode, [ANALYSIS_MIN_RADIUS, 0.5, 0.25, 0.75]);
    assert_eq!(radius.flags, [0.0; 4]);
    // Zebra unverändert.
    let zebra = AnalysisParams::zebra(&ZebraLook {
        direction: StripeDirection::Horizontal,
        repetitions: 12,
        opacity: 0.5,
        high_quality: true,
        frame: StripeFrame {
            eye: glam::Vec3::new(1.0, 2.0, 3.0),
            right: glam::Vec3::X,
            up: glam::Vec3::Z,
            back: -glam::Vec3::Y,
        },
    });
    assert_eq!(zebra.mode, [ANALYSIS_ZEBRA, 1.0, 12.0, 0.5]);
    assert_eq!(zebra.flags, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(zebra.eye, [1.0, 2.0, 3.0, 1.0]);
}

/// TP 10 Rest Task 4: Arten (Modusstufen wie `p.mode.x`) und ihre Pipeline-Gruppen.
#[test]
fn kinds_map_to_groups() {
    assert_eq!(ANALYSIS_KINDS, 7);
    assert_eq!(ANALYSIS_GROUPS, 4);
    let groups: Vec<AnalysisGroup> = (0..ANALYSIS_KINDS as u32)
        .map(AnalysisGroup::of_kind)
        .collect();
    use AnalysisGroup::{Access, Curvature, Draft, Zebra};
    assert_eq!(
        groups,
        [
            Zebra, Curvature, Curvature, Curvature, Curvature, Draft, Access
        ]
    );
    // Wie die Schwellen des Shaders (`p.mode.x < 0.5` usw.).
    assert_eq!(AnalysisGroup::of_mode(ANALYSIS_ZEBRA), Zebra);
    assert_eq!(AnalysisGroup::of_mode(ANALYSIS_GAUSS), Curvature);
    assert_eq!(AnalysisGroup::of_mode(ANALYSIS_MIN_RADIUS), Curvature);
    assert_eq!(AnalysisGroup::of_mode(5.0), Draft);
    assert_eq!(AnalysisGroup::of_mode(6.0), Access);
    // Unbekannte Stufen zeichnet die Krümmungsgruppe grau.
    assert_eq!(AnalysisGroup::of_mode(7.0), Curvature);
    for (i, group) in AnalysisGroup::ALL.into_iter().enumerate() {
        assert_eq!(group.index(), i);
    }
}

/// TP 10 Rest Task 4 (R1): erst die Gruppen der gewünschten Arten, dann Zebra,
/// Zugänglichkeit, Entformschräge, Krümmung; Fertiges nie zweimal.
#[test]
fn build_order_prefers_wanted_kinds() {
    use AnalysisGroup::{Access, Curvature, Draft, Zebra};
    let none = [false; ANALYSIS_GROUPS];
    assert_eq!(next_analysis_group(&[], &none), Some(Zebra));
    assert_eq!(next_analysis_group(&[5], &none), Some(Draft));
    assert_eq!(next_analysis_group(&[3, 6], &none), Some(Curvature));
    let mut built = none;
    let mut order = Vec::new();
    while let Some(group) = next_analysis_group(&[5], &built) {
        order.push(group);
        built[group.index()] = true;
    }
    assert_eq!(order, [Draft, Zebra, Access, Curvature]);
    let mut built = none;
    built[Zebra.index()] = true;
    assert_eq!(next_analysis_group(&[0, 2], &built), Some(Curvature));
    assert_eq!(next_analysis_group(&[0], &built), Some(Access));
    assert_eq!(next_analysis_group(&[], &[true; ANALYSIS_GROUPS]), None);
}
