//! Plug-ins Etappe 2, Task 4: Plug-in-Abschnitte im laufenden Programm. Ein `commit` ist genau
//! ein Rückgängig-Schritt mit dem Text des Plug-ins, Rückgängig meldet `changed-by-undo`, die
//! Dienste lesen das aktive Tab, ein Tab-Wechsel lässt `commit` scheitern, fehlende Plug-ins
//! bekommen Hinweis und grauen Knoten, ältere Daten werden vor dem Verlauf umgestellt.
//!
//! Das Test-Plug-in `test-faelle` wird in Temp-Fundorte installiert; Konfiguration und
//! Projektverzeichnis liegen in Temp (nie in AppData).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document::{self, PluginTreeNode};
use planora_app::plugins::{self, Plugins};
use planora_app::project_actions::{ProjectsUi, create_project, open_node};
use planora_app::workspace::{Prompt, Workspace};
use planora_app::{browser, fonts, theme};
use planora_feature::{PluginSection, SectionData};
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::Section;
use planora_plugin_host::{DocState, EntryState, HostServices};
use planora_project::config::Config;
use planora_project::docstore::{DocStore, LockMode};
use planora_project::library::{Library, NodePath};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

/// Fundorte in Temp mit `test-faelle`; `schema` schreibt `document-schema` in sein Manifest.
fn orte(root: &Path, schema: Option<u32>) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    if let Some(n) = schema {
        let manifest = std::fs::read_dir(&p.user)
            .unwrap()
            .map(|e| e.unwrap().path().join("plugin.toml"))
            .find(|m| m.is_file())
            .unwrap();
        let mut text = std::fs::read_to_string(&manifest).unwrap();
        text.push_str(&format!("document-schema = {n}\n"));
        std::fs::write(&manifest, text).unwrap();
    }
    p
}

/// Arbeitsbereich mit Projektverzeichnis und Konfiguration in Temp und laufendem `test-faelle`.
fn arbeitsbereich(name: &str, schema: Option<u32>) -> (Workspace, egui::Context, PathBuf) {
    arbeitsbereich_mit(name, schema, |_| ())
}

/// Wie [`arbeitsbereich`]; `vorher` ergänzt die Fundorte, bevor die Plug-ins gescannt werden.
fn arbeitsbereich_mit(
    name: &str,
    schema: Option<u32>,
    vorher: impl FnOnce(&Places),
) -> (Workspace, egui::Context, PathBuf) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugdoc-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    let places = orte(&root.join("plugins"), schema);
    vorher(&places);
    ws.plugins = Plugins::new(places, &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    (ws, ctx, root)
}

fn state(ws: &Workspace) -> EntryState {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state
        .clone()
}

/// Ein Bild der Plug-ins ([`plugins::show`]).
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Bilder, bis kein Plug-in mehr lädt (höchstens 60 s).
fn warten(ws: &mut Workspace, ctx: &egui::Context) {
    let start = Instant::now();
    loop {
        bild(ws, ctx);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Einige Bilder; die Meldungen der Plug-ins landen in der Statuszeile des aktiven Tabs.
fn meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..4 {
        ws.active_tab_mut().state.message = None;
        bild(ws, ctx);
        seen.extend(ws.active_tab().state.message.clone());
    }
    seen
}

/// Der Abschnitt von `id` im aktiven Tab (Schema, Bytes).
fn abschnitt(ws: &Workspace, id: &str) -> Option<(u32, Vec<u8>)> {
    let s = ws.active_tab().state.document.plugin_section(id)?.clone();
    match &s.data {
        SectionData::Loaded { bytes, .. } => Some((s.schema, bytes.to_vec())),
        SectionData::Damaged { .. } => panic!("beschädigt"),
    }
}

/// Ein gespeichertes Dokument „Teil“, dessen neueste Version den Abschnitt `id` hat; der Tab
/// ist wieder zu.
fn dokument_mit(ws: &mut Workspace, id: &str, schema: u32, bytes: &[u8]) -> NodePath {
    let mut st = ProjectsUi::default();
    let p = create_project(ws, &mut st, "P").unwrap();
    let doc = ws.save_as(&p, "Teil", "").unwrap();
    ws.close_tab(ws.tab_for_path(&doc).unwrap());
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let (mut store, _) = DocStore::open(&dir, LockMode::Acquire).unwrap();
    let mut snap = store.load_version(1).unwrap();
    snap.plugin_sections.insert(
        id.into(),
        Arc::new(PluginSection::new(schema, bytes.to_vec())),
    );
    store.save(None, &snap, "", None).unwrap();
    doc
}

fn hinweis(ws: &mut Workspace) -> String {
    match ws.prompt.take() {
        Some(Prompt::Notice(m)) => m,
        other => panic!("Hinweis erwartet, war {other:?}"),
    }
}

#[test]
fn commit_is_one_undo_step_with_label() {
    let (mut ws, _ctx, _root) = arbeitsbereich("commit", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    // Zwei `set` in einer Transaktion: ein Schritt mit dem letzten Stand.
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    let tab = ws.active_tab();
    assert_eq!(tab.history().undo_len(), 1);
    assert_eq!(tab.undo_label().as_deref(), Some("Schritt"));
    assert!(tab.is_dirty());
    // `commit` ohne Änderung: kein Schritt.
    plugin_document::run_command(&mut ws, FAELLE, "leer-commit");
    assert_eq!(ws.active_tab().history().undo_len(), 1);
    // Offen gelassene Transaktion: zurückgerollt, nichts geändert.
    plugin_document::run_command(&mut ws, FAELLE, "offen");
    assert_eq!(ws.active_tab().history().undo_len(), 1);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
}

#[test]
fn undo_memory_counts_sections_once() {
    let (mut ws, _ctx, _root) = arbeitsbereich("speicher", None);
    let empty = ws.active_tab().history().bytes();
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    let with = ws.active_tab().history().bytes();
    assert!(with > empty, "der Abschnitt zählt ({empty} → {with})");
    // Ein weiterer Schritt, der den Abschnitt behält, zählt ihn nicht noch einmal.
    let big = PluginSection::new(1, vec![7; 1 << 20]);
    let tab = ws.active_tab_mut();
    tab.state
        .document
        .set_plugin_section("de.gross", big)
        .unwrap();
    tab.observe_history(false);
    let one = tab.history().bytes();
    tab.state
        .document
        .set_plugin_section(FAELLE, PluginSection::new(1, b"c".to_vec()))
        .unwrap();
    tab.observe_history(false);
    let two = tab.history().bytes();
    assert!(
        one - with >= 1 << 20,
        "neuer Abschnitt zählt mit seinen Bytes"
    );
    assert!(
        two - one < 1 << 16,
        "geteilter Abschnitt zählt nur einmal ({one} → {two})"
    );
}

#[test]
fn undo_restores_section_and_notifies() {
    let (mut ws, ctx, _root) = arbeitsbereich("rueck", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    meldungen(&mut ws, &ctx);
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), None);
    let seen = meldungen(&mut ws, &ctx);
    let undo = seen
        .iter()
        .find(|m| m.contains("changed-by-undo"))
        .unwrap_or_else(|| panic!("changed-by-undo gemeldet: {seen:?}"));
    // `on-document` darf nur lesen.
    assert!(undo.contains("nur lesen"), "{undo}");
    ws.active_tab_mut().redo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    let seen = meldungen(&mut ws, &ctx);
    assert!(
        seen.iter().any(|m| m.contains("changed-by-undo")),
        "{seen:?}"
    );
}

#[test]
fn undo_with_stopped_plugin() {
    let (mut ws, ctx, _root) = arbeitsbereich("gestoppt", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    ws.plugins.host.set_enabled(FAELLE, false);
    assert_ne!(state(&ws), EntryState::Running);
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), None);
    let seen = meldungen(&mut ws, &ctx);
    assert!(
        !seen.iter().any(|m| m.contains("dokument")),
        "kein Aufruf des gestoppten Plug-ins: {seen:?}"
    );
    ws.active_tab_mut().redo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    meldungen(&mut ws, &ctx);
}

/// Zwei Tabs mit verschiedenen Abschnitten desselben Plug-ins.
fn zwei_tabs(ws: &mut Workspace) {
    let set = |ws: &mut Workspace, text: &[u8]| {
        ws.active_tab_mut()
            .state
            .document
            .set_plugin_section(FAELLE, PluginSection::new(1, text.to_vec()))
            .unwrap();
        ws.active_tab_mut().observe_history(false);
    };
    set(ws, b"eins");
    ws.new_tab();
    set(ws, b"zwei");
}

#[test]
fn two_tabs_get_active() {
    let (mut ws, _ctx, _root) = arbeitsbereich("zwei", None);
    zwei_tabs(&mut ws);
    let mut services = ws.plugins.document.services();
    ws.activate(0);
    assert_eq!(services.document_get(FAELLE).unwrap().bytes, b"eins");
    ws.activate(1);
    assert_eq!(services.document_get(FAELLE).unwrap().bytes, b"zwei");
    assert_eq!(services.document_get("de.anderes"), None);
}

