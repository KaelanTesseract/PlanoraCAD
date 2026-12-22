//! TP 5c, Task 8: Konstruktionsachsen im App-Zustand, im Baum (Ordner „Konstruktion“) und in der
//! Ansicht: Anlegen als ein Schritt, Auge, Auswahl, Löschen mit Bezügen, Anzeigestrecke, Symbol,
//! Rückgängig-Texte und Eigenschaften (1920×1080, ohne Fenster).

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::axis_info::AxisCommand;
use planora_app::icons::FeatureIcon;
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::testing::axis_strokes;
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, properties, theme};
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::{
    AxisDef, AxisEdgeRef, AxisFeature, EdgeRef, FaceRef, FeatureId, FeatureKind, FeatureStatus,
};
use planora_math::{DVec3, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-axis-state");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

/// Achse durch die Ebenen XY und XZ: die x-Achse, ohne Körper mit fester Anzeigelänge.
fn x_axis_def() -> AxisDef {
    AxisDef::TwoPlanes(
        PlaneBase::Standard(StandardPlane::XY),
        PlaneBase::Standard(StandardPlane::XZ),
    )
}

fn look_from_above(s: &mut AppState) {
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(Vec3::ZERO, 120.0, OrbitCamera::DEFAULT_YAW, 1.2);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn screen(s: &AppState, p: Vec3) -> Vec2 {
    s.camera().project(p, VIEW).unwrap()
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

/// Kante des Körpers 0 zwischen `p` und `q` mit dem Ende, das bei `p` liegt.
fn edge_end_at(s: &AppState, p: DVec3) -> PointRef {
    let solid = &s.bodies[0].solid;
    let tol = Tolerance::default();
    for (id, e) in solid.edges.iter() {
        for (end, v) in [(false, e.start), (true, e.end)] {
            if solid.vertices[v].point.distance(p) < 1e-9 {
                let edge = EdgeRef::from_edge(solid, id, &tol).unwrap();
                return PointRef::EdgeEnd { edge, end };
            }
        }
    }
    panic!("Ecke fehlt");
}

#[test]
fn add_axis_is_one_step_named_axis_n() {
    let mut w = ws();
    w.observe_history(false);
    let before = undo_len(&w);
    let a = w.active_tab_mut().state.add_axis(x_axis_def()).unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(
        w.active_tab().undo_label().as_deref(),
        Some("Achse durch zwei Ebenen anlegen")
    );
    let b = w
        .active_tab_mut()
        .state
        .add_axis(AxisDef::TwoPlanes(
            PlaneBase::Standard(StandardPlane::XY),
            PlaneBase::Standard(StandardPlane::YZ),
        ))
        .unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 2);
    let s = &w.active_tab().state;
    assert_eq!(s.document.feature(a).unwrap().name, "Achse 1");
    assert_eq!(s.document.feature(b).unwrap().name, "Achse 2");
    // Ein Rückgängig entfernt genau die zweite.
    w.active_tab_mut().undo().unwrap();
    let s = &w.active_tab().state;
    assert!(s.document.feature(a).is_some());
    assert!(s.document.feature(b).is_none());
}

#[test]
fn update_axis_is_one_step_and_a_missing_axis_is_refused() {
    let mut w = ws();
    let id = w.active_tab_mut().state.add_axis(x_axis_def()).unwrap();
    w.observe_history(false);
    let before = undo_len(&w);
    let other = AxisDef::TwoPlanes(
        PlaneBase::Standard(StandardPlane::XY),
        PlaneBase::Standard(StandardPlane::YZ),
    );
    w.active_tab_mut()
        .state
        .update_axis(id, other.clone())
        .unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(w.active_tab().undo_label().as_deref(), Some("Achse ändern"));
    let s = &mut w.active_tab_mut().state;
    assert!(matches!(
        &s.document.feature(id).unwrap().kind,
        FeatureKind::Axis(AxisFeature { def }) if *def == other
    ));
    assert!(s.update_axis(FeatureId(9999), other).is_err());
}

#[test]
fn axis_segment_uses_the_display_rule() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let to = edge_end_at(&s, DVec3::new(10.0, 0.0, 0.0));
    let id = s
        .add_axis(AxisDef::TwoPoints(PointRef::Origin, to))
        .unwrap();
    assert_eq!(s.document.feature(id).unwrap().status, FeatureStatus::Ok);
    // Quelle (0,0,0) → (10,0,0): je Ende um 20 % der Länge verlängert, also −2 … 12 auf x.
    let segs = s.axis_segments();
    assert_eq!(segs.len(), 1);
    let (sid, a, b, _) = segs[0];
    assert_eq!(sid, id);
    assert!(a.distance(DVec3::new(-2.0, 0.0, 0.0)) < 1e-9, "{a:?}");
    assert!(b.distance(DVec3::new(12.0, 0.0, 0.0)) < 1e-9, "{b:?}");
}

#[test]
fn hidden_axis_is_neither_drawn_nor_picked() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let id = s.add_axis(x_axis_def()).unwrap();
    s.selected_feature = None;
    let at = screen(&s, Vec3::new(5.0, 0.0, 0.0));
    assert_eq!(s.pick(at, VIEW), Some(Pick::Axis(id)));
    // Mit dem Filter ohne Achsen (etwa „Messen“, Körperwahl) zählt sie nicht.
    assert_eq!(s.pick_with(at, VIEW, PickFilter::MEASURE), None);
    assert_eq!(s.pick_with(at, VIEW, PickFilter::GEOMETRY), None);
    // 20 Bildpunkte daneben: kein Treffer.
    assert_eq!(s.pick(at + Vec2::new(0.0, 20.0), VIEW), None);
    assert!(!axis_strokes(&s, SCREEN).is_empty());
    s.set_selection(Some(Pick::Axis(id)));
    s.set_hover(Some(Pick::Axis(id)));
    s.set_feature_hidden(id, true);
    assert!(s.is_feature_hidden(id));
    assert!(s.axis_segments().is_empty());
    assert!(axis_strokes(&s, SCREEN).is_empty(), "wird nicht gezeichnet");
    assert_eq!(s.pick(at, VIEW), None, "nicht mehr anklickbar");
    assert_eq!(s.primary_pick(), None, "Auswahl auf ihr entfällt");
    assert_eq!(s.hover, None);
    s.set_feature_hidden(id, false);
    assert_eq!(s.pick(at, VIEW), Some(Pick::Axis(id)));
}

