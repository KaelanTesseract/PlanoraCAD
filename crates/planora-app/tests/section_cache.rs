//! Querschnittanalyse 10c, Task 7: Die genauen Konturen rechnet ein Hintergrundjob, nie während
//! des Ziehens, nach Feldänderungen entprellt, sofort nach Loslassen, Einblenden und
//! Modelländerung. Veraltete Ergebnisse werden verworfen; nicht rechenbare Körper zählen als
//! „nicht verfügbar“, ohne die anderen zu verdecken.
//!
//! Prüfkörper ist ein Quader 40 × 20 × 10 im Ursprung (z 0..10).

mod common;

use planora_app::history_bar;
use planora_app::section_analysis::ActiveSection;
use planora_app::section_cache::{BodyContour, SECTION_DEBOUNCE, SectionCache, section_workers};
use planora_app::state::{AppState, StandardPlane};
use planora_feature::planes::PlaneBase;
use planora_feature::{FeatureKind, SectionDef};
use planora_kernel::{Kernel, Profile, ProfileLoop, Segment, Solid, extrude, revolve};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use planora_measure::{ContourError, section_contour};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn with_box() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::new(40.0, 20.0, 10.0)).unwrap();
    s
}

fn xy(offset: f64) -> SectionDef {
    SectionDef {
        offset_mm: offset,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    }
}

/// Legt einen Querschnitt an und gibt seine Kennung.
fn add(s: &mut AppState, def: SectionDef) -> u32 {
    s.document.add_section(def)
}

fn want(s: &AppState) -> ActiveSection {
    s.active_section().expect("Querschnitt aktiv")
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn no_job_starts_while_dragging() {
    let mut s = with_box();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    let t0 = Instant::now();
    for i in 0..60u32 {
        s.document.edit_section(id, xy(1.0 + f64::from(i) * 0.1));
        let w = want(&s);
        cache.update(&s, Some(&w), true, t0 + ms(u64::from(i) * 300));
        assert!(cache.result().is_none());
    }
    assert_eq!(cache.started, 0);
}

#[test]
fn job_starts_on_release() {
    let mut s = with_box();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    let t0 = Instant::now();
    // Eingeblendet: sofort gerechnet.
    cache.update(&s, Some(&want(&s)), false, t0);
    assert_eq!(cache.started, 1);
    cache.settle();
    assert!(cache.result().is_some());
    // Ziehen: laufende und fertige Ergebnisse verschwinden.
    s.document.edit_section(id, xy(4.0));
    cache.update(&s, Some(&want(&s)), true, t0 + ms(10));
    assert!(cache.result().is_none());
    assert_eq!(cache.started, 1);
    // Loslassen am selben Ort: sofort, ohne Entprellen.
    cache.update(&s, Some(&want(&s)), false, t0 + ms(11));
    assert_eq!(cache.started, 2);
    cache.settle();
    let r = cache.result().expect("Kontur nach dem Loslassen");
    assert!((r.frame.origin.z - 4.0).abs() < 1e-9);
    match &r.bodies[&0] {
        BodyContour::Exact(c) => {
            assert_eq!(c.edges.len(), 4);
            assert_eq!(c.regions.len(), 1);
        }
        _ => panic!("Quader muss genau sein"),
    }
    assert_eq!(cache.unavailable(), 0);
    assert!(!cache.contour_paths().is_empty());
}

#[test]
fn field_change_waits_for_debounce() {
    assert_eq!(SECTION_DEBOUNCE, ms(150));
    let mut s = with_box();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    let t0 = Instant::now();
    cache.update(&s, Some(&want(&s)), false, t0);
    cache.settle();
    assert_eq!(cache.started, 1);

    s.document.edit_section(id, xy(6.0));
    let w = want(&s);
    let t1 = t0 + ms(1000);
    cache.update(&s, Some(&w), false, t1);
    assert!(cache.result().is_none(), "alte Kontur an falscher Stelle");
    assert!(cache.busy(), "Start steht noch aus: neu zeichnen");
    cache.update(&s, Some(&w), false, t1 + ms(100));
    cache.update(&s, Some(&w), false, t1 + ms(149));
    assert_eq!(cache.started, 1);
    // Eine weitere Änderung innerhalb der Frist schiebt den Start hinaus.
    s.document.edit_section(id, xy(7.0));
    let w = want(&s);
    let t2 = t1 + ms(149);
    cache.update(&s, Some(&w), false, t2);
    cache.update(&s, Some(&w), false, t2 + ms(149));
    assert_eq!(cache.started, 1);
    cache.update(&s, Some(&w), false, t2 + ms(150));
    assert_eq!(cache.started, 2);
    cache.settle();
    assert!((cache.result().unwrap().frame.origin.z - 7.0).abs() < 1e-9);
}

#[test]
fn stale_result_is_dropped() {
    // Ebene geändert, während der Job läuft.
    let mut s = with_box();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(200);
    let t0 = Instant::now();
    cache.update(&s, Some(&want(&s)), false, t0);
    assert!(cache.busy());
    s.document.edit_section(id, xy(6.0));
    cache.update(&s, Some(&want(&s)), false, t0 + ms(1));
    cache.settle();
    assert!(cache.result().is_none());

    // Fertiges Ergebnis, dann Modelländerung: bis zum neuen Ergebnis keins.
    let mut s = with_box();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, t0);
    std::thread::sleep(ms(100)); // das Ergebnis liegt bereit, ist aber nicht abgeholt
    s.create_cylinder(5.0, 20.0).unwrap();
    cache.delay = ms(300);
    cache.update(&s, Some(&want(&s)), false, t0 + ms(1));
    assert_eq!(
        cache.started, 3,
        "nach Modelländerung sofort, je Körper ein Auftrag"
    );
    assert!(cache.result().is_none());
    cache.settle();
    assert_eq!(cache.result().unwrap().bodies.len(), 2);

    // Marker zurück: der Zylinder fällt weg, das alte Ergebnis gilt nicht mehr.
    history_bar::move_marker(&mut s, 1).unwrap();
    cache.update(&s, Some(&want(&s)), false, t0 + ms(2));
    assert_eq!(cache.started, 4);
    assert!(cache.result().is_none());
    cache.settle();
    assert_eq!(cache.result().unwrap().bodies.len(), 1);
}

