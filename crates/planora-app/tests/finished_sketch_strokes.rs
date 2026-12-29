//! Fertige Skizzen, Profile in Dialogen und Konstruktionsebenen als Linien und Flächen für die
//! GPU mit Tiefenprüfung (Skizzen 12, Task 4): Körper verdecken sie wie in Fusion.

use planora_app::finished_cache::FinishedSketchCache;
use planora_app::sketch_view::{self, DisplayFilter};
use planora_app::state::*;
use planora_app::testing::{fill_triangles, line_triangles};
use planora_app::theme;
use planora_app::viewport::stroke_view;
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::points::PointDef;
use planora_feature::{FeatureId, Formulas, SketchPlane};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_render::StrokeVertex;
use planora_sketch::model::{PointId, Sketch};
use planora_sketch::text::{HAlign, TextParams, VAlign};
use planora_sketch::text_shape::{Contour, Glyph, Seg, ShapedLine, TextShape, TextStyle};
use std::sync::Arc;

const SCREEN: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));

fn prepared(mut s: AppState) -> AppState {
    s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
    s.camera_mut().set_iso_view();
    s
}

fn edit_sketch<T>(s: &mut AppState, id: FeatureId, f: impl FnOnce(&mut Sketch) -> T) -> T {
    s.open_sketch(id).unwrap();
    let r = f(s.session_sketch_mut().unwrap().1);
    s.close_sketch();
    r
}

/// Fertige Skizze auf XY mit einer Linie und einer Konstruktionslinie.
fn line_and_construction() -> (AppState, FeatureId) {
    let mut s = prepared(AppState::new());
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    edit_sketch(&mut s, id, |sk| {
        let a = sk.add_point(0.0, 0.0).unwrap();
        let b = sk.add_point(20.0, 0.0).unwrap();
        sk.add_line(a, b).unwrap();
        let c = sk.add_point(0.0, 10.0).unwrap();
        let d = sk.add_point(20.0, 10.0).unwrap();
        let l = sk.add_line(c, d).unwrap();
        sk.set_construction(l, true).unwrap();
    });
    (s, id)
}

fn strokes(s: &AppState, ppp: f32) -> Vec<StrokeVertex> {
    let mut out = Vec::new();
    sketch_view::finished_sketch_strokes(s, &stroke_view(s.camera(), SCREEN, ppp), &mut out);
    out
}

/// Abstand der beiden ersten Ecken eines Linienvierecks in physischen Pixeln, ohne den Saum der
/// Kantenglättung (= Strichbreite).
fn quad_width(v: &[StrokeVertex], size_px: egui::Vec2) -> f32 {
    let px = |p: [f32; 3]| egui::vec2(p[0] * size_px.x * 0.5, p[1] * size_px.y * 0.5);
    (px(v[0].ndc) - px(v[1].ndc)).length() - 2.0 * planora_render::STROKE_FEATHER_PX
}

#[test]
fn finished_sketch_emits_strokes() {
    let (s, _) = line_and_construction();
    let col = theme::sketch_colors(s.dark);
    let out = strokes(&s, 1.0);
    let solid = line_triangles(&out, col.finished);
    let dashed = line_triangles(&out, col.construction);
    assert_eq!(solid, 2, "eine Linie ist ein Viereck aus zwei Dreiecken");
    assert!(
        dashed > 2,
        "Konstruktion gestrichelt: viele Stücke ({dashed})"
    );
    // Breiten mal Pixelfaktor: 1,2 und 1,0 Punkte bei 2 Pixeln je Punkt.
    let out = strokes(&s, 2.0);
    let size = SCREEN.size() * 2.0;
    let first = |c: egui::Color32| {
        let i = out
            .iter()
            .position(|v| v.color == sketch_view::stroke_rgba(c) && v.edge != 0.0)
            .unwrap();
        quad_width(&out[i..], size)
    };
    assert!(
        (first(col.finished) - 2.4).abs() < 1e-3,
        "{}",
        first(col.finished)
    );
    assert!((first(col.construction) - 2.0).abs() < 1e-3);
    // Die egui-Linien entfallen.
    assert!(
        sketch_view::finished_sketch_shapes(
            &s,
            &planora_app::view_panes::PaneView {
                camera: *s.camera(),
                rect: SCREEN
            }
        )
        .is_empty()
    );
}

