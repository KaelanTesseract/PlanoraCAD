# Plug-ins Etappe 5 (Rechnen und Daten, Schnittstelle 0.5) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Die Plug-in-Schnittstelle auf einen einzigen Vertrag `planora:plugin@0.5.0` umstellen und um Hintergrund-Aufgaben, Dateien in Stücken, Datenordner, lange Rückgängig-Schritte, Dokument-Stand, Wiederaufnahme, gemeinsames Speicherbudget und Uhrzeit erweitern.

**Architecture:** Der Host (`planora-plugin-host`) hat nur noch eine Welt; neue Dienste laufen über die vorhandenen Wege (`HostServices` für Dokument und Dateien im aktiven Tab, `HostCalls`/`Recorder` für Ereignisse, `HostEvent` an die App). Jobs sind eigene wasmtime-Instanzen desselben übersetzten Moduls in eigenen Fäden, mit einem gemeinsamen Speicherzähler je Plug-in; ihre Ergebnisse stellt die App im Hauptfaden über einen schreibenden Aufruf `on-job` zu. Der Datenordner liegt im Host (`data.rs`), damit Jobs ihn ohne App-Dienste nutzen können.

**Tech Stack:** Rust 2024, wasmtime 50.0.3 (Component Model, `bindgen!`), wit-bindgen in den Beispiel-Plug-ins (`wasm32-wasip2`), egui/eframe 0.37.

**Spec:** `docs/superpowers/specs/2026-11-28-plugins-etappe-5-design.md` (freigegeben 2026-11-28). Die Spec entscheidet; „Festlegungen nach der Prüfung“ dort sind bindend.

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-5`, Zweig `feature/plugins-etappe-5`. `D:\Testumgebung\PlanoraCAD` (master) nicht anfassen.
- Nur ein Vertrag: WIT `planora:plugin@0.5.0` in `crates/planora-plugin-api/wit/plugin.wit`; `API_VERSION = "0.5"`, `SUPPORTED_APIS = ["0.5"]`. Keine Abwärtskompatibilität mit 0.2–0.4.
- Grenzen aus der Spec: `job.start` input ≤ 64 MiB, `run-job`-Ergebnis ≤ 64 MiB, `read-at` ≤ 64 MiB je Aufruf, höchstens 4 Jobs gleichzeitig je Plug-in, Schlange ≤ 16, Abbruch hart nach 2 s, `memory-mb` Standard 512 / höchstens 4096 (Haupt- und Job-Instanzen zusammen), `data-mb` Standard 1024 / höchstens 16384, Datei aus `append` ≤ 16 GiB, Texte und Bildpfade je Arbeitsbereich und Tab ≤ 64 MiB, Wanduhr in ganzen Sekunden (UTC), Monotonuhr 1 ms.
- Zwischendateien heißen `<ziel>.planora-part` und liegen neben dem Ziel.
- Fehlertexte als feste Kennungen: `not-in-job`, `too-many-jobs`, `no-document`, `transaction-open`, `data-full`, `too-much-text`, `not-appending` (finish/abort ohne append).
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`; Kommentare deutsch; jede Aktion belegbar; neue Dialoge mit `.dock_key(…)` (Test `dialog_dock_keys`).
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- Ändert ein Task Quellen unter `plugins/`: mit `tools/build-plugins.ps1` neu bauen, Pakete in `crates/planora-plugin-host/tests/data/` samt `*.quelle-sha256` einchecken (Test `sources_match_packages`).
- Prüfen: `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (Windows: kein `--all`); `cargo clippy -p <crate> --all-targets -- -D warnings`; App-Tests mit `-j 4` (sonst Auslagerungsdatei zu klein); `cargo deny check` bei neuen Abhängigkeiten.
- Commit je Task: `Plug-ins Etappe 5 Task N: <Titel>` mit Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Kein Push, kein CI, kein Handtest ohne Dennis' Go.

## Review Focus

1. **Rechnet ein Job, ruckelt die Oberfläche nicht** (Oberflächenaufrufe bleiben unter 200 ms, auch bei 4 laufenden Jobs) – Test `ui_calls_stay_fast_while_jobs_run` (Task 9).
2. **Ein altes Ergebnis landet nie in einem geänderten oder inaktiven Dokument**, auch wenn sich das Dokument zwischen Job-Ende und Zustellung ändert – Test `stale_is_checked_at_delivery` (Task 10).
3. **Strg+Z bei offenem langem Schritt** verwirft ihn, ohne einen Schritt im Verlauf zu hinterlassen – Test `undo_cancels_long_step_without_trace` (Task 7).
4. **Kein Ausbruch aus dem Datenordner** über `..`, absolute Pfade, Laufwerksbuchstaben, Gerätenamen, Verknüpfungen und Junctions – Test `data_paths_cannot_escape` (Task 6).
5. **Keine halbe Datei am Ziel**, wenn die Instanz mitten im `append` endet (Ausfall, Neustart, Abschalten) – Test `instance_end_mid_append_keeps_target` (Task 5).

---

### Task 1: Vertrag 0.5 als einzige Welt

**Files:**
- Modify: `crates/planora-plugin-api/wit/plugin.wit` (ganz ersetzen), `crates/planora-plugin-api/src/lib.rs`
- Delete: `crates/planora-plugin-api/wit-0.3/`, `crates/planora-plugin-api/wit-0.4/`, `crates/planora-plugin-host/src/compat.rs`, `crates/planora-plugin-host/src/compat_0_3.rs`, `crates/planora-plugin-host/tests/data/beispiel-flaeche-0-3.pcplugin` (+ `.quelle-sha256`)
- Modify: `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,raw.rs,lib.rs,services.rs}`, `crates/planora-app/src/plugins.rs` (`has_clipboard`), `plugins/{beispiel-hallo,beispiel-flaeche,test-faelle}/{plugin.toml,src/lib.rs}`, Pakete in `tests/data/`
- Test: `crates/planora-plugin-host/tests/runtime.rs`, die App-Tests aus der Liste unten

**Interfaces – Produces:** die WIT 0.5, die alle späteren Tasks nutzen. Inhalt = WIT 0.4 ohne Export `run-command`, Paketzeile `package planora:plugin@0.5.0;`, plus:

```wit
// in interface types
type job-id = u64;
enum watch { none, section, document }
variant job-outcome { done(list<u8>), failed(string), cancelled, crashed(string), stale }
record doc-state { doc: u64, section: u64, model: u64 }
enum area { data, cache }
enum document-event { opened, switched, changed-by-undo, closed, step-cancelled, recovered }

