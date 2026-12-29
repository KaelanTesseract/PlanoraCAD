//! TP 8 Task 2: `AppState` hält eine Auswahlliste (`Selection`) statt eines einzelnen Treffers,
//! getrennter Körperliste und getrennter Grundebenenwahl (Spec §5.1, §5.7).

mod common;

use planora_app::selection::SelectMode;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::StandardPlane;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, Pick};

fn ws(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Zwei getrennte Quader, je ein Rückgängig-Schritt.
fn two_boxes(w: &mut Workspace) {
    let tab = w.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
}

/// Irgendeine Fläche des Körpers `b`.
fn face_of(s: &AppState, b: usize) -> Pick {
    let (face, _) = s.bodies[b].solid.faces.iter().next().expect("Fläche");
    Pick::Face(FaceRef { body: b, face })
}

#[test]
fn ctrl_click_faces_of_two_bodies_gives_both_bodies() {
    let mut w = ws("planora-sel-two");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(&[f0], SelectMode::Replace);
    s.apply_selection(&[f1], SelectMode::Toggle);
    assert_eq!(s.body_selection(), vec![0, 1]);
    assert_eq!(s.selection.items(), &[f0, f1]);
    assert_eq!(s.primary_pick(), Some(f1));
    assert_eq!(s.selected_body, Some(1), "Körper des Hauptelements");
}

#[test]
fn undo_drops_picks_of_vanished_bodies() {
    let mut w = ws("planora-sel-undo");
    let tab = w.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let s = st(&mut w);
    assert_eq!(s.bodies.len(), 2);
    let f1 = face_of(s, 1);
    s.apply_selection(&[Pick::Body(1), f1], SelectMode::Replace);
    assert_eq!(s.body_selection(), vec![1]);
    w.active_tab_mut().undo().unwrap();
    let s = st(&mut w);
    assert_eq!(s.bodies.len(), 1);
    assert!(s.selection.is_empty(), "Auswahl leer: {:?}", s.selection);
    assert!(s.body_selection().iter().all(|&b| b < s.bodies.len()));
}

#[test]
fn origin_plane_and_body_are_one_list() {
    let mut w = ws("planora-sel-origin");
    two_boxes(&mut w);
    let s = st(&mut w);
    s.select_origin_plane(StandardPlane::XY);
    assert_eq!(s.selected_origin_plane(), Some(StandardPlane::XY));
    assert_eq!(s.selection.items(), &[Pick::OriginPlane(StandardPlane::XY)]);
    // Umschalt+Klick auf einen Körper fügt hinzu.
    s.apply_selection(&[Pick::Body(0)], SelectMode::Add);
    assert_eq!(
        s.selection.items(),
        &[Pick::OriginPlane(StandardPlane::XY), Pick::Body(0)]
    );
    assert_eq!(s.selected_body, Some(0));
    assert_eq!(s.body_selection(), vec![0]);
    // Der Körper ist jetzt das Hauptelement; die Grundebene allein ist nicht mehr „die Wahl“.
    assert_eq!(s.selected_origin_plane(), None);
}

#[test]
fn plain_set_selection_replaces_all() {
    let mut w = ws("planora-sel-replace");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(
        &[Pick::OriginPlane(StandardPlane::YZ), Pick::Body(0), f1],
        SelectMode::Replace,
    );
    assert_eq!(s.selection.len(), 3);
    s.set_selection(Some(f0));
    assert_eq!(s.selection.items(), &[f0]);
    assert_eq!(s.body_selection(), vec![0]);
    assert_eq!(s.selected_body, Some(0));
    s.set_selection(None);
    assert!(s.selection.is_empty());
}

#[test]
fn canvas_selection_is_in_the_list() {
    let mut s = AppState::new();
    // `select_canvas` prüft die Art des Features nicht; geprüft wird nur, dass die Wahl in der
    // Liste steht und das Feature wählt.
    let id = s.create_box(DVec3::splat(10.0)).unwrap();
    s.select_canvas(id);
    assert_eq!(s.selection.items(), &[Pick::Canvas(id)]);
    assert_eq!(s.selected_feature, Some(id));
    assert_eq!(s.selected_body, None);
}

#[test]
fn faces_of_two_bodies_do_not_mark_whole_bodies() {
    let mut w = ws("planora-sel-marks");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(&[f0], SelectMode::Replace);
    s.apply_selection(&[f1], SelectMode::Toggle);
    assert_eq!(s.body_selection(), vec![0, 1]);
    let (highlight, marked) = s.scene_marks();
    assert!(marked.is_empty(), "keine Ganzkörper-Markierung: {marked:?}");
    assert!(highlight.is_selected(&f0) && highlight.is_selected(&f1));
    // Zwei ganz gewählte Körper färben dagegen alle ihre Flächen (Z-10b-3).
    s.set_selection(None);
    s.toggle_body_selected(0, None);
    assert_eq!(s.body_selection(), vec![1, 0]);
    let (_, marked) = s.scene_marks();
    assert!(!marked.is_empty(), "ganze Körper markiert");
}

/// Restpunkt 18: Bekommt eine Rundung andere Kanten, ändern sich die Nummern im ganzen Körper. Eine
/// gewählte Fläche, Kante oder Ecke bleibt dieselbe oder fällt weg; sie springt nie auf eine andere.
#[test]
fn a_recompute_never_moves_the_selection_elsewhere() {
    use planora_app::measure_topo::face_centroid;
    use planora_feature::{BlendArt, FeatureKind};
    use planora_render::EdgeRef;
    use std::collections::BTreeSet;
    // Woran man ein Element wiedererkennt: die Marke der Fläche, bei Kanten die ihrer Nachbarn.
    fn name(s: &AppState, p: Pick) -> String {
        let tag = |f| match &s.bodies[0].solid.faces[f].tag {
            Some(t) => format!("{}/{}", t.origin, t.role),
            None => format!("{:?}", face_centroid(&s.bodies[0].solid, f)),
        };
        let beside = |edge| {
            let uses = planora_kernel::blend::topo::edge_uses(&s.bodies[0].solid, edge);
            let names: BTreeSet<String> = uses.iter().map(|u| tag(u.face)).collect();
            format!("{names:?}")
        };
        match p {
            Pick::Face(r) => tag(r.face),
            Pick::Edge(r) => beside(r.edge),
            Pick::Vertex { edge, end, .. } => {
                let solid = &s.bodies[0].solid;
                let e = &solid.edges[edge];
                let [a, b] = [e.start, e.end].map(|v| solid.vertices[v].point);
                let to = if end { b - a } else { a - b };
                format!("{} {:.0?}", beside(edge), to.normalize() * 10.0)
            }
            other => panic!("{other:?}"),
        }
    }
    fn picks(s: &AppState) -> Vec<Pick> {
        let solid = &s.bodies[0].solid;
        let faces = solid.faces.iter().map(|(face, _)| {
            let body = 0;
            Pick::Face(FaceRef { body, face })
        });
        let edges = solid.edges.iter().flat_map(|(edge, _)| {
            let body = 0;
            [
                Pick::Edge(EdgeRef { body, edge }),
                Pick::Vertex {
                    body,
                    edge,
                    end: true,
                },
            ]
        });
        faces.chain(edges).collect()
    }
    let mut w = ws("planora-sel-springt-nie");
    let tab = w.active_tab_mut();
    tab.state.create_box(DVec3::splat(20.0)).unwrap();
    tab.observe_history(false);
    let edges = ["Wand 1", "Wand 3"].map(|wall| {
        let solid = &tab.state.bodies[0].solid;
        solid.edges_between(|t| t.role == "Deckel", |t| t.role == wall)[0]
    });
    let art = BlendArt::Rundung { radius: 2.0 };
    let step = tab.state.add_blend(0, &edges, art, false).unwrap();
    let both = tab.state.document.feature(step).unwrap().kind.clone();
    let mut one = both.clone();
    let FeatureKind::Verrunden { edges, .. } = &mut one else {
        panic!("{one:?}");
    };
    // Die zweite Kante fällt weg: „Rundung 1“ nennt weiter dieselbe Fläche.
    edges.remove(1);
    let set = |s: &mut AppState, kind: &FeatureKind| {
        let report = s.document.update_with_report(step, |k| *k = kind.clone());
        report.unwrap();
        s.refresh();
    };
    let count = picks(&tab.state).len();
    let mut kept = 0;
    for i in 0..count {
        let tab = w.active_tab_mut();
        let chosen = picks(&tab.state)[i];
        let want = name(&tab.state, chosen);
        tab.state.apply_selection(&[chosen], SelectMode::Replace);
        set(&mut tab.state, &one);
        if let Some(p) = tab.state.primary_pick() {
            assert_eq!(name(&tab.state, p), want, "ohne, Element {i}");
            kept += 1;
        }
        set(&mut tab.state, &both);
        if let Some(p) = tab.state.primary_pick() {
            assert_eq!(name(&tab.state, p), want, "wieder mit, Element {i}");
        }
    }
    assert!(2 * kept > count, "{kept} von {count}");
}

/// Restpunkt 18: Eine Auswahl, deren Kennungen aus einem anderen Körper stammen, führt zu einer
/// Meldung oder zu nichts, nie zu einer anderen Fläche und nie zu einem Absturz.
#[test]
fn picks_of_another_body_do_nothing() {
    use planora_app::hole_dialog::HoleForm;
    use planora_app::measure_target::{MeasureTarget, to_element};
    use planora_render::EdgeRef;
    let mut other = AppState::new();
    other.create_box(DVec3::splat(5.0)).unwrap();
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let foreign = &other.bodies[0].solid;
    let (face, edge) = (
        foreign.faces.iter().next().unwrap().0,
        foreign.edges.iter().next().unwrap().0,
    );
    let (at_face, at_edge) = (FaceRef { body: 0, face }, EdgeRef { body: 0, edge });
    assert!(to_element(&s, &MeasureTarget::Face(at_face)).is_none());
    assert!(to_element(&s, &MeasureTarget::Edge(at_edge)).is_none());
    s.edge_picking = true;
    s.toggle_edge_mark(at_edge, false);
    assert!(s.marked_edges.is_empty());
    let steps = s.document.features().len();
    assert!(s.new_sketch_on_face(0, face).is_err());
    assert_eq!(s.document.features().len(), steps);
    // Mit so einer Auswahl weiterarbeiten: Sie fällt bei der nächsten Neuberechnung weg.
    s.apply_selection(
        &[Pick::Face(at_face), Pick::Edge(at_edge)],
        SelectMode::Replace,
    );
    let _ = HoleForm::new_create(&s);
    s.create_box(DVec3::splat(3.0)).unwrap();
    assert!(
        !s.selection
            .items()
            .iter()
            .any(|p| matches!(p, Pick::Face(_) | Pick::Edge(_)))
    );
}
