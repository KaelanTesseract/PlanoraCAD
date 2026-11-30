# Plug-ins Etappe 7 (Entwicklerwerkzeuge und 1.0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fremde Entwickler bauen, testen und packen PlanoraCAD-Plug-ins ohne Quellcode des Programms (SDK `planora-plugin` mit Test-Host, Befehl `cargo planora`), entwickeln sie im Entwicklermodus der Verwaltung mit Neu laden, Protokoll und Stacktrace, sehen die Lizenzen jedes Plug-ins – und die Schnittstelle friert als `planora:plugin@1.0.0` ein.

**Architecture:** Neuer Cargo-Arbeitsbereich `sdk/` (außerhalb des Programm-Arbeitsbereichs) mit vier Crates: `planora-plugin-draw` (Byteformat der Zeichenfläche, freizügig), `planora-plugin` (SDK: WIT, Hülle über wit-bindgen, `Plugin`-Trait mit Vorgaben, `export!`, `tr!`, `raw`, Test-Host hinter Feature `test-host`, eigene Tabelle der Kennungen und Grenzen), `planora-plugin-package` (GPL: Manifest, Paket, ZIP, Lizenzliste, feste Fehlerkennungen) und `cargo-planora` (GPL: `new`/`build`/`pack`/`check`). Das Programm hängt per Pfad von `planora-plugin-draw` und `planora-plugin-package` ab, übersetzt deren Kennungen mit `tr!` und prüft in einem Gleichheitstest seine Werte gegen die Tabelle des SDK. Der Entwicklermodus ist ein weiterer Fundort (`Origin::Dev`) derselben Kennung mit eigener Zustandswurzel `dev/<id>`.

**Tech Stack:** Rust 2024 (rust-version 1.95), wasmtime 50.0.3 (+ Features `addr2line`, `demangle`), wit-bindgen 0.63, wit-parser/wit-component/wasmparser (für `check`), cargo_metadata, sys-locale, fluent-syntax, egui/eframe 0.37.

**Spec:** `docs/superpowers/specs/2026-11-29-plugins-etappe-7-design.md` (freigegeben). Die Spec entscheidet; die „Festlegungen nach der Prüfung“ 1–4 dort sind bindend. Was die Spec offen lässt, steht hier als **Festlegung (Plan)**.

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-7`, Zweig `feature/plugins-etappe-7`. `D:\Testumgebung\PlanoraCAD` (master) nicht anfassen.
- Zielgruppe Fremde: Nichts im SDK, in `cargo-planora` oder in einer Vorlage darf den Quellcode von PlanoraCAD brauchen. Nur Rust; Python (componentize-py) steht in der Doku als ein Satz „nach 1.0“.
- Lizenzen: `planora-plugin` und `planora-plugin-draw` `MIT OR Apache-2.0`; `planora-plugin-package` und `cargo-planora` `GPL-3.0-only`. `planora-plugin` hängt von keiner GPL-Crate ab, **auch nicht mit Feature `test-host`** (Test `sdk_haengt_von_keiner_gpl_crate_ab`, Task 3).
- `planora-plugin-package` benutzt kein `planora-i18n`: Fehler sind feste Kennungen mit Werten; das Programm übersetzt per `tr!`, `cargo-planora` und Test-Host mit eigener de/en-Tabelle nach Systemsprache.
- Version der SDK-Crate = Version der Schnittstelle: `0.6.0` bis Task 19, ab Task 20 `1.0.0`. Versionsregel ab 1.0: Programm 1.y lädt jedes Plug-in mit `api = "1.x"`, x ≤ y; ein Bruch nur mit 2.0. 0.x-Plug-ins laden nach 1.0 nicht.
- Vertrag bis Task 19 `planora:plugin@0.6.0`, ab Task 20 `planora:plugin@1.0.0`, `api = "1.0"`. Neue Funktionen nur, wenn der Beweis (Task 18) sie verlangt.
- Feste Fehlerkennungen (Präfix vor `": "`) sind im Programm und im Test-Host gleich; der Text danach darf sich unterscheiden. Neu in dieser Etappe nur `cancelled` (Task 19).
- Veröffentlichen auf crates.io, Push, Release, CI macht nie Claude. Kein neues Dokument-Dateiformat (diese Etappe ändert keine Dokumente).
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`; Kommentare deutsch; jede neue Aktion in der Keymap belegbar; neue Dialoge mit `.dock_key(…)` aus `detach::DIALOG_KEYS` (Test `dialog_dock_keys`).
- Ändert ein Task Quellen unter `plugins/` oder `sdk/planora-plugin*`: `tools/build-plugins.ps1` laufen lassen, Pakete in `crates/planora-plugin-host/tests/data/` samt `*.quelle-sha256` einchecken (Test `sources_match_packages`).
- Prüfen (Programm): `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (Windows: kein `--all`); `cargo clippy -p <crate> --all-targets -- -D warnings`; App-Tests mit `-j 4`; `cargo deny check`. Bei LNK1285 die genannte PDB in `target/` löschen.
- Prüfen (`sdk/`): `cargo test --manifest-path sdk/Cargo.toml -p <crate>`; `cargo clippy --manifest-path sdk/Cargo.toml --all-targets --all-features -- -D warnings`; `cargo fmt --manifest-path sdk/Cargo.toml -p <crate> -- --check`; `cargo deny --manifest-path sdk/Cargo.toml check` (Konfiguration `sdk/deny.toml`).
- Commit je Task: `Plug-ins Etappe 7 Task N: <Titel>` mit Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Kein Handtest ohne Dennis' Go.

## Review Focus

1. **Plug-in-Crate in einem Arbeitsbereich** (Zielordner `target/` liegt über der Crate, wie bei `plugins/`): `cargo planora build`/`pack` finden die `.wasm` über `cargo metadata` (`target_directory`) und schreiben nach `<target>/planora/<id>/`; „Aus Ordner laden…“ auf den Crate-Ordner findet genau diesen Ordner – Tests `build_findet_ziel_im_arbeitsbereich` (Task 7) und `ordner_aus_crate_im_arbeitsbereich` (Task 11).
2. **Halb geschriebene `.wasm`** während `cargo build` (Datei wächst in Schritten): die Überwachung lädt erst, wenn Größe und Zeit 500 ms stehen bleiben, und genau einmal; eine kaputte `.wasm` zeigt „Fehler“ am Eintrag statt eines Absturzes – Tests `halb_geschriebene_wasm_laedt_einmal` (Task 13) und `kaputte_dev_wasm_zeigt_fehler` (Task 11).
3. **Neu laden bei offenem Dialog oder offenem langem Schritt:** Dialoge des Plug-ins schließen, der lange Schritt wird verworfen wie beim Entfernen (kein Verlaufsschritt bleibt), Befehle stehen danach neu im Menü – Test `neu_laden_bei_langem_schritt_verwirft` (Task 12).
4. **Entwicklungsordner verschwindet** (`cargo clean`, Ordner verschoben): Eintrag „Entwicklung“ zeigt den Grund, der Pfad bleibt gemerkt, das installierte Plug-in gleicher `id` läuft wieder; nach erneutem Bau lädt „Neu laden“ – Test `dev_ordner_weg_installiertes_laeuft` (Task 11).
5. **Kaputte, riesige oder unvollständige `licenses.toml`** (kein TOML, über 4 MiB, Bibliothek ohne Text, nicht UTF-8): Installation und Laden gehen weiter, die Verwaltung zeigt „keine Angaben“ bzw. „Lizenztext fehlt“ – Tests `kaputte_lizenzliste_blockiert_nicht` (Task 8) und `lizenzabschnitt_ohne_angaben` (Task 16).

---

### Task 1: Paket-Crate `planora-plugin-package` in `sdk/` herauslösen

Manifest, Paket, ZIP-Leser und GPL-Liste wandern ohne `planora-i18n` in eine eigene Crate; der Host übersetzt deren feste Kennungen.

**Files:**
- Create: `sdk/Cargo.toml` (Arbeitsbereich, `resolver = "3"`, `[workspace.package] edition = "2024"`, `rust-version = "1.95"`), `sdk/deny.toml`, `sdk/planora-plugin-package/{Cargo.toml,src/lib.rs,src/code.rs,src/manifest.rs,src/package.rs,src/zip.rs,src/licenses.rs}`
- Move: `crates/planora-plugin-host/src/{manifest.rs,package.rs,licenses.rs}` → Package-Crate; `crates/planora-exchange/src/zip_read.rs` → `sdk/planora-plugin-package/src/zip.rs` (Leser), `crates/planora-exchange/tests/zip_read.rs` → `sdk/planora-plugin-package/tests/zip.rs`
- Modify: `Cargo.toml` (Wurzel: `[workspace] exclude = ["sdk", "plugins"]`, `[workspace.dependencies] planora-plugin-package = { path = "sdk/planora-plugin-package" }`), `crates/planora-exchange/src/lib.rs` (ohne `zip_read`), `crates/planora-plugin-host/{Cargo.toml,src/lib.rs,src/texts.rs,src/places.rs}`, App-Stellen mit `ManifestError`/`PackageError`/`ZipReadError` (`rg "ManifestError|PackageError|ZipReadError" crates`)
- Test: `sdk/planora-plugin-package/tests/{kennungen.rs,zip.rs}`, `crates/planora-plugin-host/tests/package.rs`

**Interfaces – Produces:**
```rust
// sdk/planora-plugin-package/src/code.rs
/// Ein Fehler mit fester Kennung und Werten (übersetzt wird beim Aufrufer).
pub trait Coded {
    fn code(&self) -> &'static str;
    fn args(&self) -> Vec<(&'static str, String)>;
}
// manifest.rs: Right, Manifest (Felder wie bisher), ManifestError (Varianten wie bisher), Manifest::parse
// package.rs: Package, Signature, PackageError, MAX_PACKAGE, MAX_WASM, MAX_ENTRIES, Package::read, Package::unpack_to
// zip.rs: ZipRead, ZipReadLimits, ZipReadError (wie bisher), dazu
pub fn write_zip(entries: &[(&str, &[u8])]) -> Vec<u8>;   // deflate über miniz_oxide, feste Zeit 1980-01-01, Reihenfolge wie übergeben
// licenses.rs: GPL_COMPATIBLE, license_ok (unverändert)
// Host:
pub fn planora_plugin_host::texts::coded(e: &dyn planora_plugin_package::Coded) -> String;
```
Alle drei Fehlertypen implementieren `Coded` und `Display` (Display = Kennung und Werte, z. B. `manifest-bad-id (id=x)`; nur für Logs).

**Festlegung (Plan):** Kennungen = bisherige ftl-Schlüssel ohne `plugin-`: `manifest-toml{error}`, `manifest-bad-id{id}`, `manifest-bad-version{version}`, `manifest-unknown-right{right}`, `manifest-net-without-hosts`, `manifest-hosts-without-net`, `manifest-bad-host{host}`, `manifest-bad-memory{value}`, `manifest-bad-data{value}`, `manifest-empty{field}`, `package-too-large{max_mib}`, `package-missing{file}`, `package-not-utf8{file}`; ZIP behält seine Schlüssel als Kennung: `zip-read-bad`, `zip-read-zip64`, `zip-read-too-many{max}`, `zip-read-too-large{max_mib}`, `zip-read-unsafe-path{name}`, `zip-read-encrypted{name}`, `zip-read-method{name,method}`. `texts::coded` nimmt als ftl-Schlüssel die Kennung, mit Vorsatz `plugin-` außer bei `zip-read-*` – die vorhandenen Texte bleiben. `PackageError::Manifest`/`Zip` reichen Kennung und Werte des inneren Fehlers durch. Der ZIP-Schreiber des Programms (`planora_exchange::ZipWriter`) bleibt, wo er ist.

**Festlegung (Plan):** Die Wurzel schließt `sdk/` und `plugins/` aus dem Programm-Arbeitsbereich aus (`exclude`), damit Pfad-Abhängigkeiten in `sdk/` nicht als Mitglied des falschen Arbeitsbereichs gelten; `sdk/` hat ein eigenes `Cargo.lock`.

**Festlegung (Plan):** `sdk/deny.toml` erlaubt die freizügigen Lizenzen aus `deny.toml` (ohne GPL) und GPL-3.0-only nur als `[[licenses.exceptions]]` für `planora-plugin-package` und `cargo-planora`.

- [ ] **Step 1: Failing tests schreiben**

`sdk/planora-plugin-package/tests/kennungen.rs`:
```rust
#[test] fn manifest_fehler_haben_kennung_und_werte() {
    let e = Manifest::parse("id = \"X\"\nname=\"a\"\nversion=\"1.0.0\"\napi=\"0.6\"\nlicense=\"MIT\"").unwrap_err();
    assert_eq!(e.code(), "manifest-bad-id");
    assert_eq!(e.args(), vec![("id", "X".to_string())]);
}
#[test] fn paket_fehler_reicht_zip_kennung_durch() {
    let e = Package::read(b"kein zip").unwrap_err();
    assert_eq!(e.code(), "zip-read-bad");
}
#[test] fn paket_zu_gross() { /* Daten MAX_PACKAGE + 1 → code "package-too-large", args [("max_mib","64")] */ }
#[test] fn write_zip_liest_sich_zurueck() { /* write_zip([("plugin.toml",..),("plugin.wasm",..)]) → Package::read ok, gleiche Bytes */ }
#[test] fn write_zip_ist_bytegleich() { /* zweimal write_zip mit gleichen Einträgen → gleiche Bytes */ }
```
`crates/planora-plugin-host/tests/package.rs` zusätzlich:
```rust
#[test] fn jede_paketkennung_hat_text_in_de_und_en() {
    // Für jede Kennung aus einer Liste aller Varianten: tr-Schlüssel steht in de.ftl und en.ftl,
    // texts::coded liefert nicht den Schlüssel selbst zurück.
}
```

- [ ] **Step 2: Tests laufen lassen, sie schlagen fehl**

Run: `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin-package`
Expected: FAIL (Crate/`Coded` fehlt)

- [ ] **Step 3: Crate anlegen, Dateien verschieben, `Coded` umsetzen; Host re-exportiert `planora_plugin_host::{manifest, package, licenses}` aus der Crate und ersetzt jedes `e.to_string()` dieser Fehler im Host und in der App durch `texts::coded(&e)`**

Abhängigkeiten der Crate: `serde`, `toml`, `semver`, `miniz_oxide` (Versionen wie in der Wurzel). Kein `thiserror` nötig. Der Test `GPL_COMPATIBLE` = `deny.toml` bleibt im Host (liest `../../deny.toml`).

- [ ] **Step 4: Tests grün**

Run: `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin-package; cargo test -p planora-plugin-host; cargo test -p planora-exchange; cargo test -p planora-app -j 4 plugin`
Expected: PASS. Dazu clippy/fmt für `planora-plugin-package`, `planora-plugin-host`, `planora-exchange`, `planora-app`; `cargo deny check`; `cargo deny --manifest-path sdk/Cargo.toml check`.

- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 1: Paket-Crate herauslösen`

