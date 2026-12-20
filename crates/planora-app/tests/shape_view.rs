//! Isokurven Task 7: Linien, Zähne und Hüllen der Analysen als Striche mit Tiefenprüfung. Die
//! Zeichnung wird nur bei geänderten Eingaben neu gebaut, fehlende Ziele werden übersprungen
//! und zeigen die Warnung „Ziel nicht gefunden“.

use planora_app::browser::{AnalysisRow, analysis_row_hint};
use planora_app::isocurve_cache;
use planora_app::shape_view::{self, ShapeDrawn};
use planora_app::sketch_view::stroke_rgba;
use planora_app::state::AppState;
use planora_app::theme;
use planora_app::zebra::{self, Owner};
use planora_drawing::BodyKey;
use planora_feature::{
    CombAnalysisDef, EdgeRef, FaceRef, IsoUv, IsocurveDef, SurfaceTarget, ZebraDef, edge_comb_piece,
};
use planora_i18n::tr;
use planora_kernel::{Edge, Face, Id};
use planora_render::{OrbitCamera, StrokeVertex, StrokeView, push_stroke};
use std::sync::Arc;

const PPP: f32 = 2.0;

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn faces_of(s: &AppState, i: usize) -> Vec<Id<Face>> {
    s.bodies[i].solid.faces.iter().map(|(f, _)| f).collect()
}

fn cylinder_state() -> AppState {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(0.0, 0.0, 5.0),
        60.0,
        OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(1920.0, 1080.0);
    s.fit_pending = false;
    s
}

fn view_of(s: &AppState) -> StrokeView {
    StrokeView {
        view_proj: s.camera().view_proj(),
        size_px: glam::Vec2::new(1920.0, 1080.0),
        depth_bias: planora_render::STROKE_DEPTH_BIAS,
        pixels_per_point: PPP,
        ortho_bias: None,
    }
}

/// Ein Bild: Aufträge abwarten, dann die Zeichnung abstimmen.
fn frame(s: &mut AppState) {
    isocurve_cache::settle(s);
    shape_view::sync(s);
}

fn strokes_of(s: &AppState) -> Vec<StrokeVertex> {
    let mut out = Vec::new();
    shape_view::strokes(s, &view_of(s), &mut out);
    out
}

fn bits(v: &StrokeVertex) -> [f32; 8] {
    [
        v.ndc[0], v.ndc[1], v.ndc[2], v.color[0], v.color[1], v.color[2], v.color[3], v.edge,
    ]
}

fn count_color(out: &[StrokeVertex], c: [f32; 4]) -> usize {
    out.iter().filter(|v| v.color == c).count()
}

/// Kommt der Strich `path` mit Breite `width_pt` (Punkte) und Farbe `c` in `out` vor?
fn contains_stroke(
    s: &AppState,
    out: &[StrokeVertex],
    path: &[planora_math::DVec3],
    width_pt: f32,
    c: [f32; 4],
) -> bool {
    let mut expect = Vec::new();
    push_stroke(&mut expect, &view_of(s), path, width_pt * PPP, c, None);
    assert!(!expect.is_empty(), "stroke is visible in the test view");
    let want: Vec<_> = expect.iter().map(bits).collect();
    out.windows(want.len())
        .any(|w| w.iter().map(bits).collect::<Vec<_>>() == want)
}

fn add_iso(s: &mut AppState, def: IsocurveDef) -> u32 {
    let id = s.document.add_isocurve(def);
    assert_ne!(id, 0);
    id
}

fn add_body_iso(s: &mut AppState) -> u32 {
    let def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(s, 0))]);
    add_iso(s, def)
}

fn drawn_of(s: &AppState, id: u32) -> Arc<ShapeDrawn> {
    shape_view::drawn(s, Owner::Analysis(id)).expect("memo entry of the analysis")
}

fn circle_edge(s: &AppState) -> Id<Edge> {
    s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(e, _)| e)
        .find(|&e| edge_comb_piece(&s.bodies[0].solid, e, 20).is_some_and(|p| p.closed))
        .expect("a circular edge")
}

