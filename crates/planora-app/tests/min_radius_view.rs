//! Krümmung Task 8: Der kleinste Radius der analysierten Körper entsteht im Hintergrund, je
//! `(BodyKey, bodies_revision)` zwischengespeichert, abbrechbar. Gerechnet wird für alle
//! Minimalradius-Analysen des Dokuments (auch ausgeblendete) und die Vorschau; nicht mehr
//! gebrauchte Aufträge werden abgebrochen, veraltete Ergebnisse verworfen.

use planora_app::curvature_map::MinRadiusPreview;
use planora_app::feature_dialog::FeatureDialog;
use planora_app::min_radius_cache::{self, RadiusStatus};
use planora_app::sharp_edges;
use planora_app::state::AppState;
use planora_drawing::BodyKey;
use planora_feature::{FeatureId, MinRadiusDef, ZebraDef};
use planora_math::DVec3;
use planora_render::analysis::SHARP_EDGE_COLOR;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn keys(s: &AppState) -> Vec<BodyKey> {
    (0..s.bodies.len()).map(|i| key_of(s, i)).collect()
}

/// Minimalradius-Analyse über alle Körper; liefert Kennung und Körperschlüssel.
fn analyse_all(s: &mut AppState) -> (u32, Vec<BodyKey>) {
    let bodies = keys(s);
    let id = s.document.add_min_radius(MinRadiusDef::new(bodies.clone()));
    assert_ne!(id, 0, "minimum radius added");
    (id, bodies)
}

fn radius_of(status: RadiusStatus) -> f64 {
    match status {
        RadiusStatus::Radius(r) => r,
        other => panic!("expected a radius, got {other:?}"),
    }
}

fn set_cylinder_radius(s: &mut AppState, id: FeatureId, radius: f64) {
    let mut d = FeatureDialog::new(s, id).expect("cylinder dialog");
    assert!(d.set_text("Radius", &radius.to_string()));
    d.apply(s).expect("radius applied");
}

#[test]
fn status_computes_then_reports_radius() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    assert_eq!(
        min_radius_cache::status(&s, &bodies),
        RadiusStatus::Computing
    );
    assert_eq!(
        min_radius_cache::radius_text(RadiusStatus::Computing),
        planora_i18n::t("min-radius-computing")
    );
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert!((radius_of(status) - 5.0).abs() < 1e-9, "{status:?}");
    assert_eq!(
        min_radius_cache::radius_text(status),
        planora_i18n::fmt_len(5.0)
    );
    // Ohne Änderung bleibt das Ergebnis und es läuft nichts mehr.
    assert!(!min_radius_cache::update(&mut s));
    assert_eq!(min_radius_cache::status(&s, &bodies), status);
}

#[test]
fn planar_bodies_report_flat() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert_eq!(status, RadiusStatus::Flat);
    assert_eq!(min_radius_cache::radius_text(status), "–");
}

#[test]
fn pointed_cone_reports_sharp_unless_a_radius_exists() {
    let mut s = AppState::new();
    s.create_cone(4.0, 8.0).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    min_radius_cache::settle(&mut s);
    // Nur die Spitze: „scharf“ statt 0 mm.
    let status = min_radius_cache::status(&s, &bodies);
    assert_eq!(status, RadiusStatus::Sharp);
    assert_eq!(
        min_radius_cache::radius_text(status),
        planora_i18n::t("min-radius-value-sharp")
    );
    // Mit einem Zylinder dazu gewinnt dessen echter Radius gegen die Spitze.
    s.create_cylinder(3.0, 10.0).unwrap();
    let bodies = keys(&s);
    s.document.add_min_radius(MinRadiusDef::new(bodies.clone()));
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert!((radius_of(status) - 3.0).abs() < 1e-9, "{status:?}");
}

#[test]
fn several_bodies_take_the_minimum() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.create_cylinder(2.0, 10.0).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    assert_eq!(bodies.len(), 3);
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert!((radius_of(status) - 2.0).abs() < 1e-9, "{status:?}");
    // Nur der große Zylinder: dessen Radius.
    let big = min_radius_cache::status(&s, &bodies[..1]);
    assert!((radius_of(big) - 5.0).abs() < 1e-9, "{big:?}");
}

