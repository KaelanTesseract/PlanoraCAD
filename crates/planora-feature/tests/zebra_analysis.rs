//! Zebra-Analyse im Dokument (TP 10e, Aufgabe 2): Vorgaben, Kennung und Name, Prüfung,
//! eingefrorene Kamera, Sichtbarkeit und Snapshot-Prüfung.

use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_i18n::tr;
use planora_math::DVec3;

fn key(n: u64) -> BodyKey {
    BodyKey {
        feature: n,
        index: 0,
    }
}

fn xy() -> SectionDef {
    SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
}

/// Eine saubere, rechtshändige Ansicht (Blick entlang −Y).
fn clean_view() -> ZebraView {
    ZebraView {
        eye: DVec3::new(0.0, 100.0, 0.0),
        right: DVec3::X,
        up: DVec3::Z,
        back: DVec3::X.cross(DVec3::Z),
    }
}

#[test]
fn zebra_defaults_match_fusion() {
    let d = ZebraDef::new(vec![key(1), key(2)]);
    assert_eq!(d.bodies, vec![key(1), key(2)]);
    assert_eq!(d.direction, ZebraDirection::Vertical);
    assert_eq!(d.repetitions, 20);
    assert_eq!(d.opacity_pct, 100);
    assert_eq!(d.fixed, None);
    assert!(!d.high_quality);
    assert!(d.is_valid());
}

#[test]
fn add_zebra_uses_shared_counter_and_is_visible() {
    let mut d = Document::new();
    assert_eq!(d.add_center_of_mass(vec![key(1)]), 1);
    let model = d.model_edit_count();
    let edits = d.edit_count();
    let id = d.add_zebra(ZebraDef::new(vec![key(1), key(1), key(2)]));
    assert_eq!(id, 2);
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.model_edit_count(), model);
    let a = d.analysis(id).unwrap();
    assert_eq!(a.name, tr!("analysis-zebra-name", n = 2));
    assert!(a.visible);
    assert_eq!(a.zebra().unwrap().bodies, vec![key(1), key(2)]);
}

#[test]
fn invalid_values_are_refused() {
    let skew = DVec3::new(1.0, 1e-3, 0.0).normalize();
    let bad_views = [
        ZebraView {
            right: DVec3::X * 2.0,
            ..clean_view()
        },
        ZebraView {
            up: (DVec3::Z + DVec3::X * 1e-3).normalize(),
            ..clean_view()
        },
        ZebraView {
            right: skew,
            ..clean_view()
        },
        ZebraView {
            back: -clean_view().back,
            ..clean_view()
        },
        ZebraView {
            eye: DVec3::new(f64::NAN, 0.0, 0.0),
            ..clean_view()
        },
        ZebraView {
            right: DVec3::new(f64::NAN, 0.0, 0.0),
            ..clean_view()
        },
    ];
    let mut defs = vec![
        ZebraDef {
            repetitions: 0,
            ..ZebraDef::new(vec![key(1)])
        },
        ZebraDef {
            repetitions: 101,
            ..ZebraDef::new(vec![key(1)])
        },
        ZebraDef {
            opacity_pct: 101,
            ..ZebraDef::new(vec![key(1)])
        },
    ];
    for v in bad_views {
        defs.push(ZebraDef {
            fixed: Some(v),
            ..ZebraDef::new(vec![key(1)])
        });
    }
    let good = ZebraDef {
        fixed: Some(clean_view()),
        ..ZebraDef::new(vec![key(1)])
    };
    assert!(good.is_valid());

    let mut d = Document::new();
    let id = d.add_zebra(good.clone());
    assert_eq!(id, 1);
    let edits = d.edit_count();
    for def in defs {
        assert!(!def.is_valid());
        assert_eq!(d.add_zebra(def.clone()), 0);
        d.edit_zebra(id, def);
        assert_eq!(d.edit_count(), edits);
        assert_eq!(d.analysis(id).unwrap().zebra(), Some(&good));
    }
    assert_eq!(d.materials().analyses.len(), 1);
}

