//! TP 7 E2, Task 7: Konstruktionspunkte in Skizzen. „3D-Geometrie einbeziehen“ per Klick auf den
//! Punkt legt einen verknüpften Skizzenpunkt an seiner Lage an, „Auf Fläche projizieren“ nimmt ihn
//! im Feld „Kurven“, Bearbeiten des Punkts zieht beides mit, Löschen lässt die Skizze mit Warnung
//! stehen, und „Verlorene Projektionen“ zeigt die Zeile und verknüpft sie neu (auch auf einen
//! anderen Punkt). Bei 1920 × 1080, ohne Fenster.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::Vec3;
use planora_app::lost_projections_dialog::LostProjectionsDialog;
use planora_app::sketch_kinds::ToolKind;
use planora_app::sketch_view::{self, Mapper};
use planora_app::state::{AppState, IncludePick, StandardPlane};
use planora_app::surface_project_dialog::{self as spd, Field, SurfaceDialog};
use planora_app::{fonts, theme};
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::points::PointDef;
use planora_feature::{
    CopySource, CopyTarget, CurveSource, FeatureId, FeatureKind, Formulas, IncludeRef, SketchPlane,
};
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};
use planora_sketch::model::PointId;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(W, H),
};

/// Lage des ersten Konstruktionspunkts (über der Oberseite des Quaders, abseits z = 0).
const A: DVec3 = DVec3::new(5.0, 10.0, 15.0);
/// Lage nach dem Bearbeiten (ebenfalls über der Oberseite).
const B: DVec3 = DVec3::new(8.0, 4.0, 15.0);

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

/// Neue Skizze auf `plane`, geöffnet und mit leerem Verlauf.
fn open_new(s: &mut AppState, plane: StandardPlane) -> FeatureId {
    let id = s.add_sketch(SketchPlane::Standard(plane)).unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    id
}

/// Quader 10 × 20 × 5, eine Ebene 15 mm über XY mit einer fertigen Skizze (zwei Punkte bei `A`
/// und `B`) und „Punkt 1“ am ersten Skizzenpunkt.
struct Scene {
    s: AppState,
    point: FeatureId,
    source: FeatureId,
    ends: [PointId; 2],
}

fn scene() -> Scene {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 15.0,
            to: None,
        })
        .unwrap();
    let source = s.add_sketch(SketchPlane::OnPlane(plane)).unwrap();
    s.open_sketch(source).unwrap();
    let ends = {
        let sk = s.session_sketch_mut().unwrap().1;
        [
            sk.add_point(A.x, A.y).unwrap(),
            sk.add_point(B.x, B.y).unwrap(),
        ]
    };
    s.observe_sketch(false);
    s.close_sketch();
    let point = s
        .add_point(at_sketch_point(source, ends[0]), Formulas::default())
        .unwrap();
    assert_eq!(s.document.feature(point).unwrap().name, "Punkt 1");
    let at = s.document.point_pos(point).unwrap();
    assert!(near(at, A), "{at:?}");
    Scene {
        s,
        point,
        source,
        ends,
    }
}

fn at_sketch_point(sketch: FeatureId, point: PointId) -> PointDef {
    PointDef::AtPoint(PointRef::SketchPoint { sketch, point })
}

/// Der fertige Skizzenpunkt `p` der Skizze `sketch` in Weltlage.
fn finished_xyz(s: &AppState, sketch: FeatureId, p: PointId) -> DVec3 {
    let sk = s.document.sketch_of(sketch).expect("Skizze berechnet");
    let q = sk.point_xyz(p).unwrap();
    sk.frame().point(q.x, q.y, q.z)
}

fn target_point(t: CopyTarget) -> PointId {
    match t {
        CopyTarget::Point(p) => p,
        other => panic!("Ziel ist ein Punkt: {other:?}"),
    }
}

// ---- Klick in der Ansicht ---------------------------------------------------------------------------

struct View {
    ctx: egui::Context,
    s: AppState,
    time: f64,
}

impl View {
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let s = &mut self.s;
        let mut gesture = false;
        let out = self.ctx.run_ui(raw, |ui| {
            sketch_view::show_overlay(ui, SCREEN, s);
            gesture = ui.input(|i| i.pointer.any_down());
        });
        out.drop_without_applying_deltas();
        self.s.observe_sketch(gesture);
    }

    fn at3(&self, p: DVec3) -> Pos2 {
        let mut cam = *self.s.camera();
        cam.set_viewport(W, H);
        let map = Mapper {
            camera: cam,
            frame: *self.s.session_sketch().unwrap().frame(),
            rect: SCREEN,
        };
        map.to_screen3(p).expect("vor der Kamera")
    }

    fn click(&mut self, p: Pos2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn camera() -> OrbitCamera {
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(5.0, 10.0, 8.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(1.0, -0.6, 0.8), Vec3::Z);
    cam.set_viewport(W, H);
    cam
}

/// „3D-Geometrie einbeziehen“: Ein Klick auf den Konstruktionspunkt in der Ansicht legt einen
/// verknüpften Skizzenpunkt an seiner Lage an (ein Schritt).
#[test]
fn include_click_on_construction_point_adds_linked_point() {
    let Scene { mut s, point, .. } = scene();
    open_new(&mut s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::Include3d);
    }
    *s.camera_mut() = camera();
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    let n = v.s.sketch_history().unwrap().undo_len();
    v.click(v.at3(A));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(
        copies[0].source,
        CopySource::Include(IncludeRef::ConstructionPoint(point))
    );
    let p = target_point(copies[0].target);
    assert!(near(v.s.session_sketch().unwrap().point_xyz(p).unwrap(), A));
    assert_eq!(
        v.s.sketch_history().unwrap().undo_len(),
        n + 1,
        "ein Schritt"
    );
}