#[test]
fn contours_hidden_until_job_done() {
    let mut s = with_box();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(200);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert!(cache.busy());
    assert!(cache.result().is_none());
    assert!(cache.contour_paths().is_empty());
    cache.settle();
    assert!(!cache.busy());
    assert!(cache.result().is_some());
    assert!(!cache.contour_paths().is_empty());
    // Ausgeblendet: nichts mehr.
    cache.update(&s, None, false, Instant::now());
    assert!(cache.result().is_none());
    assert!(cache.contour_paths().is_empty());
}

fn moved(s: &AppState, solid: &Solid, by: DVec3) -> Solid {
    s.kernel
        .transform(solid, &DMat4::from_translation(by))
        .unwrap()
}

/// Ersetzt den Körper `j` durch `solid` mit der Hülle `bounds`.
fn replace(s: &mut AppState, j: usize, solid: Solid, bounds: (DVec3, DVec3)) {
    s.bodies[j].solid = std::sync::Arc::new(solid);
    s.bodies[j].bounds = bounds;
    s.bodies_revision += 1;
}

/// Körper aus `partial_contour_keeps_open_edges` (planora-measure): 20 × 20 in xy, die rechte
/// Seite eine NURBS-Kurve von (20, 0) nach (20, 20), 10 hoch extrudiert. In y = 10 hat die Kurve einen
/// Wendepunkt mit waagrechter Tangente: Dort berührt die Ebene die Fläche, und der Schnitt scheitert.
fn open_side_body(s: &AppState) -> Solid {
    let curve = NurbsCurve::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(24.0, 20.0, 0.0),
            DVec3::new(28.0, 0.0, 0.0),
            DVec3::new(20.0, 20.0, 0.0),
        ],
        vec![1.0; 4],
    )
    .unwrap();
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(20.0, 0.0),
                },
                Segment::Nurbs {
                    curve: std::sync::Arc::new(curve),
                },
                Segment::Line {
                    to: DVec2::new(0.0, 20.0),
                },
                Segment::Line { to: DVec2::ZERO },
            ],
        },
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, 10.0, &s.kernel.tolerance).unwrap()
}

