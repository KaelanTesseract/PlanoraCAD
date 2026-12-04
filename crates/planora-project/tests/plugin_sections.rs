//! Dateiformat 24 (Plug-ins Etappe 2, Task 2): Plug-in-Abschnitte stehen als Verweis in der
//! Versionsdatei; die Bytes liegen nach Prüfsumme in `plugin-daten/<sha256>.bin` im
//! Dokumentordner. Nur ein Dokument mit Abschnitten wird mit Format 24 geschrieben.

use planora_feature::{Document, PluginSection, SectionData, Snapshot};
use planora_project::docstore::*;
use planora_project::fsutil::new_id;
use planora_project::plugin_blobs::{self, BLOB_DIR};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    std::env::temp_dir().join(format!("planora-blobs-{}.pcad", new_id()))
}

fn format_of(text: &str) -> u64 {
    let v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["format"].as_u64().unwrap()
}

/// Leeres Dokument mit den Abschnitten `(id, schema, bytes)`.
fn snap(sections: &[(&str, u32, &[u8])]) -> Snapshot {
    let mut s = Document::new().snapshot();
    for (id, schema, bytes) in sections {
        s.plugin_sections.insert(
            id.to_string(),
            Arc::new(PluginSection::new(*schema, bytes.to_vec())),
        );
    }
    s
}

fn hex(bytes: &[u8]) -> String {
    PluginSection::hash_of(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn blob_name(bytes: &[u8]) -> String {
    format!("{}.bin", hex(bytes))
}

fn blobs(doc: &Path) -> BTreeSet<String> {
    match std::fs::read_dir(doc.join(BLOB_DIR)) {
        Ok(rd) => rd
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => BTreeSet::new(),
    }
}

fn loaded_bytes(s: &Snapshot, id: &str) -> Vec<u8> {
    match &s.plugin_sections[id].data {
        SectionData::Loaded { bytes, .. } => bytes.to_vec(),
        d => panic!("nicht geladen: {d:?}"),
    }
}

fn is_damaged(s: &Snapshot, id: &str) -> bool {
    matches!(s.plugin_sections[id].data, SectionData::Damaged { .. })
}

#[test]
fn format_version_is_27() {
    assert_eq!(FORMAT_VERSION, 28);
}

/// Jede vorhandene Testdatei (ohne Abschnitte) lädt und wird bytegleich wieder geschrieben, mit
/// unverändertem Format und ohne `plugin_abschnitte`.
#[test]
fn old_files_byte_identical() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut seen = 0;
    for dir in [
        "data",
        "fixtures",
        "fixtures_format18",
        "fixtures_old_smooth",
        "fixtures_format21",
        "fixtures_format22",
        "step_fixtures",
    ] {
        let mut entries: Vec<_> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        entries.sort();
        for p in entries {
            let name = p.display().to_string();
            let raw = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            let text = raw.trim_end_matches('\n');
            let before = format_of(text);
            let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(snap.plugin_sections.is_empty(), "{name}");
            let back = encode_version(&snap).unwrap();
            assert_eq!(back, text, "{name}");
            assert_eq!(format_of(&back), before, "{name}");
            assert!(!back.contains("plugin_abschnitte"), "{name}");
            seen += 1;
        }
    }
    assert!(seen >= 17, "{seen}");
}

#[test]
fn format_24_only_with_sections() {
    let empty = snap(&[]);
    assert!(required_format(&empty) <= 23);
    let text = encode_version(&empty).unwrap();
    assert!(format_of(&text) <= 23);
    assert!(!text.contains("plugin_abschnitte"));

    let s = snap(&[("de.beispiel.notizen", 3, b"hallo")]);
    assert_eq!(required_format(&s), 24);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 24);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let e = &v["plugin_abschnitte"]["de.beispiel.notizen"];
    assert_eq!(e["schema"], 3);
    assert_eq!(e["datei"], blob_name(b"hallo"));
    assert_eq!(e["groesse"], 5);
    assert_eq!(
        e.as_object().unwrap().len(),
        3,
        "nur schema, datei, groesse: {e}"
    );

    // Laufzeitsperre steht nie in der Datei.
    let mut locked = s.clone();
    let mut sec = (*locked.plugin_sections["de.beispiel.notizen"]).clone();
    sec.read_only = true;
    locked
        .plugin_sections
        .insert("de.beispiel.notizen".into(), Arc::new(sec));
    assert_eq!(encode_version(&locked).unwrap(), text);

    // Eine Datei unter Format 24 mit Abschnitten ist beschädigt.
    let old = text.replacen("\"format\": 24", "\"format\": 23", 1);
    let err = decode_version(&old, "x.json").unwrap_err();
    assert!(matches!(err, ProjectError::Corrupt { .. }), "{err:?}");

    // Ohne Dokumentordner bleibt der Abschnitt ein Platzhalter mit seinem Verweis.
    let back = decode_version(&text, "x.json").unwrap();
    match &back.plugin_sections["de.beispiel.notizen"].data {
        SectionData::Damaged {
            file,
            size,
            hash_hex,
        } => {
            assert_eq!(file, &blob_name(b"hallo"));
            assert_eq!(*size, 5);
            assert_eq!(hash_hex, &hex(b"hallo"));
        }
        d => panic!("{d:?}"),
    }
    assert_eq!(back.plugin_sections["de.beispiel.notizen"].schema, 3);
}

