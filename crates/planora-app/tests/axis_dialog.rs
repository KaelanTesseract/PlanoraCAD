//! TP 5c, Task 9: Fenster und Befehle der Konstruktionsachsen (Menü „Konstruieren“, sechs
//! Befehle): Felder füllen, Vorschau, OK als ein Schritt, Abbrechen ohne Spur, Treffpunkt beim
//! Flächenklick, Bearbeiten, belegbare Tasten und Abdock-Plätze (1920×1080, ohne Fenster).

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::axis_dialog::AxisDialog;
use planora_app::axis_info::AxisCommand;
use planora_app::commands;
use planora_app::detach::DIALOG_KEYS;
use planora_app::keymap::{Action, Area, Keymap, shortcut_hint};
use planora_app::plane_dialog::{PlaneClick, PlaneCommand, PlanePick, SlotValue};
use planora_app::state::{AppState, PickFilter};
use planora_app::workspace::Workspace;
use planora_app::{app, browser, fonts, viewport};
use planora_feature::planes::PlaneBase;
use planora_feature::{
    AxisDef, AxisEdgeRef, FeatureKind, FeatureStatus, ProfileSel, SketchFeature, SketchPlane,
    StandardPlane,
};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;
use planora_sketch::model::Sketch;
use std::collections::BTreeMap;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEWPORT: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-axis-dialog");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

fn ctx() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    c
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(SCREEN),
        events,
        ..Default::default()
    }
}

fn escape() -> Vec<Event> {
    vec![Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }]
}

fn button(pos: Pos2, b: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: b,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// Ein Quader 20 mm im Dokument des Tabs.
fn with_box(w: &mut Workspace) {
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(20.0))
        .unwrap();
    w.observe_history(false);
}

/// Die Deckfläche (z = 20) des Körpers 0.
fn top_face(s: &AppState) -> Pick {
    let solid = &s.bodies[0].solid;
    let face = solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id)
                .is_some_and(|f| f.z.z > 0.5 && f.origin.z > 19.0)
        })
        .map(|(id, _)| id)
        .unwrap();
    Pick::Face(planora_render::FaceRef { body: 0, face })
}

/// Die erste Fläche des Körpers 0, deren Fläche `want` erfüllt.
fn face_where(s: &AppState, want: impl Fn(&Surface) -> bool) -> Pick {
    let face = s.bodies[0]
        .solid
        .faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .map(|(id, _)| id)
        .expect("Fläche der gesuchten Art");
    Pick::Face(planora_render::FaceRef { body: 0, face })
}

/// Ein Eckpunkt des Körpers 0 bei `p`, als Klick auf die Ecke.
fn vertex_at(s: &AppState, p: DVec3) -> Pick {
    let solid = &s.bodies[0].solid;
    for (id, e) in solid.edges.iter() {
        for (end, v) in [(false, e.start), (true, e.end)] {
            if solid.vertices[v].point.distance(p) < 1e-9 {
                return Pick::Vertex {
                    body: 0,
                    edge: id,
                    end,
                };
            }
        }
    }
    panic!("Ecke fehlt");
}

/// Die gerade Kante des Körpers 0 von `a` nach `b` (oder umgekehrt).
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

/// Ein Klick, der den Weltpunkt `at` mitbringt, wie ihn die Ansicht bei einer Fläche liefert.
fn face_click_at(s: &mut AppState, face: Pick, at: DVec3) -> PlaneClick {
    s.plane_pick = Some(PlanePick {
        filter: PickFilter::FACES,
        clicked: None,
        hit: Some(at),
        missed: false,
        preview: None,
        axis_preview: None,
        point_preview: None,
        grip: None,
        second: None,
    });
    PlaneClick::View(face)
}