#[test]
fn partial_body_keeps_other_faces_and_names_missing() {
    let mut s = with_box();
    s.create_cylinder(5.0, 10.0).unwrap();
    // Ebene y = 10 (XZ, Normale −Y).
    let id = add(
        &mut s,
        SectionDef {
            offset_mm: -10.0,
            ..SectionDef::new(PlaneBase::Standard(StandardPlane::XZ))
        },
    );
    let tol = s.kernel.tolerance;
    let plane = want(&s).frame;
    assert!((plane.origin.y - 10.0).abs() < 1e-9, "{plane:?}");

    // Körper mit Freiformseite neben dem Quader.
    let open = moved(&s, &open_side_body(&s), DVec3::new(100.0, 0.0, 0.0));
    assert!(matches!(
        section_contour(&open, &plane, &tol),
        Err(ContourError::Section(_))
    ));
    replace(
        &mut s,
        1,
        open,
        (DVec3::new(100.0, 0.0, 0.0), DVec3::new(125.0, 20.0, 10.0)),
    );
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    let r = cache.result().unwrap();
    match &r.bodies[&0] {
        BodyContour::Exact(c) => assert_eq!(c.regions.len(), 1),
        other => panic!("Quader muss genau sein: {other:?}"),
    }
    match &r.bodies[&1] {
        BodyContour::Partial { contour, missing } => {
            assert_eq!(*missing, 1);
            assert_eq!(contour.edges.len(), 3);
        }
        other => panic!("Teilkontur erwartet: {other:?}"),
    }
    assert!(r.bodies[&1].contour().is_some());
    assert_eq!(cache.unavailable(), 0);
    assert_eq!(cache.missing_faces(), 1);
    assert_eq!(cache.edge_paths(1).len(), 3, "je Kante ein Linienzug");
    assert_eq!(cache.region_rings(0).len(), 1, "je Region ihre Ringe");
    assert_eq!(
        cache.hint(),
        Some(planora_i18n::tr!("section-contour-partial", n = 1))
    );
    assert!(!cache.contour_paths().is_empty(), "Quader bleibt sichtbar");

    // Gedrehter Körper mit gerundeter Kante (Torus), schräg geschnitten: Seit TP 10 Paket 2
    // schneidet der Kern den Torus in allgemeiner Lage; der Körper bekommt seine Kontur.
    s.document.edit_section(
        id,
        SectionDef {
            angle_deg: 30.0,
            ..xy(5.0)
        },
    );
    let plane = want(&s).frame;
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -2.0),
        segments: vec![
            Segment::Line {
                to: DVec2::new(5.0, -2.0),
            },
            Segment::Arc {
                center: DVec2::new(5.0, 0.0),
                sweep: 300f64.to_radians(),
            },
            Segment::Line {
                to: DVec2::new(0.0, -1.0),
            },
        ],
    };
    let round = revolve(&chain, &Frame::WORLD, &tol).unwrap();
    let round = moved(&s, &round, DVec3::new(60.0, 2.0, 5.0));
    assert!(
        section_contour(&round, &plane, &tol).is_ok(),
        "Torus wird geschnitten"
    );
    replace(
        &mut s,
        1,
        round,
        (DVec3::new(50.0, -8.0, -5.0), DVec3::new(70.0, 12.0, 15.0)),
    );
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    let r = cache.result().unwrap();
    assert!(matches!(r.bodies[&0], BodyContour::Exact(_)));
    assert!(matches!(r.bodies[&1], BodyContour::Exact(_)));
    assert_eq!(cache.unavailable(), 0);
    assert_eq!(cache.hint(), None);
}

#[test]
fn plane_missing_bodies_starts_no_job() {
    let mut s = with_box();
    add(&mut s, xy(50.0));
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert_eq!(cache.started, 0);
    assert!(!cache.busy());
    assert!(cache.result().is_some_and(|r| r.bodies.is_empty()));
    assert_eq!(cache.unavailable(), 0);
}

#[test]
fn hidden_and_mesh_bodies_are_not_cut() {
    let mut s = with_box();
    s.create_cylinder(5.0, 10.0).unwrap();
    add(&mut s, xy(5.0));
    s.set_body_hidden(1, true);
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    assert_eq!(cache.started, 1);
    assert_eq!(
        cache
            .result()
            .unwrap()
            .bodies
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![0]
    );
    // Einblenden ist eine Änderung der Körper: sofort neu.
    s.set_body_hidden(1, false);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert_eq!(cache.started, 3);
    s.bodies[1].kind = planora_app::state::BodyKind::Mesh;
    s.bodies_revision += 1;
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    assert_eq!(cache.result().unwrap().bodies.len(), 1, "Netzkörper nie");
}

#[test]
fn result_not_stored_in_document() {
    let mut s = with_box();
    add(&mut s, xy(5.0));
    let edits = s.document.edit_count();
    let model = s.document.model_edit_count();
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    assert!(cache.result().is_some());
    assert_eq!(s.document.edit_count(), edits);
    assert_eq!(s.document.model_edit_count(), model);
}

