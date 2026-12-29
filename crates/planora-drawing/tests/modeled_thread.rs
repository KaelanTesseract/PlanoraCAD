//! Zeichnungen modellierter Gewinde (TP 11 Etappe 3): Die Schraubenkanten erscheinen, die Nähte
//! zwischen den Abschnitten der Gewindeflächen nicht. Der Kernel teilt jede Fläche in zwei je Gang.

#[path = "common/bolt.rs"]
mod bolt;

use bolt::{M10, bolt, drilled};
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
use planora_kernel::thread_form::{ThreadCut, insert_thread, is_thread_flank, thread_seams};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Tolerance};
use planora_mesh::{TessellationOptions, tessellate};
use std::collections::HashSet;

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
/// nichts mehr belegt. Der Abbruch greift zügig, auch mitten in der Rechnung. Quer zur Achse ungleich
/// skaliert sind die Flanken keine Schraubenflächen mehr; nur dann teilt die Ansicht noch Flicken.
#[test]
fn a_view_frees_its_memory_also_when_cancelled() {
    let factors = DVec3::new(1.3, 1.0, 1.0);
    let s = bolt(8).scaled(DVec3::ZERO, factors).unwrap();
    let before = live_bytes().0;
    compute_view(&[body(&s)], ViewKind::Top, &Progress::new()).unwrap();
    assert_eq!(live_bytes().0, before);
    assert!(live_bytes().1 > 1 << 20, "der Speicher wurde benutzt");
    let mut stopped = 0;
    for wait in [20, 200, 600, 1200] {
        let late = late_after_cancel(&s, wait);
        assert_eq!(live_bytes().0, before);
        if let Some(late) = late {
            // Gemessen unter 0,1 s; großzügig für belastete Rechner.
            println!("Abbruch nach {wait} ms: {late:.3} s");
            assert!(late < 3.0, "{late} s");
            stopped += 1;
        }
    }
    assert!(stopped > 0);
}

/// Der Körper, um `degrees` um x gekippt.
fn tilted(s: &Solid, degrees: f64) -> Solid {
    s.transformed(&DMat4::from_rotation_x(degrees.to_radians()))
        .unwrap()
}

/// Steht die Achse des Gewindes schräg zum Blatt, geht die Ansicht, und keine Umrisslinie fehlt: Wo in
/// einem Dreieck des Netzes die Normale von vorn nach hinten wechselt, verläuft ein Strich.
#[test]
fn tilted_threads_have_their_whole_outline() {
    let straight = bolt(1);
    for degrees in [2.0, 15.0, 28.0, 45.0] {
        let s = tilted(&straight, degrees);
        let v = compute_view(&[body(&s)], ViewKind::Front, &Progress::new())
            .unwrap_or_else(|e| panic!("{degrees}°: {e:?}"));
        let line: Vec<DVec3> = v
            .strokes
            .iter()
            .flat_map(|st| {
                (0..=200).map(|i| st.point(st.t0 + (st.t1 - st.t0) * f64::from(i) / 200.0))
            })
            .collect();
        let options = TessellationOptions {
            chord_tolerance: 0.02,
        };
        let mesh = tessellate(&s, &options).unwrap();
        let mut turns = 0;
        for r in &mesh.face_ranges {
            let f = &s.faces[r.face];
            if !is_thread_flank(&f.surface, f.tag.as_ref()) {
                continue;
            }
            let indices = &mesh.indices[r.first_index as usize..][..r.index_count as usize];
            for t in indices.chunks(3) {
                let p = [0, 1, 2].map(|k| mesh.positions[t[k] as usize]);
                let g = [0, 1, 2].map(|k| mesh.normals[t[k] as usize].dot(v.basis.d));
                let size = p[0]
                    .distance(p[1])
                    .max(p[1].distance(p[2]))
                    .max(p[2].distance(p[0]));
                // Deutlich auf beiden Seiten, damit die Rundung der Netzpunkte nicht mitredet.
                if g.iter().any(|g| *g > 0.01) && g.iter().any(|g| *g < -0.01) {
                    turns += 1;
                    let c = (p[0] + p[1] + p[2]) / 3.0;
                    let near = line
                        .iter()
                        .map(|q| q.distance(c))
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        near <= size + 0.05,
                        "{degrees}°: {c} liegt {near} neben jedem Strich"
                    );
                }
            }
        }
        println!("{degrees}°: {turns} Dreiecke am Umriss");
        // Nahe am Flankenwinkel (30°) wechselt die Normale nur noch flach.
        assert!(turns > 10 || degrees > 20.0, "{degrees}°: {turns}");
    }
}

/// Zeit vom Abbruch nach `wait` ms bis zum Ende der Ansicht; `None`, wenn sie vorher fertig war.
fn late_after_cancel(s: &Solid, wait: u64) -> Option<f64> {
    let progress = std::sync::Arc::new(Progress::new());
    let other = progress.clone();
    let timer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        other.cancel();
        std::time::Instant::now()
    });
    let r = compute_view(&[body(s)], ViewKind::Front, &progress);
    let end = std::time::Instant::now();
    let asked = timer.join().unwrap();
    r.is_err().then(|| {
        assert!(matches!(r, Err(DrawError::Cancelled)), "{r:?}");
        end.saturating_duration_since(asked).as_secs_f64()
    })
}