#[test]
fn format_too_new_26_rejected() {
    let text = encode_version(&snap(&[("a", 1, b"x")])).unwrap().replacen(
        "\"format\": 24",
        "\"format\": 29",
        1,
    );
    let e = decode_version(&text, "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::TooNew { found: 29, .. }), "{e:?}");
}

#[test]
fn roundtrip_with_blob() {
    let p = dir();
    let s = snap(&[("a", 1, b"erste Daten"), ("b", 2, b"")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    assert_eq!(
        std::fs::read(p.join(BLOB_DIR).join(blob_name(b"erste Daten"))).unwrap(),
        b"erste Daten"
    );
    let back = st.load_version(1).unwrap();
    assert_eq!(loaded_bytes(&back, "a"), b"erste Daten");
    assert_eq!(loaded_bytes(&back, "b"), b"");
    assert_eq!(back.plugin_sections["b"].schema, 2);
    assert!(back.same_content(&s));
    let direct = read_version(&p, 1).unwrap();
    assert!(direct.same_content(&s));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn ten_versions_one_blob() {
    let p = dir();
    let s = snap(&[("a", 1, b"gleich")]);
    let mut st = DocStore::create(&p, &s, "").unwrap();
    let path = p.join(BLOB_DIR).join(blob_name(b"gleich"));
    let first = std::fs::metadata(&path).unwrap().modified().unwrap();
    for _ in 0..9 {
        st.save(None, &s, "", None).unwrap();
    }
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"gleich")]));
    // Die vorhandene Datei wird nicht neu geschrieben.
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), first);
    for n in 1..=10 {
        assert_eq!(loaded_bytes(&st.load_version(n).unwrap(), "a"), b"gleich");
    }
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn missing_blob_is_damaged_and_kept() {
    let p = dir();
    let s = snap(&[("a", 4, b"weg damit"), ("b", 1, b"bleibt")]);
    let mut st = DocStore::create(&p, &s, "").unwrap();
    std::fs::remove_file(p.join(BLOB_DIR).join(blob_name(b"weg damit"))).unwrap();

    let back = st.load_version(1).unwrap();
    assert!(is_damaged(&back, "a"));
    assert_eq!(loaded_bytes(&back, "b"), b"bleibt");
    assert_eq!(back.plugin_sections["a"].schema, 4);

    // Der Hinweis kommt aus `load_into`.
    let text = std::fs::read_to_string(p.join(VERSIONS_DIR).join("0001.json")).unwrap();
    let mut raw = decode_version(&text, "x").unwrap();
    let hints = plugin_blobs::load_into(&p, &mut raw);
    assert_eq!(hints.len(), 1, "{hints:?}");
    assert!(hints[0].contains('a'), "{hints:?}");

    // Erneutes Speichern verweist unverändert auf die alte Datei.
    let n = st.save(None, &back, "", None).unwrap();
    let text2 = std::fs::read_to_string(p.join(VERSIONS_DIR).join(format!("{n:04}.json"))).unwrap();
    let v1: serde_json::Value = serde_json::from_str(&text).unwrap();
    let v2: serde_json::Value = serde_json::from_str(&text2).unwrap();
    assert_eq!(v1["plugin_abschnitte"], v2["plugin_abschnitte"]);
    assert!(is_damaged(&st.load_version(n).unwrap(), "a"));

    // Kehrt die Datei zurück, ist der Abschnitt wieder lesbar.
    std::fs::write(p.join(BLOB_DIR).join(blob_name(b"weg damit")), b"weg damit").unwrap();
    assert_eq!(
        loaded_bytes(&st.load_version(n).unwrap(), "a"),
        b"weg damit"
    );
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn wrong_hash_is_damaged() {
    let p = dir();
    let s = snap(&[("a", 1, b"original")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    let path = p.join(BLOB_DIR).join(blob_name(b"original"));
    // gleiche Länge, anderer Inhalt
    std::fs::write(&path, b"ORIGINAL").unwrap();
    let back = st.load_version(1).unwrap();
    assert!(is_damaged(&back, "a"));
    let mut raw = decode_version(&encode_version(&s).unwrap(), "x").unwrap();
    assert_eq!(plugin_blobs::load_into(&p, &mut raw).len(), 1);
    // andere Länge
    std::fs::write(&path, b"zu lang geraten").unwrap();
    assert!(is_damaged(&st.load_version(1).unwrap(), "a"));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Eine Datei über 64 MiB wird nicht gelesen (Prüfung über die Länge vorher).
#[test]
fn oversized_blob_is_damaged() {
    let p = dir();
    let s = snap(&[("a", 1, b"klein")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    let f = std::fs::File::create(p.join(BLOB_DIR).join(blob_name(b"klein"))).unwrap();
    f.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(f);
    assert!(is_damaged(&st.load_version(1).unwrap(), "a"));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Ein Verweis, der kein Prüfsummenname ist, wird nie geöffnet (kein Weg aus dem Ordner).
#[test]
fn foreign_file_names_are_never_opened() {
    let p = dir();
    let s = snap(&[("a", 1, b"geheim")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    std::fs::write(p.join("geheim.bin"), b"geheim").unwrap();
    let text = encode_version(&s)
        .unwrap()
        .replace(&blob_name(b"geheim"), "../geheim.bin");
    let mut raw = decode_version(&text, "x").unwrap();
    let hints = plugin_blobs::load_into(&p, &mut raw);
    assert!(is_damaged(&raw, "a"));
    assert_eq!(hints.len(), 1);
    // Wieder geschrieben bleibt der fremde Verweis unverändert.
    assert!(encode_version(&raw).unwrap().contains("../geheim.bin"));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn gc_keeps_referenced() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    st.save(None, &snap(&[("a", 1, b"A"), ("b", 1, b"B")]), "", None)
        .unwrap();
    st.save(Some(1), &snap(&[("c", 1, b"C")]), "", Some("Z"))
        .unwrap();
    st.set_active_branch(MAIN_BRANCH).unwrap();
    st.write_autosave(Some(2), &snap(&[("d", 1, b"D")]))
        .unwrap();
    std::fs::write(p.join(BLOB_DIR).join("notiz.txt"), b"fremd").unwrap();
    let all = |names: &[&[u8]]| -> BTreeSet<String> {
        let mut s: BTreeSet<String> = names.iter().map(|b| blob_name(b)).collect();
        s.insert("notiz.txt".into());
        s
    };
    assert_eq!(blobs(&p), all(&[b"A", b"B", b"C", b"D"]));

    st.delete_branch("Z").unwrap();
    assert_eq!(blobs(&p), all(&[b"A", b"B", b"D"]));
    st.delete_version(2).unwrap();
    assert_eq!(blobs(&p), all(&[b"A", b"D"]));
    st.discard_autosave();
    assert_eq!(blobs(&p), all(&[b"A"]));
    assert_eq!(loaded_bytes(&st.load_version(1).unwrap(), "a"), b"A");

    // Eine unlesbare Version: nichts wird gelöscht.
    let n = st.save(None, &snap(&[("e", 1, b"E")]), "", None).unwrap();
    let m = st.save(None, &snap(&[]), "", None).unwrap();
    std::fs::write(p.join(VERSIONS_DIR).join(format!("{n:04}.json")), b"kaputt").unwrap();
    st.write_autosave(Some(m), &snap(&[("f", 1, b"F")]))
        .unwrap();
    st.discard_autosave();
    assert!(blobs(&p).contains(&blob_name(b"F")), "{:?}", blobs(&p));
    assert!(blobs(&p).contains(&blob_name(b"E")));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Schlägt das Schreiben der Versionsdatei fehl, bleibt die alte Version lesbar; die schon
/// geschriebene `.bin` verschwindet beim nächsten Löschen.
#[test]
fn crash_between_blob_and_version() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[]), "").unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    // Die Zwischendatei der dritten Version kann nicht angelegt werden.
    std::fs::create_dir_all(p.join(VERSIONS_DIR).join("0003.json.tmp")).unwrap();
    assert!(
        st.save(None, &snap(&[("a", 1, b"verwaist")]), "", None)
            .is_err()
    );
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"verwaist")]));
    assert_eq!(st.info().versions.len(), 2);
    assert!(st.load_version(2).unwrap().plugin_sections.is_empty());
    drop(st);
    let (st, _) = DocStore::open(&p, LockMode::Acquire).unwrap();
    assert!(read_version(&p, 1).is_ok());
    let mut st = st;
    st.delete_version(2).unwrap();
    assert!(blobs(&p).is_empty(), "{:?}", blobs(&p));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn autosave_references_kept() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[]), "").unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    st.write_autosave(Some(1), &snap(&[("a", 7, b"nur im Autosave")]))
        .unwrap();
    st.delete_version(2).unwrap();
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"nur im Autosave")]));
    let a = st.read_autosave().unwrap().unwrap();
    assert_eq!(loaded_bytes(&a.snapshot, "a"), b"nur im Autosave");
    assert_eq!(a.snapshot.plugin_sections["a"].schema, 7);
    st.discard_autosave();
    assert!(blobs(&p).is_empty());
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Wiederherstellen einer Version mit Abschnitt verweist auf dieselbe Datei.
#[test]
fn restore_keeps_the_blob() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[("a", 1, b"alt")]), "").unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    let n = st.restore(1, MAIN_BRANCH).unwrap();
    assert_eq!(loaded_bytes(&st.load_version(n).unwrap(), "a"), b"alt");
    assert_eq!(blobs(&p).len(), 1);
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