/// Füllt alle Felder des Befehls im Körper des Tabs (Quader 20 mm; Zylinder bei `Revolved`).
fn fill_all(cmd: AxisCommand, d: &mut AxisDialog, s: &mut AppState) {
    match cmd {
        AxisCommand::Revolved => {
            let face = face_where(s, |f| matches!(f, Surface::Cylinder { .. }));
            assert!(d.take_click(s, PlaneClick::View(face)));
        }
        AxisCommand::PerpAtPoint => {
            let click = face_click_at(s, top_face(s), DVec3::new(5.0, 5.0, 20.0));
            assert!(d.take_click(s, click));
        }
        AxisCommand::TwoPlanes => {
            assert!(d.take_click(s, PlaneClick::Standard(StandardPlane::XY)));
            assert!(d.take_click(s, PlaneClick::Standard(StandardPlane::XZ)));
        }
        AxisCommand::TwoPoints => {
            let (a, b) = (
                vertex_at(s, DVec3::ZERO),
                vertex_at(s, DVec3::new(20.0, 0.0, 0.0)),
            );
            assert!(d.take_click(s, PlaneClick::View(a)));
            assert!(d.take_click(s, PlaneClick::View(b)));
        }
        AxisCommand::Edge => {
            let e = line_edge(s, DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0));
            assert!(d.take_click(s, PlaneClick::View(e)));
        }
        AxisCommand::PerpToFace => {
            let top = top_face(s);
            assert!(d.take_click(s, PlaneClick::View(top)));
            let v = vertex_at(s, DVec3::new(20.0, 20.0, 20.0));
            assert!(d.take_click(s, PlaneClick::View(v)));
        }
    }
}

/// Ein Tab mit dem passenden Körper für `cmd`: Zylinder für `Revolved`, sonst ein Quader.
fn scene(cmd: AxisCommand) -> Workspace {
    let mut w = ws();
    if cmd == AxisCommand::Revolved {
        w.active_tab_mut().state.create_cylinder(5.0, 20.0).unwrap();
        w.observe_history(false);
    } else {
        with_box(&mut w);
    }
    w
}

#[test]
fn every_axis_command_creates_one_step() {
    for cmd in AxisCommand::ALL {
        let mut w = scene(cmd);
        let before = undo_len(&w);
        let features = w.active_tab().state.document.features().len();
        app::open_construct(
            &mut w,
            planora_app::construct_dialog::ConstructMethod::Axis(cmd),
        );
        let tab = w.active_tab_mut();
        let mut d = tab
            .construct_dialog
            .take()
            .and_then(planora_app::construct_dialog::ConstructDialog::into_axis)
            .expect("Fenster offen");
        assert_eq!(d.command(), cmd);
        assert_eq!(d.title(), cmd.label());
        let s = &mut tab.state;
        // Leer: keine Vorschau, OK sagt, was fehlt, und ändert nichts.
        assert!(d.preview(s).is_err(), "{cmd:?}");
        assert!(d.ok(s).is_err(), "{cmd:?}");
        assert_eq!(s.document.features().len(), features, "{cmd:?}");
        fill_all(cmd, &mut d, s);
        // Vorschau ohne Änderung des Dokuments.
        let edits = s.document.edit_count();
        let line = d
            .preview(s)
            .unwrap_or_else(|e| panic!("{cmd:?}: {}", e.text()));
        assert!(line.dir.is_finite(), "{cmd:?}");
        let _ = d.sync(s);
        assert!(
            s.plane_pick.is_some_and(|p| p.axis_preview.is_some()),
            "{cmd:?}: Vorschau gezeichnet"
        );
        assert_eq!(s.document.edit_count(), edits, "{cmd:?}");
        // „OK“: genau ein neues Feature, die Achse „Achse 1“, ein Rückgängig-Schritt.
        let id = d.ok(s).unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
        let f = s.document.feature(id).unwrap();
        assert_eq!(f.name, "Achse 1", "{cmd:?}");
        assert_eq!(f.status, FeatureStatus::Ok, "{cmd:?}");
        assert!(matches!(f.kind, FeatureKind::Axis(_)), "{cmd:?}");
        assert_eq!(s.document.features().len(), features + 1, "{cmd:?}");
        AxisDialog::finish(s);
        w.observe_history(false);
        assert_eq!(undo_len(&w), before + 1, "{cmd:?}");
        assert_eq!(
            w.active_tab().undo_label(),
            Some(cmd.undo_label()),
            "{cmd:?}"
        );
        // Ein Rückgängig entfernt sie wieder.
        w.active_tab_mut().undo().unwrap();
        assert_eq!(
            w.active_tab().state.document.features().len(),
            features,
            "{cmd:?}"
        );
    }
}