#[test]
fn a_selected_axis_is_drawn_highlighted() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let id = s.add_axis(x_axis_def()).unwrap();
    s.selected_feature = None;
    let normal: Vec<[f32; 4]> = axis_strokes(&s, SCREEN).iter().map(|v| v.color).collect();
    assert!(!normal.is_empty());
    s.set_selection(Some(Pick::Axis(id)));
    assert_eq!(s.selected_feature, Some(id));
    assert_eq!(s.selected_body, None);
    let lit: Vec<[f32; 4]> = axis_strokes(&s, SCREEN).iter().map(|v| v.color).collect();
    assert_ne!(normal, lit, "gewählt: andere (hellere) Farbe");
}

/// Optional Quader 0..10 und eine Achse unter ihm (z −5) genau auf dem Sehstrahl durch die
/// Mitte der Deckfläche; liefert den Bildpunkt dieses Strahls. `ortho`: `None` perspektivisch,
/// sonst parallel (`Some(true)`: alles hinter dem virtuellen Auge).
fn axis_below_box(with_box: bool, ortho: Option<bool>) -> (AppState, FeatureId, Vec2) {
    let mut s = AppState::new();
    if with_box {
        s.create_box(DVec3::splat(10.0)).unwrap();
    }
    look_from_above(&mut s);
    if let Some(behind_eye) = ortho {
        common::make_ortho(s.camera_mut(), behind_eye);
    }
    let at = screen(&s, Vec3::new(5.0, 5.0, 10.0));
    // Der Strahl durch `at` schneidet z = −5 bei y0.
    let ndc = Vec2::new(2.0 * at.x / VIEW.x - 1.0, 1.0 - 2.0 * at.y / VIEW.y);
    let (o, d) = s.camera().ray(ndc);
    let y0 = f64::from(o.y + d.y * (-5.0 - o.z) / d.z);
    let low = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: -5.0,
            to: None,
        })
        .unwrap();
    let mid = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XZ),
            distance: -y0,
            to: None,
        })
        .unwrap();
    let axis = s
        .add_axis(AxisDef::TwoPlanes(
            PlaneBase::Plane(low),
            PlaneBase::Plane(mid),
        ))
        .unwrap();
    // Die Ebenen selbst stehen nicht im Weg.
    s.set_feature_hidden(low, true);
    s.set_feature_hidden(mid, true);
    let segs = s.axis_segments();
    let (_, a, b, _) = *segs.first().expect("Achse wird angezeigt");
    let c = (a + b) / 2.0;
    assert!(
        (c.y - y0).abs() < 1e-3 && (c.z + 5.0).abs() < 1e-6,
        "{c:?} {y0}"
    );
    (s, axis, at)
}

