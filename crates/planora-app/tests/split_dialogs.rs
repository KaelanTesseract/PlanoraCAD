//! Fenster „Körper teilen“, „Fläche teilen“ und „Silhouette geteilt“ (TP 13 Etappe 3, Tasks 7 und
//! 8): Auswahl, Vorschau, ein Rückgängig-Schritt und Bearbeiten; Zahlen aus den Messungen an
//! Fusion.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::plane_dialog::PlaneClick;
use planora_app::silhouette_dialog::{SilhouetteForm, SilhouetteSlot};
use planora_app::split_body_dialog::{SplitBodyForm, SplitBodySlot};
use planora_app::split_face_dialog::{SplitFaceForm, SplitFaceSlot, SplitType};
use planora_app::state::IncludePick;
use planora_exchange::ExchangeMesh;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::{
    BodyRef, DirectionRef, FeatureId, FeatureKind, FeatureStatus, SketchFeature, SketchPlane,
    SplitTool, StandardPlane,
};
use planora_kernel::face_ops::SilhouetteKind;
use planora_math::{DVec3, Tolerance};
use planora_render::{EdgeRef, FaceRef, Pick};
use planora_sketch::model::{CurveId, Sketch};

const TOOLS: &str = "Teilungswerkzeug(e)";

trait SplitRig {
    fn body_form(&mut self) -> &mut SplitBodyForm;
    fn face_form(&mut self) -> &mut SplitFaceForm;
    fn silhouette(&mut self) -> &mut SilhouetteForm;
    fn hit(&mut self, click: PlaneClick);
    fn slot(&mut self, title: &str, label: &str);
    fn volumes(&mut self) -> Vec<f64>;
    fn faces(&mut self, body: usize) -> usize;
    fn preview_error(&mut self) -> Option<String>;
    fn last(&mut self) -> FeatureId;
    fn add(&mut self, name: &str, kind: FeatureKind) -> FeatureId;
}

impl SplitRig for Rig {
    fn body_form(&mut self) -> &mut SplitBodyForm {
        let tab = self.tab();
        if let Some(CreateDialog::SplitBody(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.split_body_form_mut().expect("Körper teilen")
    }

    fn face_form(&mut self) -> &mut SplitFaceForm {
        let tab = self.tab();
        if let Some(CreateDialog::SplitFace(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.split_face_form_mut().expect("Fläche teilen")
    }

    fn silhouette(&mut self) -> &mut SilhouetteForm {
        let tab = self.tab();
        if let Some(CreateDialog::Silhouette(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.silhouette_form_mut().expect("Silhouette geteilt")
    }

    fn hit(&mut self, click: PlaneClick) {
        let pick = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        pick.clicked = Some(click);
        self.settle();
    }

    /// Klick auf das Auswahlfeld neben `label`.
    fn slot(&mut self, title: &str, label: &str) {
        let l = self.in_window(title, label).expect("Beschriftung");
        let seen = self.settle();
        let right = seen
            .iter()
            .filter(|s| s.rect.left() > l.right() && (s.rect.center().y - l.center().y).abs() < 6.0)
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .expect("Feld")
            .rect;
        Rig::click(self, right.center());
        self.settle();
    }

    fn volumes(&mut self) -> Vec<f64> {
        let options = planora_mesh::TessellationOptions {
            chord_tolerance: 0.1,
        };
        let bodies = self.st().bodies.iter();
        bodies
            .map(|b| planora_mesh::tessellate(&b.solid, &options).unwrap())
            .map(|m| planora_mesh::mass_properties(&m).volume)
            .collect()
    }

    fn faces(&mut self, body: usize) -> usize {
        self.st().bodies[body].solid.faces.iter().count()
    }

    fn preview_error(&mut self) -> Option<String> {
        wait_ready(self);
        let p = self.st().extrude_preview.as_ref().expect("Vorschau");
        p.error().map(str::to_string)
    }

    fn last(&mut self) -> FeatureId {
        let f = self.st().document.features().last().unwrap();
        assert_eq!(f.status, FeatureStatus::Ok);
        f.id
    }

    /// Schritt vor dem Öffnen des Fensters.
    fn add(&mut self, name: &str, kind: FeatureKind) -> FeatureId {
        let s = self.st();
        let id = s.document.add_feature(name, kind).unwrap();
        s.refresh();
        s.set_selection(None);
        s.selected_body = None;
        self.settle();
        id
    }
}

/// Volumen je Körper, ohne Rücksicht auf die Reihenfolge.
fn near(mut got: Vec<f64>, want: &[f64]) {
    got.sort_by(f64::total_cmp);
    let same = got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(same, "{got:?} statt {want:?}");
}

fn level(z: f64) -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: z,
        to: None,
    }))
}

fn tilted() -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::Y),
        angle: 30.0,
    }))
}

