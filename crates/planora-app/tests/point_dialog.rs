//! TP 7 E2, Task 6: Typ „Punkt“ im Fenster „Konstruktionsgeometrie“. Je Methode anlegen (ein
//! Schritt), Bearbeiten mit allen Feldern, OK ohne Änderung ohne Schritt, Methodenwechsel beim
//! Bearbeiten als ein Schritt, Abbrechen ohne Spur, Typwechsel mit passenden Feldern,
//! Konstruktionspunkte als Wahl in Punktfeldern von Ebene und Achse, spätere Punkte beim
//! Bearbeiten nicht wählbar, Doppelklick im Baum. 1920×1080, ohne Fenster.

mod common;

use egui::{Event, Key, Modifiers, Rect, pos2};
use planora_app::app;
use planora_app::axis_dialog::AxisDialog;
use planora_app::axis_info::AxisCommand;
use planora_app::browser;
use planora_app::construct_dialog::{ConstructDialog, ConstructMethod, ConstructType};
use planora_app::plane_dialog::{
    ExtentChoice, PlaneClick, PlaneCommand, PlaneDialog, SlotKind, SlotValue,
};
use planora_app::point_dialog::PointDialog;
use planora_app::point_info::{PointCommand, property_rows};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_feature::planes::{AxisRef, PathExtent, PathRef, PlaneBase, PointRef};
use planora_feature::points::PointDef;
use planora_feature::{FeatureId, FeatureKind, FeatureStatus, FieldKey, StandardPlane};
use planora_kernel::Curve;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn ws() -> Workspace {
    let root = common::temp_root("planora-point-dialog");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn ctx() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(planora_app::fonts::definitions());
    c
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(SCREEN),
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
fn frame(c: &egui::Context, d: &mut ConstructDialog, s: &mut AppState, ev: Vec<Event>) -> bool {
    let mut open = true;
    let out = c.run_ui(raw(ev), |ui| open = d.show(ui.ctx(), s));
    out.drop_without_applying_deltas();
    open
}

/// Ein Tab mit einem Quader 20 mm (Körper 0) und einem Zylinder r = 5, h = 20 (Körper 1).
fn scene() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_cylinder(5.0, 20.0).unwrap();
    w.observe_history(false);
    w
}

/// Der Eckpunkt bei `p`, als Klick auf die Ecke (in irgendeinem Körper).
fn vertex_at(s: &AppState, p: DVec3) -> Pick {
    for (body, b) in s.bodies.iter().enumerate() {
        let solid = &b.solid;
        for (id, e) in solid.edges.iter() {
            for (end, v) in [(false, e.start), (true, e.end)] {
                if solid.vertices[v].point.distance(p) < 1e-9 {
                    return Pick::Vertex {
                        body,
                        edge: id,
                        end,
                    };
                }
            }
        }
    }
    panic!("Ecke fehlt");
}

