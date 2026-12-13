//! Zebra Task 5/6: die WGSL-Module der Analyse ohne GPU prüfen (naga): gültig, Layout der
//! Flächentabelle und der Parameter wie in Rust, Konstanten wie auf der CPU, Ersatzmodul ohne
//! Speicherpuffer, gemeinsame Teile (`common.wgsl`) genau einmal.

use naga::valid::{Capabilities, ValidationFlags, Validator};
use planora_render::analysis::{
    ANALYSIS_LIGHT, ANALYSIS_PARAMS_WGSL, ANALYSIS_WGSL, ANALYSIS_ZEBRA, AnalysisParams,
    CURVATURE_GREY, CURVATURE_PALETTE, CURVATURE_WGSL, DEGENERATE_SIN, DRAFT_WGSL, FACE_CONE,
    FACE_CYLINDER, FACE_MESH, FACE_NURBS, FACE_PLANE, FACE_SPHERE, FACE_TORUS, GpuFace,
    LIMIT_NORMAL_SPREAD, LIMIT_STEP, MAX_ANALYSIS_SLOTS, MAX_GPU_DEGREE, NEWTON_STEPS,
    POLE_TANGENT_RATIO, STRIPES_WGSL, SURFACE_EVAL_WGSL, SURFACE_STUB_WGSL, StripeDirection,
    StripeFrame, UV_MARGIN, ZebraLook,
};
use planora_render::analysis::{AnalysisGroup, analysis_fragment_wgsl, analysis_group_source};
use planora_render::gpu::viewport_shader_source;

const PROBE_NORMALS_WGSL: &str = include_str!("probe_normals.wgsl");
const PROBE_CURVATURE_WGSL: &str = include_str!("probe_curvature.wgsl");
const PROBE_CURVATURE_COLORS_WGSL: &str = include_str!("probe_curvature_colors.wgsl");

/// Flächenmodul mit dem Parametermodul davor (es braucht `CurvEval`).
fn with_params(module: &str) -> String {
    format!("{ANALYSIS_PARAMS_WGSL}\n{module}")
}

fn parse(source: &str) -> naga::Module {
    naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("WGSL must parse: {e}"))
}

fn validate(module: &naga::Module) {
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(module)
        .unwrap_or_else(|e| panic!("WGSL must validate: {e:?}"));
}

#[test]
fn surface_module_is_valid_wgsl() {
    let module = parse(&with_params(&format!(
        "{SURFACE_EVAL_WGSL}\n{PROBE_NORMALS_WGSL}"
    )));
    validate(&module);
    for name in [
        "surf_eval",
        "newton_uv",
        "newton_steps",
        "face_normal_raw",
        "face_normal",
        "basis_d2",
        "nurbs_eval2",
        "curvature_of",
        "face_curvature_raw",
        "face_curvature",
    ] {
        assert!(
            module
                .functions
                .iter()
                .any(|(_, f)| f.name.as_deref() == Some(name)),
            "function {name} missing"
        );
    }
    assert!(
        module.entry_points.iter().any(|e| e.name == "cs_normals"),
        "entry point cs_normals missing"
    );
}

#[test]
fn stub_has_no_storage_buffers() {
    let module = parse(&with_params(SURFACE_STUB_WGSL));
    validate(&module);
    assert!(
        module
            .functions
            .iter()
            .any(|(_, f)| f.name.as_deref() == Some("face_normal")),
        "stub needs face_normal"
    );
    assert!(
        module
            .functions
            .iter()
            .any(|(_, f)| f.name.as_deref() == Some("face_curvature")),
        "stub needs face_curvature"
    );
    for (_, var) in module.global_variables.iter() {
        assert!(
            !matches!(var.space, naga::AddressSpace::Storage { .. }),
            "stub must not declare storage buffers ({:?})",
            var.name
        );
    }
}