---

### Task 2: Kennungen und Grenzen des Programms an einer Stelle

Grundlage für den Gleichheitstest: alle festen Kennungen als Konstanten im Host, alle Grenzen in einer Tabelle der App.

**Files:**
- Create: `crates/planora-plugin-host/src/codes.rs`, `crates/planora-app/src/plugin_contract.rs`
- Modify: `crates/planora-plugin-host/src/{lib.rs,jobs.rs,data.rs,raw.rs}`, `crates/planora-app/src/{lib.rs,plugin_bodies.rs,plugin_document.rs,plugin_model.rs}`
- Test: `crates/planora-app/tests/plugin_contract.rs`

**Interfaces – Produces:**
```rust
// planora_plugin_host::codes – die bisherigen Konstanten ziehen hierher (alte Pfade re-exportieren)
pub const NOT_IN_JOB: &str = "not-in-job";  // … TOO_MANY_JOBS, NO_DOCUMENT, DATA_FULL, TRANSACTION_OPEN,
// NO_TRANSACTION, PARAMS_TOO_LARGE, STEP_TOO_LARGE, NOT_OWNER, UNKNOWN_BODY, IN_USE, TOO_MANY_BODIES,
// DOCUMENT_CHANGED, UNSUPPORTED, INVALID_RECIPE
pub fn with_text(code: &str, text: &str) -> String;   // "<code>: <text>"
// planora_app::plugin_contract
pub const CODES: &[&str];               // alle Konstanten aus `codes`
pub const LIMITS: &[(&str, u64)];       // Name in kebab-case der Konstante → Wert
```
**Festlegung (Plan):** `LIMITS` nennt jede `pub const MAX_*` aus `crates/planora-plugin-host/src/` und die Plug-in-Grenzen aus `planora-feature` (`MAX_BODY_OPS`, `MAX_SECTION_BYTES`, `MAX_SECTIONS_TOTAL_BYTES`) sowie `MAX_PACKAGE`, `MAX_WASM`, `MAX_ENTRIES`; Name = Konstantenname klein mit `-` (`MAX_BODY_PARAMS` → `max-body-params`). Die Tabelle steht in der App, weil nur sie Host und Feature sieht.