#[test]
fn commit_after_tab_switch_fails() {
    let (mut ws, _ctx, _root) = arbeitsbereich("wechsel", None);
    zwei_tabs(&mut ws);
    let steps =
        |ws: &Workspace| -> Vec<usize> { ws.tabs.iter().map(|t| t.history().undo_len()).collect() };
    let before = steps(&ws);
    let mut services = ws.plugins.document.services();
    ws.activate(0);
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    // Eine zweite Transaktion desselben Plug-ins: Fehler statt Überschreiben.
    assert!(
        services
            .document_begin(FAELLE, "schritt", "Schritt", false)
            .is_err()
    );
    let neu = Section {
        schema: 1,
        bytes: b"neu".to_vec(),
    };
    services.document_set(FAELLE, neu.clone()).unwrap();
    // In der Transaktion sieht das Plug-in seine Änderung.
    assert_eq!(services.document_get(FAELLE).unwrap().bytes, b"neu");
    ws.activate(1);
    assert!(services.document_commit(FAELLE).is_err());
    plugin_document::apply_commits(&mut ws);
    assert_eq!(steps(&ws), before);
    ws.activate(0);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"eins".to_vec())));
    // Ein geschlossener Tab: ebenso.
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    services.document_set(FAELLE, neu).unwrap();
    ws.close_tab(0);
    assert!(services.document_commit(FAELLE).is_err());
    plugin_document::apply_commits(&mut ws);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"zwei".to_vec())));
}

/// Zeichnet den Baum des aktiven Tabs und liefert die Texte.
fn baum(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let state = &mut ws.active_tab_mut().state;
    let out = ctx.run_ui(raw, |ui| browser::show(ui, state));
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen.into_iter().map(|s| s.text).collect()
}

/// Die grauen Knoten fehlender Plug-ins (das laufende `test-faelle` hat daneben seine eigene
/// Wurzel, siehe tests/plugin_tree.rs).
fn missing_nodes(ws: &Workspace) -> Vec<PluginTreeNode> {
    ws.active_tab()
        .state
        .plugin_nodes
        .iter()
        .filter(|n| n.missing)
        .cloned()
        .collect()
}

#[test]
fn missing_plugin_hint_and_node() {
    let (mut ws, ctx, _root) = arbeitsbereich("fehlt", None);
    let doc = dokument_mit(&mut ws, "de.fremd", 1, &[1; 300]);
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("„de.fremd“ (nicht installiert)"), "{m}");
    bild(&mut ws, &ctx);
    assert_eq!(
        missing_nodes(&ws),
        vec![PluginTreeNode {
            plugin: "de.fremd".into(),
            label: "de.fremd (nicht installiert)".into(),
            missing: true,
            size: 300,
            ..Default::default()
        }]
    );
    let texte = baum(&mut ws, &ctx);
    assert!(
        texte.iter().any(|t| t == "de.fremd (nicht installiert)"),
        "{texte:?}"
    );
    // Die Daten bleiben unverändert erhalten.
    assert_eq!(abschnitt(&ws, "de.fremd"), Some((1, vec![1; 300])));
    assert!(!ws.active_tab().is_dirty());
}

#[test]
fn remove_foreign_data_asks_and_undoes() {
    let (mut ws, ctx, _root) = arbeitsbereich("entfernen", None);
    let doc = dokument_mit(&mut ws, "de.fremd", 1, &[1; 300]);
    open_node(&mut ws, &doc);
    hinweis(&mut ws);
    // Rechtsklick „Daten entfernen …“ am grauen Knoten.
    ws.active_tab_mut().state.plugin_data_request = Some("de.fremd".into());
    bild(&mut ws, &ctx);
    let tab = ws.active_tab().id;
    match &ws.prompt {
        Some(Prompt::RemovePluginData { tab: t, id, size }) => {
            assert_eq!((*t, id.as_str(), *size), (tab, "de.fremd", 300));
            let text = plugin_document::remove_data_text(id, *size);
            assert!(
                text.contains("de.fremd") && text.contains("0,1 MB"),
                "{text}"
            );
        }
        other => panic!("Rückfrage erwartet, war {other:?}"),
    }
    // „Entfernen“
    ws.prompt = None;
    plugin_document::remove_data(&mut ws, tab, "de.fremd");
    assert_eq!(abschnitt(&ws, "de.fremd"), None);
    assert_eq!(ws.active_tab().history().undo_len(), 1);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Daten von „de.fremd“ entfernen")
    );
    bild(&mut ws, &ctx);
    assert!(missing_nodes(&ws).is_empty());
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, "de.fremd"), Some((1, vec![1; 300])));
    bild(&mut ws, &ctx);
    assert_eq!(missing_nodes(&ws).len(), 1);
}

#[test]
fn upgrade_before_history() {
    let (mut ws, _ctx, _root) = arbeitsbereich("umstellen", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    open_node(&mut ws, &doc);
    assert!(ws.prompt.is_none(), "kein Hinweis: {:?}", ws.prompt);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    let tab = ws.active_tab();
    // Der Verlauf beginnt beim umgestellten Stand; das Dokument gilt als geändert.
    assert_eq!(tab.history().undo_len(), 0);
    assert_eq!(
        tab.history().current().plugin_sections[FAELLE].schema,
        3,
        "Anfangsbild ist umgestellt"
    );
    assert!(tab.is_dirty());
    assert!(!tab.state.document.plugin_section(FAELLE).unwrap().read_only);
}

#[test]
fn newer_schema_read_only() {
    let (mut ws, ctx, _root) = arbeitsbereich("neuer", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 4, b"neu");
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("neueren Version von Test-Fälle"), "{m}");
    assert_eq!(abschnitt(&ws, FAELLE), Some((4, b"neu".to_vec())));
    assert!(
        ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .unwrap()
            .read_only
    );
    assert!(!ws.active_tab().is_dirty());
    // `set` gibt einen Fehler, nichts ändert sich.
    bild(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert_eq!(abschnitt(&ws, FAELLE), Some((4, b"neu".to_vec())));
    assert_eq!(ws.active_tab().history().undo_len(), 0);
    let mut services = ws.plugins.document.services();
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    let e = services
        .document_set(
            FAELLE,
            Section {
                schema: 4,
                bytes: b"x".to_vec(),
            },
        )
        .unwrap_err();
    assert!(e.contains("nur lesen"), "{e}");
    services.document_rollback(FAELLE);

    // Umstellen scheitert (Schema 0 kennt das Plug-in nicht): ebenso nur lesbar.
    let (mut ws, _ctx, _root) = arbeitsbereich("kaputt-umgestellt", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 0, b"uralt");
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("konnten nicht umgestellt werden"), "{m}");
    assert_eq!(abschnitt(&ws, FAELLE), Some((0, b"uralt".to_vec())));
    assert!(
        ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .unwrap()
            .read_only
    );
}

#[test]
fn save_load_roundtrip_in_app() {
    let (mut ws, _ctx, _root) = arbeitsbereich("rundweg", None);
    let mut st = ProjectsUi::default();
    let p = create_project(&mut ws, &mut st, "P").unwrap();
    let doc = ws.save_as(&p, "Teil", "").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert!(ws.active_tab().is_dirty());
    ws.save_active("mit Abschnitt", None).unwrap();
    assert!(!ws.active_tab().is_dirty());
    ws.close_tab(ws.tab_for_path(&doc).unwrap());
    open_node(&mut ws, &doc);
    assert!(ws.prompt.is_none(), "{:?}", ws.prompt);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(ws.active_tab().history().undo_len(), 0);
    assert!(!ws.active_tab().is_dirty());
}

/// Öffnet `doc`, während `test-faelle` aus ist: die Umstellung steht aus.
fn oeffnen_ohne_plugin(ws: &mut Workspace, doc: &NodePath) {
    ws.plugins.host.set_enabled(FAELLE, false);
    assert_ne!(state(ws), EntryState::Running);
    open_node(ws, doc);
    let m = hinweis(ws);
    assert!(
        m.contains("werden umgestellt, sobald Test-Fälle läuft"),
        "{m}"
    );
    assert_eq!(abschnitt(ws, FAELLE), Some((2, b"alt".to_vec())));
    assert!(
        ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .unwrap()
            .read_only
    );
    // Gesperrt, `get()` liefert nichts.
    let mut services = ws.plugins.document.services();
    plugin_document::publish(ws);
    assert_eq!(services.document_get(FAELLE), None);
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    let e = services
        .document_set(
            FAELLE,
            Section {
                schema: 3,
                bytes: b"x".to_vec(),
            },
        )
        .unwrap_err();
    assert!(e.contains("umgestellt"), "{e}");
    services.document_rollback(FAELLE);
}

