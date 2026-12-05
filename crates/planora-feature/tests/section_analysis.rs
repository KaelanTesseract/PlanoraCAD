//! Querschnittanalyse (10c, Aufgabe 1): allgemeine Analysen, Zähler, Sichtbarkeit, Prüfung und
//! die Regel der Schnittebene.

use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_math::{DVec3, Frame};

fn key(n: u64) -> BodyKey {
    BodyKey {
        feature: n,
        index: 0,
    }
}

fn xy() -> SectionDef {
    SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
}

fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

fn with_angle(base: PlaneBase, angle_deg: f64) -> SectionDef {
    SectionDef {
        angle_deg,
        ..SectionDef::new(base)
    }
}

#[test]
fn add_section_names_and_counts_with_center_of_mass() {
    let mut d = Document::new();
    assert_eq!(d.add_center_of_mass(vec![key(1)]), 1);
    assert_eq!(d.add_section(xy()), 2);
    assert_eq!(d.add_center_of_mass(vec![key(1)]), 3);
    let names: Vec<_> = d
        .materials()
        .analyses
        .iter()
        .map(|a| a.name.clone())
        .collect();
    assert_eq!(names, ["Schwerpunkt1", "Querschnitt2", "Schwerpunkt3"]);
    d.delete_analysis(3);
    assert_eq!(
        d.add_section(xy()),
        4,
        "Löschen setzt den Zähler nicht zurück"
    );
}

#[test]
fn analyses_bump_edit_count_not_model_edit_count() {
    let mut d = Document::new();
    let model = d.model_edit_count();
    let mut last = d.edit_count();
    let mut step = |d: &mut Document| {
        assert!(d.edit_count() > last);
        last = d.edit_count();
        assert_eq!(d.model_edit_count(), model);
    };
    let s = d.add_section(xy());
    step(&mut d);
    d.edit_section(s, with_angle(PlaneBase::Standard(StandardPlane::XZ), 30.0));
    step(&mut d);
    d.rename_analysis(s, "Mitte".into());
    step(&mut d);
    d.set_analysis_visible(s, false);
    step(&mut d);
    let c = d.add_center_of_mass(vec![key(1)]);
    step(&mut d);
    d.set_all_analyses_visible(false);
    step(&mut d);
    d.delete_analysis(c);
    step(&mut d);
}

#[test]
fn showing_a_section_hides_other_sections() {
    let mut d = Document::new();
    let c = d.add_center_of_mass(vec![key(1)]);
    let a = d.add_section(xy());
    let b = d.add_section(xy());
    // Das Anlegen blendet die vorige aus.
    assert!(!d.analysis(a).unwrap().visible);
    assert!(d.analysis(b).unwrap().visible);
    let before = d.snapshot();
    let edits = d.edit_count();
    d.set_analysis_visible(a, true);
    assert_eq!(d.edit_count(), edits + 1, "ein Schritt");
    assert!(d.analysis(a).unwrap().visible);
    assert!(!d.analysis(b).unwrap().visible);
    assert!(d.analysis(c).unwrap().visible, "Schwerpunkt bleibt");
    assert_eq!(d.restore(before.clone()).unwrap(), RestoreKind::Annotations);
    assert!(!d.analysis(a).unwrap().visible);
    assert!(d.analysis(b).unwrap().visible);
    assert!(d.snapshot().same_content(&before));
}

#[test]
fn set_all_visible_true_keeps_sections() {
    let mut d = Document::new();
    let c = d.add_center_of_mass(vec![key(1)]);
    let a = d.add_section(xy());
    let b = d.add_section(xy());
    d.set_all_analyses_visible(false);
    for id in [a, b, c] {
        assert!(!d.analysis(id).unwrap().visible);
    }
    d.set_analysis_visible(a, true);
    d.set_all_analyses_visible(true);
    assert!(d.analysis(c).unwrap().visible);
    assert!(d.analysis(a).unwrap().visible);
    assert!(!d.analysis(b).unwrap().visible);
    d.set_all_analyses_visible(false);
    assert!(d.materials().analyses.iter().all(|x| !x.visible));
}

#[test]
fn check_rejects_nan_offset_and_angle_181() {
    let mut d = Document::new();
    d.add_section(xy());
    let with = |def: SectionDef| {
        let mut s = d.snapshot();
        s.materials.analyses[0].kind = AnalysisKind::Section(def);
        Document::from_snapshot(s, 0.05)
    };
    assert!(
        with(SectionDef {
            offset_mm: f64::NAN,
            ..xy()
        })
        .is_err()
    );
    assert!(
        with(SectionDef {
            offset_mm: f64::INFINITY,
            ..xy()
        })
        .is_err()
    );
    assert!(with(with_angle(PlaneBase::Standard(StandardPlane::XY), 181.0)).is_err());
    assert!(with(with_angle(PlaneBase::Standard(StandardPlane::XY), f64::NAN)).is_err());
    assert!(with(with_angle(PlaneBase::Standard(StandardPlane::XY), 180.0)).is_ok());
    assert!(with(with_angle(PlaneBase::Standard(StandardPlane::XY), -180.0)).is_ok());
    // Auch die Setter lassen ungültige Zahlen nicht ins Dokument.
    let id = d.add_section(SectionDef {
        offset_mm: f64::NAN,
        ..xy()
    });
    assert_eq!(id, 0);
}