/// Die WGSL-Struktur `GpuFace` liegt Byte für Byte wie die Rust-Struktur.
#[test]
fn gpu_face_matches_wgsl_layout() {
    use std::mem::{offset_of, size_of};
    let module = parse(&with_params(SURFACE_EVAL_WGSL));
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some("GpuFace"))
        .expect("GpuFace in the shader");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("GpuFace is a struct");
    };
    assert_eq!(*span, 128);
    assert_eq!(size_of::<GpuFace>(), 128);
    let at = |name: &str| {
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("field {name} missing in the shader"))
            .offset as usize
    };
    assert_eq!(members.len(), 12);
    assert_eq!(at("kind"), offset_of!(GpuFace, kind));
    assert_eq!(at("sign"), offset_of!(GpuFace, sign));
    assert_eq!(at("a"), offset_of!(GpuFace, a));
    assert_eq!(at("b"), offset_of!(GpuFace, b));
    assert_eq!(at("origin"), offset_of!(GpuFace, origin));
    assert_eq!(at("x"), offset_of!(GpuFace, x));
    assert_eq!(at("y"), offset_of!(GpuFace, y));
    assert_eq!(at("z"), offset_of!(GpuFace, z));
    assert_eq!(at("uv_min"), offset_of!(GpuFace, uv_min));
    assert_eq!(at("uv_max"), offset_of!(GpuFace, uv_max));
    assert_eq!(at("nurbs"), offset_of!(GpuFace, nurbs));
    assert_eq!(at("nurbs_dims"), offset_of!(GpuFace, nurbs_dims));
}

#[test]
fn constants_match_cpu() {
    let lines = [
        format!("const DEGENERATE_SIN: f32 = {};", DEGENERATE_SIN),
        format!("const UV_MARGIN: f32 = {};", UV_MARGIN),
        format!("const POLE_TANGENT_RATIO: f32 = {};", POLE_TANGENT_RATIO),
        format!("const MAX_GPU_DEGREE: u32 = {}u;", MAX_GPU_DEGREE),
        format!("const NEWTON_STEPS: u32 = {}u;", NEWTON_STEPS),
        format!("const FACE_PLANE: u32 = {}u;", FACE_PLANE),
        format!("const FACE_CYLINDER: u32 = {}u;", FACE_CYLINDER),
        format!("const FACE_CONE: u32 = {}u;", FACE_CONE),
        format!("const FACE_SPHERE: u32 = {}u;", FACE_SPHERE),
        format!("const FACE_TORUS: u32 = {}u;", FACE_TORUS),
        format!("const FACE_NURBS: u32 = {}u;", FACE_NURBS),
        format!("const FACE_MESH: u32 = {}u;", FACE_MESH),
    ];
    for line in lines {
        assert!(
            SURFACE_EVAL_WGSL.contains(&line),
            "surface_eval.wgsl needs `{line}`"
        );
    }
}

/// TP 10 Paket 3 Task 10: Kennung der Netzkörper-Zeile und Wert „Ecke ohne Krümmung“ stehen je
/// einmal im WGSL (Wert ohne Ecke im Parametermodul, das genau und Ersatz teilen).
#[test]
fn mesh_curvature_constants_match_cpu() {
    use planora_render::analysis::{MESH_VERTEX_CURVATURE, VERTEX_INVALID_K};
    assert_eq!(VERTEX_INVALID_K, 1e30);
    let invalid = format!("const VERTEX_INVALID_K: f32 = {VERTEX_INVALID_K:e};");
    assert!(
        ANALYSIS_PARAMS_WGSL.contains(&invalid),
        "analysis_params.wgsl needs `{invalid}`"
    );
    for module in [SURFACE_EVAL_WGSL, SURFACE_STUB_WGSL] {
        assert!(!module.contains("const VERTEX_INVALID_K"), "defined once");
    }
    let flag = format!("const MESH_VERTEX_CURVATURE: f32 = {MESH_VERTEX_CURVATURE:?};");
    assert!(
        SURFACE_EVAL_WGSL.contains(&flag),
        "surface_eval.wgsl needs `{flag}`"
    );
}

