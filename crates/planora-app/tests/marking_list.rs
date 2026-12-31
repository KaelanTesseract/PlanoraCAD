//! Liste des Markierungsmenüs (TP 8 E3, Spec §5.5): je Zeile der Tabelle ein Test mit der
//! erwarteten Reihenfolge, dazu die Auswahl unter dem Zeiger (§5.1), gemischte Arten, die
//! bleibenden Einträge der heutigen Menüs und der laufende Befehl. Einträge, für die es noch keine
//! Aktion gibt (Drehpunkt, Umbenennen, Profilskizze bearbeiten), stehen nicht in den Listen.

mod common;

use planora_app::command_box::HitAction;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::keymap::Action;
use planora_app::marking_menu::list::{
    CustomKind, ListItem, list_for, list_with_pins, plain_label, select_under_pointer,
};
use planora_app::nav_tool::NavTool;
use planora_app::sketch_state::Tool;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_feature::{FeatureId, FeatureKind, SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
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
                CustomKind::Edit(_) => "~Edit".into(),
                CustomKind::Rename(_) => "~Rename".into(),
                CustomKind::RenameBody(_) => "~RenameBody".into(),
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
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained ViewSetOrbitCenter \
         ViewResetOrbitCenter | ShowAll | Unisolate"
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
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained ViewSetOrbitCenter \
         ViewResetOrbitCenter | ShowAll | Unisolate | ExtrudeSketch plugin:plugin.x"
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
        "MarkingOk MarkingCancel ViewPanTool ViewZoomTool ViewOrbitConstrained ViewSetOrbitCenter \
         ViewResetOrbitCenter | ShowAll | Unisolate | SketchLine"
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
        "MarkingOk MarkingCancel ~Set MoveCopy | PhysicalMaterial Appearance Properties | \
         DeleteSelection RemoveBody ~RenameBody | \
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
        "MarkingOk MarkingCancel ~Set CreateSketch ExtrudeSketch PlaneOffset Shell | EditFeature | \
         PhysicalMaterial Appearance Properties | ToggleVisibility ToggleSelectable | FindInBrowser \
         FindInWindow"
    );
}

#[test]
fn row_edge() {
    let mut s = model();
    let e = edge(&s);
    pick(&mut s, e);
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set Fillet Chamfer | PhysicalMaterial Appearance Properties | \
         ToggleVisibility ToggleSelectable | FindInBrowser FindInWindow"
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
        "MarkingOk MarkingCancel ~Set | ~Edit CanvasCalibrate ~Rename DeleteSelection \
         | ToggleSelectable | FindInBrowser FindInWindow FindInTimeline"
    );
}

/// Ein Schritt je Konstruktionselement: Ebene, Achse, Punkt.
fn constructions(s: &mut AppState) -> [FeatureId; 3] {
    use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
    use planora_feature::{AxisDef, AxisFeature, PointDef, PointFeature};
    let base = PlaneBase::Standard(StandardPlane::XY);
    let line = |a| AxisRef::Standard(a);
    [
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
            base,
            distance: 30.0,
            to: None,
        })),
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPlanes(
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::XZ),
            ),
        }),
        FeatureKind::Point(PointFeature {
            def: PointDef::TwoEdges(line(StdAxis::X), line(StdAxis::Y)),
        }),
    ]
    .map(|kind| s.document.add_feature("Bau", kind).unwrap())
}

/// Gemessen in Fusion am 2026-12-29 (G36): Bearbeiten, Löschen und Umbenennen stehen im Menü.
#[test]
fn row_construction_plane() {
    let mut s = model();
    let [plane, ..] = constructions(&mut s);
    pick(&mut s, Pick::Plane(plane));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | CreateSketch PlaneOffset | ~Edit DeleteSelection ~Rename | \
         ToggleVisibility ToggleSelectable | FindInBrowser FindInWindow FindInTimeline"
    );
}

/// G36: Die Achse hat „Bearbeiten“, der Punkt auch „Umbenennen“; „Auswählbar“ fehlt bei beiden.
#[test]
fn row_construction_axis_and_point() {
    let mut s = model();
    let [_, axis, point] = constructions(&mut s);
    for (p, own, label) in [
        (Pick::Axis(axis), "~Edit", "Konstruktionsachse bearbeiten"),
        (
            Pick::Point(point),
            "~Edit ~Rename",
            "Konstruktionspunkt bearbeiten",
        ),
    ] {
        pick(&mut s, p);
        let list = list_for(&s, false);
        assert_eq!(
            shape(&list),
            format!(
                "MarkingOk MarkingCancel ~Set | {own} | ToggleVisibility | FindInBrowser \
                 FindInWindow FindInTimeline"
            ),
            "{p:?}"
        );
        assert!(
            list.iter()
                .any(|i| matches!(i, ListItem::Custom(c) if c.label == label))
        );
    }
}