/// Die gerade Kante des Quaders von `a` nach `b` (oder umgekehrt).
fn line_edge(s: &AppState, a: DVec3, b: DVec3) -> Pick {
    let solid = &s.bodies[0].solid;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let (p, q) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            (p.distance(a) < 1e-9 && q.distance(b) < 1e-9)
                || (p.distance(b) < 1e-9 && q.distance(a) < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Kante");
    Pick::Edge(planora_render::EdgeRef { body: 0, edge })
}

/// Eine Kreiskante (irgendeines Körpers).
fn circle_edge(s: &AppState) -> Pick {
    for (body, b) in s.bodies.iter().enumerate() {
        if let Some((edge, _)) = b
            .solid
            .edges
            .iter()
            .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        {
            return Pick::Edge(planora_render::EdgeRef { body, edge });
        }
    }
    panic!("Kreiskante fehlt");
}

/// Füllt alle Felder der Methode; liefert die erwartete Lage, wo sie eindeutig ist.
fn fill_all(cmd: PointCommand, d: &mut PointDialog, s: &mut AppState) -> Option<DVec3> {
    let v = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    match cmd {
        PointCommand::AtPoint => {
            let p = vertex_at(s, v(20.0, 20.0, 20.0));
            assert!(d.take_click(s, PlaneClick::View(p)));
            Some(v(20.0, 20.0, 20.0))
        }
        PointCommand::TwoEdges => {
            let a = line_edge(s, v(0.0, 0.0, 20.0), v(20.0, 0.0, 20.0));
            let b = line_edge(s, v(20.0, 0.0, 20.0), v(20.0, 20.0, 20.0));
            assert!(d.take_click(s, PlaneClick::View(a)));
            assert!(d.take_click(s, PlaneClick::View(b)));
            Some(v(20.0, 0.0, 20.0))
        }
        PointCommand::ThreePlanes => {
            for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
                assert!(d.take_click(s, PlaneClick::Standard(p)));
            }
            Some(DVec3::ZERO)
        }
        PointCommand::Center => {
            let e = circle_edge(s);
            assert!(d.take_click(s, PlaneClick::View(e)), "{:?}", d.error());
            None
        }
        PointCommand::EdgePlane => {
            let e = line_edge(s, v(0.0, 20.0, 0.0), v(20.0, 20.0, 0.0));
            assert!(d.take_click(s, PlaneClick::View(e)));
            assert!(d.take_click(s, PlaneClick::Standard(StandardPlane::YZ)));
            Some(v(0.0, 20.0, 0.0))
        }
        PointCommand::AlongPath => {
            let e = line_edge(s, v(0.0, 0.0, 0.0), v(20.0, 0.0, 0.0));
            assert!(d.take_click(s, PlaneClick::View(e)));
            d.set_extent(ExtentChoice::Absolute);
            d.set_text("5");
            None
        }
    }
}

/// Ein Punkt über das Fenster angelegt (Methode `cmd`), mit Abschluss wie beim Schließen.
fn create(w: &mut Workspace, cmd: PointCommand) -> FeatureId {
    app::open_construct(w, ConstructMethod::Point(cmd));
    let tab = w.active_tab_mut();
    let mut d = tab
        .construct_dialog
        .take()
        .and_then(ConstructDialog::into_point)
        .expect("Fenster des Punkts");
    fill_all(cmd, &mut d, &mut tab.state);
    let id = d.ok(&mut tab.state).unwrap();
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    id
}

#[test]
fn every_point_command_creates_one_step() {
    for cmd in PointCommand::ALL {
        let mut w = scene();
        let before = undo_len(&w);
        let features = w.active_tab().state.document.features().len();
        app::open_construct(&mut w, ConstructMethod::Point(cmd));
        let tab = w.active_tab_mut();
        let c = tab.construct_dialog.as_ref().expect("Fenster offen");
        assert_eq!(c.kind(), ConstructType::Point);
        assert_eq!(c.method(), ConstructMethod::Point(cmd));
        assert_eq!(c.title(), "Konstruktionsgeometrie");
        let mut d = tab
            .construct_dialog
            .take()
            .and_then(ConstructDialog::into_point)
            .expect("Fenster des Punkts");
        assert_eq!(d.command(), cmd);
        let s = &mut tab.state;
        // Leer: keine Vorschau, OK sagt, was fehlt, und ändert nichts.
        assert!(d.preview(s).is_err(), "{cmd:?}");
        assert!(d.ok(s).is_err(), "{cmd:?}");
        assert_eq!(s.document.features().len(), features, "{cmd:?}");
        let want = fill_all(cmd, &mut d, s);
        let edits = s.document.edit_count();
        let p = d
            .preview(s)
            .unwrap_or_else(|e| panic!("{cmd:?}: {}", e.text()));
        if let Some(want) = want {
            assert!(p.distance(want) < 1e-6, "{cmd:?}: {p:?}");
        }
        let _ = d.sync(s);
        assert_eq!(
            s.plane_pick.and_then(|p| p.point_preview),
            Some(p),
            "{cmd:?}: Vorschau gezeichnet"
        );
        assert_eq!(
            s.document.edit_count(),
            edits,
            "{cmd:?}: Vorschau ändert nichts"
        );
        let id = d.ok(s).unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
        let f = s.document.feature(id).unwrap();
        assert_eq!(f.name, "Punkt 1", "{cmd:?}");
        assert_eq!(f.status, FeatureStatus::Ok, "{cmd:?}");
        assert!(matches!(f.kind, FeatureKind::Point(_)), "{cmd:?}");
        assert_eq!(s.document.point_pos(id), Some(p), "{cmd:?}");
        ConstructDialog::finish(s);
        assert!(s.plane_pick.is_none());
        w.observe_history(false);
        assert_eq!(undo_len(&w), before + 1, "{cmd:?}");
        assert_eq!(
            w.active_tab().undo_label(),
            Some(cmd.undo_label()),
            "{cmd:?}"
        );
        w.active_tab_mut().undo().unwrap();
        assert_eq!(
            w.active_tab().state.document.features().len(),
            features,
            "{cmd:?}"
        );
    }
}

