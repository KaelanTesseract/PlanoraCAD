# Plug-ins Etappe 2 – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Plug-ins speichern Daten im Dokument (Format 24, Dateien nach Prüfsumme, Rückgängig), haben Tasten, Baumknoten, volle Dialogbausteine, Datei-Dialog, Ordner-Recht und „Modell lesen“.

**Architecture:** `planora-feature` hält die Abschnitte im `Snapshot`; `planora-project` schreibt sie als `plugin-daten/<sha256>.bin` und verweist aus der Versionsdatei; `planora-plugin-api` wird WIT 0.2; `planora-plugin-host` setzt die neuen Host-Aufrufe synchron um und reicht Ereignisse an die App; `planora-app` verbindet Tabs, Rückgängig, Keymap, Baum, Dialoge, Datei-Dialog und Modell.

**Tech Stack:** Rust 2024, wasmtime 50 (Component Model), egui 0.36, sha2, serde_json. Keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-11-22-plugins-etappe-2-design.md` (und für Grundlagen `2026-11-19-plugin-schnittstelle-design.md`)

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-2`, Zweig `feature/plugins-etappe-2`; nie in `D:\Testumgebung\PlanoraCAD` arbeiten; kein Push; Merge nur auf „bitte mergen“.
- WIT `planora:plugin@0.2.0`, `API_VERSION = "0.2"`; 0.1-Plug-ins werden nicht geladen (bestehende Meldung).
- Grenzen: Abschnitt ≤ 64 MiB, Summe je Dokument ≤ 512 MiB, `files.read/write` und `folder.read/write` ≤ 64 MiB je Aufruf; Baum ≤ 10 000 Knoten, Tiefe ≤ 32, Texte ≤ 256 B; Tabelle ≤ 10 000 Zeilen, ≤ 32 Spalten; Dialog ≤ 200 Felder, Texte ≤ 1 KiB (Etappe 1); Polylinien-Toleranz 0,01 mm.
- Dateiformat 24 nur, wenn `plugin_abschnitte` nicht leer; sonst Format wie bisher, alte Dateien bytegleich. Schlüssel `plugin_abschnitte: { "<id>": { "schema": n, "datei": "<sha256-hex>.bin", "groesse": n } }`, Daten in `<dokument>.pcad/plugin-daten/`.
- `document.*`, `files.*`, `folder.*`, `model.*` sind synchrone Host-Aufrufe ohne Postfach; Plattenzeit zählt nicht zur Plug-in-Frist.
- Ein `commit` = ein Rückgängig-Schritt im Tab, das bei `begin` aktiv war.
- „Modell ändern“ bleibt gesperrt (ohne Nachfrage abgelehnt).
- Texte nur über `tr!`/`msg!` in de und en; Kommentare deutsch; Verhalten wie Fusion; neue Dialoge mit `.dock_key` aus `detach::DIALOG_KEYS` oder `.fixed()`.
- Tests nie mit echtem Netz/AppData; volle Läufe mit `CARGO_INCREMENTAL=0` und `CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (os error 206); WSL danach aufräumen.
- Handtests nur per Doppelklick-Start und nur nach Dennis' Go.

## Review Focus

1. Ein Dokument mit Plug-in-Daten wird gespeichert, eine ältere Version gelöscht: `plugin-daten/*.bin`, auf die die verbleibenden Versionen oder das Autosave verweisen, bleiben; nur unbenutzte gehen (Test in Task 2).
2. Speichern bricht zwischen `.bin` und Versionsdatei ab (Platte voll simuliert): die alte Version bleibt lesbar, übrig gebliebene `.bin` stören nicht und werden beim nächsten Aufräumen entfernt (Test in Task 2).
3. Rückgängig über einen Plug-in-Schritt bei geschlossenem oder abgestürztem Plug-in: Dokument geht zurück, kein Aufruf ins Plug-in, kein Absturz (Test in Task 4).
4. Zwei Tabs mit Daten desselben Plug-ins: `get()` liefert immer die Daten des aktiven Tabs; ein `commit` nach Tab-Wechsel schlägt fehl (Test in Task 4).
5. Ordner-Recht mit einer Junction/einem Symlink im Ordner, der nach außen zeigt: Lesen über diesen Pfad wird abgelehnt (Test in Task 8).

---

### Task 1: Plug-in-Abschnitte im Snapshot (`planora-feature`)

**Files:** Create `crates/planora-feature/src/plugin_sections.rs`; Modify `crates/planora-feature/src/{lib.rs,snapshot.rs,model.rs}` (Document-API), Tests `crates/planora-feature/tests/plugin_sections.rs`

**Interfaces – Produces:**
- `pub struct PluginSection { pub schema: u32, pub data: SectionData }`, `pub enum SectionData { Loaded { bytes: Arc<[u8]>, hash: [u8; 32] }, Damaged { file: String, size: u64, hash_hex: String } }`; `PluginSection::new(schema: u32, bytes: Vec<u8>) -> PluginSection` (berechnet sha256).
- `Snapshot::plugin_sections: BTreeMap<String, Arc<PluginSection>>`.
- `Document::plugin_section(&self, id: &str) -> Option<&Arc<PluginSection>>`, `Document::set_plugin_section(&mut self, id: &str, s: PluginSection) -> Result<(), FeatureError>`, `Document::remove_plugin_section(&mut self, id: &str) -> Result<(), FeatureError>`, `Document::plugin_sections(&self) -> &BTreeMap<String, Arc<PluginSection>>`. Grenzen: 64 MiB je Abschnitt, 512 MiB Summe ⇒ `FeatureError` mit `tr!`-Text. Abschnitt im Zustand `Damaged` oder mit gesperrtem Schreiben (Feld `read_only: bool` im `PluginSection`, Vorgabe false) ⇒ `set`/`remove` Fehler.
- Änderung erhöht den Änderungszähler (`edit_count`) wie eine Modelländerung, löst aber **keine** Neuberechnung aus.

- [ ] **Step 1: Failing Tests:** `set_get_remove_roundtrip`, `snapshot_restore_contains_sections` (Snapshot → wiederherstellen ⇒ gleiche `Arc`), `same_bytes_shared` (zwei Snapshots, gleiche Bytes ⇒ `Arc::ptr_eq`), `limits` (64 MiB + 1 ⇒ Err; Summe > 512 MiB ⇒ Err), `damaged_and_read_only_refuse_writes`, `no_recompute` (Zähler der Neuberechnung unverändert).
- [ ] **Step 2–4:** FAIL, implementieren, PASS (`cargo test -p planora-feature`).
- [ ] **Step 5: Commit** `Plug-ins Etappe 2 Task 1: Abschnitte im Snapshot`.

### Task 2: Format 24 und Ablage nach Prüfsumme (`planora-project`)

**Files:** Modify `crates/planora-project/src/{format.rs,convert.rs,docstore.rs}`; Create `crates/planora-project/src/plugin_blobs.rs`; Tests `crates/planora-project/tests/plugin_sections.rs`

**Interfaces:**
- Consumes Task 1.
- Produces: `FORMAT_VERSION = 24`; `required_format(s)` ⇒ 24 nur bei nicht leeren `plugin_sections`; DTO `PluginAbschnittDto { schema: u32, datei: String, groesse: u64 }` im Versionsformat (`skip_serializing_if = "BTreeMap::is_empty"`); `decode_version` liefert für jeden Eintrag `SectionData::Damaged { file, size, hash_hex }` als Platzhalter; `plugin_blobs::load_into(dir: &Path, s: &mut Snapshot) -> Vec<String>` (Hinweise) ersetzt Platzhalter durch `Loaded`, wenn Datei da und sha256 stimmt; `plugin_blobs::write_for(dir: &Path, s: &Snapshot) -> io::Result<()>` schreibt fehlende `.bin` atomar; `plugin_blobs::collect_garbage(dir: &Path, keep: &BTreeSet<String>) -> io::Result<usize>`.
- `DocStore::save`, `write_autosave` rufen `write_for` vor der Versionsdatei; `read_version`, `load_version`, `read_autosave` rufen `load_into`; `delete_version`, `delete_branch`, `discard_autosave` rufen `collect_garbage` mit allen Verweisen aus verbleibenden Versionen + Autosave. Ein `Damaged`-Abschnitt wird beim Speichern mit seinem alten Verweis wieder geschrieben.
- Lesegrenze: `.bin` > 64 MiB ⇒ `Damaged`.

- [ ] **Step 1: Failing Tests:** `old_files_byte_identical` (bestehende Fixture-Dateien ohne Abschnitte ⇒ gleiche Bytes, Format unverändert), `format_24_only_with_sections`, `roundtrip_with_blob`, `ten_versions_one_blob` (10 Versionen gleicher Abschnitt ⇒ genau eine `.bin`), `missing_blob_is_damaged_and_kept` (Datei löschen ⇒ öffnen klappt, Hinweis, erneutes Speichern verweist unverändert), `wrong_hash_is_damaged`, `gc_keeps_referenced` (Review Focus 1), `crash_between_blob_and_version` (Review Focus 2: Versionsdatei-Schreiben schlägt fehl ⇒ alte Version lesbar, übrige `.bin` beim nächsten Löschen weg), `autosave_references_kept`, `format_too_new_25_rejected`.
- [ ] **Step 2–4:** FAIL, implementieren, PASS (`cargo test -p planora-project`).
- [ ] **Step 5: Commit** `Plug-ins Etappe 2 Task 2: Format 24 und Plug-in-Daten`.

### Task 3: Vertrag 0.2 und Host

**Files:** Modify `crates/planora-plugin-api/{wit/plugin.wit,src/lib.rs}`, `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,lib.rs}`, `plugins/beispiel-hallo` (nur auf 0.2 bauen, Verhalten wie bisher), `plugins/test-faelle` (neue Fälle), `crates/planora-plugin-host/tests/data/*`; Tests `crates/planora-plugin-host/tests/{runtime.rs,host.rs}`

**Interfaces – Produces (WIT, Namen fest):**

```wit
package planora:plugin@0.2.0;
// types: alles aus 0.1, dazu:
//   record section { schema: u32, bytes: list<u8> }
//   enum document-event { opened, switched, changed-by-undo, closed }
//   enum unit { none, length, angle }
//   record number-field { value: f64, unit: unit, formula: string }
//   record option { id: string, label-key: string }
//   record column { id: string, label-key: string }
//   record row { id: string, cells: list<string> }
//   enum pick-kind { sketch, profile }
//   variant field-kind { label, text(string), number(number-field), toggle(bool),
//     choice(tuple<list<option>, string>), buttons(tuple<list<option>, string>),
//     table(tuple<list<column>, list<row>, option<string>>), group(tuple<string, bool, list<field>>),
//     separator, pick(pick-kind) }
//   variant field-value { text(string), number(tuple<f64, string>), toggle(bool), choice(string),
//     table(option<string>), picked(picked) }
//   variant picked { none, sketch(u64), profile(tuple<u64, u32>) }
//   record tree-node { id: string, label: string, icon: option<string>, visible: option<bool>,
//     children: list<tree-node>, commands: list<string> }  // rekursiv: als flache Liste mit parent-id umsetzen, falls WIT es verlangt
//   variant tree-event { select, set-visible(bool), command(string) }
//   enum file-mode { open, save }
//   record file-filter { label-key: string, extensions: list<string> }
//   variant request-result { … aus 0.1 …, file(u64), cancelled }
//   record placement { origin: tuple<f64,f64,f64>, x-dir: tuple<f64,f64,f64>, normal: tuple<f64,f64,f64> }
//   record sketch-info { id: u64, name: string, plane: placement }
//   variant segment { line(tuple<f64,f64,f64,f64>), arc(tuple<f64,f64,f64,f64,f64,bool>), polyline(list<tuple<f64,f64>>) }
//   record profile { outer: list<segment>, holes: list<list<segment>> }
// interface document { get: func() -> option<section>; begin: func(label-key: string) -> result<_, string>;
//   set: func(s: section) -> result<_, string>; remove: func() -> result<_, string>;
//   commit: func() -> result<_, string>; rollback: func(); }
// interface files { read: func(h: u64) -> result<list<u8>, string>; write: func(h: u64, bytes: list<u8>) -> result<_, string>; }
// interface folder { %list: func(rel: string) -> result<list<string>, string>; read: func(rel: string) -> result<list<u8>, string>;
//   write: func(rel: string, bytes: list<u8>) -> result<_, string>; }
// interface model { sketches: func() -> result<list<sketch-info>, string>; profiles: func(sketch: u64) -> result<list<profile>, string>; }
// interface ui: zusätzlich choose-file: func(mode: file-mode, filters: list<file-filter>, suggested: string) -> request-id;
// world plugin: Importe zusätzlich document, files, folder, model; Exporte zusätzlich
//   on-document: func(e: document-event); section-upgrade: func(old-schema: u32, bytes: list<u8>) -> result<list<u8>, string>;
//   tree: func() -> list<tree-node>; on-tree: func(node: string, e: tree-event); on-model: func(changed: list<u64>);
```

- Host: `HostCalls` bekommt synchrone Methoden `document_get`, `document_begin(label)`, `document_set`, `document_remove`, `document_commit`, `document_rollback`, `files_read/write`, `folder_list/read/write`, `model_sketches/profiles`, `choose_file`; die App liefert die Daten über ein `HostServices`-Objekt (Trait in `planora-plugin-host`, App implementiert es; Tests mit Nachbildung). `PluginHost` bekommt `deliver_document_event(id, DocumentEvent)`, `upgrade_section(id, old_schema, bytes) -> Result<Vec<u8>, String>`, `tree(id) -> Result<Vec<TreeNode>, PluginError>`, `tree_event(id, node, TreeEvent)`, `model_changed(id, Vec<u64>)`.
- Transaktion: offen bei Ende des Aufrufs ⇒ automatisch `rollback`; `commit` ohne `set`/`remove` ⇒ Ok, kein Schritt.
- [ ] **Step 1: Failing Tests** (`tests/host.rs` mit Nachbildung `HostServices`): `transaction_commit_once`, `open_transaction_rolled_back_after_call`, `open_transaction_rolled_back_on_trap`, `set_outside_transaction_err`, `section_upgrade_called`, `tree_roundtrip`, `tree_limits` (10 001 Knoten ⇒ Fehler, Plug-in gilt nicht als ausgefallen), `api_01_rejected`, `model_read_needs_right` (ohne Recht ⇒ Err), `model_write_still_denied`.
- [ ] **Step 2–4:** FAIL, implementieren (Plug-ins mit `tools/build-plugins.ps1` neu bauen, Hash-Dateien aktualisieren), PASS (`cargo test -p planora-plugin-host`).
- [ ] **Step 5: Commit** `Plug-ins Etappe 2 Task 3: Vertrag 0.2 und Host`.

### Task 4: Abschnitte im Programm (Tabs, Rückgängig, fehlende Plug-ins)

**Files:** Modify `crates/planora-app/src/{plugins.rs,state.rs,workspace.rs,browser.rs,project_actions.rs}`, de/en.ftl; Create `crates/planora-app/src/plugin_document.rs`; Tests `crates/planora-app/tests/plugin_document.rs`

**Interfaces:** Consumes Tasks 1–3. Produces: App-Implementierung von `HostServices` für `document_*` (Bindung an das Tab aus `begin`, Prüfung bei `commit`), `commit` ⇒ ein Rückgängig-Schritt mit `tr` des Plug-in-Schlüssels über die Plug-in-Texte; Rückgängig/Wiederholen, das `plugin_sections` ändert ⇒ `deliver_document_event(changed-by-undo)` an das betroffene Plug-in (nur wenn es läuft); Tab-Wechsel ⇒ `switched`; Öffnen ⇒ Schema-Prüfung: älter ⇒ `upgrade_section` vor dem Anlegen der History (Dokument geändert), Fehler oder neuer ⇒ `read_only = true` + Hinweis; Abschnitt ohne installiertes Plug-in ⇒ Hinweis beim Öffnen und grauer Knoten mit Rechtsklick „Daten entfernen …“ (Rückfrage mit Name/Größe; ein Rückgängig-Schritt). Neue Texte: `plugin-doc-missing`, `plugin-doc-newer`, `plugin-doc-upgrade-failed`, `plugin-doc-damaged`, `plugin-tree-missing`, `plugin-data-remove`, `plugin-data-remove-ask` (de/en).

- [ ] **Step 1: Failing Tests:** `commit_is_one_undo_step_with_label`, `undo_restores_section_and_notifies`, `undo_with_stopped_plugin` (Review Focus 3), `two_tabs_get_active` und `commit_after_tab_switch_fails` (Review Focus 4), `missing_plugin_hint_and_node`, `remove_foreign_data_asks_and_undoes`, `upgrade_before_history`, `newer_schema_read_only`, `save_load_roundtrip_in_app`.
- [ ] **Step 2–4:** FAIL, implementieren, PASS (`cargo test -p planora-app --test plugin_document`, volle `-p planora-app` vor Commit).
- [ ] **Step 5: Commit** `Plug-ins Etappe 2 Task 4: Abschnitte im Programm`.

### Task 5: Plug-in-Befehle in der Tastenbelegung

**Files:** Modify `crates/planora-app/src/keymap/{mod.rs,dispatch.rs,settings_ui.rs,search.rs}`, `plugins.rs`; Tests `crates/planora-app/tests/keymap_plugins.rs`

**Interfaces – Produces:** `pub enum Target { Builtin(Action), Plugin(String) }` in `keymap`; `Keymap` hält zusätzlich `plugin: BTreeMap<String, Vec<Binding>>`; `Keymap::set_plugin_commands(&mut self, cmds: &[(String /*full id*/, Option<Binding> /*vorgeschlagen*/)])` (vorgeschlagen nur, wenn frei und keine gespeicherte Belegung); `action_for_key` → `target_for_key(area, chord) -> Option<Target>`; `from_overrides`/`to_overrides` nehmen Plug-in-Ids aus `config.keys` (unbekannte Ids bleiben unverändert erhalten); Einstellungsseite: Gruppe je Plug-in (Name), Konfliktprüfung über beide Arten.

- [ ] **Step 1: Failing Tests:** `suggested_key_only_if_free`, `binding_persists_without_plugin` (Plug-in fehlt ⇒ `to_overrides` enthält Eintrag weiter), `conflict_builtin_vs_plugin`, `key_runs_plugin_command`, `settings_group_per_plugin` (Layout 1920×1080).
- [ ] **Step 2–4:** FAIL, implementieren, PASS. **Step 5: Commit** `Plug-ins Etappe 2 Task 5: Tastenbelegung`.

### Task 6: Baumknoten

**Files:** Modify `crates/planora-app/src/{browser.rs,plugins.rs}`; Create `crates/planora-app/src/plugin_tree.rs`; Tests `crates/planora-app/tests/plugin_tree.rs`

**Interfaces:** Consumes `PluginHost::tree`, `tree_event`. Produces: Zwischenspeicher je (Tab, Plug-in) der Knoten, neu abgefragt nach `commit`, Rückgängig, Tab-Wechsel, Plug-in-Start; Wurzelknoten mit Plug-in-Name im Modell-Browser nach den eingebauten Knoten; Augen wie bestehende (ohne eigenen Layout-Bereich); Rechtsklick ⇒ `commands` des Knotens (Text des Befehls aus der Registrierung); Klick ⇒ `select`.

- [ ] **Step 1: Failing Tests:** `root_node_shows_plugin_name`, `tree_refreshes_after_commit`, `eye_sends_set_visible`, `context_command_runs`, `failed_plugin_tree_hidden`, `missing_plugin_grey_node` (aus Task 4 sichtbar).
- [ ] **Step 2–4**, **Step 5: Commit** `Plug-ins Etappe 2 Task 6: Baumknoten`.

### Task 7: Dialogbausteine

**Files:** Modify `crates/planora-app/src/plugin_dialog.rs`, `crates/planora-plugin-host/src/lib.rs` (Prüfgrenzen der Dialoge), de/en.ftl; Tests `crates/planora-app/tests/plugin_dialog.rs`

**Interfaces:** Zahl mit Einheit über `formula_field::resolve` mit `ParamScope` des aktiven Dokuments; Anzeige in mm/Zoll bzw. Grad; Ereignis `number(value_mm_or_deg, formula_text)`. `choice` als Ausklappliste, `buttons` als Knopfgruppe, `table` mit Zeilenauswahl und Rollen ab 12 Zeilen, `group` aufklappbar, `separator`, `pick` startet den bestehenden Wahlmodus (Skizze oder Profil) und liefert `picked`; `pick` verlangt `model-read` (ohne Recht: Feld grau mit Hinweis).

- [ ] **Step 1: Failing Tests:** `number_with_unit_and_formula` (Parameter `Breite = 40 mm`, Eingabe `Breite/2` ⇒ Ereignis `(20.0, "Breite/2")`), `inch_display` (Anzeige Zoll, Ereignis in mm), `choice_buttons_table_events`, `group_collapsible`, `table_limits` (10 001 Zeilen ⇒ `open-dialog` Err), `pick_sketch_returns_id`, `pick_without_right_disabled`.
- [ ] **Step 2–4**, **Step 5: Commit** `Plug-ins Etappe 2 Task 7: Dialogbausteine`.

### Task 8: Datei-Dialog und Ordner-Recht

**Files:** Create `crates/planora-app/src/plugin_files.rs`; Modify `plugins.rs`, `plugin_prompts.rs`, `crates/planora-project/src/config.rs` (`PluginConfig.folder: Option<PathBuf>`, `folder_write: bool`, nachsichtig, nur geschrieben wenn gesetzt), `crates/planora-plugin-host/src/{lib.rs,rights.rs}` (`fs-folder` verfügbar); Tests `crates/planora-app/tests/plugin_files.rs`

**Interfaces:** `choose_file` öffnet `file_chooser` (Modus öffnen/speichern, Filter); Ergebnis `on-result(file(handle))`/`cancelled`; Griffe je Instanz, ungültig nach Neustart des Plug-ins. Ordner: Nachfrage zeigt Ordnerauswahl und Haken „auch schreiben“; Pfadprüfung: relativ, ohne `..`, nach `canonicalize` innerhalb des Ordners (Symlinks/Junctions nach außen ⇒ Fehler); Zurücknehmen ⇒ `folder.*` Fehler `plugin-right-revoked`.

- [ ] **Step 1: Failing Tests:** `open_file_read`, `save_file_write`, `cancelled_result`, `handle_invalid_after_restart`, `file_limit_64mib`, `folder_read_list`, `folder_write_needs_flag`, `folder_escape_dotdot`, `folder_escape_symlink` (Review Focus 5; unter Windows Junction, unter Linux Symlink), `revoked_folder_errors`, `config_folder_roundtrip_lenient`.
- [ ] **Step 2–4**, **Step 5: Commit** `Plug-ins Etappe 2 Task 8: Datei-Dialog und Ordner`.

### Task 9: Modell lesen

**Files:** Create `crates/planora-app/src/plugin_model.rs`; Modify `plugins.rs`, `crates/planora-plugin-host/src/rights.rs` (`model-read` verfügbar); Tests `crates/planora-app/tests/plugin_model.rs`

**Interfaces:** `model_sketches` aus dem Dokument des aktiven Tabs (nur Skizzen-Features, Name, Ebene als `placement` in mm); `model_profiles(sketch)` aus `planora_sketch` `profiles()` der gebauten Skizze, Linien und Bögen exakt, Splines/Kegelschnitte als Polylinie mit 0,01 mm; Änderungserkennung je Bild: Hash über Profile, Ebene und Name je Skizze, Unterschiede ⇒ `model_changed` an Plug-ins mit `model-read`, höchstens einmal je Bild, nur aktives Tab.

- [ ] **Step 1: Failing Tests:** `sketches_listed_with_plane`, `rectangle_profile_four_lines`, `circle_hole_profile`, `spline_polyline_tolerance`, `change_notifies_once_per_frame`, `rename_notifies`, `tab_switch_no_model_event`, `no_right_no_data`.
- [ ] **Step 2–4**, **Step 5: Commit** `Plug-ins Etappe 2 Task 9: Modell lesen`.

### Task 10: Beispiel-Plug-in, Doku, volle Prüfung

**Files:** `plugins/beispiel-hallo` (Befehle „Hallo zählen“, „Text importieren“, „Profil lesen“; Baumknoten „Hallo ({n})“), `docs/plugins/entwickler.md`, `docs/plug-ins.md`, `README.md`, `README.en.md`, `docs/superpowers/offene-punkte.md`

- [ ] **Step 1:** `beispiel-hallo` erweitern, `tools/build-plugins.ps1`, Paket neu; Test `hallo_02_end_to_end` in `crates/planora-app/tests/plugin_document.rs` (zählen ⇒ Rückgängig ⇒ speichern ⇒ laden ⇒ Baum zeigt Zahl).
- [ ] **Step 2:** Doku: Vertrag 0.2 Schritt für Schritt (Abschnitte, Transaktionen, Baum, Dialogbausteine, Dateien, Ordner, Modell), Grenzen, „0.1-Plug-ins neu bauen“.
- [ ] **Step 3:** Windows voll: `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, `cargo deny check licenses bans sources`, fmt je Crate. Ubuntu (WSL) voll, danach aufräumen.
- [ ] **Step 4:** Release bauen. **Step 5: Commit** `Plug-ins Etappe 2 Task 10: Beispiel, Doku, Prüfung`.
- [ ] **Step 6 (Controller):** Session „PlanoraCAD Plugin-Pläne“ informieren: API 0.2, `PlanoraCAD-Plugin-Hallo` für 0.2 neu bauen und als neues Release (z. B. v0.2.0) veröffentlichen; dann Dennis nach dem Handtest fragen.
