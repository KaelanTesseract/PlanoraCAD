//! Kennungen aus einem anderen Körper (Restpunkt 18): Was die Oberfläche mit einer Auswahl aufruft,
//! meldet einen gewöhnlichen Fehler oder „nicht gefunden“. Vorher traf eine Kennung aus Körper A in
//! Körper B still die Fläche oder Kante mit derselben Nummer.

use planora_feature::{EdgeRef, FaceRef};
use planora_kernel::face_ops::{FaceChange, FaceEdit};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendError, BlendKind, BlendRequest, Edge, Face, Id, Kernel, Solid,
    catch_foreign,
};
use planora_math::{DVec3, Tolerance};
use planora_mesh::{Discretizer, TessellationOptions, tessellate, tessellate_face};

fn block(size: f64) -> Solid {
    let mut s = AnalyticKernel::default()
        .make_box(DVec3::splat(size))
        .unwrap();
    s.assign_origin(1);
    s
}

fn first(s: &Solid) -> (Id<Face>, Id<Edge>) {
    let face = s.faces.iter().next().unwrap().0;
    let edge = s.edges.iter().next().unwrap().0;
    (face, edge)
}

/// Eigener Körper und fremde Kennungen, die es der Nummer nach auch dort gibt.
fn foreign() -> (Solid, Id<Face>, Id<Edge>) {
    let (face, edge) = first(&block(10.0));
    let own = block(20.0);
    let (a, b) = first(&own);
    assert_eq!((face, edge), (a, b), "gleiche Nummern");
    (own, face, edge)
}

#[test]
fn references_are_refused() {
    let (s, face, edge) = foreign();
    let tol = Tolerance::default();
    assert!(FaceRef::from_face(&s, face, &tol).is_err());
    assert!(EdgeRef::from_edge(&s, edge, &tol).is_err());
    let (own_face, own_edge) = first(&s);
    let r = FaceRef::from_face(&s, own_face, &tol).unwrap();
    EdgeRef::from_edge(&s, own_edge, &tol).unwrap();
    let beside = planora_feature::first_face(&s, own_edge, &r);
    let foreign = planora_feature::first_face(&s, edge, &r);
    assert_eq!(foreign, None, "eigene Kante: {beside:?}");
}

#[test]
fn measured_values_are_not_a_number() {
    let (s, face, edge) = foreign();
    use planora_measure::{
        edge_circle, edge_length, face_area, face_circle, face_radius, loop_length,
    };
    assert!(edge_length(&s, edge).is_nan());
    assert!(loop_length(&s, face).is_nan());
    assert!(face_area(&s, face).is_nan());
    assert!(edge_circle(&s, edge).is_none());
    assert!(face_circle(&s, face).is_none());
    assert!(face_radius(&s, face).is_none());
    assert_eq!(edge_length(&s, first(&s).1), 20.0);
}

#[test]
fn meshes_know_their_body() {
    let (s, face, edge) = foreign();
    let options = TessellationOptions::default();
    let disc = Discretizer::new(&s, options.chord_tolerance);
    assert!(tessellate_face(&s, face, &disc).is_err());
    assert!(disc.edge_polyline(&s, edge).is_empty());
    let mesh = tessellate(&s, &options).unwrap();
    assert!(mesh.line(edge).is_none());
    assert!(mesh.line(first(&s).1).is_some());
}

/// Der Kern lehnt fremde Kennungen mit seinen gewöhnlichen Meldungen ab.
#[test]
fn kernel_operations_refuse_them() {
    let (s, face, edge) = foreign();
    let k = AnalyticKernel::default();
    let request = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 1.0 },
        tangent_chain: true,
    };
    let round = catch_foreign(|| k.blend(&s, &request).map(|_| ()));
    assert!(
        matches!(round, Ok(Err(BlendError::EdgeNotFound))),
        "{round:?}"
    );
    let edit = FaceEdit {
        faces: vec![face],
        change: FaceChange::Offset(1.0),
    };
    let moved = catch_foreign(|| {
        planora_kernel::face_ops::edit_faces(&s, &edit, &Tolerance::default(), None).map(|_| ())
    });
    assert!(matches!(moved, Ok(Err(_))), "{moved:?}");
    assert!(planora_kernel::blend::chain::tangent_chain(&s, edge).is_empty());
}