#[test]
fn edit_restores_all_fields() {
    for cmd in PointCommand::ALL {
        let mut w = scene();
        app::open_construct(&mut w, ConstructMethod::Point(cmd));
        let tab = w.active_tab_mut();
        let mut d = tab
            .construct_dialog
            .take()
            .and_then(ConstructDialog::into_point)
            .unwrap();
        fill_all(cmd, &mut d, &mut tab.state);
        let id = d.ok(&mut tab.state).unwrap();
        ConstructDialog::finish(&mut tab.state);
        let e = ConstructDialog::edit(&tab.state, id).expect("Fenster „Bearbeiten“");
        assert!(e.type_locked());
        assert_eq!(e.kind(), ConstructType::Point);
        assert_eq!(e.title(), "„Punkt 1“ bearbeiten");
        let e = e.into_point().unwrap();
        assert_eq!(e.editing(), Some(id));
        assert_eq!(e.command(), cmd);
        assert_eq!(e.slot_values(), d.slot_values(), "{cmd:?}");
        assert_eq!(e.extent(), d.extent(), "{cmd:?}");
        if cmd == PointCommand::AlongPath {
            assert!(e.text().starts_with('5'), "{}", e.text());
        } else {
            assert_eq!(e.text(), d.text(), "{cmd:?}");
        }
    }
}

