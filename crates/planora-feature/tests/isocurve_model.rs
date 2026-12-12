//! Isokurven und Krümmungskamm im Dokument (TP 10h, Aufgabe 4): Vorgaben, Prüfung, Kennung und
//! Name, Bearbeiten und Snapshot-Prüfung.

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_i18n::tr;
use planora_math::DVec3;
use planora_sketch::comb::CombSettings;

fn key(n: u64) -> BodyKey {
    BodyKey {
        feature: n,
        index: 0,
    }
}

fn face(n: u64) -> FaceRef {
    FaceRef {
        origin: n,
        role: "side".to_string(),
        hint: DVec3::ZERO,
    }
}

fn edge(n: u64) -> EdgeRef {
    EdgeRef {
        a: face(n),
        b: face(n + 1),
        hint: DVec3::ZERO,
    }
}

fn faces(n: u64) -> Vec<SurfaceTarget> {
    (0..n).map(|i| SurfaceTarget::Face(face(i))).collect()
}

fn iso(f: impl FnOnce(&mut IsocurveDef)) -> IsocurveDef {
    let mut d = IsocurveDef::new(vec![SurfaceTarget::Body(key(1))]);
    f(&mut d);
    d
}

fn comb(f: impl FnOnce(&mut CombAnalysisDef)) -> CombAnalysisDef {
    let mut d = CombAnalysisDef::new(vec![edge(1)]);
    f(&mut d);
    d
}

#[test]
fn iso_defaults() {
    let d = IsocurveDef::new(vec![SurfaceTarget::Body(key(1))]);
    assert_eq!(d.uv, IsoUv::Both);
    assert_eq!(d.count, 5);
    assert_eq!(d.comb, None);
    assert!(d.is_valid());
    assert_eq!(ISO_COUNT_MIN, 1);
    assert_eq!(ISO_COUNT_MAX, 20);
    assert_eq!(ISO_COUNT_DEFAULT, 5);
    assert_eq!(
        d.params(),
        IsoParams {
            uv: IsoUv::Both,
            count: 5,
            density: None
        }
    );
    let c = iso(|d| d.comb = Some(ANALYSIS_COMB_DEFAULT));
    assert_eq!(c.params().density, Some(50));
}

#[test]
fn comb_defaults() {
    // Fusion (F7, IsoCurveAnalysisInput): Kamm-Dichte 50; der Maßstab bleibt 1 (Fusions 10 hat eine
    // andere Einheit, eigene Festlegung). Der Krümmungskamm an Kanten
    // nimmt dieselben Vorgaben; der Skizzenkamm behält seine eigenen (20, 1).
    let d = CombAnalysisDef::new(vec![edge(1)]);
    assert_eq!(d.comb.density, 50);
    assert_eq!(d.comb.scale, 1.0);
    assert_eq!(d.comb, ANALYSIS_COMB_DEFAULT);
    assert!(d.is_valid());
    assert_eq!(
        CombSettings::default(),
        CombSettings {
            density: 20,
            scale: 1.0
        }
    );
}

#[test]
fn iso_validity_bounds() {
    assert!(!iso(|d| d.count = 0).is_valid());
    assert!(!iso(|d| d.count = 21).is_valid());
    assert!(iso(|d| d.count = 1).is_valid());
    assert!(iso(|d| d.count = 20).is_valid());
    let with = |density, scale| {
        iso(|d| {
            d.comb = Some(CombSettings { density, scale });
        })
    };
    assert!(with(2, 1.0).is_valid());
    assert!(with(100, 1.0).is_valid());
    assert!(!with(1, 1.0).is_valid());
    assert!(!with(101, 1.0).is_valid());
    // Maßstab ab 0 (Fusion, F7); die Obergrenze 100 bleibt.
    assert!(with(20, 0.009).is_valid());
    assert!(with(20, 0.0).is_valid());
    assert!(!with(20, -0.001).is_valid());
    assert!(!with(20, 100.1).is_valid());
    assert!(!with(20, f64::NAN).is_valid());
    assert!(with(20, 0.01).is_valid());
    assert!(with(20, 100.0).is_valid());
    assert_eq!(ANALYSIS_COMB_SCALE_MIN, 0.0);
    let mut d = IsocurveDef::new(faces(1000));
    assert!(d.is_valid());
    d.targets.push(SurfaceTarget::Face(face(5000)));
    assert!(!d.is_valid());
    assert_eq!(MAX_ANALYSIS_FACES, 1000);
}

#[test]
fn comb_validity_bounds() {
    let edges = |n: u64| (0..n).map(|i| edge(i * 2)).collect::<Vec<_>>();
    assert!(CombAnalysisDef::new(edges(1000)).is_valid());
    assert!(!CombAnalysisDef::new(edges(1001)).is_valid());
    assert!(!comb(|d| d.comb.density = 0).is_valid());
    assert!(!comb(|d| d.comb.scale = f64::NAN).is_valid());
    assert!(comb(|d| d.comb.scale = 0.0).is_valid());
    assert!(!comb(|d| d.comb.scale = -1.0).is_valid());
    assert_eq!(MAX_ANALYSIS_EDGES, 1000);
}

#[test]
fn duplicate_targets_removed() {
    let d = IsocurveDef::new(vec![
        SurfaceTarget::Body(key(2)),
        SurfaceTarget::Face(face(1)),
        SurfaceTarget::Body(key(2)),
        SurfaceTarget::Face(face(1)),
        SurfaceTarget::Body(key(1)),
    ]);
    assert_eq!(
        d.targets,
        vec![
            SurfaceTarget::Body(key(2)),
            SurfaceTarget::Face(face(1)),
            SurfaceTarget::Body(key(1)),
        ]
    );
    let c = CombAnalysisDef::new(vec![edge(1), edge(1), edge(3)]);
    assert_eq!(c.edges, vec![edge(1), edge(3)]);
}