#[test]
fn no_bodies_left() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    min_radius_cache::settle(&mut s);
    assert!(matches!(
        min_radius_cache::status(&s, &bodies),
        RadiusStatus::Radius(_)
    ));
    s.delete_body(0).unwrap();
    assert!(s.bodies.is_empty());
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert_eq!(status, RadiusStatus::NoBodies);
    assert_eq!(min_radius_cache::radius_text(status), "–");
    assert_eq!(min_radius_cache::status(&s, &[]), RadiusStatus::NoBodies);
}

#[test]
fn geometry_change_discards_old_result() {
    let mut s = AppState::new();
    let cyl = s.create_cylinder(5.0, 10.0).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    min_radius_cache::settle(&mut s);
    let five = radius_of(min_radius_cache::status(&s, &bodies));
    assert!((five - 5.0).abs() < 1e-9);

    set_cylinder_radius(&mut s, cyl, 3.0);
    assert_eq!(key_of(&s, 0), bodies[0], "same body after the edit");
    // Das alte Ergebnis gilt nicht mehr, auch nicht vor dem nächsten `update`.
    assert_eq!(
        min_radius_cache::status(&s, &bodies),
        RadiusStatus::Computing
    );
    // Der Auftrag wartet: auch nach `update` nie das alte 5.
    s.min_radius_cache.delay = Duration::from_millis(200);
    assert!(min_radius_cache::update(&mut s));
    assert_eq!(
        min_radius_cache::status(&s, &bodies),
        RadiusStatus::Computing
    );
    assert_eq!(s.min_radius_cache.len(), 1, "old entry discarded");
    min_radius_cache::settle(&mut s);
    let three = radius_of(min_radius_cache::status(&s, &bodies));
    assert!((three - 3.0).abs() < 1e-9, "{three}");
}

#[test]
fn unused_jobs_are_cancelled() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let bodies = keys(&s);
    // Nur die Vorschau des offenen Fensters, keine Analyse im Dokument.
    s.min_radius_preview = Some(MinRadiusPreview {
        editing: None,
        def: MinRadiusDef::new(bodies.clone()),
    });
    s.min_radius_cache.delay = Duration::from_secs(30);
    assert!(min_radius_cache::update(&mut s), "job running");
    assert_eq!(s.min_radius_cache.len(), 1);
    assert_eq!(s.min_radius_cache.started, 1);
    assert_eq!(
        min_radius_cache::status(&s, &bodies),
        RadiusStatus::Computing
    );

    // Fenster zu: der Auftrag wird nicht mehr gebraucht.
    s.min_radius_preview = None;
    assert!(!min_radius_cache::update(&mut s), "nothing running");
    assert!(s.min_radius_cache.is_empty(), "entry removed");
    // Der Auftrag selbst endet über den Abbruch, lange vor seiner Wartezeit.
    let cancelled = std::sync::Arc::clone(&s.min_radius_cache.cancelled);
    let until = Instant::now() + Duration::from_secs(10);
    while cancelled.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < until, "job was not cancelled");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    assert_eq!(s.min_radius_cache.computed.load(Ordering::SeqCst), 0);

    // Wieder geöffnet: neuer Auftrag, rechnet zu Ende.
    s.min_radius_cache.delay = Duration::ZERO;
    s.min_radius_preview = Some(MinRadiusPreview {
        editing: None,
        def: MinRadiusDef::new(bodies.clone()),
    });
    min_radius_cache::settle(&mut s);
    assert_eq!(s.min_radius_cache.started, 2);
    assert_eq!(s.min_radius_cache.computed.load(Ordering::SeqCst), 1);
    assert!((radius_of(min_radius_cache::status(&s, &bodies)) - 5.0).abs() < 1e-9);
}

#[test]
fn hidden_analysis_is_still_computed() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let (id, bodies) = analyse_all(&mut s);
    s.document.set_analysis_visible(id, false);
    assert!(!s.document.analysis(id).unwrap().visible);
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert!((radius_of(status) - 5.0).abs() < 1e-9, "{status:?}");
}

#[test]
fn one_job_per_body() {
    // Eine zweite Analyse über denselben Körper startet keinen zweiten Auftrag.
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    analyse_all(&mut s);
    analyse_all(&mut s);
    min_radius_cache::settle(&mut s);
    assert_eq!(s.min_radius_cache.started, 1);
    assert_eq!(s.min_radius_cache.len(), 1);
}

