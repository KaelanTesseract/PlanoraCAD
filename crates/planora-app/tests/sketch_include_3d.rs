//! Skizzen 10, Task 16: Werkzeug „3D-Geometrie einbeziehen“ (Spec 5, A4), Fang an Körperecken
//! (A7) und Projizieren/Schneiden mit Kurven fertiger 3D-Skizzen (Spec 3). Bei 1920 × 1080.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::Vec3;
use planora_app::keymap::Action;
use planora_app::sketch_kinds::ToolKind;
use planora_app::sketch_state::{Tool, TriadPlane};
use planora_app::sketch_view::{self, Mapper};
use planora_app::state::{AppState, IncludePick, ProjectTarget, StandardPlane};
use planora_app::{fonts, theme};
use planora_feature::{
    CopySource, CopyTarget, FeatureId, FeatureKind, IncludeRef, PlaneId, SketchFeature, SketchPlane,
};
use planora_math::DVec3;
use planora_render::OrbitCamera;
use planora_sketch::constraint::ConstraintKind;
use planora_sketch::model::{CurveId, CurveKind, PointId, Sketch};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(W, H),
};

// ---- Hilfen ---------------------------------------------------------------------------------------

/// Quader 10 × 20 × 5 und eine offene Skizze auf XY (ohne Haken „3D-Skizze“).
fn box_and_sketch() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    open_new(&mut s, StandardPlane::XY);
    s
}

/// Neue Skizze auf `plane`, geöffnet und mit leerem Verlauf.
fn open_new(s: &mut AppState, plane: StandardPlane) -> FeatureId {
    let id = s.add_sketch(SketchPlane::Standard(plane)).unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    id
}

fn draft(s: &AppState) -> &SketchFeature {
    s.sketch_draft.as_ref().unwrap()
}

fn sk(s: &AppState) -> &Sketch {
    s.session_sketch().unwrap()
}

fn undo_len(s: &AppState) -> usize {
    s.sketch_history().unwrap().undo_len()
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

/// Eine Kante oben auf dem Quader (beide Enden bei z = 5), als Index des Körpers und Kante.
fn top_edge(s: &AppState) -> planora_kernel::Id<planora_kernel::Edge> {
    let solid = &s.bodies[0].solid;
    solid
        .edges
        .iter()
        .find(|(_, e)| {
            let a = solid.vertices.get(e.start).unwrap().point;
            let b = solid.vertices.get(e.end).unwrap().point;
            (a.z - 5.0).abs() < 1e-9 && (b.z - 5.0).abs() < 1e-9
        })
        .map(|(id, _)| id)
        .expect("Kante oben")
}

/// Die obere Fläche des Quaders (Normale +Z bei z = 5).
fn top_face(s: &AppState) -> planora_kernel::Id<planora_kernel::Face> {
    let solid = &s.bodies[0].solid;
    solid
        .faces
        .iter()
        .find(|(_, f)| {
            f.outer.half_edges.iter().all(|he| {
                let e = solid.edges.get(he.edge).unwrap();
                let a = solid.vertices.get(e.start).unwrap().point;
                (a.z - 5.0).abs() < 1e-9
            })
        })
        .map(|(id, _)| id)
        .expect("Fläche oben")
}

fn lines(sk: &Sketch) -> Vec<(CurveId, PointId, PointId)> {
    sk.curves()
        .filter_map(|(c, d)| match d.kind {
            CurveKind::Line { a, b } => Some((c, a, b)),
            _ => None,
        })
        .collect()
}

/// Eine fertige 3D-Skizze auf XY mit einer Linie von `a` nach `b` (Skizzenkoordinaten = Welt);
/// liefert Skizze und Linie. Die Skizze wird geschlossen und berechnet.
fn finished_3d_line(s: &mut AppState, a: DVec3, b: DVec3) -> (FeatureId, CurveId) {
    let id = open_new(s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.place_point_3d(sk, a, None).unwrap();
        se.place_point_3d(sk, b, None).unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    s.observe_sketch(false);
    let c = lines(sk(s))[0].0;
    s.close_sketch();
    (id, c)
}

// ---- Einbeziehen ----------------------------------------------------------------------------------

#[test]
fn include_box_edge_gives_purple_3d_line() {
    let mut s = box_and_sketch();
    let e = top_edge(&s);
    s.include_into_sketch(IncludePick::Edge(0, e)).unwrap();
    s.observe_sketch(false);
    let solid = s.bodies[0].solid.clone();
    let edge = solid.edges.get(e).unwrap();
    let (a0, b0) = (
        solid.vertices.get(edge.start).unwrap().point,
        solid.vertices.get(edge.end).unwrap().point,
    );
    let ls = lines(sk(&s));
    assert_eq!(ls.len(), 1);
    let (c, a, b) = ls[0];
    let sk = sk(&s);
    assert!(sk.is_3d_curve(c), "die Kante liegt über der Ebene");
    let (pa, pb) = (sk.point_xyz(a).unwrap(), sk.point_xyz(b).unwrap());
    assert!(
        (near(pa, a0) && near(pb, b0)) || (near(pa, b0) && near(pb, a0)),
        "Raumlage {pa} {pb}"
    );
    // Verknüpft mit der Kante (A4) und lila wie eine Projektion.
    let copies = &draft(&s).copies;
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].target, CopyTarget::Curve(c));
    assert!(matches!(
        copies[0].source,
        CopySource::Include(IncludeRef::Edge(_))
    ));
    let col = theme::sketch_colors(s.dark);
    assert_eq!(sketch_view::curve_color(&s, c), col.projected);
    assert_eq!(sketch_view::point_color(&s, a), col.projected);
    // Der Schritt heißt wie der Befehl.
    assert_eq!(
        s.sketch_undo_label().as_deref(),
        Some("3D-Geometrie einbeziehen")
    );
}