/// Schaltet `test-faelle` ein und wartet, bis es läuft (die Bilder holen die Umstellung nach).
fn einschalten(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    ws.plugins.host.set_enabled(FAELLE, true);
    warten(ws, ctx);
    assert_eq!(state(ws), EntryState::Running);
    meldungen(ws, ctx)
}

#[test]
fn pending_upgrade_replaces_base_after_start() {
    let (mut ws, ctx, _root) = arbeitsbereich("ausstehend", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    assert!(!ws.active_tab().is_dirty());
    let seen = einschalten(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    let tab = ws.active_tab();
    assert!(!tab.state.document.plugin_section(FAELLE).unwrap().read_only);
    assert_eq!(
        tab.history().undo_len(),
        0,
        "der Öffnungsstand wurde ersetzt"
    );
    assert_eq!(tab.history().current().plugin_sections[FAELLE].schema, 3);
    assert!(tab.is_dirty());
    assert!(
        seen.iter().any(|m| m.contains("changed-by-undo")),
        "{seen:?}"
    );
}

#[test]
fn pending_upgrade_after_a_step_is_its_own_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("ausstehend-schritt", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    let tab = ws.active_tab_mut();
    tab.state
        .document
        .set_plugin_section("de.anderes", PluginSection::new(1, b"z".to_vec()))
        .unwrap();
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), 1);
    einschalten(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    assert_eq!(ws.active_tab().history().undo_len(), 2);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Daten von Test-Fälle umgestellt")
    );
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    assert_eq!(abschnitt(&ws, "de.anderes"), Some((1, b"z".to_vec())));
}

#[test]
fn upgrade_over_the_total_stays_read_only() {
    let (mut ws, _ctx, _root) = arbeitsbereich("umstellen-zu-gross", Some(3));
    let mut snap = ws.active_tab().state.snapshot();
    // Acht fremde, geladene Abschnitte mit je 64 MiB füllen die Summe von 512 MiB (dieselben
    // Bytes, damit der Test nur 64 MiB braucht).
    let bytes: Arc<[u8]> = Arc::from(vec![0u8; 64 << 20]);
    let hash = PluginSection::hash_of(&bytes);
    for i in 0..8 {
        snap.plugin_sections.insert(
            format!("de.fremd{i}"),
            Arc::new(PluginSection {
                schema: 1,
                data: SectionData::Loaded {
                    bytes: Arc::clone(&bytes),
                    hash,
                },
                read_only: false,
            }),
        );
    }
    snap.plugin_sections.insert(
        FAELLE.into(),
        Arc::new(PluginSection::new(2, b"alt".to_vec())),
    );
    let mut notes = Vec::new();
    let prepared = plugin_document::prepare_sections(&mut ws.plugins.host, &mut snap, &mut notes);
    assert!(!prepared.upgraded);
    let s = &snap.plugin_sections[FAELLE];
    assert_eq!((s.schema, s.read_only), (2, true));
    assert!(
        notes
            .iter()
            .any(|n| n.contains("konnten nicht umgestellt werden")),
        "{notes:?}"
    );
}

/// Beschädigte Abschnitte zählen nicht zur Summe (wie beim Laden): Acht mit je 64 MiB
/// gemerkter Größe verhindern das Umstellen nicht.
#[test]
fn damaged_sections_do_not_block_an_upgrade() {
    let (mut ws, _ctx, _root) = arbeitsbereich("umstellen-beschaedigt", Some(3));
    let mut snap = ws.active_tab().state.snapshot();
    for i in 0..8 {
        let data = SectionData::Damaged {
            file: format!("{:064x}.bin", i),
            size: 64 << 20,
            hash_hex: format!("{:064x}", i),
        };
        snap.plugin_sections.insert(
            format!("de.fremd{i}"),
            Arc::new(PluginSection {
                schema: 1,
                data,
                read_only: false,
            }),
        );
    }
    snap.plugin_sections.insert(
        FAELLE.into(),
        Arc::new(PluginSection::new(2, b"alt".to_vec())),
    );
    let mut notes = Vec::new();
    let prepared = plugin_document::prepare_sections(&mut ws.plugins.host, &mut snap, &mut notes);
    assert!(prepared.upgraded, "{notes:?}");
    let s = &snap.plugin_sections[FAELLE];
    assert_eq!((s.schema, s.read_only), (3, false));
}

#[test]
fn remove_data_needs_a_missing_plugin() {
    let (mut ws, _ctx, _root) = arbeitsbereich("entfernen-installiert", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    let tab = ws.active_tab().id;
    plugin_document::remove_data(&mut ws, tab, FAELLE);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(ws.active_tab().history().undo_len(), 1);
}

/// Ein beschädigter Abschnitt eines installierten Plug-ins ist keine Sackgasse: grauer Knoten
/// mit „Daten entfernen …“, gleiche Rückfrage, ein Rückgängig-Schritt.
#[test]
fn damaged_data_of_an_installed_plugin_can_be_removed() {
    let (mut ws, ctx, _root) = arbeitsbereich("entfernen-beschaedigt", None);
    let doc = dokument_mit(&mut ws, FAELLE, 1, b"Daten");
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let name = planora_project::plugin_blobs::file_name(&PluginSection::hash_of(b"Daten"));
    std::fs::write(
        dir.join(planora_project::plugin_blobs::BLOB_DIR)
            .join(&name),
        b"kaputt",
    )
    .unwrap();
    open_node(&mut ws, &doc);
    hinweis(&mut ws);
    let damaged = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .map(|s| matches!(s.data, SectionData::Damaged { .. }))
    };
    assert_eq!(damaged(&ws), Some(true));
    bild(&mut ws, &ctx);
    let nodes = missing_nodes(&ws);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0].plugin, FAELLE);
    assert_eq!(nodes[0].label, "Test-Fälle (Daten beschädigt)");
    // Rechtsklick „Daten entfernen …“: Rückfrage wie bei einem fehlenden Plug-in.
    ws.active_tab_mut().state.plugin_data_request = Some(FAELLE.into());
    bild(&mut ws, &ctx);
    let tab = ws.active_tab().id;
    assert!(
        matches!(&ws.prompt, Some(Prompt::RemovePluginData { tab: t, id, .. }) if *t == tab && id == FAELLE),
        "{:?}",
        ws.prompt
    );
    ws.prompt = None;
    plugin_document::remove_data(&mut ws, tab, FAELLE);
    assert_eq!(damaged(&ws), None);
    assert_eq!(ws.active_tab().history().undo_len(), 1);
    bild(&mut ws, &ctx);
    assert!(missing_nodes(&ws).is_empty());
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(damaged(&ws), Some(true));
}

/// Der graue Knoten eines nicht laufenden Plug-ins wird neu gebaut, wenn es installiert oder
/// entfernt wird: „(Daten beschädigt)“ wird zu „(nicht installiert)“, ohne dass sich sonst etwas
/// am Baum ändert.
#[test]
fn grey_node_follows_install_state_of_a_stopped_plugin() {
    let (mut ws, ctx, _root) = arbeitsbereich("grau-installiert", None);
    let doc = dokument_mit(&mut ws, FAELLE, 1, b"Daten");
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let name = planora_project::plugin_blobs::file_name(&PluginSection::hash_of(b"Daten"));
    std::fs::write(
        dir.join(planora_project::plugin_blobs::BLOB_DIR)
            .join(&name),
        b"kaputt",
    )
    .unwrap();
    open_node(&mut ws, &doc);
    hinweis(&mut ws);
    bild(&mut ws, &ctx);
    assert_eq!(missing_nodes(&ws)[0].label, "Test-Fälle (Daten beschädigt)");
    // Das Plug-in fällt aus: es läuft nicht mehr, ist aber noch installiert.
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    for _ in 0..3 {
        bild(&mut ws, &ctx);
    }
    assert!(
        matches!(state(&ws), EntryState::Failed(_)),
        "{:?}",
        state(&ws)
    );
    assert_eq!(missing_nodes(&ws)[0].label, "Test-Fälle (Daten beschädigt)");
    // Deinstallieren: nichts am Baum außer dem Installationsstand ändert sich.
    assert!(ws.plugins.remove(FAELLE, &mut ws.config));
    for _ in 0..3 {
        bild(&mut ws, &ctx);
    }
    let nodes = missing_nodes(&ws);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0].label, format!("{FAELLE} (nicht installiert)"));
}

const HALLO: &str = "planora.beispiel-hallo";

/// Die Texte der Baumknoten von `plugin` im aktiven Tab (ohne Wurzel).
fn hallo_knoten(ws: &Workspace, plugin: &str) -> Vec<String> {
    ws.active_tab()
        .state
        .plugin_nodes
        .iter()
        .filter(|n| n.plugin == plugin && !n.root && !n.missing)
        .map(|n| n.label.clone())
        .collect()
}