- [ ] **Step 1: Failing tests** in `crates/planora-app/tests/plugin_contract.rs`:
```rust
#[test] fn jede_max_konstante_steht_in_limits() {
    // liest alle `pub const MAX_[A-Z_]+` aus crates/planora-plugin-host/src/*.rs und prüft Name in LIMITS
}
#[test] fn keine_kennung_als_freier_text() {
    // in plugin_*.rs der App und in host/src kein Literal aus CODES außerhalb von codes.rs
    // (Suche nach "\"<code>\"" und "\"<code>: ")
}
#[test] fn jede_kennung_steht_in_der_doku() {
    // jede Kennung aus CODES steht im Abschnitt „Fehlerkennungen“ von docs/plugins/entwickler.md
}
```
- [ ] **Step 2:** `cargo test -p planora-app --test plugin_contract` → FAIL (Modul fehlt)
- [ ] **Step 3:** `codes.rs` und `plugin_contract.rs` anlegen, Literale durch Konstanten bzw. `with_text` ersetzen (Verhalten unverändert).
- [ ] **Step 4:** `cargo test -p planora-plugin-host; cargo test -p planora-app -j 4` → PASS; clippy/fmt beider Crates.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 2: Kennungen und Grenzen an einer Stelle`

---

### Task 3: SDK-Grundgerüst: `planora-plugin-draw` und `planora-plugin` mit Hülle

**Files:**
- Create: `sdk/planora-plugin-draw/{Cargo.toml,src/lib.rs}` (Inhalt von `crates/planora-plugin-api/src/draw.rs`), `sdk/planora-plugin/{Cargo.toml,wit/plugin.wit,src/lib.rs,src/plugin.rs,src/huelle.rs,src/imports.rs,src/text.rs,src/limits.rs}`
- Move: `crates/planora-plugin-api/wit/plugin.wit` → `sdk/planora-plugin/wit/plugin.wit` (einzige Fassung)
- Modify: `crates/planora-plugin-api/{Cargo.toml,src/lib.rs}` (`pub use planora_plugin_draw as draw;`, `WIT = include_str!("../../../sdk/planora-plugin/wit/plugin.wit")`), `crates/planora-plugin-host/src/bindings.rs` (`path: "../../sdk/planora-plugin/wit"`), `Cargo.toml` (Wurzel: `planora-plugin-draw = { path = "sdk/planora-plugin-draw" }`), `plugins/*/src/lib.rs` (Pfad in `generate!`), Pakete in `crates/planora-plugin-host/tests/data/`, `sdk/Cargo.toml` (Mitglieder)
- Test: `sdk/planora-plugin/tests/{huelle.rs,lizenz.rs}`, `sdk/planora-plugin-draw/tests/format.rs` (Tests aus `draw.rs` mitnehmen)

**Interfaces – Produces:**
```rust
// planora_plugin (lib.rs)
pub const API_VERSION: &str = "0.6";          // Task 20: "1.0"
pub const CONTRACT_VERSION: &str = "0.6.0";   // Task 20: "1.0.0"
pub const WIT: &str = include_str!("../wit/plugin.wit");
pub type Result<T, E = String> = std::result::Result<T, E>;
pub use planora_plugin_draw as draw;
pub mod types;        // re-export aller WIT-Typen (`planora:plugin/types`) aus den Bindungen
pub mod raw;          // die unveränderten wit-bindgen-Bindungen (nur wasm32)
pub mod limits;       // CODES: &[&str], LIMITS: &[(&str, u64)] – eigene Tabelle des SDK
// je WIT-Schnittstelle ein Modul mit den Importen, gleiche Namen/Typen wie wit-bindgen:
pub mod log; pub mod i18n; pub mod ui; pub mod rights; pub mod net; pub mod document; pub mod files;
pub mod folder; pub mod data; pub mod job; pub mod job_ctx; pub mod model; pub mod bodies;
pub mod canvas; pub mod settings; pub mod clipboard;
// plugin.rs
pub trait Plugin: Default + Send + 'static {
    fn init(&mut self, info: types::HostInfo) -> Result<types::Registration>;
    // alle übrigen Exporte als Methoden mit `&mut self` und Vorgabe:
    // Result-Exporte → Ok(()) bzw. Ok(leer), Listen → leer, Option → None,
    // section-upgrade → Err(with_text("unsupported", …)), run-job → Err("unsupported: …")
}
// Makros
planora_plugin::export!(MeinTyp);                     // wasm32: Hülle<MeinTyp> als Guest; sonst nichts
planora_plugin::tr!("schluessel", name = wert, …);   // → i18n::text(key, args)
```
**Festlegung (Plan):** Das Byteformat der Zeichenfläche wird eigene freizügige Crate `planora-plugin-draw`, die SDK **und** Programm benutzen (kein Doppel, kein Gleichheitstest dafür). `planora-plugin-api` bleibt als dünne Hülle im Programm (`API_VERSION`, `SUPPORTED_APIS`, `WIT`, `draw`). Die WIT liegt einmal unter `sdk/planora-plugin/wit/`.

**Festlegung (Plan):** Hülle: `Plugin` hat `&mut self`-Methoden mit Vorgaben; `export!` legt `static INSTANZ: Mutex<Option<T>>` an und reicht jeden wit-bindgen-Export an die Instanz weiter. Importe: jedes Modul ruft auf `wasm32` die Bindung in `raw`, sonst den Test-Host (`test_host::with_current`, Task 4); ohne Feature `test-host` auf dem Host-Ziel `panic!` mit Hinweis „nur mit Feature test-host“. `raw` gibt es nur auf `wasm32`.

- [ ] **Step 1: Failing tests**

`sdk/planora-plugin/tests/huelle.rs`:
```rust
#[test] fn wit_nennt_den_vertrag() { assert!(WIT.starts_with(&format!("package planora:plugin@{CONTRACT_VERSION};"))); }
#[derive(Default)] struct Leer;
impl Plugin for Leer { fn init(&mut self, _: HostInfo) -> Result<Registration> { Ok(leere_registrierung()) } }   // Helfer im Testfile
#[test] fn vorgaben_der_exporte() { let mut p = Leer; assert!(p.tree().is_empty()); assert!(p.tooltip("w".into(), 1).is_none()); }
```
`sdk/planora-plugin/tests/lizenz.rs`:
```rust
#[test] fn sdk_haengt_von_keiner_gpl_crate_ab() {
    // `cargo metadata --manifest-path <sdk>/Cargo.toml --format-version 1 --all-features`;
    // ab planora-plugin alle normalen Abhängigkeiten (auch über test-host) durchlaufen;
    // keine Lizenz enthält "GPL"; planora-plugin und planora-plugin-draw haben "MIT OR Apache-2.0".
}
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin -p planora-plugin-draw` → FAIL
- [ ] **Step 3:** Crates anlegen und Dateien verschieben wie oben; `tools/build-plugins.ps1` laufen lassen, Pakete einchecken.
- [ ] **Step 4:** SDK-Tests wie Step 2 → PASS; `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host; cargo test -p planora-app -j 4 canvas` → PASS; clippy/fmt; beide `cargo deny`.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 3: SDK-Grundgerüst und Hülle`

---

### Task 4: Test-Host, Teil 1 – Oberfläche, Texte, Rechte, Daten, Dokument

**Files:**
- Create: `sdk/planora-plugin/src/test_host/{mod.rs,calls.rs,texte.rs,ui.rs,daten.rs,dokument.rs}`
- Modify: `sdk/planora-plugin/{Cargo.toml,src/lib.rs,src/imports.rs}` (Feature `test-host = ["dep:sys-locale"]`)
- Test: `sdk/planora-plugin/tests/test_host_ui.rs`, `sdk/planora-plugin/tests/test_host_dokument.rs`

**Interfaces – Produces:**
```rust
pub struct TestHost { /* … */ }
impl TestHost {
    pub fn new() -> TestHost;                                    // Sprache "en", Thema hell, Einheit mm
    pub fn with_language(self, lang: &str) -> TestHost;
    pub fn with_texts(self, lang: &str, ftl: &str) -> TestHost;  // für i18n.text
    pub fn grant(&mut self, r: Right);  pub fn deny(&mut self, r: Right);
    pub fn start<P: Plugin>(&mut self, plugin: P) -> Result<Registration>;
    pub fn run_command(&mut self, id: &str, ctx: CommandContext) -> Result<()>;
    pub fn dialog_event(&mut self, dialog: &str, ev: DialogEvent) -> Result<()>;
    pub fn dialogs(&self) -> &[Dialog];
    pub fn status(&self) -> Option<&StatusMessage>;
    pub fn progress(&self, key: &str) -> Option<Option<f32>>;  // None: kein Balken
    pub fn log(&self) -> &[(Level, String)];
    pub fn messages(&self) -> &[(Level, String)];
    pub fn set_setting(&mut self, key: &str, value: &str);   // ruft on-settings
    pub fn clipboard(&self) -> Option<&str>;
    pub fn answer_file(&mut self, chosen: Option<Vec<u8>>);  // Antwort auf das nächste choose-file
    pub fn data_dir(&self) -> &std::path::Path;              // eigener Ordner im Temp, beim Drop gelöscht
    pub fn section(&self) -> Option<&Section>;
    pub fn undo_labels(&self) -> Vec<String>;
    pub fn undo(&mut self) -> bool;
}
pub(crate) fn with_current<R>(f: impl FnOnce(&mut dyn calls::Calls) -> R) -> R;
pub const NOT_EMULATED: &[&str];   // Liste „nicht nachgebildet“ (Doku in Task 21)
```
`calls::Calls` hat je WIT-Import eine Methode `<schnittstelle>_<funktion>` mit den Typen der Bindungen.

**Festlegung (Plan):** Der aktive Test-Host steht während jedes Exportaufrufs in einem `thread_local!` (Tests laufen parallel, jeder `TestHost` hat seine eigene Plug-in-Instanz). Ein Import außerhalb eines Aufrufs panikt mit klarer Meldung. Temp-Ordner ohne `tempfile`: `std::env::temp_dir()/planora-test-host-<pid>-<zähler>`. Die Texte nach einem Präfix kommen aus `texte.rs` (de/en, Sprache: `PLANORA_LANG`, sonst `sys_locale::get_locale()`, sonst en). Die Spec sagt in Festlegung 1 „Test-Host spricht Englisch“, in Festlegung 2 „nach Systemsprache“; es gilt Festlegung 2 (die genauere), verglichen werden ohnehin nur die Präfixe. Tests setzen `PLANORA_LANG=en` nicht global, sondern prüfen nur Präfixe.

- [ ] **Step 1: Failing tests** (`test_host_ui.rs`, `test_host_dokument.rs`) mit einem kleinen Test-Plug-in im Testfile:
```rust
#[test] fn befehl_oeffnet_dialog_und_meldet_status() { /* start; run_command("hallo"); dialogs()[0].id == "hallo"; dialog_event ok → status().text_key == "status-fertig" */ }
#[test] fn tr_nimmt_texte_der_sprache() { /* with_texts("de","a = Hallo { $n }") , with_language("de"); Plug-in loggt tr!("a", n = "Welt") → log()[0].1 == "Hallo Welt" (ohne Unicode-Isolierung) */ }
#[test] fn verweigertes_recht() { /* deny(Right::Net); rights.granted(net) == false */ }
#[test] fn einstellung_ruft_on_settings() { /* set_setting("modul","2") → Plug-in sah ["modul"] */ }
#[test] fn datenordner_ist_eigen_und_grenze_gilt() { /* data.write über data-mb → Err beginnt mit "data-full" */ }
#[test] fn schritt_mit_rueckgaengig() { /* begin("lbl"), set(section), commit → undo_labels()==["lbl"], undo() → section()==None */ }
#[test] fn begin_ohne_commit_hinterlaesst_nichts() { /* begin, set, Export endet ohne commit → section()==None, undo_labels() leer */ }
#[test] fn zweites_begin_ist_transaction_open() { /* Err beginnt mit "transaction-open" */ }
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin --features test-host --test test_host_ui --test test_host_dokument` → FAIL
- [ ] **Step 3:** Umsetzen; Grenzen und Kennungen nur aus `limits` (keine Zahl doppelt im Test-Host).
- [ ] **Step 4:** wie Step 2 → PASS; clippy mit `--all-features`, fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 4: Test-Host Oberfläche und Dokument`

---

### Task 5: Test-Host, Teil 2 – Jobs, Modell, Körper, Zeichenfläche

**Files:**
- Create: `sdk/planora-plugin/src/test_host/{jobs.rs,modell.rs,koerper.rs,flaeche.rs}`
- Modify: `sdk/planora-plugin/src/test_host/mod.rs`
- Test: `sdk/planora-plugin/tests/test_host_modell.rs`, `sdk/planora-plugin/tests/test_host_jobs.rs`

**Interfaces – Produces (weitere Methoden von `TestHost`):**
```rust
pub fn add_sketch(&mut self, name: &str, plane: Placement) -> u64;
pub fn add_profile(&mut self, sketch: u64, profile: Profile) -> u32;      // Index
pub fn add_body(&mut self, owner: Option<&str>, name: &str) -> u64;       // fremder Körper
pub fn set_hull(&mut self, body: u64, min: (f64, f64, f64), max: (f64, f64, f64), volume: Option<f64>);
pub fn set_distance(&mut self, a: u64, b: u64, mm: f64);
pub fn set_interference(&mut self, a: u64, b: u64, mm3: f64);
pub fn bodies(&self) -> Vec<TestBody>;   // pub struct TestBody { pub id: u64, pub owner: Option<String>, pub recipe: BodyRecipe, pub props: BodyProps, pub params: Vec<u8> }
pub fn edit_body(&mut self, body: u64) -> Result<()>;   // wie Doppelklick: on-edit-body mit gespeicherten params
pub fn highlighted(&self) -> &[u64];
pub fn cancel_job_after(&mut self, checks: u32);          // job-ctx.cancelled wird nach n Abfragen true
pub fn canvas_layer(&self, workspace: &str, layer: &str) -> Vec<draw::Element>;
pub fn tree(&mut self) -> Vec<TreeNode>;
```
**Festlegung (Plan):** Jobs laufen synchron **nach** dem Export, der sie startete: `run-job` mit `job-ctx` des Jobs, danach `on-job`; abgebrochen ⇒ `job-outcome::cancelled`. `bodies.*`/`model.*` im Job ⇒ `not-in-job`. Ohne gesetzte Werte: `distance`/`interference` ⇒ `unsupported: …` (nicht nachgebildet), Hülle eines eingefügten Körpers = Nullhülle, Volumen `None`. Rezepte prüft der Test-Host nur auf Grenzen und Formfehler, die ohne Kern prüfbar sind (Tiefe endlich > 0, Winkel 0 < w ≤ 360, starre Lage); „Profil gültig“ und „Körper baubar“ stehen in `NOT_EMULATED`.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn job_laeuft_nach_dem_aufruf() { /* Befehl startet Job; nach run_command: on-job sah Ok(bytes) */ }
#[test] fn job_abbrechen() { /* cancel_job_after(2) → on-job sah cancelled */ }
#[test] fn modell_im_job_ist_not_in_job() { /* Err beginnt mit "not-in-job" */ }
#[test] fn einfuegen_braucht_recht_und_schritt() { /* ohne model-write → Fehler; ohne begin → "no-transaction" */ }
#[test] fn fremder_koerper_ist_not_owner() { /* add_body(Some("x.y")) → replace → "not-owner" */ }
#[test] fn params_zu_gross() { /* max-body-params + 1 → "params-too-large" */ }
#[test] fn mehr_als_max_body_ops() { /* 1001 insert in einem Schritt → "too-many-bodies" */ }
#[test] fn abstand_vom_test_gesetzt() { /* set_distance(a,b,3.5) → model.distance == Ok(3.5); ungesetzt → beginnt mit "unsupported" */ }
#[test] fn doppelklick_gibt_params_zurueck() { /* insert mit params [1,2]; edit_body → Plug-in sah [1,2] */ }
#[test] fn zeichenflaeche_speichert_elemente() { /* upsert mit draw::Writer → canvas_layer liefert Element */ }
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin --features test-host --test test_host_modell --test test_host_jobs` → FAIL
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** alle SDK-Tests mit `--features test-host` → PASS; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 5: Test-Host Jobs, Modell und Körper`