fn sketch(
    plane: StandardPlane,
    offset: Option<FeatureId>,
    draw: impl FnOnce(&mut Sketch) -> CurveId,
) -> (FeatureKind, CurveId) {
    let mut sketch = Sketch::new(plane.frame(), "Skizze", Tolerance::default());
    let curve = draw(&mut sketch);
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: offset.map_or(SketchPlane::Standard(plane), SketchPlane::OnPlane),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    (kind, curve)
}

fn polyline(points: &'static [(f64, f64)]) -> impl FnOnce(&mut Sketch) -> CurveId {
    move |s| {
        let ids: Vec<_> = points
            .iter()
            .map(|p| s.add_point(p.0, p.1).unwrap())
            .collect();
        let lines: Vec<_> = ids
            .windows(2)
            .map(|w| s.add_line(w[0], w[1]).unwrap())
            .collect();
        lines[0]
    }
}

fn plane_click(id: FeatureId) -> PlaneClick {
    PlaneClick::View(Pick::Plane(id))
}

fn curve_click(sketch: FeatureId, curve: CurveId) -> PlaneClick {
    PlaneClick::View(Pick::SketchCurve { sketch, curve })
}

fn click_top(rig: &mut Rig, body: usize) {
    let top = face(rig.st(), body, DVec3::Z);
    rig.pick(body, top);
}

fn cube() -> ExchangeMesh {
    ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    }
}

// ---- Körper teilen ----------------------------------------------------------------------------

const BODY: &str = "Körper teilen";

/// Offenes Fenster mit dem Quader als Ziel; das Werkzeugfeld ist aktiv.
fn body_rig(before: impl FnOnce(&mut Rig)) -> (Rig, BodyRef) {
    let (mut rig, b) = box_rig();
    before(&mut rig);
    run_action(&mut rig, Action::SplitBody);
    if rig.body_form().bodies().is_empty() {
        click_top(&mut rig, 0);
    }
    if rig.body_form().active() == SplitBodySlot::Bodies {
        rig.slot(BODY, TOOLS);
    }
    assert_eq!(rig.body_form().active(), SplitBodySlot::Tools);
    (rig, b)
}

#[test]
fn split_body_fields_and_defaults() {
    let (mut rig, _) = box_rig();
    rig.st().set_selection(None);
    rig.st().selected_body = None;
    run_action(&mut rig, Action::SplitBody);
    let seen = rig.settle();
    let order = [
        "Zu teilender Körper",
        TOOLS,
        "Teilungswerkzeug(e) erweitern",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    assert!(rig.body_form().extend, "Fusion: an");
    // Das Feld nimmt mehrere Körper und springt nicht weiter.
    click_top(&mut rig, 0);
    assert_eq!(rig.body_form().active(), SplitBodySlot::Bodies);
    click_top(&mut rig, 0);
    assert!(rig.body_form().bodies().is_empty(), "zweiter Klick");
}

/// T-A20: Die gewählte Trennebene ist rot, der geteilte Körper nicht.
#[test]
fn the_cutting_plane_is_red() {
    let mut plane = FeatureId(0);
    let (mut rig, _) = body_rig(|r| plane = r.add("Ebene 1", level(8.0)));
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let red = |rig: &mut Rig| {
        let s = rig.st();
        let col = planora_app::theme::sketch_colors(s.dark);
        let red = planora_app::sketch_view::stroke_rgba(col.plane_fill_cut);
        let strokes = planora_app::testing::plane_strokes(s, rect);
        strokes.iter().filter(|v| v.color == red).count()
    };
    assert_eq!(red(&mut rig), 0);
    rig.hit(plane_click(plane));
    rig.settle();
    assert!(red(&mut rig) > 0);
    assert!(rig.st().tool_marks.bodies.is_empty());
    rig.press(Key::Escape);
    assert_eq!(red(&mut rig), 0);
}

/// Auch eine Ebene aus dem Ordner „Ursprung“ ist als Werkzeug rot. Dort sind die Ebenen meist
/// ausgeblendet: Als Werkzeug erscheint sie trotzdem, danach ist sie wieder weg.
#[test]
fn a_cutting_origin_plane_is_red_even_when_hidden() {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    for shown in [true, false] {
        let (mut rig, _) = body_rig(|r| {
            r.st().set_origin_plane_shown(StandardPlane::XZ, shown);
        });
        assert_eq!(rig.st().is_origin_plane_shown(StandardPlane::XZ), shown);
        let red = |rig: &mut Rig| {
            let s = rig.st();
            let col = planora_app::theme::sketch_colors(s.dark);
            let red = planora_app::sketch_view::stroke_rgba(col.plane_fill_cut);
            let strokes = planora_app::testing::plane_strokes(s, rect);
            strokes.iter().filter(|v| v.color == red).count()
        };
        assert_eq!(red(&mut rig), 0);
        rig.hit(PlaneClick::Standard(StandardPlane::XZ));
        rig.settle();
        assert!(red(&mut rig) > 0, "eingeblendet: {shown}");
        rig.press(Key::Escape);
        assert_eq!(red(&mut rig), 0);
        assert_eq!(rig.st().is_origin_plane_shown(StandardPlane::XZ), shown);
    }
}

/// Handtest dev.10: Auch eine Fläche und eine Skizzenkurve als Teilungswerkzeug sind rot wie die
/// Ebene, nicht gelb wie eine Auswahl.
#[test]
fn a_cutting_face_and_curve_are_red_too() {
    use planora_app::sketch_view::stroke_rgba;
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(10.0, -5.0), (10.0, 35.0)]),
    );
    let mut id = FeatureId(0);
    let (mut rig, _) = body_rig(|r| id = r.add("Skizze 1", kind));
    let red = stroke_rgba(planora_app::theme::sketch_colors(rig.st().dark).cut_tool);
    let corners = |rig: &mut Rig| {
        let all = rig.st().scene.face_vertices.iter();
        all.filter(|v| v.color == red).count()
    };
    assert_eq!(corners(&mut rig), 0);
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.settle();
    assert_eq!(corners(&mut rig), 4, "nur das Werkzeug, nicht der Körper");
    rig.pick(0, top);
    rig.settle();
    assert_eq!(corners(&mut rig), 0);
    rig.hit(curve_click(id, curve));
    let drawn = |rig: &mut Rig| {
        let strokes = curve_strokes(rig.st());
        strokes.iter().filter(|v| v.color == red).count()
    };
    assert!(drawn(&mut rig) > 0);
    rig.press(Key::Escape);
    assert_eq!(drawn(&mut rig), 0);
}