/// Beispiel-Plug-in 0.2 von Anfang bis Ende: „Hallo zählen“ ist ein Rückgängig-Schritt mit Text,
/// der Baumknoten „Hallo ({n})“ folgt Rückgängig, Speichern und Laden erhalten den Zähler.
#[test]
fn hallo_02_end_to_end() {
    let (mut ws, ctx, _root) = arbeitsbereich_hallo("hallo");
    let mut st = ProjectsUi::default();
    let p = create_project(&mut ws, &mut st, "P").unwrap();
    let doc = ws.save_as(&p, "Teil", "").unwrap();

    plugin_document::run_command(&mut ws, HALLO, "zaehlen");
    plugin_document::run_command(&mut ws, HALLO, "zaehlen");
    assert_eq!(
        abschnitt(&ws, HALLO),
        Some((1, 2u32.to_le_bytes().to_vec()))
    );
    assert_eq!(ws.active_tab().history().undo_len(), 2);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Hallo zählen")
    );
    meldungen(&mut ws, &ctx);
    assert_eq!(hallo_knoten(&ws, HALLO), ["Hallo (2)"]);

    ws.active_tab_mut().undo().unwrap();
    assert_eq!(
        abschnitt(&ws, HALLO),
        Some((1, 1u32.to_le_bytes().to_vec()))
    );
    meldungen(&mut ws, &ctx);
    assert_eq!(hallo_knoten(&ws, HALLO), ["Hallo (1)"]);

    ws.save_active("gezählt", None).unwrap();
    ws.close_tab(ws.tab_for_path(&doc).unwrap());
    open_node(&mut ws, &doc);
    assert!(ws.prompt.is_none(), "{:?}", ws.prompt);
    assert_eq!(
        abschnitt(&ws, HALLO),
        Some((1, 1u32.to_le_bytes().to_vec()))
    );
    meldungen(&mut ws, &ctx);
    assert_eq!(hallo_knoten(&ws, HALLO), ["Hallo (1)"]);
}

/// Arbeitsbereich wie [`arbeitsbereich`], dazu das Beispiel-Plug-in 0.2 (läuft).
fn arbeitsbereich_hallo(name: &str) -> (Workspace, egui::Context, PathBuf) {
    let (mut ws, ctx, root) = arbeitsbereich(name, None);
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(pkg.manifest.version.to_string(), "0.2.0");
    assert_eq!(pkg.manifest.document_schema, Some(1));
    plugin_places::install(&orte_von(&root.join("plugins")), &pkg, None).unwrap();
    ws.plugins = Plugins::new(orte_von(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    warten(&mut ws, &ctx);
    (ws, ctx, root)
}

/// „Text importieren“: Datei-Dialog des Programms, die Meldung nennt die Zeilen; Abbruch meldet
/// nichts.
#[test]
fn hallo_text_import_counts_lines() {
    let (mut ws, ctx, root) = arbeitsbereich_hallo("hallo-text");
    let datei = root.join("drei.txt");
    std::fs::write(&datei, "eins\nzwei\ndrei\n").unwrap();
    plugin_document::run_command(&mut ws, HALLO, "text-importieren");
    bild(&mut ws, &ctx);
    assert!(ws.plugins.file_request().is_some(), "kein Datei-Dialog");
    ws.plugins.finish_file(Some(datei));
    let seen = meldungen(&mut ws, &ctx);
    assert!(
        seen.iter()
            .any(|m| m.contains("Text mit 3 Zeilen gelesen.")),
        "{seen:?}"
    );
    plugin_document::run_command(&mut ws, HALLO, "text-importieren");
    bild(&mut ws, &ctx);
    ws.plugins.finish_file(None);
    let seen = meldungen(&mut ws, &ctx);
    assert!(!seen.iter().any(|m| m.contains("Zeilen")), "{seen:?}");
}

/// Die Fundorte unter `root` (ohne neu zu installieren).
fn orte_von(root: &Path) -> Places {
    Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    }
}

// ---------------------------------------------------------------------------------------------
// Plug-ins Etappe 5, Task 7: Schritt-Text mit Werten und langer Schritt (Lü40).

/// Die Zahl der Rückgängig-Schritte im aktiven Tab.
fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Der Abschnitt, wie ihn das Plug-in über `document.get` sieht (mit offenen Änderungen).
fn plugin_sicht(ws: &mut Workspace) -> Option<Vec<u8>> {
    plugin_document::publish(ws);
    ws.plugins
        .document
        .services()
        .document_get(FAELLE)
        .map(|s| s.bytes)
}

/// Strg+Z bzw. Strg+Y wie über Taste, Menü oder Verlaufsknopf.
fn verlauf(ws: &mut Workspace, undo: bool) {
    let a = if undo {
        planora_app::keymap::Action::Undo
    } else {
        planora_app::keymap::Action::Redo
    };
    planora_app::commands::run_action(ws, a);
}

fn abbruch_gemeldet(ws: &mut Workspace, ctx: &egui::Context) {
    let seen = meldungen(ws, ctx);
    assert!(
        seen.iter().any(|m| m.contains("dokument abbruch")),
        "{seen:?}"
    );
}

#[test]
fn label_has_arguments() {
    let (mut ws, _ctx, _root) = arbeitsbereich("schritt-text", None);
    plugin_document::run_command(&mut ws, FAELLE, "schritt-wert");
    assert_eq!(schritte(&ws), 1);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Rechteck 3 verschieben")
    );
}

#[test]
fn long_step_spans_calls_and_is_one_undo_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang", None);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    // Zwischen den Aufrufen: das Dokument ist unverändert, das Plug-in sieht seinen Stand.
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_eq!(schritte(&ws), 0);
    assert_eq!(plugin_sicht(&mut ws), Some(b"a".to_vec()));
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-b");
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(schritte(&ws), 1, "genau ein Schritt");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Rechteck 1 verschieben")
    );
    // Danach ist kein Schritt mehr offen: `lang-setzen-a` scheitert, nichts ändert sich.
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(schritte(&ws), 1);
    // `rollback` verwirft einen langen Schritt ohne Spur.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    plugin_document::run_command(&mut ws, FAELLE, "lang-weg");
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(plugin_sicht(&mut ws), Some(b"b".to_vec()));
    assert_eq!(schritte(&ws), 1);
}

#[test]
fn undo_cancels_long_step_without_trace() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-rueck", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert_eq!(schritte(&ws), 1);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert_eq!(plugin_sicht(&mut ws), Some(b"a".to_vec()));
    // Strg+Z bricht den offenen Schritt ab und nimmt zusätzlich nichts zurück (wie Fusion).
    verlauf(&mut ws, true);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    assert_eq!(plugin_sicht(&mut ws), Some(b"b".to_vec()));
    assert_eq!(
        schritte(&ws),
        1,
        "nichts zurückgenommen, kein neuer Schritt"
    );
    assert_eq!(ws.active_tab().history().redo_len(), 0);
    abbruch_gemeldet(&mut ws, &ctx);
    // Das Plug-in hat keinen Schritt mehr offen: `lang-ende` ändert nichts.
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    meldungen(&mut ws, &ctx);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    // Ohne offenen Schritt nimmt Strg+Z wieder zurück.
    verlauf(&mut ws, true);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    meldungen(&mut ws, &ctx);
    // Wiederholen bricht ebenso nur ab.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    verlauf(&mut ws, false);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_eq!(ws.active_tab().history().redo_len(), 1);
    abbruch_gemeldet(&mut ws, &ctx);
}

#[test]
fn tab_switch_and_sketch_cancel_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-tab", None);
    meldungen(&mut ws, &ctx);
    // Tab-Wechsel.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    ws.new_tab();
    ws.activate(1);
    abbruch_gemeldet(&mut ws, &ctx);
    ws.activate(0);
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_eq!(schritte(&ws), 0);
    // Tab schließen.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    ws.close_tab(0);
    abbruch_gemeldet(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_eq!(schritte(&ws), 0);
    // Skizze öffnen.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    let s = &mut ws.active_tab_mut().state;
    let id = s
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    s.open_sketch(id).unwrap();
    abbruch_gemeldet(&mut ws, &ctx);
    ws.active_tab_mut().state.close_sketch();
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_ne!(
        ws.active_tab().undo_label().as_deref(),
        Some("Rechteck 1 verschieben")
    );
}

#[test]
fn begin_while_long_open_fails() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-doppelt", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    let seen = meldungen(&mut ws, &ctx);
    assert!(
        seen.iter().any(|m| m.contains("transaction-open")),
        "{seen:?}"
    );
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    let seen = meldungen(&mut ws, &ctx);
    assert!(
        seen.iter().any(|m| m.contains("transaction-open")),
        "{seen:?}"
    );
    assert_eq!(schritte(&ws), 0);
    // Der lange Schritt ist noch offen und geht zu Ende.
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"a".to_vec())));
    assert_eq!(schritte(&ws), 1);
}