#[test]
fn hidden_sketch_emits_nothing() {
    let (mut s, id) = line_and_construction();
    assert!(!strokes(&s, 1.0).is_empty());
    s.set_feature_hidden(id, true);
    assert!(strokes(&s, 1.0).is_empty());
}

#[test]
fn open_sketch_not_in_finished_strokes() {
    let (mut s, id) = line_and_construction();
    s.open_sketch(id).unwrap();
    assert!(
        strokes(&s, 1.0).is_empty(),
        "die geöffnete Skizze zeichnet das Skizzen-Overlay"
    );
    s.close_sketch();
    assert!(!strokes(&s, 1.0).is_empty());
}

#[test]
fn profile_pick_adds_fills() {
    let mut s = prepared(AppState::new());
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    edit_sketch(&mut s, id, |sk| {
        sk.add_rectangle(DVec2::ZERO, DVec2::new(10.0, 4.0))
            .unwrap();
    });
    let col = theme::sketch_colors(s.dark);
    assert_eq!(fill_triangles(&strokes(&s, 1.0), col.profile_fill), 0);
    s.profile_pick = Some(ProfilePick {
        sketch: id,
        selected: vec![],
        hover: vec![],
        clicked: None,
        window: None,
    });
    // Beim Öffnen ist wie in Fusion nichts gefüllt, erst unter dem Zeiger (E2-006).
    let out = strokes(&s, 1.0);
    for c in [col.profile_fill, col.profile_fill_hover] {
        assert_eq!(fill_triangles(&out, c), 0);
    }
    s.profile_pick.as_mut().unwrap().hover = vec![0];
    let out = strokes(&s, 1.0);
    assert!(fill_triangles(&out, col.profile_fill_hover) >= 2);
    s.profile_pick.as_mut().unwrap().hover.clear();
    s.profile_pick.as_mut().unwrap().selected = vec![0];
    let out = strokes(&s, 1.0);
    assert!(fill_triangles(&out, col.profile_fill_selected) >= 2);
    assert_eq!(fill_triangles(&out, col.profile_fill), 0);
    // Die Füllung liegt unter den Linien: zuerst im Puffer.
    let is_fill = |t: &[StrokeVertex]| t.iter().all(|v| v.edge == 0.0);
    let tris: Vec<&[StrokeVertex]> = out.chunks(3).collect();
    let first_line = tris.iter().position(|t| !is_fill(t)).unwrap();
    assert!(
        tris[first_line..].iter().all(|t| !is_fill(t)),
        "Flächen vor den Linien"
    );
    // Auch eine ausgeblendete Skizze zeigt ihre Profile, solange ein Dialog sie wählt.
    s.set_feature_hidden(id, true);
    assert!(fill_triangles(&strokes(&s, 1.0), col.profile_fill_selected) >= 2);
}

#[test]
fn planes_emit_fill_and_outline() {
    let mut s = prepared(AppState::new());
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 10.0,
            to: None,
        })
        .unwrap();
    let col = theme::sketch_colors(s.dark);
    let mut out = Vec::new();
    sketch_view::plane_strokes(&s, &stroke_view(s.camera(), SCREEN, 1.0), &mut out);
    assert_eq!(fill_triangles(&out, col.plane_fill), 2, "ein Rechteck");
    assert!(line_triangles(&out, col.plane_edge) >= 8, "vier Kanten");
    // Halbdurchsichtig wie bisher.
    let fill = out.iter().find(|v| v.edge == 0.0).unwrap();
    assert!(fill.color[3] < 0.5, "{:?}", fill.color);
    assert_eq!(fill.color, sketch_view::stroke_rgba(col.plane_fill));
    // Gewählt: heller.
    s.selected_feature = Some(plane);
    out.clear();
    sketch_view::plane_strokes(&s, &stroke_view(s.camera(), SCREEN, 1.0), &mut out);
    assert_eq!(fill_triangles(&out, col.plane_fill_active), 2);
    assert!(line_triangles(&out, col.plane_edge_active) >= 8);
}

