//! Plug-in-Abschnitte im Dokument (Plug-ins Etappe 2, Task 1).

use planora_feature::*;
use std::sync::Arc;

const MIB: usize = 1024 * 1024;

#[test]
fn set_get_remove_roundtrip() {
    let mut d = Document::new();
    assert!(d.plugin_section("a.b").is_none());
    d.set_plugin_section("a.b", PluginSection::new(3, vec![1, 2, 3]))
        .unwrap();
    let s = d.plugin_section("a.b").unwrap();
    assert_eq!(s.schema, 3);
    match &s.data {
        SectionData::Loaded { bytes, hash } => {
            assert_eq!(&bytes[..], &[1, 2, 3]);
            assert_eq!(hash, &PluginSection::hash_of(&[1, 2, 3]));
        }
        other => panic!("Loaded erwartet, bekam {other:?}"),
    }
    assert_eq!(d.plugin_sections().len(), 1);
    d.remove_plugin_section("a.b").unwrap();
    assert!(d.plugin_section("a.b").is_none());
    // Unbekannte Kennung entfernen ist kein Fehler.
    d.remove_plugin_section("a.b").unwrap();
}

#[test]
fn snapshot_restore_contains_sections() {
    let mut d = Document::new();
    d.set_plugin_section("x", PluginSection::new(1, vec![9; 10]))
        .unwrap();
    let snap = d.snapshot();
    let a1 = Arc::clone(d.plugin_section("x").unwrap());
    d.remove_plugin_section("x").unwrap();
    assert!(d.plugin_section("x").is_none());
    d.restore(snap).unwrap();
    assert!(Arc::ptr_eq(&a1, d.plugin_section("x").unwrap()));
    // Auch über den vollen Weg (Modell geändert) und über from_snapshot.
    let snap = d.snapshot();
    let d2 = Document::from_snapshot(snap.clone(), 0.1).unwrap();
    assert!(Arc::ptr_eq(&a1, d2.plugin_section("x").unwrap()));
    let mut d3 = Document::new();
    d3.restore(snap).unwrap();
    assert!(Arc::ptr_eq(&a1, d3.plugin_section("x").unwrap()));
}

#[test]
fn same_bytes_shared() {
    let mut d = Document::new();
    d.set_plugin_section("x", PluginSection::new(1, vec![7; 1000]))
        .unwrap();
    let s1 = d.snapshot();
    let s2 = d.snapshot();
    assert!(Arc::ptr_eq(
        &s1.plugin_sections["x"],
        &s2.plugin_sections["x"]
    ));
    assert!(s1.same_content(&s2));
    d.set_plugin_section("x", PluginSection::new(1, vec![8; 1000]))
        .unwrap();
    assert!(!d.snapshot().same_content(&s1));
}

#[test]
fn limits() {
    let mut d = Document::new();
    let big = |n: usize| PluginSection::new(1, vec![0u8; n]);
    assert!(d.set_plugin_section("a", big(64 * MIB + 1)).is_err());
    assert!(d.plugin_section("a").is_none());
    for i in 0..8 {
        d.set_plugin_section(&format!("s{i}"), big(64 * MIB))
            .unwrap();
    }
    // Summe genau 512 MiB; jedes weitere Byte ist zu viel.
    assert!(d.set_plugin_section("extra", big(1)).is_err());
    // Ersetzen eines vorhandenen Abschnitts zählt den alten nicht doppelt.
    d.set_plugin_section("s0", big(10)).unwrap();
    d.set_plugin_section("extra", big(64 * MIB - 10)).unwrap();
    assert!(d.set_plugin_section("extra2", big(1)).is_err());
}

#[test]
fn damaged_and_read_only_refuse_writes() {
    let mut s = Document::new().snapshot();
    s.plugin_sections.insert(
        "dmg".to_string(),
        Arc::new(PluginSection {
            schema: 1,
            read_only: false,
            data: SectionData::Damaged {
                file: "plugins/dmg.bin".to_string(),
                size: 5,
                hash_hex: "ab".to_string(),
            },
        }),
    );
    let mut ro = PluginSection::new(2, vec![1]);
    ro.read_only = true;
    s.plugin_sections.insert("ro".to_string(), Arc::new(ro));
    let mut d = Document::from_snapshot(s, 0.1).unwrap();
    let before = d.edit_count();
    for id in ["dmg", "ro"] {
        assert!(
            d.set_plugin_section(id, PluginSection::new(1, vec![1]))
                .is_err()
        );
        assert!(d.remove_plugin_section(id).is_err());
        assert!(d.plugin_section(id).is_some());
    }
    assert_eq!(d.edit_count(), before);
    // Ein beschädigter Abschnitt überlebt Snapshot und Wiederherstellen unverändert.
    let snap = d.snapshot();
    assert!(snap.plugin_sections.contains_key("dmg"));
}

#[test]
fn no_recompute() {
    let mut d = Document::new();
    let model = d.model_edit_count();
    let all = d.edit_count();
    d.set_plugin_section("x", PluginSection::new(1, vec![1]))
        .unwrap();
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.edit_count(), all + 1);
    d.remove_plugin_section("x").unwrap();
    assert_eq!(d.model_edit_count(), model);
    assert_eq!(d.edit_count(), all + 2);
}