/// B13: „Profilskizze bearbeiten“ steht an der Fläche einer Extrusion und öffnet die Skizze.
#[test]
fn a_face_of_an_extrusion_offers_its_profile_sketch() {
    let mut s = model();
    let Pick::SketchCurve { sketch, .. } = finished_sketch(&mut s) else {
        panic!()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: planora_feature::ProfileSel::Index(0),
        height: 5.0,
        taper: 0.0,
        options: None,
    };
    let id = s.document.add_feature("Extrusion", kind).unwrap();
    s.refresh();
    let body = s.bodies.iter().position(|b| b.source.feature == id);
    let body = body.unwrap();
    let face = s.bodies[body].mesh.face_ranges[0].face;
    pick(&mut s, Pick::Face(FaceRef { body, face }));
    let list = list_for(&s, false);
    assert!(shape(&list).contains("| EditFeature ~Edit |"));
    let item = list.into_iter().find_map(|i| match i {
        ListItem::Custom(c) if matches!(c.kind, CustomKind::Edit(_)) => Some(c),
        _ => None,
    });
    let item = item.unwrap();
    assert_eq!(item.label, "Profilskizze bearbeiten");
    item.run(&mut s);
    assert_eq!(s.sketch_session.as_ref().map(|e| e.sketch), Some(sketch));
}