---

### Task 6: Gleichheitstest Programm ↔ SDK

**Files:**
- Modify: `crates/planora-app/Cargo.toml` (`[dev-dependencies] planora-plugin = { path = "../../sdk/planora-plugin", features = ["test-host"] }`), `sdk/planora-plugin/src/limits.rs` (falls Abweichung)
- Test: `crates/planora-app/tests/sdk_gleich.rs`

- [ ] **Step 1: Test schreiben:**
```rust
#[test] fn kennungen_gleich() { assert_eq!(set(planora_plugin::limits::CODES), set(planora_app::plugin_contract::CODES)); }
#[test] fn grenzen_gleich() { assert_eq!(map(planora_plugin::limits::LIMITS), map(planora_app::plugin_contract::LIMITS)); }
#[test] fn vertrag_gleich() {
    assert_eq!(planora_plugin::WIT, planora_plugin_api::WIT);
    assert_eq!(planora_plugin::API_VERSION, planora_plugin_api::API_VERSION);
}
#[test] fn nicht_nachgebildet_steht_in_der_doku() { /* jedes NOT_EMULATED steht in docs/plugins/entwickler.md */ }
```
Die Meldung bei Abweichung nennt jeden fehlenden oder abweichenden Namen mit beiden Werten.
- [ ] **Step 2:** `cargo test -p planora-app --test sdk_gleich` → FAIL nur bei `nicht_nachgebildet_steht_in_der_doku` (Doku-Abschnitt fehlt) bzw. bei echten Abweichungen.
- [ ] **Step 3:** Abweichungen in `limits.rs` beheben; in `docs/plugins/entwickler.md` einen Abschnitt „Test-Host: nicht nachgebildet“ mit den Einträgen anlegen (Ausbau in Task 21).
- [ ] **Step 4:** `cargo test -p planora-app --test sdk_gleich` → PASS; `cargo deny check` (neue Dev-Abhängigkeit).
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 6: Gleichheitstest Programm und SDK`

---

### Task 7: `cargo-planora` – Aufruf, Texte, `new` und `build`

**Files:**
- Create: `sdk/cargo-planora/{Cargo.toml,src/main.rs,src/args.rs,src/texte.rs,src/fehler.rs,src/new.rs,src/build.rs,vorlage/Cargo.toml.in,vorlage/plugin.toml.in,vorlage/lib.rs.in,vorlage/test.rs.in,vorlage/de.ftl,vorlage/en.ftl,vorlage/plugin.png}`
- Test: `sdk/cargo-planora/tests/{args.rs,new.rs,build.rs}`

**Interfaces – Produces:**
```rust
pub enum Befehl { New { name: String, sdk_path: Option<PathBuf> }, Build { release: bool, manifest: Option<PathBuf> },
                  Pack { manifest: Option<PathBuf>, out: Option<PathBuf> }, Check { manifest: Option<PathBuf> } }
pub fn parse(args: &[String]) -> Result<Befehl, Fehler>;      // args ohne Programmnamen; erstes Wort "planora" wird übersprungen
pub struct Fehler { pub code: &'static str, pub args: Vec<(&'static str, String)> }
pub enum Sprache { De, En }
pub fn sprache() -> Sprache;                                    // PLANORA_LANG, sonst sys-locale, sonst En
pub fn text(s: Sprache, code: &str, args: &[(&str, String)]) -> String;
pub struct Gebaut { pub id: String, pub version: String, pub dir: PathBuf, pub wasm_bytes: u64 }
pub fn build(manifest: Option<&Path>, release: bool) -> Result<Gebaut, Fehler>;   // schreibt <target>/planora/<id>/
pub fn new(name: &str, in_dir: &Path, sdk_path: Option<&Path>) -> Result<PathBuf, Fehler>;
```
**Festlegung (Plan):** Keine Argument-Bibliothek (eigener kleiner Leser). `build` ruft `cargo build --target wasm32-wasip2 [--release] --message-format=json-render-diagnostics` und nimmt die `.wasm` aus der `compiler-artifact`-Meldung; fehlt das Ziel (`rustup target list --installed`), Fehler `target-missing` mit dem Hinweis `rustup target add wasm32-wasip2`. Ziel `<target_directory aus cargo metadata>/planora/<id>/` mit `plugin.toml`, `plugin.wasm`, `languages/*.ftl`, `icons/*.png` (Task 8 ergänzt `licenses.toml`); der Ordner wird vorher geleert. `new` legt `<name>/` an (Name `^[a-z][a-z0-9-]*$`, Ordner darf nicht existieren), `id = "local.<name>"`, `api = API_VERSION`, Abhängigkeit `planora-plugin = "<SDK-Version>"` bzw. mit `--sdk-path` als Pfad, `crate-type = ["cdylib", "rlib"]`, ein Befehl mit Dialog und ein Test mit dem Test-Host. Das Vorlagen-Symbol ist eine eigene Zeichnung (kein fremdes Material).

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn cargo_ruft_mit_planora() { assert!(matches!(parse(&s(&["planora","build","--release"])), Ok(Befehl::Build{release:true,..}))); }
#[test] fn unbekannte_option() { assert_eq!(parse(&s(&["planora","build","--x"])).unwrap_err().code, "unknown-option"); }
#[test] fn jede_kennung_hat_de_und_en() { /* für alle Fehler-Kennungen: text(De,..) != text(En,..), keine leer */ }
#[test] fn new_legt_geruest_an() { /* Dateien vorhanden; plugin.toml parst mit planora_plugin_package::Manifest; de/en gleiche Schlüssel */ }
#[test] fn new_lehnt_vorhandenen_ordner_ab() { /* code "dir-exists" */ }
#[test] #[ignore] fn new_dann_test_und_build() { /* new mit --sdk-path; `cargo test` im Gerüst grün; build schreibt target/planora/local.<name>/plugin.wasm */ }
#[test] #[ignore] fn build_findet_ziel_im_arbeitsbereich() { /* Gerüst als Mitglied eines Arbeitsbereichs (Cargo.toml darüber) → Ausgabe unter <arbeitsbereich>/target/planora/<id>/ */ }
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p cargo-planora` → FAIL
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --manifest-path sdk/Cargo.toml -p cargo-planora; cargo test --manifest-path sdk/Cargo.toml -p cargo-planora -- --ignored` → PASS (braucht `wasm32-wasip2`); clippy/fmt; `cargo deny --manifest-path sdk/Cargo.toml check`.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 7: cargo-planora new und build`

---

### Task 8: `cargo planora pack` und Lizenzliste `licenses.toml`

**Files:**
- Create: `sdk/planora-plugin-package/src/license_list.rs`, `sdk/cargo-planora/src/{pack.rs,lizenzen.rs}`
- Modify: `sdk/planora-plugin-package/src/package.rs` (Eintrag `licenses.toml` lesen/auspacken), `sdk/cargo-planora/src/build.rs` (Liste mitschreiben)
- Test: `sdk/planora-plugin-package/tests/lizenzliste.rs`, `sdk/cargo-planora/tests/{lizenzen.rs,pack.rs}`, Fixture `sdk/cargo-planora/tests/data/metadata.json` samt Paketordnern mit `LICENSE`-Dateien

**Interfaces – Produces:**
```rust
// planora_plugin_package::license_list
pub const LICENSES_NAME: &str = "licenses.toml";
pub const MAX_LICENSES: u64 = 4 << 20;
pub struct Library { pub name: String, pub version: String, pub license: String, pub text: String }
pub struct LicenseList { pub libraries: Vec<Library> }
pub enum Licenses { Missing, Broken(PackageError), List(LicenseList) }
impl LicenseList { pub fn parse(text: &str) -> Result<LicenseList, PackageError>; pub fn to_toml(&self) -> String; }
pub fn read_licenses(dir: &Path) -> Licenses;   // Datei im Plug-in-Ordner
// Package bekommt: pub licenses: Licenses
pub struct PluginFiles { pub manifest_text: String, pub wasm: Vec<u8>, pub languages: BTreeMap<String, String>,
                         pub icons: BTreeMap<String, Vec<u8>>, pub licenses: Option<String> }
