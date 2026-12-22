//! Liste des Markierungsmenüs (TP 8 E3, Spec §5.5): je Zeile der Tabelle ein Test mit der
//! erwarteten Reihenfolge, dazu die Auswahl unter dem Zeiger (§5.1), gemischte Arten, die
//! bleibenden Einträge der heutigen Menüs und der laufende Befehl. Einträge, für die es noch keine
//! Aktion gibt (Drehpunkt, Umbenennen, Element bearbeiten, Profilskizze bearbeiten), stehen nicht
//! in den Listen.

use planora_app::command_box::HitAction;
use planora_app::keymap::Action;
use planora_app::marking_menu::list::{
    CustomKind, ListItem, list_for, list_with_pins, select_under_pointer,
};
use planora_app::nav_tool::NavTool;
use planora_app::sketch_state::Tool;
use planora_app::state::AppState;
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_render::{EdgeRef, FaceRef, Pick};

fn de() {
    planora_i18n::set_global(planora_i18n::german());
}

/// Die Liste als eine Zeile: Aktionsnamen (Debug), Sondereinträge als `~Name`, Trennstrich `|`.
fn shape(list: &[ListItem]) -> String {
    list.iter()
        .map(|i| match i {
            ListItem::Separator => "|".to_string(),
            ListItem::Action(a) => format!("{a:?}"),
            ListItem::Plugin(id) => format!("plugin:{id}"),
            ListItem::Custom(c) => match &c.kind {
                CustomKind::CreateSelectionSet => "~Set".into(),
                CustomKind::RemoveMaterial(_) => "~RemoveMaterial".into(),
                CustomKind::RemoveAppearance(_) => "~RemoveAppearance".into(),
                CustomKind::RemoveFaceAppearance(_) => "~RemoveFaceAppearance".into(),
                CustomKind::ShowDimensions(_) => "~ShowDimensions".into(),
            },
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn model() -> AppState {
    de();
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s
}

fn face(s: &AppState) -> Pick {
    let face = s.bodies[0].mesh.face_ranges[0].face;
    Pick::Face(FaceRef { body: 0, face })
}

fn edge(s: &AppState) -> Pick {
    let edge = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .next()
        .unwrap();
    Pick::Edge(EdgeRef { body: 0, edge })
}

fn pick(s: &mut AppState, p: Pick) {
    s.selection.set_single(Some(p));
}

/// Eine fertige Skizze mit Rechteck; liefert ihre Kennung und eine ihrer Kurven.
fn finished_sketch(s: &mut AppState) -> Pick {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    s.close_sketch();
    let curve = s
        .document
        .sketch_of(id)
        .unwrap()
        .curves()
        .next()
        .map(|(c, _)| c)
        .unwrap();
    Pick::SketchCurve { sketch: id, curve }
}

// ---- Zeilen der Tabelle §5.5 --------------------------------------------------------------

#[test]
fn row_nothing_selected_model() {
    let s = model();
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained | ShowAll | Unisolate"
    );
}

#[test]
fn row_nothing_selected_ends_with_the_pins() {
    let s = model();
    let pins = [
        HitAction::App(Action::ExtrudeSketch),
        HitAction::Plugin("plugin.x".into()),
    ];
    assert_eq!(
        shape(&list_with_pins(&s, false, &pins)),
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained | ShowAll | \
         Unisolate | ExtrudeSketch plugin:plugin.x"
    );
}

#[test]
fn row_nothing_selected_sketch_is_like_the_model_with_sketch_pins() {
    let mut s = model();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let pins = [HitAction::App(Action::SketchLine)];
    assert_eq!(
        shape(&list_with_pins(&s, true, &pins)),
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained | ShowAll | \
         Unisolate | SketchLine"
    );
    assert_eq!(
        shape(&list_for(&s, true)),
        shape(&list_for(&AppState::new(), false)),
        "ohne Anheftungen dieselbe Liste wie im Modell"
    );
}

#[test]
fn row_body() {
    let mut s = model();
    pick(&mut s, Pick::Body(0));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | PhysicalMaterial Appearance Properties | DeleteSelection | \
         ToggleVisibility ToggleSelectable Isolate | FindInBrowser FindInWindow FindInTimeline"
    );
}

#[test]
fn row_face() {
    let mut s = model();
    let f = face(&s);
    pick(&mut s, f);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set CreateSketch ExtrudeSketch PlaneOffset | PhysicalMaterial \
         Appearance Properties | ToggleVisibility ToggleSelectable | FindInBrowser FindInWindow"
    );
}

