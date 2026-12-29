//! Ovale Flächen beim Ersetzen, Verschieben und Versetzen ihrer Nachbarn (T-C2, Nachtrag): Sie
//! bleiben exakt oval. Sollwerte: `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    FaceChange, FaceEdit, FaceOpError, ReplaceTarget, edit_faces, replace_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use shell_common::*;
use std::f64::consts::PI;

type Got = Result<Vec<Solid>, FaceOpError>;

/// In x auf das 1,6-fache gestreckt.
fn stretched(s: &Solid) -> Solid {
    s.scaled(DVec3::ZERO, v3(1.6, 1.0, 1.0)).unwrap()
}

/// Kegelstumpf (oder Zylinder) um z, `r0` unten, `r1` in der Höhe `h`, gestreckt.
fn oval(r0: f64, r1: f64, h: f64) -> Solid {
    let round = if r0 == r1 {
        k().make_cylinder(r0, h).unwrap()
    } else {
        // Der Kegel bis zur Spitze, auf der Höhe `h` gekappt.
        let whole = r0 * h / (r0 - r1);
        let cap = k().make_box(v3(100.0, 100.0, 200.0)).unwrap();
        let cap = moved(&cap, &DMat4::from_translation(v3(-50.0, -50.0, h)));
        minus(&k().make_cone(r0, whole).unwrap(), &cap)
    };
    stretched(&round)
}

/// Platte 60 × 60 × 10 mit ovalem Zapfen, 20 hoch.
fn plate_with_boss() -> Solid {
    let plate = k().make_box(v3(60.0, 60.0, 10.0)).unwrap();
    let plate = moved(&plate, &DMat4::from_translation(v3(-30.0, -30.0, 0.0)));
    let boss = moved(
        &oval(10.0, 10.0, 25.0),
        &DMat4::from_translation(DVec3::Z * 5.0),
    );
    union(&plate, &boss)
}

fn oval_faces(s: &Solid) -> Vec<Id<Face>> {
    let found = s.faces.iter().filter(|(_, f)| f.surface.is_elliptic());
    found.map(|(id, _)| id).collect()
}

fn shifted(s: &Solid, faces: &[Id<Face>], m: DMat4) -> Got {
    let edit = FaceEdit {
        faces: faces.to_vec(),
        change: FaceChange::Move(m),
    };
    edit_faces(s, &edit, &Tolerance::default(), None)
}

fn onto(s: &Solid, faces: &[Id<Face>], target: ReplaceTarget<'_>) -> Got {
    replace_faces(s, faces, target, &Tolerance::default(), None)
}

/// Volumen, Flächenzahl und Zahl der ovalen Flächen; keine Fläche ist Freiform.
fn is(what: &str, got: Got, want: f64, faces: usize, ovals: usize) -> Solid {
    let mut got = got.unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(got.len(), 1, "{what}");
    let b = got.remove(0);
    validate(&b).unwrap();
    println!("{what}: {:.4} gerechnet {want:.4}", volume(&b));
    assert!((volume(&b) - want).abs() < 1e-3, "{what}: {}", volume(&b));
    assert_eq!(
        (b.faces.len(), oval_faces(&b).len()),
        (faces, ovals),
        "{what}"
    );
    let nurbs = |f: &Face| matches!(f.surface, Surface::Nurbs(_));
    assert!(!b.faces.iter().any(|(_, f)| nurbs(f)), "{what}");
    b
}

/// Ebene um `a` Grad um die Linie x = 0 auf der Höhe `z` geneigt.
fn slope(z: f64, a: f64) -> Frame {
    let (sin, cos) = a.to_radians().sin_cos();
    Frame::from_origin_normal(DVec3::Z * z, v3(-sin, 0.0, cos))
}

fn poses() -> [DMat4; 2] {
    [
        DMat4::IDENTITY,
        DMat4::from_translation(v3(7.0, -3.0, 11.0))
            * DMat4::from_axis_angle(v3(1.0, 2.0, -0.5).normalize(), 0.8),
    ]
}

fn placed(f: Frame, m: &DMat4) -> Frame {
    f.transformed(m)
}

/// Deckel und Boden im gedrehten Körper: die ebene Fläche mit dieser Außennormale.
fn flat(s: &Solid, m: &DMat4, n: DVec3) -> Id<Face> {
    let n = m.transform_vector3(n);
    faces_where(s, |_, o| o.dot(n) > 1.0 - 1e-9)[0]
}