/// Linien der fertigen Skizzen, wie die Ansicht sie zeichnet.
fn curve_strokes(s: &planora_app::state::AppState) -> Vec<planora_render::StrokeVertex> {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let mut out = Vec::new();
    let view = planora_app::viewport::stroke_view(s.camera(), rect, 1.0);
    planora_app::sketch_view::finished_sketch_strokes(s, &view, &mut out);
    out
}

/// Handtest dev.10: Die Skizzenkurve als Werkzeug bei „Fläche teilen“ ist violett und hebt sich im
/// hellen wie im dunklen Design vom Hintergrund ab (Kontrast wie für Text).
#[test]
fn a_curve_as_face_tool_is_readable_in_both_designs() {
    use planora_app::theme::{contrast_ratio, sketch_colors, viewport_background};
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(10.0, -5.0), (10.0, 35.0)]),
    );
    let mut id = FeatureId(0);
    let mut rig = face_rig(|r| id = r.add("Skizze 1", kind), &[DVec3::Z]);
    let before: Vec<_> = curve_strokes(rig.st()).iter().map(|v| v.color).collect();
    rig.hit(curve_click(id, curve));
    let s = rig.st();
    for dark in [true, false] {
        s.dark = dark;
        let finished = planora_app::sketch_view::stroke_rgba(sketch_colors(dark).finished);
        let strokes = curve_strokes(s);
        assert!(!before.is_empty() && !strokes.is_empty());
        assert!(strokes.iter().all(|v| v.color != finished));
        let tool = strokes[0].color.map(|c| (c * 255.0).round() as u8);
        let tool = egui::Color32::from_rgb(tool[0], tool[1], tool[2]);
        let ratio = contrast_ratio(tool, viewport_background(dark));
        assert!(ratio >= 4.5, "dunkel {dark}: {tool:?} {ratio}");
        assert!(tool.r() > tool.g() && tool.b() > tool.g(), "violett");
    }
}

/// Wie in Fusion (C24): Über einer Körperkante nimmt der Klick die Fläche, eine Kante ist kein
/// Teilungswerkzeug; „Teilungswerkzeug(e) erweitern“ ist vorbelegt.
#[test]
fn a_click_on_an_edge_takes_the_face() {
    let (mut rig, _) = body_rig(|_| {});
    let filter = rig.st().plane_pick.expect("Fenster offen").filter;
    assert!(!filter.edges && filter.faces);
    assert!(rig.body_form().extend);
}

#[test]
fn a_plane_splits_the_body() {
    let mut plane = FeatureId(0);
    let (mut rig, b) = body_rig(|r| plane = r.add("Ebene 1", level(8.0)));
    let before = rig.st().document.snapshot();
    rig.hit(plane_click(plane));
    assert_eq!(rig.preview_error(), None);
    assert_eq!(rig.st().extrude_preview.as_ref().unwrap().result_count(), 2);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    near(rig.volumes(), &[9600.0, 14400.0]);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(BODY));
    let id = rig.last();
    let FeatureKind::SplitBody(s) = &rig.st().document.feature(id).unwrap().kind else {
        panic!()
    };
    assert_eq!(s.bodies, [b]);
    // Bearbeiten: das Werkzeug tauschen, Abbrechen lässt alles, wie es war.
    let done = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(rig.body_form().tools().tools().len(), 1);
    // Zu sehen und zu wählen ist der Körper vor dem Schritt; die Vorschau zeigt die Stücke.
    assert_eq!(rig.st().bodies.len(), 1, "Marker vor dem Schritt");
    assert_eq!(rig.preview_error(), None);
    assert_eq!(rig.st().extrude_preview.as_ref().unwrap().result_count(), 2);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &done, steps);
    near(rig.volumes(), &[9600.0, 14400.0]);
    // Umkehr der Wahl beim Bearbeiten: ohne Werkzeug geht es nicht weiter, mit ihm schon.
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    let name = rig.st().document.feature(id).unwrap().name.clone();
    rig.slot(&format!("„{name}“ bearbeiten"), TOOLS);
    rig.hit(plane_click(plane));
    assert!(rig.body_form().tools().is_empty());
    rig.hit(plane_click(plane));
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    near(rig.volumes(), &[9600.0, 14400.0]);
    assert!(!done.same_content(&before));
}

