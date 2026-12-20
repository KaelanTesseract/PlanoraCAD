//! TP 10 Paket 3, Task 13 (P3-22): Isokurven und Krümmungskämme enden an der Schnittebene der
//! sichtbaren Querschnittanalyse (eigene Festlegung, F9 nicht belegt). Linienstücke und Hüllen
//! auf der weggeschnittenen Seite fallen weg, ebenso Zähne mit Fußpunkt dort; Skizzen bleiben.
//!
//! Prüfkörper ist ein Zylinder r 5, h 10 (z 0..10), der Querschnitt liegt bei halber Höhe.

use planora_app::isocurve_cache;
use planora_app::shape_view::{self, ShapeDrawn};
use planora_app::sketch_view;
use planora_app::state::{AppState, StandardPlane};
use planora_app::viewport::stroke_view;
use planora_app::zebra::Owner;
use planora_feature::planes::PlaneBase;
use planora_feature::{
    CombAnalysisDef, CombDef, EdgeRef, IsoUv, IsocurveDef, SectionDef, SketchPlane, SurfaceTarget,
    edge_comb_piece,
};
use planora_math::DVec3;
use planora_render::StrokeVertex;

const SCREEN: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));

fn cylinder_state() -> AppState {
    let mut s = AppState::new();
    s.camera_mut().set_viewport(1920.0, 1080.0);
    s.camera_mut().set_iso_view();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.fit_pending = false;
    s
}

/// Ein Bild: Aufträge abwarten, dann die Zeichnung abstimmen.
fn frame(s: &mut AppState) {
    isocurve_cache::settle(s);
    shape_view::sync(s);
}

/// Querschnitt auf XY bei halber Höhe; liefert Ursprung und Normale der weggeschnittenen Seite.
fn add_half_section(s: &mut AppState) -> (DVec3, DVec3) {
    let def = SectionDef {
        offset_mm: 5.0,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    };
    assert_ne!(s.document.add_section(def), 0);
    let a = s.active_section().expect("section is active");
    (a.frame.origin, a.hidden.normalize())
}

/// Abstand zur Ebene mit Vorzeichen, positiv auf der stehenbleibenden Seite.
fn kept_distance(cut: (DVec3, DVec3), p: DVec3) -> f64 {
    -(p - cut.0).dot(cut.1)
}

fn cut_of(s: &AppState, id: u32) -> std::sync::Arc<ShapeDrawn> {
    shape_view::drawn_cut(s, Owner::Analysis(id)).expect("memo entry of the analysis")
}

fn all_points(d: &ShapeDrawn) -> Vec<DVec3> {
    d.u_lines
        .iter()
        .chain(&d.v_lines)
        .chain(&d.comb.hulls)
        .flatten()
        .copied()
        .chain(d.comb.teeth.iter().map(|t| t.0))
        .collect()
}

#[test]
fn isocurves_are_clipped_at_the_section_plane() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(
        s.document.body_key(s.bodies[0].source),
    )]);
    def.uv = IsoUv::U;
    def.comb = Some(CombDef::default());
    let id = s.document.add_isocurve(def);
    assert_ne!(id, 0);
    frame(&mut s);
    let whole = cut_of(&s, id);
    assert!(!whole.u_lines.is_empty(), "U lines are drawn");
    let cut = add_half_section(&mut s);
    frame(&mut s);
    let gone = all_points(&whole)
        .into_iter()
        .filter(|&p| kept_distance(cut, p) < -1e-3)
        .count();
    assert!(gone > 0, "part of the lines lies on the cut side");
    let d = cut_of(&s, id);
    assert!(!d.u_lines.is_empty(), "lines on the kept side stay");
    assert_eq!(d.u_lines.len(), d.closed_u.len());
    assert_eq!(d.v_lines.len(), d.closed_v.len());
    for p in all_points(&d) {
        assert!(
            kept_distance(cut, p) >= -1e-6,
            "point {p} lies on the cut side"
        );
    }
    // Die Linien enden an der Ebene (abgeschnitten, nicht nur ausgedünnt).
    assert!(
        d.u_lines
            .iter()
            .flatten()
            .any(|&p| kept_distance(cut, p).abs() < 1e-6),
        "a line ends at the plane"
    );
    // Ausgeblendet: wieder alles.
    let section = s.active_section().unwrap().id.unwrap();
    s.document.set_analysis_visible(section, false);
    frame(&mut s);
    assert_eq!(*cut_of(&s, id), *whole, "without a section nothing is cut");
}