/// Krümmung Task 5: die Entartungsschwellen des Shaders sind die des Kernels (Pol, Winkel,
/// Kegelspitze), damit GPU und Kernel dieselben Punkte grau zeichnen bzw. zählen.
#[test]
fn curvature_constants_match_kernel() {
    use planora_kernel::curvature as kc;
    assert_eq!(DEGENERATE_SIN, kc::DEGENERATE_SIN as f32);
    assert_eq!(POLE_TANGENT_RATIO, kc::POLE_TANGENT_RATIO as f32);
    assert_eq!(LIMIT_STEP, kc::LIMIT_STEP as f32);
    assert_eq!(LIMIT_NORMAL_SPREAD, kc::LIMIT_NORMAL_SPREAD as f32);
    for line in [
        format!("const LIMIT_STEP: f32 = {};", kc::LIMIT_STEP as f32),
        format!(
            "const LIMIT_NORMAL_SPREAD: f32 = {};",
            kc::LIMIT_NORMAL_SPREAD as f32
        ),
        format!("const DEGENERATE_SIN: f32 = {};", kc::DEGENERATE_SIN as f32),
        format!(
            "const POLE_TANGENT_RATIO: f32 = {};",
            kc::POLE_TANGENT_RATIO as f32
        ),
        format!("const APEX_RATIO: f32 = {};", kc::APEX_RATIO as f32),
    ] {
        assert!(
            SURFACE_EVAL_WGSL.contains(&line),
            "surface_eval.wgsl needs `{line}`"
        );
    }
}

/// Krümmung Task 5/6: Flächenmodul (genau und Ersatz) mit Krümmungsfarben und Krümmungsprobe
/// ist gültiges WGSL.
#[test]
fn surface_and_probe_are_valid_wgsl() {
    for surface in [SURFACE_EVAL_WGSL, SURFACE_STUB_WGSL] {
        let module = parse(&with_params(&format!(
            "{surface}\n{CURVATURE_WGSL}\n{PROBE_CURVATURE_WGSL}"
        )));
        validate(&module);
        for name in ["cs_curvature", "cs_curvature_pixel"] {
            assert!(has_entry(&module, name), "entry point {name} missing");
        }
    }
}

/// Das Parametermodul ist bindungsfrei (Analyse-Shader, Proben und Streifen teilen es).
#[test]
fn params_module_has_no_globals() {
    let module = parse(ANALYSIS_PARAMS_WGSL);
    validate(&module);
    assert!(
        module.global_variables.is_empty(),
        "analysis_params.wgsl must not declare global variables"
    );
    for name in ["AnalysisParams", "CurvEval"] {
        assert!(
            module
                .types
                .iter()
                .any(|(_, t)| t.name.as_deref() == Some(name)),
            "{name} missing in analysis_params.wgsl"
        );
    }
}

/// Die Versätze der hohen Qualität stehen genau einmal (in `analysis_params.wgsl`), ebenso
/// die Struktur `AnalysisParams`.
#[test]
fn subsample_offsets_exist_once() {
    assert!(ANALYSIS_PARAMS_WGSL.contains("const SUBSAMPLE_OFFSETS"));
    assert!(ANALYSIS_PARAMS_WGSL.contains("-0.375"));
    for (name, alone) in [
        ("stripes.wgsl", STRIPES_WGSL),
        ("surface_eval.wgsl", SURFACE_EVAL_WGSL),
        ("surface_stub.wgsl", SURFACE_STUB_WGSL),
        ("analysis.wgsl", ANALYSIS_WGSL),
        ("curvature.wgsl", CURVATURE_WGSL),
        ("draft.wgsl", DRAFT_WGSL),
    ]
    .into_iter()
    .chain(fragments())
    {
        assert!(
            !alone.contains("-0.375"),
            "{name} must use SUBSAMPLE_OFFSETS"
        );
        assert!(
            !alone.contains("struct AnalysisParams"),
            "{name} must not define AnalysisParams"
        );
    }
    for (name, source) in composed() {
        for part in [
            "const SUBSAMPLE_OFFSETS",
            "struct AnalysisParams",
            "struct CurvEval",
        ] {
            assert_eq!(
                source.matches(part).count(),
                1,
                "{name}: `{part}` must appear exactly once"
            );
        }
    }
    assert!(
        STRIPES_WGSL.contains("var offsets = SUBSAMPLE_OFFSETS;"),
        "stripe_value must loop over SUBSAMPLE_OFFSETS"
    );
    assert!(
        CURVATURE_WGSL.contains("var offsets = SUBSAMPLE_OFFSETS;"),
        "curvature_pixel must loop over SUBSAMPLE_OFFSETS"
    );
    assert!(
        DRAFT_WGSL.contains("var offsets = SUBSAMPLE_OFFSETS;"),
        "draft_pixel must loop over SUBSAMPLE_OFFSETS"
    );
}

// Zebra Task 6: gemeinsames WGSL, Streifenmodul und Analyse-Shader.