#[test]
fn several_bodies_and_a_miss() {
    let mut plane = FeatureId(0);
    let (mut rig, _) = body_rig(|r| {
        let kind = FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 20.0),
            origin: DVec3::new(60.0, 0.0, 0.0),
        };
        r.add("Zweiter", kind);
        let def = PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::YZ),
            distance: 20.0,
            to: None,
        };
        plane = r.add("Ebene 1", FeatureKind::Plane(PlaneFeature::new(def)));
    });
    rig.slot(BODY, "Zu teilender Körper");
    click_top(&mut rig, 1);
    assert_eq!(rig.body_form().bodies().len(), 2);
    rig.slot(BODY, TOOLS);
    rig.hit(plane_click(plane));
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    near(rig.volumes(), &[2000.0, 12000.0, 12000.0]);
}

#[test]
fn a_curve_brings_its_whole_chain() {
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(10.0, 5.0), (10.0, 15.0), (30.0, 15.0)]),
    );
    let mut id = FeatureId(0);
    let (mut rig, _) = body_rig(|r| id = r.add("Skizze 1", kind));
    rig.hit(curve_click(id, curve));
    assert_eq!(rig.preview_error(), None);
    assert!(matches!(
        rig.body_form().tools().tools(),
        [SplitTool::Curve { chain: true, .. }]
    ));
    rig.press(Key::Enter);
    near(rig.volumes(), &[9000.0, 15000.0]);
}

#[test]
fn a_short_curve_needs_extending() {
    // P13b: Ohne „erweitern“ muss das Werkzeug ganz durchgehen.
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(20.0, 5.0), (20.0, 15.0)]),
    );
    let mut id = FeatureId(0);
    let (mut rig, _) = body_rig(|r| id = r.add("Skizze 1", kind));
    rig.body_form().extend = false;
    rig.hit(curve_click(id, curve));
    let why = rig.preview_error().expect("zu kurz");
    let seen = rig.settle();
    assert!(all(&seen).contains(&why), "{why}");
    let steps = rig.st().document.features().len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), steps);
    rig.body_form().extend = true;
    rig.settle();
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    near(rig.volumes(), &[12000.0, 12000.0]);
}

#[test]
fn a_whole_body_is_a_tool() {
    let (mut rig, _) = body_rig(|r| {
        let kind = FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 30.0),
            origin: DVec3::new(-5.0, -5.0, -5.0),
        };
        r.add("Pfosten", kind);
    });
    rig.pick_body(1);
    assert!(matches!(
        rig.body_form().tools().tools(),
        [SplitTool::Body(_)]
    ));
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    near(rig.volumes(), &[500.0, 3000.0, 23500.0]);
}

/// Mit dem Auswahlfilter „nur Körper“ trifft der Klick in der Ansicht den ganzen Körper, auch als
/// Werkzeug für Flächen.
#[test]
fn a_body_clicked_in_the_view_is_noted_as_repicked() {
    use planora_app::face_edit_step::FaceWindow;
    let mut rig = face_rig(
        |r| {
            let kind = FeatureKind::Box {
                size: DVec3::new(10.0, 10.0, 30.0),
                origin: DVec3::new(-5.0, -5.0, -5.0),
            };
            r.add("Pfosten", kind);
        },
        &[DVec3::Z],
    );
    let post = rig.st().bodies[1].source;
    rig.hit(PlaneClick::View(Pick::Body(1)));
    assert!(matches!(rig.face_form().tools().tools(), [SplitTool::Body(b)] if *b == post));
    assert_eq!(rig.face_form().repicked(), [post]);
}

#[test]
fn tools_toggle_and_mesh_bodies_are_refused() {
    let mut plane = FeatureId(0);
    let (mut rig, _) = body_rig(|r| {
        plane = r.add("Ebene 1", level(8.0));
        let mesh = std::sync::Arc::new(cube());
        r.st().import_mesh("Netz", mesh, 1.0).unwrap();
        r.st().set_selection(None);
        r.st().selected_body = None;
    });
    for n in [1, 0] {
        rig.hit(plane_click(plane));
        assert_eq!(rig.body_form().tools().tools().len(), n);
    }
    let s = rig.st();
    let mesh = (0..s.bodies.len()).find(|&i| s.is_mesh(i)).unwrap();
    rig.pick_body(mesh);
    assert!(rig.body_form().tools().is_empty());
    assert!(rig.body_form().error().is_some());
}