#[test]
fn row_edge() {
    let mut s = model();
    let e = edge(&s);
    pick(&mut s, e);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set Fillet Chamfer | ToggleVisibility ToggleSelectable | \
         FindInBrowser FindInWindow"
    );
}

#[test]
fn row_finished_sketch_curve_or_point() {
    let mut s = model();
    let curve = finished_sketch(&mut s);
    pick(&mut s, curve);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | ExtrudeSketch RevolveSketch PlaneOffset | \
         SketchEditPicked ~ShowDimensions | ToggleVisibility ToggleSelectable | FindInBrowser \
         FindInWindow FindInTimeline"
    );
    // Ein Punkt der Skizze hat dieselbe Zeile.
    let Pick::SketchCurve { sketch, .. } = curve else {
        unreachable!()
    };
    let point = s
        .document
        .sketch_of(sketch)
        .unwrap()
        .points()
        .next()
        .map(|(p, _)| p)
        .unwrap();
    let want = shape(&list_for(&s, false));
    pick(&mut s, Pick::SketchPoint { sketch, point });
    assert_eq!(shape(&list_for(&s, false)), want);
}

#[test]
fn row_vertex_is_like_the_body() {
    let mut s = model();
    pick(&mut s, Pick::Body(0));
    let body = shape(&list_for(&s, false));
    let edge = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .next()
        .unwrap();
    pick(
        &mut s,
        Pick::Vertex {
            body: 0,
            edge,
            end: false,
        },
    );
    assert_eq!(shape(&list_for(&s, false)), body);
}

#[test]
fn row_canvas() {
    let mut s = model();
    pick(&mut s, Pick::Canvas(FeatureId(99)));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | ToggleSelectable | FindInBrowser FindInWindow \
         FindInTimeline"
    );
}

#[test]
fn row_construction_plane() {
    let mut s = model();
    pick(&mut s, Pick::Plane(FeatureId(99)));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | CreateSketch PlaneOffset | ToggleVisibility \
         ToggleSelectable | FindInBrowser FindInWindow FindInTimeline"
    );
}

#[test]
fn row_construction_axis_and_point() {
    let mut s = model();
    for p in [Pick::Axis(FeatureId(99)), Pick::Point(FeatureId(99))] {
        pick(&mut s, p);
        assert_eq!(
            shape(&list_for(&s, false)),
            "MarkingOk MarkingCancel ~Set | ToggleVisibility ToggleSelectable | FindInBrowser \
             FindInWindow FindInTimeline",
            "{p:?}"
        );
    }
}

#[test]
fn origin_plane_row_without_edit_lock_timeline() {
    let mut s = model();
    pick(&mut s, Pick::OriginPlane(StandardPlane::XY));
    // Wie die Zeile der Konstruktionsebene, aber ohne „Auswählbar“ und „In Zeitachse suchen“
    // („Element bearbeiten“ gibt es noch nicht).
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | CreateSketch PlaneOffset | ToggleVisibility | \
         FindInBrowser FindInWindow"
    );
}

#[test]
fn row_sketch_curve_in_the_open_sketch() {
    let mut s = model();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let ids = {
        let (_, sk) = s.session_sketch_mut().unwrap();
        sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
            .unwrap()
    };
    let curve = s.session_sketch().unwrap().curves().next().map(|(c, _)| c);
    let _ = ids;
    s.sketch_session.as_mut().unwrap().selection =
        vec![planora_app::sketch_state::Item::Curve(curve.unwrap())];
    assert_eq!(
        shape(&list_for(&s, true)),
        "MarkingOk MarkingCancel | SketchCopy SketchCut SketchPaste | SketchToggleCurvature | \
         FindInBrowser"
    );
}

#[test]
fn row_running_command() {
    let mut s = model();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.sketch_session.as_mut().unwrap().tool = Tool::Line;
    for in_sketch in [true, false] {
        assert_eq!(
            shape(&list_for(&s, in_sketch)),
            "MarkingOk MarkingCancel",
            "in_sketch={in_sketch}"
        );
    }
}

#[test]
fn running_command_only_ok_cancel() {
    // Auch mit gewähltem Körper zeigt die Liste nur OK und Abbrechen.
    let mut s = model();
    pick(&mut s, Pick::Body(0));
    s.start_nav_tool(NavTool::Pan);
    assert!(s.running_command().is_some());
    assert_eq!(shape(&list_for(&s, false)), "MarkingOk MarkingCancel");
}

// ---- Gemischte Arten, leere Fläche, laufender Befehl ----------------------------------------