#[test]
fn lost_job_reports_failure_and_retries_after_a_change() {
    // Stirbt der Auftrag (Panik im Thread), zeigt das Feld einen Fehler statt „wird berechnet …“
    // (sonst zeichnen Fenster und Eigenschaften endlos neu), das Protokoll nennt ihn, und erst
    // ein neuer Stand der Körper rechnet erneut.
    let mut s = AppState::new();
    let cyl = s.create_cylinder(5.0, 10.0).unwrap();
    let (_, bodies) = analyse_all(&mut s);
    s.min_radius_cache.fail = true;
    min_radius_cache::settle(&mut s);
    let status = min_radius_cache::status(&s, &bodies);
    assert_eq!(status, RadiusStatus::Failed);
    assert_eq!(
        min_radius_cache::radius_text(status),
        planora_i18n::t("min-radius-failed")
    );
    assert!(
        planora_app::diag::recent_lines(400)
            .iter()
            .any(|l| l.contains("Minimum radius job failed")),
        "failure is logged"
    );
    // Nichts läuft mehr, kein Neustart je Bild.
    assert!(!min_radius_cache::update(&mut s));
    assert!(!min_radius_cache::update(&mut s));
    assert_eq!(s.min_radius_cache.started, 1);
    assert_eq!(min_radius_cache::status(&s, &bodies), RadiusStatus::Failed);

    // Neuer Stand: neuer Versuch, der diesmal klappt.
    s.min_radius_cache.fail = false;
    set_cylinder_radius(&mut s, cyl, 3.0);
    min_radius_cache::settle(&mut s);
    assert_eq!(s.min_radius_cache.started, 2);
    let three = radius_of(min_radius_cache::status(&s, &bodies));
    assert!((three - 3.0).abs() < 1e-9, "{three}");
}

/// Würfel mit einer Minimalradius-Analyse (Kanten wie `edges`); liefert die Kennung.
fn cube_with_analysis(s: &mut AppState, edges: bool) -> u32 {
    s.create_box(DVec3::new(10.0, 10.0, 10.0)).unwrap();
    let mut def = MinRadiusDef::new(keys(s));
    def.sharp_edges = edges;
    let id = s.document.add_min_radius(def);
    assert_ne!(id, 0, "minimum radius added");
    id
}

/// Zahl der roten Linienpunkte der Szene.
fn red_points(s: &AppState) -> usize {
    s.scene
        .line_vertices
        .iter()
        .filter(|v| v.color == SHARP_EDGE_COLOR)
        .count()
}

#[test]
fn sharp_edges_turn_red_only_while_shown() {
    let mut s = AppState::new();
    // Der Auftrag wartet, damit der Zustand „läuft noch“ sicher beobachtet wird.
    s.sharp_edge_cache.delay = Duration::from_millis(300);
    let id = cube_with_analysis(&mut s, true);
    s.rebuild_scene();
    // Solange der Auftrag läuft, bleiben die Kanten schwarz.
    assert!(sharp_edges::sync(&mut s), "job still running");
    assert_eq!(red_points(&s), 0, "no red edges while the job runs");
    assert!(!s.scene.line_vertices.is_empty());
    sharp_edges::settle(&mut s);
    let lines = s.bodies[0].mesh.edge_lines.len();
    assert_eq!(lines, 12, "cube has twelve edges");
    assert_eq!(s.sharp_edges.bodies.len(), 1);
    assert_eq!(s.sharp_edges.bodies[0].1.len(), 12);
    assert_eq!(red_points(&s), s.scene.line_vertices.len());
    assert_eq!(red_points(&s), 24, "twelve straight edges");

    // Kanten aus: keine.
    let mut d = s
        .document
        .analysis(id)
        .unwrap()
        .min_radius()
        .unwrap()
        .clone();
    d.sharp_edges = false;
    s.document.edit_min_radius(id, d.clone());
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 0);

    // Wieder an, dann ausblenden: keine.
    d.sharp_edges = true;
    s.document.edit_min_radius(id, d);
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24);
    s.document.set_analysis_visible(id, false);
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 0);
    s.document.set_analysis_visible(id, true);
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24);

    // Eine neuere Zebra auf demselben Körper übernimmt den Körper: keine roten Kanten.
    let z = s.document.add_zebra(ZebraDef::new(keys(&s)));
    assert_ne!(z, 0, "zebra added");
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 0);
}