#[test]
fn save_with_open_long_step_saves_committed_state() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-speichern", None);
    let mut st = ProjectsUi::default();
    let p = create_project(&mut ws, &mut st, "P").unwrap();
    let doc = ws.save_as(&p, "Teil", "").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    ws.save_active("mit offenem Schritt", None).unwrap();
    meldungen(&mut ws, &ctx);
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let (info, _) = planora_project::docstore::peek(&dir).unwrap();
    let newest = info.versions.iter().map(|v| v.number).max().unwrap();
    let snap = planora_project::docstore::read_version(&dir, newest).unwrap();
    match &snap.plugin_sections.get(FAELLE).unwrap().data {
        SectionData::Loaded { bytes, .. } => assert_eq!(bytes.to_vec(), b"b".to_vec()),
        SectionData::Damaged { .. } => panic!("beschädigt"),
    }
    // Der Schritt bleibt offen und geht danach zu Ende.
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"a".to_vec())));
}

#[test]
fn plugin_failure_drops_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-ausfall", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert_eq!(plugin_sicht(&mut ws), Some(b"a".to_vec()));
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    assert_ne!(state(&ws), EntryState::Running);
    // Der Schritt ist im Programm verworfen: kein offener Stand, kein Schritt.
    assert_eq!(plugin_sicht(&mut ws), None);
    assert_eq!(abschnitt(&ws, FAELLE), None);
    assert_eq!(schritte(&ws), 0);
    let mut services = ws.plugins.document.services();
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    services.document_rollback(FAELLE);
    // Neu gestartet hat die neue Instanz keinen offenen Schritt.
    ws.plugins.host.restart(FAELLE);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    plugin_document::run_command(&mut ws, FAELLE, "lang-ende");
    meldungen(&mut ws, &ctx);
    assert_eq!(schritte(&ws), 0);
    // Abschalten mit offenem Schritt verwirft ihn ebenso.
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert_eq!(plugin_sicht(&mut ws), Some(b"a".to_vec()));
    ws.plugins.host.set_enabled(FAELLE, false);
    assert_eq!(plugin_sicht(&mut ws), None);
    assert_eq!(schritte(&ws), 0);
}

/// Kennung und Stand des aktiven Tabs für `FAELLE`, wie das Plug-in sie sieht.
fn stand(ws: &mut Workspace) -> Option<DocState> {
    ws.plugins.document.services().document_state(FAELLE)
}

#[test]
fn state_counts_section_and_model() {
    use planora_math::DVec3;
    let (mut ws, ctx, _root) = arbeitsbereich("stand", None);
    let doc = ws.active_tab().id;
    let base = stand(&mut ws).unwrap();
    assert_eq!(base.doc, doc);
    // Commit des Plug-ins: Abschnitt und Dokument +1; im selben Aufruf (vor dem Schritt im
    // Arbeitsbereich) schon sichtbar.
    let mut services = ws.plugins.document.services();
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    services
        .document_set(
            FAELLE,
            Section {
                schema: 1,
                bytes: b"a".to_vec(),
            },
        )
        .unwrap();
    services.document_commit(FAELLE).unwrap();
    let s1 = services.document_state(FAELLE).unwrap();
    assert_eq!((s1.section, s1.model), (base.section + 1, base.model + 1));
    plugin_document::apply_commits(&mut ws);
    assert_eq!(stand(&mut ws), Some(s1), "der Tab zählt gleich");
    // Ein Commit ohne Änderung zählt nicht.
    plugin_document::run_command(&mut ws, FAELLE, "leer-commit");
    assert_eq!(stand(&mut ws), Some(s1));
    // Körper anlegen: nur das Dokument zählt.
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    plugin_document::publish(&mut ws);
    let s2 = stand(&mut ws).unwrap();
    assert_eq!((s2.section, s2.model), (s1.section, s1.model + 1));
    // Rückgängig des Körpers: nur das Dokument; Rückgängig des Commits: auch der Abschnitt.
    ws.active_tab_mut().undo().unwrap();
    plugin_document::publish(&mut ws);
    let s3 = stand(&mut ws).unwrap();
    assert_eq!((s3.section, s3.model), (s2.section, s2.model + 1));
    ws.active_tab_mut().undo().unwrap();
    plugin_document::publish(&mut ws);
    let s4 = stand(&mut ws).unwrap();
    assert_eq!((s4.section, s4.model), (s3.section + 1, s3.model + 1));
    ws.active_tab_mut().redo().unwrap();
    plugin_document::publish(&mut ws);
    let s5 = stand(&mut ws).unwrap();
    assert_eq!((s5.section, s5.model), (s4.section + 1, s4.model + 1));
    // Das Plug-in meldet denselben Stand.
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "stand");
    let seen = meldungen(&mut ws, &ctx);
    let want = format!("stand {} {} {}", s5.doc, s5.section, s5.model);
    assert!(seen.iter().any(|m| m.contains(&want)), "{want}: {seen:?}");
}

#[test]
fn state_differs_per_tab_and_survives_switch() {
    let (mut ws, _ctx, _root) = arbeitsbereich("stand-tabs", None);
    zwei_tabs(&mut ws);
    ws.activate(0);
    let a = stand(&mut ws).unwrap();
    ws.activate(1);
    let b = stand(&mut ws).unwrap();
    assert_ne!(a.doc, b.doc);
    assert_eq!(a.doc, ws.tabs[0].id);
    assert_eq!(b.doc, ws.tabs[1].id);
    // Hin und zurück ändert nichts.
    ws.activate(0);
    assert_eq!(stand(&mut ws), Some(a));
    ws.activate(1);
    assert_eq!(stand(&mut ws), Some(b));
}

#[test]
fn no_document_no_state() {
    let (mut ws, _ctx, _root) = arbeitsbereich("stand-leer", None);
    // Ohne bereitgelegten Tab (noch kein `publish`) gibt es keinen Stand, keinen Abschnitt und
    // keine Transaktion.
    let mut services = planora_app::plugin_document::PluginDocument::default().services();
    assert_eq!(services.document_state(FAELLE), None);
    assert_eq!(services.document_get(FAELLE), None);
    let e = services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap_err();
    assert!(e.contains("Kein Dokument offen"), "{e}");
    // Mit bereitgelegtem Tab gibt es ihn; die Dienste eines anderen Dokumentobjekts teilen ihn nicht.
    plugin_document::publish(&mut ws);
    assert_eq!(stand(&mut ws).map(|s| s.doc), Some(ws.active_tab().id));
    assert_eq!(services.document_state(FAELLE), None);
}

#[test]
fn state_moves_for_changes_that_are_not_yet_a_step() {
    use planora_math::DVec3;
    let (mut ws, _ctx, _root) = arbeitsbereich("stand-geste", None);
    plugin_document::publish(&mut ws);
    let a = stand(&mut ws).unwrap();
    // Eine Änderung ohne Schritt (Geste läuft): Plug-ins sehen sie schon, der Stand muss sich
    // bewegen.
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    plugin_document::publish(&mut ws);
    let b = stand(&mut ws).unwrap();
    assert!(b.model > a.model, "{a:?} -> {b:?}");
    // Entsteht danach der Schritt, läuft der Zähler nie rückwärts.
    ws.active_tab_mut().observe_history(false);
    plugin_document::publish(&mut ws);
    let c = stand(&mut ws).unwrap();
    assert!(c.model >= b.model);
}

/// Wie [`warten`], sammelt aber die Meldungen jedes Bildes (der Statuszeile des aktiven Tabs).
fn warten_mit_meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let start = Instant::now();
    let mut seen = Vec::new();
    loop {
        ws.active_tab_mut().state.message = None;
        bild(ws, ctx);
        seen.extend(ws.active_tab().state.message.clone());
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    seen.extend(meldungen(ws, ctx));
    seen
}

fn recovered_zahl(seen: &[String]) -> usize {
    seen.iter()
        .filter(|m| m.contains("dokument recovered"))
        .count()
}