#[test]
fn escape_leaves_nothing() {
    let mut w = scene(AxisCommand::TwoPlanes);
    let before = undo_len(&w);
    let features = w.active_tab().state.document.features().len();
    for cmd in AxisCommand::ALL {
        app::open_construct(
            &mut w,
            planora_app::construct_dialog::ConstructMethod::Axis(cmd),
        );
        let tab = w.active_tab_mut();
        let mut d = tab
            .construct_dialog
            .take()
            .and_then(planora_app::construct_dialog::ConstructDialog::into_axis)
            .unwrap();
        let s = &mut tab.state;
        let edits = s.document.edit_count();
        // Ein Feld füllen (wo es ohne Körper geht), dann Esc: Das Fenster schließt.
        if cmd == AxisCommand::TwoPlanes {
            fill_all(cmd, &mut d, s);
        }
        let mut d = planora_app::construct_dialog::ConstructDialog::from(d);
        let c = ctx();
        let out = c.run_ui(raw(vec![]), |ui| {
            d.show(ui.ctx(), s);
        });
        out.drop_without_applying_deltas();
        assert!(s.plane_pick.is_some(), "{cmd:?}: Auswahl aktiv");
        if cmd == AxisCommand::TwoPlanes {
            assert!(
                s.plane_pick.is_some_and(|p| p.axis_preview.is_some()),
                "Vorschau steht, solange das Fenster offen ist"
            );
        }
        let mut open = true;
        let out = c.run_ui(raw(escape()), |ui| open = d.show(ui.ctx(), s));
        out.drop_without_applying_deltas();
        assert!(!open, "{cmd:?}: Esc schließt");
        assert!(
            s.plane_pick.is_none(),
            "{cmd:?}: keine Auswahl, keine Vorschau"
        );
        assert_eq!(s.document.edit_count(), edits, "{cmd:?}");
        assert_eq!(s.document.features().len(), features, "{cmd:?}");
    }
    w.observe_history(false);
    assert_eq!(undo_len(&w), before);
    // Ein anderer Befehl (Werkzeugwechsel) schließt das Achsfenster ohne Spur, ebenso das
    // Schließen aller Fenster.
    for other in [0, 1, 2] {
        app::open_construct(
            &mut w,
            planora_app::construct_dialog::ConstructMethod::Axis(AxisCommand::TwoPlanes),
        );
        assert!(
            w.active_tab()
                .construct_dialog
                .as_ref()
                .and_then(planora_app::construct_dialog::ConstructDialog::axis)
                .is_some()
        );
        match other {
            0 => app::open_blend(&mut w, false),
            1 => app::open_construct(
                &mut w,
                planora_app::construct_dialog::ConstructMethod::Plane(
                    planora_app::plane_dialog::PlaneCommand::Offset,
                ),
            ),
            _ => w.active_tab_mut().close_dialogs(),
        }
        let tab = w.active_tab();
        assert!(
            tab.construct_dialog
                .as_ref()
                .and_then(planora_app::construct_dialog::ConstructDialog::axis)
                .is_none(),
            "{other}"
        );
        // Genau der erwartete Zustand: nur beim Befehl „Ebene versetzen“ steht ein Ebenenfenster, die
        // Auswahl der Achse ist in jedem Fall weg.
        assert_eq!(
            tab.construct_dialog
                .as_ref()
                .and_then(planora_app::construct_dialog::ConstructDialog::plane)
                .is_some(),
            other == 1,
            "{other}"
        );
        assert!(tab.state.plane_pick.is_none(), "{other}");
        w.active_tab_mut().close_dialogs();
    }
    // Und umgekehrt: Das Achsfenster schließt ein offenes Ebenenfenster.
    app::open_construct(
        &mut w,
        planora_app::construct_dialog::ConstructMethod::Plane(
            planora_app::plane_dialog::PlaneCommand::Offset,
        ),
    );
    app::open_construct(
        &mut w,
        planora_app::construct_dialog::ConstructMethod::Axis(AxisCommand::Edge),
    );
    assert!(
        w.active_tab()
            .construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::plane)
            .is_none()
    );
    assert!(
        w.active_tab()
            .construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::axis)
            .is_some()
    );
    w.active_tab_mut().close_dialogs();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before);
    assert_eq!(
        w.active_tab().state.document.features().len(),
        features,
        "nichts angelegt"
    );
}

