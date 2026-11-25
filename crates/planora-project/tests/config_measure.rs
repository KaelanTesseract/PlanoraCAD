//! Abschnitt `measure` der Konfiguration (Messen-Fenster): Vorgaben, Rundlauf, nachsichtiges Lesen.

use planora_project::config::Config;
use std::path::PathBuf;

fn temp_file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("planora-cfg-measure-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("config.json")
}

fn cleanup(p: &std::path::Path) {
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn old_file_without_measure_gets_defaults() {
    let p = temp_file("alt");
    std::fs::write(&p, r#"{ "root": "D:/P" }"#).unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    assert_eq!(c.measure.precision, 3);
    assert_eq!(c.measure.secondary, None);
    assert!(c.measure.snap);
    assert_eq!(c.measure.xyz, "none");
    cleanup(&p);
}

#[test]
fn measure_survives_the_round_trip() {
    let p = temp_file("rundlauf");
    Config::update_at(&p, |c| {
        c.measure.precision = 5;
        c.measure.secondary = Some("ft".to_string());
        c.measure.snap = false;
        c.measure.xyz = "global".to_string();
    })
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.measure.precision, 5);
    assert_eq!(c.measure.secondary.as_deref(), Some("ft"));
    assert!(!c.measure.snap);
    assert_eq!(c.measure.xyz, "global");
    cleanup(&p);
}

#[test]
fn unknown_unit_means_none() {
    let p = temp_file("yd");
    std::fs::write(
        &p,
        r#"{ "root": "D:/P", "measure": { "secondary": "yd", "precision": 2 } }"#,
    )
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.measure.secondary, None);
    assert_eq!(c.measure.precision, 2);
    cleanup(&p);
}

#[test]
fn unreadable_section_falls_back_and_keeps_the_rest() {
    let p = temp_file("kaputt");
    std::fs::write(&p, r#"{ "root": "D:/P", "measure": "kaputt" }"#).unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    assert_eq!(c.measure, Default::default());
    std::fs::write(
        &p,
        r#"{ "root": "D:/P", "measure": { "precision": "x", "snap": 7, "xyz": 3, "secondary": "m" } }"#,
    )
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    assert_eq!(c.measure.precision, 3);
    assert!(c.measure.snap);
    assert_eq!(c.measure.secondary.as_deref(), Some("m"));
    cleanup(&p);
}

#[test]
fn precision_is_capped() {
    let p = temp_file("max");
    std::fs::write(&p, r#"{ "measure": { "precision": 99 } }"#).unwrap();
    assert_eq!(Config::load_from(&p).measure.precision, 8);
    cleanup(&p);
}