#[test]
fn restart_after_failure_sends_recovered() {
    let (mut ws, ctx, _root) = arbeitsbereich("recovered", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    assert!(matches!(state(&ws), EntryState::Failed(_)));
    ws.plugins.restart(FAELLE);
    let seen = warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    assert_eq!(recovered_zahl(&seen), 1, "{seen:?}");
    // Genau einmal: weitere Bilder liefern nichts nach.
    assert_eq!(recovered_zahl(&meldungen(&mut ws, &ctx)), 0);
}

#[test]
fn plain_enable_sends_no_recovered() {
    let (mut ws, ctx, _root) = arbeitsbereich("recovered-ein", None);
    meldungen(&mut ws, &ctx);
    // Abschalten und Einschalten.
    ws.plugins.set_enabled(FAELLE, false);
    ws.plugins.set_enabled(FAELLE, true);
    let seen = warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    assert_eq!(recovered_zahl(&seen), 0, "{seen:?}");
    // „Neu starten“ eines laufenden (nicht ausgefallenen) Plug-ins.
    ws.plugins.restart(FAELLE);
    let seen = warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    assert_eq!(recovered_zahl(&seen), 0, "{seen:?}");
}

#[test]
fn no_document_no_recovered() {
    let (mut ws, ctx, _root) = arbeitsbereich("recovered-leer", None);
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    ws.plugins.restart(FAELLE);
    // Die neue Instanz läuft, aber das Programm hat noch kein Bild gezeichnet; ohne Tab
    // verfällt der Merker.
    let start = Instant::now();
    while state(&ws) != EntryState::Running {
        let _ = ws.plugins.host.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    let tabs = std::mem::take(&mut ws.tabs);
    plugin_document::deliver_recovered(&mut ws);
    ws.tabs = tabs;
    let seen = warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(recovered_zahl(&seen), 0, "{seen:?}");
}

// ---------------------------------------------------------------------------------------------
// Plug-ins Restpunkte, Task 6: Plug-in-Dokument (lange Schritte, Abschnitte, Budget).

#[test]
fn commit_without_model_change_keeps_drawing_cache() {
    use planora_math::DVec3;
    let (mut ws, _ctx, _root) = arbeitsbereich("zeichnung-cache", None);
    let doc = &ws.active_tab().state.document;
    let (content, all) = (doc.content_edit_count(), doc.edit_count());
    // Ein Commit, der nur den Abschnitt ändert: der Tab gilt als geändert, die Schlüssel der
    // Zwischenspeicher der Zeichnungen laufen nicht ab.
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert_eq!(schritte(&ws), 1);
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.content_edit_count(), content, "Zeichnungen unberührt");
    assert!(doc.edit_count() > all, "der Tab zählt die Änderung");
    // Ein Körper ändert den Schlüssel.
    ws.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    assert!(ws.active_tab().state.document.content_edit_count() > content);
}

#[test]
fn budget_counts_shared_sections_after_eviction() {
    let (mut ws, _ctx, _root) = arbeitsbereich("speicher-verdraengt", None);
    let tab = ws.active_tab_mut();
    tab.state
        .document
        .set_plugin_section("de.gross", PluginSection::new(1, vec![7; 1 << 20]))
        .unwrap();
    tab.observe_history(false);
    assert!(tab.history().bytes() >= 1 << 20);
    // Viele Schritte, die den großen Abschnitt behalten (nur ein anderer ändert sich): Der erste
    // Schritt, der ihn bezahlt hat, fällt irgendwann aus dem Verlauf.
    for i in 0..(planora_app::history::MAX_STEPS + 5) {
        tab.state
            .document
            .set_plugin_section(FAELLE, PluginSection::new(1, format!("{i}").into_bytes()))
            .unwrap();
        tab.observe_history(false);
    }
    assert_eq!(tab.history().undo_len(), planora_app::history::MAX_STEPS);
    // Die Megabyte zählen weiter, einmal: sie liegen noch im Verlauf, aber nicht mehrfach.
    let bytes = tab.history().bytes();
    assert!(
        bytes >= 1 << 20,
        "geteilter Abschnitt zählt weiter ({bytes})"
    );
    assert!(bytes < 2 << 20, "und nur einmal ({bytes})");
}

/// Das Manifest des einzigen installierten Plug-ins in `user`.
fn manifest(user: &Path) -> PathBuf {
    std::fs::read_dir(user)
        .unwrap()
        .map(|e| e.unwrap().path().join("plugin.toml"))
        .find(|m| m.is_file())
        .unwrap()
}

/// Setzt Version und `document-schema` in einem Manifest.
fn manifest_aendern(file: &Path, version: &str, schema: u32) {
    let text = std::fs::read_to_string(file).unwrap();
    let mut zeilen: Vec<String> = text
        .lines()
        .filter(|l| !l.starts_with("document-schema"))
        .map(|l| {
            if l.starts_with("version = ") {
                format!("version = \"{version}\"")
            } else {
                l.to_string()
            }
        })
        .collect();
    zeilen.push(format!("document-schema = {schema}"));
    std::fs::write(file, zeilen.join("\n") + "\n").unwrap();
}

/// Eine zweite, ältere Fassung von `test-faelle` im mitgelieferten Ordner, mit dem Schema 5.
fn zweite_fassung(p: &Places) {
    fn kopieren(von: &Path, nach: &Path) {
        std::fs::create_dir_all(nach).unwrap();
        for e in std::fs::read_dir(von).unwrap() {
            let e = e.unwrap();
            let ziel = nach.join(e.file_name());
            if e.path().is_dir() {
                kopieren(&e.path(), &ziel);
            } else {
                std::fs::copy(e.path(), ziel).unwrap();
            }
        }
    }
    let quelle = manifest(&p.user).parent().unwrap().to_path_buf();
    let ziel = p.bundled[0].join("test-faelle-alt");
    kopieren(&quelle, &ziel);
    manifest_aendern(&ziel.join("plugin.toml"), "0.0.1", 5);
}

#[test]
fn disabled_plugin_open_uses_active_schema() {
    // Zwei Fassungen: die aktive (neueste, Schema 3) und eine ältere mit Schema 5. Ausgeschaltet
    // gilt trotzdem das Schema der aktiven, nicht das der ersten gefundenen.
    let (mut ws, _ctx, _root) = arbeitsbereich_mit("aus-schema", Some(3), zweite_fassung);
    let doc = dokument_mit(&mut ws, FAELLE, 4, b"neu");
    ws.plugins.host.set_enabled(FAELLE, false);
    assert_ne!(state(&ws), EntryState::Running);
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("neueren Version"), "{m}");
    assert!(
        !m.contains("werden umgestellt"),
        "kein Umstellen nach dem Schema 5: {m}"
    );
    assert_eq!(abschnitt(&ws, FAELLE), Some((4, b"neu".to_vec())));
}

/// Eine neue Sitzung mit den Fundorten unter `root/plugins`: Das Plug-in lief darin noch nie
/// (frisches [`Plugins`]). `aus` schaltet `test-faelle` gleich nach dem Start ab.
fn neue_sitzung(ws: &mut Workspace, ctx: &egui::Context, root: &Path, aus: bool) {
    ws.plugins = Plugins::new(orte_von(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    if aus {
        ws.plugins.set_enabled(FAELLE, false);
    }
    warten(ws, ctx);
}

/// Prüft nach dem ersten Start von `test-faelle` in der Sitzung: Der aktuelle Abschnitt ist
/// umgestellt (ein eigener Schritt nach dem Schritt `de.anderes`), und das Verlaufsbild davor
/// trägt den alten Abschnitt nur gesperrt.
fn erst_gesperrt_dann_umgestellt(ws: &mut Workspace) {
    assert_eq!(abschnitt(ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    let tab = ws.active_tab();
    assert!(!tab.state.document.plugin_section(FAELLE).unwrap().read_only);
    assert_eq!(tab.history().undo_len(), 2);
    assert_eq!(
        tab.undo_label().as_deref(),
        Some("Daten von Test-Fälle umgestellt")
    );
    ws.active_tab_mut().undo().unwrap();
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)
        .unwrap()
        .clone();
    assert_eq!(s.schema, 2);
    assert!(s.read_only, "das alte Bild ist gesperrt");
    // Auch das Bild vor dem Schritt `de.anderes` (der Öffnungsstand).
    ws.active_tab_mut().undo().unwrap();
    assert!(
        ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .unwrap()
            .read_only
    );
}

/// Ein Schritt eines anderen Plug-ins, damit es ein älteres Verlaufsbild gibt.
fn anderer_schritt(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state
        .document
        .set_plugin_section("de.anderes", PluginSection::new(1, b"z".to_vec()))
        .unwrap();
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), 1);
}

/// Fall 1: Das Dokument öffnet ohne installiertes Plug-in; danach wird es installiert. Beim ersten
/// Start werden aktueller Abschnitt und Verlaufsbilder mit altem Schema gesperrt und umgestellt.
#[test]
fn installed_after_open_locks_and_migrates() {
    let (mut ws, ctx, root) = arbeitsbereich("nach-oeffnen-installiert", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    let user = root.join("plugins").join("benutzer");
    let weg = root.join("plugins").join("benutzer-weg");
    std::fs::rename(&user, &weg).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    neue_sitzung(&mut ws, &ctx, &root, false);
    assert!(
        !ws.plugins.host.entries().iter().any(|e| e.id == FAELLE),
        "nicht installiert"
    );
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("nicht installiert"), "{m}");
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    anderer_schritt(&mut ws);
    // Installieren (wie aus dem Hinweis): Das Plug-in startet zum ersten Mal in der Sitzung.
    std::fs::remove_dir_all(&user).unwrap();
    std::fs::rename(&weg, &user).unwrap();
    ws.plugins.host.rescan(&Default::default());
    warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    erst_gesperrt_dann_umgestellt(&mut ws);
}

/// Fall 2: Das Plug-in ist beim Öffnen aus (gleiches Schema, also keine Sperre), wird dann auf ein
/// neues Schema aktualisiert und eingeschaltet: wie das Update eines laufenden Plug-ins.
#[test]
fn disabled_updated_enabled_locks_and_migrates() {
    let (mut ws, ctx, root) = arbeitsbereich("aus-update-ein", Some(2));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    neue_sitzung(&mut ws, &ctx, &root, true);
    assert_ne!(state(&ws), EntryState::Running);
    open_node(&mut ws, &doc);
    assert!(ws.prompt.is_none(), "gleiches Schema, kein Hinweis");
    assert!(
        !ws.active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .unwrap()
            .read_only
    );
    anderer_schritt(&mut ws);
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 3);
    ws.plugins.host.rescan(&Default::default());
    einschalten(&mut ws, &ctx);
    erst_gesperrt_dann_umgestellt(&mut ws);
}

