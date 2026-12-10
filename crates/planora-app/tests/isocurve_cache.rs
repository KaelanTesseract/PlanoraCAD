//! Isokurven Task 6: Die Linien der Isokurven-Analysen entstehen im Hintergrund, je
//! `(BodyKey, bodies_revision)` und `(Fläche, IsoParams)` zwischengespeichert, abbrechbar. Nur
//! fehlende Ergebnisse werden gerechnet; Ausblenden, Maßstab und Fallenlassen kosten nichts.

use planora_app::feature_dialog::FeatureDialog;
use planora_app::isocurve_cache;
use planora_app::shape_targets::{resolve_iso, visible_iso};
use planora_app::state::AppState;
use planora_app::zebra::Owner;
use planora_drawing::BodyKey;
use planora_exchange::ExchangeMesh;
use planora_feature::{FaceRef, FeatureId, IsoParams, IsocurveDef, SurfaceTarget};
use planora_kernel::{Face, Id};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn faces_of(s: &AppState, i: usize) -> Vec<Id<Face>> {
    s.bodies[i].solid.faces.iter().map(|(f, _)| f).collect()
}

fn body_def(s: &AppState, bodies: &[usize]) -> IsocurveDef {
    IsocurveDef::new(
        bodies
            .iter()
            .map(|&i| SurfaceTarget::Body(key_of(s, i)))
            .collect(),
    )
}

fn add(s: &mut AppState, def: IsocurveDef) -> u32 {
    let id = s.document.add_isocurve(def);
    assert_ne!(id, 0, "isocurve analysis added");
    id
}

/// Ergebnis einer Fläche; bei fehlendem Ergebnis `None`.
fn result(
    s: &AppState,
    i: usize,
    face: Id<Face>,
    p: IsoParams,
) -> Option<Arc<planora_feature::FaceIso>> {
    isocurve_cache::face_result(s, key_of(s, i), face, p)
}

fn add_bodies(s: &mut AppState, bodies: &[usize]) -> u32 {
    let def = body_def(s, bodies);
    add(s, def)
}

fn set_cylinder_radius(s: &mut AppState, id: FeatureId, radius: f64) {
    let mut d = FeatureDialog::new(s, id).expect("cylinder dialog");
    assert!(d.set_text("Radius", &radius.to_string()));
    d.apply(s).expect("radius applied");
}

fn cube_mesh() -> ExchangeMesh {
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

#[test]
fn visible_analysis_starts_one_job_per_body() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.create_cylinder(2.0, 10.0).unwrap();
    let def = body_def(&s, &[0, 1]);
    let p = def.params();
    add(&mut s, def);
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 2);
    for i in 0..2 {
        let faces = faces_of(&s, i);
        assert!(!faces.is_empty());
        for f in faces {
            let iso = result(&s, i, f, p).expect("face result after settle");
            assert!(iso.pieces.iter().all(|piece| piece.comb.is_none()));
        }
    }
    assert!(s.iso_cache.generation > 0);
    // Nichts mehr zu tun: kein weiterer Auftrag.
    assert!(!isocurve_cache::update(&mut s));
    assert_eq!(s.iso_cache.started, 2);
}

#[test]
fn hidden_analysis_starts_nothing() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let id = add_bodies(&mut s, &[0]);
    s.document.set_analysis_visible(id, false);
    assert!(!isocurve_cache::update(&mut s));
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 0);
    assert!(visible_iso(&s).is_empty());
}

#[test]
fn count_change_recomputes_only_affected_faces() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.create_cylinder(2.0, 10.0).unwrap();
    let a = add_bodies(&mut s, &[0]);
    let b = add_bodies(&mut s, &[1]);
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 2);
    let def_b = s.document.analysis(b).unwrap().isocurve().unwrap().clone();
    let p_b = def_b.params();
    let faces_b = faces_of(&s, 1);
    let before: Vec<_> = faces_b
        .iter()
        .map(|&f| result(&s, 1, f, p_b).expect("body 1 result"))
        .collect();
    let gen_before = s.iso_cache.generation;

    let mut def_a = s.document.analysis(a).unwrap().isocurve().unwrap().clone();
    def_a.count = 7;
    s.document.edit_isocurve(a, def_a.clone());
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 3, "exactly one new job");
    assert!(s.iso_cache.generation > gen_before);
    for f in faces_of(&s, 0) {
        assert!(result(&s, 0, f, def_a.params()).is_some());
    }
    for (f, old) in faces_b.iter().zip(&before) {
        let now = result(&s, 1, *f, p_b).expect("body 1 result stays");
        assert!(Arc::ptr_eq(&now, old), "body 1 untouched");
    }
}

#[test]
fn scale_change_starts_no_job() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let mut def = body_def(&s, &[0]);
    def.comb = Some(planora_feature::CombDef {
        density: 20,
        scale: 1.0,
    });
    let id = add(&mut s, def.clone());
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 1);
    let f = faces_of(&s, 0)[0];
    let old = result(&s, 0, f, def.params()).expect("result with comb");

    def.comb = Some(planora_feature::CombDef {
        density: 20,
        scale: 2.5,
    });
    s.document.edit_isocurve(id, def.clone());
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 1, "scale is not part of the key");
    let now = result(&s, 0, f, def.params()).expect("result stays");
    assert!(Arc::ptr_eq(&now, &old));
}