// ---- Fläche teilen ----------------------------------------------------------------------------

const FACE: &str = "Fläche teilen";

fn face_rig(before: impl FnOnce(&mut Rig), sides: &[DVec3]) -> Rig {
    let (mut rig, _) = box_rig();
    before(&mut rig);
    rig.st().set_selection(None);
    rig.st().selected_body = None;
    run_action(&mut rig, Action::SplitFace);
    for n in sides {
        let f = face(rig.st(), 0, *n);
        rig.pick(0, f);
    }
    assert_eq!(rig.face_form().active(), SplitFaceSlot::Faces);
    rig.slot(FACE, "Teilungswerkzeug");
    rig
}

#[test]
fn split_face_fields_follow_the_type() {
    let mut rig = face_rig(|_| {}, &[]);
    let seen = rig.settle();
    let order = [
        "Zu teilende Flächen",
        "Teilungswerkzeug",
        "Kette auswählen",
        "Teilungstyp",
        "Teilungswerkzeug dehnen",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    let f = rig.face_form();
    assert!(f.chain && f.extend);
    assert_eq!(f.split_type(), SplitType::Surface);
    rig.choose(FACE, "Mit Fläche trennen", "Entlang eines Vektors");
    let seen = rig.settle();
    assert!(has(&seen, "Projektionsrichtung") && !has(&seen, "Teilungswerkzeug dehnen"));
    rig.choose(FACE, "Entlang eines Vektors", "Nächstgelegener Punkt");
    let seen = rig.settle();
    assert!(!has(&seen, "Projektionsrichtung") && !has(&seen, "Teilungswerkzeug dehnen"));
}

/// T-A20, in Fusion gemessen: Bei „Fläche teilen“ ist die zu teilende Fläche blau und das Werkzeug
/// hell violett, nicht rot; auch neben und in der Vorschau und mit einem Körper als Werkzeug.
#[test]
fn split_face_shows_the_target_blue_and_the_tool_violet() {
    use planora_app::sketch_view::stroke_rgba;
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let mut plane = FeatureId(0);
    let mut rig = face_rig(|r| plane = r.add("Ebene 1", level(8.0)), &[DVec3::X]);
    let col = planora_app::theme::sketch_colors(rig.st().dark);
    let corners = |rig: &mut Rig, c| {
        let all = rig.st().scene.face_vertices.iter();
        all.filter(|v| v.color == stroke_rgba(c)).count()
    };
    let planes = |rig: &mut Rig, c| {
        let strokes = planora_app::testing::plane_strokes(rig.st(), rect);
        strokes.iter().filter(|v| v.color == stroke_rgba(c)).count()
    };
    rig.settle();
    assert_eq!(corners(&mut rig, col.split_target), 4, "eine Seite");
    assert_eq!(corners(&mut rig, col.split_tool), 0);
    // Eine andere Fläche als Werkzeug.
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.settle();
    assert_eq!(corners(&mut rig, col.split_tool), 4);
    rig.pick(0, top);
    // Eine Ebene als Werkzeug; die geteilte Fläche zeigt dann die Vorschau.
    rig.hit(plane_click(plane));
    rig.settle();
    assert!(planes(&mut rig, col.plane_fill_split) > 0);
    assert_eq!(planes(&mut rig, col.plane_fill_cut), 0, "nicht rot");
    let drawn = drawn_colors(&mut rig, DVec3::new(80.0, -60.0, 90.0));
    let blue = stroke_rgba(col.split_target);
    assert!(drawn.iter().any(|c| c[..3] == blue[..3]), "{drawn:?}");
    rig.press(Key::Escape);
    assert_eq!(planes(&mut rig, col.plane_fill_split), 0);
    assert_eq!(corners(&mut rig, col.split_target), 0);
}

#[test]
fn a_plane_splits_four_sides() {
    let mut plane = FeatureId(0);
    let sides = [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y];
    let mut rig = face_rig(|r| plane = r.add("Ebene 1", level(8.0)), &sides);
    rig.hit(plane_click(plane));
    assert_eq!(rig.preview_error(), None);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert_eq!(rig.faces(0), 10, "Q1");
    near(rig.volumes(), &[24000.0]);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(FACE));
}

#[test]
fn a_tool_that_misses_every_face_is_an_error() {
    let mut plane = FeatureId(0);
    let mut rig = face_rig(|r| plane = r.add("Ebene 1", level(80.0)), &[DVec3::X]);
    rig.hit(plane_click(plane));
    let why = rig.preview_error().expect("Q15");
    assert!(all(&rig.settle()).contains(&why));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
}