#[test]
fn the_lid_of_an_oval_body_changes() {
    // Zylinder und Kegelstumpf: Deckel 10° schräg, Deckel +2, Deckel +5 (Fusion).
    let cases = [
        (
            oval(10.0, 10.0, 30.0),
            [15079.645, 16084.954, 17592.919],
            32.821,
        ),
        (
            oval(10.0, 5.0, 30.0),
            [8792.280, 9031.404, 9325.876],
            31.347,
        ),
    ];
    for (i, (upright, want, height)) in cases.into_iter().enumerate() {
        for (j, m) in poses().iter().enumerate() {
            let s = moved(&upright, m);
            let lid = flat(&s, m, DVec3::Z);
            let what = |name: &str| format!("Körper {i}, Lage {j}, {name}");
            let plane = placed(slope(30.0, 10.0), m);
            let b = is(
                &what("schräg"),
                onto(&s, &[lid], ReplaceTarget::Plane(plane)),
                want[0],
                3,
                1,
            );
            // Bis zu dieser Höhe reicht der Mantel (Fusion).
            let up = |p: DVec3| m.inverse().transform_point3(p).z;
            let rim = b.edges.iter().flat_map(|(_, e)| {
                (0..=400).map(|k| e.curve.point(e.t0 + (e.t1 - e.t0) * k as f64 / 400.0))
            });
            let top = rim.map(up).fold(f64::MIN, f64::max);
            assert!((top - height).abs() < 1e-3, "{top}");
            is(&what("Deckel +2"), offset(&s, &[lid], 2.0), want[1], 3, 1);
            let along = m.transform_vector3(DVec3::Z * 5.0);
            let lift = DMat4::from_translation(along);
            is(
                &what("Deckel z+5"),
                shifted(&s, &[lid], lift),
                want[2],
                3,
                1,
            );
        }
    }
}

#[test]
fn an_oval_wall_moves() {
    for m in &poses() {
        let along = |v: DVec3| DMat4::from_translation(m.transform_vector3(v));
        let s = moved(&oval(10.0, 10.0, 30.0), m);
        let b = is(
            "Mantel x+5",
            shifted(&s, &oval_faces(&s), along(v3(5.0, 0.0, 0.0))),
            15079.645,
            3,
            1,
        );
        // Die Achse ist mitgewandert, die Halbachsen sind dieselben.
        let f = &b.faces[oval_faces(&b)[0]].surface;
        assert!((f.axis_ratio() - 1.0 / 1.6).abs() < 1e-12);
        let axis = m.inverse().transform_point3(f.frame().origin);
        assert!((axis.x - 5.0).abs() < 1e-9 && axis.y.abs() < 1e-9, "{axis}");

        let s = moved(&plate_with_boss(), m);
        let boss = oval_faces(&s);
        assert_eq!(boss.len(), 1);
        is(
            "Zapfen x+5",
            shifted(&s, &boss, along(v3(5.0, 0.0, 0.0))),
            46053.096,
            8,
            1,
        );
        is(
            "Zapfen y−4",
            shifted(&s, &boss, along(v3(0.0, -4.0, 0.0))),
            46053.096,
            8,
            1,
        );
        let side = flat(&s, m, DVec3::X);
        is(
            "Plattenseite x+5",
            shifted(&s, &[side], along(v3(5.0, 0.0, 0.0))),
            49053.096,
            8,
            1,
        );
        is(
            "Plattenseite −3",
            offset(&s, &[side], -3.0),
            46053.096 - 1800.0,
            8,
            1,
        );
    }
}

/// Um seine Achse gedreht oder gekippt: Der Querschnitt senkrecht zur Achse bleibt, der waagrechte
/// Schnitt wächst mit 1/cos.
#[test]
fn an_oval_wall_turns() {
    let s = plate_with_boss();
    let boss = oval_faces(&s);
    let base = 36000.0;
    let turn = DMat4::from_rotation_z(0.7);
    is(
        "Zapfen gedreht",
        shifted(&s, &boss, turn),
        base + 160.0 * PI * 20.0,
        8,
        1,
    );
    let hub = DVec3::Z * 10.0;
    let tip =
        DMat4::from_translation(hub) * DMat4::from_rotation_y(0.2) * DMat4::from_translation(-hub);
    let got = shifted(&s, &boss, tip);
    is(
        "Zapfen gekippt",
        got,
        base + 160.0 * PI * 20.0 / 0.2f64.cos(),
        8,
        1,
    );
}