#[test]
fn add_names_and_ids() {
    let mut doc = Document::new();
    let i = doc.add_isocurve(iso(|_| {}));
    let c = doc.add_curvature_comb(comb(|_| {}));
    assert_eq!((i, c), (1, 2));
    assert_eq!(
        doc.analysis(i).unwrap().name,
        tr!("analysis-isocurve-name", n = 1)
    );
    assert_eq!(
        doc.analysis(c).unwrap().name,
        tr!("analysis-comb-name", n = 2)
    );
    assert_eq!(doc.analysis(i).unwrap().name, "Isokurven1");
    assert_eq!(doc.analysis(c).unwrap().name, "Krümmungskamm2");
    assert!(doc.analysis(i).unwrap().isocurve().is_some());
    assert!(doc.analysis(i).unwrap().curvature_comb().is_none());
    assert!(doc.analysis(c).unwrap().curvature_comb().is_some());
    assert!(doc.analysis(c).unwrap().isocurve().is_none());
    assert!(doc.analysis(i).unwrap().surface().is_none());
    assert!(doc.analysis(c).unwrap().surface().is_none());
    assert!(doc.analysis(i).unwrap().visible);
    assert_eq!(doc.add_isocurve(iso(|d| d.count = 0)), 0);
    assert_eq!(doc.add_curvature_comb(comb(|d| d.comb.density = 0)), 0);
    assert_eq!(doc.materials().analyses.len(), 2);
}

#[test]
fn edit_same_is_noop() {
    let mut doc = Document::new();
    let i = doc.add_isocurve(iso(|_| {}));
    let c = doc.add_curvature_comb(comb(|_| {}));
    let edits = doc.edit_count();
    doc.edit_isocurve(i, iso(|_| {}));
    doc.edit_curvature_comb(c, comb(|_| {}));
    assert_eq!(doc.edit_count(), edits);
    doc.edit_isocurve(i, iso(|d| d.count = 7));
    assert_eq!(doc.edit_count(), edits + 1);
    assert_eq!(doc.analysis(i).unwrap().isocurve().unwrap().count, 7);
    doc.edit_curvature_comb(c, comb(|d| d.comb.density = 30));
    assert_eq!(doc.edit_count(), edits + 2);
    assert_eq!(
        doc.analysis(c)
            .unwrap()
            .curvature_comb()
            .unwrap()
            .comb
            .density,
        30
    );
    // Ungültig: nichts.
    doc.edit_isocurve(i, iso(|d| d.count = 0));
    doc.edit_curvature_comb(c, comb(|d| d.comb.scale = -1.0));
    assert_eq!(doc.edit_count(), edits + 2);
}

#[test]
fn edit_other_kind_is_noop() {
    let mut doc = Document::new();
    let i = doc.add_isocurve(iso(|_| {}));
    let c = doc.add_curvature_comb(comb(|_| {}));
    let edits = doc.edit_count();
    doc.edit_isocurve(c, iso(|d| d.count = 7));
    doc.edit_curvature_comb(i, comb(|d| d.comb.density = 30));
    doc.edit_isocurve(99, iso(|d| d.count = 7));
    doc.edit_curvature_comb(99, comb(|d| d.comb.density = 30));
    assert_eq!(doc.edit_count(), edits);
    assert_eq!(doc.analysis(i).unwrap().isocurve().unwrap().count, 5);
    assert_eq!(
        doc.analysis(c)
            .unwrap()
            .curvature_comb()
            .unwrap()
            .comb
            .density,
        ANALYSIS_COMB_DEFAULT.density
    );
}

#[test]
fn check_analyses_rejects_invalid_isocurve() {
    let mut doc = Document::new();
    doc.add_isocurve(iso(|_| {}));
    doc.add_curvature_comb(comb(|_| {}));
    assert!(Document::from_snapshot(doc.snapshot(), 0.05).is_ok());
    let mut s = doc.snapshot();
    let AnalysisKind::Isocurve(d) = &mut s.materials.analyses[0].kind else {
        panic!("expected an isocurve analysis");
    };
    d.count = 21;
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = doc.snapshot();
    let AnalysisKind::CurvatureComb(d) = &mut s.materials.analyses[1].kind else {
        panic!("expected a curvature comb analysis");
    };
    d.comb.density = 101;
    assert!(Document::from_snapshot(s, 0.05).is_err());
}

#[test]
fn oversized_target_lists_are_not_deduplicated_quadratically() {
    // Über der Grenze bleibt die Liste unverändert und ist ungültig (kein quadratischer
    // Vergleich über Zehntausende Einträge).
    let start = std::time::Instant::now();
    let many: Vec<SurfaceTarget> = (0..50_000)
        .map(|i| SurfaceTarget::Face(face(i % 7)))
        .collect();
    let d = IsocurveDef::new(many);
    assert_eq!(d.targets.len(), 50_000);
    assert!(!d.is_valid());
    let edges: Vec<EdgeRef> = (0..50_000).map(|i| edge((i % 7) * 2)).collect();
    let c = CombAnalysisDef::new(edges);
    assert_eq!(c.edges.len(), 50_000);
    assert!(!c.is_valid());
    // Körper werden über einen Hash entdoppelt, auch in großer Zahl.
    let bodies: Vec<SurfaceTarget> = (0..MAX_ANALYSIS_BODIES as u64)
        .map(|i| SurfaceTarget::Body(key(i % 3)))
        .collect();
    assert_eq!(IsocurveDef::new(bodies).targets.len(), 3);
    assert!(start.elapsed().as_secs() < 5, "must not hang");
}