/// Der Treffer „Punkt“ der Ansicht wird zur Wahl „Konstruktionspunkt“ (vor Kurven früherer
/// Skizzen, die am selben Ort enden).
#[test]
fn include_pick_maps_point_hit() {
    let Scene { mut s, point, .. } = scene();
    open_new(&mut s, StandardPlane::XY);
    *s.camera_mut() = camera();
    let map = Mapper {
        camera: *s.camera(),
        frame: planora_math::Frame::WORLD,
        rect: SCREEN,
    };
    let at = map.to_screen3(A).unwrap();
    assert_eq!(
        sketch_view::include_pick(&s, &map, at, Some(Pick::Point(point))),
        Some(IncludePick::ConstructionPoint(point))
    );
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx
}

// ---- Auf Fläche projizieren ---------------------------------------------------------------------------

/// Die obere Fläche des Quaders (alle Ecken bei z = 5).
fn top_face(s: &AppState) -> planora_kernel::Id<planora_kernel::Face> {
    let solid = &s.bodies[0].solid;
    solid
        .faces
        .iter()
        .find(|(_, f)| {
            f.outer.half_edges.iter().all(|he| {
                let e = solid.edges.get(he.edge).unwrap();
                (solid.vertices.get(e.start).unwrap().point.z - 5.0).abs() < 1e-9
            })
        })
        .map(|(id, _)| id)
        .expect("Fläche oben")
}

fn project_dialog(s: &mut AppState) -> &mut spd::SurfaceProjectDialog {
    match s.surface_dialog.as_mut() {
        Some(SurfaceDialog::Project(d)) => d,
        other => panic!("Dialog „Auf Fläche projizieren“ erwartet: {other:?}"),
    }
}

/// „Auf Fläche projizieren“ mit dem Konstruktionspunkt im Feld „Kurven“: ein Skizzenpunkt auf
/// der Oberseite, senkrecht unter dem Punkt (nächster Punkt).
fn project_point(s: &mut AppState, point: FeatureId) -> CopyTarget {
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::ProjectToSurface);
    }
    spd::sync(s);
    let face = top_face(s);
    assert!(spd::deliver(s, IncludePick::Face(0, face)));
    project_dialog(s).focus = Field::Curves;
    assert!(
        spd::deliver(s, IncludePick::ConstructionPoint(point)),
        "{:?}",
        project_dialog(s).error()
    );
    assert_eq!(
        project_dialog(s).curves,
        vec![CurveSource::ConstructionPoint(point)]
    );
    let n = s.sketch_history().unwrap().undo_len();
    let mut d = match s.surface_dialog.take() {
        Some(SurfaceDialog::Project(d)) => d,
        _ => unreachable!(),
    };
    assert_eq!(d.ok(s).unwrap(), 1);
    s.observe_sketch(false);
    assert_eq!(s.sketch_history().unwrap().undo_len(), n + 1, "ein Schritt");
    let copy = s
        .sketch_draft
        .as_ref()
        .unwrap()
        .copies
        .last()
        .unwrap()
        .clone();
    assert!(matches!(copy.source, CopySource::OnSurface(_)));
    copy.target
}

#[test]
fn project_to_surface_takes_construction_point() {
    let Scene { mut s, point, .. } = scene();
    open_new(&mut s, StandardPlane::XY);
    let t = project_point(&mut s, point);
    let p = target_point(t);
    let at = s.session_sketch().unwrap().point_xyz(p).unwrap();
    assert!(near(at, DVec3::new(A.x, A.y, 5.0)), "{at:?}");
}

/// Der Drehprofil-Dialog nimmt keine Konstruktionspunkte (sein Feld „Auswahl“ will Körper,
/// Kanten oder Kurven).
#[test]
fn spun_profile_refuses_construction_point() {
    let Scene { mut s, point, .. } = scene();
    open_new(&mut s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::SpunProfile);
    }
    spd::sync(&mut s);
    assert!(!spd::deliver(&mut s, IncludePick::ConstructionPoint(point)));
    let filter = planora_app::spun_profile_dialog::pick_filter(&s);
    assert!(!filter.points, "die Ansicht trifft keine Punkte");
}

// ---- Bearbeiten, Löschen, Neu verknüpfen -------------------------------------------------------------

