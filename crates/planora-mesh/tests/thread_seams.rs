//! Nähte modellierter Gewinde sind keine Kanten der Ansicht (TP 11 Etappe 3). Der Kernel teilt jede
//! Gewindefläche in zwei Abschnitte je Gang; sichtbar bleiben nur die Schraubenkanten.

use planora_kernel::face_ops::{Cutter, FaceCutter, split_faces};
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, PI, Tolerance};
use planora_mesh::{Mesh, TessellationOptions, check_face_boundaries, is_watertight, tessellate};
use std::collections::HashSet;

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

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn tol() -> Tolerance {
    Tolerance::default()
}

/// Zylinder entlang Z mit Marken an allen Flächen, wie aus einem Schritt.
fn cylinder(radius: f64, z: f64, height: f64) -> Solid {
    let mut s = k()
        .make_cylinder(radius, height)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::Z * z))
        .unwrap();
    let ids: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        s.faces[id].tag = Some(FaceTag {
            origin: 1,
            role: format!("f{}", id.index()),
        });
    }
    s
}

fn wall(s: &Solid, radius: f64) -> Id<Face> {
    let fits = |f: &Face| matches!(f.surface, Surface::Cylinder { radius: r, .. } if (r - radius).abs() < 1e-9);
    s.faces.iter().find(|(_, f)| fits(f)).unwrap().0
}

fn threaded(s: &Solid, form: ThreadForm, start: f64, end: f64) -> Solid {
    let cut = ThreadCut { form, start, end };
    insert_thread(s, wall(s, form.crest), &cut, &tol(), None).unwrap()
}

/// Bolzen mit `turns` Gängen auf voller Länge.
fn bolt(turns: u32) -> Solid {
    let length = f64::from(turns) * OUTER.pitch;
    threaded(&cylinder(OUTER.crest, 0.0, length), OUTER, 0.0, length)
}

fn mesh(s: &Solid) -> Mesh {
    let options = TessellationOptions {
        chord_tolerance: 0.05,
    };
    let m = tessellate(s, &options).unwrap();
    assert!(is_watertight(&m, 1e-6));
    check_face_boundaries(s, &m).unwrap();
    m
}

/// Kanten zwischen zwei verschiedenen Flächen mit derselben Marke.
fn between_equal(s: &Solid) -> HashSet<Id<Edge>> {
    let mut sides: Vec<Vec<Id<Face>>> = vec![Vec::new(); s.edges.len()];
    for (id, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(&f.inner) {
            for he in &lp.half_edges {
                sides[he.edge.index()].push(id);
            }
        }
    }
    let same = |used: &[Id<Face>]| match *used {
        [a, b] => a != b && s.faces[a].tag == s.faces[b].tag,
        _ => false,
    };
    let edges = sides.iter().enumerate().filter(|(_, used)| same(used));
    edges.map(|(i, _)| Id::from_index(i)).collect()
}

fn ids(lines: &[planora_mesh::EdgeLine]) -> HashSet<Id<Edge>> {
    lines.iter().map(|l| l.edge).collect()
}

/// Genau die Kanten `hidden` fehlen in der Ansicht; jede Kante hat einen Linienzug.
fn assert_hidden(what: &str, s: &Solid, hidden: &HashSet<Id<Edge>>) {
    let m = mesh(s);
    assert_eq!(&ids(&m.seam_lines), hidden, "{what}");
    assert!(ids(&m.edge_lines).is_disjoint(hidden), "{what}");
    assert_eq!(m.edge_lines.len() + hidden.len(), s.edges.len(), "{what}");
    for (id, _) in s.edges.iter() {
        assert_eq!(m.line(id).map(|l| l.edge), Some(id), "{what}");
    }
}

#[test]
fn seams_are_not_edges() {
    let s = bolt(20);
    let seams = between_equal(&s);
    // 40 Abschnittsgrenzen mit Spitze, Grund und zwei Flanken.
    assert_eq!(seams.len(), 160);
    assert_hidden("M10x1,5", &s, &seams);
    // Vier Schraubenkanten je Abschnitt bleiben.
    let m = mesh(&s);
    let helix = |l: &&planora_mesh::EdgeLine| {
        l.points[0].z != l.points[l.points.len() - 1].z && l.faces.len() == 2
    };
    assert_eq!(m.edge_lines.iter().filter(helix).count(), 4 * 41);
}