fn edge_def(s: &AppState, edge: Id<Edge>) -> CombAnalysisDef {
    let r = EdgeRef::from_edge(&s.bodies[0].solid, edge, &s.kernel.tolerance).expect("edge ref");
    CombAnalysisDef::new(vec![r])
}

#[test]
fn cylinder_iso_draws_u_green_v_orange() {
    let mut s = cylinder_state();
    let id = add_body_iso(&mut s);
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(!d.u_lines.is_empty() && !d.v_lines.is_empty());
    assert_eq!(d.u_lines.len(), d.closed_u.len());
    assert_eq!(d.v_lines.len(), d.closed_v.len());
    let out = strokes_of(&s);
    let (u, v) = (
        stroke_rgba(theme::ISOCURVE_U),
        stroke_rgba(theme::ISOCURVE_V),
    );
    assert_eq!(u, stroke_rgba(egui::Color32::from_rgb(0x3C, 0xC8, 0x64)));
    assert_eq!(v, stroke_rgba(egui::Color32::from_rgb(0xF0, 0xB4, 0x3C)));
    assert!(count_color(&out, u) > 0, "green u lines");
    assert!(count_color(&out, v) > 0, "orange v lines");
    // Breite 1,5 Punkte mal Punkte-Verhältnis; ein geschlossener Strich trägt seinen Startpunkt
    // schon am Ende.
    let any_u = d
        .u_lines
        .iter()
        .zip(&d.closed_u)
        .any(|(l, _)| contains_stroke(&s, &out, l, 1.5, u));
    let any_v = d
        .v_lines
        .iter()
        .zip(&d.closed_v)
        .any(|(l, _)| contains_stroke(&s, &out, l, 1.5, v));
    assert!(any_u && any_v);
    assert!(
        d.closed_u.iter().chain(&d.closed_v).any(|&c| c),
        "a closed line"
    );
}

#[test]
fn comb_on_draws_teeth_and_hull() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(&s, 0))]);
    def.uv = IsoUv::V;
    def.comb = Some(planora_feature::CombDef::default());
    let id = add_iso(&mut s, def);
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(!d.comb.teeth.is_empty(), "teeth");
    assert!(!d.comb.hulls.is_empty(), "hull");
    let out = strokes_of(&s);
    let c = stroke_rgba(theme::sketch_colors(s.dark).comb);
    assert!(count_color(&out, c) > 0);
    let (foot, tip) = d.comb.teeth[0];
    assert!(
        contains_stroke(&s, &out, &[foot, tip], 1.0, c),
        "tooth 1 px"
    );
    assert!(!contains_stroke(&s, &out, &[foot, tip], 1.5, c));
    let hull = &d.comb.hulls[0];
    assert!(contains_stroke(&s, &out, hull, 1.5, c), "hull 1.5 px");
}

#[test]
fn teeth_not_rebuilt_per_frame() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(&s, 0))]);
    def.comb = Some(planora_feature::CombDef::default());
    let id = add_iso(&mut s, def.clone());
    frame(&mut s);
    let a = drawn_of(&s, id);
    let started = s.iso_cache.started;
    shape_view::sync(&mut s);
    shape_view::sync(&mut s);
    assert!(
        Arc::ptr_eq(&a, &drawn_of(&s, id)),
        "same Arc without change"
    );
    // Maßstab ändern: neue Zähne, kein neuer Auftrag.
    def.comb.as_mut().unwrap().scale = 2.0;
    s.document.edit_isocurve(id, def);
    frame(&mut s);
    let b = drawn_of(&s, id);
    assert!(!Arc::ptr_eq(&a, &b), "new Arc after a scale change");
    assert_eq!(s.iso_cache.started, started, "no job for a scale change");
    let longest = |d: &ShapeDrawn| {
        d.comb
            .teeth
            .iter()
            .map(|(f, t)| f.distance(*t))
            .fold(0.0, f64::max)
    };
    assert!((longest(&b) - 2.0 * longest(&a)).abs() < 1e-9);
    assert_eq!(a.u_lines, b.u_lines, "lines stay");
}