#[test]
fn hidden_body_and_back_needs_no_job() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let def = body_def(&s, &[0]);
    let p = def.params();
    add(&mut s, def);
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 1);
    let f = faces_of(&s, 0)[0];

    s.set_body_hidden(0, true);
    isocurve_cache::settle(&mut s);
    let target = visible_iso(&s)[0].0;
    assert!(
        s.iso_cache.resolved(target).unwrap().items.is_empty(),
        "hidden body resolves to nothing"
    );
    assert!(result(&s, 0, f, p).is_some(), "result stays while hidden");

    s.set_body_hidden(0, false);
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 1, "no new job after showing again");
    assert!(!s.iso_cache.resolved(target).unwrap().items.is_empty());
    assert!(result(&s, 0, f, p).is_some());
}

#[test]
fn new_revision_drops_and_recomputes() {
    let mut s = AppState::new();
    let cyl = s.create_cylinder(5.0, 10.0).unwrap();
    let def = body_def(&s, &[0]);
    let p = def.params();
    add(&mut s, def);
    isocurve_cache::settle(&mut s);
    let f = faces_of(&s, 0)[0];
    let old = result(&s, 0, f, p).expect("first result");
    let gen_before = s.iso_cache.generation;

    set_cylinder_radius(&mut s, cyl, 3.0);
    assert!(isocurve_cache::update(&mut s), "new job running");
    assert!(s.iso_cache.generation > gen_before, "old results dropped");
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 2);
    let f = faces_of(&s, 0)[0];
    let new = result(&s, 0, f, p).expect("recomputed result");
    assert!(!Arc::ptr_eq(&new, &old));
}

#[test]
fn dropped_request_cancels_job() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.iso_cache.delay = Duration::from_secs(30);
    let id = add_bodies(&mut s, &[0]);
    assert!(isocurve_cache::update(&mut s), "job running");
    assert_eq!(s.iso_cache.started, 1);
    s.document.delete_analysis(id);
    assert!(!isocurve_cache::update(&mut s), "nothing running any more");
    let until = Instant::now() + Duration::from_secs(5);
    while s.iso_cache.cancelled.load(Ordering::SeqCst) == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.iso_cache.cancelled.load(Ordering::SeqCst), 1);
}

#[test]
fn failing_face_is_skipped_and_logged() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.iso_cache.fail_faces = true;
    let def = body_def(&s, &[0]);
    let p = def.params();
    add(&mut s, def);
    isocurve_cache::settle(&mut s);
    let faces = faces_of(&s, 0);
    let found = faces
        .iter()
        .filter(|&&f| result(&s, 0, f, p).is_some())
        .count();
    assert_eq!(found, faces.len() - 1, "only the first face failed");
    // Kein neuer Versuch im selben Stand.
    assert!(!isocurve_cache::update(&mut s));
    assert_eq!(s.iso_cache.started, 1);
    let warnings = planora_app::diag::recent_lines(400)
        .iter()
        .filter(|l| l.contains("Isocurve job failed"))
        .count();
    assert_eq!(warnings, 1, "one warning for the failed face");
}

#[test]
fn face_target_of_selected_body_is_skipped() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    let face = faces_of(&s, 0)[0];
    let r = FaceRef::from_face(&s.bodies[0].solid, face, &s.kernel.tolerance).expect("face ref");
    let mut def = IsocurveDef::new(vec![
        SurfaceTarget::Face(r),
        SurfaceTarget::Body(key_of(&s, 0)),
    ]);
    let resolved = resolve_iso(&s, &def);
    assert_eq!(resolved.missing, 0);
    assert_eq!(resolved.items.len(), faces_of(&s, 0).len(), "no face twice");
    // Nur die Fläche: sie allein.
    def.targets.pop();
    let resolved = resolve_iso(&s, &def);
    assert_eq!(resolved.items, vec![(0, face)]);
}

#[test]
fn unresolved_face_counts_missing() {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    s.create_cylinder(2.0, 10.0).unwrap();
    let face = faces_of(&s, 0)[0];
    let r = FaceRef::from_face(&s.bodies[0].solid, face, &s.kernel.tolerance).expect("face ref");
    let gone = key_of(&s, 0);
    let def = IsocurveDef::new(vec![
        SurfaceTarget::Face(r),
        SurfaceTarget::Body(gone),
        SurfaceTarget::Body(key_of(&s, 1)),
    ]);
    s.delete_body(0).unwrap();
    let resolved = resolve_iso(&s, &def);
    assert_eq!(resolved.missing, 2, "face and body are gone");
    assert_eq!(
        resolved.items.len(),
        faces_of(&s, 0).len(),
        "the other body stays"
    );
    assert!(resolved.items.iter().all(|&(i, _)| i == 0));
}

#[test]
fn mesh_body_is_skipped() {
    let mut s = AppState::new();
    s.import_mesh("Cube", Arc::new(cube_mesh()), 10.0).unwrap();
    assert_eq!(s.bodies.len(), 1);
    let def = body_def(&s, &[0]);
    let resolved = resolve_iso(&s, &def);
    assert!(resolved.items.is_empty());
    assert_eq!(resolved.missing, 0, "skipped without a warning");
    add(&mut s, def);
    isocurve_cache::settle(&mut s);
    assert_eq!(s.iso_cache.started, 0);
    assert_eq!(
        visible_iso(&s)[0].0,
        Owner::Analysis(s.document.materials().analyses[0].id)
    );
}
