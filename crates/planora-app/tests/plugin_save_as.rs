//! Plug-ins Etappe 2, Task 2: „Speichern unter“ nimmt die Dateien beschädigter
//! Plug-in-Abschnitte aus dem bisherigen Dokumentordner byte-genau mit; beim Öffnen kommen die
//! Hinweise zu beschädigten Abschnitten in die Meldungen.

use planora_app::project_actions::*;
use planora_app::workspace::*;
use planora_feature::{PluginSection, SectionData};
use planora_project::config::Config;
use planora_project::docstore::{DocStore, LockMode};
use planora_project::fsutil::new_id;
use planora_project::library::Library;
use planora_project::plugin_blobs::{BLOB_DIR, file_name};
use std::sync::Arc;

#[test]
fn save_as_keeps_the_files_of_damaged_plugin_sections() {
    let root = std::env::temp_dir().join(format!("planora-plugsave-{}", new_id()));
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let mut st = ProjectsUi::default();
    let p = create_project(&mut w, &mut st, "P").unwrap();
    let doc = w.save_as(&p, "Teil", "").unwrap();
    w.close_tab(w.tab_for_path(&doc).unwrap());
    let dir = w.library.as_ref().unwrap().document_dir(&doc).unwrap();

    // Version 2 mit einem Abschnitt, dessen Datei danach verdorben wird.
    let name = file_name(&PluginSection::hash_of(b"Daten"));
    {
        let (mut store, _) = DocStore::open(&dir, LockMode::Acquire).unwrap();
        let mut snap = store.load_version(1).unwrap();
        snap.plugin_sections.insert(
            "de.test".into(),
            Arc::new(PluginSection::new(1, b"Daten".to_vec())),
        );
        store.save(None, &snap, "", None).unwrap();
    }
    std::fs::write(dir.join(BLOB_DIR).join(&name), b"kaputt").unwrap();

    open_node(&mut w, &doc);
    match &w.prompt {
        Some(Prompt::Notice(m)) => assert!(m.contains("de.test"), "Hinweis beim Öffnen: {m}"),
        other => panic!("Hinweis erwartet, war {other:?}"),
    }
    w.prompt = None;
    assert!(matches!(
        w.active_tab().state.snapshot().plugin_sections["de.test"].data,
        SectionData::Damaged { .. }
    ));

    let copy = w.save_as(&p, "Kopie", "").unwrap();
    let copy_dir = w.library.as_ref().unwrap().document_dir(&copy).unwrap();
    assert_eq!(
        std::fs::read(copy_dir.join(BLOB_DIR).join(&name)).unwrap(),
        b"kaputt"
    );
    let _ = std::fs::remove_dir_all(&root);
}