/// Zylinder r 10, Höhe 20 mit einem Kreis r 4 auf einer Ebene davor (Q17, Q11).
#[test]
fn closest_point_hits_the_near_side_only() {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_cylinder(10.0, 20.0)
        .unwrap();
    let mut rig = Rig::new(w);
    rig.settle();
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XZ),
        distance: 40.0,
        to: None,
    };
    let plane = rig.add("Ebene 1", FeatureKind::Plane(PlaneFeature::new(def)));
    let bounds = rig.st().bodies[0].bounds;
    let mid = (bounds.0 + bounds.1) / 2.0;
    let frame = rig.st().document.plane_frame(plane).unwrap();
    let at = mid - frame.origin;
    let (x, y) = (at.dot(frame.x), at.dot(frame.y));
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let c = sketch.add_point(x, y).unwrap();
    let curve = sketch.add_circle(c, 4.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::OnPlane(plane),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let id = rig.add("Skizze 1", kind);
    run_action(&mut rig, Action::SplitFace);
    let round =
        |f: &planora_kernel::Face| matches!(f.surface, planora_kernel::Surface::Cylinder { .. });
    let side = {
        let solid = rig.st().bodies[0].solid.clone();
        let mut faces = solid.faces.iter();
        faces.find(|(_, f)| round(f)).unwrap().0
    };
    rig.pick(0, side);
    rig.slot(FACE, "Teilungswerkzeug");
    rig.hit(curve_click(id, curve));
    // Der Wechsel des Typs lässt Flächen und Werkzeug stehen.
    rig.face_form().set_type(SplitType::Closest);
    rig.settle();
    assert_eq!(rig.face_form().tools().tools().len(), 1);
    assert_eq!(rig.face_form().picks().len(), 1);
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    assert_eq!(rig.faces(0), 4, "Q17");
    let step = rig.last();
    planora_app::browser::open_editor(rig.st(), step);
    rig.settle();
    assert_eq!(rig.face_form().split_type(), SplitType::Closest);
    rig.face_form().set_type(SplitType::Surface);
    rig.settle();
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    assert_eq!(rig.faces(0), 5, "Q11: vorn und hinten");
}

#[test]
fn along_a_vector_needs_a_direction() {
    let (kind, curve) = sketch(StandardPlane::XY, None, |s| {
        let c = s.add_point(20.0, 15.0).unwrap();
        s.add_circle(c, 4.0).unwrap()
    });
    let mut id = FeatureId(0);
    let mut slope = FeatureId(0);
    let mut rig = face_rig(
        |r| {
            id = r.add("Skizze 1", kind);
            slope = r.add("Schräge", tilted());
        },
        &[DVec3::Z],
    );
    rig.hit(curve_click(id, curve));
    rig.face_form().set_type(SplitType::Vector);
    rig.settle();
    assert_eq!(rig.face_form().active(), SplitFaceSlot::Direction);
    let steps = rig.st().document.features().len();
    rig.press(Key::Enter);
    assert_eq!(rig.st().document.features().len(), steps, "ohne Richtung");
    rig.hit(plane_click(slope));
    let want = DirectionRef::Plane(PlaneBase::Plane(slope));
    assert_eq!(rig.face_form().direction(), Some(&want));
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    assert_eq!(rig.faces(0), 7, "Q19");
}

/// Hervorgehobene Skizzenlinien. Die Zielfläche zählt nicht mit: Ihre Markierung verschwindet,
/// sobald die Vorschau fertig ist, und das kann vor oder nach dem Zählen sein.
fn marked_curves(rig: &mut Rig) -> usize {
    let marks = &rig.st().dialog_marks;
    let curve = |m: &&IncludePick| matches!(m, IncludePick::SketchCurve { .. });
    marks.iter().filter(curve).count()
}

#[test]
fn chain_off_takes_a_single_line() {
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(10.0, 5.0), (10.0, 15.0), (30.0, 15.0)]),
    );
    let mut id = FeatureId(0);
    let mut rig = face_rig(|r| id = r.add("Skizze 1", kind), &[DVec3::Z]);
    rig.hit(curve_click(id, curve));
    assert_eq!(marked_curves(&mut rig), 2, "beide Linien");
    rig.hit(curve_click(id, curve));
    rig.face_form().chain = false;
    rig.hit(curve_click(id, curve));
    assert_eq!(marked_curves(&mut rig), 1);
    assert!(matches!(
        rig.face_form().tools().tools(),
        [SplitTool::Curve { chain: false, .. }]
    ));
}

// ---- Silhouette geteilt -----------------------------------------------------------------------

const SILHOUETTE: &str = "Silhouette geteilt";

fn silhouette_rig() -> Rig {
    let (mut rig, _) = box_rig();
    rig.st().set_selection(None);
    rig.st().selected_body = None;
    run_action(&mut rig, Action::SilhouetteSplit);
    rig
}

#[test]
fn silhouette_fields_and_defaults() {
    let mut rig = silhouette_rig();
    let seen = rig.settle();
    let tops: Vec<f32> = ["Ansichtsrichtung", "Zielkörper", "Vorgang"]
        .iter()
        .map(|t| label_of(&seen, t).top())
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    assert_eq!(rig.silhouette().kind, SilhouetteKind::Shell, "Fusion");
    assert_eq!(rig.silhouette().active(), SilhouetteSlot::View);
}