pub fn write_package(files: &PluginFiles) -> Result<Vec<u8>, PackageError>;   // Reihenfolge: toml, wasm, languages, icons, licenses
// cargo-planora
pub fn collect(meta: &cargo_metadata::Metadata, plugin: &cargo_metadata::PackageId) -> LicenseList;
pub fn pack(manifest: Option<&Path>, out: Option<&Path>) -> Result<PathBuf, Fehler>;   // <out|target/planora>/<id>-<version>.pcplugin
```
**Festlegung (Plan):** Form: `[[library]]` mit `name`, `version`, `license` (SPDX aus `Cargo.toml`, leer wenn keine), `text`. Erfasst werden die normalen Abhängigkeiten für `wasm32-wasip2` (`cargo metadata --filter-platform wasm32-wasip2`, ohne Dev- und Build-Abhängigkeiten, ohne das Plug-in selbst), sortiert nach Name und Version. Text: `license-file` aus dem Manifest, sonst alle Dateien `LICENSE*`, `LICENCE*`, `COPYING*`, `NOTICE*` im Paketordner, sortiert und mit Leerzeile verbunden; ohne Datei `text = ""`. Kaputte oder zu große Liste ⇒ `Licenses::Broken`, das Paket liest sich trotzdem (`Package::read` scheitert nie an `licenses.toml`). `pack` baut immer `--release`, läuft `check` (Task 9; bis dahin nur Manifestprüfung) und schreibt nichts bei Fehlern.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn lizenzliste_hin_und_zurueck() { /* to_toml → parse gleich */ }
#[test] fn kaputte_lizenzliste_blockiert_nicht() {
    // Paket mit licenses.toml = "kein toml", mit 4 MiB + 1, mit ungültigem UTF-8 → Package::read Ok, licenses = Broken
}
#[test] fn paket_ohne_lizenzliste() { /* licenses = Missing */ }
#[test] fn lizenzliste_aus_metadaten() {
    // metadata.json: Plug-in → a (MIT, LICENSE), b (Apache-2.0 OR MIT, LICENSE-APACHE+LICENSE-MIT), dev-dep c
    // → genau a, b; b.text enthält beide Texte; c fehlt; Plug-in selbst fehlt
}
#[test] fn bibliothek_ohne_text() { /* text == "" */ }
#[test] #[ignore] fn pack_ist_bytegleich() { /* zweimal pack desselben Gerüsts → gleiche Bytes; Name local.x-0.1.0.pcplugin; Package::read ok mit List */ }
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin-package -p cargo-planora` → FAIL
- [ ] **Step 3:** Umsetzen; `unpack_to` schreibt `licenses.toml`, wenn vorhanden (auch `Broken` roh nicht – dann fehlt die Datei).
- [ ] **Step 4:** wie Step 2, dazu `-- --ignored` für `cargo-planora` → PASS; `cargo test -p planora-plugin-host` → PASS; clippy/fmt; beide `cargo deny`.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 8: pack und Lizenzliste`

---

### Task 9: `cargo planora check`

**Files:**
- Create: `sdk/cargo-planora/src/check.rs`
- Test: `sdk/cargo-planora/tests/check.rs`

**Interfaces – Produces:**
```rust
pub struct Befund { pub code: &'static str, pub args: Vec<(&'static str, String)>, pub fehler: bool }  // fehler=false: Hinweis
pub fn check_dir(dir: &Path) -> Vec<Befund>;          // gebauter Ordner <target>/planora/<id>/
pub fn check_component(wasm: &[u8]) -> Vec<Befund>;   // gegen planora_plugin::WIT
pub fn check(manifest: Option<&Path>) -> Result<Vec<Befund>, Fehler>;   // baut (debug) und prüft; Rückgabewert 1 bei Fehlern
```
**Festlegung (Plan):** Prüfungen und Kennungen: `manifest-*` (aus `Manifest::parse`), `field-empty{field}` für leeres `name`, `license`, `author`, `description` (Hinweis bei `author`/`description`), `api-wrong{have,want}` (`api` ≠ `API_VERSION`), `language-missing{lang}` (de oder en fehlt), `language-syntax{lang,error}` (fluent-syntax), `language-keys-differ{lang,keys}` (Schlüssel nur in einer Sprache), `icon-not-png{file}`, `icon-too-large{file}` (über 256 × 256 px oder 256 KiB, wie die Doku), `wasm-too-large`, `package-too-large`, `too-many-entries` (Grenzen aus `planora_plugin_package`), `license-not-gpl-compatible{license}` (Hinweis, kein Fehler), `not-a-component`, `component-wrong-contract{have}` (Import `planora:plugin/*@x` mit x ≠ `CONTRACT_VERSION`), `component-unknown-import{name}` (Import außerhalb `planora:plugin` und `wasi:*`, die der Host anbietet), `component-signature{func}` (Funktion strukturell anders als in der WIT, Vergleich über `wit-component::decode` und `wit-parser`), `component-missing-export{func}`.

- [ ] **Step 1: Failing tests** – Komponenten erzeugt der Test aus WIT-Text ohne Rust-Bau (`wit_component::dummy_module` + `ComponentEncoder`):
```rust
#[test] fn passende_komponente_ohne_befund() { assert!(check_component(&dummy(planora_plugin::WIT)).iter().all(|b| !b.fehler)); }
#[test] fn falscher_vertrag() { /* WIT mit @0.5.0 → code "component-wrong-contract" */ }
#[test] fn fehlender_export() { /* WIT ohne `export tooltip` → "component-missing-export" mit func "tooltip" */ }
#[test] fn andere_signatur() { /* `ui.message` mit zusätzlichem Parameter → "component-signature" */ }
#[test] fn keine_komponente() { /* Kern-Modul → "not-a-component" */ }
#[test] fn sprachen_mit_verschiedenen_schluesseln() { /* de: a,b; en: a → "language-keys-differ" mit keys "b" */ }
#[test] fn lizenz_nur_hinweis() { /* license = "Proprietary" → Befund nicht fehler */ }
#[test] fn symbol_zu_gross() { /* PNG-Kopf 512×512 → "icon-too-large" */ }
```
- [ ] **Step 2:** `cargo test --manifest-path sdk/Cargo.toml -p cargo-planora --test check` → FAIL
- [ ] **Step 3:** Umsetzen; `pack` ruft `check_dir` und bricht bei `fehler` ab; jede neue Kennung bekommt de/en in `texte.rs` (Test `jede_kennung_hat_de_und_en` aus Task 7 deckt es).
- [ ] **Step 4:** alle `cargo-planora`-Tests → PASS; clippy/fmt; `cargo deny --manifest-path sdk/Cargo.toml check` (neue Abhängigkeiten wit-parser, wit-component, wasmparser, fluent-syntax).
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 9: cargo planora check`

---

### Task 10: Beispiele und Bauskripte auf SDK und `cargo-planora`

**Files:**
- Modify: `plugins/Cargo.toml` (`planora-plugin = { path = "../sdk/planora-plugin" }`, `[dev-dependencies]` mit `features = ["test-host"]`; ohne `wit-bindgen`, ohne `planora-plugin-api`), `plugins/*/Cargo.toml` (`crate-type = ["cdylib", "rlib"]`), `plugins/*/src/lib.rs` (`use planora_plugin::…`, `impl Plugin for …`, `planora_plugin::export!`), `tools/build-plugins.ps1`, `tools/build-plugins.sh`, `crates/planora-plugin-host/tests/support/source_hash.rs`
- Replace: `crates/planora-plugin-host/examples/pack.rs` → `crates/planora-plugin-host/examples/source_hash.rs` (schreibt nur `<name>.quelle-sha256`)
- Create: `plugins/beispiel-hallo/tests/test_host.rs`
- Pakete: `crates/planora-plugin-host/tests/data/*`

**Festlegung (Plan):** Der Quell-Hash zählt zusätzlich `sdk/planora-plugin/{Cargo.toml,src,wit}` und `sdk/planora-plugin-draw/{Cargo.toml,src}` mit (Pfade relativ zum Repo), damit eine SDK-Änderung das Neu-Packen verlangt. `build-plugins` ruft je Plug-in `cargo run --release --manifest-path sdk/Cargo.toml -p cargo-planora -- planora pack --manifest-path plugins/<name>/Cargo.toml --out <temp>` und kopiert `<id>-<version>.pcplugin` nach `tests/data/<name>.pcplugin`, danach `cargo run -p planora-plugin-host --example source_hash -- plugins/<name> crates/planora-plugin-host/tests/data`. Bestehende Plug-ins dürfen ihren Zustand intern weiter in `static`s halten; `&mut self` muss nicht genutzt werden.

- [ ] **Step 1: Failing test** `plugins/beispiel-hallo/tests/test_host.rs`:
```rust
#[test] fn hallo_sagt_hallo() { /* TestHost::new().start(Hallo::default()); run_command("hallo") → messages() enthält den Text aus en.ftl */ }
```
- [ ] **Step 2:** `cargo test --manifest-path plugins/Cargo.toml -p beispiel-hallo` → FAIL (SDK noch nicht eingebunden)
- [ ] **Step 3:** Umstellen aller vier Plug-ins, Skripte, Hash; `tools/build-plugins.ps1` laufen lassen; Pakete und Hashes einchecken.
- [ ] **Step 4:** `cargo test --manifest-path plugins/Cargo.toml` (nativ, alle Plug-ins) → PASS; `cargo test -p planora-plugin-host; cargo test -p planora-app -j 4` → PASS (`sources_match_packages`, `beispiel_flaeche`, `beispiel_zahnrad`, `plugin_*`); `bash tools/build-plugins.sh` in WSL erzeugt dieselben Hashes; `cargo deny --manifest-path plugins/Cargo.toml --config ../deny.toml check`.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 10: Beispiele und Bauskripte auf SDK und cargo-planora`

---

### Task 11: Entwicklermodus im Host (Fundort `Dev`, Wurzel `dev/<id>`, Neu laden)

**Files:**
- Modify: `crates/planora-plugin-host/src/{places.rs,rights.rs,lib.rs}`
- Create: `crates/planora-plugin-host/src/dev.rs`
- Test: `crates/planora-plugin-host/tests/dev.rs`

**Interfaces – Produces:**
```rust
// places.rs
pub enum Origin { Bundled, User, Dev }
// rights.rs
pub enum Source { Bundled, File, Link(String), Dev }   // to_config: "dev"
// dev.rs
pub fn resolve_dev_dir(chosen: &Path) -> Result<PathBuf, String>;   // übersetzter Grund bei Fehler
// lib.rs
impl PluginEntry { pub fn is_dev(&self) -> bool; pub fn state_key(&self) -> String; }   // "dev/<id>" bzw. "<id>"
impl PluginHost {
    pub fn add_dev(&mut self, dir: PathBuf) -> Result<String, String>;   // Kennung; startet sofort
    pub fn remove_dev(&mut self, id: &str);                              // nur vergessen, nichts löschen
    pub fn reload(&mut self, id: &str);                                  // Manifest neu lesen, Instanz neu starten
    pub fn dev_dirs(&self) -> Vec<PathBuf>;
}
```
**Festlegung (Plan):** Der Entwicklungsordner ist ein weiterer `Found` derselben `PluginEntry` mit `Origin::Dev`; `pick_active` nimmt einen startbaren `Dev`-Fundort immer vor allen anderen. Ist er nicht startbar (Ordner weg, Manifest kaputt), läuft wieder der beste andere Fundort, der Dev-Fundort bleibt mit seinem Grund in `found`. Rechte, Einstellungen und gemerkte Zustände laufen über `state_key()` (`start_all`, `plugin_states`, `write_states`), der Datenordner über `Datenordner::in_root(&data_root.join("dev"), id, …)` ⇒ `<plugin-data>/dev/<id>/`. Körperbesitz bleibt bei der Manifest-`id` (unverändert). Dev-Komponenten werden ohne `.cwasm`-Zwischenspeicher übersetzt. `resolve_dev_dir`: Ordner mit `plugin.toml` **und** `plugin.wasm` ⇒ dieser; sonst mit `plugin.toml` und `Cargo.toml` (Crate) ⇒ `id` aus `plugin.toml`, aufwärts vom Ordner bis zur Wurzel den ersten `target/planora/<id>/` nehmen; sonst `target/planora/*/` darin, der jüngste (Änderungszeit von `plugin.wasm`); sonst Fehler.

- [ ] **Step 1: Failing tests** (`tests/dev.rs`, Pakete aus `tests/data` in Temp-Ordner auspacken):
```rust
#[test] fn dev_gewinnt_bei_gleicher_id() { /* installiert hallo 0.1.0, add_dev(hallo mit version 0.0.1) → active ist Dev */ }
#[test] fn dev_hat_eigene_wurzel() { /* data_folder(id).root endet auf dev/<id>; state_key()=="dev/<id>" */ }
#[test] fn dev_rechte_getrennt() { /* Recht für <id> erlaubt, für dev/<id> nicht gespeichert → Dev fragt neu */ }
#[test] fn neu_laden_liest_neues_manifest() { /* version in plugin.toml ändern, reload → Found.manifest.version neu, state Loading/Running */ }
#[test] fn kaputte_dev_wasm_zeigt_fehler() { /* plugin.wasm = b"kaputt" → reload → EntryState::Failed(_), kein Panik */ }
#[test] fn dev_ordner_weg_installiertes_laeuft() { /* Dev-Ordner löschen, reload → active = installiert, Dev-Found mit problem; dev_dirs() nennt den Pfad weiter */ }
#[test] fn ordner_aus_crate_im_arbeitsbereich() { /* ws/Cargo.toml, ws/a/{Cargo.toml,plugin.toml(id x.y)}, ws/target/planora/x.y/{plugin.toml,plugin.wasm} → resolve_dev_dir(ws/a) == ws/target/planora/x.y */ }
#[test] fn ordner_ohne_plugin() { /* leerer Ordner → Err */ }
#[test] fn entfernen_loescht_nichts() { /* remove_dev → Ordner besteht weiter */ }
```
- [ ] **Step 2:** `cargo test -p planora-plugin-host --test dev` → FAIL
- [ ] **Step 3:** Umsetzen; neue Texte (`plugin-dev-*`) in de/en.
- [ ] **Step 4:** `cargo test -p planora-plugin-host` → PASS; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 11: Entwicklermodus im Host`