#[test]
fn wrong_pick_names_what_is_needed() {
    // Kugel bei „Zylinder/Kegel/Torus“: Meldung, Feld bleibt leer.
    let mut s = AppState::new();
    s.create_sphere(10.0).unwrap();
    let mut d = AxisDialog::new(AxisCommand::Revolved);
    let sphere = face_where(&s, |f| matches!(f, Surface::Sphere { .. }));
    assert!(!d.take_click(&s, PlaneClick::View(sphere)));
    assert!(d.slot(0).is_none());
    let msg = d.error().expect("Meldung");
    assert!(
        msg.contains("Zylinder, Kegel oder Torus anklicken"),
        "{msg}"
    );
    // Eine Ebene (Grundebene) passt dort auch nicht.
    assert!(!d.take_click(&s, PlaneClick::Standard(StandardPlane::XY)));
    assert!(d.slot(0).is_none());

    // Eine Kante, die weder Linie noch Kreis ist (die Extrusion der Skizzenellipse liefert die
    // Kurve der Kante; ihre Art ist hier egal), bei „Kante“: Meldung, Feld bleibt leer. Die
    // Skizzenellipse selbst ebenso.
    let mut s = AppState::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    let ellipse = sk.add_ellipse(c, DVec2::new(5.0, 0.0), 3.0).unwrap();
    let sketch = s
        .add_feature(
            Some("Skizze"),
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    s.add_feature(
        None,
        FeatureKind::Extrude {
            sketch,
            profiles: ProfileSel::Index(0),
            height: 5.0,
            taper: 0.0,
            options: None,
        },
    )
    .unwrap();
    let edge = s.bodies[0]
        .solid
        .edges
        .iter()
        .find(|(_, e)| !matches!(e.curve, Curve::Line { .. } | Curve::Circle { .. }))
        .map(|(id, _)| id)
        .expect("Kante der Ellipse");
    let mut d = AxisDialog::new(AxisCommand::Edge);
    let click = PlaneClick::View(Pick::Edge(planora_render::EdgeRef { body: 0, edge }));
    assert!(!d.take_click(&s, click));
    assert!(d.slot(0).is_none());
    let msg = d.error().expect("Meldung");
    assert!(
        msg.contains("Gerade Kante, Kreiskante oder Skizzenlinie"),
        "{msg}"
    );
    let curve = PlaneClick::View(Pick::SketchCurve {
        sketch,
        curve: ellipse,
    });
    assert!(!d.take_click(&s, curve));
    assert!(d.slot(0).is_none());
    // Eine Fläche ohne Treffpunkt kann „Lotrecht an Punkt“ nicht füllen.
    let mut t = AppState::new();
    t.create_box(DVec3::splat(20.0)).unwrap();
    let mut d = AxisDialog::new(AxisCommand::PerpAtPoint);
    t.plane_pick = None;
    assert!(!d.take_click(&t, PlaneClick::View(top_face(&t))));
    assert!(d.slot(0).is_none());
    assert_eq!(d.error(), Some(planora_i18n::tr!("axis-pick-no-point")));
}

#[test]
fn perpendicular_at_point_stores_the_clicked_point() {
    let mut w = ws();
    with_box(&mut w);
    let s = &mut w.active_tab_mut().state;
    let mut d = AxisDialog::new(AxisCommand::PerpAtPoint);
    let click = face_click_at(s, top_face(s), DVec3::new(5.0, 5.0, 20.0));
    assert!(d.take_click(s, click));
    match d.definition(s).unwrap() {
        AxisDef::PerpAtPoint { at, .. } => {
            assert!(at.distance(DVec3::new(5.0, 5.0, 20.0)) < 1e-12, "{at:?}");
        }
        other => panic!("{other:?}"),
    }
    let id = d.ok(s).unwrap();
    let line = s.document.axis_line(id).expect("berechnet");
    assert!(line.point.distance(DVec3::new(5.0, 5.0, 20.0)) < 1e-9);
    assert!(line.dir.dot(DVec3::Z) > 0.999, "{:?}", line.dir);
    // Neben der Fläche: Die Vorschau sagt es, OK legt nichts an.
    let features = s.document.features().len();
    let mut d = AxisDialog::new(AxisCommand::PerpAtPoint);
    let click = face_click_at(s, top_face(s), DVec3::new(50.0, 5.0, 20.0));
    assert!(d.take_click(s, click));
    let why = d.preview(s).expect_err("neben der Fläche").text();
    assert!(
        why.contains("Der Punkt liegt nicht auf der Fläche"),
        "{why}"
    );
    assert!(d.ok(s).is_err());
    assert_eq!(s.document.features().len(), features);
}

#[test]
fn the_view_hands_the_hit_point_to_the_slot() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(10.0, 10.0, 10.0),
        200.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.2,
    );
    s.camera_mut().set_viewport(VIEWPORT.x, VIEWPORT.y);
    let mut d = AxisDialog::new(AxisCommand::PerpAtPoint);
    let _ = d.sync(&mut s);
    assert_eq!(s.plane_pick.map(|p| p.filter), Some(PickFilter::FACES));
    let at = glam::Vec3::new(5.0, 5.0, 20.0);
    let p = s.camera().project(at, VIEWPORT).unwrap();
    let p = pos2(p.x, p.y);
    let c = ctx();
    for events in [
        vec![Event::PointerMoved(p)],
        vec![button(p, PointerButton::Primary, true)],
        vec![button(p, PointerButton::Primary, false)],
    ] {
        let out = c.run_ui(raw(events), |ui| viewport::show_in(ui, &mut s, None));
        out.drop_without_applying_deltas();
    }
    let pick = s.plane_pick.expect("Auswahl");
    let hit = pick.hit.expect("Treffpunkt");
    assert!(hit.distance(DVec3::new(5.0, 5.0, 20.0)) < 0.05, "{hit:?}");
    assert!(matches!(
        pick.clicked,
        Some(PlaneClick::View(Pick::Face(_)))
    ));
    // Das Fenster holt den Klick samt Punkt ab und speichert ihn.
    let _ = d.sync(&mut s);
    match d.slot(0) {
        Some(SlotValue::FacePoint(_, at)) => {
            assert!(at.distance(hit) < 1e-12, "{at:?}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(s.plane_pick.and_then(|p| p.hit), None, "abgeholt");
}

#[test]
fn edit_opens_the_same_dialog_and_keeps_the_id() {
    let mut w = ws();
    with_box(&mut w);
    // Anlegen über das Fenster: Achse durch zwei Ebenen.
    app::open_construct(
        &mut w,
        planora_app::construct_dialog::ConstructMethod::Axis(AxisCommand::TwoPlanes),
    );
    let tab = w.active_tab_mut();
    let mut d = tab
        .construct_dialog
        .take()
        .and_then(planora_app::construct_dialog::ConstructDialog::into_axis)
        .unwrap();
    fill_all(AxisCommand::TwoPlanes, &mut d, &mut tab.state);
    let id = d.ok(&mut tab.state).unwrap();
    AxisDialog::finish(&mut tab.state);
    w.observe_history(false);
    let before = undo_len(&w);

    // „Bearbeiten“ (Menü, Kontextmenü) öffnet das Fenster mit den gespeicherten Werten.
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    assert!(
        tab.feature_dialog.is_none()
            && tab
                .construct_dialog
                .as_ref()
                .and_then(planora_app::construct_dialog::ConstructDialog::plane)
                .is_none()
    );
    let mut e = tab
        .construct_dialog
        .take()
        .and_then(planora_app::construct_dialog::ConstructDialog::into_axis)
        .expect("Fenster der Achse");
    assert_eq!(e.editing(), Some(id));
    assert_eq!(e.command(), AxisCommand::TwoPlanes);
    assert_eq!(
        e.slot(0),
        Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)))
    );
    assert_eq!(
        e.slot(1),
        Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XZ)))
    );
    assert_eq!(e.title(), "„Achse 1“ bearbeiten");
    // Das zweite Feld auf YZ ändern; Übernehmen ist genau ein Schritt „Achse ändern“.
    e.set_active(1);
    assert!(e.take_click(&tab.state, PlaneClick::Standard(StandardPlane::YZ)));
    assert_eq!(e.ok(&mut tab.state).unwrap(), id);
    assert_eq!(tab.state.document.features().len(), 2);
    match &tab.state.document.feature(id).unwrap().kind {
        FeatureKind::Axis(af) => assert_eq!(
            af.def,
            AxisDef::TwoPlanes(
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::YZ)
            )
        ),
        k => panic!("{k:?}"),
    }
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(w.active_tab().undo_label().as_deref(), Some("Achse ändern"));

    // Der Doppelklick im Baum läuft über `browser::edit` und die Anforderung des Tabs.
    let tab = w.active_tab_mut();
    browser::edit(&mut tab.state, id);
    let wanted = tab.state.edit_request.take().expect("Anforderung");
    assert_eq!(wanted, id);
    tab.open_edit_in(wanted, None);
    let again = tab
        .construct_dialog
        .as_ref()
        .and_then(planora_app::construct_dialog::ConstructDialog::axis)
        .expect("Fenster der Achse");
    assert_eq!(again.editing(), Some(id));
    // Das Bearbeiten-Fenster hält den Marker; „Abbrechen“ (Esc) lässt ihn zurückkehren.
    assert!(tab.state.edit_marker.is_some());
    let mut d = tab.construct_dialog.take().unwrap();
    let c = ctx();
    let out = c.run_ui(raw(vec![]), |ui| {
        d.show(ui.ctx(), &mut tab.state);
    });
    out.drop_without_applying_deltas();
    let mut open = true;
    let out = c.run_ui(raw(escape()), |ui| open = d.show(ui.ctx(), &mut tab.state));
    out.drop_without_applying_deltas();
    assert!(!open);
    tab.settle_edit_marker();
    assert!(tab.state.edit_marker.is_none());
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1, "Abbrechen hinterlässt nichts");
}