#[test]
fn edge_comb_circle_r5_longest_tooth() {
    let mut s = cylinder_state();
    let edge = circle_edge(&s);
    let def = edge_def(&s, edge);
    let scale = def.comb.scale;
    let id = s.document.add_curvature_comb(def);
    assert_ne!(id, 0);
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(d.u_lines.is_empty() && d.v_lines.is_empty());
    let longest = d
        .comb
        .teeth
        .iter()
        .map(|(f, t)| f.distance(*t))
        .fold(0.0, f64::max);
    let expect = 0.15 * 10.0 * std::f64::consts::PI * scale;
    assert!(
        (longest - expect).abs() < 1e-6,
        "longest {longest} vs {expect}"
    );
    // Ein Kreis: eine Hülle, die zu ihrer ersten Spitze zurückkehrt.
    assert_eq!(d.comb.hulls.len(), 1);
    let h = &d.comb.hulls[0];
    assert_eq!(h.first(), h.last());
    assert!(!strokes_of(&s).is_empty());
}

#[test]
fn two_analyses_same_face_both_drawn() {
    let mut s = cylinder_state();
    let face = faces_of(&s, 0)[0];
    let r = FaceRef::from_face(&s.bodies[0].solid, face, &s.kernel.tolerance).expect("face ref");
    let a = add_iso(
        &mut s,
        IsocurveDef::new(vec![SurfaceTarget::Face(r.clone())]),
    );
    let mut def_b = IsocurveDef::new(vec![SurfaceTarget::Face(r)]);
    def_b.count = 3;
    let b = add_iso(&mut s, def_b);
    frame(&mut s);
    let (da, db) = (drawn_of(&s, a), drawn_of(&s, b));
    assert!(!da.u_lines.is_empty() && !db.u_lines.is_empty());
    assert_ne!(da.u_lines.len(), db.u_lines.len(), "own counts");
    let out = strokes_of(&s);
    let u = stroke_rgba(theme::ISOCURVE_U);
    for d in [&da, &db] {
        assert!(contains_stroke(&s, &out, &d.u_lines[0], 1.5, u));
    }
}

#[test]
fn zebra_and_isocurves_coexist() {
    let mut s = cylinder_state();
    let zebra_id = s.document.add_zebra(ZebraDef::new(vec![key_of(&s, 0)]));
    assert_ne!(zebra_id, 0);
    zebra::sync(&mut s);
    let before = zebra::draw(&s, s.camera()).expect("zebra draw");
    assert_eq!(before.params.len(), 1);
    let id = add_body_iso(&mut s);
    frame(&mut s);
    zebra::sync(&mut s);
    let after = zebra::draw(&s, s.camera()).expect("zebra draw with isocurves");
    assert_eq!(after.params.len(), 1, "isocurves take no zebra slot");
    assert!(!drawn_of(&s, id).u_lines.is_empty());
    assert!(!strokes_of(&s).is_empty());
}

#[test]
fn lost_face_skipped_others_drawn_and_row_warns() {
    let mut s = cylinder_state();
    s.create_cylinder(2.0, 10.0).unwrap();
    let ref_of = |s: &AppState, i: usize| {
        let face = faces_of(s, i)[0];
        FaceRef::from_face(&s.bodies[i].solid, face, &s.kernel.tolerance).expect("face ref")
    };
    let def = IsocurveDef::new(vec![
        SurfaceTarget::Face(ref_of(&s, 0)),
        SurfaceTarget::Face(ref_of(&s, 1)),
    ]);
    let id = add_iso(&mut s, def);
    frame(&mut s);
    assert!(!shape_view::has_warning(&s, id));
    let both = drawn_of(&s, id).u_lines.len() + drawn_of(&s, id).v_lines.len();
    // Ein Ziel geht verloren: seine Linien entfallen, die übrigen bleiben.
    s.delete_body(0).unwrap();
    frame(&mut s);
    let d = drawn_of(&s, id);
    let rest = d.u_lines.len() + d.v_lines.len();
    assert!(rest > 0 && rest < both, "only the lost face is gone");
    assert!(shape_view::has_warning(&s, id));
    assert_eq!(shape_view::row_hint(&s, id), tr!("analysis-target-missing"));
    let (warn, hint) = analysis_row_hint(&s, id, AnalysisRow::Isocurve);
    assert!(warn);
    assert_eq!(hint, tr!("analysis-target-missing"));
    // Kein Ziel mehr: nichts gezeichnet, kein Absturz.
    s.delete_body(0).unwrap();
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(d.u_lines.is_empty() && d.v_lines.is_empty() && d.comb.teeth.is_empty());
    assert!(strokes_of(&s).is_empty());
    assert!(shape_view::has_warning(&s, id));
}