/// Skizze 2 mit dem einbezogenen und dem auf die Fläche projizierten Punkt, geschlossen.
fn sketch_with_both(sc: &mut Scene) -> (FeatureId, PointId, PointId) {
    let s = &mut sc.s;
    let sketch = open_new(s, StandardPlane::XY);
    s.include_into_sketch(IncludePick::ConstructionPoint(sc.point))
        .unwrap();
    s.observe_sketch(false);
    let included = target_point(s.sketch_draft.as_ref().unwrap().copies[0].target);
    let projected = target_point(project_point(s, sc.point));
    s.close_sketch();
    (sketch, included, projected)
}

#[test]
fn editing_the_point_moves_include_and_projection() {
    let mut sc = scene();
    let (sketch, included, projected) = sketch_with_both(&mut sc);
    assert!(near(finished_xyz(&sc.s, sketch, included), A));
    let def = at_sketch_point(sc.source, sc.ends[1]);
    sc.s.update_point(sc.point, def, Formulas::default())
        .unwrap();
    assert!(near(sc.s.document.point_pos(sc.point).unwrap(), B));
    assert!(near(finished_xyz(&sc.s, sketch, included), B));
    assert!(near(
        finished_xyz(&sc.s, sketch, projected),
        DVec3::new(B.x, B.y, 5.0)
    ));
    let f = sc.s.document.feature(sketch).unwrap();
    assert!(f.lost_projections().is_empty());
}

#[test]
fn deleting_the_point_keeps_sketch_with_warning_and_lost_rows() {
    let mut sc = scene();
    let (sketch, included, projected) = sketch_with_both(&mut sc);
    sc.s.delete_feature(sc.point).unwrap();
    assert!(sc.s.document.feature(sc.point).is_none());
    let f = sc.s.document.feature(sketch).expect("die Skizze bleibt");
    assert!(matches!(f.kind, FeatureKind::Sketch(_)));
    assert!(f.warning().is_some(), "Warnung am Feature");
    let lost = f.lost_projections().to_vec();
    assert!(lost.contains(&CopyTarget::Point(included)), "{lost:?}");
    assert!(lost.contains(&CopyTarget::Point(projected)), "{lost:?}");
    // Die Punkte bleiben an der letzten Lage stehen.
    assert!(near(finished_xyz(&sc.s, sketch, included), A));
    // Der Dialog zeigt die Zeilen mit Namen; die einbezogene lässt sich neu wählen.
    let rows = LostProjectionsDialog::new(sketch).rows(&sc.s);
    assert_eq!(rows.len(), 2, "{rows:?}");
    let row = rows
        .iter()
        .find(|r| r.target == CopyTarget::Point(included))
        .unwrap();
    assert!(row.name.starts_with("Punkt "), "{}", row.name);
    assert!(row.relinkable, "Konstruktionspunkt neu wählbar");
    let other = rows
        .iter()
        .find(|r| r.target == CopyTarget::Point(projected))
        .unwrap();
    assert!(
        !other.relinkable,
        "„Auf Fläche projizieren“ bleibt gesperrt"
    );
}

#[test]
fn relink_lost_include_to_other_construction_point() {
    let mut sc = scene();
    // „Punkt 2“ bei B, vor der Skizze.
    let second =
        sc.s.add_point(at_sketch_point(sc.source, sc.ends[1]), Formulas::default())
            .unwrap();
    let (sketch, included, _) = sketch_with_both(&mut sc);
    sc.s.delete_feature(sc.point).unwrap();
    // „Punkt 3“ hinter der Skizze ist kein erlaubter Bezug: nichts geändert, die Wahl bleibt.
    let later =
        sc.s.add_point(at_sketch_point(sc.source, sc.ends[1]), Formulas::default())
            .unwrap();
    assert!(sc.s.document.index_of(later) > sc.s.document.index_of(sketch));
    sc.s.start_relink(sketch, CopyTarget::Point(included))
        .unwrap();
    let n = sc.s.sketch_history().unwrap().undo_len();
    assert!(
        sc.s.relink_include_pick(IncludePick::ConstructionPoint(later))
            .is_err()
    );
    assert!(sc.s.sketch_session.as_ref().unwrap().relink.is_some());
    // „Punkt 2“ passt: ein Schritt, der Punkt folgt.
    sc.s.relink_include_pick(IncludePick::ConstructionPoint(second))
        .unwrap();
    sc.s.observe_sketch(false);
    assert_eq!(sc.s.sketch_history().unwrap().undo_len(), n + 1);
    let draft = sc.s.sketch_draft.as_ref().unwrap();
    let copy = draft
        .copies
        .iter()
        .find(|c| c.target == CopyTarget::Point(included))
        .unwrap();
    assert_eq!(
        copy.source,
        CopySource::Include(IncludeRef::ConstructionPoint(second))
    );
    let sk = sc.s.session_sketch().unwrap();
    assert!(near(sk.point_xyz(included).unwrap(), B));
}