#[test]
fn along_path_keeps_extent_object_and_formula() {
    let mut w = scene();
    // Absolut mit Formel: Die Formel steht am Feature und kommt beim Bearbeiten zurück.
    app::open_construct(&mut w, ConstructMethod::Point(PointCommand::AlongPath));
    let tab = w.active_tab_mut();
    let mut d = tab
        .construct_dialog
        .take()
        .and_then(ConstructDialog::into_point)
        .unwrap();
    fill_all(PointCommand::AlongPath, &mut d, &mut tab.state);
    d.set_text("2*3");
    let id = d.ok(&mut tab.state).unwrap();
    let f = tab.state.document.feature(id).unwrap();
    assert!(
        f.formulas().contains_key(&FieldKey::Abstand),
        "{:?}",
        f.formulas()
    );
    match &f.kind {
        FeatureKind::Point(pf) => match &pf.def {
            PointDef::AlongPath { mode, value, .. } => {
                assert_eq!(*mode, PathExtent::Absolute);
                assert!((value - 6.0).abs() < 1e-9);
            }
            def => panic!("{def:?}"),
        },
        k => panic!("{k:?}"),
    }
    let e = PointDialog::edit(&tab.state, id).unwrap();
    assert_eq!(e.text(), "2*3");
    // „Auf Objekt“: ein Feld für das Objekt, kein Zahlenfeld; der Punkt liegt dem Objekt am
    // nächsten auf dem Pfad.
    let mut d = PointDialog::new(PointCommand::AlongPath);
    let s = &tab.state;
    let e = line_edge(s, DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0));
    assert!(d.take_click(s, PlaneClick::View(e)));
    d.set_extent(ExtentChoice::ToObject);
    assert_eq!(d.active_slot(), 1);
    let v = vertex_at(s, DVec3::new(20.0, 20.0, 20.0));
    assert!(d.take_click(s, PlaneClick::View(v)));
    let p = d.preview(s).unwrap();
    assert!(p.distance(DVec3::new(20.0, 0.0, 0.0)) < 1e-6, "{p:?}");
    let def = d.definition(s).unwrap().0;
    assert!(
        matches!(def, PointDef::AlongPath { mode: PathExtent::ToObject(_), value, .. } if value == 0.0),
        "{def:?}"
    );
    // Eigenschaften: bei „Auf Objekt“ keine Zeile „Abstand“; sonst wie bei der Ebene.
    let rows = property_rows(s, &def);
    assert!(rows.iter().all(|(l, _)| l != "Abstand"), "{rows:?}");
    assert!(rows.iter().any(|(l, _)| l == "Objekt"), "{rows:?}");
    let prop = PointDef::AlongPath {
        path: PathRef::Axis(AxisRef::Standard(planora_feature::planes::StdAxis::X)),
        mode: PathExtent::Proportional,
        value: 0.5,
    };
    let rows = property_rows(s, &prop);
    let plane_rows = planora_app::plane_dialog::property_rows(
        s,
        &planora_feature::planes::PlaneDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(planora_feature::planes::StdAxis::X)),
            extent: PathExtent::Proportional,
            value: 0.5,
            tangent_chain: true,
        },
    );
    let last = |r: &Vec<(String, String)>| r.last().cloned().unwrap();
    assert_eq!(
        last(&rows),
        last(&plane_rows),
        "gleich benannt wie die Ebene"
    );
}

#[test]
fn ok_without_change_adds_no_step_and_shows_the_point_again() {
    let mut w = scene();
    let id = create(&mut w, PointCommand::ThreePlanes);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    let shown = |s: &AppState| s.point_markers().iter().any(|m| m.0 == id);
    assert!(shown(&tab.state));
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster des Punkts");
    d.sync(&mut tab.state);
    assert_eq!(tab.state.construct_editing, Some(id));
    assert!(!shown(&tab.state), "alter Punkt beim Bearbeiten weg");
    // OK über das Fenster (Enter): Es schließt, der Punkt ist wieder da.
    let c = ctx();
    assert!(frame(&c, &mut d, &mut tab.state, vec![]));
    assert_eq!(d.ok(&mut tab.state).unwrap(), id);
    ConstructDialog::finish(&mut tab.state);
    assert_eq!(tab.state.construct_editing, None);
    assert!(shown(&tab.state), "Punkt nach OK wieder sichtbar");
    w.observe_history(false);
    assert_eq!(undo_len(&w), before, "kein Schritt ohne Änderung");
}