const PROBE_STRIPES_WGSL: &str = include_str!("probe_stripes.wgsl");
const SHADER_WGSL: &str = include_str!("../src/shader.wgsl");

/// Rumpf der WGSL-Funktion `name` in `src` (bis zur schließenden Klammer am Zeilenanfang).
fn wgsl_fn_body<'a>(src: &'a str, name: &str) -> &'a str {
    let head = format!("fn {name}(");
    let start = src
        .find(&head)
        .unwrap_or_else(|| panic!("function {name} missing"));
    let end = start + src[start..].find("\n}").expect("end of the function");
    &src[start..end]
}

fn has_entry(module: &naga::Module, name: &str) -> bool {
    module.entry_points.iter().any(|e| e.name == name)
}

#[test]
fn analysis_shaders_are_valid_wgsl() {
    for (name, source) in composed() {
        let module = parse(&source);
        validate(&module);
        for entry in ["vs_analysis", "fs_analysis"] {
            assert!(
                has_entry(&module, entry),
                "{name}: entry point {entry} missing"
            );
        }
    }
    let viewport = parse(&viewport_shader_source());
    validate(&viewport);
    assert!(
        has_entry(&viewport, "fs_face"),
        "entry point fs_face missing"
    );
    let probe = parse(&with_params(&format!(
        "{STRIPES_WGSL}\n{PROBE_STRIPES_WGSL}"
    )));
    validate(&probe);
    assert!(
        has_entry(&probe, "cs_stripes"),
        "entry point cs_stripes missing"
    );
    // Krümmung Task 6: Farbprobe hinter Ersatzmodul und Krümmungsfarben.
    let colors = parse(&with_params(&format!(
        "{SURFACE_STUB_WGSL}\n{CURVATURE_WGSL}\n{PROBE_CURVATURE_COLORS_WGSL}"
    )));
    validate(&colors);
    assert!(
        has_entry(&colors, "cs_colors"),
        "entry point cs_colors missing"
    );
}

/// Krümmung Task 6: das Farbmodul ist bindungsfrei (Analyse-Shader und Proben teilen es); es
/// braucht nur Parametermodul und Flächenmodul davor.
#[test]
fn curvature_module_has_no_globals() {
    let module = parse(&with_params(&format!(
        "{SURFACE_STUB_WGSL}\n{CURVATURE_WGSL}"
    )));
    validate(&module);
    // Nur die Eckenwert-Textur des Ersatzmoduls (TP 10 Paket 3 Task 5), nichts aus
    // curvature.wgsl.
    let stub = parse(&with_params(SURFACE_STUB_WGSL));
    assert_eq!(
        module.global_variables.len(),
        stub.global_variables.len(),
        "curvature.wgsl must not declare global variables"
    );
    for name in [
        "gauss_c",
        "palette_smooth",
        "palette_bands",
        "traffic",
        "min_radius_rgb",
        "curvature_rgb",
        "curvature_pixel",
    ] {
        assert!(
            module
                .functions
                .iter()
                .any(|(_, f)| f.name.as_deref() == Some(name)),
            "{name} missing in curvature.wgsl"
        );
    }
}

/// Krümmung Task 6: Palette, Grau und Lichtanteil stehen in `curvature.wgsl` gleichlautend wie
/// in `analysis.rs`.
#[test]
fn colors_match_cpu() {
    let rgb = |c: [f32; 3]| format!("vec3<f32>({}, {}, {})", c[0], c[1], c[2]);
    let palette: Vec<String> = CURVATURE_PALETTE.iter().map(|&c| rgb(c)).collect();
    let lines = [
        format!(
            "const CURVATURE_PALETTE = array<vec3<f32>, 7>({});",
            palette.join(", ")
        ),
        format!("const CURVATURE_GREY = {};", rgb(CURVATURE_GREY)),
    ];
    for line in lines {
        assert!(
            CURVATURE_WGSL.contains(&line),
            "curvature.wgsl needs `{line}`"
        );
    }
    // Gilt für alle Gruppen, darum im gemeinsamen Teil (nicht in `curvature.wgsl`).
    let light = format!("const ANALYSIS_LIGHT: f32 = {};", ANALYSIS_LIGHT);
    assert!(
        ANALYSIS_WGSL.contains(&light),
        "analysis.wgsl needs `{light}`"
    );
    assert!(!CURVATURE_WGSL.contains("ANALYSIS_LIGHT"));
}