/// Restlücke zu Fall 1: Das Plug-in lief schon mit Schema 3, wird deinstalliert, ein Dokument
/// mit Schema 2 öffnet ohne Plug-in, dann kommt dieselbe Fassung (Schema 3) wieder. Der neue
/// Start zählt als erster Start: Der Abschnitt wird gesperrt und umgestellt.
/// Ein Neustart des Plug-ins nach Rückgängig der Umstellung legt keinen neuen Schritt an: Der
/// gesperrte ältere Abschnitt bleibt gesperrt, der Wiederholen-Stapel bleibt erhalten.
#[test]
fn restart_after_undone_upgrade_keeps_redo() {
    let (mut ws, ctx, _root) = arbeitsbereich("neustart-nach-rueck", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    anderer_schritt(&mut ws);
    einschalten(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    assert_eq!(ws.active_tab().history().undo_len(), 2);
    ws.active_tab_mut().undo().unwrap();
    bild(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    assert_eq!(ws.active_tab().history().redo_len(), 1);
    // Neustart: aus und wieder ein.
    ws.plugins.host.set_enabled(FAELLE, false);
    warten(&mut ws, &ctx);
    assert_ne!(state(&ws), EntryState::Running);
    einschalten(&mut ws, &ctx);
    let tab = ws.active_tab();
    assert_eq!(tab.history().undo_len(), 1, "kein neuer Schritt");
    assert_eq!(tab.history().redo_len(), 1, "Wiederholen bleibt");
    assert!(tab.state.document.plugin_section(FAELLE).unwrap().read_only);
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
}

#[test]
fn reinstalled_same_schema_locks_and_migrates() {
    let (mut ws, ctx, root) = arbeitsbereich("wieder-installiert", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    bild(&mut ws, &ctx);
    ws.plugins.host.uninstall(FAELLE).unwrap();
    ws.plugins.host.rescan(&Default::default());
    warten(&mut ws, &ctx);
    assert!(
        !ws.plugins.host.entries().iter().any(|e| e.id == FAELLE),
        "nicht installiert"
    );
    open_node(&mut ws, &doc);
    let m = hinweis(&mut ws);
    assert!(m.contains("nicht installiert"), "{m}");
    bild(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    anderer_schritt(&mut ws);
    // Dieselbe Fassung mit Schema 3 wieder installieren.
    orte(&root.join("plugins"), Some(3));
    ws.plugins.host.rescan(&Default::default());
    warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    erst_gesperrt_dann_umgestellt(&mut ws);
}

#[test]
fn update_with_open_document_migrates() {
    let (mut ws, ctx, root) = arbeitsbereich("update-offen", Some(2));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    open_node(&mut ws, &doc);
    meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    // Update des Plug-ins auf Schema 3 bei offenem Dokument.
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 3);
    ws.plugins.host.rescan(&Default::default());
    warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)
        .unwrap();
    assert!(!s.read_only);
}

#[test]
fn update_with_pending_section_reports_the_lock() {
    // Ein ausstehender Abschnitt (Plug-in aus), das Plug-in wird auf ein älteres Schema
    // aktualisiert: Die Sperre bleibt, aber nicht still.
    let (mut ws, _ctx, root) = arbeitsbereich("update-ausstehend", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 1);
    ws.plugins.host.rescan(&Default::default());
    ws.plugins.host.set_enabled(FAELLE, true);
    // Ohne Bild bis zum Lauf warten (die Meldungen der Plug-ins überschrieben sonst die der
    // Umstellung); dann ein Durchgang.
    let start = Instant::now();
    while state(&ws) != EntryState::Running {
        let _ = ws.plugins.host.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    plugin_document::sync(&mut ws);
    let m = ws.active_tab().state.message.clone().unwrap_or_default();
    assert!(m.contains("neueren Version"), "{m:?}");
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)
        .unwrap();
    assert!(s.read_only);
}

#[test]
fn save_during_migration() {
    let (mut ws, ctx, _root) = arbeitsbereich("speichern-umstellung", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    // Gespeichert wird der gesperrte Stand unverändert (Schema 2).
    ws.active_tab_mut()
        .state
        .document
        .set_plugin_section("de.anderes", PluginSection::new(1, b"z".to_vec()))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    ws.save_active("während der Umstellung", None).unwrap();
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let gespeichert = |dir: &Path| {
        let (info, _) = planora_project::docstore::peek(dir).unwrap();
        let neueste = info.versions.iter().map(|v| v.number).max().unwrap();
        let snap = planora_project::docstore::read_version(dir, neueste).unwrap();
        match &snap.plugin_sections.get(FAELLE).unwrap().data {
            SectionData::Loaded { bytes, .. } => {
                (snap.plugin_sections[FAELLE].schema, bytes.to_vec())
            }
            SectionData::Damaged { .. } => panic!("beschädigt"),
        }
    };
    assert_eq!(gespeichert(&dir), (2, b"alt".to_vec()));
    // Läuft das Plug-in, wird umgestellt; die gespeicherte Version bleibt, was sie war, und die
    // nächste Speicherung trägt das neue Schema.
    einschalten(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    assert_eq!(gespeichert(&dir), (2, b"alt".to_vec()));
    assert!(ws.active_tab().is_dirty());
    ws.save_active("nach der Umstellung", None).unwrap();
    assert_eq!(gespeichert(&dir), (3, b"v2:alt".to_vec()));
}

#[test]
fn begin_with_empty_key() {
    let (mut ws, _ctx, _root) = arbeitsbereich("leerer-schluessel", None);
    plugin_document::publish(&mut ws);
    let mut services = ws.plugins.document.services();
    // Ohne `label-key` gilt der übersetzte Name aus `begin`.
    services
        .document_begin(FAELLE, "", "Mein Schritt", false)
        .unwrap();
    services
        .document_set(
            FAELLE,
            Section {
                schema: 1,
                bytes: b"x".to_vec(),
            },
        )
        .unwrap();
    services.document_commit(FAELLE).unwrap();
    plugin_document::apply_commits(&mut ws);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Mein Schritt")
    );
}

#[test]
fn growth_over_sum_refused() {
    let (mut ws, _ctx, _root) = arbeitsbereich("summe", None);
    // Sieben fremde Abschnitte mit je 64 MiB (dieselben Bytes) und ein achter mit einem Byte:
    // 448 MiB + 1 Byte belegen die anderen Abschnitte.
    let bytes: Arc<[u8]> = Arc::from(vec![0u8; 64 << 20]);
    let hash = PluginSection::hash_of(&bytes);
    let tab = ws.active_tab_mut();
    for i in 0..7 {
        tab.state
            .document
            .set_plugin_section(
                &format!("de.fremd{i}"),
                PluginSection {
                    schema: 1,
                    data: SectionData::Loaded {
                        bytes: Arc::clone(&bytes),
                        hash,
                    },
                    read_only: false,
                },
            )
            .unwrap();
    }
    tab.state
        .document
        .set_plugin_section("de.fremd7", PluginSection::new(1, vec![1]))
        .unwrap();
    plugin_document::publish(&mut ws);
    let mut services = ws.plugins.document.services();
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    // 64 MiB − 1 Byte passen gerade noch (512 MiB insgesamt), 64 MiB nicht.
    let mut set = |n: usize| {
        services.document_set(
            FAELLE,
            Section {
                schema: 1,
                bytes: vec![2; n],
            },
        )
    };
    set((64 << 20) - 1).unwrap();
    let e = set(64 << 20).unwrap_err();
    assert!(e.contains("zusammen größer als 512 MiB"), "{e}");
    services.document_rollback(FAELLE);
}

#[test]
fn publish_tab_cancels_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-publish-tab", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert!(ws.plugins.host.has_long_step(FAELLE));
    // Ein neuer Tab wird aktiv, ohne dass `publish` lief; das Bereitlegen eines Tabs
    // (Ereignisse der Fläche) verwirft den Schritt des verlassenen.
    ws.new_tab();
    let neu = ws.active_tab().id;
    plugin_document::publish_tab(&mut ws, neu);
    assert!(!ws.plugins.host.has_long_step(FAELLE));
    abbruch_gemeldet(&mut ws, &ctx);
    assert_eq!(schritte(&ws), 0);
}

#[test]
fn locked_tab_cancels_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-gesperrt", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    // Ein Wahlmodus sperrt das Dokument für Plug-ins (wie eine offene Skizze).
    assert_eq!(ws.active_tab_mut().state.start_create_sketch(), Ok(None));
    assert!(ws.plugins.host.has_long_step(FAELLE));
    plugin_document::publish(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FAELLE));
    abbruch_gemeldet(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), None);
}