#[test]
fn hint_text_has_plural() {
    let text = |n: usize| planora_i18n::tr!("section-contour-unavailable", n = n);
    let partial = |n: usize| planora_i18n::tr!("section-contour-partial", n = n);
    planora_i18n::with_lang(&planora_i18n::german(), || {
        assert_eq!(text(1), "Genaue Kontur für 1 Körper nicht verfügbar");
        assert_eq!(text(3), "Genaue Kontur für 3 Körper nicht verfügbar");
        assert!(!planora_i18n::tr!("section-contour-pending").is_empty());
        assert_eq!(partial(1), "Genaue Kontur für eine Fläche nicht verfügbar");
        assert_eq!(partial(3), "Genaue Kontur für 3 Flächen nicht verfügbar");
    });
    planora_i18n::with_lang(&planora_i18n::english(), || {
        assert_eq!(text(1), "Exact contour not available for 1 body");
        assert_eq!(text(3), "Exact contour not available for 3 bodies");
        assert!(!planora_i18n::tr!("section-contour-pending").is_empty());
        assert_eq!(partial(1), "Exact contour not available for one face");
        assert_eq!(partial(3), "Exact contour not available for 3 faces");
    });
    // Der Hinweis des Caches nimmt die Zahl der fehlgeschlagenen Körper.
    let mut s = with_box();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    assert_eq!(cache.hint(), None);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    assert_eq!(cache.hint(), None, "alles genau: kein Hinweis");
}

/// 12 Quader 10 × 10 × 10 nebeneinander in x (Abstand 2), z 0..10.
fn twelve_boxes() -> AppState {
    let mut s = AppState::new();
    for i in 0..12u32 {
        s.document
            .add_feature(
                "Quader",
                FeatureKind::Box {
                    size: DVec3::splat(10.0),
                    origin: DVec3::new(f64::from(i) * 12.0, 0.0, 0.0),
                },
            )
            .unwrap();
    }
    s.refresh();
    assert_eq!(s.bodies.len(), 12);
    s
}

/// Stellt den Querschnitt `id` auf `offset` und startet seinen Auftrag (zwei Bilder: Änderung,
/// danach über die Entprellzeit hinaus). Gibt die Zeit des zweiten Bilds.
fn restart(
    s: &mut AppState,
    cache: &mut SectionCache,
    id: u32,
    offset: f64,
    t: Instant,
) -> Instant {
    s.document.edit_section(id, xy(offset));
    let w = want(s);
    cache.update(s, Some(&w), false, t);
    let t = t + SECTION_DEBOUNCE + ms(1);
    cache.update(s, Some(&w), false, t);
    t
}

#[test]
fn contour_work_runs_on_a_bounded_pool() {
    let workers = section_workers();
    assert!((1..=4).contains(&workers), "{workers}");
    let mut s = twelve_boxes();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(30);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert_eq!(cache.started, 12);
    cache.settle();
    assert_eq!(cache.computed.load(Ordering::SeqCst), 12);
    let peak = cache.peak.load(Ordering::SeqCst);
    assert!(peak >= 1 && peak <= workers as u32, "peak {peak}");
    assert_eq!(cache.result().unwrap().bodies.len(), 12);

    // Schlüsselwechsel mitten im Lauf: alte und neue Arbeiter zusammen höchstens `workers`.
    let t = restart(&mut s, &mut cache, id, 4.0, Instant::now() + ms(1000));
    assert_eq!(cache.started, 24);
    std::thread::sleep(ms(45));
    restart(&mut s, &mut cache, id, 3.0, t + ms(1000));
    assert_eq!(cache.started, 36);
    cache.settle();
    let peak = cache.peak.load(Ordering::SeqCst);
    assert!(peak <= workers as u32, "peak {peak} über {workers}");
    let r = cache.result().expect("Ergebnis");
    assert!((r.frame.origin.z - 3.0).abs() < 1e-9);
    assert_eq!(r.bodies.len(), 12);
}