// ---- Fix-Runde 1 ------------------------------------------------------------------------

/// Eine verdorbene `.bin` gleicher Länge wird beim nächsten Speichern mit den richtigen Bytes
/// ersetzt (in einer neuen Sitzung ist der Name noch nicht geprüft).
#[test]
fn corrupt_blob_of_same_length_is_repaired_on_save() {
    let p = dir();
    let s = snap(&[("a", 1, b"richtig")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    drop(st);
    let path = p.join(BLOB_DIR).join(blob_name(b"richtig"));
    std::fs::write(&path, b"RICHTIG").unwrap();
    let (mut st, _) = DocStore::open(&p, LockMode::Acquire).unwrap();
    assert!(is_damaged(&st.load_version(1).unwrap(), "a"));
    let n = st.save(None, &s, "", None).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"richtig");
    assert_eq!(loaded_bytes(&st.load_version(n).unwrap(), "a"), b"richtig");
    assert_eq!(loaded_bytes(&st.load_version(1).unwrap(), "a"), b"richtig");
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// „Speichern unter“: Die Datei eines beschädigten Abschnitts kommt byte-genau mit; fehlt sie
/// in der Quelle, bleibt nur der Verweis.
#[test]
fn save_as_copies_damaged_blobs() {
    let a = dir();
    let s = snap(&[("x", 1, b"Inhalt"), ("y", 1, b"geladen")]);
    let st = DocStore::create(&a, &s, "").unwrap();
    let name = blob_name(b"Inhalt");
    std::fs::write(a.join(BLOB_DIR).join(&name), b"verdorben, andere Laenge").unwrap();
    let back = st.load_version(1).unwrap();
    assert!(is_damaged(&back, "x"));

    let b = dir();
    let copy = DocStore::create_from(&b, &back, "", Some(&a)).unwrap();
    assert_eq!(
        std::fs::read(b.join(BLOB_DIR).join(&name)).unwrap(),
        b"verdorben, andere Laenge"
    );
    assert_eq!(
        std::fs::read(b.join(BLOB_DIR).join(blob_name(b"geladen"))).unwrap(),
        b"geladen"
    );
    let v = copy.load_version(1).unwrap();
    assert!(is_damaged(&v, "x"));
    assert_eq!(loaded_bytes(&v, "y"), b"geladen");

    // Quelle ohne Datei: Verweis bleibt, nichts wird erfunden.
    std::fs::remove_file(a.join(BLOB_DIR).join(&name)).unwrap();
    let c = dir();
    let copy2 = DocStore::create_from(&c, &back, "", Some(&a)).unwrap();
    assert!(!c.join(BLOB_DIR).join(&name).exists());
    let text = std::fs::read_to_string(c.join(VERSIONS_DIR).join("0001.json")).unwrap();
    assert!(text.contains(&name));
    drop((st, copy, copy2));
    for d in [a, b, c] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Die Lesewege geben die Hinweise zu beschädigten Abschnitten mit.
#[test]
fn read_paths_return_plugin_notes() {
    let p = dir();
    let s = snap(&[("a", 1, b"weg")]);
    let st = DocStore::create(&p, &s, "").unwrap();
    st.write_autosave(Some(1), &s).unwrap();
    assert!(st.load_version_noted(1).unwrap().1.is_empty());
    std::fs::remove_file(p.join(BLOB_DIR).join(blob_name(b"weg"))).unwrap();
    let (snap1, notes) = st.load_version_noted(1).unwrap();
    assert!(is_damaged(&snap1, "a"));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(read_version_noted(&p, 1).unwrap().1, notes);
    assert_eq!(st.read_autosave().unwrap().unwrap().plugin_notes, notes);
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Eine fehlende Versionsdatei verweist auf nichts und hält das Aufräumen nicht auf.
#[test]
fn missing_version_file_does_not_block_gc() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    st.save(None, &snap(&[("b", 1, b"B")]), "", None).unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    std::fs::remove_file(p.join(VERSIONS_DIR).join("0002.json")).unwrap();
    st.delete_version(3).unwrap();
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"A")]));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Ersetzt eine Autosicherung eine mit anderen Plug-in-Daten, wird aufgeräumt.
#[test]
fn replacing_an_autosave_collects_its_blobs() {
    let p = dir();
    let st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    st.write_autosave(Some(1), &snap(&[("d", 1, b"D")]))
        .unwrap();
    assert!(blobs(&p).contains(&blob_name(b"D")));
    st.write_autosave(Some(1), &snap(&[("e", 1, b"E")]))
        .unwrap();
    assert_eq!(
        blobs(&p),
        BTreeSet::from([blob_name(b"A"), blob_name(b"E")])
    );
    drop(st);
    // auch eine Sicherung aus einer früheren Sitzung (Verweise erst von der Platte)
    let (st, _) = DocStore::open(&p, LockMode::Acquire).unwrap();
    st.write_autosave(Some(1), &snap(&[])).unwrap();
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"A")]));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Lässt sich eine Datei nicht löschen, räumt das Aufräumen den Rest trotzdem weg.
#[cfg(windows)]
#[test]
fn gc_goes_on_after_a_failed_delete() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[]), "").unwrap();
    st.save(
        None,
        &snap(&[("x", 1, b"X"), ("y", 1, b"Y"), ("z", 1, b"Z")]),
        "",
        None,
    )
    .unwrap();
    let names: Vec<String> = [b"X", b"Y", b"Z"].iter().map(|b| blob_name(*b)).collect();
    // ohne Freigabe zum Löschen geöffnet: lässt sich nicht löschen
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(p.join(BLOB_DIR).join(&names[1]))
        .unwrap();
    st.delete_version(2).unwrap();
    assert_eq!(blobs(&p), BTreeSet::from([names[1].clone()]));
    let count = plugin_blobs::collect_garbage(&p, &BTreeSet::new()).unwrap();
    assert_eq!(count.failed, 1);
    drop(held);
    let count = plugin_blobs::collect_garbage(&p, &BTreeSet::new()).unwrap();
    assert_eq!((count.removed, count.failed), (1, 0));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// Legt `link` als Verweis (Unix) bzw. Junction (Windows) auf das Verzeichnis `target` an.