---

### Task 12: Entwicklermodus in der App (Schalter, Laden, Neu laden, Taste)

**Files:**
- Modify: `crates/planora-project/src/config.rs` (Feld `plugin_dev`), `crates/planora-app/src/{settings_window.rs,addins_window.rs,plugins.rs,app.rs}`, `crates/planora-app/src/keymap/{defaults.rs,dispatch.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`
- Test: `crates/planora-project/tests/config_plugin_dev.rs` (neu, wie `config_plugins.rs`), `crates/planora-app/tests/plugin_dev.rs`, `crates/planora-app/tests/addins_window.rs`

**Interfaces – Produces:**
```rust
// planora_project::config
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDevConfig { pub enabled: bool, pub auto_reload: bool, pub folders: Vec<PathBuf> }   // Vorgabe: aus, an, leer
pub plugin_dev: PluginDevConfig   // in Config; im Grundzustand nicht geschrieben, nachsichtig gelesen
// planora_app::plugins::Plugins
pub fn set_dev_mode(&mut self, on: bool, config: &mut Config);
pub fn load_dev_folder(&mut self, chosen: PathBuf, config: &mut Config) -> Result<String, String>;
pub fn reload_dev(&mut self, id: &str);    // forget(id) wie restart, dann host.reload
pub fn reload_all_dev(&mut self);
// keymap
Action::PluginReload, "zusatzmodule.neu-laden", "action-plugin-reload", Global, []
```
**Festlegung (Plan):** Schalter „Entwicklermodus“ in einem neuen Abschnitt „Plug-ins“ der Einstellungen (Vorgabe aus). „Aus Ordner laden…“ steht in der Werkzeugleiste der Verwaltung nur im Entwicklermodus und öffnet den vorhandenen `FileChooser` mit `ChooserMode::Folder`. Liste und Details zeigen „Entwicklung“ und den Pfad, Details den Knopf „Neu laden“, den Haken „Bei Änderung neu laden“ (= `auto_reload`, für alle Dev-Plug-ins) und „Entfernen“ (nur vergessen). Gibt es dieselbe `id` installiert, steht beim Laden und in den Details: „Eigene Daten, Einstellungen und Rechte; Körper im Dokument gehören der Kennung – das Entwicklungs-Plug-in kann Körper des installierten bearbeiten.“ Ausschalten entlädt alle Dev-Plug-ins, die Ordner bleiben gemerkt und laden beim Einschalten wieder. Die Taste `PluginReload` hat keine Vorbelegung (Fusion hat keine) und lädt alle Dev-Plug-ins neu; ohne Entwicklermodus tut sie nichts.

- [ ] **Step 1: Failing tests:**
```rust
// planora-project
#[test] fn plugin_dev_im_grundzustand_nicht_geschrieben() { /* Config::default → Text ohne "plugin_dev"; mit enabled=true → hin und zurück gleich; falscher Typ → Vorgabe */ }
// planora-app tests/plugin_dev.rs
#[test] fn ordner_laden_merkt_pfad() { /* set_dev_mode(true); load_dev_folder(temp) → config.plugin_dev.folders == [aufgelöster Pfad]; Eintrag is_dev */ }
#[test] fn ohne_entwicklermodus_kein_laden() { /* load_dev_folder → Err, nichts gemerkt */ }
#[test] fn ausschalten_entlaedt_und_merkt() { /* set_dev_mode(false) → kein Dev-Eintrag aktiv, folders unverändert */ }
#[test] fn neu_laden_bei_langem_schritt_verwirft() {
    // test-faelle als Dev laden, Befehl mit begin-long und Körper/Abschnitt, Dialog offen; reload_dev
    // → kein Verlaufsschritt, Abschnitt wie vorher, Dialog des Plug-ins zu, Befehle nach dem Start wieder da
}
#[test] fn taste_neu_laden_ist_belegbar() { /* Action::PluginReload in Action::ALL, label nicht leer in de/en, keine Vorbelegung */ }
// tests/addins_window.rs
#[test] fn knopf_aus_ordner_nur_im_entwicklermodus() { /* egui-Lauf: Knopf fehlt aus, da an */ }
#[test] fn hinweis_bei_gleicher_id() { /* installiert + Dev gleicher id → Hinweistext in den Details */ }
```
- [ ] **Step 2:** `cargo test -p planora-project --test config_plugin_dev; cargo test -p planora-app -j 4 --test plugin_dev --test addins_window` → FAIL
- [ ] **Step 3:** Umsetzen; beim Start lädt die App bei `enabled` alle `folders` (Fehler je Ordner als Eintrag mit Grund, kein Abbruch).
- [ ] **Step 4:** wie Step 2 → PASS; `cargo test -p planora-app -j 4 keymap` → PASS; clippy/fmt für `planora-project`, `planora-app`.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 12: Entwicklermodus in der App`

---

### Task 13: Dateiüberwachung der Entwicklungs-Plug-ins

**Files:**
- Create: `crates/planora-app/src/plugin_watch.rs`
- Modify: `crates/planora-app/src/{plugins.rs,lib.rs}`
- Test: `crates/planora-app/tests/plugin_watch.rs`

**Interfaces – Produces:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp { pub len: u64, pub modified: std::time::SystemTime }
pub struct DevWatch { /* je Kennung: letzter geladener Stand, gesehener Stand, seit wann */ }
impl DevWatch {
    pub fn new() -> DevWatch;
    pub fn track(&mut self, id: &str, wasm: PathBuf, loaded: Option<Stamp>);
    pub fn untrack(&mut self, id: &str);
    /// Kennungen, die jetzt neu geladen werden sollen.
    pub fn tick(&mut self, now: std::time::Instant, stamp: &dyn Fn(&Path) -> Option<Stamp>) -> Vec<String>;
}
pub const POLL: Duration = Duration::from_secs(1);
pub const SETTLE: Duration = Duration::from_millis(500);
```
**Festlegung (Plan):** Abfragen statt Betriebssystem-Ereignissen (keine neue Abhängigkeit): höchstens einmal je `POLL` `metadata(plugin.wasm)`; neu geladen wird, wenn der Stand vom geladenen abweicht und seit `SETTLE` gleich bleibt; fehlende Datei löst nichts aus. Läuft nur mit Entwicklermodus und `auto_reload`; `Plugins::frame` ruft `tick` und dann `reload_dev`, und fordert ein Neuzeichnen nach `POLL` an, solange Dev-Plug-ins überwacht werden.

- [ ] **Step 1: Failing tests** (falsche Uhr, `stamp` aus einer Tabelle):
```rust
#[test] fn unveraendert_kein_laden() {}
#[test] fn halb_geschriebene_wasm_laedt_einmal() { /* Größe 10 → 20 → 30 in 300-ms-Schritten, dann still → genau ein Eintrag, erst ≥ 500 ms nach 30 */ }
#[test] fn fehlende_datei_kein_laden() {}
#[test] fn hoechstens_einmal_je_sekunde_gefragt() { /* Zähler im stamp-Abschluss */ }
#[test] fn nach_laden_neuer_stand_gilt() { /* nach Rückgabe kein zweites Mal ohne neue Änderung */ }
```
- [ ] **Step 2:** `cargo test -p planora-app --test plugin_watch` → FAIL
- [ ] **Step 3:** Umsetzen und in `Plugins` einhängen.
- [ ] **Step 4:** `cargo test -p planora-app -j 4 --test plugin_watch --test plugin_dev` → PASS; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 13: Dateiüberwachung`

---

### Task 14: Protokollfenster je Plug-in

**Files:**
- Create: `crates/planora-app/src/plugin_log.rs` (Speicher), `crates/planora-app/src/plugin_log_window.rs` (Fenster)
- Modify: `crates/planora-app/src/{plugins.rs,addins_window.rs,app.rs,lib.rs,detach/place.rs}` (`DIALOG_KEYS` + `"plugin_log"`), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/plugin_log.rs`

