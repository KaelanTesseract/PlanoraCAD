//! Feld `hidden_objects` der Konfiguration (Objektsichtbarkeit, TP 7 E3): fehlt es, ist alles an
//! und nichts wird geschrieben; ein falscher Wert macht die Datei nicht unlesbar. Nur mit eigenen
//! Dateien im Temp-Ordner.

use planora_project::config::Config;
use std::path::PathBuf;

fn temp_file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("planora-cfg-objvis-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("config.json")
}

fn cleanup(p: &std::path::Path) {
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn missing_field_means_all_on_and_is_not_written() {
    assert!(Config::default().hidden_objects.is_empty());
    let p = temp_file("fehlt");
    Config::default().save_to(&p).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(!text.contains("hidden_objects"), "{text}");
    cleanup(&p);
}

#[test]
fn hidden_entries_survive_the_round_trip() {
    let p = temp_file("rundlauf");
    Config::update_at(&p, |c| {
        c.hidden_objects = vec!["sketches".into(), "origin_planes".into()];
    })
    .unwrap();
    let c = Config::read_from(&p).unwrap();
    assert_eq!(c.hidden_objects, ["sketches", "origin_planes"]);
    Config::update_at(&p, |c| c.hidden_objects.clear()).unwrap();
    assert!(
        !std::fs::read_to_string(&p)
            .unwrap()
            .contains("hidden_objects")
    );
    cleanup(&p);
}

#[test]
fn a_broken_field_is_read_leniently() {
    let p = temp_file("kaputt");
    std::fs::write(&p, r#"{ "root": "D:/P", "hidden_objects": 3 }"#).unwrap();
    let c = Config::read_from(&p).unwrap();
    assert!(c.hidden_objects.is_empty());
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    std::fs::write(
        &p,
        r#"{ "root": "D:/P", "hidden_objects": ["sketches", 1, "", "sketches", "kuenftig"] }"#,
    )
    .unwrap();
    let c = Config::read_from(&p).unwrap();
    assert_eq!(c.hidden_objects, ["sketches", "kuenftig"]);
    cleanup(&p);
}