#[test]
fn check_rejects_duplicate_id_across_kinds() {
    let mut d = Document::new();
    d.add_center_of_mass(vec![key(1)]);
    d.add_section(xy());
    let mut s = d.snapshot();
    s.materials.analyses[1].id = 1;
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = d.snapshot();
    s.materials.analyses[1].name = "x".repeat(MAX_MATERIAL_TEXT_CHARS + 1);
    assert!(Document::from_snapshot(s, 0.05).is_err());
}

#[test]
fn limit_counts_both_kinds() {
    let mut d = Document::new();
    let mut s = d.snapshot();
    for i in 0..MAX_ANALYSES as u32 {
        let a = if i % 2 == 0 {
            Analysis::center_of_mass(i + 1, format!("S{i}"), vec![], true)
        } else {
            Analysis {
                id: i + 1,
                name: format!("Q{i}"),
                visible: false,
                kind: AnalysisKind::Section(xy()),
            }
        };
        s.materials.analyses.push(a);
    }
    s.materials.next_analysis = MAX_ANALYSES as u32 + 1;
    d = Document::from_snapshot(s, 0.05).unwrap();
    let edits = d.edit_count();
    assert_eq!(d.add_section(xy()), 0);
    assert_eq!(d.add_center_of_mass(vec![]), 0);
    assert_eq!(d.edit_count(), edits);
    assert_eq!(d.materials().analyses.len(), MAX_ANALYSES);
}

#[test]
fn section_plane_xy_angle_90_rotates_about_world_x() {
    let base = StandardPlane::XY.frame();
    let (f, hidden) = section_plane(
        &base,
        &with_angle(PlaneBase::Standard(StandardPlane::XY), 90.0),
    );
    assert!(near(f.z, DVec3::new(0.0, -1.0, 0.0)));
    assert!(near(hidden, DVec3::new(0.0, -1.0, 0.0)));
    assert!(near(f.x, DVec3::X));
    assert!(near(f.origin, DVec3::ZERO));
    assert!(f.is_orthonormal(1e-9));
    // Ein Punkt auf der Achse bleibt liegen.
    assert!(near(
        f.to_local(DVec3::new(5.0, 0.0, 0.0)),
        DVec3::new(5.0, 0.0, 0.0)
    ));
}

#[test]
fn section_plane_yz_uses_world_y() {
    let base = StandardPlane::YZ.frame();
    let (f, hidden) = section_plane(
        &base,
        &with_angle(PlaneBase::Standard(StandardPlane::YZ), 90.0),
    );
    assert!(near(hidden, DVec3::new(0.0, 0.0, -1.0)));
    assert!(near(f.z, hidden));
    // Die Weltachse Y liegt in der Ebene und bleibt fest.
    assert!(near(f.x, DVec3::Y));
}

#[test]
fn section_plane_xz_uses_world_x() {
    let base = StandardPlane::XZ.frame();
    let (f, _) = section_plane(
        &base,
        &with_angle(PlaneBase::Standard(StandardPlane::XZ), 90.0),
    );
    assert!(near(f.x, DVec3::X));
    // Normale (0,−1,0) um X um 90°: (0,0,−1).
    assert!(near(f.z, DVec3::new(0.0, 0.0, -1.0)));
}

#[test]
fn axis_switches_below_10_degrees_to_normal() {
    let tilt = |deg: f64| {
        let r = deg.to_radians();
        Frame::from_origin_normal(DVec3::ZERO, DVec3::new(r.cos(), r.sin(), 0.0))
    };
    let def = with_angle(PlaneBase::Standard(StandardPlane::XY), 90.0);
    // 5° neben X: Achse ist die in die Ebene projizierte Y-Achse und bleibt fest.
    let base = tilt(5.0);
    let (f, _) = section_plane(&base, &def);
    let axis = (DVec3::Y - base.z * DVec3::Y.dot(base.z)).normalize();
    assert!((f.z.dot(axis) - base.z.dot(axis)).abs() < 1e-9);
    assert!((f.x.dot(axis) - base.x.dot(axis)).abs() < 1e-9);
    assert!(!near(f.z, base.z));
    // 15° neben X: Achse ist die projizierte X-Achse.
    let base = tilt(15.0);
    let (f, _) = section_plane(&base, &def);
    let axis = (DVec3::X - base.z * DVec3::X.dot(base.z)).normalize();
    assert!((f.z.dot(axis) - base.z.dot(axis)).abs() < 1e-9);
    assert!((f.y.dot(axis) - base.y.dot(axis)).abs() < 1e-9);
}

#[test]
fn flipped_reverses_hidden_normal_only() {
    let base = StandardPlane::XY.frame();
    let mut def = with_angle(PlaneBase::Standard(StandardPlane::XY), 40.0);
    let (f1, n1) = section_plane(&base, &def);
    def.flipped = true;
    let (f2, n2) = section_plane(&base, &def);
    assert_eq!(f1, f2);
    assert!(near(n2, -n1));
    assert!(near(n1, f1.z));
}

#[test]
fn offset_moves_along_base_normal_before_rotation() {
    let base = StandardPlane::XY.frame();
    let def = SectionDef {
        offset_mm: 7.0,
        angle_deg: 90.0,
        ..xy()
    };
    let (f, _) = section_plane(&base, &def);
    assert!(near(f.origin, DVec3::new(0.0, 0.0, 7.0)));
    // Die Drehachse läuft durch den verschobenen Ursprung (x bleibt, Normale kippt).
    assert!(near(f.z, DVec3::new(0.0, -1.0, 0.0)));
    let (g, _) = section_plane(
        &StandardPlane::YZ.frame(),
        &SectionDef {
            offset_mm: -3.0,
            ..xy()
        },
    );
    assert!(near(g.origin, DVec3::new(-3.0, 0.0, 0.0)));
}