#[test]
fn orthonormal_view_is_valid_and_right_handed() {
    // Kamerabasis wie bei der Orbit-Kamera (Blick auf das Ziel, Z oben), in f32 gerundet.
    let (yaw, pitch) = (0.7_f64, 1.55_f64);
    let back = DVec3::new(
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        pitch.sin(),
    );
    let right = DVec3::Z.cross(back).normalize();
    let up = back.cross(right);
    let noisy = |v: DVec3, k: f64| {
        DVec3::new(
            f64::from(v.x as f32) + 1e-6 * k,
            f64::from(v.y as f32) - 1e-6 * k,
            f64::from(v.z as f32) + 5e-7 * k,
        )
    };
    let eye = noisy(back * 250.0, 1.0);
    let (r, u) = (noisy(right, 1.0), noisy(up, -1.0));
    let v = ZebraView::orthonormal(eye, r, u);
    let def = ZebraDef {
        fixed: Some(v),
        ..ZebraDef::new(vec![key(1)])
    };
    assert!(def.is_valid());
    assert!((v.right.cross(v.up) - v.back).length() < 1e-12);
    assert!(v.back.dot(back) > 0.999);
    assert_eq!(v.eye, eye);
}

#[test]
fn edit_zebra_is_one_step_and_same_def_is_none() {
    let mut d = Document::new();
    let id = d.add_zebra(ZebraDef::new(vec![key(1)]));
    let edits = d.edit_count();
    let model = d.model_edit_count();
    let changed = ZebraDef {
        direction: ZebraDirection::Horizontal,
        repetitions: 50,
        ..ZebraDef::new(vec![key(1), key(2)])
    };
    d.edit_zebra(id, changed.clone());
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.analysis(id).unwrap().zebra(), Some(&changed));
    d.edit_zebra(id, changed);
    assert_eq!(
        d.edit_count(),
        edits + 1,
        "the same definition changes nothing"
    );
    d.edit_zebra(99, ZebraDef::new(vec![]));
    assert_eq!(d.edit_count(), edits + 1, "an unknown id changes nothing");
    let c = d.add_center_of_mass(vec![key(1)]);
    let edits = d.edit_count();
    d.edit_zebra(c, ZebraDef::new(vec![key(3)]));
    assert_eq!(
        d.edit_count(),
        edits,
        "a center of mass is not edited as zebra"
    );
}

#[test]
fn several_zebras_stay_visible_together() {
    let mut d = Document::new();
    let a = d.add_zebra(ZebraDef::new(vec![key(1)]));
    let b = d.add_zebra(ZebraDef::new(vec![key(2)]));
    assert!(d.analysis(a).unwrap().visible && d.analysis(b).unwrap().visible);
    d.set_analysis_visible(a, false);
    assert!(!d.analysis(a).unwrap().visible);
    assert!(d.analysis(b).unwrap().visible);
    d.set_analysis_visible(a, true);
    assert!(d.analysis(a).unwrap().visible && d.analysis(b).unwrap().visible);
    let s = d.add_section(xy());
    assert!(d.analysis(s).unwrap().visible);
    assert!(d.analysis(a).unwrap().visible && d.analysis(b).unwrap().visible);
    d.set_all_analyses_visible(false);
    assert!(d.materials().analyses.iter().all(|x| !x.visible));
    d.set_all_analyses_visible(true);
    assert!(d.analysis(a).unwrap().visible && d.analysis(b).unwrap().visible);
}

#[test]
fn zebra_is_not_a_center_of_mass() {
    let mut d = Document::new();
    let id = d.add_zebra(ZebraDef::new(vec![key(1)]));
    let a = d.analysis(id).unwrap();
    assert!(a.bodies().is_empty());
    assert!(!a.is_center_of_mass());
    assert!(a.section().is_none());
    assert_eq!(a.zebra().unwrap().bodies, vec![key(1)]);
    let c = d.add_center_of_mass(vec![key(1)]);
    assert!(d.analysis(c).unwrap().is_center_of_mass());
    assert!(d.analysis(c).unwrap().zebra().is_none());
}

#[test]
fn snapshot_with_invalid_zebra_is_rejected() {
    let mut d = Document::new();
    d.add_zebra(ZebraDef::new(vec![key(1)]));
    let ok = d.snapshot();
    assert!(Document::from_snapshot(ok, 0.05).is_ok());
    let mut s = d.snapshot();
    s.materials.analyses[0].kind = AnalysisKind::Zebra(ZebraDef {
        repetitions: 0,
        ..ZebraDef::new(vec![key(1)])
    });
    assert!(Document::from_snapshot(s, 0.05).is_err());
}