#[test]
fn an_axis_behind_a_body_is_not_picked() {
    // Positivfall: derselbe Strahl ohne Körper trifft die Achse.
    let (s, axis, at) = axis_below_box(false, None);
    assert_eq!(s.pick(at, VIEW), Some(Pick::Axis(axis)));
    // Mit dem Quader davor: kein Treffer auf die Achse (die Deckfläche verdeckt sie).
    let (s, axis, at) = axis_below_box(true, None);
    assert_ne!(s.pick(at, VIEW), Some(Pick::Axis(axis)));
    assert!(matches!(s.pick(at, VIEW), Some(Pick::Face(_))));
}

/// TP 8 Etappe 2 Task 8: Parallel misst `axis_in_front` vom virtuellen Auge aus: Die Achse
/// 15 mm unter der Deckfläche bleibt verdeckt, eine Achse auf der Deckfläche wählbar; auch hinter
/// dem virtuellen Auge.
#[test]
fn ortho_axis_behind_body_hidden_and_on_face_pickable() {
    for behind_eye in [false, true] {
        let (s, axis, at) = axis_below_box(false, Some(behind_eye));
        assert_eq!(
            s.pick(at, VIEW),
            Some(Pick::Axis(axis)),
            "frei ({behind_eye})"
        );
        let (s, axis, at) = axis_below_box(true, Some(behind_eye));
        assert!(
            matches!(s.pick(at, VIEW), Some(Pick::Face(_))),
            "verdeckt ({behind_eye}): {:?}",
            s.pick(at, VIEW)
        );
        assert_ne!(s.pick(at, VIEW), Some(Pick::Axis(axis)));

        let mut s = AppState::new();
        s.create_box(DVec3::splat(10.0)).unwrap();
        look_from_above(&mut s);
        let p = edge_end_at(&s, DVec3::new(0.0, 0.0, 10.0));
        let q = edge_end_at(&s, DVec3::new(10.0, 10.0, 10.0));
        let axis = s.add_axis(AxisDef::TwoPoints(p, q)).unwrap();
        s.selected_feature = None;
        common::make_ortho(s.camera_mut(), behind_eye);
        let at = screen(&s, Vec3::new(5.0, 5.0, 10.0));
        assert_eq!(
            s.pick(at, VIEW),
            Some(Pick::Axis(axis)),
            "auf der Fläche ({behind_eye})"
        );
    }
}

#[test]
fn an_axis_on_a_body_face_stays_pickable() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    look_from_above(&mut s);
    // Gerade durch zwei Ecken der Oberseite (z 10), nicht auf einer Kante: die Diagonale.
    let p = edge_end_at(&s, DVec3::new(0.0, 0.0, 10.0));
    let q = edge_end_at(&s, DVec3::new(10.0, 10.0, 10.0));
    let axis = s.add_axis(AxisDef::TwoPoints(p, q)).unwrap();
    assert_eq!(s.document.feature(axis).unwrap().status, FeatureStatus::Ok);
    s.selected_feature = None;
    let at = screen(&s, Vec3::new(5.0, 5.0, 10.0));
    assert_eq!(s.pick(at, VIEW), Some(Pick::Axis(axis)));
}