#[test]
fn directions_of_every_kind() {
    let up = |rig: &mut Rig| {
        let s = rig.st();
        let mut edges = s.bodies[0].solid.edges.iter();
        let vertical = |e: &planora_kernel::Edge| match &e.curve {
            planora_kernel::Curve::Line { dir, .. } => dir.z.abs() > 0.99,
            _ => false,
        };
        edges.find(|(_, e)| vertical(e)).unwrap().0
    };
    let top = |rig: &mut Rig| face(rig.st(), 0, DVec3::Z);
    for i in 0..4 {
        let mut rig = silhouette_rig();
        match i {
            0 => {
                let edge = up(&mut rig);
                rig.hit(PlaneClick::View(Pick::Edge(EdgeRef { body: 0, edge })));
            }
            1 => {
                let face = top(&mut rig);
                rig.hit(PlaneClick::View(Pick::Face(FaceRef { body: 0, face })));
            }
            2 => rig.hit(PlaneClick::Standard(StandardPlane::XY)),
            _ => {
                // Achse im Ordner „Ursprung“ des Browsers.
                let p = rig.st().pull_pick.as_mut().expect("Richtungswahl");
                p.clicked = Some(DirectionRef::Axis(StdAxis::Z));
                rig.settle();
            }
        }
        assert!(rig.silhouette().view().is_some(), "{i}");
        assert_eq!(rig.silhouette().active(), SilhouetteSlot::Body);
        click_top(&mut rig, 0);
        assert!(rig.silhouette().body().is_some());
        rig.silhouette().kind = SilhouetteKind::Solid;
        rig.settle();
        assert_eq!(rig.preview_error(), None, "{i}");
        rig.press(Key::Enter);
        near(rig.volumes(), &[12000.0, 12000.0]);
        assert!(rig.st().pull_pick.is_none(), "die Richtungswahl endet");
    }
}

#[test]
fn all_three_operations() {
    let mut rig = silhouette_rig();
    rig.hit(PlaneClick::Standard(StandardPlane::XY));
    click_top(&mut rig, 0);
    // R3: Am Vollkörper gibt es keine Wandung.
    let why = rig.preview_error().expect("Vollkörper");
    assert!(all(&rig.settle()).contains(&why));
    rig.silhouette().kind = SilhouetteKind::Faces;
    rig.settle();
    assert_eq!(rig.preview_error(), None);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert_eq!(rig.faces(0), 10);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(SILHOUETTE));
    let id = rig.last();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    rig.silhouette().kind = SilhouetteKind::Solid;
    rig.settle();
    assert_eq!(rig.preview_error(), None);
    rig.press(Key::Enter);
    near(rig.volumes(), &[12000.0, 12000.0]);
}

/// Schräg auf einen Zylinder gesehen (S15) liegt die Trennlinie in keiner Ebene.
#[test]
fn a_parting_line_that_is_not_flat_is_explained() {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_cylinder(10.0, 30.0)
        .unwrap();
    let mut rig = Rig::new(w);
    rig.settle();
    let slope = rig.add("Schräge", tilted());
    run_action(&mut rig, Action::SilhouetteSplit);
    rig.hit(plane_click(slope));
    rig.pick_body(0);
    rig.silhouette().kind = SilhouetteKind::Solid;
    rig.settle();
    let why = rig.preview_error().expect("S15");
    assert!(why.contains("in keiner Ebene"), "{why}");
}

#[test]
fn escape_leaves_nothing() {
    for action in [
        Action::SplitBody,
        Action::SplitFace,
        Action::SilhouetteSplit,
    ] {
        let (mut rig, _) = box_rig();
        rig.st().set_selection(None);
        rig.st().selected_body = None;
        let before = rig.st().document.snapshot();
        let steps = rig.tab().history().undo_len();
        run_action(&mut rig, action);
        click_top(&mut rig, 0);
        rig.press(Key::Escape);
        assert_clean(&mut rig, &before, steps);
        assert!(rig.st().pull_pick.is_none());
    }
}

/// Farben der Dreiecke der Vorschau in Zeichenreihenfolge, gleiche hintereinander als eine.
fn drawn_colors(rig: &mut Rig, eye: DVec3) -> Vec<[f32; 4]> {
    assert_eq!(rig.preview_error(), None);
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    let triangles = preview.overlay(true, eye).triangles;
    let mut colors: Vec<_> = triangles.iter().map(|v| v.color).collect();
    colors.dedup();
    colors
}