#[test]
fn comb_teeth_on_the_cut_side_are_dropped() {
    let mut s = cylinder_state();
    let refs: Vec<EdgeRef> = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(e, _)| e)
        .filter(|&e| edge_comb_piece(&s.bodies[0].solid, e, 20).is_some_and(|p| p.closed))
        .map(|e| EdgeRef::from_edge(&s.bodies[0].solid, e, &s.kernel.tolerance).unwrap())
        .collect();
    assert!(refs.len() >= 2, "both circular edges");
    let id = s.document.add_curvature_comb(CombAnalysisDef::new(refs));
    assert_ne!(id, 0);
    frame(&mut s);
    let whole = cut_of(&s, id);
    let cut = add_half_section(&mut s);
    frame(&mut s);
    let d = cut_of(&s, id);
    let kept_feet = whole
        .comb
        .teeth
        .iter()
        .filter(|t| kept_distance(cut, t.0) >= -1e-6)
        .count();
    assert!(
        kept_feet > 0 && kept_feet < whole.comb.teeth.len(),
        "one edge on each side"
    );
    assert_eq!(d.comb.teeth.len(), kept_feet, "teeth on the cut side drop");
    for p in all_points(&d) {
        assert!(kept_distance(cut, p) >= -1e-6, "point {p} is cut away");
    }
    assert!(!d.comb.hulls.is_empty(), "the hull of the kept edge stays");
}

/// Die GPU-Linien der fertigen Skizzen als vergleichbare Bitmuster.
fn sketch_strokes(s: &AppState) -> Vec<[u32; 8]> {
    let mut out: Vec<StrokeVertex> = Vec::new();
    sketch_view::finished_sketch_strokes(s, &stroke_view(s, s.camera(), SCREEN, 1.0), &mut out);
    out.iter()
        .map(|v| {
            let [x, y, z] = v.ndc;
            let [r, g, b, a] = v.color;
            [x, y, z, r, g, b, a, v.edge].map(f32::to_bits)
        })
        .collect()
}

#[test]
fn sketches_are_not_clipped() {
    let mut s = cylinder_state();
    // Senkrechte Skizze (XZ) mit einer Linie quer durch die Schnittebene z = 5 (beide Richtungen
    // der Skizzenachse reichen über die Ebene hinaus).
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(id).unwrap();
    {
        let sk = s.session_sketch_mut().unwrap().1;
        let a = sk.add_point(20.0, -20.0).unwrap();
        let b = sk.add_point(20.0, 20.0).unwrap();
        sk.add_line(a, b).unwrap();
    }
    s.close_sketch();
    frame(&mut s);
    let before = sketch_strokes(&s);
    assert!(!before.is_empty(), "the sketch is drawn");
    add_half_section(&mut s);
    frame(&mut s);
    assert_eq!(sketch_strokes(&s), before, "sketches stay whole");
}