**Interfaces – Produces:**
```rust
pub const MAX_LOG_ENTRIES: usize = 2000;   // je Plug-in, älteste fallen weg
pub enum LogKind { Plugin, Error, Right, Timeout, Crash, Trace }
pub struct LogEntry { pub time: jiff::Timestamp, pub level: Level, pub kind: LogKind, pub text: String }
pub struct PluginLog { /* BTreeMap<String, VecDeque<LogEntry>> nach state_key */ }
impl PluginLog {
    pub fn push(&mut self, plugin: &str, level: Level, kind: LogKind, text: String);
    pub fn entries(&self, plugin: &str) -> impl Iterator<Item = &LogEntry>;
    pub fn filtered(&self, plugin: &str, min: Level, search: &str) -> Vec<&LogEntry>;
    pub fn clear(&mut self, plugin: &str);
    pub fn copy_text(&self, plugin: &str, min: Level, search: &str) -> String;   // Zeilen "HH:MM:SS  STUFE  Text" in Ortszeit
}
// Plugins: pub log: PluginLog; AddinsWindow: Knopf „Protokoll …“ in den Details (immer, auch ohne Entwicklermodus)
```
**Festlegung (Plan):** Ein Fenster „Protokoll – <Plug-in>“ (`Dialog::new(…).dock_key("plugin_log")`) mit Auswahl der Mindeststufe, Suchfeld, „Leeren“, „Kopieren“; neueste Zeile unten, rollt mit. Quellen: `HostEvent::Log` (`Plugin`), Fehlermeldungen des Plug-ins (`HostEvent::Message` mit `Level::Error` ⇒ `Error`), jede Rechte-Entscheidung in `Plugins::answer`/`answer_folder`/`revoke` (`Right`, Text mit Recht und Antwort), Zeitüberschreitung und Ausfall beim Übergang nach `EntryState::Failed`/`Stopped` (`Timeout` bzw. `Crash`). Die Protokolldatei (`diag`) bekommt wie bisher `Log`-Einträge, dazu jetzt `Crash` und `Trace`. Nur im Speicher; geht beim Programmende verloren.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn ring_haelt_hoechstens() { /* 2001 push → 2000, erster weg */ }
#[test] fn filter_nach_stufe_und_text() {}
#[test] fn kopieren_gibt_zeilen() { /* Format "HH:MM:SS  INFO  text" je Zeile */ }
#[test] fn log_write_steht_im_protokoll() { /* hallo-Plug-in schreibt log → entries enthält Plugin-Eintrag */ }
#[test] fn rechte_entscheidung_steht_im_protokoll() { /* answer(Deny) → Right-Eintrag */ }
#[test] fn zeitueberschreitung_steht_im_protokoll() { /* test-faelle Endlosschleife → Timeout-Eintrag */ }
#[test] fn protokoll_auch_ohne_entwicklermodus() { /* Knopf in den Details vorhanden bei plugin_dev.enabled=false */ }
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test plugin_log` → FAIL
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test -p planora-app -j 4 --test plugin_log dialog_dock_keys` → PASS; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 14: Protokollfenster`

---

### Task 15: Stacktrace beim Absturz und Panic-Hook im SDK

**Files:**
- Modify: `Cargo.toml` (Wurzel: wasmtime-Features `"addr2line"`, `"demangle"`), `crates/planora-plugin-host/src/{runtime.rs,lib.rs}`, `crates/planora-app/src/plugins.rs`, `sdk/planora-plugin/src/huelle.rs`, `plugins/test-faelle/src/lib.rs` (Befehle `absturz-panik`, `absturz-panik-gross` mit 100 KiB Text, `absturz-trap`), `plugins/Cargo.toml` (Profil-Überschreibung für `test-faelle`), Pakete
- Test: `crates/planora-plugin-host/tests/stacktrace.rs`, `crates/planora-app/tests/plugin_log.rs`

**Interfaces – Produces:**
```rust
// runtime.rs
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFrame { pub function: Option<String>, pub file: Option<String>, pub line: Option<u32> }
pub fn backtrace_of(e: &wasmtime::Error) -> Vec<TraceFrame>;   // aus wasmtime::WasmBacktrace im Fehler
pub fn format_trace(frames: &[TraceFrame]) -> String;          // eine Zeile je Rahmen: "  3: zahnrad::kontur (src/lib.rs:231)"
// PluginError::Trap(String) bleibt; Instance merkt sich `last_trace: Vec<TraceFrame>` beim Trap
// lib.rs: HostEvent::Trace { plugin: String, text: String } nur für Dev-Einträge
```
**Festlegung (Plan):** Die Engine läuft immer mit `wasm_backtrace_details(WasmBacktraceDetails::Enable)`; gezeigt wird der Stacktrace nur für Dev-Einträge (Protokoll `Trace` und Protokolldatei). Ohne Entwicklermodus bleibt die kurze Meldung wie heute. Panic-Hook: `Hülle::init` setzt auf `wasm32` einmal `std::panic::set_hook`, der `log::write(Level::Error, "panic: <Meldung> at <Datei>:<Zeile>")` schreibt (Text auf 4 KiB gekürzt wie bei `log.write`, an einer Zeichengrenze). `test-faelle` baut mit `[profile.release.package.test-faelle] debug = "line-tables-only"` und ohne Strip, damit der Test Funktionsnamen sieht; das Paket muss unter `MAX_WASM` bleiben.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn dev_absturz_hat_stacktrace() { /* test-faelle als Dev, Befehl absturz-trap → HostEvent::Trace, Text enthält "test_faelle" und ".rs:" */ }
#[test] fn ohne_entwicklermodus_kein_stacktrace() { /* installiert → kein Trace-Ereignis, Message wie bisher */ }
#[test] fn panik_steht_im_protokoll() { /* absturz-panik → HostEvent::Log Error beginnt mit "panic: absichtlich" vor dem Ausfall */ }
#[test] fn riesige_panik_wird_gekuerzt() { /* Panik mit 100 KiB Text → Log-Text ≤ 4 KiB, gültiges UTF-8 */ }
#[test] fn format_trace_ohne_angaben() { /* Rahmen ohne Datei → "  0: <unbekannt>" */ }
```
- [ ] **Step 2:** `cargo test -p planora-plugin-host --test stacktrace` → FAIL
- [ ] **Step 3:** Umsetzen; `tools/build-plugins.ps1`, Pakete einchecken.
- [ ] **Step 4:** `cargo test -p planora-plugin-host; cargo test -p planora-app -j 4 --test plugin_log` → PASS; `cargo deny check` (wasmtime-Features ziehen `addr2line`, `gimli`, `cpp_demangle`/`rustc-demangle`); clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 15: Stacktrace und Panic-Hook`

---

### Task 16: Abschnitt „Lizenzen“ in der Verwaltung

**Files:**
- Modify: `crates/planora-plugin-host/src/places.rs` (`Found::licenses`), `crates/planora-app/src/addins_window.rs`, `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/addins_window.rs`, `crates/planora-plugin-host/tests/places.rs`

**Interfaces – Consumes:** `planora_plugin_package::{Licenses, read_licenses, license_ok}`. **Produces:** `pub licenses: Licenses` in `Found` (gelesen in `examine`).

**Festlegung (Plan):** In den Details unter „Lizenzen“: zuerst die eigene Lizenz aus dem Manifest, dann je Bibliothek eine Zeile „Name Version – SPDX“, aufklappbar mit dem Text (rollbar, höchstens 300 px hoch). Nicht GPL-verträglich (`!license_ok`) zeigt den vorhandenen Hinweis `plugin-license-unknown` an der Zeile, verbietet nichts. `Missing` ⇒ „keine Angaben“; `Broken` ⇒ „keine Angaben“ plus Grund klein darunter; leerer Text ⇒ „Lizenztext fehlt“. Gilt für installierte, mitgelieferte und Dev-Plug-ins.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn found_liest_lizenzliste() { /* Ordner mit licenses.toml → Licenses::List mit 2 Einträgen */ }
#[test] fn lizenzabschnitt_zeigt_bibliotheken() { /* egui-Lauf: Name, Version, SPDX sichtbar */ }
#[test] fn lizenzabschnitt_ohne_angaben() { /* Missing und Broken → Text „keine Angaben“ */ }
#[test] fn unvertraegliche_lizenz_nur_hinweis() { /* "Proprietary" → Hinweis sichtbar, Schalter „an“ weiter bedienbar */ }
```
- [ ] **Step 2:** `cargo test -p planora-plugin-host --test places; cargo test -p planora-app -j 4 --test addins_window` → FAIL
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** wie Step 2 → PASS; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 16: Lizenzen in der Verwaltung`

---

### Task 17: `beispiel-zahnrad` wird das Beispiel

**Files:**
- Modify: `plugins/beispiel-zahnrad/{plugin.toml,src/lib.rs,languages/de.ftl,languages/en.ftl}`, Pakete
- Create: `plugins/beispiel-zahnrad/src/{satz.rs,csv.rs}`, `plugins/beispiel-zahnrad/tests/test_host.rs`
- Test: zusätzlich `crates/planora-app/tests/beispiel_zahnrad.rs`

**Festlegung (Plan):**
- „Gegenrad einfügen“: Befehl mit Platz `tree.body`; nur für eigene Zahnräder (über `bodies.own`), sonst Status-Warnung. Gegenrad mit gleichem Modul, Zähnezahl wie Vorgabe der Einstellung, Achsabstand m·(z1+z2)/2 entlang +x, ein Rückgängig-Schritt.
- Tooltip: eigener Baum (`tree`) mit einem Knoten je Zahnrad, `tooltip` = „Modul m mm, z Zähne“ (der Tooltip des Vertrags außerhalb von Zeichenflächen).
- Einstellungsseite (`registration.settings`): Feld `modul` (Vorgabe 2 mm), `zaehne-gegenrad` (Vorgabe 24); neue Zahnräder nehmen das Modul als Vorgabe.
- „Zahnradsatz aus Liste“: `choose-file` (CSV), Job `satz` liest die Datei mit `files.read-at` in Stücken zu 64 KiB, meldet `job-ctx.progress`, prüft `cancelled` je Stück; Zeilen `modul;zaehne;dicke;x;y` (Kopfzeile erlaubt, `,` oder `;`, Dezimalpunkt oder -komma), höchstens 1000 Räder (`max-body-ops`); Fortschritt in der Statuszeile (`ui.progress`), Abbrechen über den Balken bzw. `job.cancel`; `on-job` fügt alle Räder in **einem** Schritt ein; abgebrochen ⇒ nichts eingefügt, Status „abgebrochen“; fehlerhafte Zeile ⇒ nichts eingefügt, Status nennt die Zeilennummer.

- [ ] **Step 1: Failing tests** (`plugins/beispiel-zahnrad/tests/test_host.rs`):
```rust
#[test] fn gegenrad_auf_eigenem_zahnrad() { /* Zahnrad einfügen, run_command("gegenrad", ctx target=id) → 2 Körper, undo_labels().len()==2, Abstand der Lagen = m*(z1+z2)/2 */ }
#[test] fn gegenrad_auf_fremdem_koerper_warnt() { /* add_body(Some("x.y")) → status Warning, kein Körper */ }
#[test] fn baumknoten_mit_tooltip() { /* tree()[0].tooltip == Some("Module 2 mm, 24 teeth") (en) */ }
#[test] fn modul_aus_einstellung() { /* set_setting("modul","3") → nächstes Zahnrad Modul 3 */ }
#[test] fn satz_aus_csv_ein_schritt() { /* answer_file(3 Zeilen) → 3 Körper, ein Schritt, progress endet */ }
#[test] fn satz_abbrechen_hinterlaesst_nichts() { /* cancel_job_after(1) bei großer Datei → 0 Körper, 0 Schritte */ }
#[test] fn satz_fehlerhafte_zeile() { /* Zeile 2 "a;b" → 0 Körper, Status nennt 2 */ }
#[test] fn csv_komma_und_kopfzeile() { /* Unit-Test csv::parse */ }
```
`crates/planora-app/tests/beispiel_zahnrad.rs`: `gegenrad_im_echten_modell` (Abstand über `model.distance` > 0, keine Überschneidung) und `satz_ist_ein_rueckgaengig_schritt` (Strg+Z entfernt alle Räder).
- [ ] **Step 2:** `cargo test --manifest-path plugins/Cargo.toml -p beispiel-zahnrad` → FAIL
- [ ] **Step 3:** Umsetzen; `tools/build-plugins.ps1`, Pakete einchecken; `cargo planora check` auf das Beispiel ohne Fehler.
- [ ] **Step 4:** `cargo test --manifest-path plugins/Cargo.toml -p beispiel-zahnrad; cargo test -p planora-app -j 4 --test beispiel_zahnrad; cargo test -p planora-plugin-host` → PASS; clippy für `plugins/` (`cargo clippy --manifest-path plugins/Cargo.toml --all-targets -- -D warnings`).
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 17: Beispiel-Zahnrad`

---

### Task 18: Beweis – jeder Import und Export ist aufgerufen und geprüft

**Files:**
- Create: `crates/planora-plugin-host/tests/data/vertrag-belegt.toml`, `crates/planora-plugin-host/tests/vertrag_belegt.rs`
- Modify: `plugins/test-faelle/src/lib.rs` und Tests unter `crates/planora-app/tests/` bzw. `crates/planora-plugin-host/tests/` für jede Lücke; Pakete

**Festlegung (Plan):** `vertrag-belegt.toml` ordnet jeder WIT-Funktion (`"<schnittstelle>.<funktion>"` für Importe, `"export.<name>"` für Exporte) mindestens einen Test zu: `"ui.message" = ["crates/planora-plugin-host/tests/host.rs::message_reaches_user"]`. Der Test liest die Funktionen aus `planora_plugin_api::WIT` (Zeilen `name: func(` je `interface`-Block und `export name: func(` in `world plugin`) und prüft: jede Funktion hat einen Eintrag, jeder genannte Test steht als `fn <name>(` in der genannten Datei, und die Datei lädt ein Beispiel-Plug-in oder `test-faelle` (`laden("…")` o. ä.; die Liste der erlaubten Lade-Helfer steht im Test). Test-Host-Tests zählen nicht als Beweis (sie prüfen nicht das Programm).