/// Je Farbe wird am Stück gezeichnet. Nach Dreiecken sortiert wechselte die Mischung mitten auf
/// einer Fläche (Handtest 2026-12-25: Dreiecke in Orange und Blau).
#[test]
fn preview_colors_do_not_mix_within_a_face() {
    let above = DVec3::new(80.0, -60.0, 90.0);
    let below = DVec3::new(80.0, -60.0, -90.0);
    let mut plane = FeatureId(0);
    let (mut rig, _) = body_rig(|r| plane = r.add("Ebene 1", level(8.0)));
    rig.hit(plane_click(plane));
    let from_above = drawn_colors(&mut rig, above);
    assert_eq!(from_above.len(), 2, "je Stück eine Farbe");
    let mut from_below = drawn_colors(&mut rig, below);
    from_below.reverse();
    assert_eq!(from_above, from_below, "das hintere Stück zuerst");

    let mut id = FeatureId(0);
    let (kind, curve) = sketch(
        StandardPlane::XY,
        None,
        polyline(&[(-10.0, 10.0), (15.0, 10.0), (25.0, 20.0), (50.0, 20.0)]),
    );
    let mut rig = face_rig(|r| id = r.add("Skizze 1", kind), &[DVec3::Z]);
    rig.hit(curve_click(id, curve));
    let colors = drawn_colors(&mut rig, above);
    assert_eq!(colors.len(), 2, "Körper, dann die geteilte Fläche");
    assert_eq!(colors, drawn_colors(&mut rig, below));
}

/// F6 passt die Ansicht auch bei offenem Befehlsfenster ein (Handtest dev.10), auch mit dem Zeiger
/// in einem Feld; das Fenster bleibt offen. Hinter dem Fenster „Projekte“ tut sich nichts.
#[test]
fn f6_fits_the_view_with_an_open_command_window() {
    let (mut rig, _) = body_rig(|_| {});
    let fitted = |rig: &mut Rig| {
        rig.st().camera_mut().zoom(3.0);
        let before = *rig.st().camera();
        rig.press(Key::F6);
        *rig.st().camera() != before
    };
    assert!(fitted(&mut rig), "Körper teilen");
    assert!(!rig.body_form().bodies().is_empty(), "Fenster steht noch");

    let (mut rig, _) = box_rig();
    run_action(&mut rig, Action::CreateBox);
    rig.type_beside("Quader erzeugen", "Breite (x)", "30");
    assert!(rig.ctx.text_edit_focused(), "ein Feld hat die Tastatur");
    assert!(fitted(&mut rig), "Quader");
    assert!(rig.tab().dialog.is_some());

    let (mut rig, _) = box_rig();
    let (ws, projects, settings) = rig.app.windows_mut();
    planora_app::app::open_projects(ws, projects, settings);
    rig.settle();
    assert!(!fitted(&mut rig), "Projekte liegt davor");
}

/// Handtest dev.10: Die Trennlinie der Vorschau von „Fläche teilen“ hat die Farbe des Werkzeugs,
/// statt es grau zu überdecken; die übrigen Kanten bleiben grau. Beim zweiten Teilen gilt das nur
/// für die neue Linie.
#[test]
fn the_new_split_line_has_the_color_of_the_tool() {
    use planora_app::sketch_view::stroke_rgba;
    let cut = |line| sketch(StandardPlane::XY, None, polyline(line));
    let first = cut(&[(10.0, -5.0), (10.0, 35.0)]);
    let second = cut(&[(20.0, -5.0), (20.0, 35.0)]);
    let (a, b) = (first.1, second.1);
    let mut ids = [FeatureId(0); 2];
    let before = |r: &mut Rig| {
        ids = [r.add("Skizze 1", first.0), r.add("Skizze 2", second.0)];
    };
    let mut rig = face_rig(before, &[DVec3::Z]);
    let violet = |rig: &mut Rig, dark: bool| {
        assert_eq!(rig.preview_error(), None);
        let want = stroke_rgba(planora_app::theme::sketch_colors(dark).split_tool_line);
        let preview = rig.st().extrude_preview.as_ref().unwrap();
        let lines = preview.overlay(dark, DVec3::new(80.0, -60.0, 90.0)).lines;
        assert!(lines.len() > 20, "alle Kanten: {}", lines.len());
        let mut at: Vec<f32> = lines
            .iter()
            .filter(|v| v.color == want)
            .map(|v| v.position[0])
            .collect();
        at.dedup();
        at
    };
    rig.hit(curve_click(ids[0], a));
    for dark in [true, false] {
        assert_eq!(violet(&mut rig, dark), [10.0], "dunkel {dark}");
    }
    rig.press(Key::Enter);
    run_action(&mut rig, Action::SplitFace);
    // Das rechte Stück der Deckfläche.
    let solid = rig.st().bodies[0].solid.clone();
    let right = |f: &planora_kernel::Face| {
        let mut ends = f.outer.half_edges.iter().map(|h| solid.edges[h.edge].start);
        let up = f.surface.normal(0.0, 0.0) * if f.same_sense { 1.0 } else { -1.0 };
        up.z > 0.999 && ends.any(|v| solid.vertices[v].point.x > 15.0)
    };
    let piece = solid.faces.iter().find(|(_, f)| right(f)).unwrap().0;
    rig.pick(0, piece);
    rig.slot(FACE, "Teilungswerkzeug");
    rig.hit(curve_click(ids[1], b));
    assert_eq!(violet(&mut rig, true), [20.0]);
}
