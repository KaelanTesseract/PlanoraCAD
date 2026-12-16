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

/// Gibt allen Flächen von `s` die Herkunft `origin` (Rolle: Index der Fläche).
fn tagged(mut s: Solid, origin: u64) -> Solid {
    let ids: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    for (i, id) in ids.into_iter().enumerate() {
        s.faces[id].tag = Some(FaceTag {
            origin,
            role: format!("f{i}"),
        });
    }
    s
}

fn origins(s: &Solid, origin: u64) -> usize {
    s.faces
        .iter()
        .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == origin))
        .count()
}

#[test]
fn merging_at_the_tool_leaves_far_faces_and_their_tags_alone() {
    // Fix-Runde 1 (I1): Quader 1 und 2 sind früher ohne Zusammenführen verbunden (geteilte
    // Seitenflächen bei x = 10). Quader 3 (Werkzeug, Herkunft 3) kommt bei x = 20 dazu: Nur seine
    // Seiten und die von Quader 2 werden eins, mit der Marke von Quader 2; Quader 1 bleibt.
    let c = k().make_box(DVec3::splat(10.0)).unwrap();
    let a = tagged(c.clone(), 1);
    let b = tagged(moved(&c, DVec3::new(10.0, 0.0, 0.0)), 2);
    let t = tagged(moved(&c, DVec3::new(20.0, 0.0, 0.0)), 3);
    let ab = k().boolean(&a, &b, BoolOp::Union).unwrap();
    assert_eq!(ab.faces.len(), 10);
    let all = k().boolean(&ab, &t, BoolOp::Union).unwrap();
    assert_eq!(all.faces.len(), 14);
    let m = merge_same_faces_at(&all, &k().tolerance, Some(3)).expect("Berührung mit Werkzeug");
    assert_eq!(m.faces.len(), 10);
    assert_eq!(origins(&m, 1), 5, "Quader 1 unverändert");
    assert_eq!(origins(&m, 2), 4, "Marke des Zielkörpers");
    assert_eq!(origins(&m, 3), 1, "nur die freie Stirnfläche des Werkzeugs");
    // Die Flächen von Quader 1 sind dieselben wie vorher (Marken und Anzahl).
    let tags = |s: &Solid| {
        let mut v: Vec<String> = s
            .faces
            .iter()
            .filter_map(|(_, f)| {
                f.tag
                    .as_ref()
                    .filter(|t| t.origin == 1)
                    .map(|t| t.role.clone())
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(tags(&m), tags(&all));
    validate(&m).unwrap();
    // Ohne Grenze würde alles eins (6 Flächen).
    assert_eq!(
        merge_same_faces(&all, &k().tolerance).unwrap().faces.len(),
        6
    );
}