interface document {
  use types.{section, doc-state};
  get: func() -> option<section>;
  begin: func(label-key: string, args: list<tuple<string, string>>) -> result<_, string>;
  begin-long: func(label-key: string, args: list<tuple<string, string>>) -> result<_, string>;
  set: func(s: section) -> result<_, string>;
  remove: func() -> result<_, string>;
  commit: func() -> result<_, string>;
  rollback: func();
  state: func() -> option<doc-state>;
}
interface files {
  read: func(h: u64) -> result<list<u8>, string>;
  write: func(h: u64, bytes: list<u8>) -> result<_, string>;
  size: func(h: u64) -> result<u64, string>;
  read-at: func(h: u64, offset: u64, len: u32) -> result<list<u8>, string>;
  append: func(h: u64, bytes: list<u8>) -> result<_, string>;
  finish: func(h: u64) -> result<_, string>;
  abort: func(h: u64);
}
interface folder {   // %list/read/write wie 0.4, dazu:
  size: func(rel: string) -> result<u64, string>;
  read-at: func(rel: string, offset: u64, len: u32) -> result<list<u8>, string>;
  append: func(rel: string, bytes: list<u8>) -> result<_, string>;
  finish: func(rel: string) -> result<_, string>;
  abort: func(rel: string);
}
interface data {
  use types.{area};
  %list: func(a: area, rel: string) -> result<list<string>, string>;
  size: func(a: area, rel: string) -> result<u64, string>;
  read: func(a: area, rel: string) -> result<list<u8>, string>;
  read-at: func(a: area, rel: string, offset: u64, len: u32) -> result<list<u8>, string>;
  write: func(a: area, rel: string, bytes: list<u8>) -> result<_, string>;
  append: func(a: area, rel: string, bytes: list<u8>) -> result<_, string>;
  finish: func(a: area, rel: string) -> result<_, string>;
  abort: func(a: area, rel: string);
  remove: func(a: area, rel: string) -> result<_, string>;
  usage: func() -> u64;
}
interface job {
  use types.{job-id, watch};
  start: func(kind: string, input: list<u8>, label-key: string, label-args: list<tuple<string, string>>, watch: watch) -> result<job-id, string>;
  cancel: func(id: job-id);
}
interface job-ctx {
  progress: func(fraction: option<f32>);
  cancelled: func() -> bool;
}
// world plugin: zusätzlich `import data; import job; import job-ctx;`
export run-job: func(kind: string, input: list<u8>) -> result<list<u8>, string>;
export on-job: func(id: job-id, outcome: job-outcome);
```

- `bindings.rs`: ein `bindgen!`-Block `pub mod v0_5` (Pfad `../planora-plugin-api/wit`). `ApiVersion`, `Welt` und alle Zweige je Fassung fallen weg; `roh_binden_0_4` wird zur einzigen rohen Bindung; `RawFieldKind02` entfällt.
- Neue Importe in diesem Task nur als Platzhalter: Rückgabe `Err("unavailable")` bzw. `None`/`0`/`false`/nichts; die echten Fassungen kommen in den Tasks 3–11. `document.begin` mit `args` funktioniert sofort wie bisher (Argumente in Task 7). `run-job` und `on-job` ruft noch niemand.
- `HostServices::document_begin` bleibt in diesem Task unverändert.

- [ ] **Step 1: Failing Tests** (in `crates/planora-plugin-host/tests/runtime.rs`)
  ```rust
  #[test] fn only_api_0_5_is_supported() {
      assert_eq!(planora_plugin_api::API_VERSION, "0.5");
      assert_eq!(planora_plugin_api::SUPPORTED_APIS, &["0.5"]);
  }
  #[test] fn examples_are_0_5() { /* Manifest von beispiel-hallo, beispiel-flaeche, test-faelle: api == "0.5" */ }
  #[test] fn hallo_runs_on_0_5() { /* beispiel-hallo laden, Befehl ausführen ⇒ Meldung wie bisher */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test runtime` → FAIL.