#[test]
fn common_parts_exist_once() {
    let parts = [
        "struct Uniforms",
        "fn sliced(",
        "fn sectioned(",
        "fn clipped(",
        "fn lit(",
    ];
    let composed: Vec<(String, String)> = [("viewport".to_owned(), viewport_shader_source())]
        .into_iter()
        .chain(composed())
        .collect();
    for (name, source) in &composed {
        for part in parts {
            assert_eq!(
                source.matches(part).count(),
                1,
                "{name}: `{part}` must appear exactly once"
            );
        }
    }
    for (name, alone) in [
        ("shader.wgsl", SHADER_WGSL),
        ("analysis.wgsl", ANALYSIS_WGSL),
    ]
    .into_iter()
    .chain(fragments())
    {
        for part in parts {
            assert!(!alone.contains(part), "{name} must not define `{part}`");
        }
    }
}

#[test]
fn faces_and_analysis_share_clipped() {
    let viewport = viewport_shader_source();
    let mut bodies = vec![
        ("fs_face".to_owned(), wgsl_fn_body(&viewport, "fs_face")),
        ("fs_line".to_owned(), wgsl_fn_body(&viewport, "fs_line")),
    ];
    for (name, fragment) in fragments() {
        bodies.push((name.to_owned(), wgsl_fn_body(fragment, "fs_analysis")));
    }
    for (name, body) in &bodies {
        assert!(
            body.contains("clipped(input.world)"),
            "{name} must discard via clipped(input.world):\n{body}"
        );
        assert!(
            !body.contains("sliced("),
            "{name} must use clipped:\n{body}"
        );
        assert!(
            !body.contains("sectioned("),
            "{name} must use clipped:\n{body}"
        );
        assert!(
            name == "fs_line" || body.contains("lit("),
            "{name} must call lit"
        );
    }
    // Krümmung Task 6: alle Ableitungen vor `discard`, die Analysefarbe dahinter; je Gruppe nur
    // die Ableitungen, die sie braucht (TP 10 Rest Task 4).
    let uv_world = [
        "dpdx(input.uv)",
        "dpdy(input.uv)",
        "dpdx(input.world)",
        "dpdy(input.world)",
    ];
    for group in AnalysisGroup::ALL {
        let fs = wgsl_fn_body(analysis_fragment_wgsl(group), "fs_analysis");
        let at = |part: &str| {
            fs.find(part)
                .unwrap_or_else(|| panic!("{group:?}: fs_analysis needs `{part}`:\n{fs}"))
        };
        let discard = at("discard;");
        assert!(at("clipped(input.world)") < discard);
        let (before, after): (&[&str], &[&str]) = match group {
            AnalysisGroup::Zebra => (&["dpdx(r)", "dpdy(r)", "fwidth(s)"], &["stripe_value("]),
            AnalysisGroup::Curvature => (&uv_world, &["curvature_pixel(", "analysed_rgb("]),
            AnalysisGroup::Draft => (&uv_world, &["draft_pixel(", "analysed_rgb("]),
            AnalysisGroup::Access => (&[], &["access_pixel(", "analysed_rgb("]),
        };
        for part in before {
            assert!(
                at(part) < discard,
                "{group:?}: `{part}` must come before discard"
            );
        }
        for part in after {
            assert!(
                at(part) > discard,
                "{group:?}: `{part}` must come after discard"
            );
        }
    }
    // Die Mischung mit `ANALYSIS_LIGHT` steht einmal, im gemeinsamen Teil.
    assert!(wgsl_fn_body(ANALYSIS_WGSL, "analysed_rgb").contains("ANALYSIS_LIGHT"));
}

#[test]
fn fs_analysis_reads_no_camera_uniform() {
    for (name, fragment) in fragments() {
        let body = wgsl_fn_body(fragment, "fs_analysis");
        assert!(!body.contains("u.eye"), "{name} must not read u.eye");
        assert!(
            !body.contains("u.view_proj"),
            "{name} must not read u.view_proj"
        );
    }
    let stripes = parse(&with_params(STRIPES_WGSL));
    validate(&stripes);
    assert!(
        stripes.global_variables.is_empty(),
        "stripes.wgsl must not declare global variables"
    );
}

