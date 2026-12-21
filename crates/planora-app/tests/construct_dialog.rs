//! TP 7 Etappe 1, Task 5: gemeinsames Fenster „Konstruktionsgeometrie“ (Spec 5.1). Typ und
//! Methode oben, die Felder der Methode darunter; Menüeinträge öffnen es vorgewählt. Ohne
//! Fenster: Zustand, `Workspace` und egui-Bilder.

mod common;

use egui::{Event, Key, Modifiers};
use planora_app::app;
use planora_app::axis_info::AxisCommand;
use planora_app::commands;
use planora_app::construct_dialog::{ConstructDialog, ConstructMethod, ConstructType};
use planora_app::plane_dialog::{PlaneClick, PlaneCommand, SlotValue};
use planora_app::point_info::PointCommand;
use planora_app::workspace::Workspace;
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PlaneSize};
use planora_feature::{AxisDef, FeatureId, FeatureKind, StandardPlane};
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-construct-dialog");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1920.0, 1080.0),
        )),
        events,
        ..Default::default()
    }
}

fn esc() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

/// Zeigt das Fenster ein Bild lang; `true`, solange es offen bleibt.
fn frame(c: &egui::Context, d: &mut ConstructDialog, w: &mut Workspace, ev: Vec<Event>) -> bool {
    let s = &mut w.active_tab_mut().state;
    let mut open = true;
    let out = c.run_ui(raw(ev), |ui| open = d.show(ui.ctx(), s));
    out.drop_without_applying_deltas();
    open
}

/// Ebene „Ebene 1“: 10 mm über XY, mit Versatz 5 mm und erweiterter Größe.
fn plane_with_offset_and_size(w: &mut Workspace) -> FeatureId {
    let mut pf = PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 10.0,
        to: None,
    });
    pf.offset = 5.0;
    pf.size = PlaneSize::Extended;
    let id = w
        .active_tab_mut()
        .state
        .add_feature(None, FeatureKind::Plane(pf))
        .unwrap();
    w.observe_history(false);
    id
}

fn plane_of(w: &Workspace, id: FeatureId) -> PlaneFeature {
    match &w.active_tab().state.document.feature(id).unwrap().kind {
        FeatureKind::Plane(pf) => pf.clone(),
        k => panic!("keine Ebene: {k:?}"),
    }
}

#[test]
fn construct_dialog_opens_with_preselected_method() {
    let mut w = ws();
    let methods = PlaneCommand::ALL
        .into_iter()
        .map(|c| (c.action(), ConstructMethod::Plane(c)))
        .chain(
            AxisCommand::ALL
                .into_iter()
                .map(|c| (c.action(), ConstructMethod::Axis(c))),
        );
    for (action, method) in methods {
        commands::run_action(&mut w, action);
        let d = w
            .active_tab()
            .construct_dialog
            .as_ref()
            .unwrap_or_else(|| panic!("{method:?}: Fenster offen"));
        assert_eq!(d.method(), method);
        assert_eq!(d.kind(), method.kind());
        assert_eq!(d.title(), "Konstruktionsgeometrie");
        assert!(!d.type_locked(), "{method:?}: beim Anlegen frei");
        assert!(d.editing().is_none());
    }
    // Die Typ-Liste hat seit Etappe 2 Ebene, Achse und Punkt (wie Fusion); die Methoden in der
    // Menü-Reihenfolge.
    assert_eq!(
        ConstructType::ALL.map(ConstructType::label),
        [
            "Ebene".to_string(),
            "Achse".to_string(),
            "Punkt".to_string()
        ]
    );
    assert_eq!(
        ConstructType::Point.methods(),
        PointCommand::ALL.map(ConstructMethod::Point).to_vec()
    );
    assert_eq!(
        ConstructType::Plane.methods().len(),
        PlaneCommand::ALL.len()
    );
    assert_eq!(
        ConstructType::Axis.methods()[0],
        ConstructMethod::Axis(AxisCommand::ALL[0])
    );
}

#[test]
fn method_switch_keeps_matching_slots() {
    let s = planora_app::state::AppState::new();
    // Versatz → Tangential: Fläche statt Ebene am ersten Platz, Winkel statt Abstand: nichts bleibt.
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::Offset));
    let p = d.plane_mut().unwrap();
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XZ)));
    p.set_text("7");
    d.set_method(ConstructMethod::Plane(PlaneCommand::Tangent));
    let p = d.plane().unwrap();
    assert_eq!(p.command(), PlaneCommand::Tangent);
    assert_eq!(p.slot(0), None);
    assert_eq!(p.slot(1), None);
    assert!(!p.text().contains('7'), "{}", p.text());
    assert_eq!(p.active_slot(), 0);
    // Mittelfläche → Versatz: Das erste Feld (Ebene) bleibt.
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::Mid));
    let p = d.plane_mut().unwrap();
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XY)));
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XZ)));
    d.set_method(ConstructMethod::Plane(PlaneCommand::Offset));
    let p = d.plane().unwrap();
    assert_eq!(
        p.slot(0),
        Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)))
    );
    assert_eq!(p.slot_values().len(), 1);
    // Ebene an Winkel → Tangentialebene: Der Winkel bleibt (gleiche Einheit).
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::Angle));
    d.plane_mut().unwrap().set_text("30");
    d.set_method(ConstructMethod::Plane(PlaneCommand::Tangent));
    assert!(d.plane().unwrap().text().contains("30"));
    // Typwechsel beim Anlegen: Mittelfläche → Achse durch zwei Ebenen behält beide Ebenen.
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::Mid));
    let p = d.plane_mut().unwrap();
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XY)));
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XZ)));
    d.set_method(ConstructMethod::Axis(AxisCommand::TwoPlanes));
    let a = d.axis().expect("Achse");
    assert_eq!(a.command(), AxisCommand::TwoPlanes);
    assert!(a.slot(0).is_some() && a.slot(1).is_some());
    assert!(d.plane().is_none());
    // … und zurück zur Ebene versetzen: das erste Feld bleibt.
    d.set_method(ConstructMethod::Plane(PlaneCommand::Offset));
    assert!(d.plane().unwrap().slot(0).is_some());
}