#[test]
fn axis_commands_have_no_default_key_and_are_in_the_settings() {
    let ids = [
        (
            "konstruieren.achse_rotationsflaeche",
            AxisCommand::Revolved,
            Action::AxisRevolved,
        ),
        (
            "konstruieren.achse_senkrecht_an_punkt",
            AxisCommand::PerpAtPoint,
            Action::AxisPerpAtPoint,
        ),
        (
            "konstruieren.achse_zwei_ebenen",
            AxisCommand::TwoPlanes,
            Action::AxisTwoPlanes,
        ),
        (
            "konstruieren.achse_zwei_punkte",
            AxisCommand::TwoPoints,
            Action::AxisTwoPoints,
        ),
        (
            "konstruieren.achse_kante",
            AxisCommand::Edge,
            Action::AxisEdge,
        ),
        (
            "konstruieren.achse_senkrecht_zur_flaeche",
            AxisCommand::PerpToFace,
            Action::AxisPerpToFace,
        ),
    ];
    assert_eq!(ids.len(), AxisCommand::ALL.len());
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, (id, cmd, action)) in ids.iter().enumerate() {
        let a = Action::from_id(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(a, *action);
        assert_eq!(a, cmd.action());
        assert_eq!(AxisCommand::for_action(a), Some(*cmd));
        assert!(Action::ALL.contains(&a), "{id}: in den Einstellungen");
        assert_eq!(a.area(), Area::Model);
        // Ohne Vorgabetaste wie Fusion, Name wie der Befehl.
        assert!(a.default_bindings().is_empty(), "{id}");
        assert_eq!(a.label(), cmd.label());
        assert!(a.repeatable(), "{id}");
        map.insert(id.to_string(), vec![format!("Strg+Alt+{}", k + 1)]);
    }
    let (km, notes) = Keymap::from_overrides(&map);
    assert!(notes.is_empty(), "{notes:?}");
    for (k, (_, cmd, _)) in ids.iter().enumerate() {
        assert_eq!(
            shortcut_hint(&km, cmd.action()),
            format!("Strg+Alt+{}", k + 1)
        );
        // Über die Taste öffnet sich das Fenster des Befehls.
        let mut w = ws();
        commands::run_key(&mut w, cmd.action());
        let d = w
            .active_tab()
            .construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::axis)
            .expect("Fenster");
        assert_eq!(d.command(), *cmd);
    }
}