#[test]
fn hidden_body_draws_nothing() {
    let mut s = cylinder_state();
    let id = add_body_iso(&mut s);
    frame(&mut s);
    let started = s.iso_cache.started;
    assert!(!strokes_of(&s).is_empty());
    s.set_body_hidden(0, true);
    frame(&mut s);
    assert!(drawn_of(&s, id).u_lines.is_empty());
    assert!(strokes_of(&s).is_empty(), "hidden body draws nothing");
    assert!(!shape_view::has_warning(&s, id), "hiding is no warning");
    s.set_body_hidden(0, false);
    frame(&mut s);
    assert!(!strokes_of(&s).is_empty(), "lines come back");
    assert_eq!(s.iso_cache.started, started, "no new job");
}

#[test]
fn memo_drops_entries_of_invisible_owners() {
    let mut s = cylinder_state();
    let id = add_body_iso(&mut s);
    frame(&mut s);
    assert!(shape_view::drawn(&s, Owner::Analysis(id)).is_some());
    s.document.set_analysis_visible(id, false);
    frame(&mut s);
    assert!(shape_view::drawn(&s, Owner::Analysis(id)).is_none());
    assert!(strokes_of(&s).is_empty());
}

#[test]
fn view_reuses_the_targets_the_cache_already_resolved() {
    // `isocurve_cache::update` löst die Ziele auf und merkt sie; die Ansicht baut ihre Linien
    // daraus, ohne dieselben Ziele noch einmal aufzulösen.
    let mut s = cylinder_state();
    let id = add_body_iso(&mut s);
    isocurve_cache::settle(&mut s);
    let before = planora_app::shape_targets::iso_resolutions();
    shape_view::sync(&mut s);
    assert_eq!(
        planora_app::shape_targets::iso_resolutions() - before,
        0,
        "sync resolved the targets again"
    );
    assert!(!drawn_of(&s, id).u_lines.is_empty(), "lines still drawn");
    // Ohne gemerktes Ergebnis (kein `update` gelaufen) fällt die Ansicht auf das Auflösen zurück.
    let mut t = cylinder_state();
    let id = add_body_iso(&mut t);
    shape_view::sync(&mut t);
    assert!(drawn_of(&t, id).u_lines.is_empty(), "nothing computed yet");
}