#[test]
fn mixed_kinds_only_common_entries() {
    let mut s = model();
    let (f, e) = (face(&s), edge(&s));
    s.selection.set_single(Some(f));
    s.selection
        .apply(&[e], planora_app::selection::SelectMode::Add);
    // Fläche und Kante: OK, Abbrechen, Auswahlsatz, Ein-/Ausblenden, Auswählbar, Suchen.
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | ToggleVisibility ToggleSelectable | FindInBrowser \
         FindInWindow"
    );
}

#[test]
fn mixed_body_and_face_keep_what_both_have() {
    let mut s = model();
    let f = face(&s);
    s.selection.set_single(Some(Pick::Body(0)));
    s.selection
        .apply(&[f], planora_app::selection::SelectMode::Add);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | PhysicalMaterial Appearance Properties | ToggleVisibility \
         ToggleSelectable | FindInBrowser FindInWindow"
    );
}

#[test]
fn existing_body_menu_entries_kept() {
    let mut s = model();
    pick(&mut s, Pick::Body(0));
    let key = s.document.body_key(s.bodies[0].source);
    let pla = planora_material::builtin("pla").unwrap().clone();
    // Ohne Material erscheint „Material entfernen“ nicht, mit Material hinter „Material“.
    assert!(!shape(&list_for(&s, false)).contains("~RemoveMaterial"));
    s.document.assign_material(&[key], &pla);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | PhysicalMaterial ~RemoveMaterial Appearance Properties | \
         DeleteSelection | ToggleVisibility ToggleSelectable Isolate | FindInBrowser \
         FindInWindow FindInTimeline"
    );
    // Auch an der Fläche und an der Kante bleibt der Eintrag, wo er gilt.
    let f = face(&s);
    pick(&mut s, f);
    assert!(shape(&list_for(&s, false)).contains("~RemoveMaterial"));
    // Der Eintrag nimmt das Material wirklich weg (derselbe Weg wie das Menü des Fensters).
    let item = list_for(&s, false)
        .into_iter()
        .find_map(|i| match i {
            ListItem::Custom(c) if matches!(c.kind, CustomKind::RemoveMaterial(_)) => Some(c),
            _ => None,
        })
        .unwrap();
    item.run(&mut s);
    assert!(s.material_removal.is_some());
}

#[test]
fn custom_items_have_text_and_checkmark() {
    let mut s = model();
    let curve = finished_sketch(&mut s);
    pick(&mut s, curve);
    let item = list_for(&s, false)
        .into_iter()
        .find_map(|i| match i {
            ListItem::Custom(c) if matches!(c.kind, CustomKind::ShowDimensions(_)) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(item.checked, Some(false));
    assert_eq!(item.label, "Maße anzeigen");
    item.run(&mut s);
    let again = list_for(&s, false)
        .into_iter()
        .find_map(|i| match i {
            ListItem::Custom(c) if matches!(c.kind, CustomKind::ShowDimensions(_)) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(again.checked, Some(true), "ein Klick schaltet den Haken");
}

#[test]
fn empty_space_keeps_selection_and_its_list() {
    let mut s = model();
    pick(&mut s, Pick::Body(0));
    let before = shape(&list_for(&s, false));
    select_under_pointer(&mut s, None);
    assert_eq!(s.selection.items(), [Pick::Body(0)]);
    assert_eq!(
        shape(&list_for(&s, false)),
        before,
        "weiter die Körperliste"
    );
}

#[test]
fn unselected_target_replaces_and_selected_target_keeps() {
    let mut s = model();
    let (f, e) = (face(&s), edge(&s));
    pick(&mut s, f);
    select_under_pointer(&mut s, Some(e));
    assert_eq!(s.selection.items(), [e], "nicht gewähltes Ziel ersetzt");
    s.selection
        .apply(&[f], planora_app::selection::SelectMode::Add);
    select_under_pointer(&mut s, Some(e));
    assert_eq!(s.selection.len(), 2, "gewähltes Ziel behält die Auswahl");
}

#[test]
fn right_click_during_command_keeps_selection_and_fields() {
    let mut s = model();
    let (f, e) = (face(&s), edge(&s));
    pick(&mut s, f);
    s.start_nav_tool(NavTool::Pan);
    assert!(s.running_command().is_some());
    select_under_pointer(&mut s, Some(e));
    assert_eq!(s.selection.items(), [f], "Auswahl bleibt");
    select_under_pointer(&mut s, None);
    assert_eq!(s.selection.items(), [f]);
}