/// Abbrechen greift auch in den langsamsten Ansichten: kaum gekippt und genau längs der Flanke (30°),
/// wo jeder Strahl dicht an der Fläche entlangläuft.
#[test]
fn slow_tilted_views_stop_at_once() {
    let straight = bolt(4);
    for degrees in [0.5, 30.0] {
        let s = tilted(&straight, degrees);
        for wait in [300, 1500] {
            let late = late_after_cancel(&s, wait);
            println!("{degrees}° nach {wait} ms: {late:?}");
            // Gemessen unter 0,4 s; großzügig für belastete Rechner.
            assert!(late.is_none_or(|t| t < 3.0), "{degrees}°: {late:?}");
            assert!(late.is_some() || degrees < 30.0);
        }
    }
}

/// Größter Speicher der gemerkten Unterteilungen je Ansicht (`RAY_STORE_BYTES`, eine Teilung
/// Zuschlag).
const STORE_LIMIT: usize = (256 << 20) + (64 << 10);

/// Messtest: Bolzen M10 mit 4 Gängen, um x gekippt, von vorn. Grenzwert je Winkel: das Doppelte der
/// Messung (1,0 s, 3,4 s, 6,7 s und 1,9 s am 27.12.2026).
#[test]
#[ignore = "Messtest: --release -- --ignored"]
fn tilted_bolts_are_drawn_in_seconds() {
    let straight = bolt(4);
    let mut slow = Vec::new();
    for (degrees, limit) in [(0.5, 2.0), (15.0, 6.7), (28.0, 13.4), (45.0, 3.8)] {
        let s = tilted(&straight, degrees);
        let start = std::time::Instant::now();
        compute_view(&[body(&s)], ViewKind::Front, &Progress::new()).unwrap();
        let used = start.elapsed().as_secs_f64();
        println!("{degrees}°: {used:.2} s");
        if used > limit {
            slow.push((degrees, used, limit));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}

/// Messtest: 20 Gänge M10 von vorn, oben und räumlich. Grenzwert je Ansicht: das Doppelte der Messung
/// ohne anderen Lauf (4,2 s, 3,7 s und 5,2 s am 27.12.2026); vor dem Beschleunigen 31 s, 779 s und 262 s.
#[test]
#[ignore = "Messtest: --release -- --ignored"]
fn twenty_turns_are_drawn_in_seconds() {
    let s = bolt(20);
    let mut slow = Vec::new();
    for (kind, limit) in [
        (ViewKind::Front, 8.4),
        (ViewKind::Top, 7.5),
        (ViewKind::Isometric, 10.4),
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

/// Blick genau längs der Flanke (T-B16): Die Achse ist um den halben Flankenwinkel gekippt, die Flanke
/// steht an einer Stelle jedes Gangs genau auf der Kante. Die Ansicht geht, sichtbare Schraubenkanten
/// und Umrisse sind da.
#[test]
fn a_view_along_the_flank_is_drawn() {
    let straight = bolt(1);
    for degrees in [30.0, -30.0] {
        let s = tilted(&straight, degrees);
        let v = compute_view(&[body(&s)], ViewKind::Front, &Progress::new())
            .unwrap_or_else(|e| panic!("{degrees}°: {e:?}"));
        for vis in [Visibility::Visible, Visibility::Hidden] {
            let (seams, helices) = seams_and_helices(&s, shown(&v, vis));
            assert_eq!(seams, 0, "{degrees}° {vis:?}");
            assert!(helices > 0, "{degrees}° {vis:?}");
        }
    }
}

/// Messtest zu T-B16 und T-B17: Ansichten längs der Flanke und viele Gänge. Mit `PLANORA_VIEWS=<Ordner>`
/// schreibt er die Stücke jeder Ansicht als Text dorthin (zum Vergleich zweier Fassungen).
#[test]
#[ignore = "Messtest: --release -- --ignored"]
fn views_along_the_flank_and_of_many_turns_are_timed() {
    let out = std::env::var_os("PLANORA_VIEWS").map(std::path::PathBuf::from);
    let only = std::env::var("PLANORA_ONLY").unwrap_or_default();
    let mut cases = Vec::new();
    for degrees in [0.0, 0.5, 15.0, 27.5, 28.0, 29.9, 30.0, 45.0, 60.0] {
        cases.push((4, degrees, ViewKind::Front));
    }
    for turns in [4, 20, 50, 100, 200] {
        cases.push((turns, 0.0, ViewKind::Top));
    }
    for turns in [4, 20] {
        cases.push((turns, 0.0, ViewKind::Isometric));
    }
    cases.push((20, 0.0, ViewKind::Front));
    for (turns, degrees, kind) in cases {
        let name = format!("{turns}-{degrees}-{kind:?}");
        if !only.is_empty() && !only.split(',').any(|o| o == name) {
            continue;
        }
        let s = tilted(&bolt(turns), degrees);
        let start = std::time::Instant::now();
        let v = compute_view(&[body(&s)], kind, &Progress::new());
        let used = start.elapsed().as_secs_f64();
        match v {
            Ok(v) => {
                println!("{name}: {used:.2} s, {} Stücke", v.pieces.len());
                if let Some(dir) = &out {
                    let mut text = String::new();
                    for p in &v.pieces {
                        let st = &v.strokes[p.stroke];
                        let q = |t: f64| v.basis.project(st.point(t));
                        let (a, m, b) = (q(p.t0), q(0.5 * (p.t0 + p.t1)), q(p.t1));
                        text += &format!(
                            "{:?} {:?} {:.6} {:.6} | {:.4} {:.4} | {:.4} {:.4} | {:.4} {:.4}\n",
                            p.vis, st.origin, p.t0, p.t1, a.x, a.y, m.x, m.y, b.x, b.y
                        );
                    }
                    std::fs::write(dir.join(format!("{name}.txt")), text).unwrap();
                }
            }
            Err(e) => println!("{name}: {used:.2} s, {e:?}"),
        }
    }
}