#[test]
fn open_sketch_cancels_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-skizze", None);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert!(ws.plugins.host.has_long_step(FAELLE));
    // „Skizze erstellen“ mit gewählter Grundebene öffnet die Skizze sofort; der lange Schritt
    // endet damit, nicht erst beim nächsten Bild oder Aufruf.
    ws.active_tab_mut()
        .state
        .select_origin_plane(planora_app::state::StandardPlane::XY);
    planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::CreateSketch);
    assert!(ws.active_tab().state.open_sketch_id().is_some());
    assert!(!ws.plugins.host.has_long_step(FAELLE));
    abbruch_gemeldet(&mut ws, &ctx);
}

#[test]
fn redo_cancels_long_step() {
    let (mut ws, ctx, _root) = arbeitsbereich("lang-wiederholen", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    verlauf(&mut ws, true);
    assert_eq!(ws.active_tab().history().redo_len(), 1);
    meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "lang-beginn");
    plugin_document::run_command(&mut ws, FAELLE, "lang-setzen-a");
    assert!(ws.plugins.host.has_long_step(FAELLE));
    // Strg+Y beendet den Schritt gleich und wiederholt nichts.
    verlauf(&mut ws, false);
    assert!(!ws.plugins.host.has_long_step(FAELLE));
    assert_eq!(ws.active_tab().history().redo_len(), 1);
    assert_eq!(schritte(&ws), 0);
    abbruch_gemeldet(&mut ws, &ctx);
}

#[test]
fn replace_state_texts() {
    use planora_app::state::AppState;
    let (mut ws, _ctx, _root) = arbeitsbereich("ersetzen", None);
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert_eq!(schritte(&ws), 1);
    let vorher = stand(&mut ws).unwrap();
    let mut anderer = AppState::new();
    anderer
        .document
        .set_plugin_section(FAELLE, PluginSection::new(1, b"neu".to_vec()))
        .unwrap();
    let snap = anderer.snapshot();
    ws.active_tab_mut()
        .replace_state(AppState::from_snapshot(snap).unwrap());
    plugin_document::publish(&mut ws);
    // Ein ganz neuer Stand: neuer Verlauf, die Zähler laufen vorwärts, die Plug-ins sehen ihn.
    assert_eq!(schritte(&ws), 0);
    assert_eq!(ws.active_tab().history().redo_len(), 0);
    let nachher = stand(&mut ws).unwrap();
    assert_eq!(nachher.doc, vorher.doc);
    assert_eq!(nachher.section, vorher.section + 1);
    // Ein Zähler mehr als nötig schadet nie (etwa die neu gesetzten Texte), nie weniger.
    assert!(nachher.model > vorher.model, "{vorher:?} -> {nachher:?}");
    assert_eq!(plugin_sicht(&mut ws), Some(b"neu".to_vec()));
}

#[test]
fn lost_commit_uses_section_rev() {
    let (mut ws, _ctx, _root) = arbeitsbereich("verloren", None);
    plugin_document::publish(&mut ws);
    let base = stand(&mut ws).unwrap();
    // Das Plug-in schreibt `x`; der Dienst zählt den Commit.
    let mut services = ws.plugins.document.services();
    services
        .document_begin(FAELLE, "schritt", "Schritt", false)
        .unwrap();
    services
        .document_set(
            FAELLE,
            Section {
                schema: 1,
                bytes: b"x".to_vec(),
            },
        )
        .unwrap();
    services.document_commit(FAELLE).unwrap();
    assert_eq!(
        services.document_state(FAELLE).unwrap().section,
        base.section + 1
    );
    // Im Tab steht `x` aber schon als offene Änderung (ohne Schritt): `apply_commits` macht aus
    // ihr einen eigenen Schritt, der Commit selbst bleibt ohne Änderung und ist verloren.
    ws.active_tab_mut()
        .state
        .document
        .set_plugin_section(FAELLE, PluginSection::new(1, b"x".to_vec()))
        .unwrap();
    plugin_document::apply_commits(&mut ws);
    assert_eq!(
        schritte(&ws),
        1,
        "nur die offene Änderung wurde ein Schritt"
    );
    let jetzt = stand(&mut ws).unwrap();
    // Der verlorene Commit wird nachgezählt, auch wenn die offene Änderung schon zählte.
    assert_eq!(jetzt.section, base.section + 2, "{base:?} -> {jetzt:?}");
    assert_eq!(jetzt.model, base.model + 2);
}

#[test]
fn counted_sections_filled_on_open() {
    let (mut ws, _ctx, _root) = arbeitsbereich("gezaehlt-oeffnen", None);
    let doc = dokument_mit(&mut ws, FAELLE, 1, b"alt");
    open_node(&mut ws, &doc);
    plugin_document::publish(&mut ws);
    // Der Abschnitt gehört zum Ausgangsstand des Tabs: das Öffnen ist keine Änderung an ihm.
    let s = stand(&mut ws).unwrap();
    assert_eq!(s.section, 0, "{s:?}");
    assert_eq!(s.model, 0, "{s:?}");
    // Ändert das Plug-in ihn, zählt er.
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    let t = stand(&mut ws).unwrap();
    assert_eq!((t.section, t.model), (1, 1));
}

#[test]
fn undo_of_update_upgrade_leaves_the_old_section_locked() {
    let (mut ws, ctx, root) = arbeitsbereich("update-rueckgaengig", Some(2));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    open_node(&mut ws, &doc);
    // Ein Schritt davor, damit die Umstellung ein eigener Schritt wird.
    let tab = ws.active_tab_mut();
    tab.state
        .document
        .set_plugin_section("de.anderes", PluginSection::new(1, b"z".to_vec()))
        .unwrap();
    tab.observe_history(false);
    meldungen(&mut ws, &ctx);
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 3);
    ws.plugins.host.rescan(&Default::default());
    warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(abschnitt(&ws, FAELLE), Some((3, b"v2:alt".to_vec())));
    assert_eq!(schritte(&ws), 2);
    // Rückgängig: alte Bytes, aber gesperrt wie nach dem Öffnen.
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)
        .unwrap();
    assert!(s.read_only);
    // Auch zwei Schritte zurück (vor dem Update entstanden) bleibt er gesperrt.
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    assert!(
        ws.active_tab()
            .state
            .document
            .plugin_section("de.anderes")
            .is_none()
    );
    let tab = ws.active_tab();
    assert!(
        tab.state.document.plugin_section(FAELLE).unwrap().read_only,
        "zwei Ebenen zurück noch gesperrt"
    );
    // Und wieder vor: derselbe gesperrte Stand.
    ws.active_tab_mut().redo().unwrap();
    let tab = ws.active_tab();
    assert!(tab.state.document.plugin_section(FAELLE).unwrap().read_only);
}

#[test]
fn update_with_same_schema_unlocks_and_keeps_bytes() {
    let (mut ws, _ctx, root) = arbeitsbereich("update-gleich", Some(3));
    let doc = dokument_mit(&mut ws, FAELLE, 2, b"alt");
    oeffnen_ohne_plugin(&mut ws, &doc);
    // Die neue Fassung verlangt nur noch Schema 2: nichts umzustellen, die Sperre fällt.
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 2);
    ws.plugins.host.rescan(&Default::default());
    ws.plugins.host.set_enabled(FAELLE, true);
    let start = Instant::now();
    while state(&ws) != EntryState::Running {
        let _ = ws.plugins.host.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    plugin_document::sync(&mut ws);
    assert_eq!(abschnitt(&ws, FAELLE), Some((2, b"alt".to_vec())));
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)
        .unwrap();
    assert!(!s.read_only);
    assert!(ws.active_tab().state.message.is_none());
}

#[test]
fn update_locks_history_images_when_current_state_has_no_section() {
    let (mut ws, ctx, root) = arbeitsbereich("update-verlauf", Some(1));
    meldungen(&mut ws, &ctx);
    // Das Plug-in legt seinen Abschnitt an (Schema 1), der Nutzer nimmt das zurück.
    plugin_document::run_command(&mut ws, FAELLE, "transaktion");
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), None);
    meldungen(&mut ws, &ctx);
    // Update auf Schema 2.
    let user = root.join("plugins").join("benutzer");
    manifest_aendern(&manifest(&user), "0.2.0", 2);
    ws.plugins.host.rescan(&Default::default());
    warten_mit_meldungen(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    // Wiederholen bringt den alten Abschnitt zurück, aber gesperrt.
    ws.active_tab_mut().redo().unwrap();
    assert_eq!(abschnitt(&ws, FAELLE), Some((1, b"b".to_vec())));
    let tab = ws.active_tab();
    assert!(tab.state.document.plugin_section(FAELLE).unwrap().read_only);
}