#[test]
fn include_face_gives_boundary() {
    let mut s = box_and_sketch();
    let f = top_face(&s);
    s.include_into_sketch(IncludePick::Face(0, f)).unwrap();
    s.observe_sketch(false);
    let ls = lines(sk(&s));
    assert_eq!(ls.len(), 4, "vier Randkanten");
    for &(c, a, b) in &ls {
        assert!(sk(&s).is_3d_curve(c));
        assert!((sk(&s).point_xyz(a).unwrap().z - 5.0).abs() < 1e-9);
        assert!((sk(&s).point_xyz(b).unwrap().z - 5.0).abs() < 1e-9);
    }
    // Eine Gruppe: dieselbe Herkunft, Stücke 0 … 3 von 4.
    let copies = &draft(&s).copies;
    assert_eq!(copies.len(), 4);
    let mut pieces: Vec<u32> = copies.iter().map(|c| c.piece).collect();
    pieces.sort_unstable();
    assert_eq!(pieces, vec![0, 1, 2, 3]);
    assert!(copies.iter().all(|c| c.of == 4));
    assert!(copies.iter().all(|c| c.source == copies[0].source));
    assert!(matches!(
        copies[0].source,
        CopySource::Include(IncludeRef::FaceBoundary(_))
    ));
}

#[test]
fn include_plane_gives_four_lines() {
    let mut s = box_and_sketch();
    s.include_into_sketch(IncludePick::Plane(PlaneId::Standard(StandardPlane::XZ)))
        .unwrap();
    s.observe_sketch(false);
    let ls = lines(sk(&s));
    assert_eq!(ls.len(), 4);
    // Grundebene: 2,5…20 (Messung M-B3).
    let h = 8.75;
    for &(_, a, b) in &ls {
        let (pa, pb) = (sk(&s).point_xyz(a).unwrap(), sk(&s).point_xyz(b).unwrap());
        assert!(pa.y.abs() < 1e-9 && pb.y.abs() < 1e-9, "in der Ebene XZ");
        assert!((pa.distance(pb) - 2.0 * h).abs() < 1e-6);
    }
    assert!(
        draft(&s)
            .copies
            .iter()
            .all(|c| c.of == 4 && matches!(c.source, CopySource::Include(IncludeRef::Plane(_))))
    );
    // Beenden und neu berechnen: Die Gruppe passt (keine Warnung), die Lage bleibt.
    let id = s.open_sketch_id().unwrap();
    s.close_sketch();
    let f = s.document.feature(id).unwrap();
    assert_eq!(
        f.status,
        planora_feature::FeatureStatus::Ok,
        "{:?}",
        f.status
    );
}

#[test]
fn include_sketch_curve_from_earlier_sketch() {
    let mut s = AppState::new();
    let (a, b) = (DVec3::new(0.0, 10.0, 0.0), DVec3::new(0.0, 10.0, 20.0));
    let (first, c) = finished_3d_line(&mut s, a, b);
    open_new(&mut s, StandardPlane::XZ);
    s.include_into_sketch(IncludePick::SketchCurve {
        sketch: first,
        curve: c,
    })
    .unwrap();
    s.observe_sketch(false);
    let ls = lines(sk(&s));
    assert_eq!(ls.len(), 1);
    let frame = *sk(&s).frame();
    let world = |p: PointId| {
        let q = sk(&s).point_xyz(p).unwrap();
        frame.point(q.x, q.y, q.z)
    };
    let (pa, pb) = (world(ls[0].1), world(ls[0].2));
    assert!(
        (near(pa, a) && near(pb, b)) || (near(pa, b) && near(pb, a)),
        "{pa} {pb}"
    );
    assert!(matches!(
        draft(&s).copies[0].source,
        CopySource::Include(IncludeRef::SketchCurve { .. })
    ));
    // Eine Skizze nach der aktiven ist keine Quelle (Spec 10).
    let me = s.open_sketch_id().unwrap();
    s.close_sketch();
    let later = open_new(&mut s, StandardPlane::XY);
    s.close_sketch();
    s.open_sketch(me).unwrap();
    s.observe_sketch(false);
    let n = sk(&s).curves().count();
    assert!(
        s.include_into_sketch(IncludePick::SketchCurve {
            sketch: later,
            curve: c,
        })
        .is_err()
    );
    assert!(
        s.include_into_sketch(IncludePick::SketchCurve {
            sketch: me,
            curve: c
        })
        .is_err(),
        "nicht aus sich selbst"
    );
    assert_eq!(sk(&s).curves().count(), n);
}

#[test]
fn include_works_without_three_d_flag() {
    let mut s = box_and_sketch();
    assert!(!sk(&s).three_d);
    s.include_into_sketch(IncludePick::Edge(0, top_edge(&s)))
        .unwrap();
    let c = lines(sk(&s))[0].0;
    assert!(sk(&s).is_3d_curve(c), "trotzdem 3D");
    assert!(!sk(&s).three_d, "der Haken bleibt aus");
    // Ecke, Ursprung und Achse gehen ebenso.
    let solid = s.bodies[0].solid.clone();
    let (edge, e) = solid.edges.iter().next().unwrap();
    s.include_into_sketch(IncludePick::Vertex {
        body: 0,
        edge,
        end: false,
    })
    .unwrap();
    let corner = solid.vertices.get(e.start).unwrap().point;
    let copy = draft(&s).copies.last().unwrap().clone();
    let CopyTarget::Point(p) = copy.target else {
        panic!("Ecke wird ein Punkt: {copy:?}");
    };
    assert!(near(sk(&s).point_xyz(p).unwrap(), corner));
    s.include_into_sketch(IncludePick::Origin).unwrap();
    s.include_into_sketch(IncludePick::Axis(planora_feature::AxisId::Z))
        .unwrap();
    assert_eq!(draft(&s).copies.len(), 4);
    // Eine Kennung ohne Konstruktionspunkt: Meldung, nichts entsteht.
    assert!(
        s.include_into_sketch(IncludePick::ConstructionPoint(FeatureId(999)))
            .is_err()
    );
    assert_eq!(draft(&s).copies.len(), 4);
}