#[test]
fn editing_an_axis_opens_its_window_with_the_stored_values() {
    let mut w = ws();
    let id = w.active_tab_mut().state.add_axis(x_axis_def()).unwrap();
    w.observe_history(false);
    let before = undo_len(&w);
    w.active_tab_mut().open_edit(id);
    let tab = w.active_tab_mut();
    assert!(
        tab.feature_dialog.is_none()
            && tab
                .construct_dialog
                .as_ref()
                .and_then(planora_app::construct_dialog::ConstructDialog::plane)
                .is_none()
    );
    assert!(tab.canvas_dialog.is_none());
    let mut d = tab
        .construct_dialog
        .take()
        .and_then(planora_app::construct_dialog::ConstructDialog::into_axis)
        .expect("Fenster der Achse");
    assert_eq!(d.editing(), Some(id));
    assert_eq!(d.command(), AxisCommand::TwoPlanes);
    assert!(d.slot(0).is_some() && d.slot(1).is_some());
    d.set_active(1);
    assert!(d.take_click(
        &w.active_tab().state,
        PlaneClick::Standard(StandardPlane::YZ)
    ));
    // Das Öffnen allein ändert nichts; Übernehmen ist genau ein Schritt „Achse ändern“.
    w.observe_history(false);
    assert_eq!(undo_len(&w), before);
    let s = &mut w.active_tab_mut().state;
    d.ok(s).unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    assert_eq!(w.active_tab().undo_label().as_deref(), Some("Achse ändern"));
    // Der Doppelklick im Baum läuft über dieselbe Anforderung des Tabs.
    let tab = w.active_tab_mut();
    browser::edit(&mut tab.state, id);
    let wanted = tab.state.edit_request.take().expect("Anforderung");
    tab.open_edit_in(wanted, None);
    assert_eq!(
        tab.construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::axis)
            .and_then(|d| d.editing()),
        Some(id)
    );
}

/// Baum mit Augen, wie in `visibility.rs`.
struct Tree {
    ctx: egui::Context,
    time: f64,
}

impl Tree {
    fn new() -> Tree {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Tree { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| browser::show(ui, s));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self, s: &mut AppState) {
        self.frame(s, vec![]);
        self.frame(s, vec![]);
    }

    fn click(&mut self, s: &mut AppState, p: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }

    fn eye(&self, name: &str) -> Option<Rect> {
        browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r)
    }
}

#[test]
fn axis_shows_in_the_construction_folder_and_hides_with_the_eye() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let mut t = Tree::new();
    t.settle(&mut s);
    assert!(t.eye("Achse 1").is_none(), "ohne Achse kein Ordner");
    let id = s.add_axis(x_axis_def()).unwrap();
    t.settle(&mut s);
    let eye = t
        .eye("Achse 1")
        .expect("Zeile der Achse im Ordner „Konstruktion“");
    assert!(!s.is_feature_hidden(id));
    t.click(&mut s, eye.center());
    assert!(s.is_feature_hidden(id));
    assert!(axis_strokes(&s, SCREEN).is_empty());
    t.settle(&mut s);
    let eye = t.eye("Achse 1").unwrap();
    t.click(&mut s, eye.center());
    assert!(!s.is_feature_hidden(id));
    assert!(!axis_strokes(&s, SCREEN).is_empty());
    // Taste V schaltet die gewählte Achse um.
    s.selected_feature = Some(id);
    assert!(s.toggle_selected_visibility());
    assert!(s.is_feature_hidden(id));
}

