//! Zeichnungen modellierter Gewinde (TP 11 Etappe 3): Die Schraubenkanten erscheinen, die Nähte
//! zwischen den Abschnitten der Gewindeflächen nicht. Der Kernel teilt jede Fläche in zwei je Gang.

use planora_drawing::centerline::CenterSource;
use planora_drawing::section::SectionPlane;
use planora_drawing::stroke::{Stroke, StrokeOrigin, edge_strokes, extent_of};
use planora_drawing::{
    Basis, DrawBody, DrawError, ViewKind, ViewLines, Visibility, compute_section, compute_view,
};
use planora_exchange::Progress;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread, thread_seams};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};

/// M10x1,5 außen (6g).
const M10: ThreadForm = ThreadForm {
    crest: 4.925,
    root: 4.0705,
    flank: 4.464,
    pitch: 1.5,
    half_angle: PI / 6.0,
    right_handed: true,
};

/// Bolzen mit `turns` Gängen auf voller Länge.
fn bolt(turns: u32) -> Solid {
    let length = f64::from(turns) * M10.pitch;
    let mut s = AnalyticKernel::default()
        .make_cylinder(M10.crest, length)
        .unwrap();
    s.assign_origin(1);
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = s.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form: M10,
        start: 0.0,
        end: length,
    };
    insert_thread(&s, wall, &cut, &Tolerance::default(), None).unwrap()
}

/// Der Bolzen mit einem Querloch Ø 2 entlang x in der Höhe `z`.
fn drilled(s: &Solid, z: f64) -> Solid {
    let k = AnalyticKernel::default();
    let across =
        DMat4::from_translation(DVec3::new(-10.0, 0.0, z)) * DMat4::from_rotation_y(PI / 2.0);
    let tool = k.make_cylinder(1.0, 20.0).unwrap().transformed(&across);
    k.boolean(s, &tool.unwrap(), BoolOp::Difference).unwrap()
}

fn body(solid: &Solid) -> DrawBody<'_> {
    DrawBody {
        name: "Bolzen".into(),
        solid,
    }
}

/// Kante des Strichs, wenn er eine ist.
fn edge_of(s: &Stroke) -> Option<Id<Edge>> {
    match s.origin {
        StrokeOrigin::Edge { edge, .. } => Some(Id::from_index(edge)),
        StrokeOrigin::Silhouette { .. } => None,
    }
}

/// Eine Schraubenkante: Freiform, und ihre Enden liegen verschieden hoch.
fn is_helix(e: &Edge) -> bool {
    matches!(e.curve, Curve::Nurbs(_))
        && (e.curve.point(e.t0).z - e.curve.point(e.t1).z).abs() > 0.1
}

/// Nähte und Schraubenkanten unter den Strichen `strokes` des Körpers `s`.
fn seams_and_helices<'a>(s: &Solid, strokes: impl Iterator<Item = &'a Stroke>) -> (usize, usize) {
    let seams = thread_seams(s);
    assert!(!seams.is_empty(), "der Körper hat Nähte");
    let (mut n, mut helices) = (0, 0);
    for e in strokes.filter_map(edge_of) {
        n += usize::from(seams.contains(&e));
        helices += usize::from(!seams.contains(&e) && is_helix(&s.edges[e]));
    }
    (n, helices)
}

fn shown(v: &ViewLines, vis: Visibility) -> impl Iterator<Item = &Stroke> {
    let pieces = v.pieces.iter().filter(move |p| p.vis == vis);
    pieces.map(|p| &v.strokes[p.stroke])
}

#[test]
fn twenty_turns_have_no_seam_strokes() {
    let s = bolt(20);
    assert_eq!(thread_seams(&s).len(), 160);
    let bodies = [body(&s)];
    let basis = Basis::of(ViewKind::Front);
    let strokes = edge_strokes(&bodies, &basis, extent_of(&bodies)).unwrap();
    // Vier Schraubenkanten je Abschnitt, 41 Abschnitte.
    assert_eq!(seams_and_helices(&s, strokes.iter()), (0, 4 * 41));
}