#[test]
fn axis_dialogs_dock_with_known_keys() {
    // TP 7: Alle Achsen docken im gemeinsamen Fenster „Konstruktionsgeometrie“.
    assert!(DIALOG_KEYS.contains(&"construct"));
    // Die festen Namen fürs Protokoll sind verschieden.
    let mut names: Vec<_> = AxisCommand::ALL.iter().map(|c| c.command_name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 6);
}

/// Mitte des ersten Textes, der mit `prefix` beginnt.
fn find_text(out: &egui::FullOutput, prefix: &str) -> Option<Pos2> {
    fn walk(shape: &egui::epaint::Shape, prefix: &str) -> Option<Pos2> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                Some(t.visual_bounding_rect().center())
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, prefix)),
            _ => None,
        }
    }
    out.shapes.iter().find_map(|c| walk(&c.shape, prefix))
}

/// Menü „Konstruieren“ in der Reihenfolge von Fusion (Spec TP 7, 5.2), mit den Fusion-Namen.
const CONSTRUCT_MENU_ORDER: [&str; 20] = [
    "Ebene versetzen",
    "Ebene an Winkel",
    "Tangentialebene",
    "Mittelfläche",
    "Lotrechte Ebene",
    "Ebene durch zwei Kanten",
    "Ebene durch drei Punkte",
    "Ebene entlang Pfad",
    "Achse durch Zylinder/Kegel/Torus",
    "Achse lotrecht an Punkt",
    "Achse durch zwei Ebenen",
    "Achse durch zwei Punkte",
    "Achse durch Kante",
    "Achse lotrecht zur Fläche",
    "Punkt an Scheitelpunkt",
    "Punkt durch drei Ebenen",
    "Punkt an Kante und Ebene",
    "Punkt durch zwei Kanten",
    "Punkt entlang Pfad",
    "Punkt in der Mitte des Kreises/der Kugel/des Torus",
];

