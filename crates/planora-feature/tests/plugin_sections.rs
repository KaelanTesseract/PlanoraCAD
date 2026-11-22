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

fn damaged(size: u64) -> Arc<PluginSection> {
    Arc::new(PluginSection {
        schema: 1,
        read_only: false,
        data: SectionData::Damaged {
            file: "plugins/d.bin".to_string(),
            size,
            hash_hex: "00".to_string(),
        },
    })
}

#[test]
fn damaged_sizes_never_block_loading() {
    let mut s = Document::new().snapshot();
    s.plugin_sections
        .insert("d1".to_string(), damaged(u64::MAX));
    s.plugin_sections
        .insert("d2".to_string(), damaged(u64::MAX));
    let mut d = Document::from_snapshot(s.clone(), 0.1).unwrap();
    let mut d2 = Document::new();
    d2.restore(s.clone()).unwrap(); // Annotationsweg
    // Voller Weg: Modell unterscheidet sich.
    d.restore(Document::new().snapshot()).unwrap();
    d.restore(s).unwrap();
    // Beim Schreiben zählt ein beschädigter Abschnitt nicht zur Summe.
    let big = PluginSection::new(1, vec![0u8; 64 * MIB]);
    d2.set_plugin_section("n1", big).unwrap();
    assert!(
        d2.set_plugin_section("n2", PluginSection::new(1, vec![0u8; 64 * MIB]))
            .is_ok()
    );
}

#[test]
fn damaged_sections_do_not_count_towards_the_total() {
    // Acht beschädigte Abschnitte mit je 64 MiB gemerkter Größe (zusammen die ganze Grenze):
    // Sie zählen wie bei `check_limits` nicht, ein neuer Abschnitt mit 64 MiB passt.
    let mut s = Document::new().snapshot();
    for i in 0..8 {
        s.plugin_sections
            .insert(format!("d{i}"), damaged(64 * MIB as u64));
    }
    let mut d = Document::from_snapshot(s, 0.1).unwrap();
    d.set_plugin_section("neu", PluginSection::new(1, vec![0u8; 64 * MIB]))
        .unwrap();
}

#[test]
fn same_content_keeps_arc_and_count() {
    let mut d = Document::new();
    d.set_plugin_section("x", PluginSection::new(1, vec![1, 2]))
        .unwrap();
    let a = Arc::clone(d.plugin_section("x").unwrap());
    let n = d.edit_count();
    d.set_plugin_section("x", PluginSection::new(1, vec![1, 2]))
        .unwrap();
    assert!(Arc::ptr_eq(&a, d.plugin_section("x").unwrap()));
    assert_eq!(d.edit_count(), n);
    // Anderes Schema ist eine Änderung.
    d.set_plugin_section("x", PluginSection::new(2, vec![1, 2]))
        .unwrap();
    assert!(!Arc::ptr_eq(&a, d.plugin_section("x").unwrap()));
    assert_eq!(d.edit_count(), n + 1);
}

#[test]
fn equality_uses_hash_and_ignores_read_only() {
    let a = PluginSection::new(1, vec![5; 100]);
    let b = PluginSection::new(1, vec![5; 100]);
    assert_eq!(a, b);
    assert_ne!(a, PluginSection::new(1, vec![6; 100]));
    assert_ne!(a, PluginSection::new(2, vec![5; 100]));
    let mut c = PluginSection::new(1, vec![5; 100]);
    c.read_only = true;
    assert_eq!(a, c);
}

#[test]
fn damaged_value_is_refused_by_set() {
    let mut d = Document::new();
    let v = Arc::try_unwrap(damaged(3)).unwrap();
    assert!(d.set_plugin_section("x", v).is_err());
    assert!(d.plugin_section("x").is_none());
}