/// Ein Konstruktionspunkt vor der Skizze wird ein fester Punkt an seiner Lage (TP 7 E2); einer
/// hinter der Skizze ist kein erlaubter Bezug.
#[test]
fn include_construction_point() {
    use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
    use planora_feature::points::{PointDef, PointFeature};
    let mut s = AppState::new();
    // Der Punkt liegt abseits des Ursprungs und der Skizzenebene (eine Lage 0 als Rückfall fiele
    // sonst nicht auf): ein Skizzenpunkt auf einer Ebene 6 mm über XY.
    let at = DVec3::new(3.0, -4.0, 6.0);
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: at.z,
            to: None,
        })
        .unwrap();
    let source = s.add_sketch(SketchPlane::OnPlane(plane)).unwrap();
    s.open_sketch(source).unwrap();
    let start = s
        .session_sketch_mut()
        .unwrap()
        .1
        .add_point(at.x, at.y)
        .unwrap();
    s.observe_sketch(false);
    s.close_sketch();
    let point = || {
        FeatureKind::Point(PointFeature {
            def: PointDef::AtPoint(PointRef::SketchPoint {
                sketch: source,
                point: start,
            }),
        })
    };
    let before = s.document.add_feature("Punkt 1", point()).unwrap();
    s.refresh();
    assert!(near(s.document.point_pos(before).unwrap(), at));
    let sketch = open_new(&mut s, StandardPlane::XY);
    s.include_into_sketch(IncludePick::ConstructionPoint(before))
        .unwrap();
    let copy = draft(&s).copies.last().unwrap().clone();
    assert_eq!(
        copy.source,
        CopySource::Include(IncludeRef::ConstructionPoint(before))
    );
    let CopyTarget::Point(p) = copy.target else {
        panic!("Punkt wird ein Punkt: {copy:?}");
    };
    assert!(near(sk(&s).point_xyz(p).unwrap(), at));
    // Ein Punkt hinter der Skizze: Meldung, nichts entsteht.
    let after = s.document.add_feature("Punkt 2", point()).unwrap();
    assert!(s.document.index_of(after) > s.document.index_of(sketch));
    assert!(
        s.include_into_sketch(IncludePick::ConstructionPoint(after))
            .is_err()
    );
    assert_eq!(draft(&s).copies.len(), 1);
}

#[test]
fn one_include_click_one_undo_step() {
    let mut s = box_and_sketch();
    let n = undo_len(&s);
    s.include_into_sketch(IncludePick::Face(0, top_face(&s)))
        .unwrap();
    s.observe_sketch(false);
    assert_eq!(undo_len(&s), n + 1, "vier Kurven, ein Schritt");
    assert!(s.undo_sketch());
    assert_eq!(sk(&s).curves().count(), 0);
    assert!(draft(&s).copies.is_empty());
}

#[test]
fn include_kind_in_flyout_without_key() {
    assert_eq!(
        ToolKind::of(Tool::ProjectEdge),
        // Task 19 bewusst angepasst: dahinter „Auf Fläche projizieren“ und „Schnittkurve“.
        &[
            ToolKind::Project,
            ToolKind::Intersect,
            ToolKind::Silhouette,
            ToolKind::Include3d,
            ToolKind::ProjectToSurface,
            ToolKind::IntersectionCurve,
            ToolKind::SpunProfile,
            // Skizzen 11b, Task 16: bewusst angepasst, „Isoparametrische Kurve“ steht dahinter.
            ToolKind::Isoparametric,
        ]
    );
    assert_eq!(ToolKind::Include3d.tool(), Tool::ProjectEdge);
    assert_eq!(ToolKind::Include3d.action(), Action::SketchInclude3d);
    assert!(Action::SketchInclude3d.default_bindings().is_empty());
    assert_eq!(ToolKind::Include3d.label(), "3D-Geometrie einbeziehen");
    let en = planora_i18n::with_lang(&planora_i18n::english(), || ToolKind::Include3d.label());
    assert_eq!(en, "Include 3D Geometry");
}

// ---- Projizieren und Schneiden mit 3D-Skizzenkurven ------------------------------------------------

#[test]
fn project_from_3d_sketch_into_other_sketch() {
    let mut s = AppState::new();
    // Linie schräg im Raum; in die Ebene XZ geworfen bleibt (x, z).
    let (a, b) = (DVec3::new(2.0, 10.0, 3.0), DVec3::new(12.0, 4.0, 20.0));
    let (first, c) = finished_3d_line(&mut s, a, b);
    open_new(&mut s, StandardPlane::XZ);
    let n = undo_len(&s);
    let added = s
        .project_into_sketch(ProjectTarget::SketchCurve(first, c), true)
        .unwrap();
    s.observe_sketch(false);
    assert_eq!(added, 1);
    assert_eq!(undo_len(&s), n + 1);
    let ls = lines(sk(&s));
    assert_eq!(ls.len(), 1);
    assert!(!sk(&s).is_3d_curve(ls[0].0), "projiziert: in der Ebene");
    let frame = *sk(&s).frame();
    let world = |p: PointId| {
        let q = sk(&s).point_xyz(p).unwrap();
        frame.point(q.x, q.y, q.z)
    };
    let flat = |p: DVec3| DVec3::new(p.x, 0.0, p.z);
    let (pa, pb) = (world(ls[0].1), world(ls[0].2));
    assert!(
        (near(pa, flat(a)) && near(pb, flat(b))) || (near(pa, flat(b)) && near(pb, flat(a))),
        "{pa} {pb}"
    );
    assert_eq!(
        draft(&s).copies[0].source,
        CopySource::SketchCurve {
            sketch: first,
            curve: c
        }
    );
}

#[test]
fn intersect_3d_sketch_curve_with_plane_gives_points() {
    let mut s = AppState::new();
    // Senkrecht durch die Ebene XZ (y = 0): ein Schnittpunkt bei (4, 0, 6).
    let (a, b) = (DVec3::new(4.0, -10.0, 6.0), DVec3::new(4.0, 10.0, 6.0));
    let (first, c) = finished_3d_line(&mut s, a, b);
    open_new(&mut s, StandardPlane::XZ);
    let n = undo_len(&s);
    let added = s
        .intersect_into_sketch(ProjectTarget::SketchCurve(first, c))
        .unwrap();
    s.observe_sketch(false);
    assert_eq!(added, 1);
    assert_eq!(undo_len(&s), n + 1);
    let copies = draft(&s).copies.clone();
    assert_eq!(copies.len(), 1);
    let CopyTarget::Point(p) = copies[0].target else {
        panic!("Schnitt ergibt Punkte: {copies:?}");
    };
    let frame = *sk(&s).frame();
    let q = sk(&s).point_xyz(p).unwrap();
    assert!(near(frame.point(q.x, q.y, q.z), DVec3::new(4.0, 0.0, 6.0)));
    assert_eq!(
        copies[0].source,
        CopySource::SketchCurve {
            sketch: first,
            curve: c
        }
    );
    // Eine Kurve in der Ebene schneidet nicht: Meldung, nichts entsteht.
    let (flat_sketch, flat) = {
        s.close_sketch();
        finished_3d_line(
            &mut s,
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 10.0),
        )
    };
    open_new(&mut s, StandardPlane::XZ);
    assert!(
        s.intersect_into_sketch(ProjectTarget::SketchCurve(flat_sketch, flat))
            .is_err()
    );
    assert!(draft(&s).copies.is_empty());
}