#[test]
fn row_ucs_and_its_children() {
    // BKS (TP 7 E3) wie Achse und Punkt; seine Kinder ohne eigenes „Auswählbar“, die Ebenen mit
    // „Skizze erstellen“ wie im Browser (nicht gegen Fusion gemessen, offene-punkte.md).
    use planora_feature::UcsPart;
    use planora_feature::planes::StdAxis;
    let mut s = model();
    let u = FeatureId(99);
    pick(&mut s, Pick::Ucs(u));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | ToggleVisibility ToggleSelectable | FindInBrowser \
         FindInWindow FindInTimeline"
    );
    pick(&mut s, Pick::UcsPart(u, UcsPart::Plane(StandardPlane::XZ)));
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | CreateSketch | ToggleVisibility | FindInBrowser \
         FindInWindow FindInTimeline"
    );
    for part in [UcsPart::Origin, UcsPart::Axis(StdAxis::Y)] {
        pick(&mut s, Pick::UcsPart(u, part));
        assert_eq!(
            shape(&list_for(&s, false)),
            "MarkingOk MarkingCancel ~Set | ToggleVisibility | FindInBrowser FindInWindow \
             FindInTimeline",
            "{part:?}"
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
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    let curve = s.session_sketch().unwrap().curves().next().map(|(c, _)| c);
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
    // Fläche und Kante: gemeinsam sind OK, Abbrechen, Auswahlsatz, die Einträge zu Material,
    // Darstellung und Eigenschaften (beide Zeilen behalten sie, siehe offene-punkte.md),
    // Ein-/Ausblenden, Auswählbar und die Suchen.
    assert_eq!(
        shape(&list_for(&s, false)),
        "MarkingOk MarkingCancel ~Set | PhysicalMaterial Appearance Properties | ToggleVisibility \
         ToggleSelectable | FindInBrowser FindInWindow"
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
        "MarkingOk MarkingCancel ~Set MoveCopy | PhysicalMaterial ~RemoveMaterial Appearance \
         Properties | DeleteSelection RemoveBody ~RenameBody | ToggleVisibility ToggleSelectable Isolate | FindInBrowser \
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

// ---- Gegenprüfung gegen die heutigen Menüs (Fix-Runde 1) --------------------------------------

/// Alle Einträge der heutigen Körpermenüs (Material, Entfernen-Einträge, Erscheinungsbild, Fläche
/// entfernen, Eigenschaften, Auswahlsatz) stehen bei Körper, Fläche, Kante und Ecke.
#[test]
fn body_menu_entries_stay_for_body_face_edge_and_vertex() {
    let mut s = model();
    let key = s.document.body_key(s.bodies[0].source);
    let pla = planora_material::builtin("pla").unwrap().clone();
    s.document.assign_material(&[key], &pla);
    let look = planora_material::builtin_appearance("paint-green")
        .unwrap()
        .clone();
    s.document.assign_appearance(&[key], &look);
    let f = face(&s);
    let Pick::Face(fr) = f else { unreachable!() };
    // Die Fläche unter dem Rechtsklick hat eine eigene Überschreibung.
    let kernel_ref = planora_app::appearance_dialog::face_ref_of(&s, 0, fr.face).unwrap();
    s.document
        .assign_face_appearance(&[(key, kernel_ref)], &look);
    s.body_pick_face = Some((0, fr.face));
    let eref = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .next()
        .unwrap();
    let targets = [
        Pick::Body(0),
        f,
        edge(&s),
        Pick::Vertex {
            body: 0,
            edge: eref,
            end: false,
        },
    ];
    for p in targets {
        pick(&mut s, p);
        let got = shape(&list_for(&s, false));
        for want in [
            "~Set",
            "PhysicalMaterial",
            "~RemoveMaterial",
            "Appearance",
            "~RemoveAppearance",
            "~RemoveFaceAppearance",
            "Properties",
        ] {
            assert!(
                got.split(' ').any(|w| w == want),
                "{p:?}: {want} fehlt in {got}"
            );
        }
    }
}

#[test]
fn canvas_items_run_the_browser_paths() {
    let mut s = model();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.close_sketch();
    pick(&mut s, Pick::Canvas(id));
    let rename = list_for(&s, false)
        .into_iter()
        .find_map(|i| match i {
            ListItem::Custom(c) if matches!(c.kind, CustomKind::Rename(_)) => Some(c),
            _ => None,
        })
        .unwrap();
    assert!(rename.enabled);
    rename.run(&mut s);
    assert_eq!(s.rename_draft.as_ref().map(|d| d.0), Some(id));
}

// ---- Gesperrte Befehle (Fix-Runde 1) ---------------------------------------------------------

fn tab_ws() -> Workspace {
    de();
    let root = common::temp_root("planora-marking-list");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.json");
    w
}

#[test]
fn locked_commands_are_grey_with_reason_and_do_nothing() {
    let mut w = tab_ws();
    let st = &mut w.active_tab_mut().state;
    st.create_box(DVec3::splat(20.0)).unwrap();
    st.selection.set_single(Some(Pick::Body(0)));
    planora_app::marking_menu::view::open(
        st,
        egui::pos2(10.0, 10.0),
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)),
    );
    w.serve_menu_commands();
    let grey = w.active_tab().state.list_grey.clone();
    let has = |a: Action| grey.iter().any(|(x, why)| *x == a && !why.is_empty());
    // Ohne laufenden Befehl sind OK und Abbrechen gesperrt; die Suchen gehen am gewählten
    // Körper (TP 8 E3, Task 14).
    assert!(has(Action::MarkingOk) && has(Action::MarkingCancel));
    assert!(!has(Action::FindInBrowser) && !has(Action::FindInWindow));
    assert!(!has(Action::Properties) && !has(Action::DeleteSelection));
    // Ein Klick auf einen gesperrten Eintrag tut nichts und meldet den Grund.
    let steps = w.active_tab().history().undo_len();
    let sel = w.active_tab().state.selection.clone();
    w.active_tab_mut().state.list_request = Some(HitAction::App(Action::MarkingOk));
    w.serve_menu_commands();
    let st = &w.active_tab().state;
    assert_eq!(st.selection, sel);
    assert!(st.list_request.is_none());
    assert!(st.info.as_deref().is_some_and(|m| !m.is_empty()), "Grund");
    assert_eq!(w.active_tab().history().undo_len(), steps);
}

/// „Orbitmittelpunkt zurücksetzen“ ist grau mit Grund, solange keiner gesetzt ist (O-A8), auch in
/// der Liste der offenen Skizze; „festlegen“ geht immer.
#[test]
fn reset_orbit_center_is_grey_without_a_center() {
    de();
    let mut w = tab_ws();
    let (set, reset) = (Action::ViewSetOrbitCenter, Action::ViewResetOrbitCenter);
    assert_eq!(plain_label(set), "Orbitmittelpunkt festlegen");
    assert_eq!(plain_label(reset), "Orbitmittelpunkt zurücksetzen");
    assert_eq!(availability(&w, set), Ok(()));
    assert_eq!(
        availability(&w, reset),
        Err("Es ist kein Orbitmittelpunkt gesetzt".into())
    );
    let st = &mut w.active_tab_mut().state;
    st.panes_mut().active_mut().pivot = Some(DVec3::splat(5.0));
    assert_eq!(availability(&w, reset), Ok(()));
    commands::run_action_from(&mut w, reset, Origin::Menu);
    assert_eq!(w.active_tab().state.panes().active().pivot, None);
    assert!(availability(&w, reset).is_err());
}

#[test]
fn finish_sketch_closes_the_sketch_in_one_step_and_is_grey_outside() {
    let mut w = tab_ws();
    assert!(
        availability(&w, Action::FinishSketch).is_err(),
        "ohne Skizze grau"
    );
    let st = &mut w.active_tab_mut().state;
    let id = st
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    st.open_sketch(id).unwrap();
    st.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    w.observe_history(false);
    assert_eq!(availability(&w, Action::FinishSketch), Ok(()));
    let steps = w.active_tab().history().undo_len();
    commands::run_action_from(&mut w, Action::FinishSketch, Origin::Menu);
    w.observe_history(false);
    let st = &w.active_tab().state;
    assert!(st.sketch_session.is_none(), "Skizze zu");
    assert!(st.document.sketch_of(id).unwrap().curves().count() > 0);
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps + 1,
        "ein Schritt"
    );
    assert!(
        availability(&w, Action::FinishSketch).is_err(),
        "danach grau"
    );
}

