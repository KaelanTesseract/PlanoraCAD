//! Zeichnungen modellierter Gewinde (TP 11 Etappe 3): Die Schraubenkanten erscheinen, die Nähte
//! zwischen den Abschnitten der Gewindeflächen nicht. Der Kernel teilt jede Fläche in zwei je Gang.

use planora_drawing::centerline::CenterSource;
use planora_drawing::raycast::{Caster, Ray, Scene};
use planora_drawing::section::SectionPlane;
use planora_drawing::stroke::{Stroke, StrokeOrigin, edge_strokes, extent_of};
use planora_drawing::visibility::sample_visibility;
use planora_drawing::{
    Basis, DrawBody, DrawError, ViewKind, ViewLines, Visibility, compute_section, compute_view,
};
use planora_exchange::Progress;
use planora_kernel::nurbs_surface::ray_tree::live_bytes;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread, thread_seams};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};
use std::collections::HashSet;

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

/// Randkanten eines Querlochs Ø 2 entlang x in der Höhe `z`: Beide Enden und die Mitte liegen auf
/// seiner Wand.
fn hole_rim(s: &Solid, z: f64) -> Vec<Id<Edge>> {
    let on_wall = |p: DVec3| ((p.y.hypot(p.z - z)) - 1.0).abs() < 1e-3;
    s.edges
        .iter()
        .filter(|(_, e)| {
            [e.t0, 0.5 * (e.t0 + e.t1), e.t1]
                .iter()
                .all(|t| on_wall(e.curve.point(*t)))
        })
        .map(|(id, _)| id)
        .collect()
}

/// Am Querloch zeichnet die Ansicht den Rand des Lochs, sichtbar vorn und verdeckt hinten.
#[test]
fn a_cross_hole_shows_its_rim() {
    let z = 3.1;
    let s = drilled(&bolt(4), z);
    let rim = hole_rim(&s, z);
    assert!(rim.len() >= 8, "Rand auf beiden Seiten: {}", rim.len());
    let v = compute_view(&[body(&s)], ViewKind::Isometric, &Progress::new()).unwrap();
    for vis in [Visibility::Visible, Visibility::Hidden] {
        let edges: HashSet<_> = shown(&v, vis).filter_map(edge_of).collect();
        let n = rim.iter().filter(|e| edges.contains(e)).count();
        assert!(n >= 2, "{vis:?}: {n} von {}", rim.len());
    }
}

/// Außer den Nähten wird jede Kante gezeichnet, auch am Auslauf des Gewindes und am Querloch.
#[test]
fn every_edge_but_the_seams_is_a_stroke() {
    let mut short = AnalyticKernel::default()
        .make_cylinder(M10.crest, 12.0)
        .unwrap();
    short.assign_origin(1);
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = short.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form: M10,
        start: 0.0,
        end: 7.5,
    };
    let short = insert_thread(&short, wall, &cut, &Tolerance::default(), None).unwrap();
    for s in [short, drilled(&bolt(4), 3.1)] {
        let bodies = [body(&s)];
        let basis = Basis::of(ViewKind::Front);
        let strokes = edge_strokes(&bodies, &basis, extent_of(&bodies)).unwrap();
        let drawn: HashSet<_> = strokes.iter().filter_map(edge_of).collect();
        let seams = thread_seams(&s);
        // Gerade Kanten am Gewinde sind nur die Nähte glatter Zylinder (kein Strich).
        for (id, e) in s.edges.iter() {
            let hidden = seams.contains(&id) || matches!(e.curve, Curve::Line { .. });
            assert!(drawn.contains(&id) != hidden, "{id:?} {:?}", e.curve);
        }
    }
}

/// Szene ohne die Abkürzung [`Caster::cast_face`]: jeder Strahl gegen alle Flächen.
struct Plain<'a>(&'a Scene);

impl Caster for Plain<'_> {
    fn cast(&self, origin: DVec3, dir: DVec3, min_s: f64) -> Ray {
        self.0.cast(origin, dir, min_s)
    }
}