// ---- Einzelne Punkte (TP 11, Angleich an Fusion) ----------------------------------------------

/// Dreiecke der Farbe `color` als Bildschirmecken.
fn triangles_of(v: &[StrokeVertex], color: egui::Color32) -> Vec<egui::Pos2> {
    let color = sketch_view::stroke_rgba(color);
    planora_app::testing::stroke_triangles(v, SCREEN, true)
        .into_iter()
        .filter(|(_, c)| *c == color)
        .flat_map(|(t, _)| t)
        .collect()
}

fn on_screen(s: &AppState, p: DVec3) -> egui::Pos2 {
    let v = s
        .camera()
        .project(
            glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32),
            glam::Vec2::new(SCREEN.width(), SCREEN.height()),
        )
        .unwrap();
    egui::pos2(v.x, v.y)
}

/// Skizze auf XY: Linie, Kreis, Bogen, Spline und dazu ein einzelner Punkt an (30, 20).
fn with_a_lone_point() -> (AppState, FeatureId, PointId) {
    let mut s = prepared(AppState::new());
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    let p = edit_sketch(&mut s, id, |sk| {
        let mut at = |x, y| sk.add_point(x, y).unwrap();
        let (a, b, m) = (at(0.0, 0.0), at(20.0, 0.0), at(-20.0, 0.0));
        let (c, d, e) = (at(-20.0, 20.0), at(-10.0, 20.0), at(-20.0, 30.0));
        let (f, g, h) = (at(0.0, -30.0), at(10.0, -25.0), at(20.0, -30.0));
        let p = at(30.0, 20.0);
        sk.add_line(a, b).unwrap();
        sk.add_circle(m, 4.0).unwrap();
        sk.add_arc(c, d, e).unwrap();
        sk.add_spline(&[f, g, h]).unwrap();
        p
    });
    (s, id, p)
}

/// Nur der einzelne Punkt erscheint: rund, 3,5 Punkte Halbmesser wie in der offenen Skizze, frei
/// als Ring in der Farbe freier Geometrie, bestimmt gefüllt.
#[test]
fn a_lone_point_looks_like_in_the_open_sketch() {
    let (mut s, id, p) = with_a_lone_point();
    let col = theme::sketch_colors(s.dark);
    let at = on_screen(&s, DVec3::new(30.0, 20.0, 0.0));
    let out = strokes(&s, 1.0);
    let ring = triangles_of(&out, col.free);
    assert!(!ring.is_empty(), "der Punkt fehlt");
    // Ring 1,5 breit um 3,5, dazu der Saum: von 2,25 bis 4,75, in jede Richtung.
    for v in &ring {
        let r = v.distance(at);
        assert!((2.1..=4.9).contains(&r), "{r}");
    }
    let reach = |dir: egui::Vec2| {
        let far = ring.iter().map(|v| (*v - at).dot(dir));
        far.fold(f32::MIN, f32::max)
    };
    for dir in [egui::Vec2::X, -egui::Vec2::X, egui::Vec2::Y, -egui::Vec2::Y] {
        assert!((4.3..=4.9).contains(&reach(dir)), "{dir:?}: {}", reach(dir));
    }
    assert!(fill_triangles(&out, theme::point_fill(s.dark)) > 0, "innen");
    assert!(triangles_of(&out, col.determined).is_empty());

    // Festgehalten ist er bestimmt: gefüllt.
    edit_sketch(&mut s, id, |sk| sk.toggle_fixed(&[p]));
    let out = strokes(&s, 1.0);
    assert!(triangles_of(&out, col.free).is_empty());
    let disc = triangles_of(&out, col.determined);
    let inside = disc.iter().map(|v| v.distance(at)).fold(f32::MAX, f32::min);
    assert!(inside < 0.01, "gefüllt bis zur Mitte: {inside}");
    let far = disc.iter().map(|v| v.distance(at)).fold(0.0, f32::max);
    assert!((3.4..=4.1).contains(&far), "{far}");
    assert_eq!(fill_triangles(&out, theme::point_fill(s.dark)), 0);
}