// ---- Handtest-Nacharbeit ---------------------------------------------------------------------

/// Befund 3 und 7: In der Liste heißen OK und Abbrechen kurz wie in Fusion (die langen Namen
/// bleiben in der Tastenbelegung), „Sichtbarkeit umschalten“ heißt „Ein-/Ausblenden“.
#[test]
fn list_names_are_the_fusion_names() {
    de();
    assert_eq!(plain_label(Action::MarkingOk), "OK");
    assert_eq!(plain_label(Action::MarkingCancel), "Abbrechen");
    assert_eq!(Action::MarkingOk.label(), "OK im Markierungsmenü");
    assert_eq!(
        Action::MarkingCancel.label(),
        "Abbrechen im Markierungsmenü"
    );
    assert_eq!(plain_label(Action::ToggleVisibility), "Ein-/Ausblenden");
    assert_eq!(plain_label(Action::EditFeature), "Element bearbeiten");
    assert_eq!(Action::Redo.label(), "Wiederherstellen");
}

/// Befund 7: „Element bearbeiten“ an einer Fläche bearbeitet das Feature der Fläche wie
/// „Bearbeiten“ im Browser (Fenster angefordert, noch kein Schritt); ohne Fläche grau mit Grund.
#[test]
fn edit_feature_of_a_face_opens_its_feature_without_a_step() {
    let mut w = tab_ws();
    let st = &mut w.active_tab_mut().state;
    st.create_box(DVec3::splat(20.0)).unwrap();
    st.selection.clear();
    w.observe_history(false);
    let why = availability(&w, Action::EditFeature).expect_err("ohne Fläche grau");
    assert_eq!(why, "Erst eine Fläche wählen");
    let st = &mut w.active_tab_mut().state;
    st.selection.set_single(Some(Pick::Body(0)));
    assert!(
        availability(&w, Action::EditFeature).is_err(),
        "Körper: grau"
    );
    let st = &mut w.active_tab_mut().state;
    let f = face(st);
    st.selection.set_single(Some(f));
    let owner = st.bodies[0].source.feature;
    assert_eq!(availability(&w, Action::EditFeature), Ok(()));
    assert_eq!(
        planora_app::browser::face_feature(&w.active_tab().state),
        Ok(owner)
    );
    let steps = w.active_tab().history().undo_len();
    w.active_tab_mut().state.list_request = Some(HitAction::App(Action::EditFeature));
    w.serve_menu_commands();
    w.observe_history(false);
    let st = &w.active_tab().state;
    assert_eq!(
        st.edit_request,
        Some(owner),
        "Fenster des Features angefordert"
    );
    assert_eq!(st.selected_feature, Some(owner));
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps,
        "Öffnen ist kein Schritt"
    );
}

/// „Element bearbeiten“ ändert das Dokument: in alten Versionen grau.
#[test]
fn edit_feature_is_grey_in_old_versions() {
    let mut w = tab_ws();
    let st = &mut w.active_tab_mut().state;
    st.create_box(DVec3::splat(20.0)).unwrap();
    let f = face(st);
    st.selection.set_single(Some(f));
    w.active_tab_mut().read_only = true;
    assert!(availability(&w, Action::EditFeature).is_err());
}