fn dir_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "Junction anlegen");
    }
}

/// Ist `plugin-daten` ein Verweis oder eine Junction, wird dort weder geschrieben noch
/// aufgeräumt.
#[test]
fn foreign_blob_dir_is_neither_written_nor_cleaned() {
    let p = dir();
    let outside = dir();
    std::fs::create_dir_all(&outside).unwrap();
    let mut st = DocStore::create(&p, &snap(&[]), "").unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    dir_link(&outside, &p.join(BLOB_DIR));
    let stray = outside.join(blob_name(b"fremd"));
    std::fs::write(&stray, b"fremd").unwrap();

    st.delete_version(2).unwrap();
    assert!(stray.exists(), "nichts außerhalb gelöscht");

    let err = st
        .save(None, &snap(&[("a", 1, b"neu")]), "", None)
        .unwrap_err();
    assert!(err.to_string().contains(BLOB_DIR), "{err}");
    assert!(!outside.join(blob_name(b"neu")).exists());
    assert_eq!(st.info().versions.len(), 1);
    drop(st);
    let _ =
        std::fs::remove_dir(p.join(BLOB_DIR)).or_else(|_| std::fs::remove_file(p.join(BLOB_DIR)));
    let _ = std::fs::remove_dir_all(&p);
    let _ = std::fs::remove_dir_all(&outside);
}