#[test]
fn edit_type_locked() {
    let mut w = ws();
    let id = plane_with_offset_and_size(&mut w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let d = tab.construct_dialog.as_mut().expect("Fenster der Ebene");
    assert_eq!(d.editing(), Some(id));
    assert!(d.type_locked());
    assert_eq!(d.title(), "„Ebene 1“ bearbeiten");
    // Ein anderer Typ wird beim Bearbeiten nicht übernommen, eine andere Methode schon.
    d.set_method(ConstructMethod::Axis(AxisCommand::TwoPlanes));
    assert_eq!(d.kind(), ConstructType::Plane);
    assert_eq!(d.method(), ConstructMethod::Plane(PlaneCommand::Offset));
    d.set_method(ConstructMethod::Plane(PlaneCommand::Mid));
    assert_eq!(d.method(), ConstructMethod::Plane(PlaneCommand::Mid));
    assert_eq!(d.editing(), Some(id), "bleibt die bearbeitete Ebene");
    // Auch eine Achse bleibt eine Achse.
    let axis = tab
        .state
        .add_axis(AxisDef::TwoPlanes(
            PlaneBase::Standard(StandardPlane::XY),
            PlaneBase::Standard(StandardPlane::XZ),
        ))
        .unwrap();
    let mut e = ConstructDialog::edit(&tab.state, axis).expect("Fenster der Achse");
    assert!(e.type_locked());
    e.set_method(ConstructMethod::Plane(PlaneCommand::Mid));
    assert_eq!(e.kind(), ConstructType::Axis);
    // Die gesperrte Liste wird gedämpft gezeichnet; das Fenster zeigt Typ und Methode.
    let c = egui::Context::default();
    c.set_fonts(planora_app::fonts::definitions());
    let mut d = tab.construct_dialog.take().unwrap();
    assert!(frame(&c, &mut d, &mut w, vec![]));
}

#[test]
fn ok_without_change_adds_no_undo_step() {
    let mut w = ws();
    let id = plane_with_offset_and_size(&mut w);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    d.sync(&mut tab.state);
    d.ok(&mut tab.state).unwrap();
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before, "kein Schritt ohne Änderung");
    let pf = plane_of(&w, id);
    assert_eq!(pf.offset, 5.0);
    assert_eq!(pf.size, PlaneSize::Extended);
}

#[test]
fn edit_keeps_offset_and_size() {
    let mut w = ws();
    let id = plane_with_offset_and_size(&mut w);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    d.plane_mut().unwrap().set_text("20");
    d.ok(&mut tab.state).unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    let pf = plane_of(&w, id);
    assert!(matches!(pf.def, PlaneDef::Offset { distance, .. } if (distance - 20.0).abs() < 1e-9));
    assert_eq!(pf.offset, 5.0, "Versatz bleibt");
    assert_eq!(pf.size, PlaneSize::Extended, "Größe bleibt");
    // Lage: 20 mm Abstand + 5 mm Versatz.
    let frame = w.active_tab().state.document.plane_frame(id).unwrap();
    assert!((frame.origin.z - 25.0).abs() < 1e-9, "{frame:?}");
}

#[test]
fn edit_method_switch_is_one_undo_step() {
    let mut w = ws();
    let id = plane_with_offset_and_size(&mut w);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    // Ebene versetzen → Mittelfläche: XY bleibt im ersten Feld, XZ kommt dazu.
    d.set_method(ConstructMethod::Plane(PlaneCommand::Mid));
    let p = d.plane_mut().unwrap();
    assert_eq!(p.active_slot(), 1);
    assert!(p.take_click(&tab.state, PlaneClick::Standard(StandardPlane::XZ)));
    let edits = tab.state.document.edit_count();
    d.sync(&mut tab.state);
    assert_eq!(
        tab.state.document.edit_count(),
        edits,
        "Vorschau ändert nichts"
    );
    assert_eq!(d.ok(&mut tab.state).unwrap(), id);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1, "ein Schritt");
    let f = w.active_tab().state.document.feature(id).unwrap();
    assert_eq!(f.name, "Ebene 1", "Name bleibt");
    let pf = plane_of(&w, id);
    assert!(matches!(pf.def, PlaneDef::Mid { .. }), "{:?}", pf.def);
    assert_eq!(pf.size, PlaneSize::Extended);
    // Rückgängig stellt die Ebene versetzen wieder her.
    w.active_tab_mut().undo().unwrap();
    assert!(matches!(plane_of(&w, id).def, PlaneDef::Offset { .. }));
}

