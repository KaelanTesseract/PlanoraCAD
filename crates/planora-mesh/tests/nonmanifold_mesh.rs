//! Körper, die sich nur an einer geraden Kante berühren (TP 5a): Netz, Dichtheit, Volumen.

use planora_kernel::boolean::*;
use planora_kernel::topology::nonmanifold_edges;
use planora_kernel::*;
use planora_math::*;
use planora_mesh::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

/// Zwei Würfel 10, die sich nur an der Kante x = y = 10 berühren (Volumen 2000).
fn edge_touching() -> Solid {
    k().boolean(
        &cube(10.0),
        &moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
        BoolOp::Union,
    )
    .unwrap()
}

fn mesh_of(s: &Solid, tol: f64) -> Mesh {
    tessellate(
        s,
        &TessellationOptions {
            chord_tolerance: tol,
        },
    )
    .unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} != {b}");
}

#[test]
fn edge_touching_union_mesh_is_watertight() {
    let s = edge_touching();
    let m = mesh_of(&s, 0.001);
    assert!(is_watertight(&m, 1e-6));
    let mp = mass_properties(&m);
    close(mp.volume, 2000.0);
    assert!(mp.closed);
}

fn tris(m: &Mesh) -> Vec<[u32; 3]> {
    m.indices.as_chunks::<3>().0.to_vec()
}

fn with_tris(m: &Mesh, t: &[[u32; 3]]) -> Mesh {
    let mut m = m.clone();
    m.indices = t.iter().flatten().copied().collect();
    m
}

#[test]
fn imbalance_at_the_pinch_edge_is_not_watertight() {
    let m = mesh_of(&edge_touching(), 0.001);
    let on_edge = |i: u32| {
        let p = m.positions[i as usize];
        (p.x - 10.0).abs() < 1e-9 && (p.y - 10.0).abs() < 1e-9
    };
    let mut t = tris(&m);
    let at = t
        .iter()
        .position(|tri| tri.iter().filter(|&&i| on_edge(i)).count() == 2)
        .unwrap();
    t.remove(at);
    assert!(!is_watertight(&with_tris(&m, &t), 1e-6));
}

#[test]
fn duplicated_shell_is_not_watertight() {
    let m = mesh_of(&edge_touching(), 0.001);
    let mut t = tris(&m);
    t.extend(tris(&m));
    assert!(!is_watertight(&with_tris(&m, &t), 1e-6));
}

#[test]
fn shell_with_mirrored_copy_is_not_watertight() {
    let m = mesh_of(&edge_touching(), 0.001);
    let mut t = tris(&m);
    t.extend(tris(&m).iter().map(|&[a, b, c]| [a, c, b]));
    assert!(!is_watertight(&with_tris(&m, &t), 1e-6));
}

#[test]
fn two_sided_fin_is_not_watertight() {
    let m = mesh_of(&edge_touching(), 0.001);
    let mut t = tris(&m);
    let [a, b, c] = t[0];
    t.push([a, b, c]);
    t.push([a, c, b]);
    assert!(!is_watertight(&with_tris(&m, &t), 1e-6));
}

#[test]
fn open_mesh_still_not_watertight() {
    let s = edge_touching();
    let mut m = mesh_of(&s, 0.001);
    // Ein Dreieck weglassen: eine Kante ohne Gegenkante.
    m.indices.truncate(m.indices.len() - 3);
    assert!(!is_watertight(&m, 1e-6));
}

#[test]
fn fine_tessellation_of_pinch_edge_stays_watertight() {
    // Würfel mit Zylinderbohrung neben der Klemmkante.
    let body = edge_touching();
    let bore = moved(
        &k().make_cylinder(2.0, 14.0).unwrap(),
        DVec3::new(6.5, 6.5, -2.0),
    );
    let s = k().boolean(&body, &bore, BoolOp::Difference).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.shells.len(), 1);
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    for tol in [0.1, 0.01, 0.0005, 0.00005] {
        let m = mesh_of(&s, tol);
        assert!(is_watertight(&m, 1e-6), "tol {tol}");
        // Das Vieleck liegt innerhalb des Kreises: Volumen höchstens um die Sehnenabweichung zu groß.
        let v = mass_properties(&m).volume;
        let expect = 2000.0 - std::f64::consts::PI * 4.0 * 10.0;
        assert!(
            v >= expect - 1e-6 && v - expect < 40.0 * tol * 20.0,
            "{tol}: {v}"
        );
    }
}

#[test]
fn boolean_on_a_pinched_body_keeps_one_shell() {
    // Sacklochtasche in Würfel A: Klemmkante bleibt, Netz dicht, Volumen stimmt.
    let body = edge_touching();
    let r = 2.0;
    let pocket = moved(
        &k().make_cylinder(r, 10.0).unwrap(),
        DVec3::new(5.0, 5.0, 5.0),
    );
    let s = k().boolean(&body, &pocket, BoolOp::Difference).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.shells.len(), 1);
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    let m = mesh_of(&s, 0.0005);
    assert!(is_watertight(&m, 1e-6));
    let expect = 2000.0 - std::f64::consts::PI * r * r * 5.0;
    // Das Netz ist ein Vieleck; die Sehnenabweichung kostet etwas Volumen.
    let v = mass_properties(&m).volume;
    assert!(
        (v - expect).abs() < 0.05 && v >= expect - 1e-9,
        "{v} / {expect}"
    );
}

#[test]
fn boolean_removing_half_of_the_contact_keeps_the_rest() {
    // Quader über der halben Kantenlänge (z 0..5) entfernt beidseitig Material: Kante bleibt auf z 5..10.
    let body = edge_touching();
    let cutter = moved(
        &k().make_box(DVec3::new(4.0, 4.0, 6.0)).unwrap(),
        DVec3::new(8.0, 8.0, -1.0),
    );
    let s = k().boolean(&body, &cutter, BoolOp::Difference).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.shells.len(), 1);
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    let m = mesh_of(&s, 0.001);
    assert!(is_watertight(&m, 1e-6));
    close(mass_properties(&m).volume, 2000.0 - 40.0);
}
