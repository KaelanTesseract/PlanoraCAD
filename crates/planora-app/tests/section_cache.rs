//! Querschnittanalyse 10c, Task 7: Die genauen Konturen rechnet ein Hintergrundjob, nie während
//! des Ziehens, nach Feldänderungen entprellt, sofort nach Loslassen, Einblenden und
//! Modelländerung. Veraltete Ergebnisse werden verworfen; nicht rechenbare Körper zählen als
//! „nicht verfügbar“, ohne die anderen zu verdecken.
//!
//! Prüfkörper ist ein Quader 40 × 20 × 10 im Ursprung (z 0..10).

use planora_app::history_bar;
use planora_app::section_analysis::ActiveSection;
use planora_app::section_cache::{BodyContour, SECTION_DEBOUNCE, SectionCache};
use planora_app::state::{AppState, StandardPlane};
use planora_feature::SectionDef;
use planora_feature::planes::PlaneBase;
use planora_kernel::{Kernel, Profile, ProfileLoop, Segment, Solid, extrude, revolve};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, TAU};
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
        BodyContour::Failed => panic!("Quader muss genau sein"),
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

#[test]
fn failed_body_does_not_hide_others() {
    let mut s = with_box();
    s.create_cylinder(5.0, 10.0).unwrap();
    // Schräge Ebene durch (0, 0, 5), um X gekippt.
    add(
        &mut s,
        SectionDef {
            angle_deg: 30.0,
            ..xy(5.0)
        },
    );
    let tol = s.kernel.tolerance;
    let plane = want(&s).frame;

    // Freiformkörper neben dem Quader.
    let circle =
        NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 5.0, DVec3::Y * 5.0, 0.0, TAU).unwrap();
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(circle).unwrap(),
        holes: vec![],
    };
    let free = extrude(&profile, &Frame::WORLD, 10.0, &tol).unwrap();
    let free = moved(&s, &free, DVec3::new(100.0, 0.0, 0.0));
    assert!(matches!(
        section_contour(&free, &plane, &tol),
        Err(ContourError::Section(_))
    ));
    replace(
        &mut s,
        1,
        free,
        (DVec3::new(95.0, -5.0, 0.0), DVec3::new(105.0, 5.0, 10.0)),
    );
    let mut cache = SectionCache::default();
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    cache.settle();
    let r = cache.result().unwrap();
    assert!(matches!(r.bodies[&0], BodyContour::Exact(_)));
    assert!(matches!(r.bodies[&1], BodyContour::Failed));
    assert_eq!(cache.unavailable(), 1);
    assert!(!cache.contour_paths().is_empty(), "Quader bleibt sichtbar");

    // Gedrehter Körper mit gerundeter Kante (Torus), schräg geschnitten: Seit TP 10 Paket 2
    // schneidet der Kern den Torus in allgemeiner Lage; der Körper bekommt seine Kontur.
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
    planora_i18n::with_lang(&planora_i18n::german(), || {
        assert_eq!(text(1), "Genaue Kontur für 1 Körper nicht verfügbar");
        assert_eq!(text(3), "Genaue Kontur für 3 Körper nicht verfügbar");
        assert!(!planora_i18n::tr!("section-contour-pending").is_empty());
    });
    planora_i18n::with_lang(&planora_i18n::english(), || {
        assert_eq!(text(1), "Exact contour not available for 1 body");
        assert_eq!(text(3), "Exact contour not available for 3 bodies");
        assert!(!planora_i18n::tr!("section-contour-pending").is_empty());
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

#[test]
fn dropping_cache_cancels_jobs() {
    let mut s = with_box();
    s.create_cylinder(5.0, 10.0).unwrap();
    add(&mut s, xy(5.0));
    let mut cache = SectionCache::default();
    cache.delay = ms(300);
    cache.update(&s, Some(&want(&s)), false, Instant::now());
    assert_eq!(cache.started, 2, "ein Auftrag je geschnittenem Körper");
    let computed = cache.computed.clone();
    drop(cache);
    std::thread::sleep(ms(600));
    assert_eq!(computed.load(Ordering::SeqCst), 0);
}

#[test]
fn contour_strokes_drawn_only_with_result() {
    let mut s = with_box();
    s.camera.set_viewport(1920.0, 1080.0);
    add(&mut s, xy(5.0));
    let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));
    let view = planora_app::viewport::stroke_view(&s, rect, 1.0);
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