/// Schalter „Punkte anzeigen“, Auge und geöffnete Skizze gelten; ein zweites Bild rechnet nichts.
#[test]
fn a_lone_point_follows_the_switches() {
    let (mut s, id, _) = with_a_lone_point();
    let free = theme::sketch_colors(s.dark).free;
    let shown = |s: &AppState| !triangles_of(&strokes(s, 1.0), free).is_empty();
    assert!(shown(&s));
    let n = s.finished_cache.computations();
    s.camera_mut().orbit(40.0, 10.0);
    assert!(shown(&s));
    assert_eq!(s.finished_cache.computations(), n);
    let mut d = s.document.sketch_display(id);
    d.points = false;
    s.document.set_sketch_display(id, d);
    assert!(!shown(&s), "„Punkte anzeigen“ aus");
    d.points = true;
    s.document.set_sketch_display(id, d);
    assert!(shown(&s));
    s.set_feature_hidden(id, true);
    assert!(!shown(&s), "ausgeblendet");
    s.set_feature_hidden(id, false);
    // Groß genug, dass der Punkt nach dem Einpassen im Bild bleibt.
    s.create_box(DVec3::new(90.0, 90.0, 5.0)).unwrap();
    assert!(shown(&s));
    s.isolate(&[0]);
    assert!(!shown(&s), "ein Körper ist isoliert");
    s.unisolate();
    assert!(shown(&s));
    s.open_sketch(id).unwrap();
    assert!(!shown(&s), "geöffnet");
    s.close_sketch();
    // Die Linie dazu: Der Punkt ist kein einzelner mehr.
    edit_sketch(&mut s, id, |sk| {
        let ps: Vec<PointId> = sk.points().map(|(p, _)| p).collect();
        sk.add_line(ps[0], *ps.last().unwrap()).unwrap();
    });
    assert!(!shown(&s), "Endpunkt einer Linie");
}

/// Der Punkt liegt in der Tiefe seiner Skizzenebene: Eine Fläche in derselben Ebene verdeckt ihn
/// auch schräg gesehen nicht, eine davor ganz.
#[test]
fn a_lone_point_lies_in_the_plane_of_its_sketch() {
    let (mut s, _, _) = with_a_lone_point();
    let free = sketch_view::stroke_rgba(theme::sketch_colors(s.dark).free);
    for parallel in [false, true] {
        s.camera_mut().projection = if parallel {
            planora_render::Projection::Orthographic
        } else {
            planora_render::Projection::Perspective
        };
        for pitch in [1.4_f32, 0.5, 0.15] {
            s.camera_mut().set_pitch(pitch);
            let view = stroke_view(s.camera(), SCREEN, 1.0);
            let out = strokes(&s, 1.0);
            let mut seen = 0;
            for v in out.iter().filter(|v| v.color == free) {
                seen += 1;
                // Die Tiefe der Ebene z = 0 hinter diesem Pixel, ohne Versatz.
                let ndc = glam::Vec2::new(v.ndc[0], v.ndc[1]);
                let (o, d) = s.camera().ray(ndc);
                let hit = o + d * (-o.z / d.z);
                let c = view.view_proj * hit.extend(1.0);
                let want = view.biased_depth(c.z / c.w);
                let bare = c.z / c.w;
                // Die Ecken liegen bis auf einen kleinen Teil des Versatzes auf der Ebene.
                assert!(
                    (v.ndc[2] - want).abs() < 0.25 * (bare - want).abs(),
                    "{parallel} {pitch}: {} {want} {bare}",
                    v.ndc[2]
                );
            }
            assert!(seen > 0);
        }
    }
}