- [ ] **Step 3: Implement** WIT, API-Konstanten, Host auf eine Welt, Plug-ins auf 0.5 (`run-command` entfernen, `begin` mit leerer Argumentliste, leere Exporte `run-job` ⇒ `Err("unbekannt")`, `on-job` ⇒ nichts), Pakete neu bauen. Tests, die nur 0.2/0.3 prüfen (u. a. `api_version "0.2"` in `tests/runtime.rs`, `grenzen_speicher.rs:123`, `places.rs:246`, `beispiel_flaeche.rs` zu `beispiel-hallo` 0.2 und `beispiel-flaeche-0-3`, `plugin_clipboard.rs`, `plugin_context_menu.rs`, `plugin_environment.rs`, `plugin_places.rs`, `planora-update/tests/versions.rs`) auf 0.5 umstellen oder streichen, wenn sie nur die alte Fassung prüfen. `has_clipboard` gilt immer.
- [ ] **Step 4: Run** `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host; cargo test -p planora-update; cargo test -p planora-app -j 4` → PASS; `cargo clippy` für alle drei sauber.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 1: Vertrag 0.5 als einzige Welt`.

### Task 2: Ältere Plug-ins mit Meldung ablehnen

**Files:** Modify `crates/planora-plugin-host/src/{manifest.rs,lib.rs}`, `crates/planora-app/src/{addins_window.rs,plugin_catalog.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-plugin-host/tests/host.rs`, `crates/planora-app/tests/addins_window.rs`

**Interfaces – Produces:**
- `PluginState::Incompatible { api: String }` (neuer Zustand neben `Running`/`Failed`/`Stopped`/…): Manifest gelesen, `api` nicht in `SUPPORTED_APIS`. Das Plug-in wird nicht übersetzt und nicht gestartet, bleibt aber in der Liste.
- Installieren aus Datei, Repo-Link oder Katalog lehnt ein solches Paket vor dem Kopieren ab, mit demselben Text.
- Schlüssel `plugin-api-incompatible` (Argumente `api`, `needed`): de „Dieses Plug-in ist für die Schnittstelle { $api } gebaut; PlanoraCAD braucht { $needed }. Bitte eine neue Fassung des Plug-ins installieren.“, en „This plug-in was built for interface { $api }; PlanoraCAD needs { $needed }. Please install a newer version of the plug-in.“
- Katalog: Der Katalog kennt das `api` erst nach dem Herunterladen. Ein Paket mit fremdem `api` wird nach dem Herunterladen abgelehnt; die Katalogzeile zeigt dann diesen Text statt „Installieren“ (gemerkt je Eintrag und Fassung für die Sitzung).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn installed_0_4_plugin_is_listed_as_incompatible() { /* Ordner mit Manifest api "0.4" ⇒ state == Incompatible{api:"0.4"}, kein Start, kein HostEvent::Failed */ }
  #[test] fn install_rejects_old_api_package() { /* Paket mit api "0.4" ⇒ Err mit Text aus plugin-api-incompatible, nichts im Plug-in-Ordner */ }
  // App
  #[test] fn addins_shows_incompatible_message() { /* Details zeigen den Text; kein Einstellungen-Knopf */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test host; cargo test -p planora-app --test addins_window -j 4` → FAIL.
- [ ] **Step 3: Implement** wie oben.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 2: Ältere Plug-ins mit Meldung ablehnen`.

### Task 3: Wanduhr und gemeinsames Speicherbudget

**Files:** Modify `crates/planora-plugin-host/src/{runtime.rs,manifest.rs}`, `docs/plugins/entwickler.md` (Grenzen-Tabelle); Test `crates/planora-plugin-host/tests/grenzen_speicher.rs`, `plugins/test-faelle/src/lib.rs`

**Interfaces – Produces:**
- `struct Wanduhr;` ersetzt `FesteWanduhr`: `now()` = `SystemTime::now()` seit UNIX-Epoche, auf ganze Sekunden abgeschnitten; `resolution()` = 1 s.
- `MAX_MEMORY_MB = 4096` (Manifest; darüber Fehler wie heute).
- `pub(crate) struct Speicherkonto { grenze: u64, belegt: AtomicU64 }` in `runtime.rs`, je Plug-in einmal als `Arc<Speicherkonto>` angelegt (beim Start der Hauptinstanz) und an jeden `Grenzen`-Limiter derselben Plug-in-Instanzen gereicht. `Grenzen` bucht Wachstum (auch den Anfangsspeicher) auf das Konto und gibt beim Drop der Instanz alles zurück. Rechnen in `u64` (kein `usize`-Überlauf).
- `Instance` bekommt `fn konto(&self) -> Arc<Speicherkonto>` (für Task 9).
- `test-faelle`: Befehl `uhr` meldet `uhr <sekunden>` (WASI `SystemTime::now()`), Befehl `speicher <mb>` belegt so viel.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn wall_clock_is_real_and_whole_seconds() { /* „uhr“ ⇒ Wert innerhalb ±5 s von jetzt, Nanosekunden-Anteil 0 */ }
  #[test] fn memory_mb_up_to_4096() { /* 4096 lädt, 4097 ⇒ Manifest-Fehler */ }
  #[test] fn account_counts_initial_memory_and_releases_on_drop() { /* Konto nach Start > 0; nach Ende der Instanz 0 */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test grenzen_speicher --test runtime` → FAIL.
- [ ] **Step 3: Implement**; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 3: Echte Uhr und gemeinsames Speicherkonto`.

### Task 4: Texte und Bildpfade zählen auf der Fläche mit

**Files:** Modify `crates/planora-app/src/canvas/store.rs`, `crates/planora-plugin-host/src/canvas.rs` oder die Stelle, die `TooManyPoints` in einen Fehlertext übersetzt; Test `crates/planora-app/src/canvas/store.rs` (Modultests)

**Interfaces – Produces:** `pub const MAX_WORKSPACE_TEXT_BYTES: usize = 64 << 20;` in `store.rs`; der Speicher führt je Arbeitsbereich und Tab eine Summe der Text- und Bildpfad-Bytes (bei `upsert`, `remove`, `clear-layer` gepflegt); `upsert` über der Grenze ⇒ neuer Fehler `StoreError::TooMuchText`, beim Plug-in als `too-much-text`; der Bereich bleibt unverändert.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn text_bytes_are_limited_per_workspace() { /* 17 000 Texte zu 4 KiB ⇒ letzter upsert Err(TooMuchText), Summe ≤ 64 MiB */ }
  #[test] fn removing_text_frees_budget() { /* voll, remove eines Texts ⇒ neuer upsert gleicher Größe Ok */ }
  #[test] fn image_paths_count_too() { /* Bilder mit 256-Byte-Pfaden zählen mit */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --lib canvas::store -j 4` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-app --test plugin_canvas -j 4` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 4: Text-Budget auf der Fläche`.

### Task 5: Dateien und Ordner in Stücken

**Files:** Create `crates/planora-plugin-host/src/stuecke.rs`; Modify `crates/planora-plugin-host/src/{services.rs,lib.rs,runtime.rs}`, `crates/planora-app/src/plugin_files.rs`; Test `crates/planora-app/tests/plugin_files.rs`, `plugins/test-faelle/src/lib.rs`

**Interfaces – Produces:**
- `stuecke.rs` (vom Host, Task 6 und der App genutzt):
  ```rust
  pub const MAX_APPEND_FILE: u64 = 16 << 30;
  pub const PART_SUFFIX: &str = ".planora-part";
  /// Offene Zwischendateien einer Instanz, Schlüssel = endgültiges Ziel.
  #[derive(Default)] pub struct Anhaenge { /* HashMap<PathBuf, (File, u64)> */ }
  impl Anhaenge {
      pub fn append(&mut self, ziel: &Path, bytes: &[u8]) -> Result<(), String>;   // legt ziel+PART_SUFFIX beim ersten Mal neu an (überschreibt Reste)
      pub fn finish(&mut self, ziel: &Path) -> Result<(), String>;                 // flush, sync, rename atomar; ohne append ⇒ Err("not-appending")
      pub fn abort(&mut self, ziel: &Path);                                        // Zwischendatei löschen
      pub fn abort_all(&mut self);                                                 // beim Ende der Instanz
      pub fn bytes_pending(&self) -> u64;                                          // für data-mb (Task 6)
  }
  pub fn read_at(pfad: &Path, offset: u64, len: u32) -> Result<Vec<u8>, String>;  // len ≤ MAX_BYTES
  ```
- `HostServices` neu (Vorgabe `Err(unavailable())`): `files_size(plugin, h) -> Result<u64,String>`, `files_read_at(plugin, h, offset, len)`, `files_append(plugin, h, bytes)`, `files_finish(plugin, h)`, `files_abort(plugin, h)`, dazu dieselben fünf als `folder_*` mit `rel`. Die App setzt sie in `plugin_files.rs` mit `stuecke` um (Ordnerpfade kanonisiert wie `folder_target`; `append`/`finish` nur mit Schreib-Griff bzw. Schreib-Freigabe; `append` nur in schreibenden Aufrufen).
- Ende einer Instanz (`forget_instance`) ruft `abort_all` für ihre offenen Anhänge.
- Lesen aus Jobs (`JobFiles`) folgt in Task 9; hier nicht.
- `test-faelle`: Befehle `stueck-lesen` (Griff aus „Öffnen“, liest in 1-MiB-Stücken, meldet `gelesen <bytes> <fnv-hash>`), `stueck-schreiben <n>` (schreibt n MiB in Stücken, dann `finish`), `stueck-halb` (zwei `append`, kein `finish`).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn read_large_file_in_chunks() { /* 70-MiB-Datei ⇒ files.read Err, stueck-lesen ⇒ gelesen 73400320 <hash wie Datei> */ }
  #[test] fn read_at_past_end_is_short_then_empty() { /* 10 Bytes, read-at(8, 5) ⇒ 2 Bytes; read-at(10, 5) ⇒ leer */ }
  #[test] fn append_then_finish_replaces_target_atomically() { /* Ziel „alt“ bleibt „alt“ bis finish; danach neuer Inhalt, keine .planora-part */ }
  #[test] fn instance_end_mid_append_keeps_target() { /* stueck-halb, dann Plug-in abschalten ⇒ Ziel unverändert, keine .planora-part */ }
  #[test] fn finish_without_append_fails() { /* Err("not-appending") */ }
  #[test] fn append_needs_save_handle() { /* Griff aus „Öffnen“ ⇒ Err */ }
  #[test] fn folder_chunks_need_write_grant() { /* nur Lese-Freigabe ⇒ append Err; read-at Ok */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_files -j 4; cargo test -p planora-plugin-host --lib stuecke` → FAIL.
- [ ] **Step 3: Implement**; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 5: Dateien und Ordner in Stücken`.

### Task 6: Eigener Datenordner und Anzeige in der Verwaltung

**Files:** Create `crates/planora-plugin-host/src/data.rs`; Modify `crates/planora-plugin-host/src/{places.rs,manifest.rs,lib.rs,runtime.rs}`, `crates/planora-app/src/{addins_window.rs,plugins.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-plugin-host/tests/data.rs` (neu), `crates/planora-app/tests/addins_window.rs`

**Interfaces – Produces:**
- `places.rs`: `pub fn plugin_data_root() -> PathBuf` = Geschwister des Plug-in-Ordners: `<Profil>\PlanoraCAD\plugin-data` (Windows Roaming, Linux wie der Plug-in-Ordner dort).
- Manifest `data-mb: u32`, Standard 1024, 1..=16384, sonst Fehler.
- `data.rs`:
  ```rust
  pub struct Datenordner { wurzel: PathBuf /* …/plugin-data/<id> */, grenze: u64, anhaenge: Mutex<Anhaenge> }
  impl Datenordner {
      pub fn new(plugin: &str, data_mb: u32) -> Self;          // legt data/ und cache/ bei Bedarf an
      pub fn list(&self, a: Area, rel: &str) -> Result<Vec<String>, String>;
      pub fn size(&self, a: Area, rel: &str) -> Result<u64, String>;
      pub fn read(&self, a: Area, rel: &str) -> Result<Vec<u8>, String>;      // ≤ MAX_BYTES
      pub fn read_at(&self, a: Area, rel: &str, off: u64, len: u32) -> Result<Vec<u8>, String>;
      pub fn write(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String>;  // atomar; Unterordner anlegen
      pub fn append(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String>;
      pub fn finish(&self, a: Area, rel: &str) -> Result<(), String>;
      pub fn abort(&self, a: Area, rel: &str);
      pub fn remove(&self, a: Area, rel: &str) -> Result<(), String>;
      pub fn usage(&self) -> u64;                               // data + cache + offene Zwischendateien
      pub fn clear_cache(&self) -> Result<(), String>;
      pub fn sweep_parts(&self);                                // beim Start des Plug-ins: übrig gebliebene *.planora-part löschen
  }
  pub fn delete_all(plugin: &str) -> Result<(), String>;       // beim Entfernen
  pub fn usage_of(plugin: &str) -> (u64, u64);                 // (data, cache) für die Verwaltung
  ```
  Pfadprüfung wie beim `folder`: `check_rel_path`, kanonisieren, jeder Teil ohne Verknüpfung/Junction, Ergebnis unter der Wurzel. `write`/`append` über `grenze` (bei jedem Aufruf mit Belegung samt Zwischendateien) ⇒ `Err("data-full")`.
- Der Host hält je Plug-in ein `Arc<Datenordner>` (angelegt beim Start, `sweep_parts` dann) und bindet `data.*` daran; kein Recht nötig, auch in lesenden Aufrufen erlaubt (Schreiben nur in schreibenden Aufrufen und in Jobs).
- Entfernen eines Plug-ins ⇒ `data::delete_all`; Update behält den Ordner.
- Verwaltung: Zeile `plugin-data-usage` (Argumente `data`, `cache`, als „12 MB“ formatiert) und Knopf `plugin-clear-cache` ⇒ `Action::ClearCache(String)`. Die Belegung zählt ein Hintergrund-`Job` der App beim Öffnen der Details und nach dem Leeren; Ergebnis zwischengespeichert, keine Plattenarbeit je Bild. Schlüssel de/en: „Daten: { $data } · Zwischenspeicher: { $cache }“ / „Data: { $data } · Cache: { $cache }“, „Zwischenspeicher leeren“ / „Clear cache“.
- `test-faelle`: Befehle `daten-schreiben`, `daten-lesen`, `daten-voll` (schreibt bis zum Fehler), `daten-ausbruch <pfad>`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn data_survives_restart() { /* schreiben, Neustart, lesen ⇒ gleich */ }
  #[test] fn data_paths_cannot_escape() { /* "../x", "/x", "C:/x", "\\\\?\\C:\\x", "con", Verknüpfung und Junction nach außen ⇒ Err, nichts außerhalb geschrieben */ }
  #[test] fn data_mb_limit_counts_parts() { /* data-mb 1: 512 KiB schreiben, 600 KiB append ⇒ Err("data-full") */ }
  #[test] fn leftover_parts_are_swept_on_start() { /* x.planora-part vorlegen, Start ⇒ weg */ }
  #[test] fn clear_cache_keeps_data() { }
  #[test] fn remove_deletes_data_update_keeps_it() { }
  // App
  #[test] fn addins_shows_usage_and_clears_cache() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test data; cargo test -p planora-app --test addins_window -j 4` → FAIL.
- [ ] **Step 3: Implement**; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 6: Datenordner je Plug-in`.

### Task 7: Schritt-Text mit Werten und langer Schritt

**Files:** Modify `crates/planora-plugin-host/src/{services.rs,lib.rs,runtime.rs}`, `crates/planora-app/src/{plugin_document.rs,workspace.rs,plugins.rs}` und die Stellen, die Rückgängig/Wiederholen, Tab-Wechsel/-Schließen, Skizze öffnen und Neuladen auslösen; Test `crates/planora-app/tests/plugin_document.rs`, `plugins/test-faelle/src/lib.rs`

**Interfaces – Produces:**
- Schritt-Text: `Recorder::document_begin` übersetzt `label-key` mit den Argumenten wie `i18n.text` (fehlt die Übersetzung: Regel von heute).
- `HostServices::document_begin(&mut self, plugin: &str, label_key: &str, label: &str, long: bool) -> Result<(), String>`. Bei `long = true` bleibt `Open` in der App über das Ende des Aufrufs bestehen; `invoke_with` rollt dann **nicht** zurück, `Mailbox.transaction` merkt `long`.
- Ein offener langer Schritt: `set`/`remove`/`commit`/`rollback` in späteren schreibenden Aufrufen desselben Plug-ins wirken auf ihn; `document.get` sieht seine Änderungen; `begin`/`begin-long` dabei ⇒ `Err("transaction-open")`.
- `PluginDocuments::cancel_long_steps(&mut self, tab: Option<u64>) -> Vec<String>` (verworfene Plug-ins); aufgerufen bei Rückgängig, Wiederholen, Tab-Wechsel, Tab schließen, Skizze öffnen, Dokument neu laden, und vom Host-Ende eines Plug-ins (Ausfall, Neustart, Abschalten, Entfernen, Update). Für jedes verworfene, noch laufende Plug-in: `on-document(step-cancelled)`.
- Speichern speichert ohne die offenen Änderungen (heute schon so, Test sichert es).
- `test-faelle`: `lang-beginn` (begin-long „schritt-zug“ mit `n=1`), `lang-setzen <wert>`, `lang-ende` (commit), `lang-weg` (rollback); meldet `step-cancelled` als `abbruch`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn label_has_arguments() { /* begin("schritt-zug", n=3) ⇒ Verlauf „Rechteck 3 verschieben“ */ }
  #[test] fn long_step_spans_calls_and_is_one_undo_step() { /* lang-beginn, lang-setzen a, lang-setzen b, lang-ende ⇒ genau ein neuer Schritt, Inhalt b */ }
  #[test] fn undo_cancels_long_step_without_trace() { /* lang-beginn, lang-setzen a, Strg+Z ⇒ Abschnitt wie vorher, Verlauf ohne neuen Schritt, Meldung „abbruch“; das Strg+Z nimmt zusätzlich nichts zurück */ }
  #[test] fn tab_switch_and_sketch_cancel_long_step() { }
  #[test] fn begin_while_long_open_fails() { /* Err("transaction-open") */ }
  #[test] fn save_with_open_long_step_saves_committed_state() { }
  #[test] fn plugin_failure_drops_long_step() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_document -j 4` → FAIL.
- [ ] **Step 3: Implement**; Schlüssel `schritt-zug` in den Sprachdateien von `test-faelle`; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-plugin-host` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 7: Schritt-Text mit Werten und langer Schritt`.

Hinweis zu „das Strg+Z nimmt zusätzlich nichts zurück“: Wie in Fusion bricht Strg+Z den offenen Befehl ab und macht nicht zusätzlich den letzten Schritt rückgängig.

### Task 8: Dokument-Kennung und Stand

**Files:** Modify `crates/planora-plugin-host/src/{services.rs,lib.rs,runtime.rs}`, `crates/planora-app/src/{workspace.rs,plugin_document.rs}`; Test `crates/planora-app/tests/plugin_document.rs`

**Interfaces – Produces:**
- `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub struct DocState { pub doc: u64, pub section: u64, pub model: u64 }` in `planora-plugin-host` (re-exportiert).
- `HostServices::document_state(&mut self, plugin: &str) -> Option<DocState>` (Vorgabe `None`).
- App: `doc` = `Tab::id`; `Tab::model_rev: u64` wächst bei jedem Eintrag in den Verlauf, Rückgängig, Wiederholen und beim Öffnen/Neuladen einer Datei; `Tab::section_revs: HashMap<String, u64>` wächst je Plug-in, wenn sich dessen Abschnitt dabei ändert (Vergleich vorher/nachher, auch bei eigenen Commits). Ein Tab-Wechsel ändert nichts.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn state_counts_section_and_model() { /* Commit des Plug-ins ⇒ section+1, model+1; Körper anlegen ⇒ nur model+1; Rückgängig des Commits ⇒ section+1 */ }
  #[test] fn state_differs_per_tab_and_survives_switch() { /* zwei Tabs: doc verschieden; Wechsel hin und zurück ⇒ gleicher Stand */ }
  #[test] fn no_document_no_state() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_document -j 4` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` Befehl `stand` meldet `stand <doc> <section> <model>`; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 8: Dokument-Kennung und Stand`.

### Task 9: Jobs im Host

**Files:** Create `crates/planora-plugin-host/src/jobs.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs,lib.rs,services.rs}`, `crates/planora-app/src/plugin_files.rs` (Leser für Jobs); Test `crates/planora-plugin-host/tests/jobs.rs` (neu), `plugins/test-faelle/src/lib.rs`

**Interfaces – Produces:**
- Konstanten in `jobs.rs`: `MAX_RUNNING = 4`, `MAX_QUEUED = 16`, `CANCEL_GRACE = Duration::from_secs(2)`.
- ```rust
  pub trait JobFiles: Send + Sync {
      fn size(&self, plugin: &str, h: u64) -> Result<u64, String>;
      fn read_at(&self, plugin: &str, h: u64, offset: u64, len: u32) -> Result<Vec<u8>, String>;
      fn read(&self, plugin: &str, h: u64) -> Result<Vec<u8>, String>;
  }
  impl Host { pub fn set_job_files(&mut self, files: Arc<dyn JobFiles>); }
  pub struct JobStart { pub kind: String, pub input: Vec<u8>, pub label: String /* übersetzt */, pub watch: Watch, pub started: Option<DocState> }
  pub enum JobOutcome { Done(Vec<u8>), Failed(String), Cancelled, Crashed(String), Stale }
  pub struct FinishedJob { pub plugin: String, pub id: u64, pub watch: Watch, pub started: Option<DocState>, pub outcome: JobOutcome }
  impl Host {
      pub fn cancel_job(&mut self, plugin: &str, id: u64);
      /// Fertige Jobs (Reihenfolge des Endes); die App stellt sie in Task 10 zu.
      pub fn take_finished_jobs(&mut self) -> Vec<FinishedJob>;
      /// Ruft `on-job` als schreibenden Aufruf (Grenzen wie ein Befehl) mit den Diensten des aktiven Tabs.
      pub fn deliver_job(&mut self, job: FinishedJob, outcome: JobOutcome, services: &mut dyn HostServices);
  }
  ```
- `job.start` im `Recorder`: nur in schreibenden Aufrufen; `watch != none` ohne `document_state` ⇒ `Err("no-document")`; Eingabe > `MAX_BYTES` ⇒ Fehler; mehr als `MAX_RUNNING + MAX_QUEUED` ⇒ `Err("too-many-jobs")`. Ids je Plug-in fortlaufend ab 1. Neues `HostEvent::JobProgress { plugin, id, label, fraction: Option<f32>, queued: bool }` und `HostEvent::JobEnded { plugin, id }` für die Statuszeile.
- Ausführung: je Job ein Faden `plugin-job-<id>-<n>`; neue Instanz desselben übersetzten `Component` mit eigenem `Store`, `Grenzen` am `Speicherkonto` des Plug-ins (Task 3), eigenem WASI (Uhr wie Task 3), **ohne** Epoch-Frist (Frist erst beim Abbruch: `CANCEL_GRACE` nach `cancel`, dann `set_epoch_deadline(0)`), kein `init`; Aufruf `run-job`. Ergebnis > `MAX_BYTES` ⇒ `Crashed`. Falle, Speicher voll, harter Abbruch ⇒ `Crashed(grund)` bzw. `Cancelled`, wenn abgebrochen; **zählt nicht** in `failures`.
- Importe in der Job-Instanz: `log`, `i18n`, `job-ctx`, `files` (nur `read`, `size`, `read-at` über `JobFiles`), `data` (über das `Arc<Datenordner>` aus Task 6), Uhr. Alle anderen ⇒ `Err("not-in-job")` bzw. ignoriert mit Protokollzeile. `job-ctx` ist außerhalb eines Jobs: `progress` ignoriert, `cancelled` ⇒ `false`.
- Ende des Plug-ins (`fail`, `restart`, `stop_instance`, Abschalten, Entfernen, Update, `Host` drop): alle Jobs hart beenden, Schlange leeren, kein `FinishedJob`.
- App: `FilesShared` implementiert `JobFiles`, `Plugins::new` ruft `set_job_files`.
- `test-faelle`: `run-job` mit Arten `zaehlen <n>` (n Schritte mit `progress`, prüft `cancelled`), `endlos` (prüft `cancelled` nie), `panik`, `speicher <mb>`, `ui-verboten` (ruft `ui.message` und `document.get`), `datei <h>` (liest Griff), `echo`. Befehl `job <art> <arg>` startet ihn (`watch none`), `on-job` meldet `job <id> <ergebnis>`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn job_result_arrives() { /* job echo "abc" ⇒ FinishedJob Done(b"abc") */ }
  #[test] fn ui_calls_stay_fast_while_jobs_run() { /* 4× job endlos; 50 Oberflächenaufrufe (tooltip) je < 200 ms; danach cancel_job alle ⇒ Cancelled binnen 3 s */ }
  #[test] fn fifth_job_waits_and_twenty_first_is_refused() { /* 4 laufen, 16 warten (queued:true), 21. ⇒ Err("too-many-jobs") */ }
  #[test] fn job_crash_is_not_a_failure() { /* panik ⇒ Crashed; Plug-in Running, failures 0, Befehl geht weiter */ }
  #[test] fn job_memory_comes_from_plugin_budget() { /* memory-mb 64: job speicher 100 ⇒ Crashed("…Speicher…"); Hauptinstanz läuft */ }
  #[test] fn endless_job_is_killed_after_grace() { /* endlos, cancel ⇒ Cancelled nach 2–3 s */ }
  #[test] fn job_cannot_touch_ui_or_document() { /* ui-verboten ⇒ Ergebnis meldet not-in-job, keine Meldung in der App */ }
  #[test] fn job_reads_plugin_file_handle() { }
  #[test] fn plugin_end_kills_jobs_without_result() { /* job endlos, Plug-in abschalten ⇒ Faden endet, take_finished_jobs leer */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test jobs` → FAIL.
- [ ] **Step 3: Implement**; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-plugin-host` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 9: Hintergrund-Aufgaben im Host`.

### Task 10: Jobs in der App: Statuszeile, Abbrechen, Zustellung

**Files:** Modify `crates/planora-app/src/{plugins.rs,plugin_status.rs,shell_panels.rs,plugin_document.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-app/tests/plugin_jobs.rs` (neu), `crates/planora-app/src/plugin_status.rs` (Modultests)

**Interfaces – Produces:**
- `StatusLog` führt Job-Balken wie Fortschrittsbalken (Schlüssel `job:<id>`), mit Merkmal `cancellable: Option<u64>` (Job-Id); `shown_progress` zählt wartende mit.
- Neue `StatusAction::CancelJob { plugin: String, id: u64 }`; Knopf „Abbrechen“ (`status-cancel-job`, de „Abbrechen“, en „Cancel“) rechts neben dem gezeigten Job-Balken ⇒ `host.cancel_job`.
- Zustellung in `Plugins` (jedes Bild, nach `poll`): für jeden `FinishedJob` in Reihenfolge:
  1. Hat das Plug-in einen offenen langen Schritt (Task 7): zurückstellen, später erneut versuchen.
  2. Sonst Stand prüfen, **jetzt**: `watch == section` und (aktives Tab ≠ `started.doc` oder `section` verschieden) ⇒ `Stale`; `watch == document` und (aktives Tab ≠ `started.doc` oder `model` verschieden) ⇒ `Stale`; nur `Done` wird zu `Stale`, andere Ergebnisse bleiben.
  3. `host.deliver_job(job, outcome, services)` mit den Diensten des aktiven Tabs (wie `run_command_in`).
- `HostEvent::JobEnded` entfernt den Balken.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn job_shows_bar_and_cancel_button() { /* job zaehlen 100 ⇒ Balken mit Text; Abbrechen ⇒ „job 1 cancelled“, Balken weg */ }
  #[test] fn job_result_is_one_undo_step_with_args() { /* test-faelle on-job schreibt mit begin("job-fertig", n) ⇒ ein Schritt „Fertig: n“ */ }
  #[test] fn stale_is_checked_at_delivery() { /* job (watch section) endet; vor dem nächsten Bild commit eines anderen Befehls ⇒ on-job bekommt stale, Abschnitt unverändert */ }
  #[test] fn other_tab_makes_result_stale() { /* Tab wechseln vor Zustellung ⇒ stale */ }
  #[test] fn switching_back_before_delivery_is_not_stale() { }
  #[test] fn result_waits_for_open_long_step() { /* lang-beginn; Job endet ⇒ kein on-job; lang-ende ⇒ on-job im nächsten Bild, zwei getrennte Schritte */ }
  #[test] fn watch_none_always_done() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_jobs -j 4; cargo test -p planora-app --lib plugin_status -j 4` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` bekommt Schlüssel `job-fertig` und `watch`-Varianten am Befehl `job` (`job-s`, `job-d`); Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-app --test plugin_status -j 4` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 10: Jobs in Statuszeile und Dokument`.

### Task 11: Wiederaufnahme nach Absturz

**Files:** Modify `crates/planora-plugin-host/src/lib.rs` (`restart`, `finish_start`), `crates/planora-app/src/plugins.rs`; Test `crates/planora-app/tests/plugin_document.rs`

**Interfaces – Produces:** `Host` merkt je Plug-in `restarted_after_failure: bool` (gesetzt in `restart`, wenn der Zustand `Failed` war); nach erfolgreichem `init` der neuen Instanz liefert die App, wenn ein Dokument offen ist, `on-document(recovered)` (vor jedem anderen Dokument-Ereignis). Sonst (Update, Abschalten/Einschalten, Programmstart) kein `recovered`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn restart_after_failure_sends_recovered() { /* test-faelle „absturz“, Neu starten ⇒ Meldung „recovered“ genau einmal */ }
  #[test] fn plain_enable_sends_no_recovered() { }
  #[test] fn no_document_no_recovered() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_document -j 4` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` meldet `recovered`; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 11: Ereignis „wiederhergestellt“`.

### Task 12: `beispiel-flaeche` 0.5, Doku und Abschlussprüfung

**Files:** Modify `plugins/beispiel-flaeche/{plugin.toml,src/lib.rs,i18n/*}`, Paket; `docs/plugins/entwickler.md` (nur noch 0.5: neue Interfaces, Exporte, Grenzen-Tabelle, Job-Regeln, Abbruchregel, Datenordner), `docs/plug-ins.md` (Datenordner, Zwischenspeicher leeren, Jobs abbrechen, alte Plug-ins), `CHANGELOG.md`, `docs/superpowers/offene-punkte.md` (Abschnitt „Plug-ins Etappe 5“); Test `crates/planora-app/tests/beispiel_flaeche.rs`

**Interfaces – Produces:** In `beispiel-flaeche` (Version 0.3.0):
- Befehl `raster` „Raster füllen“ (Platz `menu.create`): Job `raster` (Eingabe: Bereichsgrenzen und Gitterweite; rechnet langsam mit `progress`, prüft `cancelled`), `watch = section`; Ergebnis als Schritt `raster-fertig` „Raster füllen: { $n } Rechtecke“; bei `stale` höchstens 3 Neustarts, dann `ui.status` „Ergebnis veraltet“.
- Ziehen eines Rechtecks als langer Schritt (`begin-long` beim Zugbeginn, `set` je Zwischenstand, `commit` beim Loslassen, `rollback` bei Esc).
- `importieren` liest eine Textdatei (Zeilen wie die Zwischenablage) in 1-MiB-Stücken über `read-at`; `exportieren` schreibt über `append`/`finish`, erste Zeile `# PlanoraCAD beispiel-flaeche <UTC-Zeit ISO 8601>`.
- Gitterweite zusätzlich in `data/einstellungen.txt`; Vorschau-Cache in `cache/`.
- Bei `recovered` und `opened`/`switched` baut es Fläche und Auswahl aus dem Abschnitt neu auf.

- [ ] **Step 1: Failing Tests** (in `tests/beispiel_flaeche.rs`)
  ```rust
  #[test] fn raster_job_adds_one_step() { }
  #[test] fn raster_cancel_leaves_nothing() { }
  #[test] fn drag_is_one_long_step_and_esc_cancels() { }
  #[test] fn import_export_roundtrip_in_chunks() { /* 3-MiB-Datei */ }
  #[test] fn export_header_has_utc_time() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test beispiel_flaeche -j 4` → FAIL.
- [ ] **Step 3: Implement**; Paket neu bauen; Doku schreiben.
- [ ] **Step 4: Abschlussprüfung Windows:** je Crate `cargo fmt -p <crate> -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace --no-fail-fast -j 4`; `cargo deny check` → alles grün. Ubuntu-Lauf macht der Controller.
- [ ] **Step 5: Commit** `Plug-ins Etappe 5 Task 12: Beispiel 0.5, Doku und Abschluss`.

## Spec-Abdeckung

| Spec | Task |
|---|---|
| Vertrag 0.5, nur eine Fassung, `run-command` weg, Beispiele umgestellt | 1 |
| Ältere Plug-ins mit Meldung, Katalog (Festlegung 9) | 2 |
| Datum und Uhrzeit | 3 |
| Speicherbudget 4096, gemeinsam (Festlegung 8) | 3, 9 |
| Texte und Bildpfade 64 MiB | 4 |
| Dateien stückweise, `.planora-part` (Festlegung 5) | 5 |
| Datenordner, `data-mb`, Verwaltung, Entfernen/Update | 6 |
| Schritt-Text mit Werten, langer Schritt, Abbruchregel | 7 |
| Dokument-Kennung und Stand (Festlegung 3) | 8 |
| Jobs: Instanz, Faden, 4/16, Abbruch 2 s, erlaubte Importe, Absturz kein Ausfall, Ende des Plug-ins (Festlegungen 4, 6) | 9 |
| Statuszeile mit Abbrechen (Festlegung 7), Zustellung mit `stale` bei Zustellung, Warten auf langen Schritt (Festlegungen 1, 2) | 10 |
| `recovered` | 11 |
| Beispiel, Doku, Tests | 12 |

## Abweichungen vom Wortlaut der Spec (mit Grund)

- Der Datenordner liegt im Host statt hinter `HostServices`: Jobs laufen in eigenen Fäden ohne die Dienste des aktiven Tabs.
- Dateigriffe liest ein Job über die neue Schnittstelle `JobFiles` (App stellt sie), aus demselben Grund.

## Selbstprüfung

Abgeglichen mit der Spec: jede Anforderung hat einen Task (Tabelle oben); die Namen `DocState`, `JobOutcome`, `FinishedJob`, `Anhaenge`, `Datenordner`, `Speicherkonto`, `JobFiles` sind in den Tasks gleich geschrieben; jede Zeile der Review Focus hat ihren Test im zuständigen Task (9, 10, 7, 6, 5).
