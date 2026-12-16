//! Gleiche Flächen nach dem Verbinden zusammenführen (TP 5b, Handtest Drehen Befund 5): wie in
//! Fusion keine Naht zwischen Flächen auf demselben Träger.

use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

#[test]
fn two_boxes_side_by_side_become_one_box() {
    // Zwei Quader Fläche an Fläche: Die Vereinigung hat geteilte Seitenflächen; zusammengeführt
    // ist sie ein Quader mit 6 Flächen und 12 Kanten.
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let b = moved(&a, DVec3::new(10.0, 0.0, 0.0));
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    assert!(u.faces.len() > 6, "{}", u.faces.len());
    let m = merge_same_faces(&u, &k().tolerance).expect("gleiche Flächen");
    assert_eq!((m.faces.len(), m.edges.len(), m.vertices.len()), (6, 12, 8));
    validate(&m).unwrap();
}

#[test]
fn boxes_with_a_step_keep_their_different_faces() {
    // Verschieden hohe Quader: Nur die gemeinsamen Ebenen (Boden, Vorder- und Rückseite) werden
    // eins; die Deckflächen liegen verschieden hoch und bleiben getrennt.
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let b = moved(
        &k().make_box(DVec3::new(10.0, 10.0, 5.0)).unwrap(),
        DVec3::new(10.0, 0.0, 0.0),
    );
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    let m = merge_same_faces(&u, &k().tolerance).expect("gleiche Flächen");
    // L-Prisma: 2 L-Flächen + 6 Seiten.
    assert_eq!(m.faces.len(), 8);
    validate(&m).unwrap();
}

#[test]
fn nothing_to_merge_gives_none() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    assert!(merge_same_faces(&a, &k().tolerance).is_none());
}

#[test]
fn a_seam_is_not_counted_as_an_edge() {
    // Voller Zylinder: 3 Flächen; die Naht der Mantelfläche zählt wie in Fusion nicht.
    let c = k().make_cylinder(5.0, 10.0).unwrap();
    let (faces, edges) = k().counts(&c);
    assert_eq!(faces, 3);
    assert_eq!(edges, 2);
}