/// Die WGSL-Struktur `AnalysisParams` liegt Byte für Byte wie die Rust-Struktur, und das
/// Uniform-Feld der Analyse hat `MAX_ANALYSIS_SLOTS` Plätze in einem Uniform-Puffer.
#[test]
fn params_match_wgsl_layout() {
    use std::mem::{offset_of, size_of};
    let alone = parse(ANALYSIS_PARAMS_WGSL);
    let (_, ty) = alone
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some("AnalysisParams"))
        .expect("AnalysisParams in analysis_params.wgsl");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("AnalysisParams is a struct");
    };
    assert_eq!(*span, 96);
    assert_eq!(size_of::<AnalysisParams>(), 96);
    let at = |name: &str| {
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("field {name} missing in the shader"))
            .offset as usize
    };
    assert_eq!(members.len(), 6);
    assert_eq!(at("mode"), offset_of!(AnalysisParams, mode));
    assert_eq!(at("flags"), offset_of!(AnalysisParams, flags));
    assert_eq!(at("eye"), offset_of!(AnalysisParams, eye));
    assert_eq!(at("right"), offset_of!(AnalysisParams, right));
    assert_eq!(at("up"), offset_of!(AnalysisParams, up));
    assert_eq!(at("back"), offset_of!(AnalysisParams, back));
    const { assert!(size_of::<AnalysisParams>() * MAX_ANALYSIS_SLOTS <= 16_384) };
    let module = parse(&analysis_group_source(AnalysisGroup::Zebra, true));
    let (handle, _) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some("AnalysisParams"))
        .expect("AnalysisParams in the shader");
    let (_, params) = module
        .global_variables
        .iter()
        .find(|(_, g)| g.name.as_deref() == Some("params"))
        .expect("params uniform in the analysis shader");
    assert_eq!(params.space, naga::AddressSpace::Uniform);
    let binding = params.binding.as_ref().expect("params has a binding");
    assert_eq!((binding.group, binding.binding), (1, 0));
    let naga::TypeInner::Array { base, size, stride } = module.types[params.ty].inner else {
        panic!("params is an array");
    };
    assert_eq!(base, handle);
    assert_eq!(stride, 96);
    let naga::ArraySize::Constant(n) = size else {
        panic!("params has a fixed size");
    };
    assert_eq!(n.get() as usize, MAX_ANALYSIS_SLOTS);
}

#[test]
fn zebra_params_pack_the_look() {
    let frame = StripeFrame {
        eye: glam::Vec3::new(1.0, 2.0, 3.0),
        right: glam::Vec3::X,
        up: glam::Vec3::Z,
        back: -glam::Vec3::Y,
    };
    let look = ZebraLook {
        direction: StripeDirection::Horizontal,
        repetitions: 37,
        opacity: 0.25,
        high_quality: true,
        frame,
    };
    let p = AnalysisParams::zebra(&look);
    assert_eq!(p.mode, [ANALYSIS_ZEBRA, 1.0, 37.0, 0.25]);
    assert_eq!(p.flags, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(p.eye, [1.0, 2.0, 3.0, 1.0]);
    assert_eq!(p.right, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(p.up, [0.0, 0.0, 1.0, 0.0]);
    assert_eq!(p.back, [0.0, -1.0, 0.0, 0.0]);
    let plain = AnalysisParams::zebra(&ZebraLook {
        direction: StripeDirection::Vertical,
        high_quality: false,
        ..look
    });
    assert_eq!(plain.mode[1], 0.0);
    assert_eq!(plain.flags[0], 0.0);
}

/// Fragment-Shader je Gruppe (`analysis_<gruppe>.wgsl`).
fn fragments() -> Vec<(&'static str, &'static str)> {
    AnalysisGroup::ALL
        .into_iter()
        .map(|g| (g.name(), analysis_fragment_wgsl(g)))
        .collect()
}

/// Zusammengesetzte Quellen aller Gruppen, mit und ohne genaue Flächenauswertung.
fn composed() -> Vec<(String, String)> {
    AnalysisGroup::ALL
        .into_iter()
        .flat_map(|g| [(g, true), (g, false)])
        .map(|(g, exact)| {
            (
                format!("analysis {} exact {exact}", g.name()),
                analysis_group_source(g, exact),
            )
        })
        .collect()
}