// ---- Fang an Körperecken (A7) ------------------------------------------------------------------------

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx
}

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

#[test]
fn snap_to_body_vertex_includes_point_with_coincident() {
    let mut s = box_and_sketch();
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.triad.active = TriadPlane::Yz;
    }
    s.observe_sketch(false);
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(5.0, 10.0, 2.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(1.0, -0.6, 0.8), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    // Die Ecke oben, die am weitesten vom Ursprung liegt (nicht unter der Triade).
    let solid = v.s.bodies[0].solid.clone();
    let corner = solid
        .vertices
        .iter()
        .map(|(_, p)| p.point)
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap();
    assert!((corner.z - 5.0).abs() < 1e-9);
    let n = v.s.sketch_history().unwrap().undo_len();
    v.click(v.at3(corner));
    // Der erste Klick wartet noch, auch mit der eingezogenen Ecke.
    assert_eq!(v.s.sketch_history().unwrap().undo_len(), n);
    v.click(v.at3(DVec3::new(0.0, 4.0, 12.0)));
    assert_eq!(
        v.s.sketch_history().unwrap().undo_len(),
        n + 1,
        "Linie und Ecke: ein Schritt"
    );
    let sk = v.s.session_sketch().unwrap().clone();
    let ls = lines(&sk);
    assert_eq!(ls.len(), 1);
    let start = [ls[0].1, ls[0].2]
        .into_iter()
        .find(|&p| near(sk.point_xyz(p).unwrap(), corner))
        .expect("die Linie beginnt an der Ecke");
    // Ein eingezogener, verknüpfter Punkt an der Ecke, „Deckungsgleich“ mit dem Linienanfang.
    let copies = &v.s.sketch_draft.as_ref().unwrap().copies;
    assert_eq!(copies.len(), 1, "{copies:?}");
    let CopyTarget::Point(q) = copies[0].target else {
        panic!("Ziel ist ein Punkt");
    };
    assert_ne!(q, start);
    assert!(matches!(
        copies[0].source,
        CopySource::Include(IncludeRef::Vertex(_))
    ));
    assert!(near(sk.point_xyz(q).unwrap(), corner));
    assert!(sk.constraints().any(|(_, c)| matches!(
        c.kind,
        ConstraintKind::Coincident(a, b) if (a == q && b == start) || (a == start && b == q)
    )));
    assert_eq!(
        sketch_view::point_color(&v.s, q),
        theme::sketch_colors(v.s.dark).projected
    );
    // Rückgängig nimmt alles auf einmal.
    v.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    v.frame(vec![]);
    assert!(v.s.undo_sketch());
    assert_eq!(v.s.session_sketch().unwrap().points().count(), 0);
    assert!(v.s.sketch_draft.as_ref().unwrap().copies.is_empty());
}

#[test]
fn esc_after_vertex_snap_leaves_nothing() {
    let mut s = box_and_sketch();
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.triad.active = TriadPlane::Yz;
    }
    s.observe_sketch(false);
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(5.0, 10.0, 2.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(1.0, -0.6, 0.8), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    let solid = v.s.bodies[0].solid.clone();
    let corner = solid
        .vertices
        .iter()
        .map(|(_, p)| p.point)
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap();
    let n = v.s.sketch_history().unwrap().undo_len();
    v.click(v.at3(corner));
    assert_eq!(v.s.session_sketch().unwrap().points().count(), 2);
    v.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    v.frame(vec![]);
    assert_eq!(v.s.session_sketch().unwrap().points().count(), 0);
    assert!(v.s.sketch_draft.as_ref().unwrap().copies.is_empty());
    assert_eq!(v.s.sketch_history().unwrap().undo_len(), n);
}

#[test]
fn include_click_in_view_takes_edge_and_earlier_sketch_curve() {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    // Eine fertige 3D-Skizze neben dem Quader.
    let (a, b) = (DVec3::new(-20.0, 0.0, 0.0), DVec3::new(-20.0, 0.0, 15.0));
    let (first, c) = finished_3d_line(&mut s, a, b);
    open_new(&mut s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::Include3d);
        assert_eq!(se.tool, Tool::ProjectEdge);
    }
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(0.0, 10.0, 2.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(1.0, -0.6, 0.8), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    // Mitte einer oberen Kante des Quaders.
    let e = top_edge(&v.s);
    let solid = v.s.bodies[0].solid.clone();
    let edge = solid.edges.get(e).unwrap();
    let mid = edge.curve.point(0.5 * (edge.t0 + edge.t1));
    v.click(v.at3(mid));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(matches!(
        copies[0].source,
        CopySource::Include(IncludeRef::Edge(_))
    ));
    // Mitte der Linie der früheren Skizze.
    v.click(v.at3((a + b) * 0.5));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 2, "{copies:?}");
    assert_eq!(
        copies[1].source,
        CopySource::Include(IncludeRef::SketchCurve {
            sketch: first,
            curve: c
        })
    );
}

// ---- Fix-Runde 1: Ebene wie das angezeigte Rechteck ---------------------------------------------

/// Die Ecken der vier eingezogenen Randlinien in Weltlage (Skizze `sk`).
fn ring_world(sk: &Sketch) -> Vec<DVec3> {
    let frame = *sk.frame();
    lines(sk)
        .iter()
        .flat_map(|&(_, a, b)| [a, b])
        .map(|p| {
            let q = sk.point_xyz(p).unwrap();
            frame.point(q.x, q.y, q.z)
        })
        .collect()
}