#[test]
fn edit_method_switch_is_one_step() {
    let mut w = scene();
    let id = create(&mut w, PointCommand::ThreePlanes);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().unwrap();
    // Anderer Typ wird beim Bearbeiten nicht übernommen.
    d.set_method(ConstructMethod::Axis(AxisCommand::TwoPlanes));
    assert_eq!(d.kind(), ConstructType::Point);
    d.set_method(ConstructMethod::Point(PointCommand::AtPoint));
    let p = d.point_mut().unwrap();
    assert_eq!(p.command(), PointCommand::AtPoint);
    assert_eq!(p.slot(0), None, "Ebene passt nicht ins Punktfeld");
    let v = vertex_at(&tab.state, DVec3::new(20.0, 0.0, 0.0));
    assert!(p.take_click(&tab.state, PlaneClick::View(v)));
    let edits = tab.state.document.edit_count();
    d.sync(&mut tab.state);
    assert_eq!(
        tab.state.document.edit_count(),
        edits,
        "Vorschau ändert nichts"
    );
    assert_eq!(d.ok(&mut tab.state).unwrap(), id);
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1, "ein Schritt");
    assert_eq!(w.active_tab().undo_label().as_deref(), Some("Punkt ändern"));
    let s = &w.active_tab().state;
    assert_eq!(s.document.feature(id).unwrap().name, "Punkt 1");
    assert_eq!(s.document.point_pos(id), Some(DVec3::new(20.0, 0.0, 0.0)));
    w.active_tab_mut().undo().unwrap();
    assert_eq!(
        w.active_tab().state.document.point_pos(id),
        Some(DVec3::ZERO)
    );
}

#[test]
fn cancel_and_double_click_leave_nothing() {
    let mut w = scene();
    let id = create(&mut w, PointCommand::AtPoint);
    let before = undo_len(&w);
    let c = ctx();
    // Anlegen, Feld füllen, Esc: nichts bleibt.
    app::open_construct(&mut w, ConstructMethod::Point(PointCommand::EdgePlane));
    let tab = w.active_tab_mut();
    let mut d = tab.construct_dialog.take().unwrap();
    let features = tab.state.document.features().len();
    assert!(frame(&c, &mut d, &mut tab.state, vec![]));
    assert!(tab.state.plane_pick.is_some());
    assert!(!frame(&c, &mut d, &mut tab.state, vec![esc()]));
    assert!(tab.state.plane_pick.is_none());
    assert_eq!(tab.state.document.features().len(), features);
    // Doppelklick im Baum öffnet den Punkt im Fenster; Esc lässt Marker und Ansicht wie vorher.
    browser::edit(&mut tab.state, id);
    let wanted = tab.state.edit_request.take().expect("Anforderung");
    tab.open_edit_in(wanted, None);
    assert!(tab.feature_dialog.is_none());
    let mut d = tab.construct_dialog.take().expect("Fenster des Punkts");
    assert_eq!(d.editing(), Some(id));
    assert!(d.point().is_some());
    assert!(tab.state.edit_marker.is_some());
    assert!(frame(&c, &mut d, &mut tab.state, vec![]));
    assert_eq!(tab.state.construct_editing, Some(id));
    assert!(!frame(&c, &mut d, &mut tab.state, vec![esc()]));
    tab.settle_edit_marker();
    assert!(tab.state.edit_marker.is_none());
    assert_eq!(tab.state.construct_editing, None);
    assert!(tab.state.point_markers().iter().any(|m| m.0 == id));
    w.observe_history(false);
    assert_eq!(undo_len(&w), before, "Abbrechen hinterlässt nichts");
}