#[test]
fn cancel_leaves_nothing() {
    let mut w = ws();
    w.observe_history(false);
    let before = undo_len(&w);
    let c = egui::Context::default();
    c.set_fonts(planora_app::fonts::definitions());
    for method in ConstructType::ALL.iter().flat_map(|t| t.methods()) {
        app::open_construct(&mut w, method);
        let tab = w.active_tab_mut();
        let mut d = tab.construct_dialog.take().unwrap();
        let edits = tab.state.document.edit_count();
        // Ein Feld füllen (wo es geht), die Methode wechseln, dann Esc: nichts bleibt.
        if let Some(p) = d.plane_mut()
            && matches!(p.command(), PlaneCommand::Offset | PlaneCommand::Mid)
        {
            assert!(p.take_click(&tab.state, PlaneClick::Standard(StandardPlane::XZ)));
        }
        // Punkte: zwei Methoden mit gefülltem Feld (Ebene bzw. Ursprung).
        if let Some(p) = d.point_mut() {
            match p.command() {
                PointCommand::ThreePlanes => {
                    assert!(p.take_click(&tab.state, PlaneClick::Standard(StandardPlane::XZ)));
                }
                PointCommand::AtPoint => {
                    p.fill(SlotValue::Point(planora_feature::planes::PointRef::Origin));
                }
                _ => {}
            }
        }
        assert!(frame(&c, &mut d, &mut w, vec![]), "{method:?}: offen");
        assert!(
            w.active_tab().state.plane_pick.is_some(),
            "{method:?}: Auswahl aktiv"
        );
        let other = method.kind().methods()[1];
        d.set_method(other);
        assert!(frame(&c, &mut d, &mut w, vec![]));
        assert!(
            !frame(&c, &mut d, &mut w, vec![esc()]),
            "{method:?}: Esc schließt"
        );
        let s = &w.active_tab().state;
        assert!(s.plane_pick.is_none(), "{method:?}");
        assert_eq!(s.document.edit_count(), edits, "{method:?}");
        assert!(s.document.features().is_empty(), "{method:?}");
    }
    // Werkzeugwechsel: ein anderes Fenster schließt „Konstruktionsgeometrie“ ohne Rest.
    app::open_construct(&mut w, ConstructMethod::Plane(PlaneCommand::Angle));
    app::open_blend(&mut w, false);
    assert!(w.active_tab().construct_dialog.is_none());
    assert!(w.active_tab().state.plane_pick.is_none());
    // Schließen aller Fenster (Tab, Rückgängig).
    app::open_construct(&mut w, ConstructMethod::Axis(AxisCommand::Edge));
    w.active_tab_mut().close_dialogs();
    assert!(w.active_tab().construct_dialog.is_none());
    assert!(w.active_tab().state.plane_pick.is_none());
    w.observe_history(false);
    assert_eq!(undo_len(&w), before);
}

/// Handtest-Befund: Beim Bearbeiten zeigt die Ansicht wie Fusion nur die Vorschau; die alte
/// Ebene bzw. Achse kommt erst nach dem Schließen zurück.
#[test]
fn edit_hides_old_plane_and_axis_until_closed() {
    let mut w = ws();
    let id = plane_with_offset_and_size(&mut w);
    let tab = w.active_tab_mut();
    let has_plane =
        |t: &planora_app::state::AppState| t.plane_rects().iter().any(|(f, _)| *f == id);
    assert!(has_plane(&tab.state));
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    d.sync(&mut tab.state);
    assert!(
        !has_plane(&tab.state),
        "alte Ebene während des Bearbeitens weg"
    );
    assert!(
        tab.state.plane_pick.and_then(|p| p.preview).is_some(),
        "Vorschau steht"
    );
    ConstructDialog::finish(&mut tab.state);
    assert!(has_plane(&tab.state), "nach dem Schließen wieder da");

    let axis = tab
        .state
        .add_axis(AxisDef::TwoPlanes(
            PlaneBase::Standard(StandardPlane::XY),
            PlaneBase::Standard(StandardPlane::XZ),
        ))
        .unwrap();
    let has_axis = |t: &planora_app::state::AppState| t.axis_segments().iter().any(|s| s.0 == axis);
    assert!(has_axis(&tab.state));
    let mut e = ConstructDialog::edit(&tab.state, axis).expect("Fenster der Achse");
    e.sync(&mut tab.state);
    assert!(
        !has_axis(&tab.state),
        "alte Achse während des Bearbeitens weg"
    );
    assert!(has_plane(&tab.state), "andere Features bleiben");
    ConstructDialog::finish(&mut tab.state);
    assert!(has_axis(&tab.state));
}