// ---- Restpunkte Task 5: Programmprotokoll, Aufräumen, „Speichern unter“, Ordner statt Datei ----

/// Hinweise, die in diesem Testprogramm im Programmprotokoll ankamen (die Senke ist ein
/// `fn`-Zeiger und schreibt hierhin).
static PROTOKOLL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn protokoll_senke(text: &dyn Fn() -> String) {
    PROTOKOLL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(text());
}

fn protokoll_hat(text: &str) -> bool {
    PROTOKOLL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|t| t == text)
}

/// E2-014: Lässt sich beim Aufräumen eine Version nicht lesen, steht der Hinweis im
/// Programmprotokoll (ohne Pfad), nicht nur auf stderr.
#[test]
fn cleanup_messages_go_to_log() {
    planora_project::protokoll::set_sink(protokoll_senke);
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    st.save(None, &snap(&[("b", 1, b"B")]), "", None).unwrap();
    st.save(None, &snap(&[]), "", None).unwrap();
    // Version 2 unlesbar: nichts lässt sich als unbenutzt beweisen.
    std::fs::write(p.join(VERSIONS_DIR).join("0002.json"), "kaputt").unwrap();
    st.delete_version(3).unwrap();
    let text = planora_i18n::tr!("proj-plugin-gc-skipped");
    assert!(protokoll_hat(&text), "{text} fehlt im Protokoll");
    assert!(
        !text.contains(&p.display().to_string()),
        "kein Pfad: {text}"
    );
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// E2-015: Ändern sich in der Autosicherung nur die Bytes eines Abschnitts (gleiche Liste der
/// Abschnitte), wird nicht aufgeräumt; die alte Datei bleibt bis zum Verwerfen der Sicherung.
/// Fällt ein Abschnitt weg, wird aufgeräumt.
#[test]
fn autosave_byte_change_skips_cleanup() {
    let p = dir();
    let st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    st.write_autosave(Some(1), &snap(&[("a", 1, b"B1"), ("c", 1, b"C")]))
        .unwrap();
    st.write_autosave(Some(1), &snap(&[("a", 1, b"B2"), ("c", 1, b"C")]))
        .unwrap();
    assert_eq!(
        blobs(&p),
        BTreeSet::from([
            blob_name(b"A"),
            blob_name(b"B1"),
            blob_name(b"B2"),
            blob_name(b"C")
        ]),
        "nur Bytes geändert: kein Aufräumen"
    );
    // Ein Abschnitt fällt weg: jetzt wird aufgeräumt (auch die liegen gebliebene B1).
    st.write_autosave(Some(1), &snap(&[("a", 1, b"B2")]))
        .unwrap();
    assert_eq!(
        blobs(&p),
        BTreeSet::from([blob_name(b"A"), blob_name(b"B2")])
    );
    st.discard_autosave();
    assert_eq!(blobs(&p), BTreeSet::from([blob_name(b"A")]));
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}

/// E2-016: „Speichern unter“ kopiert eine beschädigte Abschnittsdatei über der Lesegrenze
/// (64 MiB) nicht mit; der Verweis bleibt, ein Hinweis steht im Programmprotokoll.
#[test]
fn save_as_skips_oversized_section() {
    planora_project::protokoll::set_sink(protokoll_senke);
    let a = dir();
    let s = snap(&[("x", 1, b"gross"), ("y", 1, b"klein")]);
    let st = DocStore::create(&a, &s, "").unwrap();
    let name = blob_name(b"gross");
    let f = std::fs::File::create(a.join(BLOB_DIR).join(&name)).unwrap();
    f.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(f);
    let back = st.load_version(1).unwrap();
    assert!(is_damaged(&back, "x"));
    let b = dir();
    let copy = DocStore::create_from(&b, &back, "", Some(&a)).unwrap();
    assert!(!b.join(BLOB_DIR).join(&name).exists(), "nicht mitkopiert");
    let text = std::fs::read_to_string(b.join(VERSIONS_DIR).join("0001.json")).unwrap();
    assert!(text.contains(&name), "Verweis bleibt");
    assert!(protokoll_hat(&planora_i18n::tr!(
        "proj-plugin-copy-too-big"
    )));
    drop((st, copy));
    for d in [a, b] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// E2-017: Liegt am Pfad einer Abschnittsdatei ein Ordner, sagen Lesen und Schreiben das
/// (statt „Datei fehlt“ bzw. eines allgemeinen Dateifehlers).
#[test]
fn dir_at_bin_path_has_own_error() {
    let p = dir();
    let mut st = DocStore::create(&p, &snap(&[("a", 1, b"A")]), "").unwrap();
    let pfad = p.join(BLOB_DIR).join(blob_name(b"A"));
    std::fs::remove_file(&pfad).unwrap();
    std::fs::create_dir_all(pfad.join("drin")).unwrap();
    let (back, notes) = st.load_version_noted(1).unwrap();
    assert!(is_damaged(&back, "a"));
    let ordner = planora_i18n::tr!("proj-plugin-blob-is-folder");
    assert!(notes.iter().any(|n| n.contains(&ordner)), "{notes:?}");
    // Schreiben eines neuen Abschnitts, an dessen Stelle ein Ordner mit Inhalt liegt.
    let neu = p.join(BLOB_DIR).join(blob_name(b"N"));
    std::fs::create_dir_all(neu.join("drin")).unwrap();
    let e = st
        .save(None, &snap(&[("n", 1, b"N")]), "", None)
        .unwrap_err();
    let erwartet = planora_i18n::tr!("proj-plugin-blob-folder-in-way", file = blob_name(b"N"));
    assert_eq!(e.to_string(), erwartet);
    assert!(neu.join("drin").is_dir(), "der Ordner bleibt");
    drop(st);
    let _ = std::fs::remove_dir_all(&p);
}
