//! Krümmungskarte und Minimalradius im Dokument (TP 10f, Aufgabe 3): Vorgaben, Kennung und
//! Name, Prüfung, Bearbeiten, Flächenanalysen und Snapshot-Prüfung.

use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_i18n::tr;

fn key(n: u64) -> BodyKey {
    BodyKey {
        feature: n,
        index: 0,
    }
}

fn cur(f: impl FnOnce(&mut CurvatureDef)) -> CurvatureDef {
    let mut d = CurvatureDef::new(vec![key(1)]);
    f(&mut d);
    d
}

fn rad(f: impl FnOnce(&mut MinRadiusDef)) -> MinRadiusDef {
    let mut d = MinRadiusDef::new(vec![key(1)]);
    f(&mut d);
    d
}

#[test]
fn curvature_defaults_match_spec() {
    let d = CurvatureDef::new(vec![key(1), key(2), key(1)]);
    assert_eq!(d.bodies, vec![key(1), key(2)]);
    assert_eq!(d.kind, CurvatureKind::Gauss);
    assert_eq!(d.style, CurvatureStyle::Smooth);
    assert_eq!(d.scale, 50);
    assert_eq!(d.upper_limit, 0.1);
    assert_eq!(d.lower_limit, 0.1);
    assert_eq!(d.opacity_pct, 100);
    assert!(!d.high_quality);
    assert!(d.is_valid());
}

#[test]
fn min_radius_defaults_match_spec() {
    let d = MinRadiusDef::new(vec![key(1)]);
    assert_eq!(d.tool_radius_mm, 25.0);
    assert_eq!(d.min_radius_mm, 1.0);
    assert_eq!(d.opacity_pct, 100);
    assert!(!d.sharp_edges);
    assert!(d.is_valid());
}

#[test]
fn add_uses_shared_counter_and_names() {
    let mut d = Document::new();
    assert_eq!(d.add_zebra(ZebraDef::new(vec![key(1)])), 1);
    let model = d.model_edit_count();
    let edits = d.edit_count();
    let c = d.add_curvature(CurvatureDef::new(vec![key(1), key(1), key(2)]));
    assert_eq!(c, 2);
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.model_edit_count(), model);
    let a = d.analysis(c).unwrap();
    assert_eq!(a.name, tr!("analysis-curvature-name", n = 2));
    assert!(a.visible);
    assert_eq!(a.curvature().unwrap().bodies, vec![key(1), key(2)]);
    let r = d.add_min_radius(MinRadiusDef::new(vec![key(3), key(3)]));
    assert_eq!(r, 3);
    assert_eq!(d.edit_count(), edits + 2);
    assert_eq!(d.model_edit_count(), model);
    let a = d.analysis(r).unwrap();
    assert_eq!(a.name, tr!("analysis-min-radius-name", n = 3));
    assert!(a.visible);
    assert_eq!(a.min_radius().unwrap().bodies, vec![key(3)]);
}

#[test]
fn invalid_values_are_refused() {
    let bad_c = [
        cur(|d| d.scale = 101),
        cur(|d| d.upper_limit = 0.0),
        cur(|d| d.upper_limit = -0.1),
        cur(|d| d.upper_limit = f64::NAN),
        cur(|d| d.lower_limit = f64::INFINITY),
        cur(|d| d.lower_limit = 2e6),
        cur(|d| d.opacity_pct = 101),
    ];
    let bad_r = [
        rad(|d| d.tool_radius_mm = 0.0),
        rad(|d| d.tool_radius_mm = f64::NAN),
        rad(|d| {
            d.tool_radius_mm = 1.0;
            d.min_radius_mm = 2.0;
        }),
        rad(|d| d.min_radius_mm = 1e-7),
        rad(|d| d.opacity_pct = 101),
    ];
    let mut doc = Document::new();
    let c = doc.add_curvature(CurvatureDef::new(vec![key(1)]));
    let r = doc.add_min_radius(MinRadiusDef::new(vec![key(1)]));
    let edits = doc.edit_count();
    for d in bad_c {
        assert!(!d.is_valid());
        assert_eq!(doc.add_curvature(d.clone()), 0);
        doc.edit_curvature(c, d);
    }
    for d in bad_r {
        assert!(!d.is_valid());
        assert_eq!(doc.add_min_radius(d.clone()), 0);
        doc.edit_min_radius(r, d);
    }
    assert_eq!(doc.edit_count(), edits, "refused values change nothing");
    assert_eq!(doc.analysis(c).unwrap().curvature().unwrap().scale, 50);
}