#[test]
fn include_plane_on_cylinder_face_matches_shown_rectangle() {
    use planora_feature::FaceRef;
    use planora_feature::planes::{PlaneBase, PlaneDef};
    let mut s = AppState::new();
    s.create_cylinder(40.0, 10.0).unwrap();
    let solid = s.bodies[0].solid.clone();
    let (fid, _) = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, planora_kernel::Surface::Cylinder { .. }))
        .unwrap();
    let face = FaceRef::from_face(&solid, fid, &planora_math::Tolerance::default()).unwrap();
    let plane = s
        .add_plane(PlaneDef::Tangent {
            face,
            base: PlaneBase::Standard(StandardPlane::XZ),
            angle: 0.0,
        })
        .unwrap();
    let rect = s.plane_rect(plane).expect("gezeichnete Ebene");
    let id = open_new(&mut s, StandardPlane::XY);
    s.include_into_sketch(IncludePick::Plane(PlaneId::Feature(plane)))
        .unwrap();
    s.observe_sketch(false);
    let ring = ring_world(sk(&s));
    assert_eq!(ring.len(), 8);
    let center = ring.iter().copied().sum::<DVec3>() / 8.0;
    // Mitte wie die Anzeige (Mitte der Zylinderfläche in die Ebene gelegt), nicht der Fußpunkt
    // des Ursprungs.
    assert!(
        center.distance(rect.frame.origin) < 0.05,
        "{center} gegen {}",
        rect.frame.origin
    );
    // Größe wie die Anzeige: Die Randlinien umschließen den Zylinder.
    let reach = |d: DVec3| {
        let along = |p: &DVec3| (*p - center).dot(d).abs();
        let drawn = ring.iter().map(along).fold(0.0, f64::max);
        let body = s.bodies[0].mesh.positions.iter().map(along);
        (drawn, body.fold(0.0, f64::max))
    };
    for (d, half) in [(rect.frame.x, rect.half.x), (rect.frame.y, rect.half.y)] {
        let (drawn, body) = reach(d);
        assert!((drawn - half).abs() < 1e-6, "{drawn} gegen {half}");
        assert!(body < drawn);
    }
    // Neuberechnung: dieselbe Lage, keine Warnung.
    s.close_sketch();
    let f = s.document.feature(id).unwrap();
    assert_eq!(
        f.status,
        planora_feature::FeatureStatus::Ok,
        "{:?}",
        f.status
    );
    let again = ring_world(s.document.sketch_of(id).unwrap());
    for (a, b) in ring.iter().zip(&again) {
        assert!(a.distance(*b) < 1e-9, "{a} gegen {b}");
    }
}

#[test]
fn include_plane_size_ignores_the_bodies() {
    let mut s = AppState::new();
    s.create_sphere(40.0).unwrap();
    open_new(&mut s, StandardPlane::XY);
    s.include_into_sketch(IncludePick::Plane(PlaneId::Standard(StandardPlane::XY)))
        .unwrap();
    // Die Grundebene bleibt 2,5…20, wie groß der Körper auch ist (Messung M-B3).
    for p in ring_world(sk(&s)) {
        for c in [p.x, p.y] {
            assert!((c - 2.5).abs() < 1e-9 || (c - 20.0).abs() < 1e-9, "{p}");
        }
    }
}

/// Gesamtprüfung (I1-App): Blick parallel zur Skizzenebene. Über dem Horizont trifft der
/// Sehstrahl die Skizzenebene nicht; der Klick auf die obere Kante bezieht sie trotzdem ein.
#[test]
fn include_click_where_the_ray_misses_the_sketch_plane() {
    let mut s = box_and_sketch();
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::Include3d);
        assert_eq!(se.tool, Tool::ProjectEdge);
    }
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(5.0, 10.0, 2.5),
        120.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(-1.0, 0.0, 0.0), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    // Mitte der oberen Kante auf der Seite der Kamera (x = 0, z = 5).
    let mid = DVec3::new(0.0, 10.0, 5.0);
    let p = v.at3(mid);
    let frame = *v.s.session_sketch().unwrap().frame();
    assert_eq!(
        sketch_view::screen_to_sketch(
            &cam,
            &frame,
            glam::Vec2::new(W, H),
            glam::Vec2::new(p.x, p.y)
        ),
        None,
        "der Strahl soll die Skizzenebene verfehlen"
    );
    v.click(p);
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(matches!(
        copies[0].source,
        CopySource::Include(IncludeRef::Edge(_))
    ));
}

// ---- Skizzen 11b, Korrektur K2b (Handtest 2): Achse auf der ganzen sichtbaren Länge -----------

#[test]
fn origin_axis_pickable_along_drawn_length() {
    // Die Kamera steht weit weg: Die Ansicht zeichnet die z-Achse viel länger als das Stück, das
    // das Einbeziehen anlegt (die feste Fusion-Strecke bis 22,5 mm). Ein Klick weit oben auf der
    // gezeichneten Achse trifft sie trotzdem.
    let mut s = box_and_sketch();
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::ZERO,
        400.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(0.3, -1.0, 0.2), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let map = Mapper {
        camera: *s.camera(),
        frame: planora_math::Frame::WORLD,
        rect: SCREEN,
    };
    let (_, reach) = planora_feature::axes::ORIGIN_AXIS_SPAN_MM;
    assert!(reach < 30.0, "{reach}");
    let far = DVec3::new(0.0, 0.0, 120.0);
    let p = map.to_screen3(far).expect("im Bild");
    assert!(SCREEN.contains(p), "{p:?}");
    let pick = sketch_view::include_pick(&s, &map, p, None);
    assert!(
        matches!(pick, Some(IncludePick::Axis(planora_feature::AxisId::Z))),
        "{pick:?}"
    );
    // Unterhalb des Ursprungs zeichnet die Ansicht die z-Achse nicht: dort weit weg kein Treffer.
    let below = map.to_screen3(DVec3::new(0.0, 0.0, -120.0)).unwrap();
    let pick = sketch_view::include_pick(&s, &map, below, None);
    assert!(
        !matches!(pick, Some(IncludePick::Axis(planora_feature::AxisId::Z))),
        "{pick:?}"
    );
}

