//! Zebra Task 5: das WGSL-Modul der Flächenauswertung ohne GPU prüfen (naga): gültig, Layout der
//! Flächentabelle wie in Rust, Konstanten wie auf der CPU, Ersatzmodul ohne Speicherpuffer.

use naga::valid::{Capabilities, ValidationFlags, Validator};
use planora_render::analysis::{
    DEGENERATE_SIN, FACE_CONE, FACE_CYLINDER, FACE_MESH, FACE_NURBS, FACE_PLANE, FACE_SPHERE,
    FACE_TORUS, GpuFace, MAX_GPU_DEGREE, NEWTON_STEPS, POLE_TANGENT_RATIO, SURFACE_EVAL_WGSL,
    SURFACE_STUB_WGSL, UV_MARGIN,
};

const PROBE_NORMALS_WGSL: &str = include_str!("probe_normals.wgsl");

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
    let module = parse(&format!("{SURFACE_EVAL_WGSL}\n{PROBE_NORMALS_WGSL}"));
    validate(&module);
    for name in ["surf_eval", "newton_uv", "face_normal_raw", "face_normal"] {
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
    let module = parse(SURFACE_STUB_WGSL);
    validate(&module);
    assert!(
        module
            .functions
            .iter()
            .any(|(_, f)| f.name.as_deref() == Some("face_normal")),
        "stub needs face_normal"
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
    let module = parse(SURFACE_EVAL_WGSL);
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