#[test]
fn edge_comb_pieces_survive_scale_and_selection_changes() {
    // Die Bogenlängentabellen der Kanten rechnet nur, was fehlt: Ein neuer Maßstab und eine
    // weitere Kante lassen die vorhandenen Stücke stehen; eine andere Dichte rechnet alle neu.
    let mut s = cylinder_state();
    let circles: Vec<Id<Edge>> = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(e, _)| e)
        .filter(|&e| edge_comb_piece(&s.bodies[0].solid, e, 20).is_some_and(|p| p.closed))
        .collect();
    assert!(circles.len() >= 2, "a cylinder has two circular edges");
    let make = |s: &AppState, e: Id<Edge>| {
        EdgeRef::from_edge(&s.bodies[0].solid, e, &s.kernel.tolerance).unwrap()
    };
    let (a, b) = (make(&s, circles[0]), make(&s, circles[1]));
    let id = s
        .document
        .add_curvature_comb(CombAnalysisDef::new(vec![a.clone()]));
    assert_ne!(id, 0);
    let before = shape_view::comb_piece_builds();
    frame(&mut s);
    assert_eq!(
        shape_view::comb_piece_builds() - before,
        1,
        "one edge, one piece"
    );
    let first = drawn_of(&s, id);
    // Maßstab: nur die Zähne neu.
    let mut def = s
        .document
        .analysis(id)
        .unwrap()
        .curvature_comb()
        .unwrap()
        .clone();
    def.comb.scale = 2.0;
    s.document.edit_curvature_comb(id, def.clone());
    let before = shape_view::comb_piece_builds();
    frame(&mut s);
    assert_eq!(
        shape_view::comb_piece_builds() - before,
        0,
        "scale reuses the piece"
    );
    let scaled = drawn_of(&s, id);
    assert!(!Arc::ptr_eq(&first, &scaled), "teeth drawn anew");
    // Eine weitere Kante: nur ihr Stück wird gerechnet.
    def.edges.push(b);
    s.document.edit_curvature_comb(id, def.clone());
    let before = shape_view::comb_piece_builds();
    frame(&mut s);
    assert_eq!(
        shape_view::comb_piece_builds() - before,
        1,
        "only the new edge"
    );
    // Eine andere Dichte rechnet alle neu.
    def.comb.density = 30;
    s.document.edit_curvature_comb(id, def);
    let before = shape_view::comb_piece_builds();
    frame(&mut s);
    assert_eq!(
        shape_view::comb_piece_builds() - before,
        2,
        "density changes every piece"
    );
}

#[test]
fn closed_lines_carry_their_first_point_at_the_end() {
    // Das Schließen geschieht beim Bauen, nicht je Bild: Der Strich einer geschlossenen Linie
    // endet schon im ersten Punkt, offene Linien nicht.
    let mut s = cylinder_state();
    let id = add_body_iso(&mut s);
    frame(&mut s);
    let d = drawn_of(&s, id);
    let all = d
        .u_lines
        .iter()
        .zip(&d.closed_u)
        .chain(d.v_lines.iter().zip(&d.closed_v));
    let (mut closed, mut open) = (0, 0);
    for (line, &c) in all {
        // Gerade Linien (Deckel) behalten nur ihre zwei Enden (Task 14).
        assert!(line.len() >= 2);
        if c {
            assert!(line.len() > 2, "a closed line has points");
            closed += 1;
            assert_eq!(
                line.first(),
                line.last(),
                "closed line returns to its start"
            );
        } else {
            open += 1;
            assert_ne!(line.first(), line.last(), "open line stays open");
        }
    }
    assert!(closed > 0 && open > 0, "{closed} closed, {open} open lines");
}

/// Kante zwischen den Flächen `a` und `b` (nach ihren Namen).
fn edge_between(s: &planora_kernel::Solid, a: &str, b: &str) -> Id<Edge> {
    use planora_kernel::blend::topo::{edge_uses, face_name};
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .expect("edge between the faces")
}

#[test]
fn rolling_back_one_face_keeps_the_body_and_the_other_faces() {
    // Ein Würfel mit Verrundung: Die Analyse wählt die Rundungsfläche und eine Würfelfläche.
    // Zurückrollen vor die Verrundung nimmt nur die Rundungsfläche weg: Der Körper bleibt, die
    // andere Fläche wird weiter gezeichnet, das Warnzeichen erscheint; wieder vor: alles da.
    let mut s = AppState::new();
    s.create_box(planora_math::DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s.bodies[0].solid, "Deckel", "Wand 1");
    let fillet = s
        .add_blend(
            0,
            &[e],
            planora_feature::BlendArt::Rundung { radius: 2.0 },
            true,
        )
        .unwrap();
    let refs: Vec<FaceRef> = faces_of(&s, 0)
        .into_iter()
        .filter_map(|f| FaceRef::from_face(&s.bodies[0].solid, f, &s.kernel.tolerance).ok())
        .collect();
    let round = refs
        .iter()
        .find(|r| r.origin == fillet.0)
        .expect("fillet face")
        .clone();
    let flat = refs
        .iter()
        .find(|r| r.origin != fillet.0)
        .expect("box face")
        .clone();
    let def = IsocurveDef::new(vec![SurfaceTarget::Face(round), SurfaceTarget::Face(flat)]);
    let id = add_iso(&mut s, def);
    frame(&mut s);
    assert!(!shape_view::has_warning(&s, id));
    let count = |s: &AppState| {
        let d = drawn_of(s, id);
        d.u_lines.len() + d.v_lines.len()
    };
    let both = count(&s);
    let n = s.document.features().len();
    s.document.set_marker(1).unwrap();
    s.refresh();
    frame(&mut s);
    assert_eq!(s.bodies.len(), 1, "the body stays");
    let rest = count(&s);
    assert!(
        rest > 0 && rest < both,
        "only the lost face is gone: {rest} of {both}"
    );
    assert!(shape_view::has_warning(&s, id), "warning sign appears");
    s.document.set_marker(n).unwrap();
    s.refresh();
    frame(&mut s);
    assert_eq!(count(&s), both, "all faces drawn again");
    assert!(!shape_view::has_warning(&s, id));
}