// ---- TP 7 Nachtrag: Konstruktionsachse als Quelle ---------------------------------------------

/// Eine Konstruktionsachse vor der Skizze wird eine Linie auf ihrer Strecke, in einem
/// Rückgängig-Schritt; eine hinter der Skizze ist kein erlaubter Bezug.
#[test]
fn include_pick_on_a_construction_axis_includes_it() {
    use planora_feature::axes::{AxisDef, AxisFeature, display_segment};
    use planora_feature::planes::PlaneBase;
    let axis = || {
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPlanes(
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::YZ),
            ),
        })
    };
    let mut s = AppState::new();
    let a = s.document.add_feature("Achse 1", axis()).unwrap();
    s.refresh();
    let line = s.document.axis_line(a).unwrap();
    let (want0, want1) = display_segment(&line, 1.0);
    open_new(&mut s, StandardPlane::XY);
    let n = undo_len(&s);
    s.include_into_sketch(IncludePick::ConstructionAxis(a))
        .unwrap();
    s.observe_sketch(false);
    assert_eq!(undo_len(&s), n + 1, "ein Schritt");
    assert_eq!(draft(&s).copies.len(), 1);
    let copy = draft(&s).copies[0].clone();
    assert_eq!(
        copy.source,
        CopySource::Include(IncludeRef::ConstructionAxis(a))
    );
    let CopyTarget::Curve(c) = copy.target else {
        panic!("Achse wird eine Linie: {copy:?}");
    };
    let (_, p0, p1) = lines(sk(&s)).into_iter().find(|l| l.0 == c).unwrap();
    let (p0, p1) = (sk(&s).point_xyz(p0).unwrap(), sk(&s).point_xyz(p1).unwrap());
    assert!(near(p0, want0) && near(p1, want1), "{p0} {p1}");
    assert!(s.undo_sketch());
    assert!(draft(&s).copies.is_empty());
    // Eine Achse hinter der Skizze: Meldung, nichts entsteht.
    let later = s.document.add_feature("Achse 2", axis()).unwrap();
    assert!(
        s.include_into_sketch(IncludePick::ConstructionAxis(later))
            .is_err()
    );
    assert!(draft(&s).copies.is_empty());
}

/// Fix-Runde (Task 3): Ein Klick in der Ansicht auf eine Konstruktionsachse zieht sie mit dem
/// Werkzeug „3D-Geometrie einbeziehen“ ein, in einem Rückgängig-Schritt.
/// Konstruktionsachse durch die Linie x = −20, y = −20 … 20 auf XY (10 % Überstand je Ende), eine
/// neue Skizze auf XY mit dem Werkzeug `kind` und eine Kamera, die die Achse frei sieht.
fn construction_axis_view(kind: ToolKind) -> (View, FeatureId) {
    use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
    let mut s = AppState::new();
    // Linie auf XY entlang y bei x = −20; die Achse durch sie steht 10 % je Ende über.
    let mut line_sketch = Sketch::new(
        planora_math::Frame::WORLD,
        "Quelle",
        planora_math::Tolerance::default(),
    );
    let pa = line_sketch.add_point(-20.0, -20.0).unwrap();
    let pb = line_sketch.add_point(-20.0, 20.0).unwrap();
    let c = line_sketch.add_line(pa, pb).unwrap();
    let first = s
        .document
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: line_sketch,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let axis = s
        .document
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::Edge(AxisEdgeRef::Sketch {
                    sketch: first,
                    curve: c,
                }),
            }),
        )
        .unwrap();
    s.refresh();
    assert!(
        s.document.axis_line(axis).is_some(),
        "{:?}",
        s.document.feature(axis).unwrap().status
    );
    open_new(&mut s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, kind);
    }
    let filter = planora_app::spun_profile_dialog::pick_filter(&s);
    assert!(filter.axes, "{filter:?}");
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(-20.0, 0.0, 0.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(1.0, -0.6, -0.8), Vec3::Z);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    (v, axis)
}

#[test]
fn include_click_in_view_takes_a_construction_axis() {
    let (mut v, axis) = construction_axis_view(ToolKind::Include3d);
    assert_eq!(v.s.session_sketch_mut().unwrap().0.tool, Tool::ProjectEdge);
    let n = undo_len(&v.s);
    // Auf dem Überstand hinter dem Linienende: dort ist nur die Achse.
    v.click(v.at3(DVec3::new(-20.0, 23.0, 0.0)));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1, "{copies:?} {:?}", v.s.message);
    assert_eq!(
        copies[0].source,
        CopySource::Include(IncludeRef::ConstructionAxis(axis))
    );
    assert_eq!(undo_len(&v.s), n + 1, "ein Schritt");
}

/// „Auf Fläche projizieren“, Feld „Kurven“: Ein Klick in der Ansicht auf eine Konstruktionsachse
/// wählt sie als Quelle, und die Achse wird wie die anderen gewählten Dinge hervorgehoben.
#[test]
fn surface_curves_click_in_view_takes_and_marks_a_construction_axis() {
    use planora_app::surface_project_dialog::{Field, SurfaceDialog};
    use planora_feature::surface_project::CurveSource;
    let (mut v, axis) = construction_axis_view(ToolKind::ProjectToSurface);
    // Das Fenster öffnet die App; hier von Hand, damit das Feld „Kurven“ aktiv ist.
    planora_app::surface_project_dialog::sync(&mut v.s);
    let Some(SurfaceDialog::Project(d)) = v.s.surface_dialog.as_mut() else {
        panic!("Dialog „Auf Fläche projizieren“ fehlt");
    };
    d.focus = Field::Curves;
    v.frame(vec![]);
    assert!(!v.s.axis_highlighted(axis));
    v.click(v.at3(DVec3::new(-20.0, 23.0, 0.0)));
    // Der Zeiger geht weg: Hervorgehoben bleibt die Achse nur als gewählte Quelle.
    v.frame(vec![Event::PointerMoved(pos2(5.0, 5.0))]);
    v.frame(vec![]);
    let Some(SurfaceDialog::Project(d)) = v.s.surface_dialog.as_ref() else {
        panic!("Dialog „Auf Fläche projizieren“ fehlt");
    };
    assert_eq!(
        d.curves,
        vec![CurveSource::ConstructionAxis(axis)],
        "{:?}",
        d.error()
    );
    assert!(v.s.axis_highlighted(axis), "gewählte Achse hervorgehoben");
}

