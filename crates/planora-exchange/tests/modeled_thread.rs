//! STL und 3MF modellierter Gewinde (TP 11 Etappe 3) sind dicht.

mod common;

use common::{XmlElement, parse_xml, read_zip};
use planora_exchange::*;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::*;
use planora_math::{DVec3, PI, Tolerance};
use planora_mesh::{TessellationOptions, tessellate};

/// M10x1,5 außen (6g) und innen (6H).
const OUTER: ThreadForm = ThreadForm {
    crest: 4.925,
    root: 4.0705,
    flank: 4.464,
    pitch: 1.5,
    half_angle: PI / 6.0,
    right_handed: true,
};
const INNER: ThreadForm = ThreadForm {
    crest: 4.263,
    root: 5.099,
    flank: 4.558,
    ..OUTER
};

fn moved(s: Solid, x: f64, y: f64, z: f64) -> Solid {
    let shift = planora_math::DMat4::from_translation(DVec3::new(x, y, z));
    let mut s = s.transformed(&shift).unwrap();
    s.assign_origin(1);
    s
}

fn threaded(s: &Solid, form: ThreadForm, length: f64) -> Solid {
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = s.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form,
        start: 0.0,
        end: length,
    };
    insert_thread(s, wall, &cut, &Tolerance::default(), None).unwrap()
}

/// Netz des Körpers, wie der Export es bekommt, und sein Volumen.
fn body(name: &str, solid: &Solid) -> ExportBody {
    let options = TessellationOptions {
        chord_tolerance: 0.05,
    };
    let mesh = tessellate(solid, &options).unwrap();
    collect_body(&SolidSource { name, mesh: &mesh }).unwrap()
}

fn bodies() -> [ExportBody; 2] {
    let k = AnalyticKernel::default();
    let rod = moved(k.make_cylinder(OUTER.crest, 30.0).unwrap(), 0.0, 0.0, 0.0);
    let block = k.make_box(DVec3::new(20.0, 20.0, 9.0)).unwrap();
    let hole = moved(k.make_cylinder(INNER.crest, 11.0).unwrap(), 0.0, 0.0, -1.0);
    let block = moved(block, -10.0, -10.0, 0.0);
    let block = k.boolean(&block, &hole, BoolOp::Difference).unwrap();
    [
        body("Bolzen", &threaded(&rod, OUTER, 30.0)),
        body("Mutter", &threaded(&block, INNER, 9.0)),
    ]
}

fn volume(m: &ExchangeMesh) -> f64 {
    m.mass(&MeshTransform::IDENTITY).volume
}

#[track_caller]
fn assert_same_closed(name: &str, got: &ExchangeMesh, want: &ExchangeMesh) {
    let r = check_mesh(got);
    assert!(r.closed, "{name}: {r:?}");
    assert_eq!(r.triangles, want.triangle_count(), "{name}");
    let (v, w) = (volume(got), volume(want));
    assert!((v - w).abs() <= 1e-5 * w, "{name}: {v}, erwartet {w}");
}

#[test]
fn stl_of_modeled_threads_is_closed() {
    for b in bodies() {
        let mut out = Vec::new();
        write_stl(&mut out, std::slice::from_ref(&b)).unwrap();
        let soup = read_stl(&out[..], out.len() as u64, &Progress::new()).unwrap();
        // STL kennt keine gemeinsamen Ecken; gleiche Punkte gehören zusammen.
        assert_same_closed(
            &b.name,
            &weld_exact(&soup.positions, &soup.indices),
            &b.mesh,
        );
    }
}

fn numbers<T: std::str::FromStr>(e: &XmlElement, keys: [&str; 3]) -> [T; 3] {
    keys.map(|key| {
        let value = &e.attrs.iter().find(|(k, _)| k == key).unwrap().1;
        value.parse().ok().unwrap()
    })
}

#[test]
fn threemf_of_modeled_threads_is_closed() {
    for b in bodies() {
        let mut out = Vec::new();
        write_3mf(&mut out, std::slice::from_ref(&b)).unwrap();
        let parts = read_zip(&out).unwrap();
        let model = parts.into_iter().find(|e| e.name == "3D/3dmodel.model");
        let xml = parse_xml(&String::from_utf8(model.unwrap().data).unwrap()).unwrap();
        let named = |name: &'static str| xml.iter().filter(move |e| e.name == name);
        let mesh = ExchangeMesh {
            positions: named("vertex")
                .map(|e| numbers(e, ["x", "y", "z"]))
                .collect(),
            indices: named("triangle")
                .flat_map(|e| numbers::<u32>(e, ["v1", "v2", "v3"]))
                .collect(),
        };
        assert_same_closed(&b.name, &mesh, &b.mesh);
    }
}