#[test]
fn construct_menu_order_matches_fusion() {
    let c = ctx();
    let mut w = ws();
    let out = c.run_ui(raw(vec![]), |ui| app::construct_menu(ui, &mut w));
    let ys: Vec<f32> = CONSTRUCT_MENU_ORDER
        .iter()
        .map(|t| find_text(&out, t).unwrap_or_else(|| panic!("{t}")).y)
        .collect();
    out.drop_without_applying_deltas();
    assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    // Die Aktionen dahinter in derselben Reihenfolge, ohne Vorgabetaste.
    let actions: Vec<Action> = PlaneCommand::ALL
        .iter()
        .map(|c| c.action())
        .chain(AxisCommand::ALL.iter().map(|c| c.action()))
        .chain(
            planora_app::point_info::PointCommand::ALL
                .iter()
                .map(|c| c.action()),
        )
        .collect();
    assert_eq!(actions.len(), CONSTRUCT_MENU_ORDER.len());
    assert_eq!(actions[4], Action::PlanePerpendicular);
    assert_eq!(actions[5], Action::PlaneEdges);
    assert_eq!(actions[7], Action::PlaneAlongPath);
    assert_eq!(actions[14], Action::PointAtPoint);
    assert_eq!(actions[19], Action::PointCenter);
    for a in &actions {
        assert!(
            w.keymap.bindings(*a).is_empty(),
            "{a:?} hat eine Vorgabetaste"
        );
    }
}