/// „Neu verknüpfen“ eingezogener 3D-Geometrie trifft Konstruktionsachsen wie das Werkzeug.
#[test]
fn relink_of_an_include_picks_construction_axes() {
    use planora_app::state::{PickFilter, relink_pick_filter};
    let include = CopySource::Include(IncludeRef::Origin);
    assert_eq!(relink_pick_filter(&include), PickFilter::INCLUDE_TOOL);
    assert!(relink_pick_filter(&include).axes);
    let edge = CopySource::SketchCurve {
        sketch: FeatureId(1),
        curve: CurveId::from_index(0),
    };
    assert_eq!(relink_pick_filter(&edge), PickFilter::GEOMETRY);
}

// ---- Achsen projizieren (Restpunkte M-B1) --------------------------------------------------------

/// „Projizieren“: Ein Klick in der Ansicht auf eine Konstruktionsachse wirft ihre Strecke in die
/// Skizzenebene, verknüpft, in einem Schritt; ein zweiter Klick legt keine zweite Linie an.
#[test]
fn project_click_in_view_takes_a_construction_axis() {
    let (mut v, axis) = construction_axis_view(ToolKind::Project);
    let n = undo_len(&v.s);
    let at = v.at3(DVec3::new(-20.0, 23.0, 0.0));
    v.click(at);
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    let note = v.s.session_sketch_mut().unwrap().0.message.clone();
    assert_eq!(copies.len(), 1, "{note:?}");
    assert_eq!(
        copies[0].source,
        CopySource::Projected(IncludeRef::ConstructionAxis(axis))
    );
    assert_eq!(undo_len(&v.s), n + 1, "ein Schritt");
    let line = copies[0].curve().unwrap();
    assert!(!sk(&v.s).is_3d_curve(line), "eben");
    assert!(!sk(&v.s).curve(line).unwrap().construction);
    v.click(at);
    assert_eq!(v.s.sketch_draft.as_ref().unwrap().copies.len(), 1);
}

/// Neben der Achse trifft „Projizieren“ nichts und sagt, was zu wählen ist.
#[test]
fn project_click_beside_the_axis_takes_nothing() {
    let (mut v, _) = construction_axis_view(ToolKind::Project);
    v.click(v.at3(DVec3::new(-45.0, 23.0, 0.0)));
    assert!(v.s.sketch_draft.as_ref().unwrap().copies.is_empty());
    let note = v.s.session_sketch_mut().unwrap().0.message.clone();
    assert_eq!(
        note.map(|m| m.text()),
        Some(planora_i18n::tr!("sketch-pick-project"))
    );
}

/// Handtest dev.10: Steht die Achse senkrecht zur Skizze, nennt „Projizieren“ den Grund statt der
/// allgemeinen Meldung: schräg gesehen, von vorn (dort ist sie ein Punkt) und über den Browser.
#[test]
fn projecting_an_upright_axis_says_why_it_fails() {
    use planora_app::state::{AxisPick, ProjectTarget};
    let (mut v, axis) = construction_axis_view(ToolKind::Project);
    v.s.try_close_sketch().unwrap();
    // Die Achse läuft längs y; die Skizze auf XZ steht quer dazu.
    open_new(&mut v.s, StandardPlane::XZ);
    {
        let (se, sk) = v.s.session_sketch_mut().unwrap();
        se.choose_kind(sk, ToolKind::Project);
    }
    let want = planora_i18n::tr!("sketch-project-axis-perpendicular");
    let toward = |v: &View| v.s.session_sketch().unwrap().frame().z.as_vec3();
    for tilt in [Vec3::new(0.4, 0.0, 0.5), Vec3::ZERO] {
        let mut cam = *v.s.camera();
        cam.look_along(toward(&v) + tilt, Vec3::Z);
        *v.s.camera_mut() = cam;
        v.s.session_sketch_mut().unwrap().0.message = None;
        v.frame(vec![]);
        v.click(v.at3(DVec3::new(-20.0, 0.0, 0.0)));
        let note = v.s.session_sketch_mut().unwrap().0.message.clone();
        assert_eq!(note.map(|m| m.text()), Some(want.clone()), "{tilt}");
    }
    let target = ProjectTarget::Axis(AxisPick::Construction(axis));
    let err = v.s.project_into_sketch(target, true).unwrap_err();
    assert_eq!(err.to_string(), want);
    assert!(v.s.sketch_draft.as_ref().unwrap().copies.is_empty());
}

/// Eine Ursprungsachse, wo kein Körper davor liegt: die feste Fusion-Strecke.
#[test]
fn project_click_in_view_takes_an_origin_axis() {
    use planora_feature::AxisId;
    let (mut v, _) = construction_axis_view(ToolKind::Project);
    v.click(v.at3(DVec3::new(12.0, 0.0, 0.0)));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        copies[0].source,
        CopySource::Projected(IncludeRef::Axis(AxisId::X))
    );
}

/// „Neu verknüpfen“ einer projizierten Achse nimmt eine andere Achse und nichts anderes.
#[test]
fn a_projected_axis_relinks_to_another_axis_only() {
    use planora_feature::AxisId;
    let (mut v, axis) = construction_axis_view(ToolKind::Project);
    v.click(v.at3(DVec3::new(-20.0, 23.0, 0.0)));
    let target = v.s.sketch_draft.as_ref().unwrap().copies[0].target;
    let sketch = v.s.open_sketch_id().unwrap();
    v.s.start_relink(sketch, target).unwrap();
    assert!(v.s.relink_include_pick(IncludePick::Origin).is_err());
    assert!(v.s.sketch_session.as_ref().unwrap().relink.is_some());
    v.s.relink_include_pick(IncludePick::Axis(AxisId::Y))
        .unwrap();
    let source = v.s.sketch_draft.as_ref().unwrap().copies[0].source.clone();
    assert_eq!(source, CopySource::Projected(IncludeRef::Axis(AxisId::Y)));
    assert_ne!(
        source,
        CopySource::Projected(IncludeRef::ConstructionAxis(axis))
    );
}