/// Fragt die Sichtprüfung nach dem ersten verdeckenden Treffer zuerst nur dessen Fläche, urteilt
/// sie wie mit acht vollen Strahlen.
#[test]
fn asking_the_blocking_face_first_changes_no_answer() {
    let s = drilled(&bolt(2), 1.6);
    let bodies = [body(&s)];
    let extent = extent_of(&bodies);
    let scene = Scene::new(&bodies, extent, &Progress::new()).unwrap();
    let mut answers = [0; 3];
    for kind in [ViewKind::Front, ViewKind::Top, ViewKind::Isometric] {
        let basis = Basis::of(kind);
        for (_, e) in s.edges.iter() {
            for f in [0.21, 0.5, 0.83] {
                let p = e.curve.point(e.t0 + f * (e.t1 - e.t0));
                for own in [vec![], vec![0, 3, 7]] {
                    let fast = sample_visibility(&scene, &basis, p, &own, 0, extent);
                    let full = sample_visibility(&Plain(&scene), &basis, p, &own, 0, extent);
                    assert_eq!(fast, full, "{kind:?} {p:?}");
                    answers[fast.map_or(2, usize::from)] += 1;
                }
            }
        }
    }
    assert!(answers[0] > 100 && answers[1] > 50, "{answers:?}");
}

/// Die gemerkten Flickenunterteilungen leben nur in der Ansicht: Nach Erfolg und nach Abbruch ist
/// nichts mehr belegt. Der Abbruch greift zügig, auch mitten in der Rechnung.
#[test]
fn a_view_frees_its_memory_also_when_cancelled() {
    let s = bolt(8);
    let before = live_bytes().0;
    compute_view(&[body(&s)], ViewKind::Top, &Progress::new()).unwrap();
    assert_eq!(live_bytes().0, before);
    assert!(live_bytes().1 > 1 << 20, "der Speicher wurde benutzt");
    let mut stopped = 0;
    for wait in [20, 200, 600, 1200] {
        let progress = std::sync::Arc::new(Progress::new());
        let other = progress.clone();
        let timer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            other.cancel();
            std::time::Instant::now()
        });
        let r = compute_view(&[body(&s)], ViewKind::Front, &progress);
        let end = std::time::Instant::now();
        let asked = timer.join().unwrap();
        assert_eq!(live_bytes().0, before);
        if r.is_err() {
            assert!(matches!(r, Err(DrawError::Cancelled)), "{r:?}");
            // Gemessen unter 0,1 s; großzügig für belastete Rechner.
            let late = end.saturating_duration_since(asked).as_secs_f64();
            println!("Abbruch nach {wait} ms: {late:.3} s");
            assert!(late < 3.0, "{late} s");
            stopped += 1;
        }
    }
    assert!(stopped > 0);
}

/// Größter Speicher der gemerkten Unterteilungen je Ansicht (`RAY_STORE_BYTES`, eine Teilung
/// Zuschlag).
const STORE_LIMIT: usize = (256 << 20) + (64 << 10);

/// Messtest: 20 Gänge M10 von vorn, oben und räumlich. Grenzwert je Ansicht: das Doppelte der
/// ersten Messung nach dem Beschleunigen (6,3 s, 5,6 s und 7,2 s neben einem anderen Lauf; davor
/// 31 s, 779 s und 262 s).
#[test]
#[ignore = "Messtest: --release -- --ignored"]
fn twenty_turns_are_drawn_in_seconds() {
    let s = bolt(20);
    let mut slow = Vec::new();
    for (kind, limit) in [
        (ViewKind::Front, 12.6),
        (ViewKind::Top, 11.2),
        (ViewKind::Isometric, 14.4),
    ] {
        let start = std::time::Instant::now();
        compute_view(&[body(&s)], kind, &Progress::new()).unwrap();
        let used = start.elapsed().as_secs_f64();
        println!("{kind:?}: {used:.2} s");
        if used > limit {
            slow.push((kind, used, limit));
        }
    }
    let peak = live_bytes().1;
    println!("gemerkte Unterteilungen: höchstens {} MB", peak >> 20);
    assert!(peak <= STORE_LIMIT);
    assert!(slow.is_empty(), "{slow:?}");
}
