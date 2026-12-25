//! Schritt „Maßstab“ in der Oberfläche (TP 9 E3): Rückgängig, Zeitleiste, Eigenschaften, Suche,
//! Löschen und Bearbeiten. Das Fenster dazu kommt mit einem eigenen Test.

use planora_app::browser;
use planora_app::icons::FeatureIcon;
use planora_app::properties::feature_rows;
use planora_app::state::AppState;
use planora_app::undo_labels;
use planora_app::workspace::Workspace;
use planora_feature::planes::PointRef;
use planora_feature::{
    BodyRef, BodyScale, FeatureId, FeatureKind, FeatureStatus, ScaleFactors, SketchPlane,
};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;

/// Arbeitsbereich mit zwei Würfeln „KoerperA“ und „KoerperB“ (Kante 10).
fn two_boxes() -> Workspace {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    for name in ["KoerperA", "KoerperB"] {
        let id = s.create_box(DVec3::splat(10.0)).unwrap();
        s.rename_feature(id, name).unwrap();
    }
    s.select_single_body(None);
    w.active_tab_mut().observe_history(false);
    w
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Skaliert `bodies` um den Ursprung, X mit 2, Y mit 1, Z mit 0,5.
fn scale(s: &mut AppState, bodies: Vec<BodyRef>) -> FeatureId {
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies,
        point: PointRef::Origin,
        factors: ScaleFactors::Axes(DVec3::new(2.0, 1.0, 0.5)),
    });
    let id = s.add_feature(None, kind).unwrap();
    let f = s.document.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    id
}

fn sources(s: &AppState) -> Vec<BodyRef> {
    s.bodies.iter().map(|b| b.source).collect()
}

fn names(s: &AppState) -> Vec<&str> {
    s.bodies.iter().map(|b| b.name.as_str()).collect()
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

#[test]
fn one_undo_step_with_its_name() {
    let mut w = two_boxes();
    let before = sources(st(&mut w));
    let old = st(&mut w).snapshot();
    let id = scale(st(&mut w), before.clone());
    let s = st(&mut w);
    assert_eq!(s.document.feature(id).unwrap().name, "Maßstab 1");
    assert_eq!(names(s), ["KoerperA", "KoerperB"]);
    let new = s.snapshot();
    assert_eq!(undo_labels::describe_change(&old, &new), "Maßstab");

    let tab = w.active_tab_mut();
    let steps = tab.history().undo_len();
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), steps + 1);
    tab.undo().unwrap();
    assert_eq!(sources(&tab.state), before);
    tab.redo().unwrap();
    assert_eq!(sources(&tab.state), [body(id, 0), body(id, 1)]);
    let (low, high) = tab.state.bodies[1].bounds;
    let size = high - low;
    assert!(size.distance(DVec3::new(20.0, 10.0, 5.0)) < 1e-3, "{size}");

    // Auch ein geänderter Faktor heißt „Maßstab“.
    let s = &mut tab.state;
    let old = s.snapshot();
    s.document
        .update(id, |k| {
            if let FeatureKind::ScaleBodies(scale) = k {
                scale.factors = ScaleFactors::Uniform(3.0);
            }
        })
        .unwrap();
    assert_eq!(undo_labels::describe_change(&old, &s.snapshot()), "Maßstab");
}

#[test]
fn icon_and_properties_describe_the_step() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let bodies = sources(s);
    let id = scale(s, bodies);
    let f = s.document.feature(id).unwrap();
    assert_eq!(FeatureIcon::of(&f.kind), FeatureIcon::Scale);
    let row = |label: String, value: &str| (label, value.to_string());
    let want = [
        row(tr!("props-body"), "KoerperA"),
        row(tr!("props-body"), "KoerperB"),
        row(tr!("move-slot-point"), &tr!("plane-value-origin")),
        row("X-Maßstab".into(), "2"),
        row("Y-Maßstab".into(), "1"),
        row("Z-Maßstab".into(), "0,5"),
    ];
    assert_eq!(feature_rows(s, f), want);
}

/// „In Fenster suchen“ und die Baumzeile finden je Körper dessen eigenen Stand.
#[test]
fn each_body_leads_to_its_own_result() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let bodies = sources(s);
    let id = scale(s, bodies.clone());
    assert_eq!(s.document.ends_of_step(bodies[1].feature), [body(id, 1)]);
    let rows = browser::body_row_facts(s);
    let found: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(found, ["KoerperA", "KoerperB"]);
}

/// Löschen des Schritts bringt die Körper zurück und nennt Skizzen auf ihren Flächen.
#[test]
fn deleting_the_step_brings_the_bodies_back() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let bodies = sources(s);
    let id = scale(s, bodies.clone());
    let face = {
        let solid = s.document.body(body(id, 0)).unwrap();
        let (face, _) = solid.faces.iter().next().unwrap();
        let tol = planora_math::Tolerance::default();
        planora_feature::FaceRef::from_face(solid, face, &tol).unwrap()
    };
    let sk = s.add_sketch(SketchPlane::OnFace(face)).unwrap();
    let name = s.document.feature(sk).unwrap().name.clone();
    let plan = browser::delete_plan(s, id);
    assert!(format!("{plan:?}").contains(&name), "{plan:?}");
    s.delete_feature(id).unwrap();
    assert_eq!(sources(s), bodies);
}

/// Ein Körper lässt sich samt seinem Maßstab löschen, solange der Schritt nur ihn skaliert.
#[test]
fn deleting_a_scaled_body_takes_its_step_along() {
    let mut w = two_boxes();
    let s = st(&mut w);
    let bodies = sources(s);
    let id = scale(s, vec![bodies[0]]);
    let index = sources(s).iter().position(|b| b.feature == id).unwrap();
    s.delete_body(index).unwrap();
    assert!(s.document.feature(id).is_none());
    assert_eq!(names(s), ["KoerperB"]);
}

/// Ein Doppelklick öffnet das Fenster „Maßstab“, kein anderes; schließt es, bleibt nichts zurück.
#[test]
fn a_double_click_on_the_step_opens_its_window() {
    let mut w = two_boxes();
    let bodies = sources(st(&mut w));
    let id = scale(st(&mut w), bodies);
    let tab = w.active_tab_mut();
    tab.observe_history(false);
    let steps = tab.history().undo_len();
    browser::edit(&mut tab.state, id);
    let request = tab.state.edit_request.take().unwrap();
    tab.open_edit(request);
    assert!(tab.feature_dialog.is_none() && tab.state.move_dialog.is_none());
    let dialog = tab.state.scale_dialog.as_ref();
    assert_eq!(dialog.and_then(|d| d.editing()), Some(id));
    tab.close_construct_dialog();
    tab.settle_edit_marker();
    tab.observe_history(false);
    assert!(tab.state.edit_marker.is_none());
    assert_eq!(tab.history().undo_len(), steps);
    assert_eq!(sources(&tab.state), [body(id, 0), body(id, 1)]);
}
