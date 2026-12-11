use planora_kernel::*;
use planora_math::*;

fn tri_solid() -> (Solid, Id<Edge>, Id<Edge>) {
    let mut s = Solid::new();
    let a = s.add_vertex(DVec3::new(0.0, 0.0, 0.0));
    let b = s.add_vertex(DVec3::new(1.0, 0.0, 0.0));
    let c = s.add_vertex(DVec3::new(0.0, 1.0, 0.0));
    let line = |from: DVec3, to: DVec3| Curve::Line {
        origin: from,
        dir: (to - from).normalize(),
    };
    let e1 = s.add_edge(line(DVec3::ZERO, DVec3::X), 0.0, 1.0, a, b);
    let e2 = s.add_edge(line(DVec3::X, DVec3::Y), 0.0, 2f64.sqrt(), b, c);
    (s, e1, e2)
}

#[test]
fn half_edge_endpoints_follow_direction() {
    let (s, e1, _) = tri_solid();
    let fwd = HalfEdge {
        edge: e1,
        forward: true,
    };
    let bwd = HalfEdge {
        edge: e1,
        forward: false,
    };
    assert_eq!(s.half_edge_start(fwd), s.edges[e1].start);
    assert_eq!(s.half_edge_end(fwd), s.edges[e1].end);
    assert_eq!(s.half_edge_start(bwd), s.edges[e1].end);
    assert_eq!(s.half_edge_end(bwd), s.edges[e1].start);
}

#[test]
fn loop_reversed_flips_order_and_direction() {
    let (_, e1, e2) = tri_solid();
    let l = Loop {
        half_edges: vec![
            HalfEdge {
                edge: e1,
                forward: true,
            },
            HalfEdge {
                edge: e2,
                forward: true,
            },
        ],
    };
    let r = l.reversed();
    assert_eq!(
        r.half_edges,
        vec![
            HalfEdge {
                edge: e2,
                forward: false
            },
            HalfEdge {
                edge: e1,
                forward: false
            },
        ]
    );
    assert_eq!(r.reversed(), l);
}

#[test]
fn seal_puts_all_faces_into_one_shell() {
    let (mut s, e1, _) = tri_solid();
    let face = Face {
        surface: Surface::Plane {
            frame: Frame::WORLD,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![HalfEdge {
                edge: e1,
                forward: true,
            }],
        },
        inner: vec![],
        patch: None,
        tag: None,
    };
    let f1 = s.add_face(face.clone());
    let f2 = s.add_face(face);
    s.seal();
    assert_eq!(s.shells.len(), 1);
    assert_eq!(s.shells[0].faces, vec![f1, f2]);
}

/// Platte 30 × 20 × 5 mit einer Bohrung (Flächen mit inneren Schleifen).
fn plate_with_hole() -> Solid {
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(30.0, 20.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(15.0, 10.0), 4.0)],
    };
    extrude(&profile, &Frame::WORLD, 5.0, &Tolerance::default()).unwrap()
}

#[test]
fn turning_twice_gives_the_same_solid() {
    let s = plate_with_hole();
    assert!(s.faces.iter().any(|(_, f)| !f.inner.is_empty()));
    let once = s.turned_inside_out();
    let twice = once.turned_inside_out();
    assert_eq!(once.faces.len(), s.faces.len());
    assert_eq!(twice.faces.len(), s.faces.len());
    assert_eq!(twice.edges.len(), s.edges.len());
    assert_eq!(twice.vertices.len(), s.vertices.len());
    for (id, f) in s.faces.iter() {
        let o = &once.faces[id];
        assert_eq!(o.same_sense, !f.same_sense, "turned once: sense");
        assert_eq!(o.outer, f.outer.reversed(), "turned once: outer loop");
        let inner: Vec<Loop> = f.inner.iter().map(Loop::reversed).collect();
        assert_eq!(o.inner, inner, "turned once: inner loops");
        let t = &twice.faces[id];
        assert_eq!(t.same_sense, f.same_sense);
        assert_eq!(t.outer, f.outer);
        assert_eq!(t.inner, f.inner);
        assert_eq!(t.patch, f.patch);
        assert_eq!(t.tag, f.tag);
        assert_eq!(format!("{:?}", t.surface), format!("{:?}", f.surface));
    }
    assert_eq!(
        twice
            .shells
            .iter()
            .map(|sh| sh.faces.clone())
            .collect::<Vec<_>>(),
        s.shells
            .iter()
            .map(|sh| sh.faces.clone())
            .collect::<Vec<_>>()
    );
    assert!(validate(&twice).is_ok());
}