#[test]
fn construct_menu_lists_planes_then_axes() {
    let c = ctx();
    let mut w = ws();
    let out = c.run_ui(raw(vec![]), |ui| app::construct_menu(ui, &mut w));
    let order = CONSTRUCT_MENU_ORDER;
    let ys: Vec<f32> = order
        .iter()
        .map(|t| find_text(&out, t).unwrap_or_else(|| panic!("{t}")).y)
        .collect();
    out.drop_without_applying_deltas();
    assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    // Der Trennstrich: größerer Abstand zwischen der letzten Ebene und der ersten Achse.
    let step = ys[1] - ys[0];
    assert!(ys[8] - ys[7] > step + 1.0, "{ys:?}");
    // Und ein zweiter zwischen der letzten Achse und dem ersten Punkt.
    assert!(ys[14] - ys[13] > step + 1.0, "{ys:?}");
    // Ein Klick auf einen Eintrag öffnet das Fenster des Befehls (ohne Menü ein Eintrag je Zeile).
    let pos = pos2(100.0, ys[12]);
    let events = vec![
        Event::PointerMoved(pos),
        button(pos, PointerButton::Primary, true),
        button(pos, PointerButton::Primary, false),
    ];
    let c = ctx();
    let out = c.run_ui(raw(vec![]), |ui| app::construct_menu(ui, &mut w));
    out.drop_without_applying_deltas();
    let out = c.run_ui(raw(events), |ui| app::construct_menu(ui, &mut w));
    out.drop_without_applying_deltas();
    let d = w
        .active_tab()
        .construct_dialog
        .as_ref()
        .and_then(planora_app::construct_dialog::ConstructDialog::axis)
        .expect("Fenster");
    assert_eq!(d.command(), AxisCommand::Edge);
}

#[test]
fn circle_edge_gives_its_center_axis() {
    // Gerade Körperkante und Kreiskante geben je eine Achse; die Kreiskante ihre Mittelachse.
    let mut s = AppState::new();
    s.create_cylinder(5.0, 20.0).unwrap();
    let circle = s.bodies[0]
        .solid
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .map(|(id, _)| id)
        .expect("Kreiskante");
    let mut d = AxisDialog::new(AxisCommand::Edge);
    let click = PlaneClick::View(Pick::Edge(planora_render::EdgeRef {
        body: 0,
        edge: circle,
    }));
    assert!(d.take_click(&s, click));
    assert!(matches!(
        d.slot(0),
        Some(SlotValue::Edge(AxisEdgeRef::Body(_)))
    ));
    let line = d.preview(&s).unwrap();
    assert!(line.dir.dot(DVec3::Z).abs() > 0.999, "{:?}", line.dir);
}

#[test]
fn construct_menu_click_on_a_point_entry_opens_the_point_dialog() {
    use planora_app::point_info::PointCommand;
    let c = ctx();
    let mut w = ws();
    let out = c.run_ui(raw(vec![]), |ui| app::construct_menu(ui, &mut w));
    let y = find_text(&out, "Punkt entlang Pfad").expect("Eintrag").y;
    out.drop_without_applying_deltas();
    let pos = pos2(100.0, y);
    let events = vec![
        Event::PointerMoved(pos),
        button(pos, PointerButton::Primary, true),
        button(pos, PointerButton::Primary, false),
    ];
    let out = c.run_ui(raw(events), |ui| app::construct_menu(ui, &mut w));
    out.drop_without_applying_deltas();
    let d = w
        .active_tab()
        .construct_dialog
        .as_ref()
        .and_then(planora_app::construct_dialog::ConstructDialog::point)
        .expect("Fenster");
    assert_eq!(d.command(), PointCommand::AlongPath);
}

#[test]
fn point_commands_have_no_default_key_and_are_in_the_settings() {
    use planora_app::point_info::PointCommand;
    let ids = [
        "konstruieren.punkt_scheitelpunkt",
        "konstruieren.punkt_drei_ebenen",
        "konstruieren.punkt_kante_ebene",
        "konstruieren.punkt_zwei_kanten",
        "konstruieren.punkt_entlang_pfad",
        "konstruieren.punkt_mitte",
    ];
    for (cmd, id) in PointCommand::ALL.iter().zip(ids) {
        let a = Action::from_id(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(a, cmd.action());
        assert_eq!(PointCommand::for_action(a), Some(*cmd));
        assert_eq!(a.area(), Area::Model);
        assert!(a.repeatable());
        assert_eq!(a.label(), cmd.label());
        assert!(Action::ALL.contains(&a), "{id}: in den Einstellungen");
        assert!(a.default_bindings().is_empty(), "{id}");
        // Über die Taste öffnet sich das Fenster des Befehls.
        let mut w = ws();
        commands::run_key(&mut w, a);
        let d = w
            .active_tab()
            .construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::point)
            .expect("Fenster");
        assert_eq!(d.command(), *cmd);
    }
}