#[test]
fn deleting_an_axis_used_by_a_plane_follows_the_plane_rules() {
    let mut s = AppState::new();
    let axis = s.add_axis(x_axis_def()).unwrap();
    let plane = s
        .add_plane(PlaneDef::Angle {
            axis: AxisRef::Construction(axis),
            angle: 30.0,
        })
        .unwrap();
    assert_eq!(s.document.feature(plane).unwrap().status, FeatureStatus::Ok);
    // Wie bei einer Ebene mit Nutzer: Löschen ohne Nutzer abzuweisen, nennt die Nutzer.
    let err = s.delete_feature(axis).unwrap_err();
    assert!(err.contains("Achse 1") && err.contains("Ebene 1"), "{err}");
    assert!(s.document.feature(axis).is_some());
    assert!(s.document.feature(plane).is_some());
    // Mit allen Nutzern gehen beide.
    let removed = s.delete_feature_with_dependents(axis).unwrap();
    assert!(removed.contains(&axis) && removed.contains(&plane));
    assert!(s.document.feature(axis).is_none());
    // Eine Achse ohne Nutzer lässt sich einfach löschen.
    let lone = s.add_axis(x_axis_def()).unwrap();
    s.delete_feature(lone).unwrap();
    assert!(s.axis_segments().is_empty());
}

#[test]
fn the_axis_has_its_own_icon_and_every_kind_its_own_undo_text() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let solid = &s.bodies[0].solid;
    let tol = Tolerance::default();
    let (face_id, _) = solid.faces.iter().next().unwrap();
    let face = FaceRef::from_face(solid, face_id, &tol).unwrap();
    let (edge_id, _) = solid.edges.iter().next().unwrap();
    let edge = EdgeRef::from_edge(solid, edge_id, &tol).unwrap();
    let defs = [
        (
            AxisDef::Revolved(face.clone()),
            "Achse durch Zylinder/Kegel/Torus anlegen",
        ),
        (
            AxisDef::PerpAtPoint {
                face: face.clone(),
                at: DVec3::new(1.0, 2.0, 3.0),
            },
            "Achse lotrecht an Punkt anlegen",
        ),
        (x_axis_def(), "Achse durch zwei Ebenen anlegen"),
        (
            AxisDef::TwoPoints(
                PointRef::Origin,
                edge_end_at(&s, DVec3::new(10.0, 0.0, 0.0)),
            ),
            "Achse durch zwei Punkte anlegen",
        ),
        (
            AxisDef::Edge(AxisEdgeRef::Body(edge)),
            "Achse durch Kante anlegen",
        ),
        (
            AxisDef::PerpToFace {
                plane: PlaneBase::Standard(StandardPlane::XY),
                point: PointRef::Origin,
            },
            "Achse lotrecht zur Fläche anlegen",
        ),
    ];
    let mut w = ws();
    w.active_tab_mut().state = s;
    w.observe_history(false);
    for (def, text) in defs {
        let kind = FeatureKind::Axis(AxisFeature { def: def.clone() });
        // Symbol: eigenes, nicht das der Ebene.
        assert_eq!(FeatureIcon::of(&kind), FeatureIcon::Axis);
        assert_ne!(FeatureIcon::of(&kind), FeatureIcon::Plane);
        assert_eq!(AxisCommand::of(&def).undo_label(), text);
        // Eine Achse mit Fehlerstatus bleibt trotzdem ein Schritt mit dem Text der Art.
        let before = undo_len(&w);
        w.active_tab_mut().state.add_axis(def.clone()).unwrap();
        w.observe_history(false);
        assert_eq!(undo_len(&w), before + 1, "{text}");
        assert_eq!(w.active_tab().undo_label().as_deref(), Some(text));
        // Eigenschaften: Befehl und mindestens ein Bezug.
        let rows = properties::parameter_rows(&w.active_tab().state, &kind);
        assert_eq!(
            rows[0],
            ("Befehl".to_string(), AxisCommand::of(&def).label()),
            "{text}"
        );
        assert!(rows.len() >= 2, "{text}: {rows:?}");
        assert!(
            rows.iter().all(|(k, v)| !k.is_empty() && !v.is_empty()),
            "{rows:?}"
        );
    }
    // Die Ebene behält ihr Symbol.
    let plane = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 1.0,
        to: None,
    }));
    assert_eq!(FeatureIcon::of(&plane), FeatureIcon::Plane);
}