#[test]
fn rapid_key_changes_never_show_stale_contours_or_exceed_pool() {
    let workers = section_workers();
    let mut s = twelve_boxes();
    let id = add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(20);
    let mut t = Instant::now() + ms(1000);
    let mut last = 0.0;
    for i in 0..10u32 {
        last = 1.0 + f64::from(i) * 0.5;
        // Jeder Schritt liegt über der Entprellzeit: jeder Schlüssel startet einen Auftrag.
        t = restart(&mut s, &mut cache, id, last, t) + SECTION_DEBOUNCE + ms(1);
        assert!(cache.busy());
    }
    assert_eq!(cache.started, 120);
    cache.settle();
    let r = cache.result().expect("Ergebnis");
    assert_eq!(r.frame, want(&s).frame, "Kontur des letzten Wunschs");
    assert!((r.frame.origin.z - last).abs() < 1e-9);
    let peak = cache.peak.load(Ordering::SeqCst);
    assert!(peak <= workers as u32, "peak {peak} über {workers}");
    let computed = cache.computed.load(Ordering::SeqCst);
    assert!(
        computed <= 12 + 9 * workers as u32,
        "alte Aufträge abgebrochen: {computed}"
    );
    assert!(computed < 12 * 10);
}

#[test]
fn panic_in_one_body_keeps_the_others() {
    let mut s = twelve_boxes();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.panic_body = Some(5);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    let r = cache.result().expect("Ergebnis trotz Panik");
    assert_eq!(r.bodies.len(), 12);
    for (&j, c) in &r.bodies {
        if j == 5 {
            assert!(matches!(c, BodyContour::Failed), "{c:?}");
        } else {
            assert!(matches!(c, BodyContour::Exact(_)), "Körper {j}: {c:?}");
            assert_eq!(cache.edge_paths(j).len(), 4);
        }
    }
    assert_eq!(cache.unavailable(), 1);
}

#[test]
fn dropping_cache_cancels_jobs() {
    let mut s = with_box();
    s.create_cylinder(5.0, 10.0).unwrap();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(300);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert_eq!(cache.started, 2, "eine Rechnung je geschnittenem Körper");
    let computed = cache.computed.clone();
    drop(cache);
    std::thread::sleep(ms(600));
    assert_eq!(computed.load(Ordering::SeqCst), 0);
}

#[test]
fn contour_strokes_drawn_only_with_result() {
    let mut s = with_box();
    s.camera_mut().set_viewport(1920.0, 1080.0);
    add(&mut s, xy(5.0));
    let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));
    let view = planora_app::viewport::stroke_view(s.camera(), rect, 1.0);
    let strokes = |s: &AppState| {
        let mut out = Vec::new();
        planora_app::sketch_view::section_contour_strokes(s, &view, &mut out);
        out.len()
    };
    assert_eq!(strokes(&s), 0);
    s.section_cache.delay = ms(200);
    assert!(planora_app::section_cache::update_view(
        &mut s,
        Instant::now()
    ));
    assert_eq!(strokes(&s), 0, "bis zum Ergebnis keine Kontur");
    s.section_cache.settle();
    assert!(strokes(&s) > 0);
    assert!(!planora_app::section_cache::update_view(
        &mut s,
        Instant::now()
    ));
    assert!(strokes(&s) > 0);
}

/// TP 8 Etappe 2 Task 8: Parallel liegen die Querschnittkonturen um den doppelten linearen
/// Versatz (`2·ortho_bias`) vor ihrer Ebene, wie perspektivisch der doppelte `depth_bias`: Jede
/// Ecke liegt genau um `ortho_bias` vor derselben Linie mit dem einfachen Versatz. Auch mit dem
/// Schnitt hinter dem virtuellen Auge.
#[test]
fn ortho_contour_strokes_use_doubled_ortho_bias() {
    for behind_eye in [false, true] {
        let mut s = with_box();
        s.camera_mut().set_viewport(1920.0, 1080.0);
        common::make_ortho(s.camera_mut(), behind_eye);
        add(&mut s, xy(5.0));
        s.section_cache.delay = ms(0);
        planora_app::section_cache::update_view(&mut s, Instant::now());
        s.section_cache.settle();
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));
        let view = planora_app::viewport::stroke_view(s.camera(), rect, 1.0);
        let bias = view.ortho_bias.expect("parallel");
        let mut contour = Vec::new();
        planora_app::sketch_view::section_contour_strokes(&s, &view, &mut contour);
        let mut single = Vec::new();
        for path in s.section_cache.contour_paths() {
            planora_render::push_stroke(&mut single, &view, path, 1.0, [1.0; 4], None);
        }
        assert!(!contour.is_empty());
        assert_eq!(contour.len(), single.len());
        for (c, o) in contour.iter().zip(&single) {
            let gap = o.ndc[2] - c.ndc[2];
            assert!(
                (gap - bias).abs() <= 4.0 * f32::EPSILON && c.ndc[2] > 0.0,
                "hinter dem Auge {behind_eye}: Abstand {gap} statt {bias}"
            );
        }
    }
}