// ---- Verdeckte Skizzenlinien (Restpunkte M-B12) --------------------------------------------------

/// Quader 10 × 20 × 5 und eine Linie einer früheren Skizze von `a` nach `b`; offene Skizze auf XY
/// mit dem Werkzeug `kind`, Kamera schräg von oben auf die Deckfläche.
fn line_and_box_view(kind: ToolKind, a: DVec3, b: DVec3) -> (View, FeatureId, CurveId) {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    let (first, c) = finished_3d_line(&mut s, a, b);
    open_new(&mut s, StandardPlane::XY);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_kind(sk, kind);
    }
    let mut cam = OrbitCamera::from_yaw_pitch(
        Vec3::new(5.0, 10.0, 2.0),
        80.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    cam.look_along(Vec3::new(-0.3, -0.2, 1.0), Vec3::Y);
    cam.set_viewport(W, H);
    *s.camera_mut() = cam;
    let mut v = View {
        ctx: context(),
        s,
        time: 0.0,
    };
    for _ in 0..3 {
        v.frame(vec![]);
    }
    (v, first, c)
}

/// Eine Skizzenlinie hinter dem Körper wird durch ihn hindurch nicht mehr gewählt: Der Klick
/// nimmt die sichtbare Fläche davor.
#[test]
fn a_line_hidden_by_the_body_is_not_picked_through_it() {
    let (a, b) = (DVec3::new(6.0, 7.0, -4.0), DVec3::new(6.0, 13.0, -4.0));
    for kind in [ToolKind::Include3d, ToolKind::Project] {
        let (mut v, ..) = line_and_box_view(kind, a, b);
        v.click(v.at3((a + b) * 0.5));
        let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
        assert_eq!(copies.len(), 4, "{kind:?}: Rand der Deckfläche, {copies:?}");
        assert!(
            copies.iter().all(|c| !matches!(
                c.source,
                CopySource::SketchCurve { .. }
                    | CopySource::Include(IncludeRef::SketchCurve { .. })
            )),
            "{copies:?}"
        );
    }
}

/// Eine Linie genau auf der Fläche bleibt wählbar, ebenso eine davor.
#[test]
fn a_line_on_the_face_or_in_front_stays_pickable() {
    for z in [5.0, 8.0] {
        let (a, b) = (DVec3::new(5.0, 7.0, z), DVec3::new(5.0, 13.0, z));
        for kind in [ToolKind::Include3d, ToolKind::Project] {
            let (mut v, sketch, curve) = line_and_box_view(kind, a, b);
            v.click(v.at3((a + b) * 0.5));
            let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
            assert_eq!(copies.len(), 1, "{kind:?} z = {z}: {copies:?}");
            let want = match kind {
                ToolKind::Project => CopySource::SketchCurve { sketch, curve },
                _ => CopySource::Include(IncludeRef::SketchCurve { sketch, curve }),
            };
            assert_eq!(copies[0].source, want);
        }
    }
}

/// Ragt die Linie über den Körper hinaus, bleibt ihr sichtbares Ende wählbar.
#[test]
fn the_visible_part_of_a_partly_hidden_line_stays_pickable() {
    let (a, b) = (DVec3::new(5.0, 10.0, -4.0), DVec3::new(30.0, 10.0, -4.0));
    let (mut v, sketch, curve) = line_and_box_view(ToolKind::Include3d, a, b);
    v.click(v.at3(DVec3::new(25.0, 10.0, -4.0)));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(
        copies[0].source,
        CopySource::Include(IncludeRef::SketchCurve { sketch, curve })
    );
}

// ---- Punkte projizieren (Restpunkte O-A7) --------------------------------------------------------

/// „Projizieren“ auf eine Körperecke legt einen verknüpften, ebenen Punkt senkrecht darunter an, in
/// einem Schritt; ein zweiter Klick legt keinen weiteren an. „Neu verknüpfen“ nimmt nur Punkte.
#[test]
fn project_click_in_view_takes_a_body_corner() {
    let (a, b) = (DVec3::new(60.0, 7.0, 0.0), DVec3::new(60.0, 13.0, 0.0));
    let (mut v, ..) = line_and_box_view(ToolKind::Project, a, b);
    let corner = {
        let s = &v.s.bodies[0].solid;
        s.vertices
            .iter()
            .map(|(_, p)| p.point)
            .filter(|p| p.z > 1.0)
            .max_by(|p, q| (p.x + p.y).total_cmp(&(q.x + q.y)))
            .unwrap()
    };
    let n = undo_len(&v.s);
    v.click(v.at3(corner));
    let copies = v.s.sketch_draft.as_ref().unwrap().copies.clone();
    let note = v.s.session_sketch_mut().unwrap().0.message.clone();
    assert_eq!(copies.len(), 1, "{note:?}");
    assert!(
        matches!(
            copies[0].source,
            CopySource::Projected(IncludeRef::Vertex(_))
        ),
        "{:?}",
        copies[0]
    );
    assert_eq!(undo_len(&v.s), n + 1, "ein Schritt");
    let p = copies[0].point().unwrap();
    assert!(!sk(&v.s).is_3d_point(p));
    let at = sk(&v.s).point_xyz(p).unwrap();
    assert!(
        at.distance(DVec3::new(corner.x, corner.y, 0.0)) < 1e-9,
        "{at}"
    );
    v.click(v.at3(corner));
    assert_eq!(v.s.sketch_draft.as_ref().unwrap().copies.len(), 1);
    // Neu verknüpfen.
    let sketch = v.s.open_sketch_id().unwrap();
    v.s.start_relink(sketch, copies[0].target).unwrap();
    let axis = IncludePick::Axis(planora_feature::AxisId::Y);
    assert!(v.s.relink_include_pick(axis).is_err());
    v.s.relink_include_pick(IncludePick::Origin).unwrap();
    let draft = v.s.sketch_draft.as_ref().unwrap();
    assert_eq!(
        draft.copies[0].source,
        CopySource::Projected(IncludeRef::Origin)
    );
    assert!(sk(&v.s).point_xyz(p).unwrap().length() < 1e-9);
}