/// Die Weltstriche folgen `cut_drawn`: Linien und Hüllen bleiben ungeschnitten (der Shader
/// schneidet), Zähne tragen `SEGMENT_KEEP_CUT | SEGMENT_CUT_BY_A` und fallen im Shader weg, wenn
/// ihr Fuß auf der weggeschnittenen Seite liegt (hier über `expand_cpu`, den CPU-Spiegel des
/// Shaders). Schlussreview B: Die Schnittebene gehört nicht zum Stand, ein neuer Schnitt baut
/// nichts neu.
#[test]
fn world_teeth_follow_cut_drawn() {
    use planora_render::{SEGMENT_CUT_BY_A, SEGMENT_KEEP_CUT, WorldStrokeUniform, expand_cpu};
    let mut s = cylinder_state();
    let refs: Vec<EdgeRef> = s.bodies[0]
        .solid
        .edges
        .iter()
        .map(|(e, _)| e)
        .filter(|&e| edge_comb_piece(&s.bodies[0].solid, e, 20).is_some_and(|p| p.closed))
        .map(|e| EdgeRef::from_edge(&s.bodies[0].solid, e, &s.kernel.tolerance).unwrap())
        .collect();
    assert!(refs.len() >= 2, "both circular edges");
    let id = s.document.add_curvature_comb(CombAnalysisDef::new(refs));
    assert_ne!(id, 0);
    frame(&mut s);
    let whole = cut_of(&s, id);
    let before = shape_view::world_strokes(&s).unwrap();
    let teeth = |w: &planora_render::WorldStrokes| -> Vec<planora_render::WorldSegment> {
        w.segments
            .iter()
            .filter(|g| g.flags == SEGMENT_KEEP_CUT | SEGMENT_CUT_BY_A)
            .copied()
            .collect()
    };
    // Was der Shader von den Zähnen zeichnet: Strecken, die `expand_cpu` nicht verwirft.
    let drawn_teeth = |s: &AppState, w: &planora_render::WorldStrokes| {
        let u = WorldStrokeUniform::new(
            &stroke_view(s, s.camera(), SCREEN, 1.0),
            shape_view::section_cut(s),
        );
        teeth(w)
            .iter()
            .filter(|g| expand_cpu(g, &u).is_some())
            .count()
    };
    assert_eq!(teeth(&before).len(), whole.comb.teeth.len(), "all teeth");
    assert_eq!(
        drawn_teeth(&s, &before),
        whole.comb.teeth.len(),
        "all drawn"
    );
    add_half_section(&mut s);
    frame(&mut s);
    let cut = cut_of(&s, id);
    let after = shape_view::world_strokes(&s).unwrap();
    assert_eq!(before.version, after.version, "a new cut builds nothing");
    assert!(cut.comb.teeth.len() < whole.comb.teeth.len());
    assert_eq!(
        drawn_teeth(&s, &after),
        cut.comb.teeth.len(),
        "the shader drops the teeth of cut_drawn"
    );
    let hull_segments: usize = whole.comb.hulls.iter().map(|h| h.len() - 1).sum();
    assert_eq!(
        after.segments.len() - teeth(&after).len(),
        hull_segments,
        "hulls stay whole for the shader"
    );
}

/// Schlussreview B: Schnitt verschieben (Abstand ändern) und Schnitt aus behalten die Version der
/// Weltstriche; nur eine geänderte Zeichnung gibt eine neue.
#[test]
fn moving_the_cut_keeps_the_world_version() {
    let mut s = cylinder_state();
    let mut def = IsocurveDef::new(vec![SurfaceTarget::Body(
        s.document.body_key(s.bodies[0].source),
    )]);
    def.comb = Some(CombDef::default());
    assert_ne!(s.document.add_isocurve(def), 0);
    frame(&mut s);
    let first = shape_view::world_strokes(&s).unwrap().version;
    let base = SectionDef::new(PlaneBase::Standard(StandardPlane::XY));
    let section = s.document.add_section(SectionDef {
        offset_mm: 5.0,
        ..base.clone()
    });
    assert_ne!(section, 0);
    frame(&mut s);
    assert_eq!(shape_view::world_strokes(&s).unwrap().version, first);
    for offset in [2.0, 7.5, 9.0] {
        let def = SectionDef {
            offset_mm: offset,
            ..base.clone()
        };
        s.document.edit_section(section, def);
        let cut = shape_view::section_cut(&s).expect("section is active");
        assert!((cut.0.z - offset).abs() < 1e-9, "the cut moved: {cut:?}");
        frame(&mut s);
        assert_eq!(
            shape_view::world_strokes(&s).unwrap().version,
            first,
            "offset {offset}"
        );
    }
    s.document.set_analysis_visible(section, false);
    frame(&mut s);
    assert_eq!(shape_view::world_strokes(&s).unwrap().version, first);
}