/// Auch nach einem Teilgewinde, im Loch, linksgängig, gedreht, gespiegelt, skaliert und mit Querloch.
#[test]
fn seams_vanish_on_every_thread() {
    let left = ThreadForm {
        right_handed: false,
        ..OUTER
    };
    let rod = |form| threaded(&cylinder(OUTER.crest, 0.0, 9.0), form, 1.5, 6.0);
    let block = k().make_box(DVec3::new(20.0, 20.0, 6.0)).unwrap();
    let center = DMat4::from_translation(DVec3::new(-10.0, -10.0, 0.0));
    let nut = |form: ThreadForm| {
        let hole = cylinder(form.crest, -1.0, 8.0);
        let block = block.transformed(&center).unwrap();
        let s = k().boolean(&block, &hole, BoolOp::Difference).unwrap();
        threaded(&s, form, 0.0, 6.0)
    };
    let tilted = DMat4::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7)
        * DMat4::from_translation(DVec3::new(5.0, -3.0, 40.0));
    let moved = |s: &Solid, m: DMat4| s.transformed(&m).unwrap();
    let mirror = DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
    let drill = DMat4::from_translation(DVec3::new(0.0, 0.0, 4.6))
        * DMat4::from_rotation_y(PI / 2.0)
        * DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0));
    let drill = moved(&k().make_cylinder(1.0, 20.0).unwrap(), drill);
    let crossed = k()
        .boolean(&rod(OUTER), &drill, BoolOp::Difference)
        .unwrap();
    let cases = [
        ("Teilgewinde", rod(OUTER)),
        ("links", rod(left)),
        ("innen", nut(INNER)),
        ("gedreht", moved(&rod(OUTER), tilted)),
        ("gespiegelt", moved(&rod(OUTER), mirror)),
        (
            "doppelt so groß",
            moved(&rod(OUTER), DMat4::from_scale(DVec3::splat(2.0))),
        ),
        ("Querloch", crossed),
    ];
    for (what, s) in cases {
        let seams = between_equal(&s);
        assert!(seams.len() >= 12, "{what}: {}", seams.len());
        assert_hidden(what, &s, &seams);
    }
}

/// Kopierte Körper und stehen gebliebene Werkzeuge tragen erweiterte Rollen.
#[test]
fn seams_vanish_on_copies() {
    let s = bolt(3);
    let seams = between_equal(&s);
    let renamed = |role: &dyn Fn(&str) -> String| {
        let mut s = s.clone();
        let ids: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            let tag = s.faces[id].tag.as_mut().unwrap();
            tag.role = role(&tag.role);
        }
        s
    };
    let copy = |r: &str| copy_role(r, 2, 7);
    let tool = |r: &str| format!("tool#1/{r}");
    assert_hidden("kopiert", &renamed(&copy), &seams);
    assert_hidden("Kopie der Kopie", &renamed(&|r| copy(&copy(r))), &seams);
    assert_hidden("Werkzeug", &renamed(&tool), &seams);
    assert_hidden("kopiertes Werkzeug", &renamed(&|r| copy(&tool(r))), &seams);
}

/// Die Trennlinie einer von Hand geteilten Fläche bleibt, obwohl beide Stücke Marke und Träger
/// teilen.
#[test]
fn a_split_by_hand_stays_visible() {
    let s = bolt(4);
    let seams = between_equal(&s).len();
    let tag = |f: &Face| f.tag.clone();
    let split_at = |z: f64| {
        let faces: Vec<_> = s
            .faces
            .iter()
            .filter(|(_, f)| !matches!(f.surface, Surface::Plane { .. }))
            .map(|(id, _)| id)
            .collect();
        let frame = Frame {
            origin: DVec3::Z * z,
            ..Frame::WORLD
        };
        let cutter = FaceCutter::Surface {
            cutter: Cutter::Plane(frame),
            extend: false,
        };
        split_faces(&s, &faces, &[cutter], &tol(), None)
            .unwrap()
            .solid
    };
    let t = split_at(3.1);
    let at_cut = |id: Id<Edge>| {
        let e = &t.edges[id];
        [e.start, e.end]
            .iter()
            .all(|v| (t.vertices[*v].point.z - 3.1).abs() < 1e-6)
    };
    let (cut, hidden): (HashSet<_>, HashSet<_>) =
        between_equal(&t).into_iter().partition(|id| at_cut(*id));
    // Umlaufend: Spitze, Grund und beide Flanken.
    assert_eq!(cut.len(), 4);
    assert!(hidden.len() >= seams);
    assert_hidden("geteilt", &t, &hidden);
    assert!(t.faces.iter().all(|(_, f)| tag(f).is_some()));
}

/// Zwei Hälften eines glatten Zylinders mit derselben Marke behalten ihre Kante.
#[test]
fn a_plain_body_has_no_seams() {
    let s = cylinder(5.0, 0.0, 10.0);
    let cutter = FaceCutter::Surface {
        cutter: Cutter::Plane(Frame {
            origin: DVec3::Z * 4.0,
            ..Frame::WORLD
        }),
        extend: false,
    };
    let s = split_faces(&s, &[wall(&s, 5.0)], &[cutter], &tol(), None)
        .unwrap()
        .solid;
    assert_eq!(between_equal(&s).len(), 1);
    assert_hidden("glatt", &s, &HashSet::new());
}