#[test]
fn sharp_edges_follow_the_body_state() {
    // Nach einer Änderung der Körper rechnet ein neuer Auftrag; bis dahin keine alten Kanten.
    let mut s = AppState::new();
    cube_with_analysis(&mut s, true);
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24);
    assert_eq!(s.sharp_edge_cache.started, 1);
    sharp_edges::settle(&mut s);
    assert_eq!(s.sharp_edge_cache.started, 1, "no new job without a change");
    s.sharp_edge_cache.delay = Duration::from_millis(300);
    s.create_box(DVec3::new(5.0, 5.0, 5.0)).unwrap();
    s.rebuild_scene();
    assert!(sharp_edges::sync(&mut s), "new job running");
    assert_eq!(red_points(&s), 0, "old edges are gone while the job runs");
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24, "the first cube is analysed");
    assert_eq!(s.sharp_edges.revision, s.bodies_revision);
}

#[test]
fn sharp_edge_jobs_do_not_pile_up() {
    // Schnelle Änderungen der Körper (etwa Ziehen in einer Vorschau): Je Körper läuft höchstens
    // ein Auftrag. Der veraltete wird abgebrochen; der neue startet erst, wenn sein Thread
    // geendet hat.
    let mut s = AppState::new();
    cube_with_analysis(&mut s, true);
    s.rebuild_scene();
    let hold = std::sync::Arc::clone(&s.sharp_edge_cache.hold);
    let running = std::sync::Arc::clone(&s.sharp_edge_cache.running);
    hold.store(true, Ordering::SeqCst);
    assert!(sharp_edges::sync(&mut s), "first job running");
    for n in 0..3 {
        s.create_box(DVec3::splat(2.0 + f64::from(n))).unwrap();
        s.rebuild_scene();
        assert!(sharp_edges::sync(&mut s), "still busy");
        assert!(sharp_edges::sync(&mut s), "still busy");
    }
    // Der erste Thread hängt (ohne Prüfpunkt): kein zweiter daneben.
    let until = Instant::now() + Duration::from_secs(10);
    while running.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < until, "first job did not start");
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        s.sharp_edge_cache.started, 1,
        "no new job while the old one runs"
    );
    assert_eq!(running.load(Ordering::SeqCst), 1, "one thread per body");
    assert_eq!(red_points(&s), 0);

    // Losgelassen: der alte endet über den Abbruch, genau ein neuer rechnet den letzten Stand.
    hold.store(false, Ordering::SeqCst);
    sharp_edges::settle(&mut s);
    assert_eq!(
        s.sharp_edge_cache.started, 2,
        "only the latest state is computed"
    );
    assert_eq!(running.load(Ordering::SeqCst), 0);
    assert_eq!(s.sharp_edges.revision, s.bodies_revision);
    assert_eq!(red_points(&s), 24, "the first cube is analysed");
}

#[test]
fn preview_toggles_sharp_edges() {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 10.0, 10.0)).unwrap();
    let mut def = MinRadiusDef::new(keys(&s));
    def.sharp_edges = true;
    s.min_radius_preview = Some(MinRadiusPreview {
        editing: None,
        def: def.clone(),
    });
    let edits = s.document.edit_count();
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24);
    def.sharp_edges = false;
    s.min_radius_preview = Some(MinRadiusPreview { editing: None, def });
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 0);
    assert_eq!(s.document.edit_count(), edits, "document untouched");
}

#[test]
fn sharp_edges_do_not_touch_faces_or_radius() {
    let mut s = AppState::new();
    let id = cube_with_analysis(&mut s, false);
    let bodies = keys(&s);
    min_radius_cache::settle(&mut s);
    sharp_edges::settle(&mut s);
    let faces: Vec<_> = s.scene.face_vertices.iter().map(|v| v.color).collect();
    let status = min_radius_cache::status(&s, &bodies);
    let mut d = s
        .document
        .analysis(id)
        .unwrap()
        .min_radius()
        .unwrap()
        .clone();
    d.sharp_edges = true;
    s.document.edit_min_radius(id, d);
    min_radius_cache::settle(&mut s);
    sharp_edges::settle(&mut s);
    assert_eq!(red_points(&s), 24);
    let after: Vec<_> = s.scene.face_vertices.iter().map(|v| v.color).collect();
    assert_eq!(after, faces, "face colours unchanged");
    assert_eq!(min_radius_cache::status(&s, &bodies), status);
}