#[test]
fn type_switch_keeps_matching_slots() {
    let s = AppState::new();
    // Mittelfläche → Punkt durch drei Ebenen: beide Ebenen bleiben, das dritte Feld ist aktiv.
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::Mid));
    let p = d.plane_mut().unwrap();
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XY)));
    assert!(p.take_click(&s, PlaneClick::Standard(StandardPlane::XZ)));
    d.set_method(ConstructMethod::Point(PointCommand::ThreePlanes));
    let q = d.point().expect("Punkt");
    assert_eq!(
        q.slot(0),
        Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)))
    );
    assert_eq!(
        q.slot(1),
        Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XZ)))
    );
    assert_eq!(q.slot(2), None);
    assert_eq!(q.active_slot(), 2);
    // … und zur Achse durch zwei Ebenen: beide bleiben.
    d.set_method(ConstructMethod::Axis(AxisCommand::TwoPlanes));
    let a = d.axis().unwrap();
    assert!(a.slot(0).is_some() && a.slot(1).is_some());
    // Punkt an Scheitelpunkt (Ursprung) → Ebene durch drei Punkte: der erste Punkt bleibt.
    let mut d = ConstructDialog::new(ConstructMethod::Point(PointCommand::AtPoint));
    d.point_mut()
        .unwrap()
        .fill(SlotValue::Point(PointRef::Origin));
    d.set_method(ConstructMethod::Plane(PlaneCommand::ThreePoints));
    let p = d.plane().unwrap();
    assert_eq!(p.slot(0), Some(&SlotValue::Point(PointRef::Origin)));
    assert_eq!(p.active_slot(), 1);
    // Ebene entlang Pfad (Absolut, 7) → Punkt entlang Pfad: Pfad, Größe und Zahl bleiben.
    let mut d = ConstructDialog::new(ConstructMethod::Plane(PlaneCommand::AlongPath));
    let p = d.plane_mut().unwrap();
    p.fill(SlotValue::Path(PathRef::Axis(AxisRef::Standard(
        planora_feature::planes::StdAxis::X,
    ))));
    p.set_extent(ExtentChoice::Absolute);
    p.set_text("7");
    d.set_method(ConstructMethod::Point(PointCommand::AlongPath));
    let q = d.point().unwrap();
    assert!(matches!(q.slot(0), Some(SlotValue::Path(_))));
    assert_eq!(q.extent(), Some(ExtentChoice::Absolute));
    assert!(q.text().contains('7'), "{}", q.text());
    // Das Mittelpunkt-Feld nimmt Kreise, Kugeln und Tori: eine eigene Art.
    assert_eq!(PointCommand::Center.slots(), &[SlotKind::CenterObject]);
    assert!(SlotKind::CenterObject.filter().edges);
    assert!(SlotKind::CenterObject.filter().faces);
    assert!(SlotKind::CenterObject.filter().sketch_curves);
}

#[test]
fn construction_point_fills_point_slots_of_plane_and_axis() {
    let mut w = scene();
    let id = create(&mut w, PointCommand::ThreePlanes);
    let s = &w.active_tab().state;
    assert!(
        SlotKind::Point.filter().points,
        "Punktfelder treffen Punkte"
    );
    assert!(SlotKind::ReferencePoint.filter().points);
    let want = SlotValue::Point(PointRef::Construction(id));
    // Ebene durch drei Punkte: Konstruktionspunkt und zwei Ecken.
    let mut p = PlaneDialog::new(PlaneCommand::ThreePoints);
    assert!(
        p.take_click(s, PlaneClick::View(Pick::Point(id))),
        "{:?}",
        p.error()
    );
    assert_eq!(p.slot(0), Some(&want));
    for at in [DVec3::new(20.0, 0.0, 0.0), DVec3::new(0.0, 20.0, 0.0)] {
        assert!(p.take_click(s, PlaneClick::View(vertex_at(s, at))));
    }
    let (_, frame) = p.preview(s).unwrap();
    assert!(frame.z.z.abs() > 0.99, "{frame:?}");
    // Achse durch zwei Punkte.
    let mut a = AxisDialog::new(AxisCommand::TwoPoints);
    assert!(a.take_click(s, PlaneClick::View(Pick::Point(id))));
    assert_eq!(a.slot(0), Some(&want));
    assert!(a.take_click(
        s,
        PlaneClick::View(vertex_at(s, DVec3::new(0.0, 0.0, 20.0)))
    ));
    let line = a.preview(s).unwrap();
    assert!(line.dir.z.abs() > 0.99, "{line:?}");
    // Punkt an Scheitelpunkt nimmt ihn auch.
    let mut q = PointDialog::new(PointCommand::AtPoint);
    assert!(q.take_click(s, PlaneClick::View(Pick::Point(id))));
    assert_eq!(q.slot(0), Some(&want));
    // Andere Felder nehmen keinen Punkt.
    let mut e = PointDialog::new(PointCommand::EdgePlane);
    assert!(!e.take_click(s, PlaneClick::View(Pick::Point(id))));
    assert!(e.error().is_some());
}

