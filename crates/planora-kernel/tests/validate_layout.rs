//! Der Validator prüft, ob Kanten an ihren Ecken enden und ob die Ränder einer Fläche richtig
//! ineinander liegen.

mod face_common;
mod shell_common;

use face_common::circle_at;
use planora_kernel::*;
use planora_math::DVec3;
use shell_common::*;

/// U-Profil: zwei Zinken 10 × 10 mit gleich hoher Stirn, jede mit einem Loch.
fn two_prongs() -> Solid {
    let block = extrude_at(rect(0.0, 0.0, 30.0, 10.0), 0.0, 20.0);
    let gap = extrude_at(rect(10.0, -1.0, 20.0, 11.0), 5.0, 20.0);
    let drilled = minus(&minus(&block, &gap), &circle_at(5.0, 5.0, 2.0, -1.0, 30.0));
    minus(&drilled, &circle_at(25.0, 5.0, 3.0, -1.0, 30.0))
}

/// Die Stirnflächen oben, mit je einem Loch.
fn tops(s: &Solid) -> Vec<Id<Face>> {
    let at_top = |f: &Face| {
        let v = s.edges[f.outer.half_edges[0].edge].start;
        let Surface::Plane { frame } = &f.surface else {
            return false;
        };
        frame.z.z.abs() > 0.9 && (s.vertices[v].point.z - 20.0).abs() < 1e-9
    };
    let found: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| at_top(f))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(found.len(), 2);
    found
}

#[test]
fn an_edge_must_end_at_its_corners() {
    let mut s = two_prongs();
    validate(&s).unwrap();
    let (corner, _) = s.vertices.iter().next().unwrap();
    s.vertices[corner].point += DVec3::new(0.0, 0.0, 0.01);
    assert!(
        matches!(validate(&s), Err(ValidationError::EdgeEnd(_))),
        "{:?}",
        validate(&s)
    );
}

/// Die Löcher der beiden Stirnflächen vertauscht: Jede Kante bleibt zweimal benutzt, jede Kurve liegt auf
/// ihrer Ebene. Nur die Lage der Ränder ist falsch.
#[test]
fn a_hole_must_lie_in_its_own_face() {
    let mut s = two_prongs();
    let faces = tops(&s);
    let (a, b) = (faces[0], faces[1]);
    let hole = s.faces[a].inner.clone();
    s.faces[a].inner = std::mem::replace(&mut s.faces[b].inner, hole);
    assert!(
        matches!(validate(&s), Err(ValidationError::LoopLayout(_))),
        "{:?}",
        validate(&s)
    );
}

#[test]
fn the_outer_boundary_runs_around_the_hole() {
    let mut s = two_prongs();
    let top = tops(&s)[0];
    let f = &mut s.faces[top];
    std::mem::swap(&mut f.outer, &mut f.inner[0]);
    assert!(
        matches!(validate(&s), Err(ValidationError::LoopLayout(_))),
        "{:?}",
        validate(&s)
    );
}
