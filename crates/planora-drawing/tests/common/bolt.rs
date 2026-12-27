//! Bolzen mit modelliertem Gewinde als Testkörper.

use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};

/// M10x1,5 außen (6g).
pub const M10: ThreadForm = ThreadForm {
    crest: 4.925,
    root: 4.0705,
    flank: 4.464,
    pitch: 1.5,
    half_angle: PI / 6.0,
    right_handed: true,
};

/// Bolzen mit `turns` Gängen auf voller Länge.
pub fn bolt(turns: u32) -> Solid {
    let length = f64::from(turns) * M10.pitch;
    let mut s = AnalyticKernel::default()
        .make_cylinder(M10.crest, length)
        .unwrap();
    s.assign_origin(1);
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = s.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form: M10,
        start: 0.0,
        end: length,
    };
    insert_thread(&s, wall, &cut, &Tolerance::default(), None).unwrap()
}

/// Der Bolzen mit einem Querloch Ø 2 entlang x in der Höhe `z`.
pub fn drilled(s: &Solid, z: f64) -> Solid {
    let k = AnalyticKernel::default();
    let across =
        DMat4::from_translation(DVec3::new(-10.0, 0.0, z)) * DMat4::from_rotation_y(PI / 2.0);
    let tool = k.make_cylinder(1.0, 20.0).unwrap().transformed(&across);
    k.boolean(s, &tool.unwrap(), BoolOp::Difference).unwrap()
}