#[test]
fn later_point_is_not_pickable_when_editing() {
    let mut w = scene();
    // Ebene 1 (drei Ecken) vor Punkt 1 und Punkt 2.
    let plane = {
        let s = &mut w.active_tab_mut().state;
        let mut p = PlaneDialog::new(PlaneCommand::ThreePoints);
        for at in [
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(0.0, 20.0, 0.0),
        ] {
            assert!(p.take_click(s, PlaneClick::View(vertex_at(s, at))));
        }
        p.ok(s).unwrap()
    };
    let first = create(&mut w, PointCommand::ThreePlanes);
    let second = create(&mut w, PointCommand::AtPoint);
    let s = &w.active_tab().state;
    // Ebene bearbeiten: Der spätere Punkt lässt sich nicht wählen.
    let mut p = PlaneDialog::edit(s, plane).unwrap();
    p.set_active(0);
    assert!(!p.take_click(s, PlaneClick::View(Pick::Point(first))));
    assert_eq!(
        p.error().as_deref(),
        Some("Diese Geometrie entsteht erst nach der Ebene im Verlauf.")
    );
    // Punkt 1 bearbeiten: weder er selbst noch Punkt 2.
    let mut q = PointDialog::edit(s, first).unwrap();
    q.set_command(PointCommand::AtPoint);
    for id in [first, second] {
        assert!(!q.take_click(s, PlaneClick::View(Pick::Point(id))));
        assert_eq!(
            q.error().as_deref(),
            Some("Diese Geometrie entsteht erst nach dem Punkt im Verlauf.")
        );
    }
    // Punkt 2 bearbeiten: Punkt 1 davor geht.
    let mut q = PointDialog::edit(s, second).unwrap();
    q.set_active(0);
    assert!(q.take_click(s, PlaneClick::View(Pick::Point(first))));
}

/// „Letzten Befehl wiederholen“ merkt sich die benutzte Punktmethode (wie bei Ebene und Achse).
#[test]
fn created_point_is_remembered_for_repeat_last() {
    use planora_app::commands;
    for cmd in PointCommand::ALL {
        let mut w = scene();
        commands::run_action(&mut w, cmd.action());
        {
            let tab = w.active_tab_mut();
            let mut d = tab
                .construct_dialog
                .take()
                .and_then(ConstructDialog::into_point)
                .expect("Fenster des Punkts");
            fill_all(cmd, &mut d, &mut tab.state);
            d.ok(&mut tab.state).unwrap();
            ConstructDialog::finish(&mut tab.state);
        }
        commands::observe(&mut w);
        assert_eq!(w.last_command.last(), Some(cmd.action()), "{cmd:?}");
    }
}

/// Die Einheit wechselt bei offenem Fenster: Der Abstand entlang des Pfads bleibt.
#[test]
fn changing_the_unit_keeps_the_distance_along_the_path() {
    let mut w = scene();
    let s = &mut w.active_tab_mut().state;
    let mut d = PointDialog::new(PointCommand::AlongPath);
    fill_all(PointCommand::AlongPath, &mut d, s);
    d.set_text("6");
    let _ = d.sync(s);
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let _ = d.sync(s);
        let id = d.ok(s).unwrap();
        match &s.document.feature(id).unwrap().kind {
            FeatureKind::Point(pf) => match &pf.def {
                PointDef::AlongPath { mode, value, .. } => {
                    assert_eq!(*mode, PathExtent::Absolute);
                    assert!((value - 6.0).abs() < 1e-6, "{value}");
                }
                def => panic!("{def:?}"),
            },
            k => panic!("{k:?}"),
        }
    });
}