#[test]
fn comb_hull_of_a_closed_v_line_closes() {
    let mut s = cylinder_state();
    // Nur die Mantelfläche: Auf den Deckeln sind die V-Linien offen.
    let side = faces_of(&s, 0)
        .into_iter()
        .find(|&f| {
            s.bodies[0].solid.faces.get(f).unwrap().surface.kind()
                == planora_kernel::SurfaceKind::Cylinder
        })
        .expect("side face");
    let r = FaceRef::from_face(&s.bodies[0].solid, side, &s.kernel.tolerance).unwrap();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Face(r)]);
    def.uv = IsoUv::V;
    def.comb = Some(planora_feature::CombDef::default());
    let id = add_iso(&mut s, def);
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(
        d.closed_v.iter().all(|&c| c),
        "V lines of a cylinder are circles"
    );
    assert_eq!(d.comb.hulls.len(), d.v_lines.len(), "one hull per line");
    for hull in &d.comb.hulls {
        assert!(hull.len() > 3);
        assert_eq!(hull.first(), hull.last(), "hull of a closed line closes");
    }
}

#[test]
fn row_warning_follows_the_preview_while_editing() {
    // Während die Analyse im Fenster bearbeitet wird, zeigt ihre Zeile die Warnung der Vorschau
    // (die Zeichnung der gespeicherten Eingaben ist ersetzt).
    use planora_app::shape_targets::IsoPreview;
    let mut s = cylinder_state();
    let lost = FaceRef {
        origin: 99_999,
        role: "gone".to_string(),
        hint: planora_math::DVec3::ZERO,
    };
    let id = add_body_iso(&mut s);
    frame(&mut s);
    assert!(!shape_view::has_warning(&s, id));
    // Die Vorschau der bearbeiteten Analyse hat ein verlorenes Ziel.
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(&s, 0))]);
    def.targets.push(SurfaceTarget::Face(lost));
    s.iso_preview = Some(IsoPreview {
        editing: Some(id),
        def,
    });
    frame(&mut s);
    assert!(
        shape_view::has_warning(&s, id),
        "the preview of this analysis warns"
    );
    // Eine Vorschau einer anderen Analyse ändert die Zeile nicht.
    s.iso_preview.as_mut().unwrap().editing = Some(id + 1);
    frame(&mut s);
    assert!(!shape_view::has_warning(&s, id));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "never open together")]
fn both_previews_open_is_a_programming_error() {
    use planora_app::shape_targets::{CombPreview, IsoPreview};
    let mut s = cylinder_state();
    s.iso_preview = Some(IsoPreview {
        editing: None,
        def: IsocurveDef::new(vec![]),
    });
    s.comb_preview = Some(CombPreview {
        editing: None,
        def: CombAnalysisDef::new(vec![]),
    });
    shape_view::sync(&mut s);
}