/// Die einzelnen Punkte der Skizze `sk`, wie sie die fertige Skizze zeigt.
fn lone(sk: &Sketch) -> Vec<PointId> {
    let data = FinishedSketchCache::default().get(FeatureId(1), sk, DisplayFilter::default());
    data.points.iter().map(|p| p.id).collect()
}

/// Zeichen und Rahmen eines Textes und die Griffe eines Splines sind keine einzelnen Punkte.
#[test]
fn texts_and_spline_handles_have_no_lone_points() {
    let v = DVec2::new;
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = sk.add_point(50.0, 50.0).unwrap();
    assert_eq!(lone(&sk), [p]);

    let square = Contour {
        start: v(0.0, 0.0),
        segs: [v(0.6, 0.0), v(0.6, 0.7), v(0.0, 0.7), v(0.0, 0.0)]
            .map(Seg::Line)
            .to_vec(),
    };
    let glyph = Glyph {
        origin: v(0.0, 0.0),
        advance: 0.8,
        contours: vec![square],
    };
    let shape = TextShape {
        lines: vec![ShapedLine {
            glyphs: vec![glyph],
            width: 0.8,
        }],
        ascender: 0.9,
        descender: -0.2,
        line_height: 1.2,
        substituted: None,
        synthetic: false,
        missing_chars: false,
    };
    let params = TextParams {
        content: "x".into(),
        style: TextStyle {
            font: "Test".into(),
            bold: false,
            italic: false,
            spacing: 0.0,
        },
        height: 5.0,
        flip_h: false,
        flip_v: false,
    };
    let (h, w) = (HAlign::Left, VAlign::Bottom);
    sk.add_text_box(v(0.0, 0.0), v(30.0, 8.0), params, h, w, Arc::new(shape))
        .unwrap();
    assert_eq!(lone(&sk), [p], "Text");

    let ends = [(0.0, -30.0), (10.0, -25.0), (20.0, -30.0)];
    let through = ends.map(|(x, y)| sk.add_point(x, y).unwrap());
    let spline = sk.add_spline(&through).unwrap();
    let before = sk.points().count();
    sk.activate_tangent_handle(spline, through[1]).unwrap();
    assert!(sk.points().count() > before, "der Griff hat eigene Punkte");
    assert_eq!(lone(&sk), [p], "Griff");
}

/// Ein einbezogener Punkt trägt die Farbe projizierter Geometrie, ohne seine Quelle die verlorener.
#[test]
fn a_projected_lone_point_shows_its_state() {
    let mut s = prepared(AppState::new());
    let base = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    let at = edit_sketch(&mut s, base, |sk| sk.add_point(30.0, 20.0).unwrap());
    let def = PointDef::AtPoint(PointRef::SketchPoint {
        sketch: base,
        point: at,
    });
    let point = s.add_point(def, Formulas::default()).unwrap();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.include_into_sketch(IncludePick::ConstructionPoint(point))
        .unwrap();
    s.close_sketch();
    let col = theme::sketch_colors(s.dark);
    let count = |s: &AppState, color| triangles_of(&strokes(s, 1.0), color).len();
    assert!(count(&s, col.projected) > 0, "projiziert");
    assert_eq!(count(&s, col.lost), 0);
    s.delete_feature(point).unwrap();
    assert!(count(&s, col.lost) > 0, "verloren");
    assert_eq!(count(&s, col.projected), 0);
}