- [ ] **Step 1: Test schreiben** `jeder_aufruf_ist_belegt` und `belegte_tests_gibt_es`; Tabelle mit allen heute vorhandenen Belegen füllen.
- [ ] **Step 2:** `cargo test -p planora-plugin-host --test vertrag_belegt` → FAIL mit der Liste der Lücken.
- [ ] **Step 3:** Je Lücke einen Fall in `test-faelle` (Befehl `koerper`/Ziel-Schema wie in Etappe 6, sonst neue Befehle) und einen Test im Programm ergänzen, bis die Liste leer ist. Findet der Beweis einen Fehler im Vertrag, wird er hier behoben (WIT bleibt 0.6) und in `offene-punkte.md` vermerkt.
- [ ] **Step 4:** `cargo test -p planora-plugin-host; cargo test -p planora-app -j 4` → PASS; `tools/build-plugins.ps1`, Pakete eingecheckt; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 18: Beweis vor dem Einfrieren`

---

### Task 19: Feste Kennung `cancelled` und die übrigen Punkte „vor 1.0“

**Files:**
- Modify: `crates/planora-plugin-host/src/codes.rs` (`CANCELLED`), `crates/planora-app/src/{plugin_model.rs,plugin_contract.rs}`, `sdk/planora-plugin/src/{limits.rs,test_host/modell.rs}`, `plugins/test-faelle/src/lib.rs`, `docs/plugins/entwickler.md` (Fehlerkennungen), `docs/superpowers/offene-punkte.md`, Pakete
- Test: `crates/planora-app/tests/plugin_model.rs`, `sdk/planora-plugin/tests/test_host_modell.rs`

**Festlegung (Plan):** Der Abbruch einer Modellrechnung (`distance`, `interference`; heute `tr!("plugin-model-cancelled")` an drei Stellen in `plugin_model.rs`) antwortet `cancelled: <übersetzter Text>` (`with_text(CANCELLED, …)`). Im Test-Host: `TestHost::cancel_model_calls(true)` ⇒ dieselbe Kennung. Übrige Punkte „vor 1.0“ (Suche `rg -i "vor 1\.0|vor dem einfrieren|bis 1\.0" docs`): jeder bekommt in `offene-punkte.md` unter „Plug-ins Etappe 7“ eine Zeile „eingebaut“ oder „Nebenversion 1.x“ mit Grund; heute bekannt: `cancelled` (eingebaut), Katalog-Hallo-Plug-in auf 1.0 (nach dem Merge, Session „PlanoraCAD Plugin-Pläne“), Summengrenze der Plug-in-Netze im Dokument und Bündeln der Neuberechnung (beide nicht vertragsrelevant ⇒ 1.x). Neue Funktionen kommen hier nicht hinzu.

- [ ] **Step 1: Failing tests:**
```rust
#[test] fn abbruch_der_modellrechnung_ist_cancelled() { /* distance_with mit cancel=||true → Err beginnt mit "cancelled: " */ }
#[test] fn test_host_abbruch_ist_cancelled() { /* cancel_model_calls(true) → Err beginnt mit "cancelled" */ }
```
Dazu schlägt `sdk_gleich::kennungen_gleich` fehl, solange nur eine Seite `cancelled` kennt.
- [ ] **Step 2:** `cargo test -p planora-app --test plugin_model --test sdk_gleich` → FAIL
- [ ] **Step 3:** Umsetzen, Doku-Zeile, `offene-punkte.md`.
- [ ] **Step 4:** `cargo test -p planora-app -j 4; cargo test --manifest-path sdk/Cargo.toml -p planora-plugin --features test-host` → PASS; Pakete neu, falls `test-faelle` geändert; clippy/fmt.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 19: Kennung cancelled und Punkte vor 1.0`

---

### Task 20: Umbenennung auf `planora:plugin@1.0.0` und Versionsregel

**Files:**
- Modify: `sdk/planora-plugin/wit/plugin.wit` (`package planora:plugin@1.0.0;`), `sdk/planora-plugin/{Cargo.toml (version 1.0.0),src/lib.rs}`, `sdk/planora-plugin-draw/Cargo.toml` (1.0.0), `sdk/planora-plugin-package/Cargo.toml`, `sdk/cargo-planora/Cargo.toml` (je 1.0.0), `crates/planora-plugin-api/src/lib.rs`, `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,places.rs}`, `plugins/*/plugin.toml` (`api = "1.0"`), Vorlage `sdk/cargo-planora/vorlage/*`, alle Stellen aus `rg '"0\.6"|0\.6\.0|v0_6' crates plugins sdk`, Pakete
- Test: `crates/planora-plugin-api/src/lib.rs` (Tests), `crates/planora-plugin-host/tests/runtime.rs`

**Interfaces – Produces:**
```rust
// planora_plugin_api
pub const API_VERSION: &str = "1.0";
pub const API_MAJOR: u32 = 1;
pub const API_MINOR: u32 = 0;
/// `api` aus dem Manifest: genau "<major>.<minor>" aus Ziffern; lädt bei major == API_MAJOR und minor ≤ API_MINOR.
pub fn api_supported(api: &str) -> bool;
// SUPPORTED_APIS entfällt; runtime.rs und places::api_incompatible benutzen api_supported.
// bindings.rs: mod v1 statt v0_6; runtime.rs: VERTRAG = "1.0.0"
```
- [ ] **Step 1: Failing tests:**
```rust
#[test] fn wit_1_0_nennt_das_paket() { assert!(WIT.starts_with("package planora:plugin@1.0.0;")); }
#[test] fn versionsregel() {
    assert!(api_supported("1.0"));
    for nein in ["0.6", "1.1", "2.0", "1", "1.0.0", " 1.0", "1.x", ""] { assert!(!api_supported(nein), "{nein}"); }
}
#[test] fn api_version_mismatch() { /* runtime.rs: ["0.1"…"0.6", "1.1", "2.0"] → PluginError::Load mit „braucht eine andere Schnittstelle“ */ }
#[test] fn examples_are_1_0() { /* alle Pakete in tests/data: manifest.api == "1.0" */ }
```
- [ ] **Step 2:** `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host --test runtime` → FAIL
- [ ] **Step 3:** Umbenennen; `tools/build-plugins.ps1`; Pakete einchecken; `cargo planora check` auf alle vier Beispiele ohne Fehler.
- [ ] **Step 4:** Volle Prüfung Windows: alle Programm-Tests (`cargo test --workspace -j 4` bzw. je Crate), SDK-Tests mit `--all-features` und `-- --ignored` für `cargo-planora`, `cargo test --manifest-path plugins/Cargo.toml`, clippy/fmt aller geänderten Crates, beide `cargo deny`. Ubuntu (WSL, `~/wsl-s6-full.sh`) zusätzlich `bash tools/build-plugins.sh` – Hashes gleich.
- [ ] **Step 5: Commit** – `Plug-ins Etappe 7 Task 20: Schnittstelle 1.0.0`

---

### Task 21: Doku „Stand 1.0“, CHANGELOG, offene Punkte

**Files:**
- Modify: `docs/plugins/entwickler.md`, `docs/plug-ins.md`, `CHANGELOG.md`, `docs/superpowers/offene-punkte.md`, `README.md`/`README.en.md` (nur falls Plug-in-Abschnitt Plattformen oder Version nennt; Ubuntu bleibt genannt), `sdk/planora-plugin/Cargo.toml` (`description`, `repository`, `readme`-Feld nur falls Dennis eine README will – sonst `documentation` auf die Doku)
- Test: `crates/planora-app/tests/sdk_gleich.rs` (`nicht_nachgebildet_steht_in_der_doku`), `crates/planora-app/tests/plugin_contract.rs` (`jede_kennung_steht_in_der_doku`)

**Inhalt `entwickler.md` „Stand 1.0“** (Abschnitte ersetzen bzw. neu): Kopf „Schnittstelle 1.0“ mit Versionsregel (1.y lädt jedes 1.x mit x ≤ y, Bruch nur mit 2.0; 0.x lädt nicht); „Erstes Plug-in“ neu mit `cargo install cargo-planora`, `cargo planora new/build/check/pack` (Windows und Ubuntu); SDK (`Plugin`, `export!`, `tr!`, `Result`, `raw`, `draw`); Test-Host mit Beispiel und Liste „nicht nachgebildet“; Entwicklermodus (Aus Ordner laden, Neu laden, Überwachung, Wurzel `dev/<id>`, gleiche `id`); Protokollfenster; Stacktrace (nur Dev, Bau mit Debug-Angaben); Lizenzliste `licenses.toml`; Fehlerkennungen inkl. `cancelled`; Python über componentize-py: ein Satz „nach 1.0“. `docs/plug-ins.md` (Nutzer): Lizenzen-Abschnitt, Protokoll, Entwicklermodus kurz. `CHANGELOG.md`: Eintrag unter „Unveröffentlicht“ (Schnittstelle 1.0.0, SDK, cargo-planora, Entwicklermodus, Protokoll, Lizenzen; ältere Plug-ins laden nicht). `offene-punkte.md`: Abschnitt „Plug-ins Etappe 7“ mit allem Zurückgestellten (u. a. Veröffentlichen auf crates.io durch Dennis, Hallo-Plug-in des Katalogs, Debugger, Signieren).

- [ ] **Step 1:** Doku schreiben.
- [ ] **Step 2:** `cargo test -p planora-app --test sdk_gleich --test plugin_contract` → PASS; Links in `entwickler.md` (Inhaltsverzeichnis) prüfen.
- [ ] **Step 3: Commit** – `Plug-ins Etappe 7 Task 21: Doku Stand 1.0`

---

## Selbstprüfung (erledigt)

- **Spec-Abdeckung:** §1 SDK → Tasks 3, 10; §2 Test-Host → 4, 5, Gleichheit 6, `cancelled` 19; §3 cargo-planora → 7, 8, 9, Paket-Crate 1, Umstellen von `pack.rs`/`build-plugins` 10; §4 Entwicklermodus → 11, 12, 13, Protokoll 14; §5 Stacktrace/Panic-Hook → 15; §6 Lizenzen → 8, 16; §7 Beispiel → 17 (übrige Beispiele 10); §8 Einfrieren → Beweis 18, „vor 1.0“ 19, Umbenennung 20, Doku 21; Festlegungen 1–4 der Spec → 2/6, 4/7 (Sprache), 18, 11/12. Hallo-Plug-in im fremden Repo: nach dem Merge, nur in `offene-punkte.md` (19/21). Nicht-Ziele (Veröffentlichen, Debugger, Signieren, Geometrie im Test-Host) kommen in keinem Task vor.
- **Typen:** `Licenses`/`LicenseList`/`read_licenses` (Task 8) in 16; `state_key`/`is_dev`/`reload` (11) in 12–15; `LogKind::Trace` (14) in 15; `with_text`/`CODES`/`LIMITS` (2) in 6 und 19; `API_VERSION`/`CONTRACT_VERSION`/`WIT` (3) in 6, 7, 9, 20; `TestHost`-Methoden (4, 5) in 10, 17, 19.
- **Reihenfolge/grüner Bau:** Task 10 stellt die Beispiele vor dem Entwicklermodus um, weil die Dev-Tests (11, 12, 15) mit SDK gebaute Pakete laden; jede Änderung an `plugins/` oder `sdk/planora-plugin*` packt neu (Quell-Hash zählt das SDK mit).