#[test]
fn min_radius_equal_to_tool_is_valid() {
    let d = rad(|d| {
        d.tool_radius_mm = 5.0;
        d.min_radius_mm = 5.0;
    });
    assert!(d.is_valid());
}

#[test]
fn edit_is_one_step_and_same_def_is_none() {
    let mut d = Document::new();
    let c = d.add_curvature(CurvatureDef::new(vec![key(1)]));
    let r = d.add_min_radius(MinRadiusDef::new(vec![key(1)]));
    let edits = d.edit_count();
    let model = d.model_edit_count();
    let changed = CurvatureDef {
        kind: CurvatureKind::PrincipalMax,
        style: CurvatureStyle::Bands,
        scale: 10,
        ..CurvatureDef::new(vec![key(1), key(2)])
    };
    d.edit_curvature(c, changed.clone());
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.analysis(c).unwrap().curvature(), Some(&changed));
    d.edit_curvature(c, changed);
    assert_eq!(d.edit_count(), edits + 1, "the same definition is no step");
    let changed = MinRadiusDef {
        sharp_edges: true,
        ..MinRadiusDef::new(vec![key(1)])
    };
    d.edit_min_radius(r, changed.clone());
    assert_eq!(d.edit_count(), edits + 2);
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.analysis(r).unwrap().min_radius(), Some(&changed));
    d.edit_min_radius(r, changed);
    assert_eq!(d.edit_count(), edits + 2, "the same definition is no step");
    d.edit_curvature(99, CurvatureDef::new(vec![]));
    assert_eq!(d.edit_count(), edits + 2, "an unknown id changes nothing");
}

#[test]
fn edit_of_other_kind_is_ignored() {
    let mut d = Document::new();
    let z = d.add_zebra(ZebraDef::new(vec![key(1)]));
    let c = d.add_curvature(CurvatureDef::new(vec![key(1)]));
    let edits = d.edit_count();
    d.edit_curvature(z, CurvatureDef::new(vec![key(2)]));
    d.edit_min_radius(z, MinRadiusDef::new(vec![key(2)]));
    d.edit_min_radius(c, MinRadiusDef::new(vec![key(2)]));
    d.edit_zebra(c, ZebraDef::new(vec![key(2)]));
    assert_eq!(d.edit_count(), edits);
}

#[test]
fn surface_ref_covers_all_colouring_kinds() {
    let mut d = Document::new();
    let z = d.add_zebra(ZebraDef::new(vec![key(1)]));
    let c = d.add_curvature(CurvatureDef::new(vec![key(2)]));
    let r = d.add_min_radius(MinRadiusDef::new(vec![key(3)]));
    let com = d.add_center_of_mass(vec![key(4)]);
    let s = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let sref = |id| d.analysis(id).unwrap().surface();
    assert!(matches!(sref(z), Some(SurfaceRef::Zebra(_))));
    assert!(matches!(sref(c), Some(SurfaceRef::Curvature(_))));
    assert!(matches!(sref(r), Some(SurfaceRef::MinRadius(_))));
    assert_eq!(sref(z).unwrap().bodies(), &[key(1)]);
    assert_eq!(sref(c).unwrap().bodies(), &[key(2)]);
    assert_eq!(sref(r).unwrap().bodies(), &[key(3)]);
    assert!(sref(com).is_none());
    assert!(sref(s).is_none());
    for id in [c, r] {
        let a = d.analysis(id).unwrap();
        assert!(a.bodies().is_empty());
        assert!(!a.is_center_of_mass());
    }
}

#[test]
fn snapshot_with_invalid_curvature_is_rejected() {
    let mut d = Document::new();
    d.add_curvature(CurvatureDef::new(vec![key(1)]));
    d.add_min_radius(MinRadiusDef::new(vec![key(1)]));
    assert!(Document::from_snapshot(d.snapshot(), 0.05).is_ok());
    let mut s = d.snapshot();
    s.materials.analyses[0].kind = AnalysisKind::Curvature(cur(|d| d.scale = 101));
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = d.snapshot();
    s.materials.analyses[1].kind = AnalysisKind::MinRadius(rad(|d| d.min_radius_mm = 30.0));
    assert!(Document::from_snapshot(s, 0.05).is_err());
}