#[test]
fn straight_iso_lines_of_planar_faces_keep_only_their_ends() {
    // Task 14: Die Rechnung liefert 65 Punkte je Linie, gezeichnet genügen die Enden.
    let mut s = AppState::new();
    s.create_box(planora_math::DVec3::new(10.0, 20.0, 30.0))
        .unwrap();
    let id = add_body_iso(&mut s);
    frame(&mut s);
    let d = drawn_of(&s, id);
    assert!(!d.u_lines.is_empty() && !d.v_lines.is_empty());
    for line in d.u_lines.iter().chain(&d.v_lines) {
        assert_eq!(line.len(), 2, "a straight line keeps two points");
    }
    // Gekrümmte Linien (Zylindermantel) behalten ihre Stützpunkte.
    let mut c = cylinder_state();
    let cid = add_body_iso(&mut c);
    frame(&mut c);
    let cd = drawn_of(&c, cid);
    assert!(cd.u_lines.iter().chain(&cd.v_lines).any(|l| l.len() > 8));
}

/// Weltstriche entstehen einmal je Geometriestand, nicht je Bild: Die Kamera ändert nichts
/// (das Uniform trägt sie), ein neuer Kamm-Maßstab gibt eine neue Version.
#[test]
fn world_strokes_are_built_once_per_geometry_state() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(&s, 0))]);
    def.comb = Some(planora_feature::CombDef::default());
    let id = add_iso(&mut s, def.clone());
    frame(&mut s);
    let a = shape_view::world_strokes(&s).expect("world strokes");
    assert!(!a.segments.is_empty());
    let y = s.camera().yaw() + 0.3;
    s.camera_mut().set_yaw(y);
    shape_view::sync(&mut s);
    assert!(
        Arc::ptr_eq(&a, &shape_view::world_strokes(&s).unwrap()),
        "a moved camera builds nothing"
    );
    def.comb.as_mut().unwrap().scale = 2.0;
    s.document.edit_isocurve(id, def);
    frame(&mut s);
    let b = shape_view::world_strokes(&s).unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    assert_ne!(
        a.version, b.version,
        "a new geometry state has a new version"
    );
    // Ohne sichtbare Analyse gibt es keine Striche.
    s.document.set_analysis_visible(id, false);
    frame(&mut s);
    assert!(shape_view::world_strokes(&s).is_none());
}

/// Je Farbe so viele Strecken, wie die gezeichneten Linien, Zähne und Hüllen hergeben.
#[test]
fn world_segments_match_the_drawn_lines() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(key_of(&s, 0))]);
    def.comb = Some(planora_feature::CombDef::default());
    let id = add_iso(&mut s, def);
    frame(&mut s);
    let d = drawn_of(&s, id);
    let w = shape_view::world_strokes(&s).unwrap();
    let count = |c: [f32; 4]| w.segments.iter().filter(|g| g.color == c).count();
    let segs = |lines: &[Vec<planora_math::DVec3>]| -> usize {
        lines.iter().map(|l| l.len().saturating_sub(1)).sum()
    };
    assert!(segs(&d.u_lines) > 0 && segs(&d.v_lines) > 0);
    assert_eq!(count(stroke_rgba(theme::ISOCURVE_U)), segs(&d.u_lines));
    assert_eq!(count(stroke_rgba(theme::ISOCURVE_V)), segs(&d.v_lines));
    let comb = stroke_rgba(theme::sketch_colors(s.dark).comb);
    assert!(!d.comb.teeth.is_empty() && !d.comb.hulls.is_empty());
    assert_eq!(count(comb), d.comb.teeth.len() + segs(&d.comb.hulls));
    // Breiten wie beim CPU-Weg.
    let (tooth, hull) = (theme::COMB_TOOTH_WIDTH, theme::COMB_HULL_WIDTH);
    let of_width = |wd: f32| {
        w.segments
            .iter()
            .filter(move |g| g.color == comb && g.width_pt == wd)
    };
    assert_eq!(of_width(tooth).count(), d.comb.teeth.len());
    assert_eq!(of_width(hull).count(), segs(&d.comb.hulls));
    assert!(
        w.segments
            .iter()
            .filter(|g| g.color != comb)
            .all(|g| g.width_pt == theme::ISOCURVE_WIDTH && g.flags == 0)
    );
}