/// Ein ovales Loch: Die Wand zeigt nach innen, und der Deckel wandert mit seinem Rand.
#[test]
fn an_oval_hole_follows() {
    let plate = moved(
        &k().make_box(v3(60.0, 60.0, 20.0)).unwrap(),
        &DMat4::from_translation(v3(-30.0, -30.0, 0.0)),
    );
    let tool = moved(
        &oval(10.0, 5.0, 40.0),
        &DMat4::from_translation(DVec3::Z * -10.0),
    );
    let s = minus(&plate, &tool);
    let hole = oval_faces(&s);
    // Waagrechte Fläche des Kegels auf der Höhe z ist 1,6·π·r², r = 10 − (z + 10)/8.
    let part = |a: f64, b: f64| {
        let r = |z: f64| 10.0 - (z + 10.0) / 8.0;
        1.6 * PI * (b - a) / 3.0 * (r(a) * r(a) + r(a) * r(b) + r(b) * r(b))
    };
    is(
        "Deckel +4",
        offset(&s, &[top(&s)], 4.0),
        3600.0 * 24.0 - part(0.0, 24.0),
        7,
        1,
    );
    is(
        "Boden −4",
        offset(&s, &[bottom(&s)], -4.0),
        3600.0 * 16.0 - part(4.0, 20.0),
        7,
        1,
    );
    let along = DMat4::from_translation(v3(6.0, -7.0, 0.0));
    is(
        "Loch verschoben",
        shifted(&s, &hole, along),
        3600.0 * 20.0 - part(0.0, 20.0),
        7,
        1,
    );
    // Entlang der Achse wird der Kegel an der Platte weiter.
    let up = DMat4::from_translation(DVec3::Z * 3.0);
    is(
        "Loch z+3",
        shifted(&s, &hole, up),
        3600.0 * 20.0 - part(-3.0, 17.0),
        7,
        1,
    );
}

/// Der Deckel eines Quaders wird durch eine liegende ovale Fläche ersetzt.
#[test]
fn a_flat_face_becomes_oval() {
    let lie = DMat4::from_translation(v3(20.0, 0.0, 5.0)) * DMat4::from_rotation_x(-PI / 2.0);
    let roof = moved(
        &moved(
            &stretched(&k().make_cylinder(20.0, 80.0).unwrap()),
            &DMat4::from_translation(DVec3::Z * -25.0),
        ),
        &lie,
    );
    let s = quader();
    let target = ReplaceTarget::Face(&roof, oval_faces(&roof)[0]);
    // z(x) = 5 + 20·√(1 − ((x − 20)/32)²), aufsummiert über 30 mm Tiefe.
    let half = 20.0 / 32.0;
    let area = 20.0 * 32.0 * (half * (1.0f64 - half * half).sqrt() + half.asin());
    is(
        "ovales Dach",
        onto(&s, &[top(&s)], target),
        30.0 * (200.0 + area),
        6,
        1,
    );
}

/// Versetzen der ovalen Fläche selbst ergäbe eine Freiformfläche.
#[test]
fn an_oval_wall_is_not_offset() {
    let s = oval(10.0, 10.0, 30.0);
    let got = offset(&s, &oval_faces(&s), 2.0);
    assert!(matches!(got, Err(FaceOpError::Unsupported(_))), "{got:?}");
}

/// Ovaler Zapfen auf einer liegenden Welle: Der Fuß ist eine Freiformkurve und wandert mit.
#[test]
fn an_oval_boss_on_a_shaft_moves() {
    let shaft = k().make_cylinder(30.0, 120.0).unwrap();
    let lie = DMat4::from_rotation_y(PI / 2.0) * DMat4::from_translation(DVec3::Z * -60.0);
    let s = union(&moved(&shaft, &lie), &oval(10.0, 10.0, 45.0));
    let boss = oval_faces(&s);
    let faces = s.faces.len();
    let along = DMat4::from_translation(v3(8.0, 0.0, 0.0));
    is(
        "Zapfen längs",
        shifted(&s, &boss, along),
        volume(&s),
        faces,
        1,
    );
    let lid = flat(&s, &DMat4::IDENTITY, DVec3::Z);
    is(
        "Deckel +3",
        offset(&s, &[lid], 3.0),
        volume(&s) + 480.0 * PI,
        faces,
        1,
    );
}