#[test]
fn a_thread_with_a_cross_hole_has_no_seam_strokes() {
    let s = drilled(&bolt(6), 4.6);
    let bodies = [body(&s)];
    let basis = Basis::of(ViewKind::Front);
    let strokes = edge_strokes(&bodies, &basis, extent_of(&bodies)).unwrap();
    let (seams, helices) = seams_and_helices(&s, strokes.iter());
    assert_eq!(seams, 0);
    assert!(helices >= 4 * 13, "{helices}");
}

/// Sichtbare und verdeckte Kanten und die Mittelkreuze der ganzen Ansicht (wenige Gänge, weil die
/// Sichtprüfung an Gewinden lange rechnet).
#[track_caller]
fn assert_view(turns: u32, kind: ViewKind) {
    let s = bolt(turns);
    let v = compute_view(&[body(&s)], kind, &Progress::new()).unwrap();
    for vis in [Visibility::Visible, Visibility::Hidden] {
        let (seams, helices) = seams_and_helices(&s, shown(&v, vis));
        assert_eq!(seams, 0, "{vis:?}");
        assert!(helices > 0, "{vis:?}");
    }
    let seams = thread_seams(&s);
    for line in &v.centerlines {
        if let CenterSource::Circle { edge, .. } = line.source {
            assert!(!seams.contains(&Id::from_index(edge)), "{line:?}");
        }
    }
}

#[test]
fn a_side_view_shows_turns_without_seams() {
    assert_view(4, ViewKind::Front);
}

#[test]
fn a_top_view_shows_turns_without_seams() {
    assert_view(2, ViewKind::Top);
}

/// Nur die Kantenstriche einer Ansicht, ohne Umrisse und Sichtprüfung: So bleibt die lange Schraube
/// bezahlbar.
fn edges_only(bodies: &[DrawBody], kind: ViewKind, _: &Progress) -> Result<ViewLines, DrawError> {
    let (basis, extent) = (Basis::of(kind), extent_of(bodies));
    Ok(ViewLines {
        kind,
        strokes: edge_strokes(bodies, &basis, extent)?,
        basis,
        extent,
        pieces: Vec::new(),
        bbox: ((0.0, 0.0), (0.0, 0.0)),
        centerlines: Vec::new(),
        dropped_splits: 0,
    })
}

#[test]
fn a_long_section_has_no_seam_strokes() {
    let s = bolt(20);
    for offset in [0.0, 1.3] {
        let plane = SectionPlane {
            kind: ViewKind::Front,
            offset,
        };
        let cut = compute_section(&[body(&s)], &plane, edges_only, &Progress::new()).unwrap();
        let strokes = cut.lines.strokes.iter();
        let (seams, helices) = seams_and_helices(&cut.data.solids[0], strokes);
        assert_eq!(seams, 0, "{offset}");
        assert!(helices >= 4 * 20, "{offset}: {helices}");
    }
}

/// Der Längsschnitt durch die Achse: Umriss mit Zähnen, dahinter die Gänge ohne Nähte.
#[test]
fn a_section_shows_turns_without_seams() {
    let s = bolt(3);
    let plane = SectionPlane {
        kind: ViewKind::Front,
        offset: 0.0,
    };
    let cut = compute_section(&[body(&s)], &plane, compute_view, &Progress::new()).unwrap();
    let [half] = &cut.data.solids[..] else {
        panic!("{} Stücke", cut.data.solids.len())
    };
    let (seams, helices) = seams_and_helices(half, cut.lines.strokes.iter());
    assert_eq!(seams, 0);
    assert!(helices > 0);
    // Eine Schnittfläche; ihr Rand hat je Gang und Seite Spitze, Grund und zwei Flanken.
    let [region] = &cut.data.regions[..] else {
        panic!("{} Schnittflächen", cut.data.regions.len())
    };
    assert_eq!(region.loops.len(), 1);
    assert!(
        region.loops[0].len() >= 2 * 3 * 4,
        "{}",
        region.loops[0].len()
    );
}
